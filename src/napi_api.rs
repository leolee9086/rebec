//! napi 导出层：把 rebec 的能力暴露给 Node。
//!
//! 和 CLI（main.rs）走同一批函数，只是入口形态不同：那边是子进程，这边是 cdylib。
//! 一个 crate 三种产物——rlib 给 Rust 依赖、bin 给命令行、cdylib 给 Node。

use napi::bindgen_prelude::Buffer;
use napi_derive::napi;

use crate::{md, render, session};

/// 按名字取引擎配置。
fn options_of(name: Option<&str>) -> napi::Result<md::Options> {
    Ok(match name.unwrap_or("commonmark") {
        "siyuan" => md::Options::siyuan(),
        "extended" => md::Options::extended(),
        "default" => md::Options::default(),
        "commonmark" => md::Options::commonmark(),
        other => return Err(napi::Error::from_reason(format!("未知配置: {other}"))),
    })
}

/// rebec 版本。
#[napi]
pub fn version() -> String {
    env!("CARGO_PKG_VERSION").to_string()
}

/// markdown → Lute 风格 AST 的 JSON 文本（直出路径，最快）。
#[napi]
pub fn parse_markdown_to_json(markdown: String, config: Option<String>) -> napi::Result<String> {
    let options = options_of(config.as_deref())?;
    let mut source = markdown;
    if !source.ends_with('\n') {
        source.push('\n');
    }
    Ok(md::parse_to_json_with(&source, &options))
}

/// markdown → AST（构造 Value 再序列化，和上一条结果等价）。
#[napi]
pub fn parse_markdown(markdown: String, config: Option<String>) -> napi::Result<String> {
    let options = options_of(config.as_deref())?;
    let mut source = markdown;
    if !source.ends_with('\n') {
        source.push('\n');
    }
    let tree = md::parse_with(&source, &options);
    serde_json::to_string(&tree).map_err(|error| napi::Error::from_reason(error.to_string()))
}

/// 用思源解析配置检查更新片段的结构，不改动原文。
#[napi(object)]
pub struct BlockFragmentShape {
    pub root_blocks: u32,
    pub wrapped_blocks: u32,
    pub outer_type: Option<String>,
}

#[napi]
pub fn inspect_block_fragment(data: String, data_type: String) -> napi::Result<BlockFragmentShape> {
    let mut options = md::Options::siyuan();
    let tree = match data_type.as_str() {
        "markdown" => {
            // 与内核 DataBlockDOM 一样识别思源的行内 HTML 标记。
            options.html_tag2_text_mark = true;
            md::parse_with(&data, &options)
        }
        "dom" => crate::lute::block_dom::block_dom_to_tree(&data, &options),
        _ => return Err(napi::Error::from_reason("dataType 必须为 markdown 或 dom")),
    };
    let mut blocks = fragment_children(&tree);
    let first = blocks.next();
    let root_blocks = u32::from(first.is_some()) + blocks.count() as u32;
    let mut shape = BlockFragmentShape { root_blocks, wrapped_blocks: 0, outer_type: None };
    if let Some(block) = first.filter(|_| root_blocks == 1) {
        let outer = block["Type"].as_str().unwrap_or_default();
        shape.outer_type = Some(outer.to_owned());
        if matches!(outer, "NodeList" | "NodeMindmap") {
            shape.wrapped_blocks = fragment_children(block).count() as u32;
        }
    }
    Ok(shape)
}

fn fragment_children(node: &serde_json::Value) -> impl Iterator<Item = &serde_json::Value> {
    node["Children"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|child| child["Type"].as_str().is_some_and(|ty| {
            ty != "NodeKramdownBlockIAL" && crate::lute::format::is_block_type(ty)
        }))
}

/// 会话日志（多帧 zstd + JSONL）→ 会话 JSON 文本。
#[napi]
pub fn session_from_log(bytes: Buffer) -> napi::Result<String> {
    let decoded = session::decode(bytes.as_ref()).map_err(napi::Error::from_reason)?;
    let text =
        String::from_utf8(decoded).map_err(|error| napi::Error::from_reason(error.to_string()))?;
    let parsed = session::parse(&text).map_err(napi::Error::from_reason)?;
    let value = serde_json::json!({ "header": parsed.header, "events": parsed.events });
    serde_json::to_string(&value).map_err(|error| napi::Error::from_reason(error.to_string()))
}

/// 从字节偏移续读一批会话事件（索引这类"只要窗口"的消费者用）。
///
/// 返回 JSON 文本 { header, events, nextOffset, done, torn }：
/// header 只在 fromOffset = 0 时给出；events 是原始事件 JSON 数组；
/// nextOffset 是下次续读的字节偏移（帧边界）；torn 表示文件尾有不完整的 append。
/// 每次只保留窗口内的事件，进程内存与会话总长度无关。
#[napi]
pub fn session_scan_log(path: String, from_offset: Option<f64>, limit: Option<u32>) -> napi::Result<String> {
    let offset = from_offset.unwrap_or(0.0);
    if offset < 0.0 || offset.fract() != 0.0 {
        return Err(napi::Error::from_reason(format!("fromOffset 必须是非负整数，收到 {offset}")));
    }
    let window = session::scan(&path, offset as u64, limit.unwrap_or(2000).max(1) as usize)
        .map_err(napi::Error::from_reason)?;
    let value = serde_json::json!({
        "header": window.header,
        "events": window.events,
        "nextOffset": window.next_offset,
        "done": window.done,
        "torn": window.torn,
    });
    serde_json::to_string(&value).map_err(|error| napi::Error::from_reason(error.to_string()))
}

/// 规范 JSONL 文本（未压缩，DSH 导出用的交换格式）→ 会话 JSON 文本。
///
/// 与 session_from_log 只差输入形态：那边吃多帧 zstd，这边吃 headless 的纯文本。
/// 解析、序列化出口完全一致，所以两条输入必须产出一致的会话 JSON。
#[napi]
pub fn session_from_jsonl(text: String) -> napi::Result<String> {
    let parsed = session::parse(&text).map_err(napi::Error::from_reason)?;
    let value = serde_json::json!({ "header": parsed.header, "events": parsed.events });
    serde_json::to_string(&value).map_err(|error| napi::Error::from_reason(error.to_string()))
}

/// 会话 JSON 文本 → .sy 文档文本。
///
/// spin 为 true 时在 callout 上挂原始事件，可逐字节还原。
#[napi]
pub fn session_to_sy(
    session_json: String,
    spin: Option<bool>,
    assets: Option<String>,
) -> napi::Result<String> {
    let value: serde_json::Value = serde_json::from_str(&session_json)
        .map_err(|error| napi::Error::from_reason(error.to_string()))?;
    let header = value
        .get("header")
        .cloned()
        .unwrap_or(serde_json::Value::Null);
    let events = value
        .get("events")
        .and_then(|item| item.as_array())
        .cloned()
        .unwrap_or_default();
    let parsed = session::Session { header, events };
    let profile = if spin.unwrap_or(false) {
        render::Profile::Spin
    } else {
        render::Profile::Clean
    };
    let assets = assets.map(std::path::PathBuf::from);
    let document = render::document(&parsed, profile, assets.as_deref());
    serde_json::to_string_pretty(&document)
        .map_err(|error| napi::Error::from_reason(error.to_string()))
}

/// .sy 文档文本 → 会话 JSON 文本。
#[napi]
pub fn sy_to_session(sy: String) -> napi::Result<String> {
    let value: serde_json::Value =
        serde_json::from_str(&sy).map_err(|error| napi::Error::from_reason(error.to_string()))?;
    let (header, events) = render::restore(&value).map_err(napi::Error::from_reason)?;
    serde_json::to_string(&serde_json::json!({ "header": header, "events": events }))
        .map_err(|error| napi::Error::from_reason(error.to_string()))
}
