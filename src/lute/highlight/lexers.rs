//! 各语言的词法器。
//!
//! chroma 有两百多个词法器，这里按实际需要逐个补，每补一个都用 renderprobe
//! 对照 Go 版验证。目前实现了 `go` 和 `js`，其他语言回落到 Fallback（纯文本）。
//!
//! 写词法器时要注意两点：
//! 1. chroma 的 Coalesce 会把相邻同类型 token 合并，所以连续空白应该一次吐出来；
//! 2. **不是所有语言的空白都会包 span**，Go 的空白是 `w`（Whitespace），
//!    JS 的空白就是普通文本、不包 span。这种差别必须按语言分别处理。

use super::{Lexer, TokenType, TEXT};

/// 按名字或别名取词法器。
///
/// chroma 的查表规则包括语言名、别名、文件名、MIME，这里只覆盖语言名与常见别名。
pub fn by_name(language: &str) -> Option<Box<dyn Lexer>> {
    match language.to_ascii_lowercase().as_str() {
        "go" | "golang" => Some(Box::new(GoLexer)),
        "js" | "javascript" => Some(Box::new(JsLexer)),
        _ => None,
    }
}

// ---------- 通用扫描辅助 ----------

fn is_ident_start(byte: u8) -> bool {
    byte.is_ascii_alphabetic() || byte == b'_' || byte >= 0x80
}

fn is_ident_continue(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_' || byte >= 0x80
}

fn scan_ident(bytes: &[u8], mut index: usize) -> usize {
    while index < bytes.len() && is_ident_continue(bytes[index]) {
        index += 1;
    }
    index
}

/// 扫一段数字，区分整数与浮点。
fn scan_number(bytes: &[u8], mut index: usize) -> (usize, bool) {
    let mut float = false;
    while index < bytes.len() {
        let byte = bytes[index];
        if byte.is_ascii_digit() || byte == b'_' {
            index += 1;
        } else if byte == b'.' && !float {
            float = true;
            index += 1;
        } else if (byte == b'e' || byte == b'E') && index + 1 < bytes.len() {
            float = true;
            index += 2;
        } else {
            break;
        }
    }
    (index, float)
}

fn scan_line_comment(bytes: &[u8], mut index: usize) -> usize {
    while index < bytes.len() && bytes[index] != b'\n' {
        index += 1;
    }
    if index < bytes.len() {
        index += 1;
    }
    index
}

fn scan_block_comment(bytes: &[u8], mut index: usize) -> usize {
    index += 2;
    while index + 1 < bytes.len() {
        if bytes[index] == b'*' && bytes[index + 1] == b'/' {
            return index + 2;
        }
        index += 1;
    }
    bytes.len()
}

fn scan_string(bytes: &[u8], mut index: usize, quote: u8) -> usize {
    index += 1;
    while index < bytes.len() {
        let byte = bytes[index];
        if byte == b'\\' && quote != b'`' {
            index += 2;
            continue;
        }
        if byte == quote {
            return index + 1;
        }
        index += 1;
    }
    bytes.len()
}

// ---------- Go ----------

struct GoLexer;

const GO_KEYWORDS: &[&str] = &[
    "break", "case", "chan", "const", "continue", "default", "defer", "else", "fallthrough",
    "for", "func", "go", "goto", "if", "import", "interface", "map", "package", "range",
    "return", "select", "struct", "switch", "type", "var",
];

const GO_TYPES: &[&str] = &[
    "bool", "byte", "complex64", "complex128", "error", "float32", "float64", "int", "int8",
    "int16", "int32", "int64", "rune", "string", "uint", "uint8", "uint16", "uint32",
    "uint64", "uintptr",
];

const GO_CONSTS: &[&str] = &["true", "false", "iota", "nil"];

const GO_BUILTINS: &[&str] = &[
    "append", "cap", "close", "complex", "copy", "delete", "imag", "len", "make", "new",
    "panic", "print", "println", "real", "recover",
];

impl Lexer for GoLexer {
    fn first_alias(&self) -> &'static str {
        "go"
    }

    fn tokenise(&self, code: &str) -> Vec<(TokenType, String)> {
        let bytes = code.as_bytes();
        let mut out: Vec<(TokenType, String)> = Vec::new();
        let mut index = 0usize;
        while index < bytes.len() {
            let start = index;
            let byte = bytes[index];
            let token: TokenType = if byte.is_ascii_whitespace() {
                while index < bytes.len() && bytes[index].is_ascii_whitespace() {
                    index += 1;
                }
                "w"
            } else if byte == b'/' && bytes.get(index + 1) == Some(&b'/') {
                index = scan_line_comment(bytes, index);
                "c1"
            } else if byte == b'/' && bytes.get(index + 1) == Some(&b'*') {
                index = scan_block_comment(bytes, index);
                "cm"
            } else if byte == b'"' || byte == b'\'' || byte == b'`' {
                index = scan_string(bytes, index, byte);
                "s"
            } else if byte.is_ascii_digit() {
                let (end, float) = scan_number(bytes, index);
                index = end;
                if float {
                    "mf"
                } else {
                    "mi"
                }
            } else if is_ident_start(byte) {
                let end = scan_ident(bytes, index);
                let word = &code[index..end];
                let followed_by_paren = bytes.get(end) == Some(&b'(');
                index = end;
                if GO_KEYWORDS.contains(&word) {
                    "kd"
                } else if GO_TYPES.contains(&word) {
                    "kt"
                } else if GO_CONSTS.contains(&word) {
                    "kc"
                } else if GO_BUILTINS.contains(&word) {
                    "nb"
                } else if followed_by_paren {
                    "nf"
                } else {
                    "nx"
                }
            } else if byte == b'.'
                && bytes.get(index + 1) == Some(&b'.')
                && bytes.get(index + 2) == Some(&b'.')
            {
                // Go 的 ... 是运算符，单个 . 是标点
                index += 3;
                "o"
            } else if b"()[]{},;.".contains(&byte) {
                index += 1;
                "p"
            } else {
                while index < bytes.len()
                    && !bytes[index].is_ascii_whitespace()
                    && !is_ident_start(bytes[index])
                    && !bytes[index].is_ascii_digit()
                    && !b"()[]{},;.\"'`".contains(&bytes[index])
                {
                    index += 1;
                }
                if index == start {
                    index += 1;
                }
                "o"
            };
            out.push((token, code[start..index].to_string()));
        }
        out
    }
}

// ---------- JavaScript ----------

struct JsLexer;

const JS_KEYWORDS: &[&str] = &[
    "var", "let", "const", "function", "return", "if", "else", "for", "while", "do", "switch",
    "case", "break", "continue", "new", "delete", "typeof", "instanceof", "in", "of", "this",
    "class", "extends", "super", "try", "catch", "finally", "throw", "yield", "await", "async",
    "import", "export", "from", "default",
];

const JS_CONSTS: &[&str] = &["true", "false", "null", "undefined", "NaN", "Infinity"];

impl Lexer for JsLexer {
    fn first_alias(&self) -> &'static str {
        "js"
    }

    fn tokenise(&self, code: &str) -> Vec<(TokenType, String)> {
        let bytes = code.as_bytes();
        let mut out: Vec<(TokenType, String)> = Vec::new();
        let mut index = 0usize;
        while index < bytes.len() {
            let start = index;
            let byte = bytes[index];
            let token: TokenType = if byte.is_ascii_whitespace() {
                // JS 词法器没有空白规则，空白归普通文本，不包 span
                while index < bytes.len() && bytes[index].is_ascii_whitespace() {
                    index += 1;
                }
                TEXT
            } else if byte == b'/' && bytes.get(index + 1) == Some(&b'/') {
                index = scan_line_comment(bytes, index);
                "c1"
            } else if byte == b'/' && bytes.get(index + 1) == Some(&b'*') {
                index = scan_block_comment(bytes, index);
                "cm"
            } else if byte == b'"' || byte == b'\'' || byte == b'`' {
                index = scan_string(bytes, index, byte);
                match byte {
                    b'"' => "s2",
                    b'\'' => "s1",
                    _ => "sb",
                }
            } else if byte.is_ascii_digit() {
                let (end, float) = scan_number(bytes, index);
                index = end;
                if float {
                    "mf"
                } else {
                    "mi"
                }
            } else if is_ident_start(byte) {
                let end = scan_ident(bytes, index);
                let word = &code[index..end];
                index = end;
                if JS_KEYWORDS.contains(&word) {
                    "kd"
                } else if JS_CONSTS.contains(&word) {
                    "kc"
                } else {
                    "nx"
                }
            } else if b"()[]{},;.".contains(&byte) {
                index += 1;
                "p"
            } else {
                while index < bytes.len()
                    && !bytes[index].is_ascii_whitespace()
                    && !is_ident_start(bytes[index])
                    && !bytes[index].is_ascii_digit()
                    && !b"()[]{},;.\"'`".contains(&bytes[index])
                {
                    index += 1;
                }
                if index == start {
                    index += 1;
                }
                "o"
            };
            out.push((token, code[start..index].to_string()));
        }
        out
    }
}
