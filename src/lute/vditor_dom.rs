//! Vditor DOM → Markdown。对应 Lute 的 vditor_wysiwyg.go。
//!
//! 管线（vditor_wysiwyg.go:118-173）：
//! 1. 删掉前端插入符 <wbr>，把 tab+换行 收成换行、四个空格+换行 收成两个空格+换行
//! 2. 解成 HTML DOM
//! 3. adjustVditorDOM：一串结构修正（还没实现）
//! 4. 逐个子节点 genASTByVditorDOM
//! 5. 把 AST 用 FormatRenderer 写回 Markdown（已完成）

use serde_json::{json, Value};

use super::dom::{parse_html, Dom, NodeId, NodeKind};
use super::options::RenderOptions;

const FRONT_END_CARET: &str = "<wbr>";

/// AST 构造器：用栈维护“当前该往谁身上挂孩子”。
///
/// Lute 用的是 tree.Context.Tip 加 defer ParentTip()，这里用显式的 enter/leave。
pub(super) struct AstBuilder {
    stack: Vec<Value>,
}

impl AstBuilder {
    pub(super) fn new() -> Self {
        Self {
            stack: vec![json!({"Type": "NodeDocument", "Children": []})],
        }
    }

    pub(super) fn push(&mut self, node: Value) {
        let tip = self.stack.last_mut().expect("栈底永远在");
        if let Some(children) = tip.get_mut("Children").and_then(Value::as_array_mut) {
            children.push(node);
        }
    }

    /// 进入一个新节点：先挂上去，再把它当成新的栈顶。
    pub(super) fn enter(&mut self, node: Value) {
        self.push(node);
        let tip = self.stack.last_mut().expect("栈底永远在");
        let taken = tip
            .get_mut("Children")
            .and_then(Value::as_array_mut)
            .and_then(|children| children.pop())
            .expect("刚挂上的孩子一定在");
        self.stack.push(taken);
    }

    /// 当前栈深。用来判断一个分支到底有没有 enter 过。
    pub(super) fn depth(&self) -> usize {
        self.stack.len()
    }

    pub(super) fn leave(&mut self) {
        if self.stack.len() <= 1 {
            return;
        }
        let done = self.stack.pop().expect("栈里至少两层");
        self.push(done);
    }

    pub(super) fn finish(mut self) -> Value {
        while self.stack.len() > 1 {
            self.leave();
        }
        self.stack.pop().expect("至少有个文档节点")
    }

    /// 当前栈顶节点的类型（Go 的 tree.Context.Tip.Type）。
    pub(super) fn tip_type(&self) -> &str {
        self.stack
            .last()
            .and_then(|tip| tip.get("Type"))
            .and_then(Value::as_str)
            .unwrap_or("")
    }

    /// 当前栈顶节点的可变引用。
    ///
    /// 有几个分支要就地改“刚挂上去的那个孩子”（比如给行内元素补标记符），
    /// 所以得能直接摸到它。
    pub(super) fn tip_mut(&mut self) -> &mut Value {
        self.stack.last_mut().expect("栈底永远在")
    }

    /// 当前栈顶最后一个孩子的文本（Go 的 tree.Context.Tip.LastChild.Text()）。
    pub(super) fn tip_last_child_text(&self) -> String {
        let Some(tip) = self.stack.last() else {
            return String::new();
        };
        let Some(last) = tip
            .get("Children")
            .and_then(Value::as_array)
            .and_then(|children| children.last())
        else {
            return String::new();
        };
        super::render_base::node_text(last)
    }

    /// 当前栈顶最后一个孩子是不是指定的节点类型。
    pub(super) fn tip_last_child_type(&self) -> &str {
        let Some(tip) = self.stack.last() else {
            return "";
        };
        tip.get("Children")
            .and_then(Value::as_array)
            .and_then(|children| children.last())
            .and_then(|child| child.get("Type"))
            .and_then(Value::as_str)
            .unwrap_or("")
    }

    /// 当前栈顶在父级里的前一个兄弟的节点类型（Go 的 tip.Previous.Type）。
    ///
    /// 行内代码那条路要用它判断「是不是紧挨着另一个同样的节点」。
    /// 因为 enter 总是把节点挂在父级末尾，这里直接取倒数第二个。
    pub(super) fn tip_previous_type(&self) -> String {
        if self.stack.len() < 2 {
            return String::new();
        }
        let parent = &self.stack[self.stack.len() - 2];
        let Some(children) = parent.get("Children").and_then(Value::as_array) else {
            return String::new();
        };
        if children.len() < 2 {
            return String::new();
        }
        children[children.len() - 2]
            .get("Type")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string()
    }

    /// 弹出栈顶并从父级里删掉它（Go 的 tip.Unlink() 加 Tip = parent）。
    pub(super) fn abandon_tip(&mut self) {
        if self.stack.len() <= 1 {
            return;
        }
        self.stack.pop();
        let parent = self.stack.last_mut().expect("栈底永远在");
        if let Some(children) = parent.get_mut("Children").and_then(Value::as_array_mut) {
            // enter 总是把它挂在末尾，所以末尾就是它
            children.pop();
        }
    }

    /// 当前栈顶最后一个孩子的可变引用。
    pub(super) fn tip_last_child_mut(&mut self) -> Option<&mut Value> {
        self.stack
            .last_mut()?
            .get_mut("Children")?
            .as_array_mut()?
            .last_mut()
    }

    /// 当前栈顶的 Data（Go 的 Node.TokensStr()）。
    pub(super) fn tip_tokens_str(&self) -> String {
        self.stack
            .last()
            .and_then(|tip| tip.get("Data"))
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string()
    }

    /// 挂上 node，再挂上它的后续兄弟，最后进入 node 本身。
    ///
    /// 对应 Go 的：Tip.AppendChild(node) 之后 InsertAfter(...)、再 Tip = node。
    /// 那些兄弟节点在 AST 里排在 node **后面**，但栈要压 node。
    pub(super) fn push_with_following(&mut self, node: Value, following: Vec<Value>) {
        let offset = following.len();
        self.push(node);
        for sibling in following {
            self.push(sibling);
        }
        let taken = {
            let tip = self.stack.last_mut().expect("栈底永远在");
            let children = tip
                .get_mut("Children")
                .and_then(Value::as_array_mut)
                .expect("tip 一定有孩子数组");
            children.remove(children.len() - 1 - offset)
        };
        self.stack.push(taken);
    }
}

/// 只做 DOM → AST，不渲染。调试用：把中间那棵树打出来看。
pub fn vditor_dom_to_ast(html: &str, options: &RenderOptions) -> Value {
    let mut cleaned = html.replace(FRONT_END_CARET, "");
    cleaned = cleaned.replace("\t\n", "\n");
    cleaned = cleaned.replace("    \n", "  \n");
    let (mut dom, root) = parse_html(&cleaned);
    adjust_vditor_dom(&mut dom, root);
    let mut builder = AstBuilder::new();
    for child in dom.children(root).to_vec() {
        gen_ast(&mut dom, child, &mut builder, options);
    }
    let mut tree = builder.finish();
    fold_nested_lists(&mut tree);
    fixup_ast(&mut tree);
    tree
}
/// 对应 VditorDOM2Md。
pub fn vditor_dom_to_md(html: &str, options: &RenderOptions) -> String {
    let mut cleaned = html.replace(FRONT_END_CARET, "");
    cleaned = cleaned.replace("\t\n", "\n");
    cleaned = cleaned.replace("    \n", "  \n");

    let (mut dom, root) = parse_html(&cleaned);
    adjust_vditor_dom(&mut dom, root);
    let mut builder = AstBuilder::new();
    for child in dom.children(root).to_vec() {
        gen_ast(&mut dom, child, &mut builder, options);
    }
    let mut tree = builder.finish();
    fixup_ast(&mut tree);

    let markdown = super::format::FormatRenderer::new(options).render(&tree);
    // 注意：这里**不能**删零宽空格。
    // Go 的内部 `vditorDOM2Md` 原样返回，删 ZWSP 是公开入口 `VditorDOM2Md`
    // 自己做的一前一后两次（`vditor_wysiwyg.go:83-88`）。
    // 在这里删掉的话，`SpinVditorDOM`（它直接调内部版）就会丢掉代码块里的 ZWSP。
    markdown
}

/// 对应 genASTByVditorDOM。
///
/// 目前覆盖已读完源码的那部分标签；其余一律继续走孩子，避免静默丢内容。
fn gen_ast(dom: &mut Dom, id: NodeId, builder: &mut AstBuilder, options: &RenderOptions) {
    let data_render = dom.attr(id, "data-render").unwrap_or("");
    if data_render == "1" || data_render == "2" {
        return;
    }
    let data_type = dom.attr(id, "data-type").unwrap_or("").to_string();

    if dom.kind(id) == NodeKind::Text {
        let content = dom.nodes[id].data.replace('\u{200b}', "");
        if content.is_empty() {
            return;
        }
        // 链接文字里的文本节点是 NodeLinkText，不是 NodeText
        let in_link = dom
            .parent(id)
            .is_some_and(|parent| dom.kind(parent) == NodeKind::Element && dom.tag(parent) == "a");
        let node_type = if in_link { "NodeLinkText" } else { "NodeText" };
        builder.push(json!({"Type": node_type, "Data": content}));
        return;
    }
    if dom.kind(id) != NodeKind::Element {
        return;
    }

    // 脚注引用是个文本节点 [label]，与标签无关（DOM 里是 `<sup data-type="footnotes-ref">`）。
    // 对应 vditor_wysiwyg.go:1573-1580。
    if data_type == "footnotes-ref" {
        let label = dom.attr(id, "data-footnotes-label").unwrap_or("");
        builder.push(json!({"Type": "NodeText", "Data": format!("[{label}]")}));
        return;
    }

    let tag = dom.tag(id).to_string();
    match tag.as_str() {
        "div" => {
            if matches!(
                data_type.as_str(),
                "code-block" | "html-block" | "math-block" | "yaml-front-matter"
            ) {
                for child in dom.children(id).to_vec() {
                    gen_ast(dom, child, builder, options);
                }
            } else if data_type == "link-ref-defs-block" {
                // 直接在当前位置挂一个 NodeText，不要套段落——
                // 套了段落收尾会多写一个换行，渲染出来就是多一个空行
                let text_content = dom.text_content(id);
                builder.push(json!({"Type": "NodeText", "Data": text_content}));
            } else if data_type == "footnotes-block" {
                // 对应 vditor_wysiwyg.go:916-948：每个 li 单独转成 markdown，
                // 去掉开头的 "1. "，后续行统一缩进 4 格，再拼成 [label]: ...
                let Some(ol) = dom.first_child(id) else {
                    return;
                };
                if dom.kind(ol) != NodeKind::Element || dom.tag(ol) != "ol" {
                    return;
                }
                for li in dom.children(ol).to_vec() {
                    if dom.kind(li) != NodeKind::Element {
                        continue;
                    }
                    let label = dom.attr(li, "data-marker").unwrap_or("").to_string();
                    let li_html = dom.to_html(li);
                    let wrapped = format!("<ol data-type=\"footnotes-defs-ol\">{li_html}</ol>");
                    let md = vditor_dom_to_md(&wrapped, options);
                    // 去掉列表项标记符 "1. "
                    let body = if md.len() > 3 { &md[3..] } else { "" };
                    let mut indented = String::new();
                    for (index, line) in body.split('\n').enumerate() {
                        if index > 0 {
                            indented.push_str("    ");
                        }
                        indented.push_str(line);
                        indented.push('\n');
                    }
                    builder.push(json!({
                        "Type": "NodeText",
                        "Data": format!("[{label}]: {indented}"),
                    }));
                }
            } else if data_type == "toc-block" {
                builder.push(json!({"Type": "NodeToC", "Data": ""}));
            } else {
                let children = dom.children(id).to_vec();
                if children.is_empty() {
                    return;
                }
                builder.enter(json!({"Type": "NodeParagraph", "Children": []}));
                for child in children {
                    gen_ast(dom, child, builder, options);
                }
                builder.leave();
            }
        }
        "p" => {
            let children = dom.children(id).to_vec();
            builder.enter(json!({"Type": "NodeParagraph", "Children": []}));
            for child in children {
                gen_ast(dom, child, builder, options);
            }
            builder.leave();
        }
        "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => {
            if dom.text_content(id).trim().is_empty() {
                return;
            }
            let level = tag[1..].parse::<u64>().unwrap_or(1);
            let marker = dom.attr(id, "data-marker").unwrap_or("").to_string();
            let setext = marker == "=" || marker == "-";
            let mut children: Vec<Value> = Vec::new();
            if !setext {
                children.push(json!({
                    "Type": "NodeHeadingC8hMarker",
                    "Data": "#".repeat(level as usize),
                }));
            }
            let node = json!({
                "Type": "NodeHeading",
                "HeadingLevel": level,
                "HeadingSetext": setext,
                "Children": children,
            });
            builder.enter(node);
            for child in dom.children(id).to_vec() {
                gen_ast(dom, child, builder, options);
            }
            builder.leave();
        }
        "hr" => {
            builder.push(json!({"Type": "NodeThematicBreak", "Data": ""}));
        }
        "blockquote" => {
            let content = dom.text_content(id).trim().to_string();
            if content.is_empty() || content == "&gt;" || content == "\u{2038}" {
                return;
            }
            builder.enter(json!({
                "Type": "NodeBlockquote",
                "Children": [{"Type": "NodeBlockquoteMarker", "Data": ">"}],
            }));
            for child in dom.children(id).to_vec() {
                gen_ast(dom, child, builder, options);
            }
            builder.leave();
        }
        "ul" | "ol" => {
            if dom.children(id).is_empty() {
                return;
            }
            let typ: u64 = if tag == "ol" { 1 } else { 0 };
            // 带任务项的列表 Typ 是 3（Go 是在 input 分支里回头改 ListData 的）
            let typ = if list_has_task_item(dom, id) { 3 } else { typ };
            let tight = dom.attr(id, "data-tight").unwrap_or("");
            let is_tight = tight != "false";
            builder.enter(json!({
                "Type": "NodeList",
                "ListData": {"Typ": typ, "Tight": is_tight},
                "Children": [],
            }));
            for child in dom.children(id).to_vec() {
                gen_ast(dom, child, builder, options);
            }
            builder.leave();
        }
        "li" => {
            let marker = list_item_marker(dom, id);
            let bullet = marker.as_bytes()[0];
            let mut list_data = json!({
                "Marker": base64_encode(marker.as_bytes()),
                "BulletChar": bullet as u64,
                "Typ": 0,
            });
            if bullet == 0 || bullet.is_ascii_digit() {
                let num = marker
                    .chars()
                    .take_while(|ch| ch.is_ascii_digit())
                    .collect::<String>()
                    .parse::<i64>()
                    .unwrap_or(0);
                list_data["Num"] = json!(num);
                list_data["Delimiter"] = json!(marker.as_bytes()[marker.len() - 1] as u64);
            }
            builder.enter(json!({
                "Type": "NodeListItem",
                "ListData": list_data,
                "Children": [],
            }));
            for child in dom.children(id).to_vec() {
                gen_ast(dom, child, builder, options);
            }
            builder.leave();
        }
        "code" => {
            let Some(first) = dom.first_child(id) else {
                return;
            };
            let content = dom.nodes[first].data.replace('\u{200b}', "");
            if content.is_empty() {
                return;
            }
            if data_type == "html-inline" {
                // 所见即所得的行级 HTML
                builder.push(json!({"Type": "NodeInlineHTML", "Data": content}));
                return;
            }
            let marker = dom.attr(id, "data-marker").unwrap_or("").to_string();
            let marker = if marker.is_empty() { "`".to_string() } else { marker };
            // 内容本身以反引号开头时两头补一个空格，否则会和标记符黏在一起
            let content = if content.starts_with('`') {
                format!(" {content} ")
            } else {
                content
            };
            builder.push(json!({
                "Type": "NodeCodeSpan",
                // Go 那边每个元素分支都会先把标签名放进 Tokens，后面改 Type 时不清掉。
                // 探针实测：DOM 路径的 NodeCodeSpan.Tokens 是 "code"，
                // 表格列宽因此多算 4 个字节（11 = 4 + 内容 7）。要如实复现。
                "Data": "code",
                "CodeMarkerLen": marker.len(),
                "Children": [
                    // 标记层不带 Data：探针实测 Go 的 DOM 路径里标记没有 Tokens
                    {"Type": "NodeCodeSpanOpenMarker"},
                    {"Type": "NodeCodeSpanContent", "Data": content},
                    {"Type": "NodeCodeSpanCloseMarker"},
                ],
            }));
        }
        "br" => {
            if let Some(parent) = dom.parent(id) {
                let parent_tag = dom.tag(parent).to_string();
                if parent_tag == "td" || parent_tag == "th" {
                    // 表格里：结尾的 br 直接丢掉，中间的输出行级 HTML
                    if dom.next_sibling(id).is_none() {
                        return;
                    }
                    builder.push(json!({"Type": "NodeInlineHTML", "Data": "<br />"}));
                    return;
                }
            }
            builder.push(json!({"Type": "NodeHardBreak", "Data": ""}));
        }
        "a" => {
            let link_text = dom.text_content(id);
            // 链接文字为空直接丢掉；但 `[![foo](bar)](baz)` 这种「链接里套图片」的写法
            // text_content 也是空的，子节点里却有图，所以要放行。
            let has_img = dom.children(id).iter().any(|&child| {
                dom.kind(child) == NodeKind::Element && dom.tag(child) == "img"
            });
            if link_text.is_empty() && !has_img {
                return;
            }
            if data_type == "link-ref" {
                // 引用式链接：直接拼成文本
                let label = dom.attr(id, "data-link-label").unwrap_or("");
                builder.push(json!({
                    "Type": "NodeText",
                    "Data": format!("[{link_text}][{label}]"),
                }));
                return;
            }
            // 注意：链接文字为空也要继续走。`[![foo](bar)](baz)` 这种
            // 「链接里套图片」的写法，text_content 是空的，但子节点里有图。
            let href = dom.attr(id, "href").unwrap_or("").to_string();
            let title = dom.attr(id, "title").unwrap_or("").to_string();
            // 先进 NodeLink 并写开括号，然后走孩子（文本会变成 NodeLinkText），
            // 最后补上括号目标与收尾——这样链接文字里的行内代码、强调都不会丢
            builder.enter(json!({
                "Type": "NodeLink",
                "Data": "a",
                "Children": [{"Type": "NodeOpenBracket"}],
            }));
            for child in dom.children(id).to_vec() {
                gen_ast(dom, child, builder, options);
            }
            builder.push(json!({"Type": "NodeCloseBracket"}));
            builder.push(json!({"Type": "NodeOpenParen"}));
            builder.push(json!({"Type": "NodeLinkDest", "Data": href}));
            if !title.is_empty() {
                builder.push(json!({"Type": "NodeLinkSpace"}));
                builder.push(json!({"Type": "NodeLinkTitle", "Data": title}));
            }
            builder.push(json!({"Type": "NodeCloseParen"}));
            builder.leave();
        }
        "img" => {
            let class = dom.attr(id, "class").unwrap_or("");
            let alt = dom.attr(id, "alt").unwrap_or("").to_string();
            if class == "emoji" {
                // emoji 图片：这里先按别名输出，等 emoji 那条线一起补
                builder.push(json!({"Type": "NodeText", "Data": format!(":{alt}:")}));
                return;
            }
            if data_type == "link-ref" {
                let label = dom.attr(id, "data-link-label").unwrap_or("");
                builder.push(json!({
                    "Type": "NodeText",
                    "Data": format!("![{alt}][{label}]"),
                }));
                return;
            }
            let src = dom.attr(id, "src").unwrap_or("").to_string();
            let title = dom.attr(id, "title").unwrap_or("").to_string();
            let mut children: Vec<Value> = vec![
                json!({"Type": "NodeBang"}),
                json!({"Type": "NodeOpenBracket"}),
            ];
            if !alt.is_empty() {
                children.push(json!({"Type": "NodeLinkText", "Data": alt}));
            }
            children.push(json!({"Type": "NodeCloseBracket"}));
            children.push(json!({"Type": "NodeOpenParen"}));
            children.push(json!({"Type": "NodeLinkDest", "Data": src}));
            if !title.is_empty() {
                children.push(json!({"Type": "NodeLinkSpace"}));
                children.push(json!({"Type": "NodeLinkTitle", "Data": title}));
            }
            children.push(json!({"Type": "NodeCloseParen"}));
            builder.push(json!({"Type": "NodeImage", "Children": children}));
        }
        "table" => {
            // 表头第一行的每个单元格定一列的对齐方式
            let aligns = table_aligns(dom, id);
            if aligns.is_empty() {
                return;
            }
            builder.enter(json!({
                "Type": "NodeTable",
                "TableAligns": aligns,
                "Children": [],
            }));
            for child in dom.children(id).to_vec() {
                gen_ast(dom, child, builder, options);
            }
            builder.leave();
        }
        "thead" => {
            builder.enter(json!({"Type": "NodeTableHead", "Children": []}));
            for child in dom.children(id).to_vec() {
                gen_ast(dom, child, builder, options);
            }
            builder.leave();
        }
        "tbody" => {
            // tbody 本身不产生节点
            for child in dom.children(id).to_vec() {
                gen_ast(dom, child, builder, options);
            }
        }
        "tr" => {
            builder.enter(json!({"Type": "NodeTableRow", "Children": []}));
            for child in dom.children(id).to_vec() {
                gen_ast(dom, child, builder, options);
            }
            builder.leave();
        }
        "th" | "td" => {
            let align = match dom.attr(id, "align").unwrap_or("") {
                "left" => 1,
                "center" => 2,
                "right" => 3,
                _ => 0,
            };
            builder.enter(json!({
                "Type": "NodeTableCell",
                "TableCellAlign": align,
                "Children": [],
            }));
            for child in dom.children(id).to_vec() {
                gen_ast(dom, child, builder, options);
            }
            builder.leave();
        }
        "span" => {
            // 先按 Go 的两条规则取出「代码类内容」
            let code_tokens = span_code_tokens(dom, id);
            match data_type.as_str() {
                "link-ref" => {
                    let first = dom
                        .first_child(id)
                        .map(|first| dom.nodes[first].data.clone())
                        .unwrap_or_default();
                    let label = dom.attr(id, "data-link-label").unwrap_or("");
                    builder.push(json!({
                        "Type": "NodeText",
                        "Data": format!("[{first}][{label}]"),
                    }));
                }
                "math-inline" => {
                    builder.push(json!({
                        "Type": "NodeInlineMath",
                        // 同上：Go 把标签名 "span"（4 字节）留在了 Tokens 里
                        "Data": "span",
                        "Children": [
                            {"Type": "NodeInlineMathOpenMarker"},
                            {"Type": "NodeInlineMathContent", "Data": code_tokens},
                            {"Type": "NodeInlineMathCloseMarker"},
                        ],
                    }));
                }
                "html-inline" => {
                    builder.push(json!({"Type": "NodeInlineHTML", "Data": code_tokens}));
                }
                "footnotes-ref" => {
                    // 脚注引用直接就是一个文本节点：[label]
                    // （对应 vditor_wysiwyg.go:1573-1580）
                    let label = dom.attr(id, "data-footnotes-label").unwrap_or("");
                    builder.push(json!({"Type": "NodeText", "Data": format!("[{label}]")}));
                }
                "code-inline" | "html-entity" => {
                    builder.push(json!({"Type": "NodeText", "Data": code_tokens}));
                }
                _ => {
                    for child in dom.children(id).to_vec() {
                        gen_ast(dom, child, builder, options);
                    }
                }
            }
        }
        "input" => {
            // 只允许出现在任务列表里：input 的父必须是 p 或 li
            let Some(parent) = dom.parent(id) else {
                return;
            };
            let parent_tag = dom.tag(parent).to_string();
            if parent_tag != "p" && parent_tag != "li" {
                return;
            }
            // 紧跟着一个 span 的情况是“在任务列表前退格”，不算任务项
            if dom
                .next_sibling(id)
                .is_some_and(|next| dom.tag(next) == "span")
            {
                return;
            }
            let checked = dom.attr(id, "checked").is_some();
            builder.push(json!({
                "Type": "NodeTaskListItemMarker",
                "TaskListItemChecked": checked,
                "Data": "",
            }));
        }
        "pre" => {
            gen_pre(dom, id, builder, options);
        }
        "em" | "i" => {
            gen_inline_wrapper(dom, id, builder, options, InlineKind::Emphasis);
        }
        "strong" | "b" => {
            gen_inline_wrapper(dom, id, builder, options, InlineKind::Strong);
        }
        "del" | "s" | "strike" => {
            gen_inline_wrapper(dom, id, builder, options, InlineKind::Strikethrough);
        }
        _ => {
            for child in dom.children(id).to_vec() {
                gen_ast(dom, child, builder, options);
            }
        }
    }
}

/// 对应 atom.Li 那段：算出列表项的标记符（有序是 "1."，无序是 "*"）。
fn list_item_marker(dom: &Dom, id: NodeId) -> String {
    let marker = dom.attr(id, "data-marker").unwrap_or("").to_string();
    let parent = dom.parent(id);
    let parent_is_ol = parent.is_some_and(|parent| dom.tag(parent) == "ol");
    if marker.is_empty() {
        if parent_is_ol {
            let parent = parent.expect("刚判过一定有");
            let first_marker = dom
                .first_child(parent)
                .and_then(|first| dom.attr(first, "data-marker"))
                .unwrap_or("")
                .to_string();
            let mut value = dom.attr(parent, "start").unwrap_or("1").to_string();
            if first_marker.is_empty() {
                value.push('.');
            } else {
                value.push(first_marker.as_bytes()[first_marker.len() - 1] as char);
            }
            return value;
        }
        return parent
            .and_then(|parent| dom.attr(parent, "data-marker"))
            .filter(|value| !value.is_empty())
            .unwrap_or("*")
            .to_string();
    }
    if parent_is_ol {
        let mut value = marker;
        if value == "*" || value == "-" || value == "+" {
            value = "1.".to_string();
        }
        // 子有序列表的第一项要从 1 开始
        let previous_is_li = dom
            .previous_sibling(id)
            .is_some_and(|previous| dom.tag(previous) == "li");
        let in_nested_list = parent
            .and_then(|parent| dom.parent(parent))
            .is_some_and(|grand| matches!(dom.tag(grand), "ol" | "ul"));
        if value != "1." && value != "1)" && !previous_is_li && in_nested_list {
            value = "1.".to_string();
        }
        let is_first_child = parent.and_then(|parent| dom.first_child(parent)) == Some(id);
        let has_start = parent
            .and_then(|parent| dom.attr(parent, "start"))
            .is_some_and(|value| !value.is_empty());
        if value != "1." && value != "1)" && is_first_child && !has_start {
            value = "1.".to_string();
        }
        return value;
    }
    if marker != "*" && marker != "-" && marker != "+" {
        return "*".to_string();
    }
    marker
}

/// 对应 atom.Pre 那段：代码块 / 数学块 / YAML 头。
fn gen_pre(dom: &mut Dom, id: NodeId, builder: &mut AstBuilder, options: &RenderOptions) {
    let Some(code) = dom.first_child(id) else {
        return;
    };
    if dom.tag(code) != "code" {
        return;
    }
    let parent = dom.parent(id);
    let data_type = parent
        .and_then(|parent| dom.attr(parent, "data-type"))
        .unwrap_or("")
        .to_string();
    let code_tokens = dom
        .first_child(code)
        .map(|first| dom.nodes[first].data.clone())
        .unwrap_or_default();
    match data_type.as_str() {
        "math-block" => {
            builder.push(json!({
                "Type": "NodeMathBlock",
                "Children": [
                    {"Type": "NodeMathBlockOpenMarker"},
                    {"Type": "NodeMathBlockContent", "Data": code_tokens},
                    {"Type": "NodeMathBlockCloseMarker"},
                ],
            }));
        }
        "yaml-front-matter" => {
            builder.push(json!({
                "Type": "NodeYamlFrontMatter",
                "Children": [
                    {"Type": "NodeYamlFrontMatterOpenMarker"},
                    {"Type": "NodeYamlFrontMatterContent", "Data": code_tokens},
                    {"Type": "NodeYamlFrontMatterCloseMarker"},
                ],
            }));
        }
        "html-block" => {
            builder.push(json!({"Type": "NodeHTMLBlock", "Data": code_tokens}));
        }
        _ => {
            let marker = parent
                .and_then(|parent| dom.attr(parent, "data-marker"))
                .filter(|value| !value.is_empty())
                .unwrap_or("```")
                .to_string();
            let info = parent
                .map(|parent| code_block_info(dom, parent))
                .unwrap_or_default();
            let _ = options;
            builder.push(json!({
                "Type": "NodeCodeBlock",
                "IsFencedCodeBlock": true,
                "Children": [
                    {"Type": "NodeCodeBlockFenceOpenMarker", "Data": marker.clone()},
                    // CodeBlockInfo 是 []byte，JSON 里要 base64 编码，
                    // 直接写原串的话 Format 那边解码出来是乱码
                    {
                        "Type": "NodeCodeBlockFenceInfoMarker",
                        "CodeBlockInfo": base64_encode(info.as_bytes()),
                    },
                    {"Type": "NodeCodeBlockCode", "Data": code_tokens},
                    {"Type": "NodeCodeBlockFenceCloseMarker", "Data": marker},
                ],
            }));
        }
    }
}

/// 代码块的语言信息：Vditor 把 `<code class="language-go">` 放在 pre 里。
fn code_block_info(dom: &Dom, parent: NodeId) -> String {
    let Some(pre) = dom.first_child(parent) else {
        return String::new();
    };
    let Some(code) = dom.first_child(pre) else {
        return String::new();
    };
    dom.attr(code, "class")
        .and_then(|class| class.strip_prefix("language-"))
        .unwrap_or("")
        .to_string()
}

/// 标准 base64 编码（AST 里的 []byte 字段在 JSON 里都是 base64）。
pub(super) fn base64_encode(input: &[u8]) -> String {
    const TABLE: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
    for chunk in input.chunks(3) {
        let first = chunk[0] as u32;
        let second = *chunk.get(1).unwrap_or(&0) as u32;
        let third = *chunk.get(2).unwrap_or(&0) as u32;
        let triple = (first << 16) | (second << 8) | third;
        out.push(TABLE[(triple >> 18) as usize & 0x3f] as char);
        out.push(TABLE[(triple >> 12) as usize & 0x3f] as char);
        if chunk.len() > 1 {
            out.push(TABLE[(triple >> 6) as usize & 0x3f] as char);
        } else {
            out.push('=');
        }
        if chunk.len() > 2 {
            out.push(TABLE[triple as usize & 0x3f] as char);
        } else {
            out.push('=');
        }
    }
    out
}

/// 行内包装的三种类型。
#[derive(Clone, Copy, PartialEq, Eq)]
enum InlineKind {
    Emphasis,
    Strong,
    Strikethrough,
}

/// 对应 genASTByVditorDOM 里 em/i、strong/b、del/s 三段。
///
/// 三段的骨架完全一样，只是节点类型与标记名不同，所以合成一个函数。
fn gen_inline_wrapper(
    dom: &mut Dom,
    id: NodeId,
    builder: &mut AstBuilder,
    options: &RenderOptions,
    kind: InlineKind,
) {
    if dom.first_child(id).is_none() {
        return;
    }
    if dom.text_content(id).trim().is_empty() {
        return;
    }

    let attr_marker = dom.attr(id, "data-marker").unwrap_or("").to_string();
    let (node_type, marker, open_type, close_type) = match kind {
        InlineKind::Emphasis => {
            let marker = if attr_marker.is_empty() { "*".to_string() } else { attr_marker };
            let (open, close) = if marker == "_" {
                ("NodeEmU8eOpenMarker", "NodeEmU8eCloseMarker")
            } else {
                ("NodeEmA6kOpenMarker", "NodeEmA6kCloseMarker")
            };
            ("NodeEmphasis", marker, open, close)
        }
        InlineKind::Strong => {
            let marker = if attr_marker.is_empty() { "**".to_string() } else { attr_marker };
            let (open, close) = if marker == "__" {
                ("NodeStrongU8eOpenMarker", "NodeStrongU8eCloseMarker")
            } else {
                ("NodeStrongA6kOpenMarker", "NodeStrongA6kCloseMarker")
            };
            ("NodeStrong", marker, open, close)
        }
        InlineKind::Strikethrough => {
            let (open, close) = if attr_marker == "~" {
                ("NodeStrikethrough1OpenMarker", "NodeStrikethrough1CloseMarker")
            } else {
                ("NodeStrikethrough2OpenMarker", "NodeStrikethrough2CloseMarker")
            };
            ("NodeStrikethrough", attr_marker, open, close)
        }
    };

    // 首尾空格要挪到节点外面：* foo * 这种写法会让强调标记失效
    let first_child = dom.first_child(id).expect("上面判过非空");
    let leading_space = dom.kind(first_child) == NodeKind::Text
        && dom.nodes[first_child].data.starts_with(' ');
    let last_child = dom.children(id).last().copied().expect("上面判过非空");
    let trailing_space = dom.kind(last_child) == NodeKind::Text
        && dom.nodes[last_child].data.ends_with(' ')
        && first_child == last_child;
    if leading_space {
        let trimmed = dom.nodes[first_child].data.trim_start_matches(' ').to_string();
        dom.nodes[first_child].data = trimmed;
        builder.push(json!({"Type": "NodeText", "Data": " "}));
    }
    if trailing_space {
        let trimmed = dom.nodes[first_child].data.trim_end_matches(' ').to_string();
        dom.nodes[first_child].data = trimmed;
    }

    builder.enter(json!({
        "Type": node_type,
        // Go 的 Tokens 里存的是标签名（strong/em/del），表格列宽会把它算进去
        "Data": dom.tag(id).to_string(),
        "Children": [{"Type": open_type, "Data": marker.clone()}],
    }));
    for child in dom.children(id).to_vec() {
        gen_ast(dom, child, builder, options);
    }
    builder.push(json!({"Type": close_type, "Data": marker}));
    builder.leave();

    if trailing_space {
        builder.push(json!({"Type": "NodeText", "Data": " "}));
    }
}

/// 判断一个列表下面有没有任务项（li 里直接或隔一层 p 出现 checkbox）。
pub(super) fn list_has_task_item(dom: &Dom, id: NodeId) -> bool {
    fn has_input(dom: &Dom, id: NodeId) -> bool {
        for &child in dom.children(id) {
            if dom.kind(child) == NodeKind::Element {
                if dom.tag(child) == "input" {
                    return true;
                }
                if has_input(dom, child) {
                    return true;
                }
            }
        }
        false
    }
    dom.children(id).iter().any(|&child| {
        dom.kind(child) == NodeKind::Element
            && dom.tag(child) == "li"
            && (dom
                .children(child)
                .iter()
                .any(|&grand| dom.kind(grand) == NodeKind::Element && dom.tag(grand) == "input")
                || has_input(dom, child))
    })
}

// ---------- adjustVditorDOM ----------
//
// 对应 vditor_wysiwyg.go:175-234 那串结构修正。目前实现了前五步，
// 还没做的（adjustVditorDOMListTight0 / adjustVditorDOMListItemInP / removeCodeCode /
// adjustVditorDOMCodeA / adjustTag / mergeSameStrong / adjustTableCode / adjustMath /
// adjustNoscriptImg / adjustBlockInTable）在笔记里列着。

pub(super) fn adjust_vditor_dom(dom: &mut Dom, root: NodeId) {
    remove_empty_nodes(dom, root);
    remove_highlight_js_spans(dom, root);
    remove_wbr(dom, root);

    for child in dom.children(root).to_vec() {
        merge_vditor_dom_list(dom, child);
    }
    for child in dom.children(root).to_vec() {
        adjust_vditor_dom_list_tight(dom, child);
    }
    for child in dom.children(root).to_vec() {
        adjust_list_item_in_p(dom, child);
    }
    for child in dom.children(root).to_vec() {
        adjust_vditor_dom_list_list(dom, child);
    }
}

/// 对应 isInline：这些标签算行级，它们旁边的空白要保留。
fn is_inline(dom: &Dom, id: Option<NodeId>) -> bool {
    let Some(id) = id else {
        return false;
    };
    if dom.kind(id) != NodeKind::Element {
        // 文本/注释节点的 DataAtom 是 0，Go 那边算行级
        return true;
    }
    matches!(
        dom.tag(id),
        "code"
            | "strong"
            | "b"
            | "em"
            | "i"
            | "mark"
            | "sup"
            | "sub"
            | "del"
            | "s"
            | "strike"
            | "a"
            | "img"
            | "u"
            | "kbd"
            | "span"
    )
}

/// 对应 prefixSpaces：开头连续的半角空格或 nbsp。
fn prefix_spaces(text: &str) -> String {
    let mut out = String::new();
    for ch in text.chars() {
        if ch == ' ' || ch == ' ' {
            out.push(' ');
        } else {
            break;
        }
    }
    out
}

/// 对应 suffixSpaces：结尾连续的半角空格或 nbsp。
fn suffix_spaces(text: &str) -> String {
    let mut out = String::new();
    for ch in text.chars().rev() {
        if ch == ' ' || ch == ' ' {
            out.push(' ');
        } else {
            break;
        }
    }
    out
}

fn remove_empty_nodes(dom: &mut Dom, root: NodeId) {
    let mut empties: Vec<NodeId> = Vec::new();
    for child in dom.children(root).to_vec() {
        search_empty_nodes(dom, child, &mut empties);
    }
    for id in empties {
        dom.unlink(id);
    }
}

fn search_empty_nodes(dom: &mut Dom, id: NodeId, empties: &mut Vec<NodeId>) {
    const ZWSP: char = '​';
    const CARET: char = '‸';

    let kind = dom.kind(id);
    let tag = if kind == NodeKind::Element {
        dom.tag(id).to_string()
    } else {
        String::new()
    };

    if kind == NodeKind::Text || kind == NodeKind::Comment {
        let prev = dom.previous_sibling(id);
        let next = dom.next_sibling(id);
        let parent = dom.parent(id);
        if is_inline(dom, prev) || is_inline(dom, next) || is_inline(dom, parent) {
            // 前后是行级节点时保留这段空白
            if kind == NodeKind::Text
                && prev.is_some_and(|prev| dom.kind(prev) == NodeKind::Element && dom.tag(prev) == "strong")
            {
                // 前节点是加粗时去掉两头的 ZWSP
                let data = dom.nodes[id].data.trim_start_matches(ZWSP).to_string();
                let data = data.trim_end_matches(ZWSP).to_string();
                dom.nodes[id].data = data;
            }
        } else if kind == NodeKind::Text {
            // 注意：算出来的 data 只用来判空，**不能写回节点**。
            // Go 那边（vditor_wysiwyg.go:584-595）的 data 是个局部变量，
            // 写回去会把 `bar <br /> baz` 两边的空格吃掉。
            let mut data = dom.nodes[id].data.trim_matches(' ').to_string();
            while data.contains("\n\n") {
                data = data.replace("\n\n", "");
            }
            if data.is_empty() {
                empties.push(id);
                return;
            }
        }

        if let Some(parent) = dom.parent(id) {
            if dom.kind(parent) == NodeKind::Element
                && matches!(dom.tag(parent), "ol" | "ul" | "li")
            {
                let next_is_text_or_list = dom.next_sibling(id).is_none_or(|next| {
                    dom.kind(next) == NodeKind::Text
                        || (dom.kind(next) == NodeKind::Element && dom.tag(next) == "ul")
                });
                if next_is_text_or_list || dom.nodes[id].data.trim().is_empty() {
                    let trimmed = dom.nodes[id].data.trim_end_matches(['\n', '\t', ' ']).to_string();
                    dom.nodes[id].data = trimmed;
                }
            }
            if dom.kind(parent) == NodeKind::Element
                && matches!(dom.tag(parent), "table" | "thead" | "tbody" | "tr")
            {
                let trimmed = dom.nodes[id].data.trim().to_string();
                dom.nodes[id].data = trimmed;
            }
        }
        if dom.nodes[id].data.is_empty() {
            empties.push(id);
        }
        if kind == NodeKind::Comment {
            empties.push(id);
        }
        return;
    }

    if kind != NodeKind::Element {
        return;
    }

    if tag == "span" {
        // 行级标记节点的最后一个孩子是 br 时，把它挪到标记节点后面
        if let Some(last) = dom.children(id).last().copied() {
            if dom.kind(last) == NodeKind::Element && dom.tag(last) == "br" {
                dom.insert_after(id, last);
            }
        }
    } else if matches!(tag.as_str(), "strong" | "b" | "em" | "i" | "del" | "s" | "strike" | "mark") {
        if let Some(first) = dom.first_child(id) {
            if dom.kind(first) == NodeKind::Element && dom.tag(first) == "br" {
                empties.push(first);
            } else if dom.kind(first) == NodeKind::Text
                && !prefix_spaces(&dom.nodes[first].data).is_empty()
            {
                let data = format!("{ZWSP}{}", dom.nodes[first].data);
                dom.nodes[first].data = data;
            }
        }
        if let Some(last) = dom.children(id).last().copied() {
            if dom.kind(last) == NodeKind::Element && dom.tag(last) == "br" {
                empties.push(last);
            } else if dom.kind(last) == NodeKind::Text
                && !suffix_spaces(&dom.nodes[last].data).is_empty()
            {
                if let Some(first) = dom.first_child(id) {
                    let data = format!("{}{ZWSP}", dom.nodes[first].data);
                    dom.nodes[first].data = data;
                }
            }
        }
    }

    for child in dom.children(id).to_vec() {
        search_empty_nodes(dom, child, empties);
    }

    if tag == "ol" || tag == "ul" {
        if dom.attr(id, "data-type") == Some("footnotes-defs-ol") {
            return;
        }
        let first_grand = dom
            .first_child(id)
            .and_then(|first| dom.first_child(first));
        if let Some(first_grand) = first_grand {
            if !(dom.kind(first_grand) == NodeKind::Element && dom.tag(first_grand) == "input") {
                return;
            }
        }
        if dom.text_content(id).is_empty() {
            empties.push(id);
        }
    }
    let _ = CARET;
}

/// 对应 removeHighlightJSSpans：把 highlight.js 生成的 span 换成纯文本。
fn remove_highlight_js_spans(dom: &mut Dom, root: NodeId) {
    let mut spans: Vec<NodeId> = Vec::new();
    for child in dom.children(root).to_vec() {
        hljs_spans(dom, child, &mut spans);
    }
    for id in spans {
        dom.unlink(id);
    }
}

fn hljs_spans(dom: &mut Dom, id: NodeId, spans: &mut Vec<NodeId>) {
    if dom.kind(id) == NodeKind::Element
        && dom.tag(id) == "span"
        && dom.attr(id, "class").is_some_and(|class| class.starts_with("hljs-"))
    {
        spans.push(id);
        // 先把子树的文字原样插到它前面，再删掉它
        let text = dom.text_content(id);
        let node = dom.push_text(&text);
        dom.insert_before(id, node);
    }
    for child in dom.children(id).to_vec() {
        hljs_spans(dom, child, spans);
    }
}

/// 对应 removeWbr：只删带 data-v- 前缀属性的 wbr。
fn remove_wbr(dom: &mut Dom, root: NodeId) {
    let mut targets: Vec<NodeId> = Vec::new();
    for child in dom.children(root).to_vec() {
        search_wbr(dom, child, &mut targets);
    }
    for id in targets {
        dom.unlink(id);
    }
}

fn search_wbr(dom: &Dom, id: NodeId, targets: &mut Vec<NodeId>) {
    if dom.kind(id) == NodeKind::Element
        && dom.tag(id) == "wbr"
        && dom.nodes[id]
            .attrs
            .iter()
            .any(|(key, _)| key.starts_with("data-v-"))
    {
        targets.push(id);
    }
    for child in dom.children(id).to_vec() {
        search_wbr(dom, child, targets);
    }
}

/// 对应 mergeVditorDOMList0：相邻同类列表且后一个没有任何属性时并成一个。
fn merge_vditor_dom_list(dom: &mut Dom, id: NodeId) {
    if dom.kind(id) == NodeKind::Element && matches!(dom.tag(id), "ul" | "ol") {
        if let Some(next) = dom.next_sibling(id) {
            let same_tag = dom.kind(next) == NodeKind::Element && dom.tag(next) == dom.tag(id);
            if same_tag && dom.nodes[next].attrs.len() == 1 {
                for child in dom.children(next).to_vec() {
                    dom.append_child(id, child);
                }
                dom.unlink(next);
            }
        }
    }
    for child in dom.children(id).to_vec() {
        merge_vditor_dom_list(dom, child);
    }
}

/// 对应 adjustVditorDOMListList：浏览器生成的 ul.ul 要调成 ul.li.ul。
fn adjust_vditor_dom_list_list(dom: &mut Dom, id: NodeId) {
    if dom.kind(id) != NodeKind::Element {
        return;
    }
    let tag = dom.tag(id).to_string();
    if !matches!(tag.as_str(), "ul" | "ol" | "li") {
        return;
    }
    if tag == "ul" || tag == "ol" {
        if let Some(parent) = dom.parent(id) {
            if dom.kind(parent) == NodeKind::Element
                && matches!(dom.tag(parent), "ul" | "ol")
            {
                if let Some(previous) = dom.previous_sibling(id) {
                    dom.unlink(id);
                    dom.append_child(previous, id);
                }
            }
        }
    }
    for child in dom.children(id).to_vec() {
        adjust_vditor_dom_list_list(dom, child);
    }
}

/// 对应 vditorDOM2Md 里那段 ast.Walk 修正：
/// HTML、代码、行内数学这几类节点要把实体再解一次。
/// 把嵌在列表下的子列表挪进前一个列表项（对应 Go 的 ul.ul → ul.li.ul）。
fn fold_nested_lists(node: &mut Value) {
    let is_list = node.get("Type").and_then(Value::as_str) == Some("NodeList");
    if is_list {
        let Some(children) = node.get_mut("Children").and_then(Value::as_array_mut) else {
            return;
        };
        let mut index = 0;
        while index < children.len() {
            let nested = children[index].get("Type").and_then(Value::as_str) == Some("NodeList");
            if nested && index > 0 {
                let list = children.remove(index);
                let previous = &mut children[index - 1];
                if let Some(items) = previous.get_mut("Children").and_then(Value::as_array_mut) {
                    items.push(list);
                    continue;
                }
                children.insert(index, list);
                index += 1;
                continue;
            }
            index += 1;
        }
    }
    if let Some(children) = node.get_mut("Children").and_then(Value::as_array_mut) {
        for child in children.iter_mut() {
            fold_nested_lists(child);
        }
    }
}
pub(super) fn fixup_ast(node: &mut Value) {
    let node_type = node
        .get("Type")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    if matches!(
        node_type.as_str(),
        "NodeInlineHTML"
            | "NodeCodeSpan"
            | "NodeInlineMath"
            | "NodeHTMLBlock"
            | "NodeCodeBlockCode"
            | "NodeMathBlockContent"
    ) {
        if let Some(data) = node.get("Data").and_then(Value::as_str) {
            let unescaped = super::dom::unescape_entities(data);
            node["Data"] = json!(unescaped);
        }
    }
    if let Some(children) = node.get_mut("Children").and_then(Value::as_array_mut) {
        for child in children.iter_mut() {
            fixup_ast(child);
        }
    }
}

/// 取表格每一列的对齐方式：看表头第一行的每个单元格的 align 属性。
fn table_aligns(dom: &Dom, id: NodeId) -> Vec<u64> {
    let Some(thead) = dom.first_child(id) else {
        return Vec::new();
    };
    let Some(tr) = dom.first_child(thead) else {
        return Vec::new();
    };
    let mut aligns = Vec::new();
    for &cell in dom.children(tr) {
        aligns.push(match dom.attr(cell, "align").unwrap_or("") {
            "left" => 1,
            "center" => 2,
            "right" => 3,
            _ => 0,
        });
    }
    aligns
}

/// 对应 span 分支里取 codeTokens 的那两条规则。
fn span_code_tokens(dom: &Dom, id: NodeId) -> String {
    const ZWSP: char = '​';
    let Some(first) = dom.first_child(id) else {
        return String::new();
    };
    if dom.kind(first) == NodeKind::Text
        && dom.nodes[first].data.trim_matches(ZWSP).is_empty()
        && dom.attr(id, "style").unwrap_or("").is_empty()
        && dom.next_sibling(first).is_some()
    {
        // 首孩子是零宽空格时，内容在下一个兄弟的第一个孩子里
        if let Some(next) = dom.next_sibling(first) {
            if let Some(grand) = dom.first_child(next) {
                return dom.nodes[grand].data.clone();
            }
        }
    }
    if dom.kind(first) == NodeKind::Element && dom.tag(first) == "code" {
        if let Some(grand) = dom.first_child(first) {
            return dom.nodes[grand].data.clone();
        }
    }
    String::new()
}

/// 对应 adjustVditorDOMListTight0：给每个列表重新算 data-tight。
///
/// pre 里的列表是代码，不算。
fn adjust_vditor_dom_list_tight(dom: &mut Dom, id: NodeId) {
    if dom.kind(id) == NodeKind::Element && matches!(dom.tag(id), "ul" | "ol") {
        let in_pre = dom
            .parent(id)
            .is_some_and(|parent| dom.kind(parent) == NodeKind::Element && dom.tag(parent) == "pre");
        if !in_pre {
            let tight = is_tight_list(dom, id);
            dom.set_attr(id, "data-tight", tight);
        }
    }
    for child in dom.children(id).to_vec() {
        adjust_vditor_dom_list_tight(dom, child);
    }
}

/// 对应 isTightList：列表项下面的段落/引用/子列表/div 多于一个就算宽松。
fn is_tight_list(dom: &Dom, list: NodeId) -> &'static str {
    for &li in dom.children(list) {
        let mut sub_lists = 0usize;
        let mut sub_divs = 0usize;
        let mut sub_blockquotes = 0usize;
        let mut sub_paragraphs = 0usize;
        for &child in dom.children(li) {
            if dom.kind(child) != NodeKind::Element {
                continue;
            }
            match dom.tag(child) {
                "ul" | "ol" => sub_lists += 1,
                "div" => sub_divs += 1,
                "blockquote" => sub_blockquotes += 1,
                "p" => sub_paragraphs += 1,
                _ => {}
            }
        }
        if sub_paragraphs > 1 || sub_blockquotes > 1 || sub_divs > 1 || sub_lists > 1 {
            return "false";
        }
        if sub_paragraphs + sub_divs > 1
            || sub_paragraphs + sub_blockquotes > 1
            || sub_paragraphs + sub_lists > 1
        {
            return "false";
        }
    }
    "true"
}

/// 容器块：这些直接待在 li 下面，不用包 p。
fn is_container_block(tag: &str) -> bool {
    matches!(tag, "p" | "blockquote" | "ul" | "ol" | "div" | "table")
}

/// 对应 adjustVditorDOMListItemInP 里那段：li 下的行级内容要用 `<p>` 包起来。
///
/// Go 那边还有一条 `listItemEnter` 的分支（处理插入符位置），这里没做。
fn adjust_list_item_in_p(dom: &mut Dom, id: NodeId) {
    if dom.kind(id) == NodeKind::Element && dom.tag(id) == "li" {
        // li 换行时 id 会跟上一个是空的重复，重新生成一个
        // （对应 vditor_wysiwyg.go:747-757）。注意没有 id 时两边都是空串，
        // 也算「重复」——脚注定义块里那一排 li 就是靠这条拿到 id 的。
        if let Some(prev) = dom.previous_sibling(id) {
            if dom.attr(prev, "data-node-id") == dom.attr(id, "data-node-id") {
                let new_id = super::node_id::new_node_id();
                dom.set_attr(id, "data-node-id", &new_id);
            }
        }
        // 松散 li 换行时，第一个孩子的 id 会和上一个 li 最后一个孩子撞
        if let (Some(prev), Some(first)) = (dom.previous_sibling(id), dom.first_child(id)) {
            let first_id = dom.attr(first, "data-node-id").unwrap_or("").to_string();
            if !first_id.is_empty() {
                if let Some(prev_last) = dom.children(prev).last().copied() {
                    if dom.attr(prev_last, "data-node-id") == Some(first_id.as_str()) {
                        let new_id = super::node_id::new_node_id();
                        dom.set_attr(first, "data-node-id", &new_id);
                    }
                }
            }
        }

        let children = dom.children(id).to_vec();
        let mut run: Vec<NodeId> = Vec::new();
        for child in children {
            let is_element = dom.kind(child) == NodeKind::Element;
            let keep_going = !is_element || !is_container_block(dom.tag(child));
            if keep_going {
                run.push(child);
                continue;
            }
            if !run.is_empty() {
                wrap_in_paragraph(dom, id, &run);
                run.clear();
            }
        }
        if !run.is_empty() {
            wrap_in_paragraph(dom, id, &run);
        }
    }
    for child in dom.children(id).to_vec() {
        adjust_list_item_in_p(dom, child);
    }
}

/// 把一串兄弟节点包进新的 `<p>`，插在第一个节点前面。
fn wrap_in_paragraph(dom: &mut Dom, parent: NodeId, run: &[NodeId]) {
    let p = dom.push_element("p", Vec::new());
    dom.insert_before(run[0], p);
    for &node in run {
        dom.append_child(p, node);
    }
}
