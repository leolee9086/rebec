//! 各语言的词法器。
//!
//! chroma 里有两百多个词法器，这里按实际需要逐个补，每补一个都用 renderprobe
//! 对照 Go 版验证，不靠猜。目前一个都还没补，全部回落到 Fallback（纯文本），
//! 也就是缩进代码块、没有语言、以及认不得的语言都是对的，但 ``go``、``js`` 这类
//! 会少掉具体的 token span。

use super::Lexer;

/// 按名字或别名取词法器。
///
/// chroma 的查表规则比这个复杂（别名、文件名、MIME 等），但我们只需要语言名。
pub fn by_name(language: &str) -> Option<Box<dyn Lexer>> {
    let _ = language;
    None
}
