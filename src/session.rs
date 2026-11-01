//! 读 DSH 会话日志：多帧 zstd，解压后逐行 JSONL。
//!
//! 第 1 行是头（type: "session"），其余每行一个 SessionEvent。事件保持原样，
//! 拆字段就会漏 —— surfaceOp、sourceEventSeqs、ignorable、格式迁移留下的 seq0/time0
//! 都在事件里，而漏掉是不可见的。
//!
//! 两个入口：
//!   - read()：整份读进内存，给 CLI / 一次性转换用；
//!   - scan()：从字节偏移续读一批事件，给索引这类"只要窗口"的消费者用（内存与日志长度无关）。

use std::fs::File;
use std::io::{Read, Seek, SeekFrom};

use serde_json::Value;

/// zstd 帧魔数 0xFD2FB528 的小端字节序。
const FRAME_MAGIC: [u8; 4] = [0x28, 0xb5, 0x2f, 0xfd];

/// 一份会话：头 + 按序事件，全部保留原始 JSON。
pub struct Session {
    pub header: Value,
    pub events: Vec<Value>,
}

impl Session {
    /// 会话 id。
    pub fn id(&self) -> &str {
        self.header.get("id").and_then(Value::as_str).unwrap_or_default()
    }

    /// 头的 createdAt，用于派生稳定的块 id；缺失时用 0。
    pub fn created_at(&self) -> i64 {
        self.header.get("createdAt").and_then(Value::as_i64).unwrap_or(0)
    }
}

/// 读一个会话文件。
pub fn read(path: &str) -> Result<Session, String> {
    let bytes = std::fs::read(path).map_err(|error| format!("读取 {path} 失败: {error}"))?;
    let text = String::from_utf8(decode(&bytes)?).map_err(|error| format!("{path} 不是 UTF-8: {error}"))?;
    parse(&text)
}

/// 解压多帧 zstd。
///
/// DSH 按帧写日志，帧之间首尾相接。按结构逐帧切分并单独解码，
/// 不靠"找魔数"：魔数可能出现在压缩载荷里（概率非零），结构扫描不会误判。
pub fn decode(bytes: &[u8]) -> Result<Vec<u8>, String> {
    let (frames, _torn) = frame_ranges(bytes)?;
    let mut out = Vec::new();
    for (start, end) in frames.iter() {
        out.extend_from_slice(&decompress_frame(&bytes[*start..*end])?);
    }
    Ok(out)
}

// ---------------------------------------------------------------------------
// 帧结构扫描
// ---------------------------------------------------------------------------

/// 按 zstd 帧头结构推进，找出完整的帧区间 [start, end)。
///
/// 与 DSH session-persistence-jsonl 的 scanZstdFrames 同一套规则：
/// 读帧描述符（单段/字典/内容大小/校验和），再逐个 block 头推进到 last_block。
/// 尾部不足一帧时返回 torn 起点，调用方据此知道"写入中的 append 不算数"。
fn frame_ranges(bytes: &[u8]) -> Result<(Vec<(usize, usize)>, Option<usize>), String> {
    let mut frames = Vec::new();
    let mut offset = 0usize;
    while offset < bytes.len() {
        let start = offset;
        if bytes.len() - offset < 4 {
            return Ok((frames, Some(start)));
        }
        if bytes[offset..offset + 4] != FRAME_MAGIC {
            return Err(format!("字节 {offset} 处不是 zstd 帧头"));
        }
        offset += 4;
        if offset == bytes.len() {
            return Ok((frames, Some(start)));
        }
        let descriptor = bytes[offset];
        offset += 1;
        if descriptor & 0x18 != 0 {
            return Err(format!("帧头保留位被置位（字节 {}）", offset - 1));
        }
        let content_size_flag = descriptor >> 6;
        let single_segment = descriptor & 0x20 != 0;
        let checksum = descriptor & 0x04 != 0;
        let dictionary_flag = descriptor & 0x03;
        let dictionary_bytes = if dictionary_flag == 3 { 4 } else { dictionary_flag as usize };
        let content_size_bytes = if content_size_flag == 0 {
            if single_segment { 1 } else { 0 }
        } else {
            1usize << content_size_flag
        };
        let remaining = (if single_segment { 0 } else { 1 }) + dictionary_bytes + content_size_bytes;
        if bytes.len() - offset < remaining {
            return Ok((frames, Some(start)));
        }
        offset += remaining;

        loop {
            if bytes.len() - offset < 3 {
                return Ok((frames, Some(start)));
            }
            let header = bytes[offset] as u32 | (bytes[offset + 1] as u32) << 8 | (bytes[offset + 2] as u32) << 16;
            offset += 3;
            let last_block = header & 1 != 0;
            let block_type = (header >> 1) & 0x03;
            let block_size = (header >> 3) as usize;
            if block_type == 0x03 {
                return Err(format!("保留块类型（字节 {}）", offset - 3));
            }
            let payload = if block_type == 0x01 { 1 } else { block_size };
            if bytes.len() - offset < payload {
                return Ok((frames, Some(start)));
            }
            offset += payload;
            if last_block {
                break;
            }
        }
        if checksum {
            if bytes.len() - offset < 4 {
                return Ok((frames, Some(start)));
            }
            offset += 4;
        }
        frames.push((start, offset));
    }
    Ok((frames, None))
}

/// 解压一个完整的 zstd 帧。
fn decompress_frame(frame: &[u8]) -> Result<Vec<u8>, String> {
    let mut decoder = ruzstd::StreamingDecoder::new(frame)
        .map_err(|error| format!("zstd 解码器初始化失败: {error}"))?;
    let mut out = Vec::new();
    decoder
        .read_to_end(&mut out)
        .map_err(|error| format!("帧解压失败: {error}"))?;
    Ok(out)
}

// ---------------------------------------------------------------------------
// 流式窗口扫描
// ---------------------------------------------------------------------------

/// 一次扫描窗口的结果。
pub struct ScanWindow {
    /// 会话头；只有从 0 开始扫时才拿得到。
    pub header: Option<Value>,
    /// 本窗口解析出的事件（原始 JSON，未加工）。
    pub events: Vec<Value>,
    /// 下次续读的字节偏移：最后一个完整帧的末尾。
    pub next_offset: u64,
    /// 本窗口是否已经扫到文件尾且没有更多内容。
    pub done: bool,
    /// 文件尾有不完整的帧（写入中的 append），本次不处理。
    pub torn: bool,
}

/// 从字节偏移续读一批事件。
///
/// 每次只保留窗口内的事件，其余行解析完就丢，所以进程内存与会话总长度无关。
/// 窗口只在帧边界处收口：一帧内的行全部处理完，避免"读到一半停下"导致下次漏事件。
///
/// 参数 path 是日志绝对路径；from_offset 必须是帧边界（0 表示从头）；
/// limit 是期望的事件上限，一帧超限时整帧返回，所以实际可能略多。
pub fn scan(path: &str, from_offset: u64, limit: usize) -> Result<ScanWindow, String> {
    let mut file = File::open(path).map_err(|error| format!("打开 {path} 失败: {error}"))?;
    let total = file
        .metadata()
        .map_err(|error| format!("读取 {path} 元数据失败: {error}"))?
        .len();
    if from_offset > total {
        return Err(format!("{path}: 续读偏移 {from_offset} 超过文件长度 {total}（日志被截断？）"));
    }
    file.seek(SeekFrom::Start(from_offset))
        .map_err(|error| format!("{path}: 定位到 {from_offset} 失败: {error}"))?;
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes)
        .map_err(|error| format!("{path} 读取失败: {error}"))?;

    let (frames, torn_start) = frame_ranges(&bytes)?;
    let mut header: Option<Value> = None;
    let mut events: Vec<Value> = Vec::new();
    let mut next_offset = from_offset;
    let mut line_buffer: Vec<u8> = Vec::new();

    for (start, end) in frames {
        let plain = decompress_frame(&bytes[start..end])?;
        let chunk: Vec<u8> = if line_buffer.is_empty() {
            plain
        } else {
            let mut merged = std::mem::take(&mut line_buffer);
            merged.extend_from_slice(&plain);
            merged
        };
        let mut from = 0usize;
        while let Some(newline) = chunk[from..].iter().position(|byte| *byte == b'\n') {
            let line = &chunk[from..from + newline];
            from += newline + 1;
            if line.is_empty() {
                continue;
            }
            let value: Value = serde_json::from_slice(line)
                .map_err(|error| format!("第 {} 行不是合法 JSON: {error}", events.len() + 1))?;
            if header.is_none() && from_offset == 0 && events.is_empty() {
                header = Some(value);
                continue;
            }
            events.push(value);
        }
        line_buffer = chunk[from..].to_vec();
        next_offset = from_offset + end as u64;
        if events.len() >= limit {
            break;
        }
    }

    let reached_end = next_offset >= total;
    Ok(ScanWindow {
        header,
        events,
        next_offset,
        done: reached_end || torn_start.is_some(),
        torn: torn_start.is_some(),
    })
}

/// 逐行解析 JSONL：第一行是头，其余是事件。
pub fn parse(text: &str) -> Result<Session, String> {
    let mut header: Option<Value> = None;
    let mut events = Vec::new();
    for (number, line) in text.split('\n').enumerate() {
        if line.trim().is_empty() {
            continue;
        }
        let value: Value = serde_json::from_str(line)
            .map_err(|error| format!("第 {} 行不是 JSON: {error}", number + 1))?;
        if header.is_none() {
            header = Some(value);
        } else {
            events.push(value);
        }
    }
    Ok(Session { header: header.ok_or("会话文件为空")?, events })
}
