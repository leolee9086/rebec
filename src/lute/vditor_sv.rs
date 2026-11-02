//! Vditor 分屏预览 DOM 渲染器，逐函数对照 Lute 的 render/vditor_sv_renderer.go。
//!
//! 和前两个 Vditor 渲染器最大的不同：它用**节点级的输出缓冲栈**。
//! 行内节点进入时把输出切到一个新 buffer，退出时把这整段 buffer 加上标签、合并回上层。
//! 所以强调整块最后变成 `<span class="em">…` 而不是像 IR 那样在标记两侧插 span。
//!
//! 换行也特殊：不是写 `\n`，而是写 `NewlineSV` 那个固定 HTML 片段，
//! 而且 `Newline()` 是幂等的（上一次输出已经是 NewlineSV 就不重复写）。

use serde_json::Value;

use super::html;
use super::options::RenderOptions;
use super::render_base::{
    base64_decode, data_bytes, data_string, find_child_by_type, parent_is, previous_text,
    setext_heading_len, sub_str, trim_space, Renderer, Status, Writer,
};

/// 对应 NewlineSV：SV 模式里的“换行”是一个 HTML 片段，不是一个 `\n`。
pub const NEWLINE_SV: &str =
    "<span data-type=\"newline\"><br /><span style=\"display: none\">\n</span></span>";

/// 块级子里每行的前缀，写成一个常量免得手滑。
const BLOCKQUOTE_MARKER: &str =
    "<span data-type=\"blockquote-marker\" class=\"vditor-sv__marker\">&gt; </span>";

/// 插入符，对应 editor.Caret。
const CARET: char = '\u{2038}';

pub struct SvRenderer<'a> {
    /// 渲染选项。链接目标清洗、术语修正这些要读它。
    options: &'a RenderOptions,
    /// 输出缓冲栈。栈顶是当前正在写的 buffer。
    stack: Vec<String>,
    /// 最近输出的若干字节，用来实现幂等的 `Newline()`。
    last_out: String,
    /// 只为满足 Renderer trait 的 disable_tags 计数；SV 的输出不走它。
    writer: Writer,
    /// 任务列表标记会把下面那个文本节点的前导空格吃掉，用个标记传过去。
    strip_next_text_leading_space: bool,
    /// 图片的链接引用形式里，下一个 NodeLinkTitle 要不要跳过。
    skip_link_ref_image_title: bool,
    /// 全量脚注定义（文档顺序），用于把引用关联回定义。
    footnote_index: Vec<Value>,
    /// 脚注定义里的围栏代码块收尾标记：缩进要写进 marker span 里面。
    footnote_padding_inside_marker: bool,
}

impl<'a> SvRenderer<'a> {
    pub fn new(options: &'a RenderOptions) -> Self {
        Self {
            options,
            stack: vec![String::new()],
            last_out: String::new(),
            writer: Writer::new(),
            strip_next_text_leading_space: false,
            skip_link_ref_image_title: false,
            footnote_index: Vec::new(),
            footnote_padding_inside_marker: false,
        }
    }

    pub fn render(mut self, tree: &Value) -> String {
        self.footnote_index = super::render_base::collect_footnotes_defs(tree);
        self.walk(tree, &[], None, None);
        // 对应 renderDocument 退出时的 bytes.Trim：首尾空白全裁掉
        self.stack
            .pop()
            .unwrap_or_default()
            .trim_matches([' ', '\t', '\n'])
            .to_string()
    }

    // ---------- 输出 ----------

    fn current(&mut self) -> &mut String {
        self.stack.last_mut().expect("栈底永远存在")
    }

    fn touch_last_out(&mut self, content: &str) {
        self.last_out.push_str(content);
        if self.last_out.len() > 1024 {
            // 只留末尾 512 字节左右就够判 HasSuffix；切点必须落在字符边界上，
            // 否则遇到 emoji 这类多字节字符会 panic。
            let mut keep = self.last_out.len() - 512;
            while !self.last_out.is_char_boundary(keep) {
                keep += 1;
            }
            self.last_out = self.last_out[keep..].to_string();
        }
    }

    fn write_str(&mut self, content: &str) {
        if content.is_empty() {
            return;
        }
        self.current().push_str(content);
        self.touch_last_out(content);
    }

    fn write(&mut self, content: &[u8]) {
        self.write_str(&String::from_utf8_lossy(content));
    }

    /// 对应 Newline()：上一次输出已经是 NewlineSV 就什么都不做。
    fn newline(&mut self) {
        if !self.last_out.ends_with(NEWLINE_SV) {
            self.write_str(NEWLINE_SV);
        }
    }

    fn tag(&mut self, name: &str, attrs: &[(&str, String)], self_closing: bool) {
        let mut text = String::with_capacity(name.len() + 16);
        text.push('<');
        text.push_str(name);
        for (key, value) in attrs {
            text.push(' ');
            text.push_str(key);
            text.push_str("=\"");
            text.push_str(value);
            text.push('"');
        }
        if self_closing {
            text.push_str(" /");
        }
        text.push('>');
        self.write_str(&text);
    }

    /// 写一个 marker span：`<span class="vditor-sv__marker[--extra]">内容</span>`。
    fn marker(&mut self, extra_class: &str, content: &str) {
        let class = if extra_class.is_empty() {
            "vditor-sv__marker".to_string()
        } else {
            format!("vditor-sv__marker--{extra_class}")
        };
        self.tag("span", &[("class", class)], false);
        self.write_str(content);
        self.tag("/span", &[], false);
    }

    /// marker span，但属性顺序是 class 在前、data-type 在后。
    fn marker_with_type(&mut self, extra_class: &str, data_type: &str, content: &str) {
        let class = if extra_class.is_empty() {
            "vditor-sv__marker".to_string()
        } else {
            format!("vditor-sv__marker--{extra_class}")
        };
        self.tag(
            "span",
            &[("class", class), ("data-type", data_type.to_string())],
            false,
        );
        self.write_str(content);
        self.tag("/span", &[], false);
    }

    /// marker span，属性顺序是 data-type 在前、class 在后。
    fn marker_type_first(&mut self, data_type: &str, extra_class: &str, content: &str) {
        let class = if extra_class.is_empty() {
            "vditor-sv__marker".to_string()
        } else {
            format!("vditor-sv__marker--{extra_class}")
        };
        self.tag(
            "span",
            &[("data-type", data_type.to_string()), ("class", class)],
            false,
        );
        self.write_str(content);
        self.tag("/span", &[], false);
    }

    /// `<span data-type="text">` 包一层，内部换行换成 padding + NewlineSV。
    fn write_text_block(&mut self, tokens: &[u8]) {
        self.tag("span", &[("data-type", "text".to_string())], false);
        let trimmed = trim_space(tokens);
        let escaped = html::escape_html(&trimmed);
        let text = String::from_utf8_lossy(&escaped).into_owned();
        let joined = text.replace(
            '\n',
            &format!("<span data-type=\"padding\"></span>{NEWLINE_SV}"),
        );
        self.write_str(&joined);
        self.tag("/span", &[], false);
    }

    // ---------- 缓冲栈 ----------

    fn push_buffer(&mut self) {
        self.stack.push(String::new());
    }

    /// 把栈顶 buffer 合并回上层，不加类。对应 popWriter。
    fn pop_writer(&mut self) {
        let done = self.stack.pop().unwrap_or_default();
        self.current().push_str(&done);
        self.touch_last_out(&done.clone());
    }

    /// 把栈顶 buffer 的每个顶层元素加上 class，再合并回去。对应 popWriteClass + renderClass。
    fn pop_write_class(&mut self, class: &str) {
        let done = self.stack.pop().unwrap_or_default();
        let patched = add_class_to_top_level(&done, class);
        self.current().push_str(&patched);
        self.touch_last_out(&patched.clone());
    }

    fn walk(
        &mut self,
        node: &Value,
        ancestors: &[&Value],
        previous: Option<&Value>,
        next: Option<&Value>,
    ) -> Status {
        super::render_base::walk(self, node, ancestors, previous, next)
    }
}

/// 对应 renderClass：给 HTML 片段的**每个顶层元素**的开始标签加上 class。
///
/// 不写完整 HTML 解析器：只扫顶层元素开始标签，就地改它的 `class` 属性，其余字节原样保留。
/// 这样和 Go 的“解析→改属性→重新序列化”语义一致，又不会引入属性顺序差异。
fn add_class_to_top_level(fragment: &str, class: &str) -> String {
    let mut out = String::with_capacity(fragment.len() + class.len() * 2);
    let bytes = fragment.as_bytes();
    let mut index = 0usize;
    // 已打开的标签名。用它判“当前是不是顶层”，也用来丢配对不上的结束标签：
    // Go 那边是真正的 HTML 解析，孤立的 `</code>` 会被当成多余结束标签丢掉。
    let mut open: Vec<String> = Vec::new();
    while index < bytes.len() {
        if bytes[index] != b'<' {
            let start = index;
            while index < bytes.len() && bytes[index] != b'<' {
                index += 1;
            }
            out.push_str(&re_escape_text(&fragment[start..index]));
            continue;
        }
        let Some(close) = fragment[index..].find('>').map(|pos| index + pos) else {
            out.push_str(&fragment[index..]);
            break;
        };
        let tag_text = &fragment[index..=close];
        let is_end = tag_text.starts_with("</");
        let is_self_closing = tag_text.ends_with("/>");
        if is_end {
            if open.last().map(String::as_str) == Some(tag_name(tag_text)) {
                open.pop();
                out.push_str(tag_text);
            }
            // 配对不上的结束标签直接丢掉，和 HTML 解析器的行为一致
        } else {
            if open.is_empty() {
                out.push_str(&patch_start_tag(tag_text, class));
            } else {
                out.push_str(tag_text);
            }
            if !is_self_closing && !is_void_tag(tag_text) {
                open.push(tag_name(tag_text).to_string());
            }
        }
        index = close + 1;
    }
    out.replace(" />", "/>")
}

/// 重新序列化时对**文本节点**的再转义。
///
/// Go 的流程是“解实体 → 再转义”，用的是 stdlib 那张表（引号 `&#34;`、单引号 `&#39;`）。
/// 所以：`&quot;` 要变成 `&#34;`，裸引号也要变成 `&#34;`；
/// `&amp;` / `&lt;` / `&gt;` 解完再转义是稳定的，不用动。
fn re_escape_text(text: &str) -> String {
    if !text.contains('"') && !text.contains('\'') && !text.contains("&quot;") {
        return text.to_string();
    }
    text.replace("&quot;", "&#34;")
        .replace('"', "&#34;")
        .replace('\'', "&#39;")
}

/// 取一个标签的标签名，结束标签会先去掉 `/`。
fn tag_name(tag: &str) -> &str {
    let inner = tag.strip_prefix("</").or_else(|| tag.strip_prefix('<')).unwrap_or("");
    let end = inner
        .find(|c: char| c.is_whitespace() || c == '>' || c == '/')
        .unwrap_or(inner.len());
    &inner[..end]
}

/// 空元素不需要配对，也不会把后面的内容推进更深一层的层级。
fn is_void_tag(tag: &str) -> bool {
    matches!(
        tag_name(tag).to_ascii_lowercase().as_str(),
        "br" | "img" | "wbr" | "hr" | "input" | "meta" | "link" | "area" | "base" | "col"
            | "embed" | "source" | "track"
    )
}

/// 给一个开始标签加入 class：已有就追加，没有就插在标签名后面。
fn patch_start_tag(tag: &str, class: &str) -> String {
    if let Some(pos) = tag.find(" class=\"") {
        let value_start = pos + " class=\"".len();
        if let Some(rel_end) = tag[value_start..].find('"') {
            let value_end = value_start + rel_end;
            let mut out = String::with_capacity(tag.len() + class.len() + 1);
            out.push_str(&tag[..value_end]);
            out.push(' ');
            out.push_str(class);
            out.push_str(&tag[value_end..]);
            return out;
        }
    }
    let name_end = tag
        .find(|c: char| c.is_whitespace() || c == '>' || c == '/')
        .unwrap_or(tag.len());
    // Go 的 domSetAttrValue 是**追加**属性，序列化时排在最后。
    // 所以这里要插在标签结尾之前，而不是紧跟标签名。
    let insert_at = if tag.ends_with("/>" ) {
        tag.len() - 2
    } else if tag.ends_with('>') {
        tag.len() - 1
    } else {
        tag.len()
    };
    let _ = name_end;
    let mut out = String::with_capacity(tag.len() + class.len() + 9);
    out.push_str(&tag[..insert_at]);
    out.push_str(" class=\"");
    out.push_str(class);
    out.push('"');
    out.push_str(&tag[insert_at..]);
    out
}

/// 对整段内容做行前缀处理：先接 marker，再把每个 NewlineSV 换成 NewlineSV + marker，
/// 最后裁掉末尾多余的 NewlineSV。对应 renderBlockquote / renderCallout / renderListItem。
fn prefix_lines(content: &str, marker: &str) -> String {
    let mut buf = format!("{marker}{content}");
    while let Some(stripped) = buf.strip_suffix(NEWLINE_SV) {
        buf = stripped.to_string();
    }
    buf.replace(NEWLINE_SV, &format!("{NEWLINE_SV}{marker}"))
}

impl<'a> Renderer for SvRenderer<'a> {
    fn writer_mut(&mut self) -> &mut Writer {
        &mut self.writer
    }

    fn enter(
        &mut self,
        node: &Value,
        ancestors: &[&Value],
        previous: Option<&Value>,
        next: Option<&Value>,
    ) -> Status {
        SvRenderer::enter(self, node, ancestors, previous, next)
    }

    fn exit(&mut self, node: &Value, ancestors: &[&Value]) -> Status {
        SvRenderer::exit(self, node, ancestors)
    }
}

impl<'a> SvRenderer<'a> {
    fn enter(
        &mut self,
        node: &Value,
        ancestors: &[&Value],
        previous: Option<&Value>,
        next: Option<&Value>,
    ) -> Status {
        let Some(node_type) = node.get("Type").and_then(Value::as_str) else {
            return Status::Continue;
        };

        // 图片的链接引用形式：Go 会把括号、目标这些孩子 Unlink 掉。
        // 但**标题要另看**：只有存在 NodeLinkSpace 兄弟时才会连标题一起 Unlink，
        // 没有空格（比如折叠式引用 `![foo *bar*]`）时标题照样渲染。
        let in_link_ref_image = matches!(
            node_type,
            "NodeOpenParen" | "NodeCloseParen" | "NodeLinkDest" | "NodeLinkSpace" | "NodeLinkTitle"
        ) && ancestors.last().is_some_and(|parent| {
            parent.get("Type").and_then(Value::as_str) == Some("NodeImage")
                && parent.get("LinkType").and_then(Value::as_u64).unwrap_or(0) == 3
        });
        if in_link_ref_image {
            let skip = match node_type {
                "NodeLinkTitle" => std::mem::take(&mut self.skip_link_ref_image_title),
                "NodeLinkSpace" => {
                    let has_title = ancestors
                        .last()
                        .and_then(|parent| parent.get("Children"))
                        .and_then(Value::as_array)
                        .map(|children| {
                            children.iter().any(|child| {
                                child.get("Type").and_then(Value::as_str) == Some("NodeLinkTitle")
                            })
                        })
                        .unwrap_or(false);
                    self.skip_link_ref_image_title = has_title;
                    true
                }
                _ => true,
            };
            if skip {
                return Status::Continue;
            }
        }

        match node_type {
            "NodeDocument" | "NodeParagraph" => {
                self.push_buffer();
                Status::Continue
            }
            "NodeText" => {
                // 表格整块走原文，行内不再渲染
                if parent_is(ancestors, "NodeTableCell") {
                    return Status::Continue;
                }
                let mut tokens = data_bytes(node);
                if self.strip_next_text_leading_space {
                    self.strip_next_text_leading_space = false;
                    if tokens.first() == Some(&b' ') {
                        tokens.remove(0);
                    }
                }
                // 列表段落里看起来像 setext 标记的行要插反斜杠，否则回写会被当成标题线
                tokens = escape_setext_markers_in_list_paragraph(node, ancestors, tokens);
                let trimmed = String::from_utf8_lossy(&tokens)
                    .trim_end_matches('\n')
                    .to_string();
                self.tag("span", &[("data-type", "text".to_string())], false);
                let escaped = html::escape_html(trimmed.as_bytes());
                self.write(&escaped);
                self.tag("/span", &[], false);
                Status::Continue
            }
            "NodeEmphasis" | "NodeStrong" | "NodeStrikethrough" | "NodeMark" | "NodeSup"
            | "NodeSub" => {
                self.push_buffer();
                Status::Continue
            }
            "NodeEmA6kOpenMarker" | "NodeEmA6kCloseMarker" => {
                self.marker("bi", "*");
                Status::Continue
            }
            "NodeEmU8eOpenMarker" | "NodeEmU8eCloseMarker" => {
                self.marker("bi", "_");
                Status::Continue
            }
            "NodeStrongA6kOpenMarker" | "NodeStrongA6kCloseMarker" => {
                self.marker("bi", "**");
                Status::Continue
            }
            "NodeStrongU8eOpenMarker" | "NodeStrongU8eCloseMarker" => {
                self.marker("bi", "__");
                Status::Continue
            }
            "NodeStrikethrough1OpenMarker" | "NodeStrikethrough1CloseMarker" => {
                self.marker("", "~");
                Status::Continue
            }
            "NodeStrikethrough2OpenMarker" | "NodeStrikethrough2CloseMarker" => {
                self.marker("", "~~");
                Status::Continue
            }
            "NodeMark1OpenMarker" | "NodeMark1CloseMarker" => {
                self.marker("", "=");
                Status::Continue
            }
            "NodeMark2OpenMarker" | "NodeMark2CloseMarker" => {
                self.marker("", "==");
                Status::Continue
            }
            "NodeSupOpenMarker" | "NodeSupCloseMarker" => {
                self.marker("", "^");
                Status::Continue
            }
            "NodeSubOpenMarker" | "NodeSubCloseMarker" => {
                self.marker("", "~");
                Status::Continue
            }
            "NodeHardBreak" | "NodeSoftBreak" => {
                self.newline();
                Status::Continue
            }
            "NodeCodeSpanOpenMarker" => {
                let markers = code_span_markers(ancestors);
                let needs_space = next
                    .map(|follow| data_bytes(follow).starts_with(b"`"))
                    .unwrap_or(false);
                let text = if needs_space {
                    format!("{markers} ")
                } else {
                    markers
                };
                self.marker("", &text);
                self.tag("span", &[], false);
                Status::Continue
            }
            "NodeCodeSpanCloseMarker" => {
                self.tag("/span", &[], false);
                let markers = code_span_markers(ancestors);
                let needs_space = previous
                    .map(|before| data_bytes(before).ends_with(b"`"))
                    .unwrap_or(false);
                let text = if needs_space {
                    format!(" {markers}")
                } else {
                    markers
                };
                self.marker("", &text);
                Status::Continue
            }
            "NodeCodeSpanContent" => {
                let escaped = html::escape_html(&data_bytes(node));
                self.write(&escaped);
                Status::Continue
            }
            "NodeCodeBlock" => {
                let fenced = node
                    .get("IsFencedCodeBlock")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                if !fenced {
                    self.marker_type_first("code-block-open-marker", "", "```");
                    self.newline();
                }
                Status::Continue
            }
            "NodeCodeBlockFenceOpenMarker" => {
                let text = String::from_utf8_lossy(&data_bytes(node)).into_owned();
                self.marker_type_first("code-block-open-marker", "", &text);
                Status::Continue
            }
            "NodeCodeBlockFenceInfoMarker" => {
                let info = node
                    .get("CodeBlockInfo")
                    .and_then(Value::as_str)
                    .map(base64_decode)
                    .unwrap_or_default();
                self.marker_with_type(
                    "info",
                    "code-block-info",
                    &String::from_utf8_lossy(&info),
                );
                self.newline();
                Status::Continue
            }
            "NodeCodeBlockFenceCloseMarker" => {
                let text = String::from_utf8_lossy(&data_bytes(node)).into_owned();
                self.newline();
                if std::mem::take(&mut self.footnote_padding_inside_marker) {
                    // 脚注定义里：缩进拼在 tokens 前面，所以落在 marker span 里面
                    self.tag(
                        "span",
                        &[
                            ("data-type", "code-block-close-marker".to_string()),
                            ("class", "vditor-sv__marker".to_string()),
                        ],
                        false,
                    );
                    self.write_str("<span data-type=\"padding\">    </span>");
                    self.write_str(&text);
                    self.tag("/span", &[], false);
                } else {
                    self.marker_type_first("code-block-close-marker", "", &text);
                }
                self.newline();
                Status::Continue
            }
            "NodeCodeBlockCode" | "NodeMathBlockContent" | "NodeYamlFrontMatterContent" => {
                self.write_text_block(&data_bytes(node));
                Status::Continue
            }
            "NodeMathBlock" | "NodeInlineMath" | "NodeTableHead" | "NodeTableRow"
            | "NodeTableCell" | "NodeEmoji" | "NodeEmojiImg" | "NodeEmojiUnicode"
            | "NodeYamlFrontMatter" | "NodeLink" | "NodeFootnotesDefBlock"
            | "NodeLinkRefDefBlock" | "NodeBlockquoteMarker" | "NodeHeadingC8hMarker" => {
                Status::Continue
            }
            "NodeMathBlockOpenMarker" => {
                self.marker_type_first("math-block-open-marker", "", "$$");
                self.newline();
                Status::Continue
            }
            "NodeMathBlockCloseMarker" => {
                self.newline();
                self.marker_type_first("math-block-close-marker", "", "$$");
                self.newline();
                self.write_str(NEWLINE_SV);
                Status::Continue
            }
            "NodeInlineMathOpenMarker" | "NodeInlineMathCloseMarker" => {
                self.marker("", "$");
                Status::Continue
            }
            "NodeInlineMathContent" => {
                // 注意：Lute 这里多写了一个 </code>，输出就是这样，照抄。
                let escaped = html::escape_html(&data_bytes(node));
                self.write(&escaped);
                self.tag("/code", &[], false);
                Status::Continue
            }
            "NodeEmojiAlias" => {
                let tokens = data_bytes(node);
                self.write(&tokens);
                Status::Continue
            }
            "NodeTable" => {
                // SV 不做表格内的行级渲染，直接输出原文
                self.tag("span", &[("data-type", "table".to_string())], false);
                let tokens = data_bytes(node);
                self.write(&tokens);
                self.newline();
                self.write_str(NEWLINE_SV);
                self.tag("/span", &[], false);
                Status::SkipChildren
            }
            "NodeBang" => {
                self.marker("", "!");
                Status::Continue
            }
            "NodeOpenBracket" => {
                self.marker("bracket", "[");
                Status::Continue
            }
            "NodeCloseBracket" => {
                self.marker("bracket", "]");
                if ancestors
                    .last()
                    .and_then(|parent| parent.get("LinkType"))
                    .and_then(Value::as_u64)
                    == Some(3)
                {
                    let parent = ancestors.last().copied().unwrap();
                    let label = parent
                        .get("LinkRefLabel")
                        .and_then(Value::as_str)
                        .map(|text| String::from_utf8_lossy(&base64_decode(text)).into_owned())
                        .unwrap_or_default();
                    let link_text = find_child_by_type(parent, "NodeLinkText")
                        .map(data_string)
                        .unwrap_or_default();
                    if !link_text.eq_ignore_ascii_case(&label) {
                        self.marker("link", &format!("[{label}]"));
                    }
                }
                Status::Continue
            }
            "NodeOpenParen" | "NodeCloseParen" => {
                if is_link_ref_link(ancestors) {
                    return Status::Continue;
                }
                let text = if node_type == "NodeOpenParen" { "(" } else { ")" };
                self.marker("paren", text);
                Status::Continue
            }
            "NodeOpenBrace" | "NodeCloseBrace" => {
                if is_link_ref_link(ancestors) {
                    return Status::Continue;
                }
                let text = if node_type == "NodeOpenBrace" { "{" } else { "}" };
                self.marker("brace", text);
                Status::Continue
            }
            "NodeLinkDest" => {
                if is_link_ref_link(ancestors) {
                    return Status::Continue;
                }
                let mut dest = data_bytes(node);
                if self.options.sanitize {
                    let lowered = String::from_utf8_lossy(&trim_space(&dest)).to_lowercase();
                    if lowered.starts_with("javascript:") {
                        dest = Vec::new();
                    }
                }
                let escaped = html::escape_html(&dest);
                self.marker("link", &String::from_utf8_lossy(&escaped));
                Status::Continue
            }
            "NodeLinkSpace" => {
                if is_link_ref_link(ancestors) {
                    return Status::Continue;
                }
                self.write_str(" ");
                Status::Continue
            }
            "NodeLinkTitle" => {
                if is_link_ref_link(ancestors) {
                    return Status::Continue;
                }
                let tokens = data_bytes(node);
                self.tag("span", &[("class", "vditor-sv__marker--title".to_string())], false);
                self.write_str("\"");
                self.write(&tokens);
                self.write_str("\"");
                self.tag("/span", &[], false);
                Status::Continue
            }
            "NodeLinkText" => {
                let in_image = ancestors
                    .last()
                    .and_then(|parent| parent.get("Type"))
                    .and_then(Value::as_str)
                    == Some("NodeImage");
                if in_image {
                    self.tag("span", &[("class", "vditor-sv__marker--bracket".to_string())], false);
                } else if ancestors
                    .last()
                    .and_then(|parent| parent.get("LinkType"))
                    .and_then(Value::as_u64)
                    == Some(3)
                {
                    self.tag("span", &[], false);
                } else {
                    self.tag(
                        "span",
                        &[
                            ("class", "vditor-sv__marker--bracket".to_string()),
                            ("data-type", "link-text".to_string()),
                        ],
                        false,
                    );
                }
                let tokens = data_bytes(node);
                self.write(&tokens);
                self.tag("/span", &[], false);
                Status::Continue
            }
            "NodeImage" => Status::Continue,
            "NodeHTMLBlock" => {
                self.tag("span", &[("class", "vditor-sv__marker".to_string())], false);
                let trimmed = trim_space(&data_bytes(node));
                let escaped = html::escape_html(&trimmed);
                let text = String::from_utf8_lossy(&escaped).into_owned();
                let joined = text.replace(
                    '\n',
                    &format!("<span data-type=\"padding\"></span>{NEWLINE_SV}"),
                );
                self.write_str(&joined);
                self.tag("/span", &[], false);
                self.newline();
                self.write_str(NEWLINE_SV);
                Status::Continue
            }
            "NodeInlineHTML" => {
                self.tag("span", &[("class", "vditor-sv__marker".to_string())], false);
                let escaped = html::escape_html(&data_bytes(node));
                self.write(&escaped);
                self.tag("/span", &[], false);
                Status::Continue
            }
            "NodeBackslashContent" => {
                let escaped = html::escape_html(&data_bytes(node));
                self.write(&escaped);
                Status::Continue
            }
            "NodeBackslash" => {
                self.write_str("<span data-type=\"backslash\">");
                self.write_str("<span class=\"vditor-sv__marker\">\\</span>");
                Status::Continue
            }
            "NodeHTMLEntity" => {
                let raw = node
                    .get("HtmlEntityTokens")
                    .and_then(Value::as_str)
                    .map(base64_decode)
                    .unwrap_or_else(|| data_bytes(node));
                self.tag(
                    "span",
                    &[
                        ("class", "vditor-sv__marker--pre".to_string()),
                        ("data-type", "html-entity".to_string()),
                    ],
                    false,
                );
                let escaped = html::escape_html(&raw);
                self.write(&escaped);
                self.tag("/span", &[], false);
                Status::Continue
            }
            "NodeYamlFrontMatterOpenMarker" => {
                self.marker_type_first("yaml-front-matter-open-marker", "", "---");
                self.newline();
                Status::Continue
            }
            "NodeYamlFrontMatterCloseMarker" => {
                self.newline();
                self.marker_type_first("yaml-front-matter-close-marker", "", "---");
                self.newline();
                self.write_str(NEWLINE_SV);
                Status::Continue
            }
            "NodeToC" => {
                self.write_str(
                    "<span class=\"vditor-toc\" data-type=\"toc-block\" contenteditable=\"false\">[toc]</span>",
                );
                self.newline();
                self.write_str(NEWLINE_SV);
                Status::Continue
            }
            "NodeFootnotesDef" => {
                self.render_footnotes_def(node, ancestors);
                Status::SkipChildren
            }
            "NodeFootnotesRef" => {
                self.render_footnotes_ref(node);
                Status::Continue
            }
            "NodeLinkRefDef" => {
                let dest = find_child_by_type(node, "NodeLink")
                    .and_then(|link| find_child_by_type(link, "NodeLinkDest"))
                    .map(data_string)
                    .unwrap_or_default();
                self.marker("bracket", "[");
                self.marker_with_type("link", "link-ref-defs-block", &data_string(node));
                self.marker("bracket", "]");
                if dest != CARET.to_string() {
                    self.write_str("<span>: </span>");
                } else {
                    self.write_str("<span>:</span>");
                }
                self.write_str(&dest);
                self.newline();
                self.write_str(NEWLINE_SV);
                Status::SkipChildren
            }
            "NodeKramdownBlockIAL" => {
                self.newline();
                self.marker_type_first("kramdown-ial", "", &data_string(node));
                self.newline();
                Status::Continue
            }
            "NodeHeading" => {
                self.push_buffer();
                let setext = node
                    .get("HeadingSetext")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                if !setext {
                    let level = node
                        .get("HeadingLevel")
                        .and_then(Value::as_u64)
                        .unwrap_or(1)
                        .clamp(1, 6);
                    let text = format!("{} ", "#".repeat(level as usize));
                    self.marker_with_type("heading", "heading-marker", &text);
                }
                Status::Continue
            }
            "NodeHeadingID" => {
                let tokens = data_char_tokens(node);
                self.marker("", &format!(" {{{tokens}}}"));
                Status::Continue
            }
            "NodeList" => Status::Continue,
            "NodeListItem" => {
                self.push_buffer();
                Status::Continue
            }
            "NodeTaskListItemMarker" => {
                self.render_task_list_item_marker(node);
                Status::Continue
            }
            "NodeThematicBreak" => {
                self.marker("", "***");
                self.newline();
                self.write_str(NEWLINE_SV);
                Status::Continue
            }
            "NodeBlockquote" => {
                self.push_buffer();
                Status::Continue
            }
            _ => self.render_default(node),
        }
    }

    fn exit(&mut self, node: &Value, ancestors: &[&Value]) -> Status {
        let Some(node_type) = node.get("Type").and_then(Value::as_str) else {
            return Status::Continue;
        };
        match node_type {
            "NodeDocument" => {
                self.pop_writer();
                Status::Continue
            }
            "NodeParagraph" => {
                self.newline();
                // 不在紧凑列表内时再补一个换行分段。
                // 对应 node.Parent.Parent 是 List 且 Tight —— ancestors 不含当前节点，
                // 所以 last() 是父、len-2 才是祖父。
                let in_tight_list = ancestors
                    .get(ancestors.len().saturating_sub(2))
                    .filter(|grandparent| {
                        grandparent.get("Type").and_then(Value::as_str) == Some("NodeList")
                    })
                    .and_then(|grandparent| grandparent.get("ListData"))
                    .and_then(|data| data.get("Tight"))
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                if !in_tight_list {
                    self.write_str(NEWLINE_SV);
                }
                self.pop_writer();
                Status::Continue
            }
            "NodeEmphasis" => {
                self.pop_write_class("em");
                Status::Continue
            }
            "NodeStrong" => {
                self.pop_write_class("strong");
                Status::Continue
            }
            "NodeStrikethrough" => {
                self.pop_write_class("s");
                Status::Continue
            }
            "NodeMark" => {
                self.pop_write_class("mark");
                Status::Continue
            }
            "NodeSup" => {
                self.pop_write_class("sup");
                Status::Continue
            }
            "NodeSub" => {
                self.pop_write_class("sub");
                Status::Continue
            }
            "NodeCodeBlock" => {
                let fenced = node
                    .get("IsFencedCodeBlock")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                if !fenced {
                    self.newline();
                    self.marker_with_type("info", "code-block-info", "```");
                }
                self.newline();
                self.write_str(NEWLINE_SV);
                Status::Continue
            }
            "NodeBlockquote" => {
                let content = self.stack.pop().unwrap_or_default();
                let patched = prefix_lines(&content, BLOCKQUOTE_MARKER);
                self.current().push_str(&patched);
                self.touch_last_out(&patched.clone());
                self.newline();
                self.write_str(NEWLINE_SV);
                Status::Continue
            }
            "NodeHeading" => {
                let level = node
                    .get("HeadingLevel")
                    .and_then(Value::as_u64)
                    .unwrap_or(1)
                    .clamp(1, 6) as usize;
                let setext = node
                    .get("HeadingSetext")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                if setext {
                    self.newline();
                    let len = setext_heading_len(node);
                    let line = if level == 1 { "=" } else { "-" };
                    self.marker_with_type("heading", "heading-marker", &line.repeat(len));
                }
                self.pop_write_class(&format!("h{level}"));
                self.newline();
                self.write_str(NEWLINE_SV);
                Status::Continue
            }
            "NodeList" => {
                self.write_str(NEWLINE_SV);
                Status::Continue
            }
            "NodeListItem" => {
                self.render_list_item_exit(node);
                Status::Continue
            }
            "NodeBackslash" => {
                self.tail_close_span();
                Status::Continue
            }
            _ => {
                // 已登记但退出时无事可做的类型不该写东西，交给 render_default 判断
                self.render_default(node)
            }
        }
    }

    fn tail_close_span(&mut self) {
        self.tag("/span", &[], false);
    }

    /// 对应 renderFootnotesDef：定义行本身就是 `[label]: ` 再加内容。
    fn render_footnotes_def(&mut self, node: &Value, ancestors: &[&Value]) {
        self.marker("bracket", "[");
        self.marker_with_type("link", "footnotes-link", &data_string(node));
        self.marker("bracket", "]");
        self.write_str("<span>: </span>");
        let mut chain: Vec<&Value> = ancestors.to_vec();
        chain.push(node);
        let children = node
            .get("Children")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        let Some(first_child) = children.first() else {
            return;
        };
        for (index, child) in children.iter().enumerate() {
            let last = if index > 0 {
                Some(&children[index - 1])
            } else {
                None
            };
            let follow = children.get(index + 1);
            self.walk_footnotes(child, &chain, last, follow, first_child);
        }
    }

    /// 脚注定义里的递归遍历。
    ///
    /// 和普通 `walk` 的区别：**除定义的第一个子节点外，每个块级节点前面都要补一个
    /// 四空格缩进**（Go 那边是把 `ast.Walk` 包在循环里做的）。所以列表会补一次、
    /// 列表项再补一次，输出里就是两个 padding。
    fn walk_footnotes(
        &mut self,
        node: &Value,
        ancestors: &[&Value],
        previous: Option<&Value>,
        next: Option<&Value>,
        first_child: &Value,
    ) -> Status {
        let node_type = node.get("Type").and_then(Value::as_str).unwrap_or("");
        if !std::ptr::eq(node, first_child) {
            let is_fence_close = node_type == "NodeCodeBlockFenceCloseMarker";
            if is_block_type(node_type) || node_type == "NodeCodeBlockCode" || is_fence_close {
                if is_fence_close {
                    // Go 是把这个 padding 拼到 tokens 前面，所以它落在 marker span 里面
                    self.footnote_padding_inside_marker = true;
                } else {
                    self.write_str("<span data-type=\"padding\">    </span>");
                }
            }
        }

        // 这里不能用 render_base::walk：它不会继续给后代补 padding。
        // Go 是把 ast.Walk 包在循环里，整棵子树每个块级节点都会命中。
        let status = self.enter(node, ancestors, previous, next);
        if status == Status::Stop {
            return Status::Stop;
        }
        if status != Status::SkipChildren {
            if let Some(children) = node.get("Children").and_then(Value::as_array) {
                let mut chain: Vec<&Value> = ancestors.to_vec();
                chain.push(node);
                for (index, child) in children.iter().enumerate() {
                    let last = if index > 0 {
                        Some(&children[index - 1])
                    } else {
                        None
                    };
                    let follow = children.get(index + 1);
                    if self.walk_footnotes(child, &chain, last, follow, first_child) == Status::Stop {
                        return Status::Stop;
                    }
                }
            }
        }
        self.exit(node, ancestors)
    }

    /// 对应 renderFootnotesRef。
    fn render_footnotes_ref(&mut self, node: &Value) {
        let tokens = data_bytes(node);
        let Some((_, def)) = super::render_base::find_footnotes_def(&self.footnote_index, &tokens, true)
        else {
            return;
        };
        let label = sub_str(&html::escape_html_str(&super::render_base::node_text(def)), 24);
        let ref_label = node
            .get("FootnotesRefLabel")
            .and_then(Value::as_str)
            .map(base64_decode)
            .map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
            .unwrap_or_default();
        // 注意：Go 里那组 attrs 算完没有用上，真正写出去的就是 class="sup"。
        self.tag("span", &[("class", "sup".to_string())], false);
        self.marker("bracket", "[");
        self.marker("link", &data_string(node));
        self.marker("bracket", "]");
        self.tag("/span", &[], false);
        let _ = (label, ref_label);
    }

    fn render_task_list_item_marker(&mut self, node: &Value) {
        let checked = node
            .get("TaskListItemChecked")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        // 对应 EffectiveTaskListItemMarker：勾选态统一写 X，未勾选取空格。
        let marker = if checked { "X" } else { " " };
        self.tag(
            "span",
            &[
                ("data-type", "task-marker".to_string()),
                ("class", "vditor-sv__marker--bi".to_string()),
            ],
            false,
        );
        self.write_str("[");
        self.tag("/span", &[], false);
        if checked {
            self.tag(
                "span",
                &[
                    ("data-type", "task-marker".to_string()),
                    ("class", "vditor-sv__marker--strong".to_string()),
                ],
                false,
            );
            self.write_str(marker);
            self.tag("/span", &[], false);
        } else {
            self.tag(
                "span",
                &[
                    ("data-type", "task-marker".to_string()),
                    ("class", "vditor-sv__marker--bi".to_string()),
                ],
                false,
            );
            self.write_str(marker);
            self.tag("/span", &[], false);
        }
        self.tag(
            "span",
            &[
                ("data-type", "task-marker".to_string()),
                ("class", "vditor-sv__marker--bi".to_string()),
            ],
            false,
        );
        self.write_str("] ");
        self.tag("/span", &[], false);
        self.strip_next_text_leading_space = true;
    }

    /// 对应 renderListItem 的退出部分：整段加列表标记前缀，后续行补 Padding 个空格。
    fn render_list_item_exit(&mut self, node: &Value) {
        let content = self.stack.pop().unwrap_or_default();
        let list_data = node.get("ListData");
        let typ = list_data
            .and_then(|data| data.get("Typ"))
            .and_then(Value::as_u64)
            .unwrap_or(0);
        let bullet_char = list_data
            .and_then(|data| data.get("BulletChar"))
            .and_then(Value::as_u64)
            .unwrap_or(0);
        let marker_text = if typ == 1 || (typ == 3 && bullet_char == 0) {
            let num = list_data
                .and_then(|data| data.get("Num"))
                .and_then(Value::as_i64)
                .unwrap_or(0);
            let delimiter = list_data
                .and_then(|data| data.get("Delimiter"))
                .and_then(Value::as_u64)
                .map(|value| value as u8 as char)
                .unwrap_or('.');
            format!("{num}{delimiter}")
        } else {
            list_data
                .and_then(|data| data.get("Marker"))
                .and_then(Value::as_str)
                .map(|text| String::from_utf8_lossy(&base64_decode(text)).into_owned())
                .unwrap_or_default()
        };
        let marker = format!(
            "<span data-type=\"li-marker\" class=\"vditor-sv__marker\">{marker_text} </span>"
        );
        let padding_count = list_data
            .and_then(|data| data.get("Padding"))
            .and_then(Value::as_u64)
            .unwrap_or(0) as usize;
        let padding = format!(
            "<span data-type=\"padding\">{}</span>",
            " ".repeat(padding_count)
        );
        let mut buf = format!("{marker}{content}");
        while let Some(stripped) = buf.strip_suffix(NEWLINE_SV) {
            buf = stripped.to_string();
        }
        buf = buf.replace(NEWLINE_SV, &format!("{NEWLINE_SV}{padding}"));
        self.current().push_str(&buf);
        self.touch_last_out(&buf.clone());
        self.write_str(NEWLINE_SV);
    }

    /// 未实现的节点。SV 还没写完，先用 Lute 那句 not found 把缺口暴露出来。
    fn render_default(&mut self, node: &Value) -> Status {
        let node_type = node.get("Type").and_then(Value::as_str).unwrap_or("");
        if super::registered::is_registered(super::registered::SV, node_type) {
            return Status::Continue;
        }
        let tokens = data_bytes(node);
        self.write_str(&super::registered::not_found(node_type, &tokens));
        Status::Continue
    }
}

/// 父节点是链接且是引用形式（LinkType 3）时，括号/目标/标题都不输出。
fn is_link_ref_link(ancestors: &[&Value]) -> bool {
    ancestors.last().is_some_and(|parent| {
        parent.get("Type").and_then(Value::as_str) == Some("NodeLink")
            && parent.get("LinkType").and_then(Value::as_u64).unwrap_or(0) == 3
    })
}

/// 行内代码的标记符：长度取父节点的 CodeMarkerLen。
fn code_span_markers(ancestors: &[&Value]) -> String {
    let len = ancestors
        .last()
        .and_then(|parent| parent.get("CodeMarkerLen"))
        .and_then(Value::as_u64)
        .unwrap_or(1) as usize;
    "`".repeat(len)
}

fn data_char_tokens(node: &Value) -> String {
    String::from_utf8_lossy(&data_bytes(node)).into_owned()
}

/// 块级节点类型。对应 Go 的 `ast.Node.IsBlock()`，
/// 用来判断脚注定义里要不要补缩进 padding。
fn is_block_type(node_type: &str) -> bool {
    matches!(
        node_type,
        "NodeDocument"
            | "NodeParagraph"
            | "NodeHeading"
            | "NodeThematicBreak"
            | "NodeBlockquote"
            | "NodeList"
            | "NodeListItem"
            | "NodeHTMLBlock"
            | "NodeCodeBlock"
            | "NodeTable"
            | "NodeMathBlock"
            | "NodeFootnotesDefBlock"
            | "NodeFootnotesDef"
            | "NodeToC"
            | "NodeYamlFrontMatter"
            | "NodeBlockQueryEmbed"
            | "NodeKramdownBlockIAL"
            | "NodeSuperBlock"
            | "NodeGitConflict"
            | "NodeAudio"
            | "NodeVideo"
            | "NodeIFrame"
            | "NodeWidget"
            | "NodeAttributeView"
            | "NodeCustomBlock"
            | "NodeCallout"
            | "NodeTabs"
            | "NodeTabItem"
            | "NodeMindmap"
            | "NodeMindmapItem"
    )
}

/// 对应 renderFootnotesRef 里用的 PreviousNodeText，保留是为了将来接索引。
#[allow(dead_code)]
fn previous_node_text(previous: Option<&Value>) -> String {
    previous_text(previous).replace(CARET, "")
}

// ---------- 列表段落里的 setext 标记转义 ----------
//
// 对应 render/setext.go 里那三个函数。因为 `-` / `=` 出现在列表段落的续行里时，
// 回写成 Markdown 会被当成 setext 标题线，所以渲染器要提前插一个反斜杠。

/// 对应 escapeSetextHeadingMarkersInListParagraph。
pub fn escape_setext_markers_in_list_paragraph(
    node: &Value,
    ancestors: &[&Value],
    tokens: Vec<u8>,
) -> Vec<u8> {
    // 只在「文本 → 段落 → 列表项」这一种位置上做
    if node.get("Type").and_then(Value::as_str) != Some("NodeText") {
        return tokens;
    }
    if ancestors
        .last()
        .and_then(|parent| parent.get("Type"))
        .and_then(Value::as_str)
        != Some("NodeParagraph")
    {
        return tokens;
    }
    if ancestors
        .get(ancestors.len().saturating_sub(2))
        .and_then(|grandparent| grandparent.get("Type"))
        .and_then(Value::as_str)
        != Some("NodeListItem")
    {
        return tokens;
    }

    let mut offsets: Vec<usize> = Vec::new();
    if let Some(offset) = setext_marker_offset_in_list_paragraph(node, ancestors) {
        offsets.push(offset);
    }
    // 再从第一个换行之后逐行看
    if let Some(first_newline) = tokens.iter().position(|&byte| byte == b'\n') {
        let mut line_start = first_newline + 1;
        while line_start <= tokens.len() {
            let line_end = tokens[line_start..]
                .iter()
                .position(|&byte| byte == b'\n')
                .map(|pos| line_start + pos)
                .unwrap_or(tokens.len());
            if let Some(offset) = setext_marker_offset(&tokens[line_start..line_end]) {
                offsets.push(line_start + offset);
            }
            if line_end >= tokens.len() {
                break;
            }
            line_start = line_end + 1;
        }
    }
    if offsets.is_empty() {
        return tokens;
    }

    let mut escaped = tokens;
    for &offset in offsets.iter().rev() {
        escaped.insert(offset, b'\\');
    }
    escaped
}

/// 对应 setextHeadingMarkerOffset：一行里如果就是一个 setext 标记，返回首字符位置。
fn setext_marker_offset(tokens: &[u8]) -> Option<usize> {
    let caret = CARET.to_string().into_bytes();
    let mut leading_whitespace = 0usize;
    let mut marker = 0u8;
    let mut marker_offset: Option<usize> = None;
    let mut trailing_whitespace = false;
    let mut marker_count = 0usize;
    let mut index = 0usize;
    while index < tokens.len() {
        if tokens[index..].starts_with(&caret) {
            index += caret.len();
            continue;
        }
        let token = tokens[index];
        if marker == 0 {
            if token == b' ' || token == b'\t' {
                leading_whitespace += 1;
                if leading_whitespace > 3 {
                    return None;
                }
                index += 1;
                continue;
            }
            if token != b'-' && token != b'=' {
                return None;
            }
            marker = token;
            marker_offset = Some(index);
            marker_count = 1;
            index += 1;
            continue;
        }
        if marker == token && !trailing_whitespace {
            marker_count += 1;
            index += 1;
            continue;
        }
        if token == b' ' || token == b'\t' {
            trailing_whitespace = true;
            index += 1;
            continue;
        }
        return None;
    }
    if marker_count == 0 {
        return None;
    }
    marker_offset
}

/// 对应 setextHeadingMarkerOffsetInListParagraph。
///
/// 它从当前节点往前扫到所在行开头（遇到软换行/硬换行才停），
/// 同时要求标记符的首字符就在**当前节点**里，否则返回 None。
fn setext_marker_offset_in_list_paragraph(
    node: &Value,
    ancestors: &[&Value],
) -> Option<usize> {
    let siblings = preceding_siblings(node, ancestors);
    let mut line_start: Vec<&Value> = Vec::new();
    let mut found_break = false;
    for sibling in siblings.iter().rev() {
        let sibling_type = sibling.get("Type").and_then(Value::as_str);
        if sibling_type == Some("NodeSoftBreak") || sibling_type == Some("NodeHardBreak") {
            found_break = true;
            break;
        }
        line_start.push(sibling);
    }
    if !found_break {
        return None;
    }
    line_start.reverse();
    line_start.push(node);

    let caret = CARET.to_string().into_bytes();
    let mut leading_whitespace = 0usize;
    let mut marker = 0u8;
    let mut marker_count = 0usize;
    let mut marker_is_this_node = false;
    let mut marker_offset: Option<usize> = None;
    let mut trailing_whitespace = false;

    for current in &line_start {
        let current_type = current.get("Type").and_then(Value::as_str);
        if current_type == Some("NodeSoftBreak") || current_type == Some("NodeHardBreak") {
            break;
        }
        if current_type != Some("NodeText") {
            return None;
        }
        let tokens = data_bytes(current);
        let mut index = 0usize;
        while index < tokens.len() {
            if tokens[index..].starts_with(&caret) {
                index += caret.len();
                continue;
            }
            let token = tokens[index];
            if marker == 0 {
                if token == b' ' || token == b'\t' {
                    leading_whitespace += 1;
                    if leading_whitespace > 3 {
                        return None;
                    }
                    index += 1;
                    continue;
                }
                if token != b'-' && token != b'=' {
                    return None;
                }
                marker = token;
                marker_count = 1;
                marker_is_this_node = std::ptr::eq(*current, node);
                marker_offset = Some(index);
                index += 1;
                continue;
            }
            if marker == token && !trailing_whitespace {
                marker_count += 1;
                index += 1;
                continue;
            }
            if token == b' ' || token == b'\t' {
                trailing_whitespace = true;
                index += 1;
                continue;
            }
            return None;
        }
    }

    if marker_count == 0 || !marker_is_this_node {
        return None;
    }
    marker_offset
}

/// 取同一个父节点下、排在 node 前面的那些兄弟节点。
fn preceding_siblings<'a>(node: &Value, ancestors: &[&'a Value]) -> Vec<&'a Value> {
    let Some(parent) = ancestors.last() else {
        return Vec::new();
    };
    let Some(children) = parent.get("Children").and_then(Value::as_array) else {
        return Vec::new();
    };
    let Some(index) = children
        .iter()
        .position(|child| std::ptr::eq(child, node))
    else {
        return Vec::new();
    };
    children[..index].iter().collect()
}
