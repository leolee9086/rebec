//! HTML 转义与 URL 编解码，逐函数对照 Lute 的 `html/escape_encode.go`。
//!
//! 注意 `escape_html` 只转四个字符（`&` `<` `>` `"`），**不转单引号**，
//! 引号用 `&quot;`。这和 Lute `escape.go` 里那张 `&#34;`/`&#39;` 的表不是一回事。
//! 实测：把这里改成 `&#34;` 会让四个渲染器全线退步一千多条，别试。
//!
//! `unescape_html_str` 还没做：它需要完整的 HTML 实体表（Lute 的 `html/entity.go`
//! 有 101 KB）。等实体表导出来再补。

/// 属性值里的换行转义，对应 Lute 的 `editor.IALValEscNewLine`。
pub const IAL_VAL_ESC_NEWLINE: &str = "_esc_newline_";

/// 对应 `EscapeHTML`：把 `&` `<` `>` `"` `'` 换成实体。
pub fn escape_html(tokens: &[u8]) -> Vec<u8> {
    // Go 版是延迟初始化，没命中就不分配。这里照做。
    if !tokens
        .iter()
        .any(|byte| matches!(byte, b'&' | b'<' | b'>' | b'"'))
    {
        return tokens.to_vec();
    }
    let mut out = Vec::with_capacity(tokens.len() + 128);
    for &byte in tokens {
        match byte {
            b'&' => out.extend_from_slice(b"&amp;"),
            b'<' => out.extend_from_slice(b"&lt;"),
            b'>' => out.extend_from_slice(b"&gt;"),
            b'"' => out.extend_from_slice(b"&quot;"),
            _ => out.push(byte),
        }
    }
    out
}

/// 对应 `EscapeHTMLStr`。
pub fn escape_html_str(text: &str) -> String {
    String::from_utf8_lossy(&escape_html(text.as_bytes())).into_owned()
}

/// 对应 `EscapeAttrVal`：转义 + 换行与花括号的特殊编码。
pub fn escape_attr_val(text: &str) -> String {
    let escaped = escape_html_str(text);
    escaped
        .replace('\n', IAL_VAL_ESC_NEWLINE)
        .replace('{', "&#123;")
        .replace('}', "&#125;")
}

/// 对应 `UnescapeAttrVal` 里不依赖实体表的那部分。
///
/// 完整的反转义要处理所有 HTML 实体，等实体表导出来再补。
pub fn unescape_attr_val_partial(text: &str) -> String {
    text.replace(IAL_VAL_ESC_NEWLINE, "\n")
        .replace("&#123;", "{")
        .replace("&#125;", "}")
}

/// 解出一个字符与它的字节长度，对应 Go 的 `utf8.DecodeRune`。
///
/// 无效序列返回 `(0xFFFD, 1)`——和 Go 一样。
fn decode_rune(bytes: &[u8]) -> (u32, usize) {
    let first = match bytes.first() {
        Some(byte) => *byte,
        None => return (0xFFFD, 1),
    };
    if first < 0x80 {
        return (first as u32, 1);
    }
    let limit = std::cmp::min(4, bytes.len());
    match std::str::from_utf8(&bytes[..limit]) {
        Ok(text) => match text.chars().next() {
            Some(ch) => (ch as u32, ch.len_utf8()),
            None => (0xFFFD, 1),
        },
        Err(error) => {
            let valid = error.valid_up_to();
            if valid > 0 {
                let text = std::str::from_utf8(&bytes[..valid]).unwrap_or("");
                match text.chars().next() {
                    Some(ch) => (ch as u32, ch.len_utf8()),
                    None => (0xFFFD, 1),
                }
            } else {
                (0xFFFD, 1)
            }
        }
    }
}

fn is_hex_digit(byte: u8) -> bool {
    byte.is_ascii_hexdigit()
}

fn token_to_upper(byte: u8) -> u8 {
    if byte.is_ascii_lowercase() {
        byte - b'a' + b'A'
    } else {
        byte
    }
}

fn unhex(byte: u8) -> u8 {
    match byte {
        b'0'..=b'9' => byte - b'0',
        b'a'..=b'f' => byte - b'a' + 10,
        b'A'..=b'F' => byte - b'A' + 10,
        _ => byte, // Go 版这里会 panic；调用前都已确认是 hex
    }
}

/// 对应 `EncodeDestination`：百分号编码，不重复编码已经编过的。
fn is_allowed(byte: u8) -> bool {
    matches!(byte,
        b'!' | b'#' | b'$' | b'&' | b'\'' | b'(' | b')' | b'*' | b'+' | b',' | b'-' | b'.'
        | b'/' | b'0'..=b'9' | b':' | b';' | b'=' | b'?' | b'@'
        | b'A'..=b'Z' | b'_' | b'a'..=b'z' | b'~')
}

pub fn encode_destination(raw_url: &[u8]) -> Vec<u8> {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    let mut out = Vec::with_capacity(raw_url.len() * 3 + 16);
    let mut i = 0usize;
    while i < raw_url.len() {
        let (rune, rune_len) = decode_rune(&raw_url[i..]);
        if rune >= 0x80 {
            // 非 ASCII：逐字节编码
            for byte in raw_url[i..i + rune_len].iter() {
                out.push(b'%');
                out.push(HEX[((byte >> 4) & 0xF) as usize]);
                out.push(HEX[(byte & 0xF) as usize]);
            }
        } else if rune == b'%' as u32 {
            // Lute 这里是 i+2 < len（严格小于），照抄
            if i + 2 < raw_url.len()
                && is_hex_digit(raw_url[i + 1])
                && is_hex_digit(raw_url[i + 2])
            {
                out.push(b'%');
                out.push(token_to_upper(raw_url[i + 1]));
                out.push(token_to_upper(raw_url[i + 2]));
                i += 2;
            } else {
                out.push(b'%');
                out.push(b'2');
                out.push(b'5');
            }
        } else if !is_allowed(rune as u8) {
            out.push(b'%');
            out.push(HEX[((rune >> 4) & 0xF) as usize]);
            out.push(HEX[(rune & 0xF) as usize]);
        } else {
            out.push(rune as u8);
        }
        i += rune_len;
    }
    out
}

/// 对应 Go 的 `advance`：取下一个字节（可能是 %XX 编码的）。
fn advance(bytes: &[u8], pos: usize) -> (u8, usize) {
    if pos >= bytes.len() {
        return (0, bytes.len() + 1);
    }
    if bytes[pos] != b'%' {
        return (bytes[pos], pos + 1);
    }
    if pos + 2 < bytes.len() && is_hex_digit(bytes[pos + 1]) && is_hex_digit(bytes[pos + 2]) {
        return (
            (unhex(bytes[pos + 1]) << 4) | unhex(bytes[pos + 2]),
            pos + 3,
        );
    }
    (b'%', pos + 1)
}

/// 对应 `DecodeDestination`：百分号解码，无效序列原样保留、无效 UTF-8 换成 U+FFFD。
pub fn decode_destination(raw_url: &[u8]) -> Vec<u8> {
    const REPLACEMENT: &[u8] = b"\xEF\xBF\xBD";
    let mut out: Vec<u8> = Vec::with_capacity(raw_url.len());
    let mut i = 0usize;
    'outer: while i < raw_url.len() {
        let (rune, rune_len) = decode_rune(&raw_url[i..]);
        if rune == b'%' as u32
            && i + 2 < raw_url.len()
            && is_hex_digit(raw_url[i + 1])
            && is_hex_digit(raw_url[i + 2])
        {
            let byte = (unhex(raw_url[i + 1]) << 4) | unhex(raw_url[i + 2]);
            if byte < 0x80 {
                out.push(byte);
                i += 3;
                continue;
            }
            let extra = if byte & 0xE0 == 0xC0 {
                1
            } else if byte & 0xF0 == 0xE0 {
                2
            } else if byte & 0xF8 == 0xF0 {
                3
            } else {
                0
            };
            if extra == 0 {
                out.extend_from_slice(REPLACEMENT);
                i += 3;
                continue;
            }
            let mut sequence = vec![byte];
            let mut j = i + 3;
            for _ in 0..extra {
                let (next, next_pos) = advance(raw_url, j);
                if next_pos > raw_url.len() || next & 0xC0 != 0x80 {
                    out.extend_from_slice(REPLACEMENT);
                    i += 3;
                    continue 'outer;
                }
                sequence.push(next);
                j = next_pos;
            }
            match std::str::from_utf8(&sequence) {
                Ok(text) => out.extend_from_slice(text.as_bytes()),
                Err(_) => out.extend_from_slice(REPLACEMENT),
            }
            i = j;
            continue;
        }
        // 有效 rune 原样写出；无效字节写 U+FFFD
        if rune == 0xFFFD && rune_len == 1 {
            out.extend_from_slice(REPLACEMENT);
        } else {
            out.extend_from_slice(&raw_url[i..i + rune_len]);
        }
        i += rune_len;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::{decode_destination, encode_destination, escape_attr_val, escape_html_str};

    #[test]
    fn escapes_four_chars_only() {
        // 单引号不转，双引号两个都要转
        assert_eq!(
            escape_html_str("a<b>&\"c\"'"),
            "a&lt;b&gt;&amp;&quot;c&quot;'"
        );
        assert_eq!(escape_html_str("plain"), "plain");
    }

    #[test]
    fn escapes_attr_val() {
        assert_eq!(escape_attr_val("a\nb{c}"), "a_esc_newline_b&#123;c&#125;");
    }

    #[test]
    fn encodes_destination() {
        assert_eq!(encode_destination(b"a b"), b"a%20b");
        assert_eq!(encode_destination("中".as_bytes()), b"%E4%B8%AD");
        assert_eq!(encode_destination(b"a%20b"), b"a%20b");
    }

    #[test]
    fn decodes_destination() {
        assert_eq!(decode_destination(b"a%20b"), b"a b");
        assert_eq!(decode_destination(b"%E4%B8%AD"), "中".as_bytes());
    }
}
