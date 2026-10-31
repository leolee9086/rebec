//! Vditor 所见即所得 DOM 渲染器，逐函数对照 Lute 的 render/vditor_wysiwyg_renderer.go。
//!
//! 输出的是 Vditor 编辑器内部的 DOM 结构：每个块带 data-block="0"，
//! 行内标记带 data-marker，代码块外面套 div.vditor-wysiwyg__block。
//!
//! 判据是 Vditor 加载的 lute.min.js（Md2VditorDOM）。

use serde_json::Value;

use super::html;
use super::options::RenderOptions;

/// 插入符，对应 editor.Caret。
const CARET: char = '\u{2038}';
/// 零宽空格，对应 editor.Zwsp。
const ZWSP: char = '\u{200b}';
/// 前端插入符，对应 editor.FrontEndCaret。
const FRONT_END_CARET: &str = "<wbr>";

/// 遍历状态。
#[derive(Clone, Copy, PartialEq, Eq)]
enum Status {
    Stop,
    SkipChildren,
    Continue,
}

/// Vditor 所见即所得渲染器。
pub struct VditorRenderer<'a> {
    options: &'a RenderOptions,
    out: String,
    last_out: u8,
    disable_tags: i32,
    /// 预计算好的标题 id，按文档顺序。
    heading_ids: Vec<String>,
    /// 当前渲染到第几个标题。
    heading_index: usize,
    /// Vditor 注释（{{comment}}）的嵌套深度，对应 commentStackDepth。
    comment_depth: i32,
    /// 链接引用定义索引：label（解码后）→ (dest, title)。
    link_ref_defs: std::collections::HashMap<String, (String, String)>,
}

const HEADING_LEVEL: &[u8] = b" 123456";
const HTML_WS: &[u8] = b" \t\n\r\x0c";

impl<'a> VditorRenderer<'a> {
    pub fn new(options: &'a RenderOptions) -> Self {
        Self {
            options,
            out: String::with_capacity(4096),
            last_out: b'\n',
            disable_tags: 0,
            heading_ids: Vec::new(),
            heading_index: 0,
            comment_depth: 0,
            link_ref_defs: std::collections::HashMap::new(),
        }
    }

    /// 渲染整棵树。
    pub fn render(mut self, tree: &Value) -> String {
        self.heading_ids = collect_heading_ids(tree);
        self.link_ref_defs = collect_link_ref_defs(tree);
        self.walk(tree, &[], None);
        self.out
    }

    // ---------- 输出原语 ----------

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

    // ---------- 遍历 ----------

    fn walk(&mut self, node: &Value, ancestors: &[&Value], previous: Option<&Value>) -> Status {
        let status = self.enter(node, ancestors, previous);
        if status == Status::Stop {
            return Status::Stop;
        }
        if status != Status::SkipChildren {
            if let Some(children) = node.get("Children").and_then(Value::as_array) {
                let mut chain: Vec<&Value> = ancestors.to_vec();
                chain.push(node);
                let mut last: Option<&Value> = None;
                for child in children {
                    if self.walk(child, &chain, last) == Status::Stop {
                        return Status::Stop;
                    }
                    last = Some(child);
                }
            }
        }
        self.exit(node, ancestors)
    }

    fn enter(&mut self, node: &Value, ancestors: &[&Value], previous: Option<&Value>) -> Status {
        let Some(node_type) = node.get("Type").and_then(Value::as_str) else {
            return Status::Continue;
        };
        match node_type {
            "NodeDocument" => Status::Continue,
            "NodeParagraph" => self.render_paragraph(ancestors, true),
            "NodeText" => self.render_text(node),
            "NodeHeading" => self.render_heading(node, true),
            "NodeHeadingC8hMarker" | "NodeHeadingID" => Status::Continue,
            "NodeThematicBreak" => {
                let has_tokens = data_bytes(node).len() > 0;
                self.tag("hr", &[("data-block", "0".to_string())], true);
                if has_tokens {
                    self.tag("p", &[("data-block", "0".to_string())], false);
                    let tokens = data_bytes(node);
                    self.write(&tokens);
                    self.write_byte(b'\n');
                    self.tag("/p", &[], false);
                }
                Status::Continue
            }
            "NodeBlockquote" => {
                if self.disable_tags == 0 {
                    self.write_str("<blockquote data-block=\"0\">");
                }
                Status::Continue
            }
            "NodeBlockquoteMarker" => Status::Continue,
            "NodeList" => self.render_list(node, true),
            "NodeListItem" => self.render_list_item(node, true),
            "NodeTaskListItemMarker" => self.render_task_list_item_marker(node),
            "NodeCodeSpan" => self.render_code_span(node, previous, true),
            "NodeCodeSpanOpenMarker" => Status::Continue,
            "NodeCodeSpanContent" => {
                let mut tokens = data_bytes(node);
                tokens.retain(|byte| *byte != ZWSP as u8 || false);
                let mut cleaned = Vec::with_capacity(tokens.len());
                let mut buffer = [0u8; 4];
                for ch in String::from_utf8_lossy(&tokens).chars() {
                    if ch == ZWSP {
                        continue;
                    }
                    cleaned.extend_from_slice(ch.encode_utf8(&mut buffer).as_bytes());
                }
                let escaped = html::escape_html(&cleaned);
                let mut with_zwsp = Vec::with_capacity(escaped.len() + 3);
                with_zwsp.extend_from_slice(ZWSP.encode_utf8(&mut buffer).as_bytes());
                with_zwsp.extend_from_slice(&escaped);
                self.write(&with_zwsp);
                Status::Continue
            }
            "NodeCodeSpanCloseMarker" => {
                self.write_str("</code>");
                // 父节点是链接时不补零宽空格
                let in_link = ancestors
                    .last()
                    .and_then(|parent| parent.get("Type"))
                    .and_then(Value::as_str)
                    == Some("NodeLink");
                if !in_link {
                    let mut buffer = [0u8; 4];
                    self.write_str(ZWSP.encode_utf8(&mut buffer));
                }
                Status::Continue
            }
            "NodeEmphasis" | "NodeStrong" => Status::Continue,
            "NodeEmA6kOpenMarker" => {
                self.tag("em", &[("data-marker", "*".to_string())], false);
                Status::Continue
            }
            "NodeEmU8eOpenMarker" => {
                self.tag("em", &[("data-marker", "_".to_string())], false);
                Status::Continue
            }
            "NodeEmA6kCloseMarker" | "NodeEmU8eCloseMarker" => {
                self.tag("/em", &[], false);
                Status::Continue
            }
            "NodeStrongA6kOpenMarker" => {
                self.tag("strong", &[("data-marker", "**".to_string())], false);
                Status::Continue
            }
            "NodeStrongU8eOpenMarker" => {
                self.tag("strong", &[("data-marker", "__".to_string())], false);
                Status::Continue
            }
            "NodeStrongA6kCloseMarker" | "NodeStrongU8eCloseMarker" => {
                self.tag("/strong", &[], false);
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
            "NodeLink" => self.render_link(node, previous, true),
            "NodeLinkText" => {
                // Vditor 渲染器对链接文本也是直接写，不转义
                let tokens = data_bytes(node);
                self.write(&tokens);
                Status::Continue
            }
            "NodeLinkDest" | "NodeLinkTitle" | "NodeLinkSpace" => Status::Continue,
            "NodeImage" => self.render_image(node, previous, true),
            "NodeBang" | "NodeOpenBracket" | "NodeCloseBracket" => Status::Continue,
            "NodeOpenParen" | "NodeCloseParen" | "NodeLess" | "NodeGreater" => Status::Continue,
            "NodeOpenBrace" | "NodeCloseBrace" => Status::Continue,
            "NodeInlineHTML" => {
                let tokens = data_bytes(node);
                // 表格单元格里单独的 <br /> 原样输出
                let in_cell = ancestors
                    .last()
                    .and_then(|parent| parent.get("Type"))
                    .and_then(Value::as_str)
                    == Some("NodeTableCell");
                if tokens == b"<br />" && in_cell {
                    self.write(&tokens);
                    return Status::Continue;
                }
                // Vditor 的注释标记原样透传
                let text = String::from_utf8_lossy(&tokens).into_owned();
                if text.contains("<span class=\"vditor-comment") {
                    self.comment_depth += 1;
                    self.write(&tokens);
                    return Status::Continue;
                }
                if text == "</span>" && self.comment_depth > 0 {
                    self.comment_depth -= 1;
                    self.write(&tokens);
                    return Status::Continue;
                }
                let mut buffer = [0u8; 4];
                let zwsp = ZWSP.encode_utf8(&mut buffer).to_string();
                let previous = previous_text(previous).replace(CARET, "");
                if previous.is_empty() || previous == zwsp {
                    self.write_str(&zwsp);
                }
                // 去掉原有零宽空格再补一个
                let cleaned: String = text.chars().filter(|ch| *ch != ZWSP).collect();
                self.write_str("<code data-type=\"html-inline\">");
                let escaped = html::escape_html(format!("{zwsp}{cleaned}").as_bytes());
                self.write(&escaped);
                self.write_str("</code>");
                Status::Continue
            }
            "NodeHTMLBlock" => {
                if self.disable_tags == 0 {
                    let tokens = data_bytes(node);
                    // 首尾空白要裁掉（Lute 用 bytes.TrimSpace）
                    let trimmed = &trim_space(&tokens);
                    self.write_str("<div class=\"vditor-wysiwyg__block\" data-type=\"html-block\" data-block=\"0\">");
                    // 第一段：源码视图
                    self.write_str("<pre><code>");
                    let escaped = html::escape_html(trimmed);
                    self.write(&escaped);
                    self.write_str("</code></pre>");
                    // 第二段：预览视图
                    self.write_str("<pre class=\"vditor-wysiwyg__preview\" data-render=\"2\">");
                    self.write(trimmed);
                    self.write_str("</pre></div>");
                }
                Status::SkipChildren
            }
            "NodeHTMLEntity" => {
                // Lute 用单独的 HtmlEntityTokens 字段（JSON 里是 base64）保留原文，
                // 因为 Data 已经是反转义后的字符了
                let raw = node
                    .get("HtmlEntityTokens")
                    .and_then(Value::as_str)
                    .map(|text| base64_decode(text))
                    .unwrap_or_else(|| data_bytes(node));
                let mut buffer = [0u8; 4];
                if previous_text(previous).is_empty() {
                    self.write_str(ZWSP.encode_utf8(&mut buffer));
                }
                self.write_str(
                    "<span class=\"vditor-wysiwyg__block\" data-type=\"html-entity\">",
                );
                self.write_str(
                    "<code data-type=\"html-entity\" style=\"display: none\">",
                );
                let mut with_zwsp = Vec::with_capacity(raw.len() + 3);
                with_zwsp.extend_from_slice(ZWSP.encode_utf8(&mut buffer).as_bytes());
                with_zwsp.extend_from_slice(&raw);
                let escaped = html::escape_html(&with_zwsp);
                self.write(&escaped);
                self.write_str("</code>");
                self.write_str(
                    "<span class=\"vditor-wysiwyg__preview\" data-render=\"2\"><code>",
                );
                self.write(&raw);
                self.write_str("</code></span></span>");
                self.write_str(ZWSP.encode_utf8(&mut buffer));
                Status::Continue
            }
            "NodeBackslash" => {
                if self.disable_tags == 0 {
                    self.write_str("<span data-type=\"backslash\"><span>\\</span>");
                }
                Status::Continue
            }
            "NodeBackslashContent" => {
                let tokens = data_bytes(node);
                let escaped = html::escape_html(&tokens);
                self.write(&escaped);
                Status::Continue
            }
            "NodeLinkRefDefBlock" => {
                if self.disable_tags == 0 {
                    self.write_str("<div data-block=\"0\" data-type=\"link-ref-defs-block\">");
                }
                Status::Continue
            }
            "NodeLinkRefDef" => {
                // 输出 [label]: dest 换行，然后跳过子节点
                let label = data_string(node);
                let dest = first_link_dest(node);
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
            "NodeCodeBlock" => self.render_code_block(node, ancestors, true),
            "NodeCodeBlockFenceOpenMarker" | "NodeCodeBlockFenceInfoMarker"
            | "NodeCodeBlockFenceCloseMarker" => Status::Continue,
            "NodeCodeBlockCode" => self.render_code_block_code(node, ancestors),
            "NodeYamlFrontMatter" => Status::Continue,
            "NodeYamlFrontMatterOpenMarker" => {
                self.write_str(
                    "<div class=\"vditor-wysiwyg__block\" data-type=\"yaml-front-matter\" data-block=\"0\">",
                );
                self.write_str("<pre><code data-type=\"yaml-front-matter\">");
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
                self.write_str("</code></pre></div>");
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
            "NodeLink" => self.render_link(node, None, false),
            "NodeImage" => {
                // link-ref 形式的图片在 enter 里就收尾了（返回 SkipChildren），
                // 这里不能再动 disable_tags，否则会变成负数、把后续块全吞掉。
                if node.get("LinkType").and_then(Value::as_u64).unwrap_or(0) == 3 {
                    return Status::Continue;
                }
                self.render_image(node, None, false)
            }
            "NodeBackslash" => {
                if self.disable_tags == 0 {
                    self.write_str("</span>");
                }
                Status::Continue
            }
            "NodeCodeBlock" => self.render_code_block(node, ancestors, false),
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
        // 去掉末尾换行
        while tokens.last().map(|byte| *byte == b'\n').unwrap_or(false) {
            tokens.pop();
        }
        // 不是「插入符加零宽空格」的话，把零宽空格全删掉
        let carets = {
            let mut buffer = [0u8; 4];
            let mut text = CARET.encode_utf8(&mut buffer).to_string();
            text.push(ZWSP);
            text.into_bytes()
        };
        let stripped: Vec<u8> = {
            let mut out = Vec::with_capacity(tokens.len());
            let text = String::from_utf8_lossy(&tokens);
            for ch in text.chars() {
                if ch != ZWSP {
                    let mut buffer = [0u8; 4];
                    out.extend_from_slice(ch.encode_utf8(&mut buffer).as_bytes());
                }
            }
            out
        };
        let final_tokens = if tokens == carets { tokens } else { stripped };
        let escaped = html::escape_html(&final_tokens);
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
            let mut text = format!("<h{tag} data-block=\"0\"");
            let custom = heading_id_tokens(node);
            if self.options.heading_id && !custom.is_empty() {
                text.push_str(&format!(" data-id=\"{}\"", custom));
            }
            text.push_str(&format!(" id=\"wysiwyg-{id}\""));
            let setext = node
                .get("HeadingSetext")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            if !setext {
                text.push_str(" data-marker=\"#\">");
            } else if level == 1 {
                text.push_str(" data-marker=\"=\">");
            } else {
                text.push_str(" data-marker=\"-\">");
            }
            self.write_str(&text);
        } else {
            self.write_str(&format!("</h{tag}>"));
        }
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
            if let Some(marker) = list_marker(node, typ) {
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
            if let Some(marker) = list_marker(node, typ) {
                attrs.push(("data-marker", marker));
            }
            if typ == 3 && is_task_list_item(node) {
                attrs.push(("class", self.options.gfm_task_list_item_class.clone()));
            }
            self.tag("li", &attrs, false);
            let empty = node
                .get("Children")
                .and_then(Value::as_array)
                .map(|items| items.is_empty())
                .unwrap_or(true);
            if empty {
                let mut buffer = [0u8; 4];
                self.write_str(ZWSP.encode_utf8(&mut buffer));
            }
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

    fn render_code_span(&mut self, node: &Value, previous: Option<&Value>, entering: bool) -> Status {
        if !entering {
            return Status::Continue;
        }
        // 前面没文本就补零宽空格，有字母数字就补空格
        let previous = previous_text(previous).replace(CARET, "");
        if previous.is_empty() {
            let mut buffer = [0u8; 4];
            self.write_str(ZWSP.encode_utf8(&mut buffer));
        } else if let Some(last) = previous.chars().last() {
            if last.is_alphabetic() || last.is_numeric() {
                self.write_byte(b' ');
            }
        }
        let marker = node
            .get("CodeMarkerLen")
            .and_then(Value::as_u64)
            .unwrap_or(1);
        let marker = "`".repeat(marker as usize);
        self.tag("code", &[("data-marker", marker)], false);
        Status::Continue
    }

    fn render_link(&mut self, node: &Value, previous: Option<&Value>, entering: bool) -> Status {
        // LinkType 3 是链接引用：输出 span 而不是 a（Vditor 要能继续编辑引用）
        let link_type = node.get("LinkType").and_then(Value::as_u64).unwrap_or(0);
        if link_type == 3 {
            if entering {
                let mut buffer = [0u8; 4];
                if previous_text(previous).replace(CARET, "").is_empty() {
                    self.write_str(ZWSP.encode_utf8(&mut buffer));
                }
                let label = node
                    .get("LinkRefLabel")
                    .and_then(Value::as_str)
                    .map(|text| String::from_utf8_lossy(&base64_decode(text)).into_owned())
                    .unwrap_or_default();
                // ChildrenByType 是递归的：[*foo* bar] 里 LinkText 在 Emphasis 里
                let text = deep_child_tokens_opt(node, "NodeLinkText").unwrap_or_default();
                let text = String::from_utf8_lossy(&text).into_owned();
                self.tag(
                    "span",
                    &[
                        ("data-type", "link-ref".to_string()),
                        ("data-link-label", label),
                    ],
                    false,
                );
                self.write_str(&text);
                self.tag("/span", &[], false);
                let mut buffer = [0u8; 4];
                self.write_str(ZWSP.encode_utf8(&mut buffer));
            }
            return Status::SkipChildren;
        }
        if entering {
            let dest = child_tokens(node, "NodeLinkDest");
            let dest = link_path(&self.options.link_base, &self.options.link_prefix, &dest);
            let mut attrs: Vec<(&str, String)> = Vec::new();
            // 注意：Vditor 渲染器直接写原值，不做 HTML 转义
            // （和 HTML 渲染器相反，那边会 escape）
            attrs.push(("href", String::from_utf8_lossy(&dest).into_owned()));
            if let Some(title) = child_tokens_opt(node, "NodeLinkTitle") {
                if !title.is_empty() {
                    attrs.push(("title", String::from_utf8_lossy(&title).into_owned()));
                }
            }
            self.tag("a", &attrs, false);
        } else {
            self.tag("/a", &[], false);
        }
        Status::Continue
    }

    fn render_image(&mut self, node: &Value, previous: Option<&Value>, entering: bool) -> Status {
        if entering {
            // 图片形式的链接引用：Lute 直接从定义里取 dest/title，不转义
            let link_type = node.get("LinkType").and_then(Value::as_u64).unwrap_or(0);
            if link_type == 3 {
                let mut buffer = [0u8; 4];
                if previous_text(previous).replace(CARET, "").is_empty() {
                    self.write_str(ZWSP.encode_utf8(&mut buffer));
                }
                let label = node
                    .get("LinkRefLabel")
                    .and_then(Value::as_str)
                    .map(|text| String::from_utf8_lossy(&base64_decode(text)).into_owned())
                    .unwrap_or_default();
                let (dest, title) = self
                    .link_ref_defs
                    .get(&fold_key(&label))
                    .cloned()
                    .unwrap_or_default();
                let dest = link_path(
                    &self.options.link_base,
                    &self.options.link_prefix,
                    dest.as_bytes(),
                );
                self.write_str("<img src=\"");
                self.write(&dest);
                self.write_str("\" alt=\"");
                if let Some(alt) = child_tokens_opt(node, "NodeLinkText") {
                    self.write(&alt);
                }
                self.write_byte(b'"');
                if !title.is_empty() {
                    self.write_str(" title=\"");
                    self.write_str(&title);
                    self.write_byte(b'"');
                }
                self.write_str(&format!(
                    " data-type=\"link-ref\" data-link-label=\"{label}\" />"
                ));
                return Status::SkipChildren;
            }
            if self.disable_tags == 0 {
                self.write_str("<img src=\"");
                let dest = child_tokens(node, "NodeLinkDest");
                let dest = link_path(&self.options.link_base, &self.options.link_prefix, &dest);
                if !self.options.image_lazy_loading.is_empty() {
                    let lazy = html::escape_html(self.options.image_lazy_loading.as_bytes());
                    self.write(&lazy);
                    self.write_str("\" data-src=\"");
                }
                let escaped = html::escape_html(&dest);
                self.write(&escaped);
                self.write_str("\" alt=\"");
            }
            self.disable_tags += 1;
            return Status::Continue;
        }
        self.disable_tags -= 1;
        if self.disable_tags == 0 {
            self.write_byte(b'"');
            if let Some(title) = child_tokens_opt(node, "NodeLinkTitle") {
                if !title.is_empty() {
                    self.write_str(" title=\"");
                    let escaped = html::escape_html(&title);
                    self.write(&escaped);
                    self.write_byte(b'"');
                }
            }
            self.write_str(" />");
        }
        Status::Continue
    }

    fn render_code_block(&mut self, node: &Value, _ancestors: &[&Value], entering: bool) -> Status {
        if entering {
            let first = first_child_tokens(node);
            let marker = if first.starts_with(b"```") {
                String::from_utf8_lossy(&first).into_owned()
            } else {
                "```".to_string()
            };
            self.write_str(&format!(
                "<div class=\"vditor-wysiwyg__block\" data-type=\"code-block\" data-block=\"0\" data-marker=\"{}\">",
                marker
            ));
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
            .unwrap_or("")
            .to_string();
        let info = String::from_utf8_lossy(&base64_decode(&info)).into_owned();
        let language = info.split(' ').next().unwrap_or("").to_string();
        let mut attrs: Vec<(&str, String)> = Vec::new();
        if !language.is_empty() {
            attrs.push(("class", format!("language-{language}")));
        }
        let tokens = data_bytes(node);
        let code_len = tokens.len();
        let code_is_empty = code_len < 1 || tokens == CARET.to_string().into_bytes();

        // 第一个 pre：源码视图。Lute 的条件是「代码里没有插入符」，
        // 不是「代码非空」——空代码块配 <wbr> 时反而不隐藏。
        let has_caret = String::from_utf8_lossy(&tokens).contains(CARET);
        let mut pre_attrs: Vec<(&str, String)> =
            vec![("class", "vditor-wysiwyg__pre".to_string())];
        if !has_caret && self.options.vditor_code_block_preview {
            pre_attrs.push(("style", "display: none".to_string()));
        }
        self.tag("pre", &pre_attrs, false);
        self.tag("code", &attrs, false);
        if code_is_empty {
            self.write_str(FRONT_END_CARET);
            self.write_byte(b'\n');
        } else {
            let escaped = html::escape_html(&tokens);
            self.write(&escaped);
            self.newline();
        }
        self.write_str("</code></pre>");

        // 第二个 pre：预览视图
        if self.options.vditor_code_block_preview {
            self.tag(
                "pre",
                &[
                    ("class", "vditor-wysiwyg__preview".to_string()),
                    ("data-render", "2".to_string()),
                ],
                false,
            );
            let pre_div = no_highlight(&language);
            if pre_div {
                self.tag("div", &attrs, false);
            } else {
                self.tag("code", &attrs, false);
            }
            let escaped = html::escape_html(&tokens);
            self.write(&escaped);
            if pre_div {
                self.write_str("</div></pre>");
            } else {
                self.write_str("</code></pre>");
            }
        }
        Status::Continue
    }
}

// ---------- 辅助 ----------

pub(crate) fn data_bytes(node: &Value) -> Vec<u8> {
    node.get("Data")
        .and_then(Value::as_str)
        .map(|text| text.as_bytes().to_vec())
        .unwrap_or_default()
}

pub(crate) fn data_string(node: &Value) -> String {
    node.get("Data")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string()
}

fn first_child_tokens(node: &Value) -> Vec<u8> {
    node.get("Children")
        .and_then(Value::as_array)
        .and_then(|items| items.first())
        .map(data_bytes)
        .unwrap_or_default()
}

fn child_tokens(node: &Value, node_type: &str) -> Vec<u8> {
    child_tokens_opt(node, node_type).unwrap_or_default()
}

/// 对应 Lute 的 ChildByType：**只找直接子节点**。
///
/// 别和 ChildrenByType 搞混——那个是递归的（用 Walk 实现）。
/// 图片里的 dest 必须用这个，否则 ![foo ![bar](/url)](/url2) 会取到内层的 /url。
fn child_tokens_opt(node: &Value, node_type: &str) -> Option<Vec<u8>> {
    let children = node.get("Children").and_then(Value::as_array)?;
    for child in children {
        if child.get("Type").and_then(Value::as_str) == Some(node_type) {
            return Some(data_bytes(child));
        }
    }
    None
}

/// 对应 Lute 的 ChildrenByType：递归找第一个，用于链接引用的 LinkText。
pub(crate) fn deep_child_tokens_opt(node: &Value, node_type: &str) -> Option<Vec<u8>> {
    if node.get("Type").and_then(Value::as_str) == Some(node_type) {
        return Some(data_bytes(node));
    }
    let children = node.get("Children").and_then(Value::as_array)?;
    for child in children {
        if let Some(tokens) = deep_child_tokens_opt(child, node_type) {
            return Some(tokens);
        }
    }
    None
}

/// 列表标记，对应 renderList / renderListItem 里那几个 switch。
pub(crate) fn list_marker(node: &Value, typ: u64) -> Option<String> {
    let list_data = node.get("ListData")?;
    let bullet_char = list_data
        .get("BulletChar")
        .and_then(Value::as_u64)
        .unwrap_or(0);
    // ListData.Marker 是 []byte，JSON 里按 base64 存
    let marker = || {
        list_data
            .get("Marker")
            .and_then(Value::as_str)
            .map(|text| String::from_utf8_lossy(&base64_decode(text)).into_owned())
    };
    let ordered = || {
        let num = list_data.get("Num").and_then(Value::as_i64).unwrap_or(0);
        let delimiter = list_data
            .get("Delimiter")
            .and_then(Value::as_u64)
            .unwrap_or(0);
        Some(format!("{num}{}", delimiter as u8 as char))
    };
    match typ {
        0 => marker(),
        1 => ordered(),
        3 => {
            if bullet_char == 0 {
                ordered()
            } else {
                marker()
            }
        }
        _ => None,
    }
}

fn is_task_list_item(node: &Value) -> bool {
    let Some(children) = node.get("Children").and_then(Value::as_array) else {
        return false;
    };
    let Some(first) = children.first() else {
        return false;
    };
    first
        .get("Children")
        .and_then(Value::as_array)
        .and_then(|items| items.first())
        .map(|item| item.get("Type").and_then(Value::as_str) == Some("NodeTaskListItemMarker"))
        .unwrap_or(false)
}

/// 裁掉首尾空白，对应 Go 的 bytes.TrimSpace。
pub(crate) fn trim_space(tokens: &[u8]) -> Vec<u8> {
    String::from_utf8_lossy(tokens).trim().as_bytes().to_vec()
}

/// 取前一个兄弟节点的文本，对应 node.PreviousNodeText()。
pub(crate) fn previous_text(previous: Option<&Value>) -> String {
    match previous {
        Some(node) => heading_text(node),
        None => String::new(),
    }
}

/// 收集链接引用定义：label → (dest, title)。
pub(crate) fn collect_link_ref_defs(tree: &Value) -> std::collections::HashMap<String, (String, String)> {
    let mut out = std::collections::HashMap::new();
    fn walk(node: &Value, out: &mut std::collections::HashMap<String, (String, String)>) {
        if node.get("Type").and_then(Value::as_str) == Some("NodeLinkRefDef") {
            let label = data_string(node);
            let dest = first_link_dest(node);
            // 注意层级：NodeLinkRefDef -> NodeLink -> NodeLinkTitle，
            // Lute 用的是 link.ChildByType(NodeLinkTitle)，所以要先拿到 NodeLink
            let title = find_child_by_type(node, "NodeLink")
                .and_then(|link| child_tokens_opt(link, "NodeLinkTitle"))
                .map(|tokens| String::from_utf8_lossy(&tokens).into_owned())
                .unwrap_or_default();
            out.insert(fold_key(&label), (dest, title));
        }
        if let Some(children) = node.get("Children").and_then(Value::as_array) {
            for child in children {
                walk(child, out);
            }
        }
    }
    walk(tree, &mut out);
    out
}

/// 找一个直接子节点，对应 ChildByType 返回节点本身（而不是它的 tokens）。
pub(crate) fn find_child_by_type<'a>(node: &'a Value, node_type: &str) -> Option<&'a Value> {
    let children = node.get("Children").and_then(Value::as_array)?;
    children
        .iter()
        .find(|child| child.get("Type").and_then(Value::as_str) == Some(node_type))
}

/// 对应 Lute 的 linkRefFoldKey：取 SimpleFold 折叠环里最小的字符当键。
///
/// 这样 [FOOBAR] 定义和 [foobar] 引用能对上，而 ẞ 和 SS 仍然对不上
/// （这是 Lute 在 JS 版里的取舍，见 parse/linkrefdef_case_foldjs.go 的注释）。
fn fold_key(label: &str) -> String {
    // 暂时只做 ASCII 大写化。Lute 对非 ASCII 还会取 SimpleFold 环的最小字符，
    // 那需要一张从 Go 导出的表；先看 ASCII 化够不够用。
    label
        .chars()
        .map(|ch| {
            if ch.is_ascii_lowercase() {
                ch.to_ascii_uppercase()
            } else {
                ch
            }
        })
        .collect()
}

/// 取 NodeLinkRefDef 里第一个 NodeLink 的 NodeLinkDest 文本。
pub(crate) fn first_link_dest(node: &Value) -> String {
    let Some(children) = node.get("Children").and_then(Value::as_array) else {
        return String::new();
    };
    for child in children {
        if child.get("Type").and_then(Value::as_str) != Some("NodeLink") {
            continue;
        }
        if let Some(tokens) = child_tokens_opt(child, "NodeLinkDest") {
            return String::from_utf8_lossy(&tokens).into_owned();
        }
    }
    String::new()
}

fn heading_id_tokens(node: &Value) -> String {
    child_tokens_opt(node, "NodeHeadingID")
        .map(|tokens| String::from_utf8_lossy(&tokens).into_owned())
        .unwrap_or_default()
}

/// 按文档顺序算出所有标题的规范化 id，对应 Lute 的 headingID0。
pub(crate) fn collect_heading_ids(tree: &Value) -> Vec<String> {
    let mut ids: Vec<String> = Vec::new();
    let mut seen: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
    let mut stack: Vec<&Value> = vec![tree];
    while let Some(node) = stack.pop() {
        if node.get("Type").and_then(Value::as_str) == Some("NodeHeading") {
            let mut id = normalize_heading_id(node);
            while seen.contains_key(&id) {
                id.push('-');
            }
            seen.insert(id.clone(), 1);
            ids.push(id);
        }
        if let Some(children) = node.get("Children").and_then(Value::as_array) {
            for child in children.iter().rev() {
                stack.push(child);
            }
        }
    }
    ids
}

/// 对应 normalizeHeadingID。
fn normalize_heading_id(heading: &Value) -> String {
    let custom = heading_id_tokens(heading);
    let id = if custom.is_empty() {
        heading_text(heading)
    } else {
        custom
    };
    let trimmed = id.trim_start_matches('#');
    let mut out = String::with_capacity(trimmed.len());
    for ch in trimmed.chars() {
        if ch == CARET {
            continue;
        }
        if ch.is_alphanumeric() {
            out.push(ch);
        } else {
            out.push('-');
        }
    }
    out
}

/// 对应 ast.Node.Text()：递归收集文本节点的内容。
pub(crate) fn heading_text(node: &Value) -> String {
    let mut out = String::new();
    fn walk(node: &Value, out: &mut String) {
        let node_type = node.get("Type").and_then(Value::as_str).unwrap_or("");
        match node_type {
            "NodeText" | "NodeLinkText" | "NodeCodeSpanContent" | "NodeEmojiUnicode" => {
                out.push_str(node.get("Data").and_then(Value::as_str).unwrap_or(""));
            }
            "NodeEmoji" => {}
            _ => {}
        }
        if let Some(children) = node.get("Children").and_then(Value::as_array) {
            for child in children {
                walk(child, out);
            }
        }
    }
    walk(node, &mut out);
    out
}

/// 对应 NoHighlight。
fn no_highlight(language: &str) -> bool {
    matches!(
        language.to_lowercase().as_str(),
        "mindmap" | "mermaid" | "echarts" | "abc" | "graphviz" | "flowchart" | "markmap"
            | "plantuml" | "smiles" | "math"
    )
}

pub(crate) fn base64_decode(input: &str) -> Vec<u8> {
    let mut out = Vec::with_capacity(input.len() * 3 / 4 + 3);
    let mut buffer = 0u32;
    let mut bits = 0u32;
    for byte in input.bytes() {
        let value = match byte {
            b'A'..=b'Z' => byte - b'A',
            b'a'..=b'z' => byte - b'a' + 26,
            b'0'..=b'9' => byte - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            b'=' => break,
            _ => continue,
        } as u32;
        buffer = (buffer << 6) | value;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((buffer >> bits) as u8);
        }
    }
    out
}

fn link_path(link_base: &str, link_prefix: &str, dest: &[u8]) -> Vec<u8> {
    let mut out = dest.to_vec();
    if !link_base.is_empty() && is_relative_path(&out) {
        let mut base = link_base.as_bytes().to_vec();
        if !base.ends_with(b"/") {
            base.push(b'/');
        }
        let mut next = base.clone();
        next.extend_from_slice(&out);
        if next != base {
            out = next;
        }
    }
    if !link_prefix.is_empty() {
        let mut next = link_prefix.as_bytes().to_vec();
        next.extend_from_slice(&out);
        out = next;
    }
    out
}

fn is_relative_path(dest: &[u8]) -> bool {
    if dest.is_empty() {
        return true;
    }
    if dest[0] == b'/' {
        return false;
    }
    for byte in dest {
        if *byte == b':' {
            return false;
        }
        if *byte == b'/' {
            break;
        }
    }
    true
}

#[allow(dead_code)]
fn unused_ws() -> &'static [u8] {
    HTML_WS
}