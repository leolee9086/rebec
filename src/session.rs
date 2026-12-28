//! 读 DSH 会话日志：多帧 zstd，解压后逐行 JSONL。
//!
//! 第 1 行是头（type: "session"），其余每行一个 SessionEvent。事件保持原样，
//! 拆字段就会漏 —— surfaceOp、sourceEventSeqs、ignorable、格式迁移留下的 seq0/time0
//! 都在事件里，而漏掉是不可见的。
//!
//! 两个入口：
//!   - read()：整份读进内存，给 CLI / 一次性转换用；
//!   - scan()：从字节偏移上一批一批地续读，给索引这类"只要窗口"的消费者用。
//!     scan 每次只读到凑够 limit 条事件为止，不会把剩余文件全读进来。

use std::fs::File;
use std::io::{Read, Seek, SeekFrom};

mod record;
pub use record::Record;
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// zstd 帧魔数 0xFD2FB528 的小端字节序。
const FRAME_MAGIC: [u8; 4] = [0x28, 0xb5, 0x2f, 0xfd];

/// 一次续读的字节块大小。比多数帧大，又不会为小帧撑出过多缓冲。
const READ_CHUNK: usize = 1 << 20;

/// 一份会话：头 + 按序事件，全部保留原始 JSON。
#[derive(Serialize, Deserialize)]
pub struct Session {
    pub header: Record,
    pub events: Vec<Record>,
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

/// 一次扫描窗口的结果。
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScanWindow {
    /// 会话头；只有从 0 开始扫时才拿得到。
    pub header: Option<Record>,
    /// 本窗口解析出的事件（原始 JSON，未加工）。
    pub events: Vec<Record>,
    /// 下次续读的字节偏移：最后一个完整帧的末尾。
    pub next_offset: u64,
    /// 本窗口是否已经扫到文件尾（或只剩不完整的 append）。
    pub done: bool,
    /// 文件尾有不完整的帧或半行（写入中的 append），本次不处理。
    pub torn: bool,
}

/// 处理一个帧的明文：按换行切行、解析 JSON、按 header/事件归类。
///
/// 返回本帧剩余的不完整行（跨帧延续），由调用方带进下一帧。
fn consume_plaintext(
    plain: Vec<u8>,
    line_buffer: &mut Vec<u8>,
    header: &mut Option<Record>,
    events: &mut Vec<Record>,
    first_line_is_header: bool,
) -> Result<(), String> {
    let chunk: Vec<u8> = if line_buffer.is_empty() {
        plain
    } else {
        let mut merged = std::mem::take(line_buffer);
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
        let value = Record::parse(line)
            .map_err(|error| format!("事件行不是合法 JSON: {error}"))?;
        if header.is_none() && first_line_is_header {
            *header = Some(value);
            continue;
        }
        events.push(value);
    }
    *line_buffer = chunk[from..].to_vec();
    Ok(())
}

/// 从字节偏移续读一批事件。
///
/// 每次只读到凑够 limit 条事件为止（一帧超限时整帧读完再收口），
/// 所以读取量与窗口大小成正比，与会话总长度无关。
///
/// 参数 path 是日志绝对路径；from_offset 必须是上次返回的 next_offset（0 表示从头）；
/// limit 是期望的事件上限。下一个窗口从返回的 next_offset 继续。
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

    let mut buffer: Vec<u8> = Vec::new();
    let mut cursor: usize = 0;
    let mut base: u64 = from_offset;
    let mut eof = false;
    let mut header = None;
    let mut events = Vec::new();
    let mut line_buffer: Vec<u8> = Vec::new();

    loop {
        if !eof {
            let mut chunk = vec![0u8; READ_CHUNK];
            let read = file
                .read(&mut chunk)
                .map_err(|error| format!("{path} 读取失败: {error}"))?;
            if read == 0 {
                eof = true;
            } else {
                buffer.extend_from_slice(&chunk[..read]);
            }
        }

        // frames 的偏移是相对 scan_base 的:循环内 cursor 会前进,不能拿它当基准。
        let scan_base = cursor;
        let (frames, torn_at) = frame_ranges(&buffer[scan_base..])?;
        for (start, end) in frames {
            let abs_start = scan_base + start;
            let abs_end = scan_base + end;
            let plain = decompress_frame(&buffer[abs_start..abs_end])?;
            consume_plaintext(
                plain,
                &mut line_buffer,
                &mut header,
                &mut events,
                from_offset == 0,
            )?;
            cursor = abs_end;
            // 若同一帧末尾留着半条记录，不能把续读游标移过它。
            if events.len() >= limit && line_buffer.is_empty() {
                let next = base + cursor as u64;
                return Ok(ScanWindow {
                    header,
                    events,
                    next_offset: next,
                    done: next >= total && torn_at.is_none(),
                    // 本窗在完整帧上收口。缓冲区末尾不是文件末尾，残帧只在 EOF 判定。
                    torn: false,
                });
            }
        }

        if eof {
            let next = base + cursor as u64;
            return Ok(ScanWindow {
                header,
                events,
                next_offset: next,
                done: true,
                torn: torn_at.is_some() || !line_buffer.is_empty(),
            });
        }

        if cursor > 0 {
            buffer.drain(..cursor);
            base += cursor as u64;
            cursor = 0;
        }
    }
}

/// 逐行解析 JSONL：第一行是头，其余是事件。
pub fn parse(text: &str) -> Result<Session, String> {
    let mut header = None;
    let mut events = Vec::new();
    for (number, line) in text.split('\n').enumerate() {
        if line.trim().is_empty() {
            continue;
        }
        let value = Record::parse(line.as_bytes())
            .map_err(|error| format!("第 {} 行不是 JSON: {error}", number + 1))?;
        if header.is_none() {
            header = Some(value);
        } else {
            events.push(value);
        }
    }
    Ok(Session { header: header.ok_or("会话文件为空")?, events })
}

#[cfg(test)]
mod tests {
    use super::{consume_plaintext, parse};

    #[test]
    fn split_utf16_escape_keeps_the_record() {
        let mut rest = Vec::new();
        let mut header = None;
        let mut events = Vec::new();
        let chunks: &[&[u8]] = &[
            br#"{"id":"s","note":"\ud"#,
            br#"800"}
{"text":"a\ud83"#,
            br#"d\nend"}
"#,
        ];
        for chunk in chunks {
            consume_plaintext(chunk.to_vec(), &mut rest, &mut header, &mut events, true).unwrap();
        }
        assert!(rest.is_empty());
        assert_eq!(events.len(), 1);
        assert_eq!(events[0]["text"], "a\\ud83d\nend");
        assert_eq!(serde_json::to_string(&events[0]).unwrap(), r#"{"text":"a\ud83d\nend"}"#);
        assert_eq!(header.unwrap()["note"], r"\ud800");
    }

    #[test]
    fn literal_slashes_pairs_and_lone_units_are_distinct() {
        let line = r#"["\uD83D\uDE00","\\ud83d","\uD800\uD83D\uDE00","\uDC00\u0041","\uD800\\n","\uD800\n","\uD800\uD800"]"#;
        let session = parse(&format!("{{}}\n{line}")).unwrap();
        let event = &session.events[0];
        assert_eq!(**event, serde_json::json!([
            "😀", r"\ud83d", r"\uD800😀", r"\uDC00A", r"\uD800\n", "\\uD800\n", r"\uD800\uD800"
        ]));
        assert_eq!(serde_json::to_string(event).unwrap(), line);
    }

    #[test]
    fn rejects_broken_json_even_after_a_surrogate() {
        for line in [r#""\uD83""#, r#""\uD83D\uZZZZ""#, r#""\ud800\x""#, r#"{"k":"\ud800""#] {
            let err = parse(&format!("{{}}\n{line}")).err().unwrap();
            assert!(err.contains("第 2 行"), "{err}");
        }
    }
}
