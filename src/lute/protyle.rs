//! 思源 Protyle 的块级 DOM 渲染器，逐函数对照 Lute 的 render/protyle_renderer.go。
//!
//! 输出形如：
//!   <div data-node-id="…" data-node-index="1" data-type="NodeParagraph" class="p">
//!     <div contenteditable="true" spellcheck="false">正文</div>
//!     <div class="protyle-attr" contenteditable="false">​</div>
//!   </div>
//!
//! 注意 data-node-id 是**随机生成**的（只有 IAL 里给了 id 才用那个），
//! 所以和基准比对时必须先把 id 归一化，否则永远对不上。

use serde_json::Value;

use super::html;
use super::options::RenderOptions;
use super::render_base::{data_bytes, properties_attrs, Renderer, Status, Writer};

/// 插入符 U+2038。
const CARET: char = '\u{2038}';
/// 零宽空格 U+200B。
const ZWSP: char = '\u{200b}';
/// 零宽连接符 U+2060（对应 editor.WordJoiner）。
const WORD_JOINER: char = '\u{2060}';
/// IAL 里换行的转义形式。
const IAL_VAL_ESC_NEWLINE: &str = "<br />";

/// Protyle 块级渲染器。
pub struct ProtyleRenderer<'a> {
    options: &'a RenderOptions,
    writer: Writer,
    /// data-node-index 的当前值，对应 Go 的 r.NodeIndex。
    node_index: i64,
}

impl<'a> Renderer for ProtyleRenderer<'a> {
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
        ProtyleRenderer::enter(self, node, ancestors, previous, next)
    }

    fn exit(&mut self, node: &Value, ancestors: &[&Value]) -> Status {
        ProtyleRenderer::exit(self, node, ancestors)
    }
}

impl<'a> ProtyleRenderer<'a> {
    pub fn new(options: &'a RenderOptions) -> Self {
        Self {
            options,
            writer: Writer::new(),
            node_index: options.node_index_start,
        }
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

    /// 渲染整棵树。
    pub fn render(mut self, tree: &Value) -> String {
        self.walk(tree, &[], None, None);
        self.writer.out
    }

    // ---------- 输出原语 ----------

    fn write(&mut self, content: &[u8]) {
        if content.is_empty() {
            return;
        }
        self.writer.out.push_str(&String::from_utf8_lossy(content));
        self.writer.last_out = *content.last().unwrap();
    }

    fn write_str(&mut self, content: &str) {
        if content.is_empty() {
            return;
        }
        self.writer.out.push_str(content);
        self.writer.last_out = *content.as_bytes().last().unwrap();
    }

    fn tag(&mut self, name: &str, attrs: &[(String, String)]) {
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
        text.push('>');
        self.write_str(&text);
    }

    /// 只带一个 class 的开标签。
    fn tag_class(&mut self, name: &str, class: &str) {
        self.tag(name, &[("class".to_string(), class.to_string())]);
    }

    // ---------- 节点属性 ----------

    /// 对应 BaseRenderer.NodeID：IAL 里有 id 就用，否则生成一个新的。
    fn node_id(node: &Value) -> String {
        let id = ial_attr(node, "id");
        if id.is_empty() {
            super::node_id::new_node_id()
        } else {
            id
        }
    }

    /// 对应 blockNodeAttrs：data-node-id / data-node-index / data-type / class / 其余 IAL。
    fn block_node_attrs(
        &mut self,
        node: &Value,
        ancestors: &[&Value],
        class: &str,
    ) -> Vec<(String, String)> {
        let mut attrs: Vec<(String, String)> = Vec::new();
        attrs.push(("data-node-id".to_string(), Self::node_id(node)));

        // 只有文档的直接子节点才有编号
        let parent_is_document = ancestors
            .last()
            .map(|parent| parent.get("Type").and_then(Value::as_str) == Some("NodeDocument"))
            .unwrap_or(false);
        if parent_is_document {
            attrs.push(("data-node-index".to_string(), self.node_index.to_string()));
            self.node_index += 1;
        }

        attrs.push((
            "data-type".to_string(),
            node.get("Type")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string(),
        ));
        attrs.push(("class".to_string(), class.to_string()));

        for (key, value) in properties_attrs(node) {
            if key == "id" {
                continue;
            }
            attrs.push((key, value.replace(IAL_VAL_ESC_NEWLINE, "\n")));
        }
        attrs
    }

    fn spellcheck(&self, attrs: &mut Vec<(String, String)>) {
        attrs.push((
            "spellcheck".to_string(),
            self.options.spellcheck.to_string(),
        ));
    }

    fn contenteditable(&self, node: &Value, attrs: &mut Vec<(String, String)>) {
        let value = ial_attr(node, "contenteditable");
        if !value.is_empty() {
            attrs.push(("contenteditable".to_string(), value));
        } else {
            attrs.push((
                "contenteditable".to_string(),
                self.options.protyle_contenteditable.to_string(),
            ));
        }
    }

    /// 对应 renderIAL：块尾那个属性面板。
    fn render_ial(&mut self, node: &Value) {
        let attrs = vec![
            ("class".to_string(), "protyle-attr".to_string()),
            ("contenteditable".to_string(), "false".to_string()),
        ];
        self.tag("div", &attrs);

        // 书签 / 命名 / 别名：带图标的那种
        for (name, class, icon) in [
            ("bookmark", "protyle-attr--bookmark", ""),
            ("name", "protyle-attr--name", "N"),
            ("alias", "protyle-attr--alias", "A"),
        ] {
            let value = ial_attr(node, name);
            if value.is_empty() {
                continue;
            }
            let value = html::escape_html_str(&value.replace(IAL_VAL_ESC_NEWLINE, "\n"));
            self.tag_class("div", class);
            if !icon.is_empty() {
                self.write_str(&format!("<svg><use xlink:href=\"#icon{icon}\"></use></svg>"));
            }
            self.write_str(&value);
            self.tag("/div", &[]);
        }

        // 备注：内容放在 aria-label 上
        let memo = ial_attr(node, "memo");
        if !memo.is_empty() {
            let memo = html::escape_html_str(&memo.replace(IAL_VAL_ESC_NEWLINE, "\n"));
            let attrs = vec![
                (
                    "class".to_string(),
                    "protyle-attr--memo ariaLabel".to_string(),
                ),
                ("aria-label".to_string(), memo),
                ("data-position".to_string(), "4north".to_string()),
            ];
            self.tag("div", &attrs);
            self.write_str("<svg><use xlink:href=\"#iconM\"></use></svg>");
            self.tag("/div", &[]);
        }

        // 关联数据库
        let avs = ial_attr(node, "custom-avs");
        if !avs.is_empty() {
            self.tag_class("div", "protyle-attr--av");
            self.write_str("<svg><use xlink:href=\"#iconDatabase\"></use></svg>");
            self.write_str(&ial_attr(node, "av-names"));
            self.tag("/div", &[]);
        }

        // 引用计数
        let ref_count = ial_attr(node, "refcount");
        if !ref_count.is_empty() {
            self.tag_class("div", "protyle-attr--refcount popover__block");
            self.write_str(&html::escape_html_str(&ref_count));
            self.tag("/div", &[]);
        }

        self.write_str(&ZWSP.to_string());
        self.tag("/div", &[]);
    }


    /// 对应 renderTextMarkAttrs（protyle_renderer.go:2082-2143）。
    fn text_mark_attrs(&self, node: &Value, ancestors: &[&Value]) -> Vec<(String, String)> {
        let mark_type = node
            .get("TextMarkType")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        let mut attrs: Vec<(String, String)> = vec![("data-type".to_string(), mark_type.clone())];
        if let Some(occlusion) = node
            .get("TextMarkFlashcardOcclusionID")
            .and_then(Value::as_str)
            .filter(|value| !value.is_empty())
        {
            attrs.push(("data-occlusion-id".to_string(), occlusion.to_string()));
        }

        let in_cell = super::render_base::parent_is(ancestors, "NodeTableCell");
        for typ in mark_type.split(' ') {
            match typ {
                "block-ref" => {
                    attrs.push((
                        "data-subtype".to_string(),
                        node.get("TextMarkBlockRefSubtype")
                            .and_then(Value::as_str)
                            .unwrap_or("")
                            .to_string(),
                    ));
                    attrs.push((
                        "data-id".to_string(),
                        node.get("TextMarkBlockRefID")
                            .and_then(Value::as_str)
                            .unwrap_or("")
                            .to_string(),
                    ));
                }
                "a" => {
                    let mut href = node
                        .get("TextMarkAHref")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_string();
                    if self.options.sanitize && href.to_lowercase().starts_with("javascript:") {
                        href = String::new();
                    }
                    href = String::from_utf8_lossy(&super::render_base::link_path(
                        &self.options.link_base,
                        &self.options.link_prefix,
                        href.as_bytes(),
                    ))
                    .into_owned();
                    if in_cell {
                        href = href.replace("\\|", "|");
                    }
                    // 地址里有双引号时粘贴无法解析（siyuan#11385）
                    href = href.replace('"', "&amp;quot;");
                    attrs.push(("data-href".to_string(), href));

                    let title = node
                        .get("TextMarkATitle")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_string();
                    if !title.is_empty() {
                        let mut title = title.replace('"', "&amp;quot;");
                        if in_cell {
                            title = title.replace("\\|", "|");
                        }
                        attrs.push(("data-title".to_string(), title));
                    }
                }
                "inline-math" => {
                    attrs.push(("data-subtype".to_string(), "math".to_string()));
                    let mut content = node
                        .get("TextMarkInlineMathContent")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_string();
                    if in_cell {
                        // 表格里公式带竖线的问题（siyuan#9227）
                        content = content.replace('|', "&#124;").replace('\n', "<br/>");
                    }
                    content = content.replace(IAL_VAL_ESC_NEWLINE, "\n");
                    content = content.replace('"', "&amp;quot;");
                    attrs.push(("data-content".to_string(), content));
                    attrs.push(("contenteditable".to_string(), "false".to_string()));
                    attrs.push(("class".to_string(), "render-node".to_string()));
                }
                "file-annotation-ref" => {
                    attrs.push((
                        "data-id".to_string(),
                        html::escape_html_str(
                            node.get("TextMarkFileAnnotationRefID")
                                .and_then(Value::as_str)
                                .unwrap_or(""),
                        ),
                    ));
                }
                "inline-memo" => {
                    let content = node
                        .get("TextMarkInlineMemoContent")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .replace(IAL_VAL_ESC_NEWLINE, "\n");
                    attrs.push(("data-inline-memo-content".to_string(), content));
                }
                _ => {}
            }
        }
        attrs
    }

    /// 对应 renderTextMark（protyle_renderer.go:257-332）。
    fn render_text_mark(
        &mut self,
        node: &Value,
        ancestors: &[&Value],
        previous: Option<&Value>,
        next: Option<&Value>,
    ) {
        let mark_type = node
            .get("TextMarkType")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();

        // 相邻标签之间补空格，免得视觉上连在一起（siyuan#18191）
        let has_tag = contains_mark_type(&mark_type, &["tag"]);
        if has_tag {
            if let Some(previous) = previous {
                let prev_is_tag = previous.get("Type").and_then(Value::as_str) == Some("NodeTextMark")
                    && previous
                        .get("TextMarkType")
                        .and_then(Value::as_str)
                        .map(|value| value == "tag")
                        .unwrap_or(false);
                if prev_is_tag {
                    self.write_str(" ");
                }
            }
        }
        if contains_mark_type(&mark_type, &["code", "kbd", "tag"]) {
            self.ensure_inline_boundary_zwsp();
        }

        let mut attrs = self.text_mark_attrs(node, ancestors);
        for (key, value) in properties_attrs(node) {
            attrs.push((key, value));
        }
        // 行内代码里的拼写检查要关掉（siyuan#9672）
        if mark_type == "code" && self.options.spellcheck {
            attrs.push(("spellcheck".to_string(), "false".to_string()));
        }
        self.tag("span", &attrs);

        if contains_mark_type(&mark_type, &["code", "kbd", "tag"]) {
            self.write_str(&WORD_JOINER.to_string());
        }

        let mut content = node
            .get("TextMarkTextContent")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        if super::render_base::parent_is(ancestors, "NodeTableCell") {
            if mark_type == "code" {
                content = content.replace('|', "&#124;");
            } else {
                content = content.replace("\\|", "|");
            }
            content = content.replace('\n', "<br />");
        }
        self.write_str(&content);
        self.write_str("</span>");

        if contains_mark_type(&mark_type, &["code", "kbd", "tag"]) {
            let next_text = next.map(super::render_base::node_text).unwrap_or_default();
            if next_text.is_empty() || !next_text.starts_with(ZWSP) {
                self.write_str(&ZWSP.to_string());
            }
        }
    }

    /// 可编辑行级元素左侧要有零宽空格做插入符边界（protyle_renderer.go:2075-2080）。
    fn ensure_inline_boundary_zwsp(&mut self) {
        if !self.writer.out.ends_with(ZWSP) {
            self.write_str(&ZWSP.to_string());
        }
    }

    // ---------- 分派 ----------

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
            "NodeParagraph" => {
                let attrs = self.block_node_attrs(node, ancestors, "p");
                self.tag("div", &attrs);
                let mut attrs: Vec<(String, String)> = Vec::new();
                self.contenteditable(node, &mut attrs);
                self.spellcheck(&mut attrs);
                self.tag("div", &attrs);
                Status::Continue
            }
            "NodeHeading" => {
                let level = node
                    .get("HeadingLevel")
                    .and_then(Value::as_u64)
                    .unwrap_or(1)
                    .clamp(1, 6);
                let mut attrs: Vec<(String, String)> = Vec::new();
                attrs.push(("data-subtype".to_string(), format!("h{level}")));
                attrs.extend(self.block_node_attrs(node, ancestors, &format!("h{level}")));
                self.tag("div", &attrs);
                let mut inner: Vec<(String, String)> = Vec::new();
                self.contenteditable(node, &mut inner);
                self.spellcheck(&mut inner);
                self.tag("div", &inner);
                Status::Continue
            }
            "NodeText" => {
                let tokens = data_bytes(node);
                self.write(&html::escape_html(&tokens));
                Status::Continue
            }
            "NodeBlockquote" => {
                let attrs = self.block_node_attrs(node, ancestors, "bq");
                self.tag("div", &attrs);
                Status::Continue
            }
            "NodeBlockquoteMarker" => Status::Continue,
            "NodeList" | "NodeMindmap" => {
                let typ = node
                    .get("ListData")
                    .and_then(|data| data.get("Typ"))
                    .and_then(Value::as_u64)
                    .unwrap_or(0);
                let mut attrs: Vec<(String, String)> = Vec::new();
                attrs.push((
                    "data-subtype".to_string(),
                    match typ {
                        1 => "o".to_string(),
                        3 => "t".to_string(),
                        _ => "u".to_string(),
                    },
                ));
                let class = if node_type == "NodeMindmap" {
                    "mindmap"
                } else {
                    "list"
                };
                attrs.extend(self.block_node_attrs(node, ancestors, class));
                self.tag("div", &attrs);
                Status::Continue
            }
            "NodeListItem" | "NodeMindmapItem" => {
                let typ = node
                    .get("ListData")
                    .and_then(|data| data.get("Typ"))
                    .and_then(Value::as_u64)
                    .unwrap_or(0);
                let num = node
                    .get("ListData")
                    .and_then(|data| data.get("Num"))
                    .and_then(Value::as_i64)
                    .unwrap_or(0);
                let mut class = if node_type == "NodeMindmapItem" {
                    "mindmap-item".to_string()
                } else {
                    "li".to_string()
                };

                let mut attrs: Vec<(String, String)> = Vec::new();
                match typ {
                    1 => {
                        attrs.push(("data-marker".to_string(), format!("{num}.")));
                        attrs.push(("data-subtype".to_string(), "o".to_string()));
                    }
                    3 => {
                        attrs.push(("data-marker".to_string(), "*".to_string()));
                        attrs.push(("data-subtype".to_string(), "t".to_string()));
                        if let Some(first) = node
                            .get("Children")
                            .and_then(Value::as_array)
                            .and_then(|children| children.first())
                        {
                            if first.get("Type").and_then(Value::as_str)
                                == Some("NodeTaskListItemMarker")
                                && task_marker_checked(first)
                            {
                                class.push_str(" protyle-task--done");
                            }
                        }
                    }
                    _ => {
                        attrs.push(("data-marker".to_string(), "*".to_string()));
                        attrs.push(("data-subtype".to_string(), "u".to_string()));
                    }
                }
                attrs.extend(self.block_node_attrs(node, ancestors, &class));
                self.tag("div", &attrs);

                let draggable = if self.options.protyle_contenteditable {
                    "true"
                } else {
                    "false"
                };
                match typ {
                    0 => {
                        let attrs = vec![
                            ("class".to_string(), "protyle-action".to_string()),
                            ("draggable".to_string(), draggable.to_string()),
                        ];
                        self.tag("div", &attrs);
                        self.write_str("<svg><use xlink:href=\"#iconDot\"></use></svg>");
                        self.tag("/div", &[]);
                    }
                    1 => {
                        let attrs = vec![
                            (
                                "class".to_string(),
                                "protyle-action protyle-action--order".to_string(),
                            ),
                            ("contenteditable".to_string(), "false".to_string()),
                            ("draggable".to_string(), draggable.to_string()),
                        ];
                        self.tag("div", &attrs);
                        self.write_str(&format!("{num}."));
                        self.tag("/div", &[]);
                    }
                    _ => {}
                }
                Status::Continue
            }
            "NodeTaskListItemMarker" => {
                let draggable = if self.options.protyle_contenteditable {
                    "true"
                } else {
                    "false"
                };
                let icon = if task_marker_checked(node) {
                    "iconCheck"
                } else {
                    "iconUncheck"
                };
                self.write_str(&format!(
                    "<div class=\"protyle-action protyle-action--task\" draggable=\"{draggable}\"><svg><use xlink:href=\"#{icon}\"></use></svg></div>"
                ));
                Status::Continue
            }
            "NodeTable" => {
                let has_children = node
                    .get("Children")
                    .and_then(Value::as_array)
                    .map(|children| !children.is_empty())
                    .unwrap_or(false);
                if !has_children {
                    return Status::SkipChildren;
                }
                let attrs = self.block_node_attrs(node, ancestors, "table");
                self.tag("div", &attrs);
                self.tag("div", &[("contenteditable".to_string(), "false".to_string())]);
                let mut attrs: Vec<(String, String)> = Vec::new();
                self.contenteditable(node, &mut attrs);
                self.spellcheck(&mut attrs);
                self.tag("table", &attrs);
                let caption = ial_attr(node, "caption");
                if !caption.is_empty() {
                    let caption = super::dom::unescape_entities(&caption);
                    self.write_str(&caption);
                }
                Status::Continue
            }
            "NodeTableHead" => {
                self.tag("colgroup", &[]);
                let colgroup = node
                    .get("ParentColgroup")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let _ = colgroup;
                let group = ancestors
                    .last()
                    .map(|parent| ial_attr(parent, "colgroup"))
                    .unwrap_or_default();
                if group.is_empty() {
                    // 没有 colgroup 属性就按表头单元格的宽度样式逐列写
                    let cells = node
                        .get("Children")
                        .and_then(Value::as_array)
                        .and_then(|children| children.first())
                        .and_then(|row| row.get("Children"))
                        .and_then(Value::as_array)
                        .cloned()
                        .unwrap_or_default();
                    for cell in &cells {
                        if cell.get("Type").and_then(Value::as_str) != Some("NodeTableCell") {
                            continue;
                        }
                        let style = table_cell_width_style(&ial_attr(cell, "style"));
                        if style.is_empty() {
                            self.tag_self_closing("col", &[]);
                        } else {
                            self.tag_self_closing("col", &[("style".to_string(), style)]);
                        }
                    }
                } else {
                    for style in group.split('|') {
                        if style.is_empty() {
                            self.tag_self_closing("col", &[]);
                        } else {
                            self.tag_self_closing("col", &[("style".to_string(), style.to_string())]);
                        }
                    }
                }
                self.tag("/colgroup", &[]);
                self.tag("thead", &[]);
                Status::Continue
            }
            "NodeTableRow" => {
                self.tag("tr", &[]);
                Status::Continue
            }
            "NodeTableCell" => {
                // 表头里的单元格用 th
                let in_head = ancestors
                    .get(ancestors.len().saturating_sub(2))
                    .map(|grand| grand.get("Type").and_then(Value::as_str) == Some("NodeTableHead"))
                    .unwrap_or(false);
                let tag = if in_head { "th" } else { "td" };
                let mut attrs: Vec<(String, String)> = Vec::new();
                for (key, value) in properties_attrs(node) {
                    attrs.push((key, value));
                }
                append_table_cell_align_style(node, &mut attrs);
                self.tag(tag, &attrs);
                Status::Continue
            }
            "NodeCodeBlock" => {
                let language = code_block_language(node);
                let no_highlight = !language.is_empty()
                    && language != "mindmap"
                    && super::render_base::no_highlight(&language);
                if no_highlight {
                    // 不需要高亮的语言：整块塞进 data-content，不再走子节点
                    let mut attrs = self.block_node_attrs(node, ancestors, "render-node");
                    let code = node
                        .get("Children")
                        .and_then(Value::as_array)
                        .and_then(|children| children.get(2))
                        .map(data_bytes)
                        .unwrap_or_default();
                    let escaped = String::from_utf8_lossy(&html::escape_html(&code))
                        .replace(&CARET.to_string(), "")
                        .trim()
                        .to_string();
                    attrs.push(("data-content".to_string(), escaped));
                    attrs.push(("data-subtype".to_string(), language));
                    self.tag("div", &attrs);
                    self.tag("div", &[("spin".to_string(), "1".to_string())]);
                    self.tag("/div", &[]);
                    self.render_ial(node);
                    self.tag("/div", &[]);
                    return Status::SkipChildren;
                }
                let attrs = self.block_node_attrs(node, ancestors, "code-block");
                self.tag("div", &attrs);
                Status::Continue
            }
            "NodeCodeBlockCode" => {
                self.tag_class("div", "protyle-action");
                let code = data_bytes(node);
                let code_empty = code.len() < 1 || code == CARET.to_string().as_bytes();
                let language = code_block_language_of(previous);
                let attrs = vec![
                    (
                        "class".to_string(),
                        "protyle-action--first protyle-action__language".to_string(),
                    ),
                    ("contenteditable".to_string(), "false".to_string()),
                ];
                self.tag("span", &attrs);
                self.write_str(&language);
                self.tag("/span", &[]);
                self.write_str("<span class=\"fn__flex-1\"></span>");
                let attrs = vec![
                    (
                        "class".to_string(),
                        "ariaLabel protyle-icon protyle-icon--first protyle-action__copy".to_string(),
                    ),
                    ("data-position".to_string(), "4north".to_string()),
                ];
                self.tag("span", &attrs);
                self.write_str("<svg><use xlink:href=\"#iconCopy\"></use></svg>");
                self.tag("/span", &[]);
                self.write_str("<span class=\"ariaLabel protyle-icon protyle-icon--last protyle-action__menu\" data-position=\"4north\"><svg><use xlink:href=\"#iconMore\"></use></svg></span>");
                self.tag("/div", &[]);

                self.tag_class("div", "hljs");
                self.tag("div", &[]);
                self.tag("/div", &[]);
                let mut attrs: Vec<(String, String)> = Vec::new();
                self.contenteditable(node, &mut attrs);
                attrs.push(("style".to_string(), "flex: 1".to_string()));
                attrs.push(("spellcheck".to_string(), "false".to_string()));
                self.tag("div", &attrs);
                if !code_empty {
                    let mut tokens = String::from_utf8_lossy(&html::escape_html(&code)).into_owned();
                    // 代码块搜索定位（siyuan#5520）
                    tokens = tokens.replace("__@mark__", "<span data-type=\"search-mark\">");
                    tokens = tokens.replace("__mark@__", "</span>");
                    self.write_str(&tokens);
                }
                self.tag("/div", &[]);
                self.tag("/div", &[]);
                Status::SkipChildren
            }
            "NodeEmojiImg" | "NodeEmojiUnicode" => {
                self.write(&data_bytes(node));
                Status::SkipChildren
            }
            // 表情本身不出标签，内容在孩子里（Img 是整段 img 标签，Unicode 是字符）
            "NodeEmoji" | "NodeEmojiAlias" => Status::Continue,
            "NodeHTMLBlock" | "NodeInlineHTML" => {
                // Protyle 里没有行级 HTML，一律按 HTML 块渲染
                let tokens = data_bytes(node);
                if node_type == "NodeInlineHTML"
                    && (tokens == b"<br />" && super::render_base::parent_is(ancestors, "NodeTableCell"))
                {
                    self.write(&tokens);
                    return Status::Continue;
                }
                if node_type == "NodeInlineHTML" && (tokens == b"<u>" || tokens == b"</u>") {
                    self.write(&tokens);
                    return Status::Continue;
                }

                let content = String::from_utf8_lossy(&tokens)
                    .replace(&CARET.to_string(), "");
                let mut attrs = self.block_node_attrs(node, ancestors, "render-node");
                // 行级 HTML 在 Protyle 里按 HTML 块渲染，data-type 也要跟着改（Go 直接改了 node.Type）
                for attr in attrs.iter_mut() {
                    if attr.0 == "data-type" {
                        attr.1 = "NodeHTMLBlock".to_string();
                    }
                }
                attrs.push(("data-subtype".to_string(), "block".to_string()));
                self.tag("div", &attrs);
                self.write_str("<div class=\"protyle-icons\">");
                self.write_str("<span class=\"ariaLabel protyle-icon protyle-icon--first protyle-action__edit\" data-position=\"4north\"><svg><use xlink:href=\"#iconEdit\"></use></svg></span><span class=\"ariaLabel protyle-icon protyle-action__menu protyle-icon--last\" data-position=\"4north\"><svg><use xlink:href=\"#iconMore\"></use></svg></span>");
                self.write_str("</div><div>");
                let attrs = vec![(
                    "data-content".to_string(),
                    String::from_utf8_lossy(&html::escape_html(content.as_bytes())).into_owned(),
                )];
                self.tag("protyle-html", &attrs);
                self.tag("/protyle-html", &[]);
                self.write_str(&format!("<span style=\"position: absolute\">{ZWSP}</span>"));
                self.write_str("</div>");
                self.render_ial(node);
                self.tag("/div", &[]);
                Status::SkipChildren
            }
            "NodeThematicBreak" => {
                let attrs = self.block_node_attrs(node, ancestors, "hr");
                self.tag("div", &attrs);
                self.tag("div", &[]);
                Status::Continue
            }
            "NodeTextMark" => {
                self.render_text_mark(node, ancestors, previous, next);
                Status::SkipChildren
            }
            // 段落和标题里的换行写成真的换行，其余地方是 br 标签
            "NodeHardBreak" | "NodeBr" => {
                if super::render_base::parent_is(ancestors, "NodeParagraph")
                    || super::render_base::parent_is(ancestors, "NodeHeading")
                {
                    self.write_str("\n");
                } else {
                    self.write_str("<br />");
                }
                Status::Continue
            }
            "NodeSoftBreak" => {
                self.write_str("\n");
                Status::Continue
            }
            _ => Status::Continue,
        }
    }

    fn exit(&mut self, node: &Value, ancestors: &[&Value]) -> Status {
        let _ = ancestors;
        let Some(node_type) = node.get("Type").and_then(Value::as_str) else {
            return Status::Continue;
        };
        match node_type {
            // 段落和标题：先关 contenteditable 那层，再写属性面板，最后关外层
            "NodeParagraph" | "NodeHeading" => {
                self.tag("/div", &[]);
                self.render_ial(node);
                self.tag("/div", &[]);
                Status::Continue
            }
            "NodeBlockquote" | "NodeList" | "NodeMindmap" | "NodeListItem" | "NodeMindmapItem"
            | "NodeCodeBlock" => {
                self.render_ial(node);
                self.tag("/div", &[]);
                Status::Continue
            }
            "NodeThematicBreak" => {
                self.tag("/div", &[]);
                self.tag("/div", &[]);
                Status::Continue
            }
            "NodeTable" => {
                let has_head_next = node
                    .get("Children")
                    .and_then(Value::as_array)
                    .map(|children| children.len() > 1)
                    .unwrap_or(false);
                if has_head_next {
                    self.tag("/tbody", &[]);
                }
                self.tag("/table", &[]);
                self.write_str("<div class=\"protyle-action__table\"><div class=\"table__resize\"></div><div class=\"table__select\"></div></div>");
                self.tag("/div", &[]);
                self.render_ial(node);
                self.tag("/div", &[]);
                Status::Continue
            }
            "NodeTableHead" => {
                self.tag("/thead", &[]);
                // 表头后面还有行就开 tbody
                let has_next = false;
                if has_next {
                    self.tag("tbody", &[]);
                }
                Status::Continue
            }
            "NodeTableRow" => {
                self.tag("/tr", &[]);
                Status::Continue
            }
            "NodeTableCell" => {
                let in_head = ancestors
                    .get(ancestors.len().saturating_sub(2))
                    .map(|grand| grand.get("Type").and_then(Value::as_str) == Some("NodeTableHead"))
                    .unwrap_or(false);
                let tag = if in_head { "th" } else { "td" };
                self.tag(&format!("/{tag}"), &[]);
                Status::Continue
            }

            _ => Status::Continue,
        }
    }
}



/// 任务列表标记是不是勾上的。
///
/// 注意 rebec 的 AST 里 marker 的 Data 是带方括号的（"[x]" / "[ ]"），
/// 勾选状态另外放在 TaskListItemChecked 上。
fn task_marker_checked(node: &Value) -> bool {
    node.get("TaskListItemChecked")
        .and_then(Value::as_bool)
        .unwrap_or(false)
}

/// 自闭合标签（col 这种）。
impl<'a> ProtyleRenderer<'a> {
    fn tag_self_closing(&mut self, name: &str, attrs: &[(String, String)]) {
        let mut text = String::with_capacity(name.len() + 8);
        text.push('<');
        text.push_str(name);
        for (key, value) in attrs {
            text.push(' ');
            text.push_str(key);
            text.push_str("=\"");
            text.push_str(value);
            text.push('"');
        }
        text.push_str(" />");
        self.write_str(&text);
    }
}

/// 只保留宽度相关的样式声明（对应 tableCellWidthStyle）。
fn table_cell_width_style(style: &str) -> String {
    let mut out = String::new();
    for declaration in style.split(';') {
        let declaration = declaration.trim();
        let Some((property, _)) = declaration.split_once(':') else {
            continue;
        };
        let property = property.trim();
        if property == "width" || property.ends_with("-width") {
            out.push_str(declaration);
            out.push(';');
        }
    }
    out
}

/// 对应 appendTableCellAlignStyle：单元格对齐写成 style。
fn append_table_cell_align_style(node: &Value, attrs: &mut Vec<(String, String)>) {
    let align = match node.get("TableCellAlign").and_then(Value::as_u64) {
        Some(1) => "left",
        Some(2) => "center",
        Some(3) => "right",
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
        let style = attr.1.trim();
        let mut merged = style.to_string();
        if !merged.is_empty() && !merged.ends_with(';') {
            merged.push(';');
        }
        if !merged.is_empty() {
            merged.push(' ');
        }
        merged.push_str(&format!("text-align: {align};"));
        attr.1 = merged;
        return;
    }
    attrs.push((
        "style".to_string(),
        format!("text-align: {align};"),
    ));
}

/// 取代码块的语言（CodeBlockInfo 在 JSON 里是 base64）。
fn code_block_language(node: &Value) -> String {
    code_block_language_of(node.get("Children").and_then(Value::as_array).and_then(|children| children.get(1)))
}

/// 从 InfoMarker 节点取语言，只取第一个词。
fn code_block_language_of(info: Option<&Value>) -> String {
    let Some(info) = info else {
        return String::new();
    };
    let raw = info
        .get("CodeBlockInfo")
        .and_then(Value::as_str)
        .map(super::render_base::base64_decode)
        .unwrap_or_default();
    let text = String::from_utf8_lossy(&raw).replace(&CARET.to_string(), "");
    text.split(' ').next().unwrap_or("").to_string()
}

/// TextMarkType 是空格分隔的类型串，判断里面有没有其中任意一个。
fn contains_mark_type(mark_type: &str, targets: &[&str]) -> bool {
    mark_type.split(' ').any(|typ| targets.contains(&typ))
}

/// 取某个 IAL 属性（rebec 用 Properties 存）。
fn ial_attr(node: &Value, name: &str) -> String {
    node.get("Properties")
        .and_then(|props| props.get(name))
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string()
}
