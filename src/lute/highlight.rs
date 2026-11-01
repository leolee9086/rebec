//! 代码块语法高亮，对应 Lute 用的 chroma。
//!
//! 参照是 Go 版 Lute 1.7.9 的 render/code_block_html_render.go。结构已实测确认：
//!
//! ```text
//! <pre><code class="language-go highlight-chroma">
//!   <span class="highlight-line"><span class="highlight-cl">TOKENS\n</span></span>
//!   …每行一组
//! </code></pre>
//! ```
//!
//! - 没有语言时只写 `class="highlight-chroma"`；
//! - 认得这门语言时，语言名会被替换成 lexer 的第一个别名；
//! - 认不得的语言走 Fallback（整段当一个文本 token），但语言名保持原样；
//! - 转义用的是 chroma 自己的规则，和 Lute 别处的 EscapeHTML 不一样：
//!   `"` → `&#34;`、`'` → `&#39;`、`&` → `&amp;`、`<` → `&lt;`、`>` → `&gt;`。
//!
//! 词法器（lexer）是分阶段补的：目前只有 Fallback（纯文本），也就是缩进代码块、
//! 没有语言、以及认不得的语言这三种情况。具体语言的词法分析见 `lexers` 模块，
//! 每补一个都要用 renderprobe 对照 Go 版验证。

pub mod lexers;

/// chroma 的 token 类型名。只需要覆盖我们真正会产出的那些。
pub type TokenType = &'static str;

/// 文本 token：chroma 不给它包 span。
pub const TEXT: TokenType = "";

/// 词法器。
pub trait Lexer {
    /// lexer 的第一个别名，对应 `lexer.Config().Aliases[0]`。
    fn first_alias(&self) -> &'static str;
    /// 把源码切成 token；token 之间同类型的会先合并（chroma 的 Coalesce）。
    fn tokenise(&self, code: &str) -> Vec<(TokenType, String)>;
}

/// Fallback：整段就是一个文本 token，不做任何切分。
pub struct FallbackLexer;

impl Lexer for FallbackLexer {
    fn first_alias(&self) -> &'static str {
        "fallback"
    }

    fn tokenise(&self, code: &str) -> Vec<(TokenType, String)> {
        vec![(TEXT, code.to_string())]
    }
}

/// 高亮结果。
pub struct Highlighted {
    /// 写进 `class="language-…"` 的语言名（可能被 lexer 别名替换过）。
    pub language: String,
    /// code 标签内部的 HTML。
    pub html: String,
}

/// 按 chroma 的规则转义。
fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 16);
    for ch in text.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&#34;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(ch),
        }
    }
    out
}

/// 按语言取词法器；认不得就返回 None（调用方回落到 Fallback）。
pub fn lexer_for(language: &str) -> Option<Box<dyn Lexer>> {
    lexers::by_name(language)
}

/// 把 token 流排成 chroma 带类的 HTML：每行一组 line/cl 包装。
fn format(tokens: &[(TokenType, String)]) -> String {
    let mut out = String::new();
    // 当前行是否已经开了包装
    let mut line_open = false;
    let open_line = |out: &mut String| {
        out.push_str("<span class=\"highlight-line\"><span class=\"highlight-cl\">");
    };
    let close_line = |out: &mut String| {
        out.push_str("</span></span>");
    };

    for (token_type, value) in tokens {
        // 每个 token 自己就是一整段，因为 Coalesce 已经合并过
        let mut rest = value.as_str();
        while !rest.is_empty() {
            let (segment, tail) = match rest.find('\n') {
                Some(index) => (&rest[..=index], &rest[index + 1..]),
                None => (rest, ""),
            };
            if !line_open {
                open_line(&mut out);
                line_open = true;
            }
            if token_type.is_empty() {
                out.push_str(&escape(segment));
            } else {
                out.push_str(&format!(
                    "<span class=\"highlight-{token_type}\">{}</span>",
                    escape(segment)
                ));
            }
            if segment.ends_with('\n') {
                close_line(&mut out);
                line_open = false;
            }
            rest = tail;
        }
    }

    if line_open {
        close_line(&mut out);
    }
    // 空代码块也要有一行，chroma 会在末尾补换行
    if out.is_empty() {
        open_line(&mut out);
        out.push('\n');
        close_line(&mut out);
    }
    out
}

/// 对一个代码块做高亮，对应 highlightChroma。
///
/// 调用方要自己保证：语言不在 NoHighlight 列表里、且开了 CodeSyntaxHighlight。
pub fn highlight(code: &str, language: &str) -> Highlighted {
    // chroma 的 Tokenise 会先 EnsureNL：末尾没换行就补一个
    let mut source = code.to_string();
    if !source.ends_with('\n') {
        source.push('\n');
    }

    let (resolved, tokens) = match lexer_for(language) {
        Some(lexer) => (lexer.first_alias().to_string(), lexer.tokenise(&source)),
        None => (language.to_string(), FallbackLexer.tokenise(&source)),
    };

    Highlighted {
        language: resolved,
        html: format(&tokens),
    }
}
