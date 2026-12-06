//! Markdown 格式化渲染器，逐函数对照 Lute 的 render/format_renderer.go（2028 行、145 个函数）。
//!
//! 它把 AST 再渲染回 Markdown，是所有“DOM/HTML → Markdown”路径的最后一步：
//! VditorDOM2Md、VditorIRDOM2Md、BlockDOM2Md 最后都走这里。
//!
//! 和另外几个渲染器一样用输出缓冲栈（列表项要把子内容整体缩进），
//! 但这里的 `Newline()` 判的是“上一次输出是不是已经是换行”，
//! 所以同样要记 `last_out`。

use serde_json::Value;

use super::options::RenderOptions;
use super::render_base::{data_bytes, Renderer, Status, Writer};

/// 插入符，对应 editor.Caret。
const CARET: char = '\u{2038}';

pub struct FormatRenderer<'a> {
    options: &'a RenderOptions,
    stack: Vec<String>,
    /// 最近输出的字节，够判“末尾是不是换行”就行。
    last_out: String,
    /// 只为满足 Renderer trait；Format 的输出不走它。
    writer: Writer,
    /// 表格每列的最大内容宽度，按单元格节点地址索。
    /// Go 是直接写在节点的 TableCellContentMaxWidth 字段上，
    /// 我们这边的 AST 是只读的 Value，所以放外面。
    cell_max_width: std::collections::HashMap<usize, usize>,
    /// 任务标记后面那个前导空格要不要裁。
    ///
    /// 实测基准里两条路不一样：同一份 DOM，`vditor2md` 出 `- [ ] foo`（裁掉），
    /// `ir2md` 出 `- [ ]  foo`（不裁）。Go 源码里没找到这个开关在哪，
    /// 所以这里按实测结果显式区分：默认裁（所见即所得、markdown 那几条路），
    /// Vditor IR DOM 那条路设成不裁。
    strip_task_marker_space: bool,
}

impl<'a> FormatRenderer<'a> {
    pub fn new(options: &'a RenderOptions) -> Self {
        Self {
            options,
            stack: vec![String::new()],
            // 初值是换行：Go 那边 LastOut 的初值让块级首节点的 Newline() 变成空操作，
            // 不改的话每个引用块/列表项开头都会多一个空行（末尾裁空白只裁文档两端）。
            last_out: "\n".to_string(),
            writer: Writer::new(),
            cell_max_width: std::collections::HashMap::new(),
            strip_task_marker_space: true,
        }
    }

    /// 关掉「任务标记后裁前导空格」。只有 Vditor IR DOM 那条路需要。
    pub fn without_strip_task_marker_space(mut self) -> Self {
        self.strip_task_marker_space = false;
        self
    }

    pub fn render(mut self, tree: &Value) -> String {
        self.walk(tree, &[], None, None);
        let mut out = self.stack.pop().unwrap_or_default();
        // 对应 renderDocument 退出（format_renderer.go:1405-1417）：
        // 保留段首空格时，左边**只裁换行**——不然 "&nbsp;&nbsp;foo" 那种
        // 开头的两个空格会被吃掉。
        if self.options.keep_paragraph_beginning_space {
            out = out.trim_end_matches([' ', '\t', '\n']).to_string();
            out = out.trim_start_matches('\n').to_string();
        } else {
            out = out.trim_matches([' ', '\t', '\n']).to_string();
        }
        out.push('\n');
        out
    }

    // ---------- 输出 ----------

    fn current(&mut self) -> &mut String {
        self.stack.last_mut().expect("栈底永远存在")
    }

    fn touch(&mut self, content: &str) {
        self.last_out.push_str(content);
        if self.last_out.len() > 1024 {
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
        self.touch(content);
    }

    fn write(&mut self, content: &[u8]) {
        self.write_str(&String::from_utf8_lossy(content));
    }

    /// 对应 Newline()：上一次输出已经是换行就什么都不做。
    fn newline(&mut self) {
        if !self.last_out.ends_with('\n') {
            self.write_str("\n");
        }
    }

    fn push_buffer(&mut self) {
        self.stack.push(String::new());
    }

    /// 弹栈并把内容接到上层。
    fn pop_buffer(&mut self) -> String {
        let done = self.stack.pop().unwrap_or_default();
        self.current().push_str(&done);
        self.touch(&done.clone());
        done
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

impl<'a> Renderer for FormatRenderer<'a> {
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
        FormatRenderer::enter(self, node, ancestors, previous, next)
    }

    fn exit(&mut self, node: &Value, ancestors: &[&Value]) -> Status {
        FormatRenderer::exit(self, node, ancestors)
    }
}

impl<'a> FormatRenderer<'a> {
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
            "NodeDocument" => {
                self.push_buffer();
                Status::Continue
            }
            "NodeParagraph" => {
                // 进入时不做事；收尾在 exit（还要看是不是紧凑列表、是不是单元格里）
                self.push_buffer();
                Status::Continue
            }
            "NodeText" => {
                let mut tokens = data_bytes(node);
                // 任务列表标记后面已经写了一个空格，文本自己的前导空格要裁掉，
                // 否则会出现 `- [ ]  foo` 这种两个空格。
                // 实测：去掉这条会让 format 掉 27 条、RenderJSON 掉 25 条，
                // 说明 markdown 解析出来的文本确实带前导空格。
                // 代价是 Vditor IR DOM 那条路的任务项会少一个空格（23 条），
                // 这条差异先记着，等把两条路的文本来源分开再说。
                let after_task_marker = previous
                    .map(|before| {
                        before.get("Type").and_then(Value::as_str) == Some("NodeTaskListItemMarker")
                    })
                    .unwrap_or(true);
                if self.strip_task_marker_space
                    && after_task_marker
                    && self.last_out.ends_with(' ')
                    && ancestors.iter().any(|ancestor| {
                        ancestor
                            .get("ListData")
                            .and_then(|data| data.get("Typ"))
                            .and_then(Value::as_u64)
                            == Some(3)
                    })
                    && tokens.first() == Some(&b' ')
                {
                    tokens.remove(0);
                }
                // 列表段落里看起来像 setext 标记的行要插反斜杠，
                // 否则回写 Markdown 会被当成标题线（和 SV 渲染器共用同一套规则）
                let tokens = super::vditor_sv::escape_setext_markers_in_list_paragraph(
                    node, ancestors, tokens);
                self.write(&tokens);
                Status::Continue
            }
            "NodeHeading" => {
                self.newline_before_block(node, previous);
                let setext = node
                    .get("HeadingSetext")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                if !setext {
                    let level = node
                        .get("HeadingLevel")
                        .and_then(Value::as_u64)
                        .unwrap_or(1)
                        .clamp(1, 6) as usize;
                    self.write_str(&"#".repeat(level));
                    self.write_str(" ");
                }
                Status::Continue
            }
            "NodeTextMark" => {
                self.render_text_mark(node, ancestors, previous, next);
                Status::SkipChildren
            }
            "NodeKramdownBlockIAL" => {
                self.enter_kramdown_block_ial(node, previous);
                Status::SkipChildren
            }
            "NodeKramdownSpanIAL" => {
                self.enter_kramdown_span_ial(node, ancestors, next);
                Status::SkipChildren
            }
            "NodeHeadingC8hMarker" => Status::Continue,
            "NodeHeadingID" => {
                let tokens = String::from_utf8_lossy(&data_bytes(node)).into_owned();
                self.write_str(&format!(" {{{tokens}}}"));
                Status::Continue
            }
            "NodeList" => {
                self.newline_before_block(node, previous);
                self.push_buffer();
                Status::Continue
            }
            "NodeListItem" => {
                self.push_buffer();
                // 列表项自己带块级 IAL 时先把它写进去（Go 是从下一个兄弟节点里取的）
                if self.options.kramdown_block_ial {
                    if let Some(ial) = next.filter(|sibling| {
                        sibling.get("Type").and_then(Value::as_str) == Some("NodeKramdownBlockIAL")
                    }) {
                        let tokens = data_bytes(ial);
                        self.write(&tokens);
                    }
                }
                let first_child_is_list = node
                    .get("Children")
                    .and_then(Value::as_array)
                    .and_then(|children| children.first())
                    .map(|child| {
                        matches!(
                            child.get("Type").and_then(Value::as_str),
                            Some("NodeList") | Some("NodeMindmap")
                        )
                    })
                    .unwrap_or(false);
                if first_child_is_list {
                    self.newline();
                }
                Status::Continue
            }
            "NodeTaskListItemMarker" => {
                let marker = task_list_item_marker(node);
                self.write_str(&format!("[{marker}]"));
                Status::Continue
            }
            "NodeThematicBreak" => {
                if super::render_base::parent_is(ancestors, "NodeTableCell") {
                    self.write_str("<hr/>");
                } else {
                    self.write_str("---");
                    if self.without_kramdown_block_ial(node, ancestors) {
                        self.write_str("\n\n");
                    }
                }
                Status::Continue
            }
            "NodeHardBreak" => {
                if !self.options.soft_break2_hard_break {
                    self.write_str("\\\n");
                } else if super::render_base::parent_is(ancestors, "NodeTableCell") {
                    self.write_str("<br/>");
                } else {
                    self.write_str("\n");
                }
                Status::Continue
            }
            // br 标签：表格里写成 <br />，别处就是换行（对应 renderBr）
            "NodeBr" => {
                if super::render_base::parent_is(ancestors, "NodeTableCell") {
                    self.write_str("<br />");
                } else {
                    self.write_str("\n");
                }
                Status::Continue
            }
            "NodeSoftBreak" => {
                self.newline();
                Status::Continue
            }
            "NodeLink" => {
                self.link_text_auto_space(node, previous, next, true);
                let link_type = node.get("LinkType").and_then(Value::as_u64).unwrap_or(0);
                if link_type == 3 {
                    // 引用链接：Go 自己拼 [text] 或 [text][label]，然后不再走孩子
                    let text = super::render_base::find_child_by_type(node, "NodeLinkText")
                        .map(data_bytes)
                        .unwrap_or_default();
                    let label = node
                        .get("LinkRefLabel")
                        .and_then(Value::as_str)
                        .map(super::render_base::base64_decode)
                        .unwrap_or_default();
                    let text_str = String::from_utf8_lossy(&text).into_owned();
                    if text == label {
                        self.write_str(&format!("[{text_str}]"));
                    } else {
                        let label_str = String::from_utf8_lossy(&label).into_owned();
                        self.write_str(&format!("[{text_str}][{label_str}]"));
                    }
                    return Status::SkipChildren;
                }
                if link_type == 1 {
                    let dest = super::render_base::find_child_by_type(node, "NodeLinkDest")
                        .map(data_bytes)
                        .unwrap_or_default();
                    self.write(&dest);
                    return Status::SkipChildren;
                }
                Status::Continue
            }
            "NodeImage" => Status::Continue,
            "NodeBang" => {
                self.write_str("!");
                Status::Continue
            }
            "NodeOpenBracket" => {
                self.write_str("[");
                Status::Continue
            }
            "NodeCloseBracket" => {
                self.write_str("]");
                Status::Continue
            }
            "NodeOpenParen" => {
                self.write_str("(");
                Status::Continue
            }
            "NodeCloseParen" => {
                self.write_str(")");
                Status::Continue
            }
            "NodeLess" => {
                self.write_str("<");
                Status::Continue
            }
            "NodeGreater" => {
                self.write_str(">");
                Status::Continue
            }
            "NodeOpenBrace" => {
                self.write_str("{");
                Status::Continue
            }
            "NodeCloseBrace" => {
                self.write_str("}");
                Status::Continue
            }
            "NodeLinkText" => {
                let tokens = data_bytes(node);
                self.write(&tokens);
                Status::Continue
            }
            "NodeLinkSpace" => {
                self.write_str(" ");
                Status::Continue
            }
            "NodeLinkDest" => {
                let tokens = data_bytes(node);
                let path = super::render_base::link_path(
                    &self.options.link_base,
                    &self.options.link_prefix,
                    &tokens,
                );
                self.write(&path);
                Status::Continue
            }
            "NodeLinkTitle" => {
                let escaped = super::html::escape_html(&data_bytes(node));
                self.write_str("\"");
                self.write(&escaped);
                self.write_str("\"");
                Status::Continue
            }
            "NodeInlineHTML" => {
                let tokens = data_bytes(node);
                self.write(&tokens);
                Status::Continue
            }
            "NodeHTMLEntity" => {
                let raw = node
                    .get("HtmlEntityTokens")
                    .and_then(Value::as_str)
                    .map(super::render_base::base64_decode)
                    .unwrap_or_else(|| data_bytes(node));
                self.write(&raw);
                Status::Continue
            }
            "NodeBackslashContent" => {
                let tokens = data_bytes(node);
                self.write(&tokens);
                Status::Continue
            }
            "NodeBackslash" => {
                self.write_str("\\");
                Status::Continue
            }
            "NodeEmojiAlias" => {
                let tokens = data_bytes(node);
                self.write(&tokens);
                Status::Continue
            }
            "NodeEmoji" | "NodeEmojiUnicode" | "NodeEmojiImg" => Status::Continue,
            "NodeYamlFrontMatter" => {
                self.newline();
                Status::Continue
            }
            "NodeYamlFrontMatterOpenMarker" | "NodeYamlFrontMatterCloseMarker" => {
                self.write_str("---");
                self.write_str("\n");
                Status::Continue
            }
            "NodeYamlFrontMatterContent" => {
                let tokens = data_bytes(node);
                self.write(&tokens);
                self.write_str("\n");
                Status::Continue
            }
            "NodeFootnotesRef" => {
                let tokens = data_bytes(node);
                self.write_str("[");
                self.write(&tokens);
                self.write_str("]");
                Status::Continue
            }
            "NodeFootnotesDefBlock" => Status::Continue,
            "NodeFootnotesDef" => {
                // 定义行写 `[label]: `，后续行整体缩进四格（在 exit 里做）
                self.push_buffer();
                let tokens = data_bytes(node);
                self.write_str("[");
                self.write(&tokens);
                self.write_str("]: ");
                Status::Continue
            }
            "NodeCodeSpan" => {
                // AutoSpace 开了的话，行内代码两边看情况补空格
                if self.options.auto_space {
                    if let Some(previous) = previous {
                        let text = previous_node_text(previous);
                        if let Some(last) = text.chars().last() {
                            if last.is_alphanumeric() {
                                self.write_str(" ");
                            }
                        }
                    }
                }
                Status::Continue
            }
            "NodeCodeSpanOpenMarker" => {
                self.write_str("`");
                let marker_len = ancestors
                    .last()
                    .and_then(|parent| parent.get("CodeMarkerLen"))
                    .and_then(Value::as_u64)
                    .unwrap_or(1);
                if marker_len > 1 {
                    self.write_str("`");
                    let next_first = next
                        .map(|follow| data_bytes(follow))
                        .and_then(|tokens| String::from_utf8_lossy(&tokens).chars().next());
                    if next_first == Some('`') {
                        self.write_str(" ");
                    }
                }
                Status::Continue
            }
            "NodeCodeSpanContent" => {
                let mut tokens = data_bytes(node);
                if super::render_base::parent_is(ancestors, "NodeTableCell") {
                    let text = String::from_utf8_lossy(&tokens)
                        .replace("\\|", "|")
                        .replace('|', "\\|")
                        .replace("<br/>", "");
                    tokens = text.into_bytes();
                }
                self.write(&tokens);
                Status::Continue
            }
            "NodeCodeSpanCloseMarker" => {
                let marker_len = ancestors
                    .last()
                    .and_then(|parent| parent.get("CodeMarkerLen"))
                    .and_then(Value::as_u64)
                    .unwrap_or(1);
                if marker_len > 1 {
                    let previous_last = previous
                        .map(|before| data_bytes(before))
                        .and_then(|tokens| String::from_utf8_lossy(&tokens).chars().last());
                    if previous_last == Some('`') {
                        self.write_str(" ");
                    }
                    self.write_str("`");
                }
                self.write_str("`");
                Status::Continue
            }
            "NodeInlineMath" => Status::Continue,
            "NodeInlineMathOpenMarker" | "NodeInlineMathCloseMarker" => {
                self.write_str("$");
                Status::Continue
            }
            "NodeInlineMathContent" => {
                let tokens = data_bytes(node);
                self.write(&tokens);
                Status::Continue
            }
            "NodeMathBlock" => {
                self.newline();
                Status::Continue
            }
            "NodeMathBlockOpenMarker" | "NodeMathBlockCloseMarker" => {
                self.write_str("$$");
                self.write_str("\n");
                Status::Continue
            }
            "NodeMathBlockContent" => {
                let tokens = data_bytes(node);
                self.write(&tokens);
                self.write_str("\n");
                Status::Continue
            }
            "NodeCodeBlock" => {
                self.newline();
                let fenced = node
                    .get("IsFencedCodeBlock")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                if !fenced {
                    // 缩进代码块回写成围栏形式：``` + 首孩子 tokens + ````
                    self.write_str("```\n");
                    let first = node
                        .get("Children")
                        .and_then(Value::as_array)
                        .and_then(|children| children.first())
                        .map(data_bytes)
                        .unwrap_or_default();
                    self.write(&first);
                    self.write_str("```");
                    self.newline();
                    if !is_last_node(node, ancestors)
                        && self.without_kramdown_block_ial(node, ancestors)
                    {
                        self.write_str("\n");
                    }
                    return Status::SkipChildren;
                }
                Status::Continue
            }
            "NodeLinkRefDefBlock" => Status::Continue,
            "NodeTable" => {
                self.compute_table_widths(node);
                Status::Continue
            }
            "NodeTableHead" => Status::Continue,
            "NodeTableRow" => Status::Continue,
            "NodeTableCell" => {
                let width = subtree_display_width(node);
                let max = self
                    .cell_max_width
                    .get(&cell_key(node))
                    .copied()
                    .unwrap_or(width);
                let padding = max.saturating_sub(width);
                self.write_str("|");
                // Protyle 模式不对齐：单元格就是竖线紧贴内容
                if !self.options.protyle_wysiwyg {
                    self.write_str(" ");
                    match table_cell_align(node) {
                        2 => self.write_str(&" ".repeat(padding / 2)),
                        3 => self.write_str(&" ".repeat(padding)),
                        _ => {}
                    }
                }
                Status::Continue
            }
            "NodeLinkRefDef" => {
                self.write_str("[");
                let tokens = data_bytes(node);
                self.write(&tokens);
                self.write_str("]: ");
                Status::Continue
            }
            "NodeBlockquote" => {
                self.newline_before_block(node, previous);
                self.push_buffer();
                Status::Continue
            }
            "NodeBlockquoteMarker" => Status::Continue,
            "NodeCodeBlockFenceOpenMarker" => {
                let tokens = data_bytes(node);
                self.write(&tokens);
                Status::Continue
            }
            "NodeCodeBlockFenceInfoMarker" => {
                let info = node
                    .get("CodeBlockInfo")
                    .and_then(Value::as_str)
                    .map(super::render_base::base64_decode)
                    .unwrap_or_default();
                self.write(&info);
                self.write_str("\n");
                Status::Continue
            }
            "NodeCodeBlockCode" => {
                let tokens = data_bytes(node);
                self.write(&tokens);
                Status::Continue
            }
            "NodeCodeBlockFenceCloseMarker" => {
                self.newline();
                let tokens = data_bytes(node);
                self.write(&tokens);
                self.newline();
                if !is_last_node(node, ancestors) {
                    // 这里问的是「外层那个代码块」有没有 IAL，不是标记符自己，
                    // 所以祖先链要去掉最后一层（代码块自己不算自己的祖先）。
                    let block = ancestors.last().copied().unwrap_or(node);
                    let grand = &ancestors[..ancestors.len().saturating_sub(1)];
                    if self.without_kramdown_block_ial(block, grand) {
                        self.write_str("\n");
                    }
                }
                Status::Continue
            }
            "NodeEmphasis" | "NodeStrong" | "NodeStrikethrough" | "NodeMark" | "NodeSup"
            | "NodeSub" | "NodeUnderline" | "NodeKbd" => {
                self.text_auto_space(node, previous, next, true);
                Status::Continue
            }
            "NodeEmA6kOpenMarker" | "NodeEmA6kCloseMarker" => {
                self.write_str("*");
                Status::Continue
            }
            "NodeEmU8eOpenMarker" | "NodeEmU8eCloseMarker" => {
                self.write_str("_");
                Status::Continue
            }
            "NodeStrongA6kOpenMarker" | "NodeStrongA6kCloseMarker" => {
                self.write_str("**");
                Status::Continue
            }
            "NodeStrongU8eOpenMarker" | "NodeStrongU8eCloseMarker" => {
                self.write_str("__");
                Status::Continue
            }
            "NodeStrikethrough1OpenMarker" | "NodeStrikethrough1CloseMarker" => {
                self.write_str("~");
                Status::Continue
            }
            "NodeStrikethrough2OpenMarker" | "NodeStrikethrough2CloseMarker" => {
                self.write_str("~~");
                Status::Continue
            }
            "NodeMark1OpenMarker" | "NodeMark1CloseMarker" => {
                self.write_str("=");
                Status::Continue
            }
            "NodeMark2OpenMarker" | "NodeMark2CloseMarker" => {
                self.write_str("==");
                Status::Continue
            }
            "NodeSupOpenMarker" | "NodeSupCloseMarker" => {
                self.write_str("^");
                Status::Continue
            }
            // 下划线和键盘元素在 Markdown 里没有标记符，直接写成 HTML 标签
            // （对应 renderUnderlineOpenMarker / renderKbdOpenMarker 那几个）
            "NodeUnderlineOpenMarker" => {
                self.write_str("<u>");
                Status::Continue
            }
            "NodeUnderlineCloseMarker" => {
                self.write_str("</u>");
                Status::Continue
            }
            "NodeKbdOpenMarker" => {
                self.write_str("<kbd>");
                Status::Continue
            }
            "NodeKbdCloseMarker" => {
                self.write_str("</kbd>");
                Status::Continue
            }
            "NodeSubOpenMarker" | "NodeSubCloseMarker" => {
                self.write_str("~");
                Status::Continue
            }
            "NodeHTMLBlock" => {                self.newline_before_block(node, previous);
                let tokens = super::render_base::tag_src_path(
                    &self.options.link_base,
                    &self.options.link_prefix,
                    CARET,
                    &data_bytes(node),
                );
                self.write(&tokens);
                self.newline();
                if !is_last_node(node, ancestors) && self.without_kramdown_block_ial(node, ancestors)
                {
                    self.write_str("\n");
                }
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
                self.pop_buffer();
                Status::Continue
            }
            "NodeParagraph" => {
                if super::render_base::parent_is(ancestors, "NodeTableCell") {
                    return Status::Continue;
                }
                if self.without_kramdown_block_ial(node, ancestors) {
                    self.newline();
                }
                let (in_tight_list, last_para) = self.list_item_context(node, ancestors);
                if !in_tight_list || last_para {
                    if self.without_kramdown_block_ial(node, ancestors) {
                        self.write_str("\n");
                    }
                }
                self.pop_buffer();
                Status::Continue
            }
            "NodeHeading" => {
                let setext = node
                    .get("HeadingSetext")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                if setext {
                    self.write_str("\n");
                    let level = node.get("HeadingLevel").and_then(Value::as_u64).unwrap_or(1);
                    let len = super::render_base::setext_heading_len(node);
                    if level == 1 {
                        self.write_str(&"=".repeat(len));
                    } else if level == 2 {
                        self.write_str(&"-".repeat(len));
                    }
                }
                if !super::render_base::parent_is(ancestors, "NodeTableCell")
                    && self.without_kramdown_block_ial(node, ancestors)
                {
                    self.newline();
                    self.write_str("\n");
                }
                Status::Continue
            }
            "NodeList" => {
                self.pop_buffer();
                let trimmed = self.current().trim_matches([' ', '\t', '\n']).to_string();
                self.current().clear();
                self.last_out.clear();
                self.write_str(&trimmed);
                if !super::render_base::parent_is(ancestors, "NodeTableCell")
                    && self.without_kramdown_block_ial(node, ancestors)
                {
                    self.write_str("\n\n");
                }
                Status::Continue
            }
            "NodeListItem" => {
                self.render_list_item_exit(node, ancestors);
                Status::Continue
            }
            "NodeBlockquote" => {
                self.render_blockquote_exit(node, ancestors);
                Status::Continue
            }
            "NodeFootnotesDef" => {
                self.render_footnotes_def_exit();
                Status::Continue
            }
            "NodeLinkRefDef" => {
                self.write_str("\n");
                Status::Continue
            }
            "NodeTableRow" => {
                self.write_str("|\n");
                Status::Continue
            }
            "NodeTableCell" => {
                let width = subtree_display_width(node);
                let max = self
                    .cell_max_width
                    .get(&cell_key(node))
                    .copied()
                    .unwrap_or(width);
                let padding = max.saturating_sub(width);
                if !self.options.protyle_wysiwyg {
                    match table_cell_align(node) {
                        2 => self.write_str(&" ".repeat(padding / 2)),
                        3 => {}
                        _ => self.write_str(&" ".repeat(padding)),
                    }
                    self.write_str(" ");
                }
                Status::Continue
            }
            "NodeTableHead" => {
                self.render_table_head_separator(node);
                Status::Continue
            }
            "NodeTable" => {
                self.newline();
                if !is_last_node(node, ancestors)
                    && self.without_kramdown_block_ial(node, ancestors)
                {
                    self.write_str("\n");
                }
                Status::Continue
            }
            "NodeKramdownBlockIAL" => {
                self.exit_kramdown_block_ial(node, ancestors);
                Status::Continue
            }
            "NodeKramdownSpanIAL" => Status::Continue,
            "NodeTaskListItemMarker" => {
                self.write_str(" ");
                Status::Continue
            }
            "NodeLink" => {
                // 对应 LinkTextAutoSpaceNext：链接文字和后面紧邻的文本之间该不该补空格
                let next = sibling_after(node, ancestors);
                self.link_text_auto_space(node, None, next, false);
                Status::Continue
            }
            "NodeCodeSpan" => {
                // 对应 renderCodeSpan 的退出分支：后面紧跟的文本首字符是字母或数字时补空格
                if self.options.auto_space {
                    if let Some(next) = sibling_after(node, ancestors) {
                        let text = previous_node_text(next);
                        if let Some(first) = text.chars().next() {
                            if first.is_alphanumeric() {
                                self.write_str(" ");
                            }
                        }
                    }
                }
                Status::Continue
            }
            "NodeMathBlock" => {
                if !is_last_node(node, ancestors)
                    && self.without_kramdown_block_ial(node, ancestors)
                {
                    self.write_str("\n");
                }
                Status::Continue
            }
            "NodeEmphasis" | "NodeStrong" | "NodeStrikethrough" | "NodeMark" | "NodeSup"
            | "NodeSub" | "NodeUnderline" | "NodeKbd" => {
                let next = sibling_after(node, ancestors);
                self.text_auto_space(node, None, next, false);
                Status::Continue
            }
            _ => self.render_default(node),
        }
    }

    /// 未实现的节点。登记过但还没写的先安静跳过，没登记的按 Lute 那句 not found 输出。
    fn render_default(&mut self, node: &Value) -> Status {
        let node_type = node.get("Type").and_then(Value::as_str).unwrap_or("");
        if super::registered::is_registered(super::registered::FORMAT, node_type) {
            return Status::Continue;
        }
        let tokens = data_bytes(node);
        self.write_str(&super::registered::not_found(node_type, &tokens));
        Status::Continue
    }

    /// 对应 LinkTextAutoSpacePrevious / LinkTextAutoSpaceNext。
    ///
    /// 只在开 AutoSpace 时起作用：链接文字与相邻的纯文本之间，按 Lute 的
    /// `allowSpace` 规则补一个空格。
    fn link_text_auto_space(
        &mut self,
        node: &Value,
        previous: Option<&Value>,
        next: Option<&Value>,
        is_previous: bool,
    ) {
        if !self.options.auto_space {
            return;
        }
        let Some(text) = super::render_base::find_child_by_type(node, "NodeLinkText") else {
            return;
        };
        let text_tokens = data_bytes(text);
        if text_tokens.is_empty() {
            return;
        }
        if is_previous {
            let Some(previous) = previous else { return };
            if previous.get("Type").and_then(Value::as_str) != Some("NodeText") {
                return;
            }
            let previous_tokens = data_bytes(previous);
            let Some(prev_last) = String::from_utf8_lossy(&previous_tokens).chars().last() else {
                return;
            };
            let first = String::from_utf8_lossy(&text_tokens).chars().next();
            if let Some(first) = first {
                if super::space::allow_space(prev_last, first) {
                    self.write_str(" ");
                }
            }
        } else {
            let Some(next) = next else { return };
            if next.get("Type").and_then(Value::as_str) != Some("NodeText") {
                return;
            }
            let next_tokens = data_bytes(next);
            let Some(next_first) = String::from_utf8_lossy(&next_tokens).chars().next() else {
                return;
            };
            let last = String::from_utf8_lossy(&text_tokens).chars().last();
            if let Some(last) = last {
                if super::space::allow_space(last, next_first) {
                    self.write_str(" ");
                }
            }
        }
    }



    /// 对应 FormatRenderer.renderKramdownBlockIAL（format_renderer.go:578-605）的进入部分。
    ///
    /// 列表项是个例外：它的 IAL 由 renderListItem 在进入时先写进去（见 enter 里
    /// NodeListItem 分支），这里再写一遍就重复了。
    fn enter_kramdown_block_ial(&mut self, node: &Value, previous: Option<&Value>) {
        if !self.options.kramdown_block_ial {
            return;
        }
        if let Some(previous) = previous {
            if matches!(
                previous.get("Type").and_then(Value::as_str),
                Some("NodeListItem") | Some("NodeMindmapItem") | Some("NodeTabItem")
            ) {
                return;
            }
        }
        self.newline();
        let tokens = data_bytes(node);
        // 文档级 IAL 前面要多空一行，否则会和上一个块黏在一起
        if String::from_utf8_lossy(&tokens).contains("type=\"doc\"") {
            self.write_str("\n");
        }
        self.write(&tokens);
    }

    /// 对应 renderKramdownBlockIAL 的退出部分。
    fn exit_kramdown_block_ial(&mut self, node: &Value, ancestors: &[&Value]) {
        if !self.options.kramdown_block_ial {
            return;
        }
        // 列表项后面那个 IAL 由 renderListItem 在进入时写过了。Go 的 early return
        // 在 enter 和 exit 两趟都会执行，所以这里也得同样跳过——
        // 不跳的话列表项之间会多出一个空行。
        if let Some(previous) = previous_sibling(node, ancestors) {
            if matches!(
                previous.get("Type").and_then(Value::as_str),
                Some("NodeListItem") | Some("NodeMindmapItem") | Some("NodeTabItem")
            ) {
                return;
            }
        }
        if let Some(parent) = ancestors.last() {
            let parent_type = parent.get("Type").and_then(Value::as_str).unwrap_or("");
            if matches!(
                parent_type,
                "NodeListItem" | "NodeMindmapItem" | "NodeList" | "NodeMindmap"
            ) {
                // 紧凑列表里不补换行
                let tight = parent
                    .get("ListData")
                    .and_then(|data| data.get("Tight"))
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                if !tight {
                    self.newline();
                }
                self.write_str("\n");
                return;
            }
        }
        self.newline();
        self.write_str("\n");
    }

    /// 对应 FormatRenderer.renderKramdownSpanIAL（format_renderer.go:607-632）的进入部分。
    fn enter_kramdown_span_ial(
        &mut self,
        node: &Value,
        ancestors: &[&Value],
        previous: Option<&Value>,
    ) {
        if !self.options.kramdown_span_ial {
            return;
        }
        // 表格单元格的 IAL 已经在单元格里写过了
        if is_table_cell_ial_node(node, ancestors, previous) {
            return;
        }
        let tokens = data_bytes(node);
        self.write(&tokens);
    }

    /// 对应 FormatRenderer.renderTextMark（format_renderer.go:254-315）。
    ///
    /// 输出的就是 <span data-type="...">内容</span> —— Protyle 的行级样式在
    /// Markdown 里根本不还原成 ** 和 *，因为 TextMark 的语义是「这段文本带这个样式」。
    fn render_text_mark(
        &mut self,
        node: &Value,
        ancestors: &[&Value],
        previous: Option<&Value>,
        next: Option<&Value>,
    ) {
        let data_type = node
            .get("TextMarkType")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        let text_content = node
            .get("TextMarkTextContent")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();

        let wrap_space = text_mark_contains(&data_type, &["code", "inline-math", "kbd"]);
        if wrap_space {
            // 代码、公式、键盘这类前后是实体内容，只看邻居字符决定要不要补空格
            if self.options.auto_space {
                if let Some(previous) = previous {
                    let text = previous_node_text(previous);
                    if let Some(last) = text.trim_end_matches('\u{200b}').chars().last() {
                        if last.is_alphanumeric() {
                            self.write_str(" ");
                        }
                    }
                }
            }
        } else {
            self.text_auto_space(node, previous, next, true);
        }

        let attrs = self.text_mark_attrs(node, &data_type, ancestors);
        self.write_tag("span", &attrs);

        let mut text = text_content;
        let in_cell = super::render_base::parent_is(ancestors, "NodeTableCell");
        if in_cell {
            text = text.replace("\\|", "|");
            if data_type != "code" {
                text = text.replace('|', "\\|");
            } else {
                text = text.replace('|', "&#124;");
            }
            text = text.replace('\n', "<br/>");
            if data_type.contains("code") {
                text = text.replace("<br/>", "");
            }
        }

        if self.options.auto_space
            && !text_mark_contains(
                &data_type,
                &["block-ref", "code", "inline-math", "kbd", "tag"],
            )
        {
            // 优化排版也支持行内元素加粗、斜体（siyuan#6800）
            text = self.space_text(&text);
        }

        self.write_str(&text);
        self.write_str("</span>");

        if wrap_space {
            if self.options.auto_space {
                if let Some(next) = next {
                    let text = next_node_text(next);
                    if let Some(first) = text.trim_start_matches('\u{200b}').chars().next() {
                        if first.is_alphanumeric() {
                            self.write_str(" ");
                        }
                    }
                }
            }
        } else {
            self.text_auto_space(node, previous, next, false);
        }
    }

    /// 对应 FormatRenderer.renderTextMarkAttrs（format_renderer.go:317-366）。
    fn text_mark_attrs(
        &self,
        node: &Value,
        data_type: &str,
        ancestors: &[&Value],
    ) -> Vec<(String, String)> {
        let mut attrs: Vec<(String, String)> = vec![("data-type".to_string(), data_type.to_string())];
        if let Some(occlusion) = node
            .get("TextMarkFlashcardOcclusionID")
            .and_then(Value::as_str)
            .filter(|value| !value.is_empty())
        {
            attrs.push(("data-occlusion-id".to_string(), occlusion.to_string()));
        }

        let in_cell = super::render_base::parent_is(ancestors, "NodeTableCell");
        for typ in data_type.split(' ') {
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
                    if in_cell {
                        href = href.replace("\\|", "|").replace('|', "\\|");
                    }
                    attrs.push(("data-href".to_string(), href));
                    let title = node
                        .get("TextMarkATitle")
                        .and_then(Value::as_str)
                        .unwrap_or("");
                    if !title.is_empty() {
                        let mut title = title.to_string();
                        if in_cell {
                            title = title.replace("\\|", "|").replace('|', "\\|");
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
                    attrs.push((
                    "data-content".to_string(),
                    String::from_utf8_lossy(&super::html::escape_html(content.as_bytes()))
                        .to_string(),
                ));
                    attrs.push(("contenteditable".to_string(), "false".to_string()));
                    attrs.push(("class".to_string(), "render-node".to_string()));
                }
                "file-annotation-ref" => {
                    attrs.push((
                        "data-id".to_string(),
                        String::from_utf8_lossy(&super::html::escape_html(
                            node.get("TextMarkFileAnnotationRefID")
                                .and_then(Value::as_str)
                                .unwrap_or("")
                                .as_bytes(),
                        ))
                        .to_string(),
                    ));
                }
                "inline-memo" => {
                    attrs.push((
                        "data-inline-memo-content".to_string(),
                        node.get("TextMarkInlineMemoContent")
                            .and_then(Value::as_str)
                            .unwrap_or("")
                            .to_string(),
                    ));
                }
                _ => {}
            }
        }
        attrs
    }

    /// 输出一个开标签。
    fn write_tag(&mut self, name: &str, attrs: &[(String, String)]) {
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

    /// 对应 BaseRenderer.Space：中西文之间插空格。
    fn space_text(&self, text: &str) -> String {
        super::space::space0(text)
    }

    /// 对应 TextAutoSpacePrevious / TextAutoSpaceNext。
    ///
    /// 强调、加粗这类行内包装节点，进入时看前面、退出时看后面，
    /// 按 `allowSpace` 规则决定要不要补一个空格。
    fn text_auto_space(
        &mut self,
        node: &Value,
        previous: Option<&Value>,
        next: Option<&Value>,
        is_previous: bool,
    ) {
        if !self.options.auto_space {
            return;
        }
        let own = super::render_base::node_text(node);
        let Some(own_first) = own.chars().next() else {
            return;
        };
        let Some(own_last) = own.chars().last() else {
            return;
        };
        if is_previous {
            if let Some(previous) = previous {
                let text = previous_node_text(previous);
                if let Some(last) = text.chars().last() {
                    if super::space::allow_space(last, own_first) {
                        self.write_str(" ");
                    }
                }
            }
        } else if let Some(next) = next {
            let text = previous_node_text(next);
            if let Some(first) = text.chars().next() {
                if super::space::allow_space(own_last, first) {
                    self.write_str(" ");
                }
            }
        }
    }

    /// 对应 renderFootnotesDef 的退出部分：首行不动，后面每行缩进四格。
    fn render_footnotes_def_exit(&mut self) {
        let content = self.stack.pop().unwrap_or_default();
        let mut indented = String::with_capacity(content.len() + 16);
        for (index, line) in content.split('\n').enumerate() {
            if index == 0 {
                indented.push_str(line);
                indented.push('\n');
            } else if line.is_empty() {
                indented.push('\n');
            } else {
                indented.push_str("    ");
                indented.push_str(line);
                indented.push('\n');
            }
        }
        self.current().push_str(&indented);
        self.touch(&indented);
    }

    /// 对应 renderBlockquote 的退出部分：把整段每行加上 `> ` 前缀。
    fn render_blockquote_exit(&mut self, node: &Value, ancestors: &[&Value]) {
        let content = self.stack.pop().unwrap_or_default();
        let mut lines: Vec<&str> = content.split('\n').collect();
        // 末尾的空白行：直接放在文档里的引用块全部去掉；
        // 嵌在其他块里（列表项、另一个引用块）的要留一行，那一行会变成 `>`。
        // 判据看父节点是不是文档，不能看缓冲栈深度——
        // 文档节点自己也会压一层，用栈深度判永远是 false，上一轮就是这么错的。
        let nested = ancestors
            .last()
            .and_then(|parent| parent.get("Type"))
            .and_then(Value::as_str)
            .map(|parent_type| parent_type != "NodeDocument")
            .unwrap_or(false);
        let keep = usize::from(nested);
        while lines.len() > 1 && is_blank_line(lines[lines.len() - 1]) {
            let trailing = lines.iter().rev().take_while(|line| is_blank_line(line)).count();
            if trailing <= keep {
                break;
            }
            lines.pop();
        }

        let mut quoted = String::with_capacity(content.len() + lines.len() * 2);
        for line in &lines {
            if line.is_empty() {
                quoted.push_str(">\n");
                continue;
            }
            if line.starts_with('>') {
                quoted.push('>');
            } else {
                quoted.push_str("> ");
            }
            quoted.push_str(line);
            quoted.push('\n');
        }
        let mut buf = quoted.trim_matches([' ', '\t', '\n']).to_string();
        self.current().push_str(&buf);
        self.touch(&buf);
        // 再把整层内容裁一次空白（Go 是先把 writer 内容 trim 再回写）
        buf = self.current().trim_matches([' ', '\t', '\n']).to_string();
        self.current().clear();
        self.last_out.clear();
        self.write_str(&buf);
        if !super::render_base::parent_is(ancestors, "NodeTableCell")
            && self.without_kramdown_block_ial(node, ancestors)
        {
            self.write_str("\n\n");
        }
    }

    /// 对应 renderTable 进入时那段：按列算出每个单元格的内容宽度上限。
    fn compute_table_widths(&mut self, node: &Value) {
        let Some(head) = super::render_base::find_child_by_type(node, "NodeTableHead") else {
            return;
        };
        let Some(head_row) = head
            .get("Children")
            .and_then(Value::as_array)
            .and_then(|children| children.first())
        else {
            return;
        };
        let mut rows: Vec<&Value> = vec![head_row];
        if let Some(children) = node.get("Children").and_then(Value::as_array) {
            for child in children {
                if std::ptr::eq(child, head) {
                    continue;
                }
                rows.push(child);
            }
        }
        let col_count = head_row
            .get("Children")
            .and_then(Value::as_array)
            .map(|cells| cells.len())
            .unwrap_or(0);
        for col in 0..col_count {
            let mut max = 0usize;
            for row in &rows {
                if let Some(cell) = row
                    .get("Children")
                    .and_then(Value::as_array)
                    .and_then(|cells| cells.get(col))
                {
                    max = max.max(subtree_display_width(cell));
                }
            }
            for row in &rows {
                if let Some(cell) = row
                    .get("Children")
                    .and_then(Value::as_array)
                    .and_then(|cells| cells.get(col))
                {
                    self.cell_max_width.insert(cell_key(cell), max);
                }
            }
        }
    }

    /// 对应 renderTableHead 退出时输出那行分隔线。
    fn render_table_head_separator(&mut self, node: &Value) {
        let Some(head_row) = node
            .get("Children")
            .and_then(Value::as_array)
            .and_then(|children| children.first())
        else {
            return;
        };
        let Some(cells) = head_row.get("Children").and_then(Value::as_array) else {
            return;
        };
        for th in cells {
            if th.get("Type").and_then(Value::as_str) == Some("NodeKramdownSpanIAL") {
                continue;
            }
            let max = self
                .cell_max_width
                .get(&cell_key(th))
                .copied()
                .unwrap_or_else(|| subtree_display_width(th));
            match table_cell_align(th) {
                0 => {
                    self.write_str("| -");
                    let pad = max.saturating_sub(1);
                    if pad > 0 {
                        self.write_str(&"-".repeat(pad));
                    }
                    // Protyle 模式下分隔行不带尾随空格（对齐 Go 的 renderTableHead）
                    if !self.options.protyle_wysiwyg {
                        self.write_str(" ");
                    }
                }
                1 => {
                    self.write_str("| :-");
                    let pad = max.saturating_sub(2);
                    if pad > 0 {
                        self.write_str(&"-".repeat(pad));
                    }
                    if !self.options.protyle_wysiwyg {
                        self.write_str(" ");
                    }
                }
                2 => {
                    self.write_str("| :-");
                    let pad = max.saturating_sub(3);
                    if pad > 0 {
                        self.write_str(&"-".repeat(pad));
                    }
                    self.write_str(": ");
                }
                _ => {
                    self.write_str("| -");
                    let pad = max.saturating_sub(2);
                    if pad > 0 {
                        self.write_str(&"-".repeat(pad));
                    }
                    self.write_str(": ");
                }
            }
        }
        self.write_str("|\n");
    }

    /// 对应 withoutKramdownBlockIAL：节点本身没有 IAL、或者下一个兄弟不是 IAL 节点时为真。
    fn without_kramdown_block_ial(&self, node: &Value, ancestors: &[&Value]) -> bool {
        if !self.options.kramdown_block_ial {
            return true;
        }
        if super::render_base::properties_attrs(node).is_empty() {
            return true;
        }
        sibling_after(node, ancestors)
            .and_then(|next| next.get("Type"))
            .and_then(Value::as_str)
            != Some("NodeKramdownBlockIAL")
    }

    /// 对应 newlineBeforeBlock：前一个兄弟不是块、不是 IAL、不是任务标记时补一个换行。
    fn newline_before_block(&mut self, _node: &Value, previous: Option<&Value>) {
        let Some(previous) = previous else {
            return;
        };
        let previous_type = previous.get("Type").and_then(Value::as_str).unwrap_or("");
        let is_block = is_block_type(previous_type);
        if !is_block
            && previous_type != "NodeKramdownBlockIAL"
            && previous_type != "NodeTaskListItemMarker"
        {
            self.newline();
        }
    }

    /// 判断段落是不是在紧凑列表里，以及是不是「最后一项的最后一段」。
    fn list_item_context(&self, node: &Value, ancestors: &[&Value]) -> (bool, bool) {
        let Some(parent) = ancestors.last() else {
            return (false, false);
        };
        let parent_type = parent.get("Type").and_then(Value::as_str).unwrap_or("");
        if parent_type != "NodeListItem" && parent_type != "NodeMindmapItem" {
            return (false, false);
        }
        let Some(list) = ancestors.get(ancestors.len().saturating_sub(2)) else {
            return (true, false);
        };
        let tight = list
            .get("ListData")
            .and_then(|data| data.get("Tight"))
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let last_para = sibling_after(parent, ancestors).is_none()
            && sibling_after(node, ancestors).is_none();
        (tight, last_para)
    }

    /// 对应 renderListItem 的退出部分：整段缩进后接列表标记。
    fn render_list_item_exit(&mut self, node: &Value, ancestors: &[&Value]) {
        let content = self.stack.pop().unwrap_or_default();
        let list_data = node.get("ListData");
        let typ = list_data
            .and_then(|data| data.get("Typ"))
            .and_then(Value::as_u64)
            .unwrap_or(0);
        let mut indent = list_data
            .and_then(|data| data.get("Marker"))
            .and_then(Value::as_str)
            .map(|text| super::render_base::base64_decode(text).len() + 1)
            .unwrap_or(1);
        if typ == 1 && indent < 3 {
            indent += 1;
        }
        let bullet_char = list_data
            .and_then(|data| data.get("BulletChar"))
            .and_then(Value::as_u64)
            .unwrap_or(0);
        if typ == 3
            && (bullet_char == 0
                || (bullet_char == b'*' as u64 || bullet_char == b'-' as u64)
                    && node
                        .get("Children")
                        .and_then(Value::as_array)
                        .and_then(|children| children.get(1))
                        .and_then(|second| second.get("Type"))
                        .and_then(Value::as_str)
                        == Some("NodeCallout"))
        {
            indent += 4;
        }

        let indent_spaces = " ".repeat(indent);
        let mut indented = String::with_capacity(content.len() + indent * 8);
        for line in content.split('\n') {
            if line.is_empty() {
                indented.push('\n');
                continue;
            }
            indented.push_str(&indent_spaces);
            indented.push_str(line);
            indented.push('\n');
        }
        let mut buf = if indent < indented.len() {
            indented[indent..].to_string()
        } else {
            indented
        };

        let mut marker = String::new();
        if typ == 1 || (typ == 3 && bullet_char == 0) {
            let num = list_data
                .and_then(|data| data.get("Num"))
                .and_then(Value::as_i64)
                .unwrap_or(0);
            let delimiter = list_data
                .and_then(|data| data.get("Delimiter"))
                .and_then(Value::as_u64)
                .unwrap_or(0);
            if num == 0 && delimiter == 0 {
                marker.push_str(
                    &list_data
                        .and_then(|data| data.get("Marker"))
                        .and_then(Value::as_str)
                        .map(|text| String::from_utf8_lossy(&super::render_base::base64_decode(text)).into_owned())
                        .unwrap_or_default(),
                );
            } else {
                marker.push_str(&format!("{num}{}", delimiter as u8 as char));
            }
        } else if !self.options.unordered_list_marker.is_empty() {
            marker.push_str(&self.options.unordered_list_marker);
        } else {
            marker.push_str(
                &list_data
                    .and_then(|data| data.get("Marker"))
                    .and_then(Value::as_str)
                    .map(|text| String::from_utf8_lossy(&super::render_base::base64_decode(text)).into_owned())
                    .unwrap_or_default(),
            );
        }
        marker.push(' ');
        buf = format!("{marker}{buf}");
        let in_cell = super::render_base::parent_is(ancestors, "NodeTableCell");
        if in_cell {
            buf = buf.replace('\n', "");
        }
        self.current().push_str(&buf);
        self.touch(&buf);
        let trimmed = self.current().trim_matches([' ', '\t', '\n']).to_string();
        self.current().clear();
        self.last_out.clear();
        self.write_str(&trimmed);
        if !in_cell {
            self.write_str("\n");
        }
    }
}

/// 对应 NormalizedTaskListItemMarker。


/// 节点在父节点里的前一个兄弟（对应 node.Previous）。
fn previous_sibling<'a>(node: &Value, ancestors: &[&'a Value]) -> Option<&'a Value> {
    let parent = ancestors.last()?;
    let children = parent.get("Children").and_then(Value::as_array)?;
    let index = children.iter().position(|child| std::ptr::eq(child, node))?;
    if index == 0 {
        return None;
    }
    children.get(index - 1)
}

/// 从节点的 Properties 重建 IAL 文本（对应 parse.IAL2Tokens）。
fn ial_tokens(node: &Value) -> String {
    let mut out = String::from("{: ");
    let attrs = super::render_base::properties_attrs(node);
    for (index, (key, value)) in attrs.iter().enumerate() {
        out.push_str(key);
        out.push_str("=\"");
        out.push_str(value);
        out.push('"');
        if index + 1 < attrs.len() {
            out.push(' ');
        }
    }
    out.push('}');
    out
}

/// 对应 isTableCellIALNode（format_renderer.go:634-640）。
///
/// 表格单元格的 IAL 是单元格的第一个孩子，渲染单元格时已经写过一次，
/// 这里要把重复的那份挡掉。
fn is_table_cell_ial_node(
    node: &Value,
    ancestors: &[&Value],
    previous: Option<&Value>,
) -> bool {
    if let Some(parent) = ancestors.last() {
        if parent.get("Type").and_then(Value::as_str) == Some("NodeTableCell")
            && !super::render_base::properties_attrs(parent).is_empty()
        {
            let is_first = parent
                .get("Children")
                .and_then(Value::as_array)
                .and_then(|children| children.first())
                .map(|first| std::ptr::eq(first, node))
                .unwrap_or(false);
            if is_first {
                return true;
            }
        }
    }
    if let Some(previous) = previous {
        if previous.get("Type").and_then(Value::as_str) == Some("NodeTableCell")
            && !super::render_base::properties_attrs(previous).is_empty()
            && data_bytes(node) == ial_tokens(previous).into_bytes()
        {
            return true;
        }
    }
    false
}

/// TextMarkType 是空格分隔的类型串，判断里面有没有其中任意一个。
fn text_mark_contains(data_type: &str, targets: &[&str]) -> bool {
    data_type.split(' ').any(|typ| targets.contains(&typ))
}

/// 下一个兄弟的文本，对应 Node.NextNodeText()。
fn next_node_text(node: &Value) -> String {
    super::render_base::node_text(node)
}

fn task_list_item_marker(node: &Value) -> char {
    let checked = node
        .get("TaskListItemChecked")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    if checked {
        'X'
    } else {
        ' '
    }
}

/// 取同一个父节点下、排在 node 后面的那个兄弟。
fn sibling_after<'a>(node: &Value, ancestors: &[&'a Value]) -> Option<&'a Value> {    let parent = ancestors.last()?;
    let children = parent.get("Children").and_then(Value::as_array)?;
    let index = children
        .iter()
        .position(|child| std::ptr::eq(child, node))?;
    children.get(index + 1)
}

/// 对应 ast.Node.IsBlock()。
pub(super) fn is_block_type(node_type: &str) -> bool {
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

/// 取第 depth 层祖先的 ListData（1 = 父节点，2 = 祖父……）。
///
/// 对应 `node.Parent.Parent.ListData` 这种写法。
fn list_data_of_ancestor<'a>(ancestors: &[&'a Value], depth: usize) -> Option<&'a Value> {
    let index = ancestors.len().checked_sub(depth)?;
    ancestors.get(index)?.get("ListData")
}

/// 对应 lex.IsBlank：只含空格或制表符（不含换行）。
fn is_blank_line(line: &str) -> bool {
    line.chars().all(|ch| ch == ' ' || ch == '\t')
}

/// 用节点地址当键（Value 是可共享引用，不能直接当 HashMap 的键）。
fn cell_key(node: &Value) -> usize {
    node as *const Value as usize
}

/// 单个字符串的显示宽度：非 ASCII 算 2 格，零宽字符算 0 格。
///
/// 零宽空格那种必须算 0——Go 用的是 lex.BytesShowLength（显示长度），
/// 按字节宽度算会让每个零宽空格多出 2 格，表格列宽就会差 2。
fn text_display_width(text: &str) -> usize {
    // 逐字节照搬 lex.BytesShowLength（lex/token.go:377-390）：
    // 只数 UTF-8 首字节，小于 0x7f 算 1，其余算 2。零宽空格是多字节字符，
    // 所以它算 **2** 格——这点和直觉相反，但是 Go 的真实行为。
    text.bytes()
        .map(|byte| {
            if (byte & 0xc0) == 0x80 {
                0
            } else if byte < 0x7f {
                1
            } else {
                2
            }
        })
        .sum()
}

/// 子树的显示宽度。表格列宽用的是这个，不是字节数——
/// `| 表头 |` 和 `| item1 |` 要能对齐。
fn subtree_display_width(node: &Value) -> usize {
    let mut total = text_display_width(&String::from_utf8_lossy(&data_bytes(node)));
    if let Some(children) = node.get("Children").and_then(Value::as_array) {
        for child in children {
            total += subtree_display_width(child);
        }
    }
    total
}
/// 对应 ast.Node.TokenLen：子树里所有 Tokens 的字节数之和。
fn subtree_token_len(node: &Value) -> usize {
    let mut total = data_bytes(node).len();
    if let Some(children) = node.get("Children").and_then(Value::as_array) {
        for child in children {
            total += subtree_token_len(child);
        }
    }
    total
}

/// 单元格的对齐方式：0 默认、1 左、2 居中、3 右。
fn table_cell_align(node: &Value) -> u64 {
    node.get("TableCellAlign")
        .and_then(Value::as_u64)
        .unwrap_or(0)
}

/// 对应 ast.Node.PreviousNodeText：把前面那个节点的可见文本取出来。
///
/// 真正的实现会沿 Previous 链一路往回收集，直到碰上非行内节点；
/// 这里只用得到“最后一个字符是不是字母/数字”，所以取紧邻节点的文本就够了。
fn previous_node_text(node: &Value) -> String {
    let node_type = node.get("Type").and_then(Value::as_str).unwrap_or("");
    if matches!(node_type, "NodeText" | "NodeLinkText" | "NodeCodeSpanContent") {
        return String::from_utf8_lossy(&data_bytes(node)).into_owned();
    }
    String::new()
}

/// 对应 isLastNode：沿祖先链找到「父节点是文档」的那一层，再和文档的最后一个子节点比。
///
/// 注意它**不看中间层的兄弟**：代码块后面跟着别的段落时，只要整个列表项
/// 是最外层的最后一个块，这里就返回真。
fn is_last_node(node: &Value, ancestors: &[&Value]) -> bool {
    let Some(parent) = ancestors.last() else {
        return true;
    };
    if sibling_after(node, ancestors).is_some() {
        return false;
    }
    let parent_type = parent.get("Type").and_then(Value::as_str).unwrap_or("");
    if parent_type == "NodeDocument" {
        return document_last_child(ancestors).is_some_and(|last| std::ptr::eq(last, node));
    }
    for index in (0..ancestors.len()).rev() {
        let upper_type = if index == 0 {
            None
        } else {
            ancestors[index - 1].get("Type").and_then(Value::as_str)
        };
        if index == 0 || upper_type == Some("NodeDocument") {
            let candidate = ancestors[index];
            return document_last_child(ancestors)
                .is_some_and(|last| std::ptr::eq(last, candidate));
        }
    }
    true
}

/// 文档节点的最后一个子节点（ancestors[0] 就是文档）。
fn document_last_child<'a>(ancestors: &[&'a Value]) -> Option<&'a Value> {
    ancestors.first()?.get("Children")?.as_array()?.last()
}
