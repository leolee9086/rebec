//! 渲染选项，逐字段对齐 Lute 的 `render.Options`，外加术语修正。
//!
//! 解析选项在 [`crate::md::Options`]，这里放的是「解析完之后怎么渲染」的开关。
//! Vditor 的 `setLute` 调的二十来个 `Set*` 全部落在这一层。

use std::collections::HashMap;
use std::sync::OnceLock;

/// 术语表（小写 key → 正确写法），从 `render/term_typographer.go` 抄出来。
const TERMS_TSV: &str = include_str!("terms.tsv");

/// 默认术语表。
pub fn terms() -> &'static HashMap<&'static str, &'static str> {
    static TERMS: OnceLock<HashMap<&'static str, &'static str>> = OnceLock::new();
    TERMS.get_or_init(|| {
        TERMS_TSV
            .lines()
            .filter_map(|line| {
                let mut parts = line.splitn(2, ':');
                let key = parts.next()?;
                let value = parts.next()?;
                if key.is_empty() {
                    None
                } else {
                    Some((key, value))
                }
            })
            .collect()
    })
}

/// 对应 `lex.IsWhitespace`。
pub(crate) fn is_whitespace(token: u8) -> bool {
    matches!(token, b' ' | b'\n' | b'\t' | 0x0B | 0x0C | 0x0D)
}

/// 对应 `lex.IsASCIIPunct`。
pub(crate) fn is_ascii_punct(token: u8) -> bool {
    matches!(token, 0x21..=0x2F | 0x3A..=0x40 | 0x5B..=0x60 | 0x7B..=0x7E)
}

/// 对应 `render.NewOptions()` 的默认值。
#[derive(Debug, Clone)]
pub struct RenderOptions {
    /// 剪贴板保留页签结构，文件导出默认平铺。
    pub tabs_markdown: bool,
    /// 软换行渲染成 `<br />`。
    pub soft_break2_hard_break: bool,
    /// 普通文本里中西文之间自动插入空格。
    pub auto_space: bool,
    /// 渲染有序/无序列表时加 `data-style` 属性。
    pub render_list_style: bool,
    /// 代码块语法高亮。
    pub code_syntax_highlight: bool,
    /// 自动检测代码块语言。
    pub code_syntax_highlight_detect_lang: bool,
    /// 语法高亮用内联样式。
    pub code_syntax_highlight_inline_style: bool,
    /// 语法高亮显示行号。
    pub code_syntax_highlight_line_num: bool,
    /// 语法高亮样式名，默认 github。
    pub code_syntax_highlight_style_name: String,
    /// Vditor 所见即所得模式。
    pub vditor_wysiwyg: bool,
    /// Vditor 即时渲染模式。
    pub vditor_ir: bool,
    /// Vditor 分屏预览模式。
    pub vditor_sv: bool,
    /// Protyle 所见即所得模式。
    pub protyle_wysiwyg: bool,
    /// kramdown 块级内联属性列表。
    pub kramdown_block_ial: bool,
    /// kramdown 行级内联属性列表。
    pub kramdown_span_ial: bool,
    /// 超级块。
    pub super_block: bool,
    /// 图片懒加载时 src 用的占位路径，为空表示不启用。
    pub image_lazy_loading: String,
    /// 传统中文排版「段首空两格」。
    pub chinese_paragraph_beginning_space: bool,
    /// XSS 安全过滤。
    pub sanitize: bool,
    /// 术语拼写修正（开启后默认也会在中西文之间插空格）。
    pub fix_term_typo: bool,
    /// 术语表。
    pub terms: HashMap<String, String>,
    /// 目录。
    pub toc: bool,
    /// 自定义标题 ID。
    pub heading_id: bool,
    /// kramdown IAL 里 `id` 属性渲染用的 key 名，默认 `id`。
    pub kramdown_ial_id_render_name: String,
    /// 标题生成链接锚点。
    pub heading_anchor: bool,
    /// GFM 任务列表项类名，默认 `vditor-task`。
    pub gfm_task_list_item_class: String,
    /// 渲染任务列表项的 `data-task` 属性。
    pub data_task: bool,
    /// Vditor 代码块渲染预览部分。
    pub vditor_code_block_preview: bool,
    /// Vditor 数学公式块渲染预览部分。
    pub vditor_math_block_preview: bool,
    /// Vditor HTML 块渲染预览部分。
    pub vditor_html_block_preview: bool,
    /// 链接、图片、脚注的基础路径。
    pub link_base: String,
    /// 链接、图片的强制路径前缀。
    pub link_prefix: String,
    /// 块级节点编号起始值。
    pub node_index_start: i64,
    /// Protyle 渲染时的 `contenteditable` 属性。
    pub protyle_contenteditable: bool,
    /// 保留段首空格。
    pub keep_paragraph_beginning_space: bool,
    /// Protyle 标记网络图片。
    pub protyle_mark_net_img: bool,
    /// 拼写检查。
    pub spellcheck: bool,
    /// 无序列表和任务列表的标记符，默认 `*`。
    pub unordered_list_marker: String,
    /// 用 `<img>` 标签渲染图片。
    pub img_tag: bool,
    /// 阻止把链接里的空格编码成 `%20`。
    pub prevent_encode_link_space: bool,
    /// 把非标准任务列表标记符统一导出成 `[X]`。
    pub export_normalize_task_list_marker: bool,
}

impl Default for RenderOptions {
    fn default() -> Self {
        Self {
            tabs_markdown: false,
            soft_break2_hard_break: true,
            auto_space: false,
            render_list_style: false,
            code_syntax_highlight: true,
            code_syntax_highlight_detect_lang: false,
            code_syntax_highlight_inline_style: false,
            code_syntax_highlight_line_num: false,
            code_syntax_highlight_style_name: "github".to_string(),
            vditor_wysiwyg: false,
            vditor_ir: false,
            vditor_sv: false,
            protyle_wysiwyg: false,
            kramdown_block_ial: false,
            kramdown_span_ial: false,
            super_block: false,
            image_lazy_loading: String::new(),
            chinese_paragraph_beginning_space: false,
            sanitize: false,
            fix_term_typo: false,
            terms: terms()
                .iter()
                .map(|(key, value)| (key.to_string(), value.to_string()))
                .collect(),
            toc: false,
            heading_id: false,
            kramdown_ial_id_render_name: "id".to_string(),
            heading_anchor: false,
            gfm_task_list_item_class: "vditor-task".to_string(),
            data_task: false,
            vditor_code_block_preview: true,
            vditor_math_block_preview: true,
            vditor_html_block_preview: true,
            link_base: String::new(),
            link_prefix: String::new(),
            node_index_start: 1,
            keep_paragraph_beginning_space: false,
            protyle_contenteditable: true,
            protyle_mark_net_img: true,
            spellcheck: false,
            unordered_list_marker: String::new(),
            img_tag: false,
            prevent_encode_link_space: false,
            export_normalize_task_list_marker: true,
        }
    }
}

/// 对应 `isNotTerm`：这个字节不能出现在术语里。
fn is_not_term(token: u8) -> bool {
    token >= 0x80 || is_whitespace(token) || is_ascii_punct(token)
}

/// 对应 `BaseRenderer.FixTermTypo`：就地修正 tokens 里的术语拼写。
///
/// 规则（照抄 `fixTermTypo0`）：
/// - 术语两侧必须是「非术语字节」才能分隔开
/// - 前一个字节是 ASCII 标点就跳过（可能是链接，比如 `test.html`）
/// - 后一个字节是 ASCII 标点也跳过（`github.com` 不能被改成 `GitHub.com`）
pub fn fix_term_typo(tokens: &mut [u8], terms: &HashMap<String, String>) {
    let length = tokens.len();
    let mut i = 0usize;
    while i < length {
        let token = tokens[i];
        if is_not_term(token) {
            i += 1;
            continue;
        }
        let mut before = 0u8;
        if i >= 1 {
            before = tokens[i - 1];
            if !is_not_term(before) {
                // 前一个字节必须是非术语，否则无法分隔
                i += 1;
                continue;
            }
        }
        if is_ascii_punct(before) {
            i += 1;
            continue;
        }

        let mut j = i;
        while j < length {
            let after = tokens[j];
            if is_not_term(after) || after == b'.' {
                break;
            }
            j += 1;
        }
        let after = if j < length { tokens[j] } else { 0 };
        if is_ascii_punct(after) {
            i += 1;
            continue;
        }

        let original = String::from_utf8_lossy(&tokens[i..j]).to_lowercase();
        if let Some(replacement) = terms.get(&original) {
            for (offset, byte) in replacement.as_bytes().iter().enumerate() {
                if i + offset < j {
                    tokens[i + offset] = *byte;
                }
            }
        }
        i += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::{fix_term_typo, terms};

    fn map() -> std::collections::HashMap<String, String> {
        terms().iter().map(|(k, v)| (k.to_string(), v.to_string())).collect()
    }

    #[test]
    fn fixes_known_terms() {
        let dict = map();
        let mut text = b"github is great".to_vec();
        fix_term_typo(&mut text, &dict);
        assert_eq!(String::from_utf8_lossy(&text), "GitHub is great");
    }

    #[test]
    fn skips_when_adjacent_to_punct() {
        let dict = map();
        let mut text = b"github.com".to_vec();
        fix_term_typo(&mut text, &dict);
        assert_eq!(String::from_utf8_lossy(&text), "github.com");
    }
}
