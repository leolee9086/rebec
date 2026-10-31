//! HTML 渲染器，逐函数对照 Lute 的 render/html_renderer.go。
//!
//! 判据是 Vditor 真正加载的 lute.min.js（gopherjs 编译的 JS 版）——
//! 它和 Go 版在代码块上不同：JS 版不做语法高亮，所以这里不移植 chroma。
//!
//! 树用 serde_json::Value，字段名就是 Lute 的 JSON 字段名（Type / Children / Data ...）。

use serde_json::Value;

use super::options::RenderOptions;
use super::render_base::{
    base64_decode, child_tokens, child_tokens_opt, data_bytes, data_string, first_child_tokens,
    link_path, no_highlight, task_list_item_checked, Status, Writer,
};

/// HTML 渲染器。
pub struct HtmlRenderer<'a> {
    options: &'a RenderOptions,
    writer: Writer,
}

/// 标题层级查表，对应 Lute 的 const headingLevel = " 123456"。
const HEADING_LEVEL: &[u8] = b" 123456";

impl<'a> HtmlRenderer<'a> {
    pub fn new(options: &'a RenderOptions) -> Self {
        Self {
            options,
            writer: Writer::new(),
        }
    }

    /// 渲染整棵树，对应 HtmlRenderer.Render()。
    pub fn render(mut self, tree: &Value) -> String {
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

    // ---------- 遍历 ----------

    fn walk(
        &mut self,
        node: &Value,
        ancestors: &[&Value],
        previous: Option<&Value>,
        next: Option<&Value>,
    ) -> Status {
        super::render_base::walk(self, node, ancestors, previous, next)
    }

    // ---------- 节点分发 ----------

    fn enter(
        &mut self,
        node: &Value,
        ancestors: &[&Value],
        _previous: Option<&Value>,
        _next: Option<&Value>,
    ) -> Status {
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
                self.newline();
                self.tag("hr", &[], true);
                self.newline();
                Status::Continue
            }
            "NodeBlockquote" => self.render_blockquote(true),
            "NodeBlockquoteMarker" => Status::Continue,
            "NodeList" => self.render_list(node, true),
            "NodeListItem" => self.render_list_item(node, true),
            "NodeCodeSpan" => Status::Continue,
            "NodeCodeSpanOpenMarker" => {
                self.tag("code", &[], false);
                Status::Continue
            }
            "NodeCodeSpanContent" => {
                let tokens = data_bytes(node);
                let escaped = super::html::escape_html(&tokens);
                self.write(&escaped);
                Status::Continue
            }
            "NodeCodeSpanCloseMarker" => {
                self.tag("/code", &[], false);
                Status::Continue
            }
            "NodeEmphasis" | "NodeStrong" => Status::Continue,
            "NodeEmA6kOpenMarker" | "NodeEmU8eOpenMarker" => {
                self.tag("em", &[], false);
                Status::Continue
            }
            "NodeEmA6kCloseMarker" | "NodeEmU8eCloseMarker" => {
                self.tag("/em", &[], false);
                Status::Continue
            }
            "NodeStrongA6kOpenMarker" | "NodeStrongU8eOpenMarker" => {
                self.tag("strong", &[], false);
                Status::Continue
            }
            "NodeStrongA6kCloseMarker" | "NodeStrongU8eCloseMarker" => {
                self.tag("/strong", &[], false);
                Status::Continue
            }
            "NodeHardBreak" => {
                self.tag("br", &[], true);
                self.newline();
                Status::Continue
            }
            "NodeSoftBreak" => {
                if self.options.soft_break2_hard_break {
                    self.tag("br", &[], true);
                    self.newline();
                } else {
                    self.newline();
                }
                Status::Continue
            }
            "NodeLink" => self.render_link(node, true),
            "NodeLinkText" => {
                let tokens = data_bytes(node);
                let escaped = super::html::escape_html(&tokens);
                self.write(&escaped);
                Status::Continue
            }
            "NodeLinkDest" | "NodeLinkTitle" | "NodeLinkSpace" => Status::Continue,
            "NodeImage" => self.render_image(node, true),
            "NodeBang" | "NodeOpenBracket" | "NodeCloseBracket" | "NodeOpenParen"
            | "NodeCloseParen" | "NodeLess" | "NodeGreater" | "NodeOpenBrace"
            | "NodeCloseBrace" => Status::Continue,
            "NodeInlineHTML" => {
                let tokens = data_bytes(node);
                self.write(&tokens);
                Status::Continue
            }
            "NodeHTMLBlock" => {
                self.newline();
                let tokens = data_bytes(node);
                self.write(&tokens);
                self.newline();
                Status::Continue
            }
            "NodeHTMLEntity" => {
                // Lute 这里用 Tokens（已反转义的字符）再转义一遍，
                // 所以 &amp; 渲染出来还是 &amp;，&#X22; 渲染成 &quot;
                let tokens = data_bytes(node);
                let escaped = super::html::escape_html(&tokens);
                self.write(&escaped);
                Status::Continue
            }
            "NodeYamlFrontMatter" => {
                self.newline();
                Status::Continue
            }
            "NodeYamlFrontMatterOpenMarker" => {
                self.tag(
                    "pre",
                    &[("class", "vditor-yml-front-matter".to_string())],
                    false,
                );
                self.write_str("<code class=\"language-yaml\">");
                Status::Continue
            }
            "NodeYamlFrontMatterContent" => {
                let tokens = data_bytes(node);
                let escaped = super::html::escape_html(&tokens);
                self.write(&escaped);
                Status::Continue
            }
            "NodeYamlFrontMatterCloseMarker" => {
                self.write_str("</code></pre>");
                Status::Continue
            }
            "NodeBackslash" => Status::Continue,
            "NodeBackslashContent" => {
                let tokens = data_bytes(node);
                let escaped = super::html::escape_html(&tokens);
                self.write(&escaped);
                Status::Continue
            }
            "NodeLinkRefDefBlock" | "NodeLinkRefDef" => Status::SkipChildren,
            "NodeCodeBlock" => self.render_code_block(node, true),
            "NodeCodeBlockFenceOpenMarker" | "NodeCodeBlockFenceInfoMarker"
            | "NodeCodeBlockFenceCloseMarker" => Status::Continue,
            "NodeCodeBlockCode" => self.render_code_block_code(node, ancestors, true),
            "NodeTaskListItemMarker" => self.render_task_list_item_marker(node),
            // 行内数学：开始标记写成 span.language-math，内容转义，结束标记收口
            "NodeInlineMath" => Status::Continue,
            "NodeInlineMathOpenMarker" => {
                self.tag(
                    "span",
                    &[("class", "language-math".to_string())],
                    false,
                );
                Status::Continue
            }
            "NodeInlineMathContent" => {
                let mut tokens = data_bytes(node);
                // 表格单元格里的 | 要还原，见 vditor#1550
                if ancestors
                    .last()
                    .and_then(|parent| parent.get("Type"))
                    .and_then(Value::as_str)
                    == Some("NodeTableCell")
                {
                    tokens = String::from_utf8_lossy(&tokens)
                        .replace("\\|", "|")
                        .into_bytes();
                }
                let escaped = super::html::escape_html(&tokens);
                self.write(&escaped);
                Status::Continue
            }
            "NodeInlineMathCloseMarker" => {
                self.tag("/span", &[], false);
                Status::Continue
            }
            // 数学块：div.language-math，收口由 CloseMarker 负责
            "NodeMathBlock" => {
                self.newline();
                self.tag("div", &[("class", "language-math".to_string())], false);
                Status::Continue
            }
            "NodeMathBlockOpenMarker" => Status::Continue,
            "NodeMathBlockContent" => {
                let tokens = data_bytes(node);
                let escaped = super::html::escape_html(&tokens);
                self.write(&escaped);
                Status::Continue
            }
            "NodeMathBlockCloseMarker" => {
                self.tag("/div", &[], false);
                Status::Continue
            }
            // emoji：别名节点和容器节点本身什么都不写，
            // 图片型和 Unicode 型各写自己的 tokens（Lute 也是这么分的）
            "NodeEmoji" | "NodeEmojiAlias" => Status::Continue,
            "NodeEmojiImg" | "NodeEmojiUnicode" => {
                let tokens = data_bytes(node);
                self.write(&tokens);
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
            "NodeBlockquote" => self.render_blockquote(false),
            "NodeList" => self.render_list(node, false),
            "NodeListItem" => self.render_list_item(node, false),
            "NodeLink" => self.render_link(node, false),
            "NodeImage" => self.render_image(node, false),
            "NodeCodeBlock" => self.render_code_block(node, false),
            "NodeCodeBlockCode" => self.render_code_block_code(node, ancestors, false),
            // Lute 的 renderYamlFrontMatter 不分 entering/exiting，两处都 Newline
            "NodeYamlFrontMatter" => {
                self.newline();
                Status::Continue
            }
            // 数学块同理，出去时也补一个换行
            "NodeMathBlock" => {
                self.newline();
                Status::Continue
            }
            _ => Status::Continue,
        }
    }

    // ---------- 各节点 ----------

    /// 对应 renderParagraph。
    fn render_paragraph(&mut self, ancestors: &[&Value], entering: bool) -> Status {
        // List.ListItem.Paragraph 且列表紧凑时不输出 p 标签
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
            self.newline();
            self.tag("p", &[], false);
        } else {
            self.tag("/p", &[], false);
            self.newline();
        }
        Status::Continue
    }

    /// 对应 renderText。
    fn render_text(&mut self, node: &Value) -> Status {
        let mut tokens = data_bytes(node);
        if self.options.auto_space {
            tokens = super::space::space0(&String::from_utf8_lossy(&tokens)).into_bytes();
        }
        if self.options.fix_term_typo {
            super::options::fix_term_typo(&mut tokens, &self.options.terms);
        }
        let escaped = super::html::escape_html(&tokens);
        self.write(&escaped);
        Status::Continue
    }

    /// 对应 renderHeading。
    fn render_heading(&mut self, node: &Value, entering: bool) -> Status {
        let level = node
            .get("HeadingLevel")
            .and_then(Value::as_u64)
            .unwrap_or(1)
            .clamp(1, 6) as usize;
        let tag = HEADING_LEVEL[level] as char;
        if entering {
            self.newline();
            self.write_str(&format!("<h{tag}>"));
        } else {
            self.write_str(&format!("</h{tag}>"));
            self.newline();
        }
        Status::Continue
    }

    /// 对应 renderBlockquote。
    fn render_blockquote(&mut self, entering: bool) -> Status {
        if entering {
            self.newline();
            self.tag("blockquote", &[], false);
            self.newline();
        } else {
            self.newline();
            self.write_str("</blockquote>");
            self.newline();
        }
        Status::Continue
    }

    /// 对应 renderList。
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
            self.newline();
            let mut attrs: Vec<(&str, String)> = Vec::new();
            if self.options.render_list_style {
                if let Some(style) = list_style(node, typ) {
                    attrs.push(("data-style", style));
                }
            }
            if is_ordered {
                let start = list_data
                    .and_then(|data| data.get("Start"))
                    .and_then(Value::as_i64)
                    .unwrap_or(0);
                if bullet_char == 0 && start != 1 {
                    attrs.push(("start", start.to_string()));
                }
            }
            self.tag(tag, &attrs, false);
            self.newline();
        } else {
            self.newline();
            self.tag(&format!("/{tag}"), &[], false);
            self.newline();
        }
        Status::Continue
    }

    /// 对应 renderListItem。
    fn render_list_item(&mut self, node: &Value, entering: bool) -> Status {
        if entering {
            let mut attrs: Vec<(&str, String)> = Vec::new();
            if let Some(class) = self.task_list_class(node) {
                attrs.push(("class", class));
            }
            self.tag("li", &attrs, false);
        } else {
            self.tag("/li", &[], false);
            self.newline();
        }
        Status::Continue
    }

    /// 任务列表项要加 class，对应 renderListItem 里那段判断。
    ///
    /// 注意 HTML 渲染器这里比 IR 和 wysiwyg 宽：两种结构都认，
    /// 既接受 li.task，也接受 li.p.task。而且完成态还要加 vditor-task--done 后缀。
    fn task_list_class(&self, node: &Value) -> Option<String> {
        if self.options.gfm_task_list_item_class.is_empty() {
            return None;
        }
        let Some(first) = node
            .get("Children")
            .and_then(Value::as_array)
            .and_then(|items| items.first())
        else {
            return None;
        };
        let first_is_marker =
            first.get("Type").and_then(Value::as_str) == Some("NodeTaskListItemMarker");
        let deep_is_marker = first
            .get("Children")
            .and_then(Value::as_array)
            .and_then(|items| items.first())
            .map(|item| item.get("Type").and_then(Value::as_str) == Some("NodeTaskListItemMarker"))
            .unwrap_or(false);
        if !first_is_marker && !deep_is_marker {
            return None;
        }
        let mut class = self.options.gfm_task_list_item_class.clone();
        if task_list_item_checked(node) {
            class.push_str(" vditor-task--done");
        }
        Some(class)
    }

    /// 对应 renderTaskListItemMarker：输出一个禁用的 checkbox。
    fn render_task_list_item_marker(&mut self, node: &Value) -> Status {
        let mut attrs: Vec<(&str, String)> = Vec::new();
        let checked = node
            .get("TaskListItemChecked")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        if checked {
            attrs.push(("checked", String::new()));
        }
        attrs.push(("disabled", String::new()));
        attrs.push(("type", "checkbox".to_string()));
        if self.options.data_task {
            let marker = data_string(node);
            attrs.push(("data-task", marker));
        }
        self.tag("input", &attrs, true);
        Status::Continue
    }

    /// 对应 renderLink。
    fn render_link(&mut self, node: &Value, entering: bool) -> Status {
        if entering {
            let mut dest = child_tokens(node, "NodeLinkDest");
            if self.options.sanitize
                && String::from_utf8_lossy(&dest)
                    .trim()
                    .to_lowercase()
                    .starts_with("javascript:")
            {
                dest = Vec::new();
            }
            let dest = link_path(&self.options.link_base, &self.options.link_prefix, &dest);
            let mut attrs: Vec<(&str, String)> = Vec::new();
            attrs.push((
                "href",
                String::from_utf8_lossy(&super::html::escape_html(&dest)).into_owned(),
            ));
            if let Some(title) = child_tokens_opt(node, "NodeLinkTitle") {
                if !title.is_empty() {
                    attrs.push((
                        "title",
                        String::from_utf8_lossy(&super::html::escape_html(&title)).into_owned(),
                    ));
                }
            }
            self.tag("a", &attrs, false);
        } else {
            self.tag("/a", &[], false);
        }
        Status::Continue
    }

    /// 对应 renderImage。
    fn render_image(&mut self, node: &Value, entering: bool) -> Status {
        if entering {
            if self.writer.disable_tags == 0 {
                self.write_str("<img src=\"");
                let dest = child_tokens(node, "NodeLinkDest");
                let dest = link_path(&self.options.link_base, &self.options.link_prefix, &dest);
                if !self.options.image_lazy_loading.is_empty() {
                    let lazy = super::html::escape_html(self.options.image_lazy_loading.as_bytes());
                    self.write(&lazy);
                    self.write_str("\" data-src=\"");
                }
                let escaped = super::html::escape_html(&dest);
                self.write(&escaped);
                self.write_str("\" alt=\"");
            }
            self.writer.disable_tags += 1;
            return Status::Continue;
        }
        self.writer.disable_tags -= 1;
        if self.writer.disable_tags == 0 {
            self.write_byte(b'"');
            if let Some(title) = child_tokens_opt(node, "NodeLinkTitle") {
                if !title.is_empty() {
                    self.write_str(" title=\"");
                    let escaped = super::html::escape_html(&title);
                    self.write(&escaped);
                    self.write_byte(b'"');
                }
            }
            self.write_str(" />");
        }
        Status::Continue
    }

    /// 对应 renderCodeBlock（JS 版：不做语法高亮）。
    fn render_code_block(&mut self, node: &Value, entering: bool) -> Status {
        self.newline();
        let fenced = node
            .get("IsFencedCodeBlock")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        if !fenced {
            if entering {
                self.write_str("<pre><code>");
                let tokens = first_child_tokens(node);
                let escaped = super::html::escape_html(&tokens);
                self.write(&escaped);
                self.write_str("</code></pre>");
                self.newline();
                return Status::SkipChildren;
            }
            return Status::Continue;
        }
        Status::Continue
    }

    /// 对应 renderCodeBlockCode（JS 版）。
    fn render_code_block_code(
        &mut self,
        node: &Value,
        ancestors: &[&Value],
        entering: bool,
    ) -> Status {
        // 这里的 Newline 只在 entering 里调（Lute 的 renderCodeBlockCode 就是这样），
        // 放到函数开头会让空代码块多出一个换行。
        if entering {
            self.newline();
        }
        let info = ancestors
            .last()
            .and_then(|parent| parent.get("CodeBlockInfo"))
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        // Lute 的 CodeBlockInfo 是 []byte，JSON 里按 base64 存，要解回来
        let info = String::from_utf8_lossy(&base64_decode(&info)).into_owned();
        let language = info.split(' ').next().unwrap_or("").to_string();
        let pre_div = no_highlight(&language);
        if entering {
            let tokens = data_bytes(node);
            // Lute 在进入这段之前就写了 <pre>（preDiv 时不写）
            if !pre_div {
                self.tag("pre", &[], false);
            }
            if !info.is_empty() {
                if pre_div {
                    self.write_str(&format!("<div class=\"language-{language}\">"));
                } else {
                    self.write_str(&format!("<code class=\"language-{language}\">"));
                }
                let escaped = super::html::escape_html(&tokens);
                self.write(&escaped);
            } else {
                self.write_str("<code>");
                let escaped = super::html::escape_html(&tokens);
                self.write(&escaped);
            }
        } else {
            if pre_div {
                self.write_str("</div>");
            } else {
                self.write_str("</code></pre>");
            }
            self.newline();
        }
        Status::Continue
    }
}

impl<'a> super::render_base::Renderer for HtmlRenderer<'a> {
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
        HtmlRenderer::enter(self, node, ancestors, previous, next)
    }

    fn exit(&mut self, node: &Value, ancestors: &[&Value]) -> Status {
        HtmlRenderer::exit(self, node, ancestors)
    }
}

// ---------- 辅助 ----------

/// 对应 renderListStyle 里取 data-style 的那段。
fn list_style(node: &Value, typ: u64) -> Option<String> {
    let list_data = node.get("ListData")?;
    match typ {
        0 => list_data
            .get("Marker")
            .and_then(Value::as_str)
            .map(|text| text.to_string()),
        1 => {
            let num = list_data.get("Num").and_then(Value::as_i64).unwrap_or(0);
            let delimiter = list_data.get("Delimiter").and_then(Value::as_u64).unwrap_or(0);
            Some(format!("{num}{}", delimiter as u8 as char))
        }
        3 => {
            let bullet_char = list_data
                .get("BulletChar")
                .and_then(Value::as_u64)
                .unwrap_or(0);
            if bullet_char == 0 {
                let num = list_data.get("Num").and_then(Value::as_i64).unwrap_or(0);
                let delimiter = list_data.get("Delimiter").and_then(Value::as_u64).unwrap_or(0);
                Some(format!("{num}{}", delimiter as u8 as char))
            } else {
                list_data
                    .get("Marker")
                    .and_then(Value::as_str)
                    .map(|text| text.to_string())
            }
        }
        _ => None,
    }
}

