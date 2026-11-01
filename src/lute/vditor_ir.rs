//! Vditor 即时渲染 DOM，逐函数对照 Lute 的 render/vditor_ir_renderer.go。
//!
//! 和所见即所得（vditor.rs）的区别：IR 模式把 markdown 标记符本身也渲染出来，
//! 每个标记包在 span.vditor-ir__marker 里，整块再包一层 span.vditor-ir__node。
//!
//! 判据是 lute.min.js 的 Md2VditorIRDOM。

use serde_json::Value;

use super::html;
use super::options::RenderOptions;
use super::render_base::{
    base64_decode, child_tokens, child_tokens_opt, data_bytes, data_string, find_child_by_type,
    node_text, trim_space, Renderer, Status, Writer,
};

const CARET: char = '\u{2038}';
const ZWSP: char = '\u{200b}';
const FRONT_END_CARET: &str = "<wbr>";

pub struct IrRenderer<'a> {
    options: &'a RenderOptions,
    writer: Writer,
    heading_ids: Vec<String>,
    heading_index: usize,
    link_ref_defs: std::collections::HashMap<String, (String, String)>,
    /// 图片渲染时把插入符从后一段文本挪到前面，标记一下让 render_text 删掉原来那个。
    skip_next_caret: bool,
    /// 图片的插入符要不要挪到前面。enter 时算好，exit 时用——
    /// exit 的调用点拿不到 next，不能在那里重新判断。
    image_caret_pending: bool,
    /// 全量脚注定义（文档顺序、不去重），对应 Tree.indexFootnotesDefs。
    footnote_index: Vec<Value>,
}

/// emoji 节点的第一个孩子的 tokens，也就是别名原文（冒号包起来的短代码）。
fn alias_of(node: &Value) -> String {
    node.get("Children")
        .and_then(Value::as_array)
        .and_then(|items| items.first())
        .and_then(|first| first.get("Data"))
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string()
}

/// 父节点是链接或图片，而且是引用形式（LinkType 3）。
///
/// Lute 在 renderImage 里会把引用形式的括号、目标、标题这些孩子直接从树里删掉，
/// 所以这些孩子节点在 IR 模式下什么都不输出。图片也得算进来——
/// 一开始只判断了 NodeLink，导致图片的 link-ref 形式多输出一堆括号。
fn is_link_ref_parent(ancestors: &[&Value]) -> bool {
    let Some(parent) = ancestors.last() else {
        return false;
    };
    let node_type = parent.get("Type").and_then(Value::as_str).unwrap_or("");
    let link_type = parent.get("LinkType").and_then(Value::as_u64).unwrap_or(0);
    (node_type == "NodeLink" || node_type == "NodeImage") && link_type == 3
}

/// 前一个兄弟的 ir_text，对应 node.PreviousNodeText()。
fn previous_ir_text(previous: Option<&Value>) -> String {
    match previous {
        Some(node) => ir_text(node),
        None => String::new(),
    }
}

/// 对应 VditorIRRenderer.Text()：比 ast.Node.Text() 收得更多。
///
/// 除了文本节点，它还算上链接目标、链接标题、代码块内容、HTML 块、emoji 别名，
/// 以及代码块的语言标记（CodeBlockInfo）和链接引用的标签（LinkRefLabel）——
/// 后两个在 JSON 里是 base64。这个差别直接影响 --expand 类的判定。
fn ir_text(node: &Value) -> String {
    fn visit(node: &Value, out: &mut String) {
        let node_type = node.get("Type").and_then(Value::as_str).unwrap_or("");
        match node_type {
            "NodeText" | "NodeLinkText" | "NodeLinkDest" | "NodeLinkTitle"
            | "NodeCodeBlockCode" | "NodeCodeSpanContent" | "NodeInlineMathContent"
            | "NodeMathBlockContent" | "NodeYamlFrontMatterContent" | "NodeHTMLBlock"
            | "NodeInlineHTML" | "NodeEmojiAlias" => {
                out.push_str(node.get("Data").and_then(Value::as_str).unwrap_or(""));
            }
            "NodeCodeBlockFenceInfoMarker" => {
                if let Some(info) = node.get("CodeBlockInfo").and_then(Value::as_str) {
                    out.push_str(&String::from_utf8_lossy(&base64_decode(info)));
                }
            }
            "NodeLink" => {
                let link_type = node.get("LinkType").and_then(Value::as_u64).unwrap_or(0);
                if link_type == 3 {
                    if let Some(label) = node.get("LinkRefLabel").and_then(Value::as_str) {
                        out.push_str(&String::from_utf8_lossy(&base64_decode(label)));
                    }
                }
            }
            _ => {}
        }
        if let Some(children) = node.get("Children").and_then(Value::as_array) {
            for child in children {
                visit(child, out);
            }
        }
    }
    let mut out = String::new();
    visit(node, &mut out);
    out
}

/// 对应 setextHeadingLen：按最后一行的显示宽度算（非 ASCII 算 2），空则 3。
fn setext_heading_len(node: &Value) -> usize {
    fn visit(node: &Value, out: &mut String) {
        let node_type = node.get("Type").and_then(Value::as_str).unwrap_or("");
        if node_type == "NodeText" || node_type == "NodeLinkText" || node_type == "NodeSoftBreak" {
            out.push_str(node.get("Data").and_then(Value::as_str).unwrap_or(""));
        }
        if let Some(children) = node.get("Children").and_then(Value::as_array) {
            for child in children {
                visit(child, out);
            }
        }
    }
    let mut content = String::new();
    visit(node, &mut content);
    let content = content.replace(CARET, "");
    let last_line = content.split('\n').next_back().unwrap_or("");
    let mut len = 0usize;
    for ch in last_line.chars() {
        if ch.len_utf8() > 1 {
            len += 2;
        } else {
            len += 1;
        }
    }
    if len == 0 {
        len = 3;
    }
    len
}

impl<'a> Renderer for IrRenderer<'a> {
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
        IrRenderer::enter(self, node, ancestors, previous, next)
    }

    fn exit(&mut self, node: &Value, ancestors: &[&Value]) -> Status {
        IrRenderer::exit(self, node, ancestors)
    }
}

const HEADING_LEVEL: &[u8] = b" 123456";

impl<'a> IrRenderer<'a> {
    pub fn new(options: &'a RenderOptions) -> Self {
        Self {
            options,
            writer: Writer::new(),
            heading_ids: Vec::new(),
            heading_index: 0,
            link_ref_defs: std::collections::HashMap::new(),
            skip_next_caret: false,
            image_caret_pending: false,
            footnote_index: Vec::new(),
        }
    }

    pub fn render(mut self, tree: &Value) -> String {
        self.heading_ids = super::render_base::collect_heading_ids(tree);
        self.link_ref_defs = super::render_base::collect_link_ref_defs(tree);
        self.footnote_index = super::render_base::collect_footnotes_defs(tree);
        self.walk(tree, &[], None, None);
        self.writer.out
    }

    // ---------- 输出原语（转发到共用底座，见 render_base.rs） ----------

    fn write(&mut self, content: &[u8]) {
        self.writer.write(content);
    }

    fn write_str(&mut self, content: &str) {
        self.writer.write_str(content);
    }

    fn write_byte(&mut self, byte: u8) {
        self.writer.write_byte(byte);
    }

    fn newline(&mut self) {
        self.writer.newline();
    }

    fn tag(&mut self, name: &str, attrs: &[(&str, String)], self_closing: bool) {
        self.writer.tag(name, attrs, self_closing);
    }

    fn marker_span(&mut self, extra_class: &str, content: &str) {
        self.writer.marker_span(extra_class, content);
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
        match node_type {
            "NodeDocument" => Status::Continue,
            "NodeParagraph" => self.render_paragraph(ancestors, true),
            "NodeText" => self.render_text(node, ancestors),
            "NodeHeading" => self.render_heading(node, true),
            // IR 里 # 标记由 render_heading 自己输出，这里什么都不做
            "NodeHeadingC8hMarker" => Status::Continue,
            "NodeHeadingID" => {
                let tokens = data_bytes(node);
                let text = String::from_utf8_lossy(&tokens).into_owned();
                self.tag(
                    "span",
                    &[
                        ("data-type", "heading-id".to_string()),
                        ("class", "vditor-ir__marker".to_string()),
                    ],
                    false,
                );
                self.write_str(&format!(" {{{text}}}"));
                self.tag("/span", &[], false);
                Status::Continue
            }
            "NodeThematicBreak" => {
                self.tag("hr", &[("data-block", "0".to_string())], true);
                Status::Continue
            }
            "NodeBlockquote" => {
                if self.writer.disable_tags == 0 {
                    self.write_str("<blockquote data-block=\"0\">");
                }
                Status::Continue
            }
            // IR 里引用标记不输出
            "NodeBlockquoteMarker" => Status::Continue,
            "NodeList" => self.render_list(node, true),
            "NodeListItem" => self.render_list_item(node, true),
            "NodeTaskListItemMarker" => self.render_task_list_item_marker(node),
            "NodeCodeSpan" => {
                self.render_span_node(node, previous, next);
                Status::Continue
            }
            "NodeCodeSpanOpenMarker" => {
                let len = ancestors
                    .last()
                    .and_then(|parent| parent.get("CodeMarkerLen"))
                    .and_then(Value::as_u64)
                    .unwrap_or(1);
                let mut marker = "`".repeat(len as usize);
                // 后面紧跟反引号时补空格
                if let Some(follow) = next {
                    if data_bytes(follow).starts_with(b"`") {
                        marker.push(' ');
                    }
                }
                self.marker_span("", &marker);
                self.tag("code", &[("data-newline", "1".to_string())], false);
                Status::Continue
            }
            "NodeCodeSpanContent" => {
                let tokens = data_bytes(node);
                let escaped = html::escape_html(&tokens);
                self.write(&escaped);
                Status::Continue
            }
            "NodeCodeSpanCloseMarker" => {
                self.tag("/code", &[], false);
                let len = ancestors
                    .last()
                    .and_then(|parent| parent.get("CodeMarkerLen"))
                    .and_then(Value::as_u64)
                    .unwrap_or(1);
                let mut marker = String::new();
                if let Some(prev) = previous {
                    if data_bytes(prev).ends_with(b"`") {
                        marker.push(' ');
                    }
                }
                marker.push_str(&"`".repeat(len as usize));
                self.marker_span("", &marker);
                Status::Continue
            }
            "NodeEmphasis" | "NodeStrong" | "NodeLink" => {
                self.render_span_node(node, previous, next);
                Status::Continue
            }
            "NodeImage" => self.render_image(node, previous, next, true),
            "NodeEmA6kOpenMarker" => {
                self.marker_span("vditor-ir__marker--bi", "*");
                self.tag("em", &[("data-newline", "1".to_string())], false);
                Status::Continue
            }
            "NodeEmU8eOpenMarker" => {
                self.marker_span("vditor-ir__marker--bi", "_");
                self.tag("em", &[("data-newline", "1".to_string())], false);
                Status::Continue
            }
            "NodeEmA6kCloseMarker" => {
                self.tag("/em", &[], false);
                self.marker_span("vditor-ir__marker--bi", "*");
                Status::Continue
            }
            "NodeEmU8eCloseMarker" => {
                self.tag("/em", &[], false);
                self.marker_span("vditor-ir__marker--bi", "_");
                Status::Continue
            }
            "NodeStrongA6kOpenMarker" => {
                self.marker_span("vditor-ir__marker--bi", "**");
                self.tag("strong", &[("data-newline", "1".to_string())], false);
                Status::Continue
            }
            "NodeStrongU8eOpenMarker" => {
                self.marker_span("vditor-ir__marker--bi", "__");
                self.tag("strong", &[("data-newline", "1".to_string())], false);
                Status::Continue
            }
            "NodeStrongA6kCloseMarker" => {
                self.tag("/strong", &[], false);
                self.marker_span("vditor-ir__marker--bi", "**");
                Status::Continue
            }
            "NodeStrongU8eCloseMarker" => {
                self.tag("/strong", &[], false);
                self.marker_span("vditor-ir__marker--bi", "__");
                Status::Continue
            }
            // 删除线：IR 里的标记符不带 --bi 后缀，单波浪线和双波浪线各一种
            "NodeStrikethrough" => {
                self.render_span_node(node, previous, next);
                Status::Continue
            }
            "NodeStrikethrough1OpenMarker" => {
                self.marker_span("", "~");
                self.tag("s", &[("data-newline", "1".to_string())], false);
                Status::Continue
            }
            "NodeStrikethrough1CloseMarker" => {
                self.tag("/s", &[], false);
                self.marker_span("", "~");
                Status::Continue
            }
            "NodeStrikethrough2OpenMarker" => {
                self.marker_span("", "~~");
                self.tag("s", &[("data-newline", "1".to_string())], false);
                Status::Continue
            }
            "NodeStrikethrough2CloseMarker" => {
                self.tag("/s", &[], false);
                self.marker_span("", "~~");
                Status::Continue
            }
            "NodeHardBreak" => {
                self.tag("br", &[], true);
                Status::Continue
            }
            "NodeSoftBreak" => {
                self.write_byte(b'\n');
                Status::Continue
            }
            "NodeLinkText" => self.render_link_text(node, ancestors),
            "NodeLinkDest" => {
                // 链接引用形式（LinkType 3）不输出目标
                if is_link_ref_parent(ancestors) {
                    return Status::Continue;
                }
                let tokens = data_bytes(node);
                let escaped = html::escape_html(&tokens);
                let text = String::from_utf8_lossy(&escaped).into_owned();
                self.marker_span("vditor-ir__marker--link", &text);
                Status::Continue
            }
            "NodeLinkTitle" => {
                // 链接引用形式不输出标题
                let parent = ancestors.last().copied();
                if parent.and_then(|p| p.get("Type")).and_then(Value::as_str) == Some("NodeLink")
                    && parent
                        .and_then(|p| p.get("LinkType"))
                        .and_then(Value::as_u64)
                        == Some(3)
                {
                    return Status::Continue;
                }
                // 注意：Lute 这里不转义，原文两边加双引号
                let tokens = data_bytes(node);
                let text = String::from_utf8_lossy(&tokens).into_owned();
                self.tag(
                    "span",
                    &[(
                        "class",
                        "vditor-ir__marker vditor-ir__marker--title".to_string(),
                    )],
                    false,
                );
                self.write_byte(b'"');
                self.write_str(&text);
                self.write_byte(b'"');
                self.tag("/span", &[], false);
                Status::Continue
            }
            "NodeLinkSpace" => {
                // 链接引用形式不输出
                let parent = ancestors.last().copied();
                if parent.and_then(|p| p.get("Type")).and_then(Value::as_str) == Some("NodeLink")
                    && parent
                        .and_then(|p| p.get("LinkType"))
                        .and_then(Value::as_u64)
                        == Some(3)
                {
                    return Status::Continue;
                }
                // 注意是裸空格，不包 span
                self.write_byte(b' ');
                Status::Continue
            }
            "NodeBang" => {
                self.marker_span("", "!");
                Status::Continue
            }
            "NodeOpenBracket" => {
                self.marker_span("vditor-ir__marker--bracket", "[");
                Status::Continue
            }
            "NodeCloseBracket" => {
                self.marker_span("vditor-ir__marker--bracket", "]");
                // 链接引用时把标签补在后面，标签和正文不同才补
                let parent = ancestors.last().copied();
                let link_type = parent
                    .and_then(|p| p.get("LinkType"))
                    .and_then(Value::as_u64)
                    .unwrap_or(0);
                if link_type == 3 {
                    if let Some(link) = parent {
                        let label = link
                            .get("LinkRefLabel")
                            .and_then(Value::as_str)
                            .map(|text| base64_decode(text))
                            .unwrap_or_default();
                        let link_text = child_tokens_opt(link, "NodeLinkText").unwrap_or_default();
                        let same = label
                            .iter()
                            .map(|byte| byte.to_ascii_lowercase())
                            .eq(link_text.iter().map(|byte| byte.to_ascii_lowercase()));
                        if !same {
                            self.tag(
                                "span",
                                &[(
                                    "class",
                                    "vditor-ir__marker vditor-ir__marker--link".to_string(),
                                )],
                                false,
                            );
                            self.write_byte(b'[');
                            self.write(&label);
                            self.write_byte(b']');
                            self.tag("/span", &[], false);
                        }
                    }
                }
                Status::Continue
            }
            "NodeOpenParen" | "NodeCloseParen" => {
                // 链接引用形式不输出括号
                if is_link_ref_parent(ancestors) {
                    return Status::Continue;
                }
                let token = if node_type == "NodeOpenParen" { "(" } else { ")" };
                self.marker_span("vditor-ir__marker--paren", token);
                Status::Continue
            }
            "NodeOpenBrace" => {
                self.marker_span("vditor-ir__marker--brace", "{");
                Status::Continue
            }
            "NodeCloseBrace" => {
                self.marker_span("vditor-ir__marker--brace", "}");
                Status::Continue
            }
            "NodeLess" | "NodeGreater" | "NodeBackslashContent" => {
                let tokens = data_bytes(node);
                let escaped = html::escape_html(&tokens);
                self.write(&escaped);
                Status::Continue
            }
            "NodeHTMLEntity" => {
                // Lute 用单独的 HtmlEntityTokens 字段（JSON 里 base64）保留原文
                let raw = node
                    .get("HtmlEntityTokens")
                    .and_then(Value::as_str)
                    .map(|text| base64_decode(text))
                    .unwrap_or_else(|| data_bytes(node));
                self.render_span_node(node, previous, next);
                self.tag(
                    "code",
                    &[
                        ("data-newline", "1".to_string()),
                        (
                            "class",
                            "vditor-ir__marker vditor-ir__marker--pre".to_string(),
                        ),
                        ("data-type", "html-entity".to_string()),
                    ],
                    false,
                );
                let escaped = html::escape_html(&raw);
                self.write(&escaped);
                self.tag("/code", &[], false);
                self.tag(
                    "span",
                    &[
                        ("class", "vditor-ir__preview".to_string()),
                        ("data-render", "2".to_string()),
                    ],
                    false,
                );
                self.tag("code", &[], false);
                self.write(&raw);
                self.tag("/code", &[], false);
                self.tag("/span", &[], false);
                self.tag("/span", &[], false);
                Status::Continue
            }
            "NodeBackslash" => {
                self.render_span_node(node, previous, next);
                self.marker_span("vditor-ir__marker--bi", "\\");
                Status::Continue
            }
            "NodeInlineHTML" => {
                self.render_inline_html(node, ancestors, previous, next);
                Status::Continue
            }
            "NodeHTMLBlock" => self.render_html_block(node),
            "NodeLinkRefDefBlock" => {
                if self.writer.disable_tags == 0 {
                    self.write_str("<div data-block=\"0\" data-type=\"link-ref-defs-block\">");
                }
                Status::Continue
            }
            "NodeLinkRefDef" => {
                let label = data_string(node);
                let dest = super::render_base::first_link_dest(node);
                if self.writer.disable_tags == 0 {
                    self.write_str(&format!("[{label}]:"));
                    if dest != CARET.to_string() {
                        self.write_str(" ");
                    }
                    self.write_str(&dest);
                    self.write_byte(b'\n');
                }
                Status::SkipChildren
            }
            "NodeCodeBlock" => self.render_code_block(node, true),
            "NodeCodeBlockFenceOpenMarker" => {
                let tokens = data_bytes(node);
                let marker = if tokens.is_empty() { "```".to_string() } else { String::from_utf8_lossy(&tokens).into_owned() };
                self.tag("span", &[("data-type", "code-block-open-marker".to_string())], false);
                self.write_str(&marker);
                self.tag("/span", &[], false);
                Status::Continue
            }
            "NodeCodeBlockFenceInfoMarker" => {
                let info = ancestors
                    .last()
                    .and_then(|parent| parent.get("CodeBlockInfo"))
                    .and_then(Value::as_str)
                    .map(|text| base64_decode(text))
                    .unwrap_or_default();
                let info = String::from_utf8_lossy(&info).into_owned();
                let mut buffer = [0u8; 4];
                let zwsp = ZWSP.encode_utf8(&mut buffer).to_string();
                self.tag(
                    "span",
                    &[
                        ("class", "vditor-ir__marker vditor-ir__marker--info".to_string()),
                        ("data-type", "code-block-info".to_string()),
                    ],
                    false,
                );
                self.write_str(&format!("{zwsp}{info}"));
                self.tag("/span", &[], false);
                Status::Continue
            }
            "NodeCodeBlockFenceCloseMarker" => {
                let tokens = data_bytes(node);
                let marker = if tokens.is_empty() { "```".to_string() } else { String::from_utf8_lossy(&tokens).into_owned() };
                self.tag("span", &[("data-type", "code-block-close-marker".to_string())], false);
                self.write_str(&marker);
                self.tag("/span", &[], false);
                Status::Continue
            }
            "NodeCodeBlockCode" => self.render_code_block_code(node, ancestors),
            "NodeYamlFrontMatter" => {
                self.render_div_node(node);
                Status::Continue
            }
            "NodeYamlFrontMatterOpenMarker" => {
                self.tag(
                    "span",
                    &[("data-type", "yaml-front-matter-open-marker".to_string())],
                    false,
                );
                self.write_str("---");
                self.tag("/span", &[], false);
                Status::Continue
            }
            "NodeYamlFrontMatterContent" => {
                let tokens = trim_space(&data_bytes(node));
                let caret_bytes = CARET.to_string().into_bytes();
                let is_empty = tokens.is_empty() || tokens == caret_bytes;
                self.tag("pre", &[("class", "vditor-ir__marker--pre".to_string())], false);
                self.tag(
                    "code",
                    &[
                        ("data-type", "yaml-front-matter".to_string()),
                        ("class", "language-yaml".to_string()),
                    ],
                    false,
                );
                if is_empty {
                    self.write_str(FRONT_END_CARET);
                    self.write_byte(b'\n');
                } else {
                    let escaped = html::escape_html(&tokens);
                    self.write(&escaped);
                }
                self.write_str("</code></pre>");
                Status::Continue
            }
            "NodeYamlFrontMatterCloseMarker" => {
                self.tag(
                    "span",
                    &[("data-type", "yaml-front-matter-close-marker".to_string())],
                    false,
                );
                self.write_str("---");
                self.tag("/span", &[], false);
                Status::Continue
            }
            // 表格：td/th 用 align 属性，空单元格补一个空格，table 带 data-type
            "NodeTable" => {
                self.tag(
                    "table",
                    &[
                        ("data-block", "0".to_string()),
                        ("data-type", "table".to_string()),
                    ],
                    false,
                );
                Status::Continue
            }
            "NodeTableHead" => {
                self.tag("thead", &[], false);
                Status::Continue
            }
            "NodeTableRow" => {
                self.tag("tr", &[], false);
                Status::Continue
            }
            "NodeTableCell" => {
                let in_head = ancestors
                    .get(ancestors.len().saturating_sub(2))
                    .and_then(|grandparent| grandparent.get("Type"))
                    .and_then(Value::as_str)
                    == Some("NodeTableHead");
                let tag = if in_head { "th" } else { "td" };
                let align = node
                    .get("TableCellAlign")
                    .and_then(Value::as_i64)
                    .unwrap_or(0);
                let mut attrs: Vec<(&str, String)> = Vec::new();
                match align {
                    1 => attrs.push(("align", "left".to_string())),
                    2 => attrs.push(("align", "center".to_string())),
                    3 => attrs.push(("align", "right".to_string())),
                    _ => {}
                }
                self.tag(tag, &attrs, false);
                let has_child = node
                    .get("Children")
                    .and_then(Value::as_array)
                    .map(|items| !items.is_empty())
                    .unwrap_or(false);
                if !has_child {
                    self.write_byte(b' ');
                }
                Status::Continue
            }
            "NodeInlineMath" => {
                self.render_span_node(node, previous, next);
                Status::Continue
            }
            "NodeInlineMathOpenMarker" => {
                self.marker_span("", "$");
                self.tag(
                    "code",
                    &[
                        ("data-newline", "1".to_string()),
                        (
                            "class",
                            "vditor-ir__marker vditor-ir__marker--pre".to_string(),
                        ),
                        ("data-type", "math-inline".to_string()),
                    ],
                    false,
                );
                Status::Continue
            }
            "NodeInlineMathContent" => {
                let tokens = data_bytes(node);
                let escaped = html::escape_html(&tokens);
                self.write(&escaped);
                self.tag("/code", &[], false);
                self.tag(
                    "span",
                    &[
                        ("class", "vditor-ir__preview".to_string()),
                        ("data-render", "2".to_string()),
                    ],
                    false,
                );
                self.tag("span", &[("class", "language-math".to_string())], false);
                let mut preview = String::from_utf8_lossy(&tokens).replace(CARET, "");
                // 表格单元格里的 | 要还原，见 vditor#1550。
                // 必须沿祖先链找，直接父是 NodeInlineMath。
                if super::render_base::parent_is(ancestors, "NodeTableCell") {
                    preview = preview.replace("\\|", "|");
                }
                let escaped_preview = html::escape_html(preview.as_bytes());
                self.write(&escaped_preview);
                self.tag("/span", &[], false);
                self.tag("/span", &[], false);
                Status::Continue
            }
            "NodeInlineMathCloseMarker" => {
                self.marker_span("", "$");
                Status::Continue
            }
            // 数学块：块容器走 render_div_node，标记符各包一层 span
            "NodeMathBlock" => {
                self.render_div_node(node);
                Status::Continue
            }
            "NodeMathBlockOpenMarker" => {
                self.tag(
                    "span",
                    &[("data-type", "math-block-open-marker".to_string())],
                    false,
                );
                self.write_str("$$");
                self.tag("/span", &[], false);
                Status::Continue
            }
            "NodeMathBlockContent" => {
                let tokens = trim_space(&data_bytes(node));
                let caret_bytes = CARET.to_string().into_bytes();
                let is_empty = tokens.is_empty() || tokens == caret_bytes;
                let mut class = "vditor-ir__marker--pre".to_string();
                if self.options.vditor_math_block_preview {
                    class.push_str(" vditor-ir__marker");
                }
                self.tag("pre", &[("class", class)], false);
                self.tag(
                    "code",
                    &[
                        ("data-type", "math-block".to_string()),
                        ("class", "language-math".to_string()),
                    ],
                    false,
                );
                if is_empty {
                    self.write_str(FRONT_END_CARET);
                    self.write_byte(b'\n');
                } else {
                    let escaped = html::escape_html(&tokens);
                    self.write(&escaped);
                }
                self.write_str("</code></pre>");
                if self.options.vditor_math_block_preview {
                    self.tag(
                        "pre",
                        &[
                            ("class", "vditor-ir__preview".to_string()),
                            ("data-render", "2".to_string()),
                        ],
                        false,
                    );
                    self.tag(
                        "div",
                        &[
                            ("data-type", "math-block".to_string()),
                            ("class", "language-math".to_string()),
                        ],
                        false,
                    );
                    let preview = String::from_utf8_lossy(&tokens).replace(CARET, "");
                    let escaped_preview = html::escape_html(preview.as_bytes());
                    self.write(&escaped_preview);
                    self.write_str("</div></pre>");
                }
                Status::Continue
            }
            "NodeMathBlockCloseMarker" => {
                self.tag(
                    "span",
                    &[("data-type", "math-block-close-marker".to_string())],
                    false,
                );
                self.write_str("$$");
                self.tag("/span", &[], false);
                Status::Continue
            }
            // emoji 容器：前面没有文本时先补一个零宽空格，然后包一层 span
            "NodeEmoji" => {
                // Lute 用的是 node.PreviousNodeText()，那是 ast 层的 Text()，
                // 不包含 emoji 别名。所以“前一个兄弟也是 emoji”时它算出来是空的，
                // 会照样补零宽空格——这里要用 previous_text 而不是 ir_text。
                let before = super::render_base::previous_text(previous).replace(CARET, "");
                if before.is_empty() {
                    self.write_str(&ZWSP.to_string());
                }
                self.render_span_node(node, previous, next);
                Status::Continue
            }
            "NodeEmojiAlias" => Status::Continue,
            "NodeEmojiImg" | "NodeEmojiUnicode" => {
                self.tag("span", &[("data-render", "2".to_string())], false);
                let tokens = data_bytes(node);
                self.write(&tokens);
                self.tag("/span", &[], false);
                self.marker_span("", &alias_of(node));
                Status::Continue
            }
            // 脚注：定义块用 div 包，定义逐条成 div，引用处写 sup
            "NodeFootnotesDefBlock" => {
                self.write_str("<div data-block=\"0\" data-type=\"footnotes-block\">");
                Status::Continue
            }
            "NodeFootnotesDef" => self.render_footnotes_def(node, ancestors),
            "NodeFootnotesRef" => self.render_footnotes_ref(node, previous),
            _ => self.render_default(node),
        }
    }

    fn exit(&mut self, node: &Value, ancestors: &[&Value]) -> Status {
        let Some(node_type) = node.get("Type").and_then(Value::as_str) else {
            return Status::Continue;
        };
        match node_type {
            "NodeParagraph" => self.render_paragraph(ancestors, false),
            "NodeHeading" => self.render_heading(node, false),
            "NodeBlockquote" => {
                if self.writer.disable_tags == 0 {
                    self.write_str("</blockquote>");
                }
                Status::Continue
            }
            "NodeList" => self.render_list(node, false),
            "NodeListItem" => self.render_list_item(node, false),
            "NodeEmphasis" | "NodeStrong" | "NodeLink" | "NodeCodeSpan" | "NodeBackslash"
            | "NodeEmoji" | "NodeInlineMath" | "NodeStrikethrough" => {
                self.tag("/span", &[], false);
                Status::Continue
            }
            "NodeMathBlock" => {
                self.write_str("</div>");
                Status::Continue
            }
            "NodeTable" => {
                let children = node.get("Children").and_then(Value::as_array);
                if children
                    .map(|items| items.len() > 1)
                    .unwrap_or(false)
                {
                    self.tag("/tbody", &[], false);
                }
                self.tag("/table", &[], false);
                Status::Continue
            }
            "NodeTableHead" => {
                self.tag("/thead", &[], false);
                let has_next = ancestors
                    .last()
                    .and_then(|parent| parent.get("Children"))
                    .and_then(Value::as_array)
                    .and_then(|items| {
                        items.iter().position(|item| std::ptr::eq(item, node))
                    })
                    .map(|position| {
                        ancestors
                            .last()
                            .and_then(|parent| parent.get("Children"))
                            .and_then(Value::as_array)
                            .map(|items| position + 1 < items.len())
                            .unwrap_or(false)
                    })
                    .unwrap_or(false);
                if has_next {
                    self.tag("tbody", &[], false);
                }
                Status::Continue
            }
            "NodeTableRow" => {
                self.tag("/tr", &[], false);
                Status::Continue
            }
            "NodeTableCell" => {
                let in_head = ancestors
                    .get(ancestors.len().saturating_sub(2))
                    .and_then(|grandparent| grandparent.get("Type"))
                    .and_then(Value::as_str)
                    == Some("NodeTableHead");
                self.tag(if in_head { "/th" } else { "/td" }, &[], false);
                Status::Continue
            }
            "NodeImage" => self.render_image(node, None, None, false),
            "NodeCodeBlock" => self.render_code_block(node, false),
            "NodeLinkRefDefBlock" => {
                if self.writer.disable_tags == 0 {
                    self.write_str("</div>");
                }
                Status::Continue
            }
            // 对应 renderYamlFrontMatter 的 exiting，直接写不收 disable_tags
            "NodeYamlFrontMatter" => {
                self.write_str("</div>");
                Status::Continue
            }
            // 脚注定义块的收口
            "NodeFootnotesDefBlock" => {
                self.write_str("</div>");
                Status::Continue
            }
            _ => self.render_default(node),
        }
    }

    /// 对应 renderFootnotesDef：定义以 `[标签]: ` 开头，内容按正常节点渲染。
    fn render_footnotes_def(&mut self, node: &Value, ancestors: &[&Value]) -> Status {
        self.write_str("<div data-type=\"footnotes-def\">");
        self.write_str(&format!("[{}]: ", data_string(node)));
        // 定义内容要按渲染器自己的分发表走一遍，然后跳过默认的子节点递归
        let mut chain: Vec<&Value> = ancestors.to_vec();
        chain.push(node);
        if let Some(children) = node.get("Children").and_then(Value::as_array) {
            for (index, child) in children.iter().enumerate() {
                let last = if index > 0 {
                    Some(&children[index - 1])
                } else {
                    None
                };
                let follow = children.get(index + 1);
                self.walk(child, &chain, last, follow);
            }
        }
        self.write_str("</div>");
        Status::SkipChildren
    }

    /// 对应 renderFootnotesRef：IR 里要把 `[标签]` 这些标记符也画出来。
    fn render_footnotes_ref(&mut self, node: &Value, previous: Option<&Value>) -> Status {
        let before = previous_ir_text(previous).replace(CARET, "");
        if before.is_empty() {
            self.write_str(&ZWSP.to_string());
        }
        let tokens = data_bytes(node);
        let Some((index, def)) = super::render_base::find_footnotes_def(
            &self.footnote_index,
            &tokens,
            true,
        ) else {
            return Status::Continue;
        };
        let index_str = index.to_string();
        let label = super::render_base::sub_str(&html::escape_html_str(&node_text(def)), 24);
        let ref_label = node
            .get("FootnotesRefLabel")
            .and_then(Value::as_str)
            .map(base64_decode)
            .map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
            .unwrap_or_default();
        // 插入符在节点自身文本里时整块展开
        let expand = String::from_utf8_lossy(&tokens).contains(CARET);
        let class = if expand {
            "vditor-ir__node vditor-ir__node--expand vditor-tooltipped vditor-tooltipped__s"
        } else {
            "vditor-ir__node vditor-tooltipped vditor-tooltipped__s"
        };
        self.tag(
            "sup",
            &[
                ("data-type", "footnotes-ref".to_string()),
                ("class", class.to_string()),
                ("aria-label", label),
                ("data-footnotes-label", ref_label),
            ],
            false,
        );
        self.marker_span("vditor-ir__marker--bracket", "[");
        self.marker_span("vditor-ir__marker--link", &String::from_utf8_lossy(&tokens));
        self.tag(
            "span",
            &[
                ("class", "vditor-ir__marker--hide".to_string()),
                ("data-render", "1".to_string()),
            ],
            false,
        );
        self.write_str(&index_str);
        self.tag("/span", &[], false);
        self.marker_span("vditor-ir__marker--bracket", "]");
        self.write_str("</sup>");
        self.write_str(&ZWSP.to_string());
        Status::Continue
    }

    // ---------- 各节点 ----------

    /// 对应 renderDefault：没登记渲染函数的节点把这句话原样写进输出，进、出各一次。
    fn render_default(&mut self, node: &Value) -> Status {
        let node_type = node.get("Type").and_then(Value::as_str).unwrap_or("");
        if super::registered::is_registered(super::registered::IR, node_type) {
            return Status::Continue;
        }
        let tokens = data_bytes(node);
        self.write_str(&super::registered::not_found(node_type, &tokens));
        Status::Continue
    }

    fn render_paragraph(&mut self, ancestors: &[&Value], entering: bool) -> Status {
        if ancestors.len() >= 2 {
            let grandparent = ancestors[ancestors.len() - 2];
            if grandparent.get("Type").and_then(Value::as_str) == Some("NodeList") {
                let tight = grandparent
                    .get("ListData")
                    .and_then(|data| data.get("Tight"))
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                if tight {
                    return Status::Continue;
                }
            }
        }
        if entering {
            self.tag("p", &[("data-block", "0".to_string())], false);
        } else {
            self.tag("/p", &[], false);
        }
        Status::Continue
    }

    fn render_text(&mut self, node: &Value, ancestors: &[&Value]) -> Status {
        let is_empty_table_caret = ancestors.last().is_some_and(|parent| {
            parent.get("Type").and_then(Value::as_str) == Some("NodeTableCell")
                && parent
                    .get("Children")
                    .and_then(Value::as_array)
                    .and_then(|children| children.first())
                    .is_some_and(|first| std::ptr::eq(first, node))
                && data_bytes(node) == CARET.to_string().as_bytes()
        });
        let mut tokens = data_bytes(node);
        if is_empty_table_caret {
            tokens.push(b' ');
        }
        // 图片把插入符挪到前面去了，这里要把它从开头删掉
        if self.skip_next_caret {
            self.skip_next_caret = false;
            let caret_bytes = CARET.to_string().into_bytes();
            if tokens.starts_with(&caret_bytes) {
                tokens.drain(..caret_bytes.len());
            }
        }
        if self.options.fix_term_typo {
            super::options::fix_term_typo(&mut tokens, &self.options.terms);
        }
        // 不是「插入符加零宽空格」时删掉零宽空格
        let mut buffer = [0u8; 4];
        let mut caret_pair = CARET.encode_utf8(&mut buffer).to_string();
        caret_pair.push(ZWSP);
        if tokens != caret_pair.as_bytes() {
            let text = String::from_utf8_lossy(&tokens).into_owned();
            let cleaned: String = text.chars().filter(|ch| *ch != ZWSP).collect();
            tokens = cleaned.into_bytes();
        }
        let escaped = html::escape_html(&tokens);
        self.write(&escaped);
        Status::Continue
    }

    fn render_heading(&mut self, node: &Value, entering: bool) -> Status {
        let level = node
            .get("HeadingLevel")
            .and_then(Value::as_u64)
            .unwrap_or(1)
            .clamp(1, 6) as usize;
        let tag = HEADING_LEVEL[level] as char;
        let setext = node
            .get("HeadingSetext")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        if entering {
            // 正文或显式 ID 里有插入符时整块展开
            let text = node_text(node);
            let id_tokens = find_child_by_type(node, "NodeHeadingID")
                .map(data_bytes)
                .unwrap_or_default();
            let id_text = String::from_utf8_lossy(&id_tokens).into_owned();
            let expand = text.contains(CARET) || id_text.contains(CARET);
            let class = if expand {
                "vditor-ir__node vditor-ir__node--expand"
            } else {
                "vditor-ir__node"
            };
            // 有显式 {#id} 就用原文，否则用预先算好的规范化 id
            let id = if id_text.is_empty() {
                self.heading_ids
                    .get(self.heading_index)
                    .cloned()
                    .unwrap_or_default()
            } else {
                id_text
            };
            self.heading_index += 1;
            let marker = if !setext {
                "#"
            } else if level == 1 {
                "="
            } else {
                "-"
            };
            self.write_str(&format!(
                "<h{tag} data-block=\"0\" class=\"{class}\" id=\"ir-{id}\" data-marker=\"{marker}\">"
            ));
            // 非 setext 的 # 标记在开头输出
            if !setext {
                self.tag(
                    "span",
                    &[
                        (
                            "class",
                            "vditor-ir__marker vditor-ir__marker--heading".to_string(),
                        ),
                        ("data-type", "heading-marker".to_string()),
                    ],
                    false,
                );
                self.write_str(&format!("{} ", "#".repeat(level)));
                self.tag("/span", &[], false);
            }
        } else {
            // setext 的横线在关闭标签前补
            if setext {
                self.tag(
                    "span",
                    &[
                        (
                            "class",
                            "vditor-ir__marker vditor-ir__marker--heading".to_string(),
                        ),
                        ("data-type", "heading-marker".to_string()),
                        ("data-render", "2".to_string()),
                    ],
                    false,
                );
                self.newline();
                let len = setext_heading_len(node);
                let line = if level == 1 { "=" } else { "-" };
                self.write_str(&line.repeat(len));
                self.tag("/span", &[], false);
            }
            self.write_str(&format!("</h{tag}>"));
        }
        Status::Continue
    }

    /// 对应 renderSpanNode：给行内节点包一层 span.vditor-ir__node。
    fn render_span_node(&mut self, node: &Value, previous: Option<&Value>, next: Option<&Value>) {
        let node_type = node.get("Type").and_then(Value::as_str).unwrap_or("");
        let link_type = node.get("LinkType").and_then(Value::as_u64).unwrap_or(0);
        let data_type = match node_type {
            "NodeEmphasis" => "em",
            "NodeStrong" => "strong",
            "NodeStrikethrough" => "s",
            "NodeMark" => "mark",
            "NodeSup" => "sup",
            "NodeSub" => "sub",
            "NodeLink" => {
                if link_type != 3 {
                    "a"
                } else {
                    "link-ref"
                }
            }
            "NodeImage" => "img",
            "NodeCodeSpan" => "code",
            "NodeEmoji" => "emoji",
            "NodeInlineHTML" => "html-inline",
            "NodeHTMLEntity" => "html-entity",
            "NodeBackslash" => "backslash",
            _ => "inline-node",
        };
        let text = ir_text(node);
        let class = if text.contains(CARET) || previous_ir_text(previous).ends_with(CARET) {
            "vditor-ir__node vditor-ir__node--expand"
        } else {
            match next {
                Some(follow) if ir_text(follow).starts_with(CARET) => {
                    "vditor-ir__node vditor-ir__node--expand"
                }
                _ => "vditor-ir__node",
            }
        };
        self.tag(
            "span",
            &[("data-type", data_type.to_string()), ("class", class.to_string())],
            false,
        );
    }

    fn render_link_text(&mut self, node: &Value, ancestors: &[&Value]) -> Status {
        let parent = ancestors.last().copied();
        let parent_type = parent
            .and_then(|p| p.get("Type"))
            .and_then(Value::as_str)
            .unwrap_or("");
        let link_type = parent
            .and_then(|p| p.get("LinkType"))
            .and_then(Value::as_u64)
            .unwrap_or(0);
        if parent_type == "NodeImage" {
            self.tag("span", &[("class", "vditor-ir__marker vditor-ir__marker--bracket".to_string())], false);
        } else if link_type == 3 {
            self.tag("span", &[], false);
        } else {
            self.tag("span", &[("class", "vditor-ir__link".to_string())], false);
        }
        let tokens = data_bytes(node);
        self.write(&tokens);
        self.tag("/span", &[], false);
        Status::Continue
    }

    fn render_list(&mut self, node: &Value, entering: bool) -> Status {
        let list_data = node.get("ListData");
        let typ = list_data
            .and_then(|data| data.get("Typ"))
            .and_then(Value::as_u64)
            .unwrap_or(0);
        let bullet_char = list_data
            .and_then(|data| data.get("BulletChar"))
            .and_then(Value::as_u64)
            .unwrap_or(0);
        let is_ordered = typ == 1 || (typ == 3 && bullet_char == 0);
        let tag = if is_ordered { "ol" } else { "ul" };
        if entering {
            let mut attrs: Vec<(&str, String)> = Vec::new();
            let tight = list_data
                .and_then(|data| data.get("Tight"))
                .and_then(Value::as_bool)
                .unwrap_or(false);
            if tight {
                attrs.push(("data-tight", "true".to_string()));
            }
            if bullet_char == 0 {
                let start = list_data
                    .and_then(|data| data.get("Start"))
                    .and_then(Value::as_i64)
                    .unwrap_or(0);
                if start != 1 {
                    attrs.push(("start", start.to_string()));
                }
            }
            if let Some(marker) = super::render_base::list_marker(node, typ) {
                attrs.push(("data-marker", marker));
            }
            attrs.push(("data-block", "0".to_string()));
            self.tag(tag, &attrs, false);
        } else {
            self.tag(&format!("/{tag}"), &[], false);
        }
        Status::Continue
    }

    fn render_list_item(&mut self, node: &Value, entering: bool) -> Status {
        let list_data = node.get("ListData");
        let typ = list_data
            .and_then(|data| data.get("Typ"))
            .and_then(Value::as_u64)
            .unwrap_or(0);
        if entering {
            let mut attrs: Vec<(&str, String)> = Vec::new();
            if let Some(marker) = super::render_base::list_marker(node, typ) {
                attrs.push(("data-marker", marker));
            }
            // 任务列表项要带类，判据是 li.p.task 这个三层结构
            if typ == 3 && super::render_base::is_task_list_item(node) {
                attrs.push(("class", self.options.gfm_task_list_item_class.clone()));
            }
            // 注意：IR 版这里不补零宽空格，那是 wysiwyg 版才有的
            self.tag("li", &attrs, false);
        } else {
            self.tag("/li", &[], false);
        }
        Status::Continue
    }

    fn render_task_list_item_marker(&mut self, node: &Value) -> Status {
        let mut attrs: Vec<(&str, String)> = Vec::new();
        let checked = node
            .get("TaskListItemChecked")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        if checked {
            attrs.push(("checked", String::new()));
        }
        attrs.push(("type", "checkbox".to_string()));
        if self.options.data_task {
            attrs.push(("data-task", data_string(node)));
        }
        self.tag("input", &attrs, true);
        Status::Continue
    }

    fn render_html_block(&mut self, node: &Value) -> Status {
        if self.writer.disable_tags != 0 {
            return Status::SkipChildren;
        }
        let tokens = data_bytes(node);
        let trimmed = super::render_base::trim_space(&tokens);
        self.render_div_node(node);
        self.write_str("<pre class=\"vditor-ir__marker--pre vditor-ir__marker\">");
        self.write_str("<code data-type=\"html-block\">");
        let escaped = html::escape_html(&trimmed);
        self.write(&escaped);
        self.write_str("</code></pre>");
        self.write_str("<pre class=\"vditor-ir__preview\" data-render=\"2\">");
        // 预览段要先把插入符删掉，再走一遍 tagSrcPath
        let mut buffer = [0u8; 4];
        let caret_bytes = CARET.encode_utf8(&mut buffer).as_bytes().to_vec();
        let preview = super::render_base::replace_all_bytes(&trimmed, &caret_bytes, b"");
        let preview = super::render_base::tag_src_path(
            &self.options.link_base,
            &self.options.link_prefix,
            CARET,
            &preview,
        );
        self.write(&preview);
        self.write_str("</pre></div>");
        Status::SkipChildren
    }

    /// 对应 renderImage。
    ///
    /// 两个和别处不同的地方：
    /// - 属性顺序是 class 在前、data-type 在后（不走 renderSpanNode）
    /// - 链接引用形式的图片，src 要去引用定义里找，不能用自己的 LinkDest
    fn render_image(
        &mut self,
        node: &Value,
        _previous: Option<&Value>,
        next: Option<&Value>,
        entering: bool,
    ) -> Status {
        let need_reset_caret = next
            .map(|follow| {
                follow.get("Type").and_then(Value::as_str) == Some("NodeText")
                    && follow
                        .get("Data")
                        .and_then(Value::as_str)
                        .map(|text| text.starts_with(CARET))
                        .unwrap_or(false)
            })
            .unwrap_or(false);

        if entering {
            self.image_caret_pending = need_reset_caret;
            let text = ir_text(node);
            let mut class = "vditor-ir__node".to_string();
            if text.contains(CARET) || need_reset_caret {
                class.push_str(" vditor-ir__node--expand");
            }
            self.tag(
                "span",
                &[("class", class), ("data-type", "img".to_string())],
                false,
            );
            return Status::Continue;
        }

        // 插入符要从后面的文本挪到图片前面
        if self.image_caret_pending {
            self.image_caret_pending = false;
            self.write_str(&CARET.to_string());
            self.skip_next_caret = true;
        }

        let link_type = node.get("LinkType").and_then(Value::as_u64).unwrap_or(0);
        let dest = if link_type == 3 {
            // 引用定义里找：LinkRefLabel 是 base64
            let label = node
                .get("LinkRefLabel")
                .and_then(Value::as_str)
                .map(|text| String::from_utf8_lossy(&base64_decode(text)).into_owned())
                .unwrap_or_default();
            self.link_ref_defs
                .get(&super::render_base::fold_key(&label))
                .map(|(dest, _)| dest.clone())
                .unwrap_or_default()
        } else {
            String::from_utf8_lossy(&child_tokens(node, "NodeLinkDest")).into_owned()
        };
        let dest = super::render_base::link_path(
            &self.options.link_base,
            &self.options.link_prefix,
            dest.as_bytes(),
        );
        let dest = String::from_utf8_lossy(&dest).replace(CARET, "");

        let mut attrs: Vec<(&str, String)> = vec![("src", dest)];
        let alt = child_tokens_opt(node, "NodeLinkText").unwrap_or_default();
        if !alt.is_empty() {
            let alt_text = String::from_utf8_lossy(&alt).replace(CARET, "");
            attrs.push(("alt", alt_text));
        }
        self.tag("img", &attrs, true);
        self.tag("/span", &[], false);
        Status::Continue
    }

    /// 对应 renderInlineHTML。kbd 的配对和表格里的 <br> 占位都照抄。
    fn render_inline_html(
        &mut self,
        node: &Value,
        ancestors: &[&Value],
        previous: Option<&Value>,
        next: Option<&Value>,
    ) {
        let tokens = data_bytes(node);
        let trimmed = trim_space(&tokens);
        // 表格单元格里的 <br> 直接输出，不包 marker
        let in_table_cell = ancestors
            .last()
            .and_then(|parent| parent.get("Type"))
            .and_then(Value::as_str)
            == Some("NodeTableCell");
        if in_table_cell
            && (trimmed.eq_ignore_ascii_case(b"<br>")
                || trimmed.eq_ignore_ascii_case(b"<br/>")
                || trimmed.eq_ignore_ascii_case(b"<br />"))
        {
            self.tag("br", &[], true);
            // 对应 ensureVditorTableCellBrPlaceholder：
            // 单元格末尾的 <br> 要再补一个占位，否则转回 Markdown 时会被丢掉。
            // 判据是“它后面没有真正的内容”（只跳过后面的空白文本）。
            if let Some(parent) = ancestors.last() {
                if let Some(siblings) = parent.get("Children").and_then(Value::as_array) {
                    if let Some(position) = siblings.iter().position(|item| std::ptr::eq(item, node)) {
                        let rest_is_blank = siblings[position + 1..].iter().all(|item| {
                            item.get("Type").and_then(Value::as_str) == Some("NodeText")
                                && trim_space(&data_bytes(item)).is_empty()
                        });
                        if rest_is_blank {
                            self.tag("br", &[], true);
                        }
                    }
                }
            }
            return;
        }

        let open_kbd = tokens == b"<kbd>";
        let close_kbd = tokens == b"</kbd>";
        // 配对检查：往后找 </kbd>，往前找 <kbd>
        let match_close = |target: &[u8]| -> bool {
            let Some(parent) = ancestors.last() else {
                return false;
            };
            let Some(siblings) = parent.get("Children").and_then(Value::as_array) else {
                return false;
            };
            let Some(pos) = siblings
                .iter()
                .position(|item| std::ptr::eq(item, node))
            else {
                return false;
            };
            siblings[pos + 1..].iter().any(|item| {
                item.get("Type").and_then(Value::as_str) == Some("NodeInlineHTML")
                    && item.get("Data").and_then(Value::as_str) == Some(&String::from_utf8_lossy(target))
            })
        };
        let match_open = |target: &[u8]| -> bool {
            let Some(parent) = ancestors.last() else {
                return false;
            };
            let Some(siblings) = parent.get("Children").and_then(Value::as_array) else {
                return false;
            };
            let Some(pos) = siblings
                .iter()
                .position(|item| std::ptr::eq(item, node))
            else {
                return false;
            };
            siblings[..pos].iter().any(|item| {
                item.get("Type").and_then(Value::as_str) == Some("NodeInlineHTML")
                    && item.get("Data").and_then(Value::as_str) == Some(&String::from_utf8_lossy(target))
            })
        };

        if open_kbd && match_close(b"</kbd>") {
            // 开标签有配对：先输包装再开一个 kbd
            self.write_inline_html_code(&tokens, node, previous, next);
            self.tag("kbd", &[], false);
            return;
        }
        if close_kbd && match_open(b"<kbd>") {
            // 闭标签有配对：先关 kbd 再输包装
            self.tag("/kbd", &[], false);
            self.write_inline_html_code(&tokens, node, previous, next);
            return;
        }
        self.write_inline_html_code(&tokens, node, previous, next);
    }

    /// renderSpanNode + code.vditor-ir__marker + 转义后的原文 + 收尾。
    fn write_inline_html_code(
        &mut self,
        tokens: &[u8],
        node: &Value,
        previous: Option<&Value>,
        next: Option<&Value>,
    ) {
        self.render_span_node(node, previous, next);
        self.tag("code", &[("class", "vditor-ir__marker".to_string())], false);
        let escaped = html::escape_html(tokens);
        self.write(&escaped);
        self.tag("/code", &[], false);
        self.tag("/span", &[], false);
    }

    /// 对应 renderDivNode：块级容器，含插入符时整块展开。
    fn render_div_node(&mut self, node: &Value) {
        let text = ir_text(node);
        let node_type = node.get("Type").and_then(Value::as_str).unwrap_or("");
        let data_type = match node_type {
            "NodeCodeBlock" => Some("code-block"),
            "NodeHTMLBlock" => Some("html-block"),
            "NodeMathBlock" => Some("math-block"),
            "NodeYamlFrontMatter" => Some("yaml-front-matter"),
            _ => None,
        };
        let class = if text.contains(CARET) {
            "vditor-ir__node vditor-ir__node--expand"
        } else {
            "vditor-ir__node"
        };
        // 属性顺序要和 Lute 一致：data-block、data-type、class
        let mut attrs: Vec<(&str, String)> = vec![("data-block", "0".to_string())];
        if let Some(value) = data_type {
            attrs.push(("data-type", value.to_string()));
        }
        attrs.push(("class", class.to_string()));
        self.tag("div", &attrs, false);
    }

    fn render_code_block(&mut self, node: &Value, entering: bool) -> Status {
        if entering {
            self.render_div_node(node);
        } else {
            self.write_str("</div>");
        }
        Status::Continue
    }

    fn render_code_block_code(&mut self, node: &Value, ancestors: &[&Value]) -> Status {
        let info = ancestors
            .last()
            .and_then(|parent| parent.get("CodeBlockInfo"))
            .and_then(Value::as_str)
            .map(|text| base64_decode(text))
            .unwrap_or_default();
        let info = String::from_utf8_lossy(&info).into_owned();
        // Lute 先把 CodeBlockInfo 里的插入符删掉再取语言，
        // 所以 ```‸ 这种情况语言是空的；caretInInfo 还会抑制空代码块的 <wbr>。
        let mut caret_buffer = [0u8; 4];
        let caret_bytes = CARET.encode_utf8(&mut caret_buffer).as_bytes().to_vec();
        let caret_in_info = info.contains(CARET);
        let info = String::from_utf8_lossy(&super::render_base::replace_all_bytes(
            info.as_bytes(),
            &caret_bytes,
            b"",
        ))
        .into_owned();
        let language = info.split(' ').next().unwrap_or("").to_string();
        let tokens = data_bytes(node);
        let code_is_empty = tokens.is_empty() || tokens == CARET.to_string().into_bytes();
        // 脑图：把列表原文转成 ECharts 树图 JSON 塞进 data-code
        let data_code = if language == "mindmap" {
            Some(super::mindmap::echarts_mindmap(
                &String::from_utf8_lossy(&tokens).into_owned(),
            ))
        } else {
            None
        };
        self.write_str("<pre class=\"vditor-ir__marker--pre vditor-ir__marker\">");
        if language.is_empty() {
            self.write_str("<code>");
        } else {
            self.write_str(&format!("<code class=\"language-{language}\""));
            if let Some(code) = &data_code {
                self.write_str(&format!(" data-code=\"{code}\""));
            }
            self.write_str(">");
        }
        if code_is_empty {
            // 插入符已经在 info 里的时候不再补 <wbr>，否则会多一个
            if !caret_in_info {
                self.write_str(FRONT_END_CARET);
            }
            self.write_byte(b'\n');
        } else {
            let escaped = html::escape_html(&tokens);
            self.write(&escaped);
            self.newline();
        }
        self.write_str("</code></pre>");
        if self.options.vditor_code_block_preview {
            self.write_str("<pre class=\"vditor-ir__preview\" data-render=\"2\">");
            // 不走高亮的语言（mindmap 等）用 div，而不是 code
            let pre_div = super::render_base::no_highlight(&language);
            let tag = if pre_div { "div" } else { "code" };
            if language.is_empty() {
                self.write_str("<code>");
            } else {
                self.write_str(&format!("<{tag} class=\"language-{language}\""));
                if let Some(code) = &data_code {
                    self.write_str(&format!(" data-code=\"{code}\""));
                }
                self.write_str(">");
            }
            // 预览段要把插入符删掉，源码段保留
            let mut buffer = [0u8; 4];
            let caret_bytes = CARET.encode_utf8(&mut buffer).as_bytes().to_vec();
            let preview = super::render_base::replace_all_bytes(&tokens, &caret_bytes, b"");
            let escaped = html::escape_html(&preview);
            self.write(&escaped);
            self.write_str(&format!("</{tag}></pre>"));
        }
        Status::Continue
    }
}