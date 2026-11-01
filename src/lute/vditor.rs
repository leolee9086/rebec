//! Vditor 所见即所得 DOM 渲染器，逐函数对照 Lute 的 render/vditor_wysiwyg_renderer.go。
//!
//! 输出的是 Vditor 编辑器内部的 DOM 结构：每个块带 data-block="0"，
//! 行内标记带 data-marker，代码块外面套 div.vditor-wysiwyg__block。
//!
//! 判据是 Vditor 加载的 lute.min.js（Md2VditorDOM）。

use serde_json::Value;

use super::html;
use super::options::RenderOptions;
use super::render_base::{
    base64_decode, child_tokens, child_tokens_opt, collect_footnotes_defs, collect_heading_ids,
    collect_link_ref_defs, data_bytes, data_string, deep_child_tokens_opt, find_footnotes_def,
    first_child_tokens, first_link_dest, fold_key, heading_id_tokens, is_task_list_item, link_path,
    list_marker, no_highlight, node_text, previous_text, properties_attrs, replace_all_bytes,
    sub_str, tag_src_path, trim_space, Renderer, Status, Writer,
};

/// 插入符，对应 editor.Caret。
pub(crate) const CARET: char = '\u{2038}';
/// 零宽空格，对应 editor.Zwsp。
pub(crate) const ZWSP: char = '\u{200b}';
/// 前端插入符，对应 editor.FrontEndCaret。
pub(crate) const FRONT_END_CARET: &str = "<wbr>";

/// Vditor 所见即所得渲染器。
pub struct VditorRenderer<'a> {
    options: &'a RenderOptions,
    writer: Writer,
    /// 预计算好的标题 id，按文档顺序。
    heading_ids: Vec<String>,
    /// 当前渲染到第几个标题。
    heading_index: usize,
    /// Vditor 注释（{{comment}}）的嵌套深度，对应 commentStackDepth。
    comment_depth: i32,
    /// 链接引用定义索引：label（解码后）→ (dest, title)。
    link_ref_defs: std::collections::HashMap<String, (String, String)>,
    /// 全量脚注定义（文档顺序、不去重），对应 Tree.indexFootnotesDefs。
    footnote_index: Vec<Value>,
}

impl<'a> Renderer for VditorRenderer<'a> {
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
        VditorRenderer::enter(self, node, ancestors, previous, next)
    }

    fn exit(&mut self, node: &Value, ancestors: &[&Value]) -> Status {
        VditorRenderer::exit(self, node, ancestors)
    }
}

const HEADING_LEVEL: &[u8] = b" 123456";

impl<'a> VditorRenderer<'a> {
    pub fn new(options: &'a RenderOptions) -> Self {
        Self {
            options,
            writer: Writer::new(),
            heading_ids: Vec::new(),
            heading_index: 0,
            comment_depth: 0,
            link_ref_defs: std::collections::HashMap::new(),
            footnote_index: Vec::new(),
        }
    }

    /// 渲染整棵树。
    pub fn render(mut self, tree: &Value) -> String {
        self.heading_ids = collect_heading_ids(tree);
        self.link_ref_defs = collect_link_ref_defs(tree);
        self.footnote_index = collect_footnotes_defs(tree);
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
        if let Some(last) = content.as_bytes().last() {
            self.writer.out.push_str(content);
            self.writer.last_out = *last;
        }
    }

    fn write_byte(&mut self, byte: u8) {
        self.writer.out.push(byte as char);
        self.writer.last_out = byte;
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

    fn enter(
        &mut self,
        node: &Value,
        ancestors: &[&Value],
        previous: Option<&Value>,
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
                if self.writer.disable_tags == 0 {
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
                // 行内代码本身是标记的父节点，所以要看再上一层是不是链接。
                // ancestors 不含当前节点，last() 是父（NodeCodeSpan），len-2 才是祖父。
                let in_link = ancestors
                    .get(ancestors.len().saturating_sub(2))
                    .and_then(|grandparent| grandparent.get("Type"))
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
            // 删除线：标签挂在标记上，data-marker 区分单波浪线和双波浪线
            "NodeStrikethrough" => Status::Continue,
            "NodeStrikethrough1OpenMarker" => {
                self.tag("s", &[("data-marker", "~".to_string())], false);
                Status::Continue
            }
            "NodeStrikethrough2OpenMarker" => {
                self.tag("s", &[("data-marker", "~~".to_string())], false);
                Status::Continue
            }
            "NodeStrikethrough1CloseMarker" | "NodeStrikethrough2CloseMarker" => {
                self.tag("/s", &[], false);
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
                if self.writer.disable_tags == 0 {
                    let tokens = data_bytes(node);
                    // 首尾空白要裁掉（Lute 用 bytes.TrimSpace）
                    let trimmed = &trim_space(&tokens);
                    self.write_str("<div class=\"vditor-wysiwyg__block\" data-type=\"html-block\" data-block=\"0\">");
                    // 第一段：源码视图
                    self.write_str("<pre><code>");
                    let escaped = html::escape_html(trimmed);
                    self.write(&escaped);
                    self.write_str("</code></pre>");
                    // 第二段：预览视图。插入符要删掉，src="…" 要走一遍 LinkPath
                    self.write_str("<pre class=\"vditor-wysiwyg__preview\" data-render=\"2\">");
                    let mut buffer = [0u8; 4];
                    let caret_bytes = CARET.encode_utf8(&mut buffer).as_bytes().to_vec();
                    let preview = replace_all_bytes(trimmed, &caret_bytes, b"");
                    let preview = tag_src_path(
                        &self.options.link_base,
                        &self.options.link_prefix,
                        CARET,
                        &preview,
                    );
                    self.write(&preview);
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
                if self.writer.disable_tags == 0 {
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
                if self.writer.disable_tags == 0 {
                    self.write_str("<div data-block=\"0\" data-type=\"link-ref-defs-block\">");
                }
                Status::Continue
            }
            "NodeLinkRefDef" => {
                // 输出 [label]: dest 换行，然后跳过子节点
                let label = data_string(node);
                let dest = first_link_dest(node);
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
                let preview = trim_space(&tokens);
                // Lute 的判空：去掉首尾空白后长度为 0，或者内容恰好就是一个插入符。
                // 注意长度拿的是 preview、字符串比的却是没 trim 的 tokens，照抄。
                let caret_bytes = CARET.to_string().into_bytes();
                let code_is_empty = preview.is_empty()
                    || (preview.len() == caret_bytes.len() && tokens == caret_bytes);
                if code_is_empty {
                    self.write_str(FRONT_END_CARET);
                    self.write_byte(b'\n');
                } else {
                    let escaped = html::escape_html(&preview);
                    self.write(&escaped);
                }
                Status::Continue
            }
            "NodeYamlFrontMatterCloseMarker" => {
                self.write_str("</code></pre></div>");
                Status::Continue
            }
            // 表格：td/th 用 align 属性，空单元格补一个空格
            "NodeTable" => {
                self.tag("table", &[("data-block", "0".to_string())], false);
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
                // 空单元格补一个空格，否则 Vditor 里点不进去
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
            // 行内数学：源码一段 + 预览一段，整块再包 vditor-wysiwyg__block
            "NodeInlineMath" => {
                let before = match previous {
                    Some(node) => super::render_base::node_text(node),
                    None => String::new(),
                }
                .replace(CARET, "");
                if before.is_empty() {
                    self.write_str(&ZWSP.to_string());
                }
                Status::Continue
            }
            "NodeInlineMathOpenMarker" | "NodeInlineMathCloseMarker" => Status::Continue,
            "NodeInlineMathContent" => {
                let tokens: Vec<u8> = String::from_utf8_lossy(&data_bytes(node))
                    .chars()
                    .filter(|ch| *ch != ZWSP)
                    .collect::<String>()
                    .into_bytes();
                let cachet = CARET.to_string().into_bytes();
                let has_caret = tokens
                    .windows(cachet.len())
                    .any(|window| window == cachet.as_slice());
                let mut code_attrs: Vec<(&str, String)> = vec![("data-type", "math-inline".to_string())];
                if !has_caret {
                    code_attrs.push(("style", "display: none".to_string()));
                }
                self.write_str("<span class=\"vditor-wysiwyg__block\" data-type=\"math-inline\">");
                self.tag("code", &code_attrs, false);
                let escaped = html::escape_html(&tokens);
                self.write_str(&ZWSP.to_string());
                self.write(&escaped);
                self.write_str("</code>");
                self.tag(
                    "span",
                    &[
                        ("class", "vditor-wysiwyg__preview".to_string()),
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
                self.write_str("</span>");
                self.write_str(&ZWSP.to_string());
                Status::Continue
            }
            // 数学块
            "NodeMathBlock" => {
                self.write_str(
                    "<div class=\"vditor-wysiwyg__block\" data-type=\"math-block\" data-block=\"0\">",
                );
                Status::Continue
            }
            "NodeMathBlockOpenMarker" | "NodeMathBlockCloseMarker" => Status::Continue,
            "NodeMathBlockContent" => {
                let tokens = super::render_base::trim_space(&data_bytes(node));
                let caret_bytes = CARET.to_string().into_bytes();
                let has_caret = tokens
                    .windows(caret_bytes.len())
                    .any(|window| window == caret_bytes.as_slice());
                let mut pre_attrs: Vec<(&str, String)> = Vec::new();
                if !has_caret && self.options.vditor_math_block_preview {
                    pre_attrs.push(("style", "display: none".to_string()));
                }
                let is_empty = tokens.is_empty() || tokens == caret_bytes;
                self.tag("pre", &pre_attrs, false);
                self.tag("code", &[("data-type", "math-block".to_string())], false);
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
                            ("class", "vditor-wysiwyg__preview".to_string()),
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
                    let preview = String::from_utf8_lossy(&data_bytes(node)).replace(CARET, "");
                    let escaped_preview = html::escape_html(preview.as_bytes());
                    self.write(&escaped_preview);
                    self.write_str("</div></pre>");
                }
                Status::Continue
            }
            // emoji：别名和容器节点本身不写，图片型和 Unicode 型各写自己的 tokens
            "NodeEmoji" | "NodeEmojiAlias" => Status::Continue,
            "NodeEmojiImg" | "NodeEmojiUnicode" => {
                let tokens = data_bytes(node);
                self.write(&tokens);
                Status::Continue
            }
            // 脚注：定义块用 div + ol 包，定义逐条成 li，引用处写 sup
            "NodeFootnotesDefBlock" => {
                self.write_str("<div data-block=\"0\" data-type=\"footnotes-block\">");
                self.write_str("<ol data-type=\"footnotes-defs-ol\">");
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
            "NodeParagraph" => self.render_paragraph(node, ancestors, false),
            "NodeHeading" => self.render_heading(node, false),
            "NodeBlockquote" => {
                if self.writer.disable_tags == 0 {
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
                if self.writer.disable_tags == 0 {
                    self.write_str("</span>");
                }
                Status::Continue
            }
            "NodeCodeBlock" => self.render_code_block(node, ancestors, false),
            // 数学块的外层 div 在这里收口，对应 renderMathBlock 的 exiting
            "NodeMathBlock" => {
                self.write_str("</div>");
                Status::Continue
            }
            "NodeLinkRefDefBlock" => {
                if self.writer.disable_tags == 0 {
                    self.write_str("</div>");
                }
                Status::Continue
            }
            // 表格收口，thead 后面有数据行时补 tbody
            "NodeTable" => {
                let has_body_rows = node
                    .get("Children")
                    .and_then(Value::as_array)
                    .map(|items| items.len() > 1)
                    .unwrap_or(false);
                if has_body_rows {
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
                let tag = if in_head { "/th" } else { "/td" };
                self.tag(tag, &[], false);
                Status::Continue
            }
            // 脚注定义块的收口
            "NodeFootnotesDefBlock" => {
                self.write_str("</ol></div>");
                Status::Continue
            }
            _ => self.render_default(node),
        }
    }

    /// 对应 renderFootnotesDef：同标签重复定义只渲染第一条，其余的当普通块透传。
    fn render_footnotes_def(&mut self, node: &Value, ancestors: &[&Value]) -> Status {
        let tokens = data_string(node);
        // 父节点是 NodeFootnotesDefBlock，看前一个兄弟是不是同名定义
        let duplicate = ancestors
            .last()
            .and_then(|parent| parent.get("Children"))
            .and_then(Value::as_array)
            .and_then(|items| {
                let position = items.iter().position(|item| std::ptr::eq(item, node))?;
                if position == 0 {
                    return None;
                }
                Some(fold_key(&data_string(&items[position - 1])) == fold_key(&tokens))
            })
            .unwrap_or(false);
        if duplicate {
            return Status::Continue;
        }
        self.write_str(&format!(
            "<li data-type=\"footnotes-li\" data-marker=\"{tokens}\">"
        ));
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
        self.write_str("</li>");
        Status::SkipChildren
    }

    /// 对应 renderFootnotesRef：序号取定义在全文里的位置（1 基）。
    fn render_footnotes_ref(&mut self, node: &Value, previous: Option<&Value>) -> Status {
        let before = previous_text(previous).replace(CARET, "");
        if before.is_empty() {
            let mut buffer = [0u8; 4];
            self.write_str(ZWSP.encode_utf8(&mut buffer));
        }
        let tokens = data_bytes(node);
        let Some((index, def)) = find_footnotes_def(&self.footnote_index, &tokens, true) else {
            return Status::Continue;
        };
        let index_str = index.to_string();
        // aria-label 是定义正文的前 24 个字符（先转义再截）
        let label = sub_str(&html::escape_html_str(&node_text(def)), 24);
        let ref_label = node
            .get("FootnotesRefLabel")
            .and_then(Value::as_str)
            .map(base64_decode)
            .map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
            .unwrap_or_default();
        self.tag(
            "sup",
            &[
                ("data-type", "footnotes-ref".to_string()),
                ("data-footnotes-label", ref_label),
                (
                    "class",
                    "vditor-tooltipped vditor-tooltipped__s".to_string(),
                ),
                ("aria-label", label),
            ],
            false,
        );
        self.write_str(&index_str);
        self.write_str("</sup>");
        let mut buffer = [0u8; 4];
        self.write_str(ZWSP.encode_utf8(&mut buffer));
        Status::Continue
    }

    // ---------- 各节点 ----------

    /// 对应 renderDefault：没登记渲染函数的节点把这句话原样写进输出，进、出各一次。
    fn render_default(&mut self, node: &Value) -> Status {
        let node_type = node.get("Type").and_then(Value::as_str).unwrap_or("");
        if super::registered::is_registered(super::registered::WYSIWYG, node_type) {
            return Status::Continue;
        }
        let tokens = data_bytes(node);
        self.write_str(&super::registered::not_found(node_type, &tokens));
        Status::Continue
    }

    fn render_paragraph(&mut self, node: &Value, ancestors: &[&Value], entering: bool) -> Status {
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
            // data-block 在前，块级 IAL 的属性跟在后面
            let mut attrs: Vec<(String, String)> =
                vec![("data-block".to_string(), "0".to_string())];
            attrs.extend(properties_attrs(node));
            self.tag_owned("p", &attrs, false);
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
            let custom = heading_id_tokens(node);
            // Lute 这里用的是标题 ID 的原始文本（带 #），只有它为空时才回退到规范化 ID。
            // 所以 `### foo {#bar}` 会得到 id="wysiwyg-#bar"，看着奇怪但就是这个行为。
            let id = if custom.is_empty() {
                self.heading_ids
                    .get(self.heading_index)
                    .cloned()
                    .unwrap_or_default()
            } else {
                custom.clone()
            };
            self.heading_index += 1;
            let mut text = format!("<h{tag} data-block=\"0\"");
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
            if self.writer.disable_tags == 0 {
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
            self.writer.disable_tags += 1;
            return Status::Continue;
        }
        self.writer.disable_tags -= 1;
        if self.writer.disable_tags == 0 {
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
        // Lute 先把 CodeBlockInfo 里的插入符删掉再取语言，
        // 所以 ```‸ 这种情况语言是空的，而且 caretInInfo 会抑制 display:none。
        let mut caret_bytes_buffer = [0u8; 4];
        let caret_bytes = CARET.encode_utf8(&mut caret_bytes_buffer).as_bytes().to_vec();
        let caret_in_info = info.contains(CARET);
        let info = if caret_in_info {
            String::from_utf8_lossy(&replace_all_bytes(info.as_bytes(), &caret_bytes, b""))
                .into_owned()
        } else {
            info
        };
        let language = info.split(' ').next().unwrap_or("").to_string();
        let tokens = data_bytes(node);
        let mut attrs: Vec<(&str, String)> = Vec::new();
        if !language.is_empty() {
            attrs.push(("class", format!("language-{language}")));
        }
        // 脑图：把列表原文转成 ECharts 树图 JSON 塞进 data-code
        if language == "mindmap" {
            let code = String::from_utf8_lossy(&tokens).into_owned();
            attrs.push(("data-code", super::mindmap::echarts_mindmap(&code)));
        }
        let code_len = tokens.len();
        let code_is_empty = code_len < 1 || tokens == CARET.to_string().into_bytes();

        // 第一个 pre：源码视图。Lute 的条件是「代码里没有插入符」，
        // 不是「代码非空」——空代码块配 <wbr> 时反而不隐藏。
        let has_caret = String::from_utf8_lossy(&tokens).contains(CARET);
        let mut pre_attrs: Vec<(&str, String)> =
            vec![("class", "vditor-wysiwyg__pre".to_string())];
        if !has_caret && !caret_in_info && self.options.vditor_code_block_preview {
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
            // 预览段要把插入符删掉，源码段保留
            let mut buffer = [0u8; 4];
            let caret_bytes = CARET.encode_utf8(&mut buffer).as_bytes().to_vec();
            let preview = replace_all_bytes(&tokens, &caret_bytes, b"");
            let escaped = html::escape_html(&preview);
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



