//! Vditor 即时渲染 DOM，逐函数对照 Lute 的 render/vditor_ir_renderer.go。
//!
//! 和所见即所得（vditor.rs）的区别：IR 模式把 markdown 标记符本身也渲染出来，
//! 每个标记包在 span.vditor-ir__marker 里，整块再包一层 span.vditor-ir__node。
//!
//! 判据是 lute.min.js 的 Md2VditorIRDOM。

use serde_json::Value;

use super::html;
use super::options::RenderOptions;
use super::vditor::{base64_decode, data_bytes, data_string};

const CARET: char = '\u{2038}';
const ZWSP: char = '\u{200b}';
const FRONT_END_CARET: &str = "<wbr>";

#[derive(Clone, Copy, PartialEq, Eq)]
enum Status {
    Stop,
    SkipChildren,
    Continue,
}

pub struct IrRenderer<'a> {
    options: &'a RenderOptions,
    out: String,
    last_out: u8,
    disable_tags: i32,
    heading_ids: Vec<String>,
    heading_index: usize,
    link_ref_defs: std::collections::HashMap<String, (String, String)>,
}

const HEADING_LEVEL: &[u8] = b" 123456";

impl<'a> IrRenderer<'a> {
    pub fn new(options: &'a RenderOptions) -> Self {
        Self {
            options,
            out: String::with_capacity(4096),
            last_out: b'\n',
            disable_tags: 0,
            heading_ids: Vec::new(),
            heading_index: 0,
            link_ref_defs: std::collections::HashMap::new(),
        }
    }

    pub fn render(mut self, tree: &Value) -> String {
        self.heading_ids = super::vditor::collect_heading_ids(tree);
        self.link_ref_defs = super::vditor::collect_link_ref_defs(tree);
        self.walk(tree, &[], None, None);
        self.out
    }

    fn write(&mut self, content: &[u8]) {
        if content.is_empty() {
            return;
        }
        self.out.push_str(&String::from_utf8_lossy(content));
        self.last_out = *content.last().unwrap();
    }

    fn write_str(&mut self, content: &str) {
        if let Some(last) = content.as_bytes().last() {
            self.out.push_str(content);
            self.last_out = *last;
        }
    }

    fn write_byte(&mut self, byte: u8) {
        self.out.push(byte as char);
        self.last_out = byte;
    }

    fn newline(&mut self) {
        if self.last_out != b'\n' {
            self.out.push('\n');
            self.last_out = b'\n';
        }
    }

    fn tag(&mut self, name: &str, attrs: &[(&str, String)], self_closing: bool) {
        if self.disable_tags > 0 {
            return;
        }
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

    /// 输出一个标识符 span：span.vditor-ir__marker[.类] + 内容 + /span。
    fn marker_span(&mut self, extra_class: &str, content: &str) {
        if self.disable_tags > 0 {
            return;
        }
        let class = if extra_class.is_empty() {
            "vditor-ir__marker".to_string()
        } else {
            format!("vditor-ir__marker {extra_class}")
        };
        self.tag("span", &[("class", class)], false);
        self.write_str(content);
        self.tag("/span", &[], false);
    }

    fn walk(
        &mut self,
        node: &Value,
        ancestors: &[&Value],
        previous: Option<&Value>,
        next: Option<&Value>,
    ) -> Status {
        let status = self.enter(node, ancestors, previous, next);
        if status == Status::Stop {
            return Status::Stop;
        }
        if status != Status::SkipChildren {
            if let Some(children) = node.get("Children").and_then(Value::as_array) {
                let mut chain: Vec<&Value> = ancestors.to_vec();
                chain.push(node);
                for (index, child) in children.iter().enumerate() {
                    let last = if index > 0 { Some(&children[index - 1]) } else { None };
                    let follow = children.get(index + 1);
                    if self.walk(child, &chain, last, follow) == Status::Stop {
                        return Status::Stop;
                    }
                }
            }
        }
        self.exit(node, ancestors)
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
            "NodeText" => self.render_text(node),
            "NodeHeading" => self.render_heading(node, true),
            "NodeHeadingC8hMarker" => {
                // IR 的标题标记单独输出，带 heading-marker 类
                let level = ancestors
                    .last()
                    .and_then(|parent| parent.get("HeadingLevel"))
                    .and_then(Value::as_u64)
                    .unwrap_or(1);
                let marker = format!("#{} ", "#".repeat((level.saturating_sub(1)) as usize));
                self.marker_span("vditor-ir__marker--heading", &marker);
                Status::Continue
            }
            "NodeHeadingID" => Status::Continue,
            "NodeThematicBreak" => {
                self.tag("hr", &[("data-block", "0".to_string())], true);
                Status::Continue
            }
            "NodeBlockquote" => {
                if self.disable_tags == 0 {
                    self.write_str("<blockquote data-block=\"0\">");
                }
                Status::Continue
            }
            "NodeBlockquoteMarker" => {
                self.marker_span("", ">");
                Status::Continue
            }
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
            "NodeEmphasis" | "NodeStrong" | "NodeLink" | "NodeImage" => {
                self.render_span_node(node, previous, next);
                Status::Continue
            }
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
                let parent_type = ancestors
                    .last()
                    .and_then(|parent| parent.get("Type"))
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let link_type = ancestors
                    .last()
                    .and_then(|parent| parent.get("LinkType"))
                    .and_then(Value::as_u64)
                    .unwrap_or(0);
                if parent_type == "NodeLink" && link_type == 3 {
                    return Status::Continue;
                }
                let tokens = data_bytes(node);
                let escaped = html::escape_html(&tokens);
                let text = String::from_utf8_lossy(&escaped).into_owned();
                self.marker_span("vditor-ir__marker--link", &text);
                Status::Continue
            }
            "NodeLinkTitle" => {
                let tokens = data_bytes(node);
                let escaped = html::escape_html(&tokens);
                let text = String::from_utf8_lossy(&escaped).into_owned();
                self.marker_span("vditor-ir__marker--link", &text);
                Status::Continue
            }
            "NodeLinkSpace" => {
                self.marker_span("vditor-ir__marker--link", " ");
                Status::Continue
            }
            "NodeBang" => {
                self.marker_span("", "!");
                Status::Continue
            }
            "NodeOpenBracket" | "NodeCloseBracket" => {
                let token = if node_type == "NodeOpenBracket" { "[" } else { "]" };
                self.marker_span("vditor-ir__marker--bracket", token);
                Status::Continue
            }
            "NodeOpenParen" => {
                self.marker_span("vditor-ir__marker--paren", "(");
                Status::Continue
            }
            "NodeCloseParen" => {
                self.marker_span("vditor-ir__marker--paren", ")");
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
            "NodeLess" | "NodeGreater" | "NodeHTMLEntity" | "NodeBackslashContent" => {
                let tokens = data_bytes(node);
                let escaped = html::escape_html(&tokens);
                self.write(&escaped);
                Status::Continue
            }
            "NodeBackslash" => {
                self.marker_span("", "\\");
                Status::Continue
            }
            "NodeInlineHTML" => {
                let tokens = data_bytes(node);
                let escaped = html::escape_html(&tokens);
                let text = String::from_utf8_lossy(&escaped).into_owned();
                self.marker_span("", &text);
                Status::Continue
            }
            "NodeHTMLBlock" => self.render_html_block(node),
            "NodeLinkRefDefBlock" => {
                if self.disable_tags == 0 {
                    self.write_str("<div data-block=\"0\" data-type=\"link-ref-defs-block\">");
                }
                Status::Continue
            }
            "NodeLinkRefDef" => {
                let label = data_string(node);
                let dest = super::vditor::first_link_dest(node);
                if self.disable_tags == 0 {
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
            "NodeYamlFrontMatter" => Status::Continue,
            "NodeYamlFrontMatterOpenMarker" => {
                self.write_str("<div data-block=\"0\" data-type=\"yaml-front-matter\" class=\"vditor-ir__node\">");
                Status::Continue
            }
            "NodeYamlFrontMatterContent" => {
                let tokens = data_bytes(node);
                if tokens.is_empty() {
                    self.write_str(FRONT_END_CARET);
                    self.write_byte(b'\n');
                } else {
                    let escaped = html::escape_html(&tokens);
                    self.write(&escaped);
                }
                Status::Continue
            }
            "NodeYamlFrontMatterCloseMarker" => {
                self.write_str("</div>");
                Status::Continue
            }
            _ => Status::Continue,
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
                if self.disable_tags == 0 {
                    self.write_str("</blockquote>");
                }
                Status::Continue
            }
            "NodeList" => self.render_list(node, false),
            "NodeListItem" => self.render_list_item(node, false),
            "NodeEmphasis" | "NodeStrong" | "NodeLink" | "NodeImage" | "NodeCodeSpan" => {
                self.tag("/span", &[], false);
                Status::Continue
            }
            "NodeCodeBlock" => self.render_code_block(node, false),
            "NodeLinkRefDefBlock" => {
                if self.disable_tags == 0 {
                    self.write_str("</div>");
                }
                Status::Continue
            }
            _ => Status::Continue,
        }
    }

    // ---------- 各节点 ----------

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

    fn render_text(&mut self, node: &Value) -> Status {
        let mut tokens = data_bytes(node);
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
        if entering {
            let id = self
                .heading_ids
                .get(self.heading_index)
                .cloned()
                .unwrap_or_default();
            self.heading_index += 1;
            let setext = node
                .get("HeadingSetext")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let marker = if !setext {
                "#"
            } else if level == 1 {
                "="
            } else {
                "-"
            };
            self.write_str(&format!(
                "<h{tag} data-block=\"0\" class=\"vditor-ir__node\" id=\"ir-{id}\" data-marker=\"{marker}\">"
            ));
        } else {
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
        let text = super::vditor::heading_text(node);
        let class = if text.contains(CARET) || super::vditor::previous_text(previous).ends_with(CARET) {
            "vditor-ir__node vditor-ir__node--expand"
        } else {
            match next {
                Some(follow) if super::vditor::heading_text(follow).starts_with(CARET) => {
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
            if let Some(marker) = super::vditor::list_marker(node, typ) {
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
            if let Some(marker) = super::vditor::list_marker(node, typ) {
                attrs.push(("data-marker", marker));
            }
            self.tag("li", &attrs, false);
        } else {
            self.tag("/li", &[], false);
        }
        Status::Continue
    }

    fn render_task_list_item_marker(&mut self, node: &Value) -> Status {
        let checked = node
            .get("TaskListItemChecked")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let text = format!("[{}]", if checked { "x" } else { " " });
        self.marker_span("vditor-ir__marker--bracket", &text);
        Status::Continue
    }

    fn render_html_block(&mut self, node: &Value) -> Status {
        if self.disable_tags != 0 {
            return Status::SkipChildren;
        }
        let tokens = data_bytes(node);
        let trimmed = super::vditor::trim_space(&tokens);
        self.write_str("<div data-block=\"0\" data-type=\"html-block\" class=\"vditor-ir__node\">");
        self.write_str("<pre class=\"vditor-ir__marker--pre vditor-ir__marker\">");
        self.write_str("<code data-type=\"html-block\">");
        let escaped = html::escape_html(&trimmed);
        self.write(&escaped);
        self.write_str("</code></pre>");
        self.write_str("<pre class=\"vditor-ir__preview\" data-render=\"2\">");
        self.write(&trimmed);
        self.write_str("</pre></div>");
        Status::SkipChildren
    }

    fn render_code_block(&mut self, _node: &Value, entering: bool) -> Status {
        if entering {
            self.write_str("<div data-block=\"0\" data-type=\"code-block\" class=\"vditor-ir__node\">");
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
        let language = info.split(' ').next().unwrap_or("").to_string();
        let tokens = data_bytes(node);
        let code_is_empty = tokens.is_empty() || tokens == CARET.to_string().into_bytes();
        self.write_str("<pre class=\"vditor-ir__marker--pre vditor-ir__marker\">");
        if language.is_empty() {
            self.write_str("<code>");
        } else {
            self.write_str(&format!("<code class=\"language-{language}\">"));
        }
        if code_is_empty {
            self.write_str(FRONT_END_CARET);
            self.write_byte(b'\n');
        } else {
            let escaped = html::escape_html(&tokens);
            self.write(&escaped);
            self.newline();
        }
        self.write_str("</code></pre>");
        if self.options.vditor_code_block_preview {
            self.write_str("<pre class=\"vditor-ir__preview\" data-render=\"2\">");
            if language.is_empty() {
                self.write_str("<code>");
            } else {
                self.write_str(&format!("<code class=\"language-{language}\">"));
            }
            let escaped = html::escape_html(&tokens);
            self.write(&escaped);
            self.write_str("</code></pre>");
        }
        Status::Continue
    }
}