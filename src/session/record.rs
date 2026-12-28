//! DSH 的 JSON 字符串来自 JavaScript，可能在 UTF-16 代理对中间被截断。
//! Rust 字符串只能表示 Unicode 标量：将可读视图与用于交换、还原的原文分开。
use std::ops::Deref;

use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::{value::RawValue, Value};

#[derive(Debug)]
pub struct Record {
    view: Value,
    // 普通记录只保留一份 Value。仅当字符串不能无损解码时才保留原始 JSON。
    original: Option<Box<RawValue>>,
}

impl Record {
    pub(super) fn parse(bytes: &[u8]) -> serde_json::Result<Self> {
        match serde_json::from_slice(bytes) {
            Ok(view) => Ok(Self { view, original: None }),
            Err(error) => {
                // RawValue 校验 JSON 语法（包括四位十六进制），但不要求代理项成对。
                // 先校验后投影：坏转义、截断行、非法 UTF-8 仍然返回原始错误。
                let Ok(raw) = serde_json::from_slice::<&RawValue>(bytes) else {
                    return Err(error);
                };
                let Some(text) = display_json(raw.get()) else {
                    return Err(error);
                };
                let view = serde_json::from_str(&text)?;
                Ok(Self { view, original: Some(raw.to_owned()) })
            }
        }
    }
}

impl Deref for Record {
    type Target = Value;
    fn deref(&self) -> &Value {
        &self.view
    }
}

impl PartialEq for Record {
    fn eq(&self, other: &Self) -> bool {
        // 还原校验要能区分孤立代理项和碰巧长得一样的六字符文本。
        match (&self.original, &other.original) {
            (None, None) => self.view == other.view,
            (Some(a), Some(b)) => a.get() == b.get(),
            _ => false,
        }
    }
}

impl Serialize for Record {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match &self.original {
            Some(raw) => raw.serialize(serializer),
            None => self.view.serialize(serializer),
        }
    }
}

impl<'de> Deserialize<'de> for Record {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let raw = <&RawValue>::deserialize(deserializer)?;
        Self::parse(raw.get().as_bytes()).map_err(serde::de::Error::custom)
    }
}

/// 在已校验的 JSON 中，仅将孤立代理项显示成可见的 `\uXXXX`。
/// 按转义 token 前进，跳过 `\\` 和完整代理对；即使同一行混有三者也不混淆。
fn display_json(text: &str) -> Option<String> {
    fn unit(bytes: &[u8]) -> Option<u16> {
        let hex = bytes.strip_prefix(b"\\u")?.get(..4)?;
        u16::from_str_radix(std::str::from_utf8(hex).ok()?, 16).ok()
    }

    let bytes = text.as_bytes();
    let mut out = String::new();
    let mut start = 0;
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] != b'\\' {
            i += 1;
            continue;
        }
        let Some(code) = unit(&bytes[i..]) else {
            i += 2;
            continue;
        };
        if (0xd800..=0xdbff).contains(&code)
            && matches!(unit(&bytes[i + 6..]), Some(0xdc00..=0xdfff))
        {
            i += 12;
            continue;
        }
        if (0xd800..=0xdfff).contains(&code) {
            out.push_str(&text[start..i]);
            out.push('\\');
            start = i;
        }
        i += 6;
    }
    if out.is_empty() {
        return None;
    }
    out.push_str(&text[start..]);
    Some(out)
}
