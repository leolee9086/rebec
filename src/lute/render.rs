//! HTML 渲染器，逐函数对照 Lute 的 render/html_renderer.go。
//!
//! 参照是 Go 版 Lute 1.7.9（思源内核锁定的就是它）。Vditor 内置的 lute.min.js 是
//! gopherjs 产物，编译期就关掉了代码高亮、foldBytes 也不折叠，行为已经不同，
//! 所以它只能用来核对 Vditor 侧的调用，不能当渲染等价测试的判据。
//!
//! 树用 serde_json::Value，字段名就是 Lute 的 JSON 字段名（Type / Children / Data ...）。

use serde_json::Value;

use super::options::RenderOptions;
use super::render_base::{
    base64_decode, child_tokens, child_tokens_opt, collect_footnotes_defs, data_bytes, data_string,
    dedup_footnotes, find_footnotes_def, first_child_tokens, link_path, no_highlight, parent_is,
    properties_attrs, render_footnotes_tail, tag_src_path, task_list_item_checked, Status, Writer,
};

/// HTML 渲染器。
pub struct HtmlRenderer<'a> {
    options: &'a RenderOptions,
    writer: Writer,
    /// 收集到的脚注定义（文档顺序、按标签去重），对应 BaseRenderer.FootnotesDefs。
    footnotes_defs: Vec<Value>,
    /// 全量脚注定义（不去重），对应 Tree.indexFootnotesDefs，用于算引用序号。
    footnote_index: Vec<Value>,
    /// 正在渲染脚注定义内部，对应 BaseRenderer.RenderingFootnotes。
    rendering_footnotes: bool,
}

/// 标题层级查表，对应 Lute 的 const headingLevel = " 123456"。
const HEADING_LEVEL: &[u8] = b" 123456";

/// 编辑插入符，占一个 UTF-8 字符位置。
const CARET: char = '\u{2038}';

impl<'a> HtmlRenderer<'a> {
    pub fn new(options: &'a RenderOptions) -> Self {
        Self {
            options,
            writer: Writer::new(),
            footnotes_defs: Vec::new(),
            footnote_index: Vec::new(),
            rendering_footnotes: false,
        }
    }

    /// 渲染整棵树，对应 HtmlRenderer.Render()：先渲染正文，再补文末的脚注定义块。
    ///
    /// 脚注定义先全树预扫一遍：引用可能出现在定义之前，
    /// 所以不能指望遍历到那里时已经收好了。
    pub fn render(mut self, tree: &Value) -> String {
        self.footnote_index = collect_footnotes_defs(tree);
        self.footnotes_defs = dedup_footnotes(&self.footnote_index);
        self.walk(tree, &[], None, None);
        // RenderFootnotes 是拼在正文后面的，不在遍历里
        let defs = self.footnotes_defs.clone();
        let options = self.options;
        let tail = render_footnotes_tail(&defs, |def| {
            let mut renderer = HtmlRenderer {
                options,
                writer: Writer::new(),
                footnotes_defs: Vec::new(),
                footnote_index: Vec::new(),
                rendering_footnotes: true,
            };
            renderer.walk(def, &[], None, None);
            renderer.writer.out
        });
        self.writer.out.push_str(&tail);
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

    /// 属性名是运行时字符串的版本（块级 IAL 的键来自文档）。
    fn tag_owned(&mut self, name: &str, attrs: &[(String, String)], self_closing: bool) {
        self.writer.tag_owned(name, attrs, self_closing);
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
            "NodeParagraph" => self.render_paragraph(node, ancestors, true),
            "NodeText" => self.render_text(node),
            "NodeHeading" => self.render_heading(node, true),
            "NodeHeadingC8hMarker" | "NodeHeadingID" => Status::Continue,
            "NodeThematicBreak" => {
                self.newline();
                self.tag("hr", &[], true);
                self.newline();
                Status::Continue
            }
            "NodeBlockquote" => self.render_blockquote(node, true),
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
            // 删除线：Lute 把 del 标签挂在开标记上，节点本身只管自动空格。
            // 自动空格（TextAutoSpace）还没实现，auto_space 关闭时它本来就是空操作。
            "NodeStrikethrough" => Status::Continue,
            "NodeStrikethrough1OpenMarker" | "NodeStrikethrough2OpenMarker" => {
                self.tag("del", &[], false);
                Status::Continue
            }
            "NodeStrikethrough1CloseMarker" | "NodeStrikethrough2CloseMarker" => {
                self.tag("/del", &[], false);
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
                // 对应 renderHTML：里面的 src="…" 要走一遍 LinkPath，协议相对地址补 https:
                let tokens = tag_src_path(
                    &self.options.link_base,
                    &self.options.link_prefix,
                    CARET,
                    &tokens,
                );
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
            // 表格：table / thead / tbody / tr / th / td 各管一层
            "NodeTable" => {
                // 表格的块级 IAL 直接摊成属性
                let attrs = properties_attrs(node);
                self.tag_owned("table", &attrs, false);
                self.newline();
                Status::Continue
            }
            "NodeTableHead" => {
                self.tag("thead", &[], false);
                self.newline();
                Status::Continue
            }
            "NodeTableRow" => {
                self.tag("tr", &[], false);
                self.newline();
                Status::Continue
            }
            "NodeTableCell" => {
                // 表头里的单元格用 th，正文用 td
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
                // 对应 renderTableCell：单元格属性里只取 style 这一项，
                // 再把对齐合进去（已有 text-align 声明就不再追加）。
                if let Some(style) = node
                    .get("Properties")
                    .and_then(|props| props.get("style"))
                    .and_then(Value::as_str)
                {
                    attrs.push(("style", style.to_string()));
                }
                append_table_cell_align_style(align, &mut attrs);
                self.tag(tag, &attrs, false);
                Status::Continue
            }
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
                // 表格单元格里的 | 要还原，见 vditor#1550。
                // 注意这里必须沿祖先链找单元格，直接父是 NodeInlineMath。
                if parent_is(ancestors, "NodeTableCell") {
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
                // class 在前，块级 IAL 的属性跟在后面
                let mut attrs: Vec<(String, String)> =
                    vec![("class".to_string(), "language-math".to_string())];
                attrs.extend(properties_attrs(node));
                self.tag_owned("div", &attrs, false);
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
            // 脚注：引用处写 sup；定义块和定义本身在正文里什么都不输出，
            // 定义统一在文末的 RenderFootnotes 里出。
            "NodeFootnotesDefBlock" => Status::Continue,
            "NodeFootnotesDef" => {
                if self.rendering_footnotes {
                    Status::Continue
                } else {
                    Status::SkipChildren
                }
            }
            "NodeFootnotesRef" => self.render_footnotes_ref(node),
            _ => self.render_default(node),
        }
    }

    fn exit(&mut self, node: &Value, ancestors: &[&Value]) -> Status {
        let Some(node_type) = node.get("Type").and_then(Value::as_str) else {
            return Status::Continue;
        };
        match node_type {
            "NodeParagraph" => self.render_paragraph(node, ancestors, false),
            "NodeHeading" => self.render_heading(node, false),
            "NodeBlockquote" => self.render_blockquote(node, false),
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
            // 表格收口。注意 thead 后面如果有数据行，还要补一个 tbody 开标签
            "NodeTable" => {
                let has_body_rows = node
                    .get("Children")
                    .and_then(Value::as_array)
                    .map(|items| items.len() > 1)
                    .unwrap_or(false);
                if has_body_rows {
                    self.tag("/tbody", &[], false);
                }
                self.newline();
                self.tag("/table", &[], false);
                self.newline();
                Status::Continue
            }
            "NodeTableHead" => {
                self.tag("/thead", &[], false);
                self.newline();
                let has_next = ancestors
                    .last()
                    .and_then(|parent| parent.get("Children"))
                    .and_then(Value::as_array)
                    .map(|items| {
                        items
                            .iter()
                            .position(|item| std::ptr::eq(item, node))
                            .map(|pos| pos + 1 < items.len())
                            .unwrap_or(false)
                    })
                    .unwrap_or(false);
                if has_next {
                    self.tag("tbody", &[], false);
                }
                self.newline();
                Status::Continue
            }
            "NodeTableRow" => {
                self.tag("/tr", &[], false);
                self.newline();
                Status::Continue
            }
            "NodeTableCell" => {
                let in_head = ancestors
                    .get(ancestors.len().saturating_sub(2))
                    .and_then(|grandparent| grandparent.get("Type"))
                    .and_then(Value::as_str)
                    == Some("NodeTableHead");
                let tag = if in_head { "/th" } else { "/td" };
                self.tag(tag, &[], false);
                self.newline();
                Status::Continue
            }
            _ => self.render_default(node),
        }
    }

    // ---------- 各节点 ----------

    /// 对应 renderDefault：没有登记渲染函数的节点，Lute 会把这句话原样写进输出。
    ///
    /// 进、出各写一次，所以同一个节点会出现两遍——这是 Lute 的实际行为。
    /// 登记过但内部是空实现的类型仍然什么都不写。
    fn render_default(&mut self, node: &Value) -> Status {
        let node_type = node.get("Type").and_then(Value::as_str).unwrap_or("");
        if super::registered::is_registered(super::registered::HTML, node_type) {
            return Status::Continue;
        }
        let tokens = data_bytes(node);
        self.write_str(&super::registered::not_found(node_type, &tokens));
        Status::Continue
    }

    /// 对应 renderFootnotesRef：序号是定义在全文里的位置（1 基），不是引用出现的次序。
    fn render_footnotes_ref(&mut self, node: &Value) -> Status {
        let tokens = data_bytes(node);
        let Some((index, _)) = find_footnotes_def(&self.footnote_index, &tokens, false) else {
            // 找不到定义的引用不输出，对应 Lute 里的 `return ast.WalkContinue`
            return Status::Continue;
        };
        let index_str = index.to_string();
        let ref_id = node
            .get("FootnotesRefId")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        self.tag(
            "sup",
            &[
                ("class", "footnotes-ref".to_string()),
                ("id", format!("footnotes-ref-{ref_id}")),
            ],
            false,
        );
        let href = format!("{}#footnotes-def-{index_str}", self.options.link_base);
        self.tag("a", &[("href", href)], false);
        self.write_str(&index_str);
        self.tag("/a", &[], false);
        self.tag("/sup", &[], false);
        Status::Continue
    }

    /// 对应 renderParagraph。
    fn render_paragraph(&mut self, node: &Value, ancestors: &[&Value], entering: bool) -> Status {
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
            // 块级 IAL 直接摊成属性，对应 Tag("p", append(attrs, node.KramdownIAL...))
            let attrs = properties_attrs(node);
            self.tag_owned("p", &attrs, false);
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
    fn render_blockquote(&mut self, node: &Value, entering: bool) -> Status {
        if entering {
            self.newline();
            let attrs = properties_attrs(node);
            self.tag_owned("blockquote", &attrs, false);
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
            let mut attrs: Vec<(String, String)> = Vec::new();
            if self.options.render_list_style {
                if let Some(style) = list_style(node, typ) {
                    attrs.push(("data-style".to_string(), style));
                }
            }
            if is_ordered {
                let start = list_data
                    .and_then(|data| data.get("Start"))
                    .and_then(Value::as_i64)
                    .unwrap_or(0);
                if bullet_char == 0 && start != 1 {
                    attrs.push(("start".to_string(), start.to_string()));
                }
            }
            attrs.extend(properties_attrs(node));
            self.tag_owned(tag, &attrs, false);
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
                let tokens = first_child_tokens(node);
                // 缩进代码块也能高亮，没有语言信息，全靠自动识别
                if self.options.code_syntax_highlight {
                    let code = String::from_utf8_lossy(&tokens).into_owned();
                    let highlighted = super::highlight::highlight(&code, "");
                    self.tag("pre", &[], false);
                    if highlighted.language.is_empty() {
                        self.write_str("<code class=\"highlight-chroma\">");
                    } else {
                        self.write_str(&format!(
                            "<code class=\"language-{} highlight-chroma\">",
                            highlighted.language
                        ));
                    }
                    self.write_str(&highlighted.html);
                } else {
                    self.write_str("<pre><code>");
                    let escaped = super::html::escape_html(&tokens);
                    self.write(&escaped);
                }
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
            // 开了高亮且不走 preDiv 时，整块交给高亮处理，结构完全不一样
            if self.options.code_syntax_highlight && !pre_div {
                let code = String::from_utf8_lossy(&tokens).into_owned();
                let highlighted = super::highlight::highlight(&code, &language);
                // 块级 IAL 挂在 NodeCodeBlock 上，这里是它的孩子，要取父节点
                let block = ancestors.last().copied().unwrap_or(node);
                let pre_attrs = properties_attrs(block);
                self.tag_owned("pre", &pre_attrs, false);
                if highlighted.language.is_empty() {
                    self.write_str("<code class=\"highlight-chroma\">");
                } else {
                    self.write_str(&format!(
                        "<code class=\"language-{} highlight-chroma\">",
                        highlighted.language
                    ));
                }
                self.write_str(&highlighted.html);
                return Status::Continue;
            }
            // Lute 在进入这段之前就写了 <pre>（preDiv 时不写）
            if !pre_div {
                let block = ancestors.last().copied().unwrap_or(node);
                let pre_attrs = properties_attrs(block);
                self.tag_owned("pre", &pre_attrs, false);
            }
            if !info.is_empty() {
                if pre_div {
                    // 脑图要把 ECharts 树图 JSON 写进 data-code
                    if language == "mindmap" {
                        let code = String::from_utf8_lossy(&tokens).into_owned();
                        let data_code = super::mindmap::echarts_mindmap(&code);
                        self.write_str(&format!(
                            "<div data-code=\"{data_code}\" class=\"language-mindmap\">"
                        ));
                    } else {
                        self.write_str(&format!("<div class=\"language-{language}\">"));
                    }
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

/// 对应 appendTableCellAlignStyle：把对齐合进已有 style，
/// 已有 text-align 声明时不再追加。
fn append_table_cell_align_style(align: i64, attrs: &mut Vec<(&'static str, String)>) {
    let value = match align {
        1 => "left",
        2 => "center",
        3 => "right",
        _ => return,
    };
    for attr in attrs.iter_mut() {
        if attr.0 != "style" {
            continue;
        }
        for declaration in attr.1.split(';') {
            if let Some((property, _)) = declaration.split_once(':') {
                if property.trim().eq_ignore_ascii_case("text-align") {
                    return;
                }
            }
        }
        let mut style = attr.1.trim().to_string();
        if !style.is_empty() && !style.ends_with(';') {
            style.push(';');
        }
        if !style.is_empty() {
            style.push(' ');
        }
        attr.1 = format!("{style}text-align: {value};");
        return;
    }
    attrs.push(("style", format!("text-align: {value};")));
}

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

