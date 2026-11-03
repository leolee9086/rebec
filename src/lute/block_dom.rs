//! BlockDOM（思源 Protyle 的块级 DOM）→ Markdown。对应 Lute 的 protyle.go。
//!
//! 和 Vditor 那两条路的关键差别：BlockDOM 里所有行级样式都是 span[data-type=...]，
//! 不是 strong/em 这类原生标签。Go 那边靠 parse.SetTextMarkNode 把它们统一
//! 变成 NodeTextMark，再由 FormatRenderer.renderTextMark 原样写成 span。
//! 所以这条路上 AST 里几乎没有 NodeStrong/NodeEmphasis，跑不通 TextMark 就什么都出不来。
//!
//! 管线（BlockDOM2Tree，protyle.go:347-422）：
//! 1. 五行「换行 wbr 换行 斜杠 tag」换位（把插入符挪到标记外面）
//! 2. wbr 换成内部插入符 U+2038
//! 3. 首尾 ASCII 空格换成 &nbsp;（否则 HTML 解析会吃掉）
//! 4. 解析 HTML
//! 5. normalizeProtyleInlineCodeCaret / normalizeProtyleInlineCaretPlaceholders
//! 6. adjustVditorDOM（和 Vditor 那条路共用）
//! 7. 逐个子节点 genASTByBlockDOM
//! 8. 收尾：空白 nbsp 还原

use serde_json::{json, Value};

use super::dom::{parse_html, Dom, NodeId, NodeKind};
use super::options::RenderOptions;
use super::vditor_dom::{adjust_vditor_dom, AstBuilder};
use crate::md;

/// 内部插入符 U+2038。
const CARET: &str = "\u{2038}";
/// 零宽空格 U+200B。
const ZWSP: &str = "\u{200b}";
/// 零宽连接符 U+200D。
const ZWJ: &str = "\u{200d}";
/// 反引号。
const BACKTICK: &str = "\u{60}";
/// 围栏代码块标记。
const FENCE: &str = "\u{60}\u{60}\u{60}";
/// 换行在 IAL 值里的转义形式（思源的约定）。
const IAL_VAL_ESC_NEWLINE: &str = "<br />";

// ============================================================
// 入口
// ============================================================

/// 对应 lute.blockDOM2Md（protyle.go:1021-1025）：内部版。
///
/// 公开入口 BlockDOM2Md 额外做两件事（设 KeepEscaped、最后删 ZWSP），
/// 而 BlockDOM2HTML 走的是这个内部版——两者不能混用。
pub fn block_dom_to_md_inner(
    html: &str,
    parse_options: &md::Options,
    render_options: &RenderOptions,
) -> String {
    let tree = block_dom_to_tree(html, parse_options);
    block_dom_tree_to_md(&tree, render_options)
}

/// 对应 lute.BlockDOM2Md（protyle.go:244-255）：公开入口。
pub fn block_dom_to_md(
    html: &str,
    parse_options: &md::Options,
    render_options: &RenderOptions,
) -> String {
    // Kramdown 的文本标记保留 HTML 实体，保证再次解析时正文不会变成标签
    let mut options = parse_options.clone();
    options.keep_escaped = true;
    let markdown = block_dom_to_md_inner(html, &options, render_options);
    markdown.replace(ZWSP, "")
}

/// 对应 lute.blockDOMTree2Md（protyle.go:1027-1045）。
pub fn block_dom_tree_to_md(tree: &Value, render_options: &RenderOptions) -> String {
    // 这八个开关写死，不看外部配置——Protyle 导出必须长这样
    let mut options = render_options.clone();
    options.auto_space = false;
    options.fix_term_typo = false;
    options.kramdown_block_ial = true;
    options.kramdown_span_ial = true;
    options.keep_paragraph_beginning_space = true;
    options.protyle_wysiwyg = true;
    options.super_block = true;
    options.export_normalize_task_list_marker = false;
    super::format::FormatRenderer::new(&options).render(tree)
}

// ============================================================
// BlockDOM2Tree
// ============================================================

/// 对应 lute.BlockDOM2Tree（protyle.go:347-422）：HTML 转 AST。
pub fn block_dom_to_tree(html: &str, parse_options: &md::Options) -> Value {
    let mut source = html.to_string();

    // 1. 插入符前后换位：浏览器把 wbr 塞在标记里面时，实际位置在标记外面
    for tag in ["strong", "em", "s", "u", "span"] {
        source = source.replace(
            &format!("\n<wbr>\n</{tag}>"),
            &format!("</{tag}>\n<wbr>\n"),
        );
    }

    // 2. 前端插入符换成内部插入符
    source = source.replace("<wbr>", CARET);

    // 3. 首尾空格：HTML 解析会把纯空白节点吃掉，换成 &nbsp; 保住
    let start_spaces = source.chars().take_while(|c| *c == ' ').count();
    let end_spaces = source.chars().rev().take_while(|c| *c == ' ').count();
    let trimmed = source.trim().to_string();
    let mut padded = String::with_capacity(trimmed.len() + start_spaces * 6 + end_spaces * 6);
    for _ in 0..start_spaces {
        padded.push_str("&nbsp;");
    }
    padded.push_str(&trimmed);
    for _ in 0..end_spaces {
        padded.push_str("&nbsp;");
    }

    // 4. 结尾空白：不收掉的话 HTML 解析会产生冗余节点，生成一个空代码块
    while padded.ends_with("\t\n") {
        padded.truncate(padded.len() - 1);
    }
    while padded.ends_with("    \n") {
        padded.truncate(padded.len() - 4);
        padded.push('\n');
    }

    let (mut dom, root) = parse_html(&padded);

    // 5. 行内代码/标记容器里的插入符占位符
    let ids = dom.descendants(root);
    for id in ids {
        normalize_protyle_inline_code_caret(&mut dom, id);
    }
    let ids = dom.descendants(root);
    for id in ids {
        if is_protyle_inline_caret_container(&dom, id) {
            trim_protyle_inline_caret_placeholder(&mut dom, id);
        }
    }

    // 6. 结构修正（与 Vditor 那条路共用）
    adjust_vditor_dom(&mut dom, root);

    // 7. 逐个子节点生 AST
    let mut builder = AstBuilder::new();
    for child in dom.children(root).to_vec() {
        gen_ast_by_block_dom(&mut dom, child, &mut builder, parse_options);
    }
    let mut tree = builder.finish();

    // 8. 收尾：把 &nbsp; 变回普通空格
    fixup_block_dom_ast(&mut tree);
    tree
}

/// 对应 normalizeProtyleInlineCodeCaret（protyle.go:1047-1058）。
///
/// span 末尾的反引号是用户敲在行内元素末尾的，实际应该落在元素外面，
/// 否则会变成一个残缺的行内代码。
fn normalize_protyle_inline_code_caret(dom: &mut Dom, id: NodeId) {
    if dom.kind(id) != NodeKind::Element
        || dom.tag(id) != "span"
        || has_dom_class(dom, id, "callout-title")
    {
        return;
    }
    let Some(last) = dom.children(id).last().copied() else {
        return;
    };
    if dom.kind(last) != NodeKind::Text {
        return;
    }
    let suffix = format!("{BACKTICK}{CARET}");
    let data = dom.nodes[last].data.clone();
    if let Some(rest) = data.strip_suffix(&suffix) {
        dom.nodes[last].data = rest.to_string();
        let text = dom.push_text(&suffix);
        dom.insert_after(last, text);
    }
}

/// 对应 isProtyleInlineCaretContainer（protyle.go:1070-1084）。
fn is_protyle_inline_caret_container(dom: &Dom, id: NodeId) -> bool {
    if dom.kind(id) != NodeKind::Element {
        return false;
    }
    if matches!(dom.tag(id), "code" | "kbd") {
        return true;
    }
    if dom.tag(id) != "span" {
        return false;
    }
    dom.attr(id, "data-type")
        .unwrap_or("")
        .split_whitespace()
        .any(|typ| matches!(typ, "code" | "kbd" | "tag"))
}

/// 对应 trimProtyleInlineCaretPlaceholder（protyle.go:1086-1097）。
fn trim_protyle_inline_caret_placeholder(dom: &mut Dom, id: NodeId) {
    let Some(first) = dom.first_child(id) else {
        return;
    };
    if dom.kind(first) != NodeKind::Text {
        return;
    }
    for placeholder in [ZWSP, "\u{feff}", "\u{2060}"] {
        if let Some(rest) = dom.nodes[first].data.strip_prefix(placeholder) {
            dom.nodes[first].data = rest.to_string();
            return;
        }
    }
}

/// 对应 lute.MergeSameSpan（protyle.go:496-514）。
///
/// 相邻的两个同类型样式元素（加粗、强调、删除线、下划线）合成一个：
/// 把后一个的开闭标记去掉，内容并到前一个末尾。
fn merge_same_spans(children: &mut Vec<Value>) {
    let mut index = 0;
    while index + 1 < children.len() {
        let node_type = children[index]
            .get("Type")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        let same_type = matches!(
            node_type.as_str(),
            "NodeStrong" | "NodeEmphasis" | "NodeStrikethrough" | "NodeUnderline"
        ) && children[index + 1].get("Type").and_then(Value::as_str) == Some(node_type.as_str());
        if !same_type {
            index += 1;
            continue;
        }
        // 后一个的再后面跟着行级 IAL 时不能合并（IAL 只属于那一个）
        if children
            .get(index + 2)
            .and_then(|next| next.get("Type"))
            .and_then(Value::as_str)
            == Some("NodeKramdownSpanIAL")
        {
            index += 1;
            continue;
        }

        let mut moved: Vec<Value> = Vec::new();
        if let Some(next_children) = children[index + 1]
            .get_mut("Children")
            .and_then(Value::as_array_mut)
        {
            if next_children.len() >= 2 {
                next_children.remove(0); // 开标记
                next_children.pop(); // 闭标记
            }
            moved.append(next_children);
        }

        if let Some(current_children) = children[index]
            .get_mut("Children")
            .and_then(Value::as_array_mut)
        {
            // 插到自己的闭标记之前
            let insert_at = current_children.len().saturating_sub(1);
            for (offset, child) in moved.into_iter().enumerate() {
                current_children.insert(insert_at + offset, child);
            }
        }
        children.remove(index + 1);
    }
}

/// 对应 lute.MergeSameTextMark（protyle.go:424-494）。
///
/// Protyle 的 blockDOM 会把一段连续的加粗切成好几个 span[data-type=strong]，
/// 这里要把它们粘回去；中间夹着零宽空格或者行级 IAL 的情况也要处理。
fn merge_same_text_marks(children: &mut Vec<Value>) {
    let mut index = 0;
    while index < children.len() {
        if children[index].get("Type").and_then(Value::as_str) != Some("NodeTextMark") {
            index += 1;
            continue;
        }
        if index == 0 {
            index += 1;
            continue;
        }

        let mut merge_with_ial = false;
        let mut merge_with_zwsp = false;
        let previous_type = children[index - 1]
            .get("Type")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();

        if previous_type == "NodeKramdownSpanIAL" {
            // 前后各一个 IAL，且两个 IAL 内容一样，才隔着它们合并
            let next_is_ial = children
                .get(index + 1)
                .and_then(|next| next.get("Type"))
                .and_then(Value::as_str)
                == Some("NodeKramdownSpanIAL");
            if !next_is_ial || index < 2 {
                index += 1;
                continue;
            }
            if children[index - 1].get("Data") != children[index + 1].get("Data") {
                index += 1;
                continue;
            }
            if !is_same_text_mark_type(&children[index], &children[index - 2]) {
                index += 1;
                continue;
            }
            merge_with_ial = true;
        } else {
            let preview_text = children[index - 1]
                .get("Data")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            let is_blank_marker = previous_type == "NodeText"
                && !preview_text.contains('\u{3000}')
                && !preview_text.contains(' ')
                && !preview_text.contains('\n')
                && !preview_text.contains('\t')
                && preview_text.replace(ZWSP, "").replace(CARET, "").trim().is_empty()
                && index >= 2
                && is_same_text_mark_type(&children[index], &children[index - 2]);
            if is_blank_marker {
                // 相邻标签之间没有插入符时不跨零宽空格合并（siyuan#18191）
                let text_mark_type = children[index]
                    .get("TextMarkType")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                if !text_mark_type.contains("tag") || preview_text.contains(CARET) {
                    merge_with_zwsp = true;
                } else {
                    index += 1;
                    continue;
                }
            } else if previous_type != "NodeTextMark"
                || !is_same_text_mark_type(&children[index], &children[index - 1])
            {
                index += 1;
                continue;
            }
        }

        // 只有这几种类型允许合并，出现别的就不动
        let text_mark_type = children[index]
            .get("TextMarkType")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        let allowed = [
            "code",
            "em",
            "strong",
            "s",
            "mark",
            "u",
            "sub",
            "sup",
            "kbd",
            "text",
            "tag",
            "block-ref",
            "a",
            "inline-memo",
        ];
        if !text_mark_type.split(' ').all(|typ| allowed.contains(&typ)) {
            index += 1;
            continue;
        }

        let content = children[index]
            .get("TextMarkTextContent")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();

        if merge_with_ial || merge_with_zwsp {
            let head = children[index - 2]
                .get("TextMarkTextContent")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            let previous_text = children[index - 1]
                .get("Data")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            let mut merged = head;
            if previous_text.contains(CARET) {
                merged.push_str(CARET);
            }
            merged.push_str(&content);
            children[index]["TextMarkTextContent"] = json!(merged);
            children.remove(index - 2);
            children.remove(index - 2);
            index -= 2;
        } else {
            let head = children[index - 1]
                .get("TextMarkTextContent")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            children[index]["TextMarkTextContent"] = json!(format!("{head}{content}"));
            children.remove(index - 1);
            index -= 1;
        }

        sort_text_mark_types(&mut children[index]);
    }
}

/// 对应 ast.Node.IsSameTextMarkType（ast/node.go:456-492）。
fn is_same_text_mark_type(left: &Value, right: &Value) -> bool {
    let left_type = left.get("TextMarkType").and_then(Value::as_str).unwrap_or("");
    let right_type = right.get("TextMarkType").and_then(Value::as_str).unwrap_or("");
    if left_type.is_empty() || right_type.is_empty() {
        return false;
    }
    if left.get("TextMarkFlashcardOcclusionID") != right.get("TextMarkFlashcardOcclusionID") {
        return false;
    }
    let mut left_types: Vec<&str> = left_type.split(' ').collect();
    let mut right_types: Vec<&str> = right_type.split(' ').collect();
    if left_types.len() != right_types.len() {
        return false;
    }
    left_types.sort_unstable();
    right_types.sort_unstable();
    for (a, b) in left_types.iter().zip(right_types.iter()) {
        if a != b {
            return false;
        }
        match *a {
            "block-ref" => {
                if left.get("TextMarkBlockRefID") != right.get("TextMarkBlockRefID") {
                    return false;
                }
            }
            "a" => {
                if left.get("TextMarkAHref") != right.get("TextMarkAHref")
                    || left.get("TextMarkATitle") != right.get("TextMarkATitle")
                {
                    return false;
                }
            }
            "inline-memo" => {
                if left.get("TextMarkInlineMemoContent")
                    != right.get("TextMarkInlineMemoContent")
                {
                    return false;
                }
            }
            _ => {}
        }
    }
    true
}

/// 对应 ast.Node.SortTextMarkDataTypes（ast/node.go:494-502）。
fn sort_text_mark_types(node: &mut Value) {
    let content = node
        .get("TextMarkTextContent")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    if content.is_empty() {
        return;
    }
    let mut types: Vec<&str> = node
        .get("TextMarkType")
        .and_then(Value::as_str)
        .unwrap_or("")
        .split(' ')
        .collect();
    types.sort_unstable();
    node["TextMarkType"] = json!(types.join(" "));
}

/// 对应 BlockDOM2Tree 收尾的那个 ast.Walk（protyle.go:401-420）。
fn fixup_block_dom_ast(node: &mut Value) {
    if let Some(children) = node.get_mut("Children").and_then(Value::as_array_mut) {
        for child in children.iter_mut() {
            fixup_block_dom_ast(child);
        }
        // 相邻的同类节点要合并：Protyle 会把一段连续的加粗拆成很多个 span
        merge_same_spans(children);
        merge_same_text_marks(children);
    }
    // NodeText 里的 &nbsp; 还原成普通空格（第 3 步加进去的那些）
    if node.get("Type").and_then(Value::as_str) == Some("NodeText") {
        if let Some(data) = node.get("Data").and_then(Value::as_str) {
            if data.contains('\u{a0}') {
                node["Data"] = json!(data.replace('\u{a0}', " "));
            }
        }
    }
}

// ============================================================
// DOM 小工具
// ============================================================

/// 对应 hasDOMClass（protyle_tabs.go:38-45）：class 属性按空格切开后逐项比较。
fn has_dom_class(dom: &Dom, id: NodeId, name: &str) -> bool {
    dom.attr(id, "class")
        .unwrap_or("")
        .split_whitespace()
        .any(|class| class == name)
}

/// 对应 lute.parentIs：沿祖先链找标签。
fn parent_is(dom: &Dom, id: NodeId, tags: &[&str]) -> bool {
    let mut current = dom.parent(id);
    while let Some(parent) = current {
        if dom.kind(parent) == NodeKind::Element && tags.contains(&dom.tag(parent)) {
            return true;
        }
        current = dom.parent(parent);
    }
    false
}

/// 对应 lute.domChild：递归找第一个指定标签。
fn dom_child(dom: &Dom, id: NodeId, tag: &str) -> Option<NodeId> {
    let mut stack = vec![id];
    while let Some(current) = stack.pop() {
        for &child in dom.children(current) {
            if dom.kind(child) == NodeKind::Element && dom.tag(child) == tag {
                return Some(child);
            }
            stack.push(child);
        }
    }
    None
}

/// 对应 util.DomChildByTypeAndClass：递归找第一个「标签对、class 含指定值」的节点。
fn dom_child_by_type_and_class(dom: &Dom, id: NodeId, tag: &str, class: &str) -> Option<NodeId> {
    let mut stack = vec![id];
    while let Some(current) = stack.pop() {
        for &child in dom.children(current) {
            if dom.kind(child) == NodeKind::Element
                && dom.tag(child) == tag
                && dom.attr(child, "class").unwrap_or("").contains(class)
            {
                return Some(child);
            }
            stack.push(child);
        }
    }
    None
}

/// 对应 directDOMChildByClass：只找直接子节点。
fn direct_dom_child_by_class(dom: &Dom, id: NodeId, class: &str) -> Option<NodeId> {
    dom.children(id)
        .iter()
        .copied()
        .find(|&child| has_dom_class(dom, child, class))
}

/// 对应 lute.isCaret（vditor_wysiwyg.go:1966-1978）。
fn is_caret(dom: &Dom, id: NodeId) -> (bool, bool) {
    let text = dom.dom_text(id);
    let trimmed = text.trim();
    // 只有插入符（可能夹着零宽空格）才算
    if trimmed.is_empty() && text.len() > 1 && text.contains(CARET) {
        return (true, false);
    }
    let caret_only =
        text == CARET || text == format!("{ZWSP}{CARET}") || text == format!("{CARET}{ZWSP}");
    let mut empty = text.is_empty() || text == ZWSP;
    // 有 data-content 的节点（公式、代码块）不算空
    if !dom.attr(id, "data-content").unwrap_or("").is_empty() {
        empty = false;
    }
    (caret_only, empty)
}

/// 对应 util.DomCustomAttrs：取所有 custom- 前缀的属性。
fn dom_custom_attrs(dom: &Dom, id: NodeId) -> Vec<(String, String)> {
    dom.nodes[id]
        .attrs
        .iter()
        .filter(|(key, _)| key.starts_with("custom-"))
        .cloned()
        .collect()
}

// ============================================================
// 块级 IAL
// ============================================================

/// 有序的键值表，对应 Go 的 [][]string（KramdownIAL）。
///
/// 顺序要紧：渲染出来是 {: a="1" b="2"}，顺序一变就对不上基准。
#[derive(Default)]
struct Ial {
    items: Vec<(String, String)>,
}

impl Ial {
    fn set(&mut self, key: &str, value: &str) {
        if let Some(item) = self.items.iter_mut().find(|(k, _)| k == key) {
            item.1 = value.to_string();
            return;
        }
        self.items.push((key.to_string(), value.to_string()));
    }

    fn tokens(&self) -> String {
        let mut out = String::from("{: ");
        for (index, (key, value)) in self.items.iter().enumerate() {
            out.push_str(key);
            out.push_str("=\"");
            out.push_str(value);
            out.push('\"');
            if index + 1 < self.items.len() {
                out.push(' ');
            }
        }
        out.push('}');
        out
    }
}

/// 对应 lute.setBlockIAL（protyle.go:2506-2644）。
///
/// 只挑固定那几个块属性，其余（data-type、class 之类）不进 IAL。
fn set_block_ial(dom: &Dom, id: NodeId, node_id: &str) -> Ial {
    let mut ial = Ial::default();
    ial.set("id", node_id);

    for name in [
        "tabs-active-id",
        "tabs-position",
        "tabs-title",
        "tabs-placeholder",
        "tabs-task",
    ] {
        if let Some(value) = dom.attr(id, name).filter(|v| !v.is_empty()) {
            ial.set(name, &super::html::escape_attr_val(value));
        }
    }

    // 这几个 Go 直接塞，不做实体解码
    for name in [
        "caption",
        "icon",
        "refcount",
        "av-names",
        "fold",
        "heading-fold",
        "parent-fold",
        "updated",
        "linewrap",
        "ligatures",
        "linenumber",
        "breadcrumb",
    ] {
        if let Some(value) = dom.attr(id, name).filter(|v| !v.is_empty()) {
            ial.set(name, value);
        }
    }

    // 这几个先解实体，style 还要规整空白
    for name in [
        "bookmark",
        "name",
        "memo",
        "alias",
        "data-export-md",
        "data-export-html",
    ] {
        if let Some(value) = dom.attr(id, name).filter(|v| !v.is_empty()) {
            ial.set(name, &super::dom::unescape_entities(value));
        }
    }
    if let Some(style) = dom.attr(id, "style").filter(|v| !v.is_empty()) {
        ial.set("style", &style_value(&super::dom::unescape_entities(style)));
    }

    // 自定义属性
    for (key, value) in dom_custom_attrs(dom, id) {
        ial.set(&key, &super::dom::unescape_entities(&value));
    }

    // 表格的列宽藏在 colgroup 里，用竖线连起来
    if dom.attr(id, "data-type").unwrap_or("") == "NodeTable" {
        if let Some(colgroup) = dom_child(dom, id, "colgroup") {
            let mut parts: Vec<String> = Vec::new();
            for &col in dom.children(colgroup) {
                parts.push(dom.attr(col, "style").unwrap_or("").to_string());
            }
            ial.set("colgroup", &parts.join("|"));
        }
    }

    ial
}

/// 对应 parse.StyleValue：压掉换行、合并连续空白。
fn style_value(style: &str) -> String {
    style
        .trim()
        .replace('\n', "")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// 对应 html.EscapeAttrVal。
fn escape_attr_val(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('"', "&quot;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

/// 把 IAL 写进节点的 Properties（rebec 用它表示 Go 的 KramdownIAL）。
fn attach_properties(node: &mut Value, ial: &Ial) {
    let mut props = serde_json::Map::new();
    for (key, value) in &ial.items {
        props.insert(key.clone(), json!(value));
    }
    node["Properties"] = Value::Object(props);
}

// ============================================================
// genASTByBlockDOM
// ============================================================

/// 对应 genASTByBlockDOM（protyle.go:1190-1643）。
///
/// 外层多做两件事：挡掉纯装饰节点；处理块级 IAL 的 defer 语义
/// （Go 用 defer 把 IAL 挂到父级，Rust 只能在函数末尾补挂）。
fn gen_ast_by_block_dom(
    dom: &mut Dom,
    id: NodeId,
    builder: &mut AstBuilder,
    options: &md::Options,
) {
    let class = dom.attr(id, "class").unwrap_or("").to_string();

    // 自定义 DOM，建树时整棵丢掉
    if class.contains("protyle-custom") {
        return;
    }

    // 一批纯装饰节点：属性面板、提示块信息、页签信息、复制按钮、
    // 超级块拖拽条、行号栏、highlight.js 生成的 span
    if class == "protyle-attr"
        || class == "callout-info"
        || has_dom_class(dom, id, "tab-item-info")
        || class.contains("__copy")
        || class.contains("sb__resize")
        || class.contains("protyle-linenumber__rows")
        || class.contains("hljs")
    {
        return;
    }

    // 自旋过程中挂上去的占位节点
    if dom.attr(id, "spin") == Some("1") {
        return;
    }

    // 代码块的语言栏、任务列表的复选框：都挂在「动作区」这个 div 里
    if class.contains("protyle-action") {
        gen_ast_protyle_action(dom, id, builder);
        return;
    }

    // 可编辑区：行内内容全在 contenteditable 的 div 里
    if dom.attr(id, "contenteditable") == Some("true") {
        gen_ast_contenteditable(dom, id, builder, options);
        return;
    }

    let data_type = dom.attr(id, "data-type").unwrap_or("").to_string();
    let node_id = dom.attr(id, "data-node-id").unwrap_or("").to_string();

    // 有 data-node-id 且不在表格里，才有块级 IAL
    let ial = if !node_id.is_empty() && !parent_is(dom, id, &["table"]) {
        Some(set_block_ial(dom, id, &node_id))
    } else {
        None
    };

    let mut entered = false;
    let descend = gen_ast_block_descend(dom, id, builder, options, &data_type, &mut entered);

    if descend {
        for child in dom.children(id).to_vec() {
            gen_ast_by_block_dom(dom, child, builder, options);
        }
        // 收尾标记：Go 在 defer ParentTip 之前 append，所以还在块自己里面
        match data_type.as_str() {
            "NodeSuperBlock" => builder.push(leaf("NodeSuperBlockCloseMarker")),
            "NodeCodeBlock" => builder.push(leaf_data("NodeCodeBlockFenceCloseMarker", FENCE)),
            _ => {}
        }
    }

    // 对应 defer tree.Context.ParentTip()
    if entered {
        builder.leave();
    }

    // 对应 defer tree.Context.TipAppendChild(ial)：此刻 Tip 已经回到父级。
    // 还要把同一份 IAL 写到块节点自己的 Properties 上——格式化渲染器是先看
    // 节点有没有属性、再看后面跟没跟 IAL 节点，两处都得有才输出。
    if let Some(ial) = ial {
        if let Some(last) = builder.tip_last_child_mut() {
            attach_properties(last, &ial);
        }
        builder.push(json!({"Type": "NodeKramdownBlockIAL", "Data": ial.tokens()}));
    }
}

/// 对应 genASTByBlockDOM 里 class 含 protyle-action 的那一段（protyle.go:1210-1245）。
///
/// 代码块的语言和正文、任务列表的勾选框都从这里出来。
fn gen_ast_protyle_action(dom: &mut Dom, id: NodeId, builder: &mut AstBuilder) {
    match builder.tip_type() {
        "NodeCodeBlock" => {
            // 语言：protyle-action__language 的第一个孩子
            let language = dom
                .first_child(id)
                .and_then(|language_node| dom.first_child(language_node))
                .map(|text| dom.nodes[text].data.clone())
                .unwrap_or_default();
            builder.push(json!({
                "Type": "NodeCodeBlockFenceInfoMarker",
                "CodeBlockInfo": super::vditor_dom::base64_encode(language.as_bytes()),
            }));

            // 正文：动作区下一个兄弟的最后一个孩子（protyle-content > div）
            let code = dom
                .next_sibling(id)
                .and_then(|content| dom.children(content).last().copied())
                .map(|div| dom.dom_text(div))
                .unwrap_or_default();

            let mut code = code;
            let tail = format!("\n\n{CARET}");
            if let Some(head) = code.clone().strip_suffix(&tail) {
                code = format!("{head}\n{CARET}\n");
            }

            // 正文里的围栏反引号要加零宽连接符，否则会被当成收尾围栏
            let mut out = String::new();
            let lines: Vec<&str> = code.split('\n').collect();
            for (index, line) in lines.iter().enumerate() {
                let mut line = line.to_string();
                if line.contains(FENCE) {
                    line = line.replace(&format!("{ZWJ}{FENCE}"), FENCE);
                    line = line.replace(FENCE, &format!("{ZWJ}{FENCE}"));
                }
                out.push_str(&line);
                if index + 1 < lines.len() {
                    out.push('\n');
                }
            }
            builder.push(json!({"Type": "NodeCodeBlockCode", "Data": out}));
        }
        "NodeListItem" | "NodeMindmapItem" => {
            let typ = builder
                .tip_mut()
                .get("ListData")
                .and_then(|data| data.get("Typ"))
                .and_then(Value::as_u64)
                .unwrap_or(0);
            if typ == 3 {
                // 任务列表：勾选状态在父节点的 class / data-task 上
                let parent = dom.parent(id);
                let checked = parent.is_some_and(|p| {
                    dom.attr(p, "class")
                        .unwrap_or("")
                        .contains("protyle-task--done")
                });
                let data_task = parent
                    .and_then(|p| dom.attr(p, "data-task"))
                    .unwrap_or("")
                    .to_string();
                let mut marker = json!({"Type": "NodeTaskListItemMarker", "Children": []});
                revive_from_data_task(&mut marker, &data_task, checked);
                builder.push(marker);
            }
        }
        _ => {}
    }
}

/// 对应 ast.Node.ReviveFromDataTask（ast/node.go:182-192）加 ReviveFromMarker。
fn revive_from_data_task(node: &mut Value, data_task: &str, checked: bool) {
    let marker = if data_task.chars().count() == 1 {
        data_task.chars().next().unwrap_or(' ')
    } else if checked {
        'X'
    } else {
        ' '
    };
    node["Data"] = json!(marker.to_string());
}

/// data-type 分派（protyle.go:1263-1630）。
///
/// 返回 true 表示「还要继续走子节点」。entered 通过参数带出：Go 用 defer 出栈，
/// 这里由调用方统一收尾，所以得知道这个分支有没有进过栈。
fn gen_ast_block_descend(
    dom: &mut Dom,
    id: NodeId,
    builder: &mut AstBuilder,
    options: &md::Options,
    data_type: &str,
    entered: &mut bool,
) -> bool {
    match data_type {
        // 页签容器 / 页签项
        "NodeTabs" | "NodeTabItem" => {
            let mut node = node_of(data_type);
            if data_type == "NodeTabItem" {
                if let Some(info) = direct_dom_child_by_class(dom, id, "tab-item-info") {
                    if let Some(title) = direct_dom_child_by_class(dom, info, "tab-item-title") {
                        node["TabItemTitle"] = json!(tab_title_markdown(dom, title, options));
                    }
                }
            }
            builder.enter(node);
            *entered = true;

            // 页签标题那个段落要单独生成一次（它在 tab-item-info 里，不在正文里）
            if data_type == "NodeTabItem" {
                if let Some(info) = direct_dom_child_by_class(dom, id, "tab-item-info") {
                    for child in dom.children(info).to_vec() {
                        if dom.attr(child, "data-type") == Some("NodeParagraph")
                            && dom.attr(child, "tabs-title") == Some("true")
                        {
                            gen_ast_by_block_dom(dom, child, builder, options);
                            break;
                        }
                    }
                }
            }
            true
        }

        // 嵌入块
        "NodeBlockQueryEmbed" => {
            // 嵌入块里带换行的 SQL 会被浏览器拆成段落，这里拼回去
            let content = dom
                .attr(id, "data-content")
                .unwrap_or("")
                .replace('\n', IAL_VAL_ESC_NEWLINE);
            let node = json!({
                "Type": "NodeBlockQueryEmbed",
                "Children": [
                    {"Type": "NodeOpenBrace"},
                    {"Type": "NodeOpenBrace"},
                    {"Type": "NodeBlockQueryEmbedScript", "Data": content},
                    {"Type": "NodeCloseBrace"},
                    {"Type": "NodeCloseBrace"},
                ],
            });
            builder.push(node);
            false
        }

        // 表格：整棵表交给 genASTContenteditable 处理
        "NodeTable" => {
            gen_table(dom, id, builder, options);
            false
        }

        "NodeParagraph" => {
            builder.enter(node_of("NodeParagraph"));
            *entered = true;
            true
        }

        "NodeHeading" => {
            gen_heading(dom, id, builder);
            *entered = true;
            true
        }

        "NodeBlockquote" => {
            let content = dom.dom_text(id).trim().to_string();
            if content == CARET {
                // 空的引用块里先垫一个插入符文本，否则块会消失
                builder.push(text_node(&content));
            }
            let mut node = node_of("NodeBlockquote");
            if let Some(children) = node.get_mut("Children").and_then(Value::as_array_mut) {
                children.push(leaf_data("NodeBlockquoteMarker", ">"));
            }
            builder.enter(node);
            *entered = true;
            true
        }

        "NodeList" | "NodeMindmap" => {
            let marker = dom.attr(id, "data-marker").unwrap_or("").to_string();
            let mut list_data = json!({});
            match dom.attr(id, "data-subtype").unwrap_or("") {
                "u" => list_data["Typ"] = json!(0),
                "o" => list_data["Typ"] = json!(1),
                "t" => list_data["Typ"] = json!(3),
                _ => {}
            }
            list_data["Marker"] = json!(super::vditor_dom::base64_encode(marker.as_bytes()));
            let mut node = node_of(data_type);
            node["ListData"] = list_data;
            builder.enter(node);
            *entered = true;
            true
        }

        "NodeListItem" | "NodeMindmapItem" => {
            gen_list_item_block(dom, id, builder, data_type, entered);
            true
        }

        "NodeGitConflict" => {
            builder.enter(node_of("NodeGitConflict"));
            *entered = true;
            true
        }

        "NodeSuperBlock" => {
            let layout = dom.attr(id, "data-sb-layout").unwrap_or("").to_string();
            let mut node = node_of("NodeSuperBlock");
            if let Some(children) = node.get_mut("Children").and_then(Value::as_array_mut) {
                children.push(leaf("NodeSuperBlockOpenMarker"));
                children.push(leaf_data("NodeSuperBlockLayoutMarker", &layout));
            }
            builder.enter(node);
            *entered = true;
            true
        }

        "NodeMathBlock" => {
            let content = dom.attr(id, "data-content").unwrap_or("").to_string();
            let node = json!({
                "Type": "NodeMathBlock",
                "Children": [
                    {"Type": "NodeMathBlockOpenMarker"},
                    {"Type": "NodeMathBlockContent", "Data": content},
                    {"Type": "NodeMathBlockCloseMarker"},
                ],
            });
            builder.push(node);
            false
        }

        "NodeCodeBlock" => gen_code_block(dom, id, builder, entered),

        "NodeHTMLBlock" => {
            // 结构：div > [图标栏, div > div[data-content], 预览]
            let content = dom
                .children(id)
                .get(1)
                .and_then(|wrapper| dom.first_child(*wrapper))
                .and_then(|inner| dom.attr(inner, "data-content"))
                .unwrap_or("")
                .to_string();
            builder.push(json!({"Type": "NodeHTMLBlock", "Data": content}));
            false
        }

        "NodeYamlFrontMatter" => {
            builder.enter(node_of("NodeYamlFrontMatter"));
            *entered = true;
            true
        }

        "NodeThematicBreak" => {
            builder.push(leaf("NodeThematicBreak"));
            false
        }

        "NodeIFrame" => gen_media_block(dom, id, builder, "NodeIFrame", "iframe"),
        "NodeWidget" => gen_media_block(dom, id, builder, "NodeWidget", "iframe"),
        "NodeVideo" => gen_media_block(dom, id, builder, "NodeVideo", "video"),
        "NodeAudio" => gen_media_block(dom, id, builder, "NodeAudio", "audio"),

        "NodeAttributeView" => {
            let mut av_id = dom.attr(id, "data-av-id").unwrap_or("").to_string();
            if av_id.is_empty() {
                av_id = super::node_id::new_node_id();
            }
            let av_type = dom.attr(id, "data-av-type").unwrap_or("").to_string();
            builder.push(json!({
                "Type": "NodeAttributeView",
                "AttributeViewID": av_id,
                "AttributeViewType": av_type,
            }));
            false
        }

        "NodeCustomBlock" => {
            let info = dom.attr(id, "data-info").unwrap_or("").to_string();
            let content = dom.attr(id, "data-content").unwrap_or("").to_string();
            builder.push(json!({
                "Type": "NodeCustomBlock",
                "CustomBlockInfo": info,
                "Data": content,
            }));
            false
        }

        "NodeCallout" => {
            gen_callout(dom, id, builder, options);
            *entered = true;
            true
        }

        _ => gen_ast_block_default(dom, id, builder, options),
    }
}

/// 对应 genASTByBlockDOM 的 default 分支（protyle.go:1593-1629）。
fn gen_ast_block_default(
    dom: &mut Dom,
    id: NodeId,
    builder: &mut AstBuilder,
    options: &md::Options,
) -> bool {
    // 这两个类是容器，自己不出节点，直接走孩子
    if has_dom_class(dom, id, "callout-content") || has_dom_class(dom, id, "tab-item-content") {
        return true;
    }

    let is_element = dom.kind(id) == NodeKind::Element;

    if !is_element {
        // 文本 / 注释节点：落到行级处理
        if builder.tip_type() == "NodeDocument" {
            builder.enter(node_of("NodeParagraph"));
            gen_ast_contenteditable(dom, id, builder, options);
            builder.leave();
            return false;
        }
        gen_ast_contenteditable(dom, id, builder, options);
        return false;
    }

    let tag = dom.tag(id).to_string();

    // 未知标签排在最前面判断，和 Go 的 switch 顺序一致（case 0 在 case u/code/... 之前）
    if !is_standard_tag(&tag) {
        if builder.tip_type() == "NodeDocument" {
            builder.enter(node_of("NodeParagraph"));
            gen_ast_contenteditable(dom, id, builder, options);
            builder.leave();
            return false;
        }
        gen_ast_contenteditable(dom, id, builder, options);
        return false;
    }

    if matches!(
        tag.as_str(),
        "u" | "code" | "strong" | "em" | "kbd" | "mark" | "s" | "sub" | "sup" | "span"
    ) {
        if builder.tip_type() == "NodeDocument" {
            builder.enter(node_of("NodeParagraph"));
            gen_ast_contenteditable(dom, id, builder, options);
            builder.leave();
            return false;
        }
        gen_ast_contenteditable(dom, id, builder, options);
        return false;
    }

    // 列表项里的勾选框
    if builder.tip_type() == "NodeListItem" && tag == "input" {
        let data_task = dom.attr(id, "data-task").unwrap_or("").to_string();
        let has_checked = dom.nodes[id].attrs.iter().any(|(key, _)| key == "checked");
        let mut marker = json!({"Type": "NodeTaskListItemMarker", "Children": []});
        revive_from_data_task(&mut marker, &data_task, has_checked);
        builder.push(marker);
        return false;
    }

    // 其余一律当行内 HTML 原样保留
    builder.push(json!({"Type": "NodeInlineHTML", "Data": dom.to_html(id)}));
    false
}

/// 表格块（protyle.go:1299-1368）。
fn gen_table(dom: &mut Dom, id: NodeId, builder: &mut AstBuilder, options: &md::Options) {
    // 空表格降级成段落
    let Some(table_div) = dom.first_child(id) else {
        builder.enter(node_of("NodeParagraph"));
        builder.leave();
        return;
    };
    // 表格里套表格：取纯文本
    if parent_is(dom, id, &["table"]) {
        builder.push(json!({
            "Type": "NodeParagraph",
            "Data": dom.dom_text(id).trim().to_string(),
        }));
        return;
    }

    let Some(table) = dom_child(dom, table_div, "table") else {
        builder.enter(node_of("NodeParagraph"));
        builder.leave();
        return;
    };
    let head_row = dom_child(dom, table, "thead").and_then(|thead| dom.first_child(thead));
    let Some(head_row) = head_row.filter(|row| dom.first_child(*row).is_some()) else {
        builder.enter(node_of("NodeParagraph"));
        builder.leave();
        return;
    };

    let mut aligns: Vec<u64> = Vec::new();
    for &th in dom.children(head_row) {
        aligns.push(match dom.attr(th, "align").unwrap_or("") {
            "left" => 1,
            "center" => 2,
            "right" => 3,
            _ => 0,
        });
    }

    // caption 是表格块上的属性，HTML 里的 caption 要去掉（它的内容已经进 AST 了）
    let caption = dom.attr(id, "caption").unwrap_or("").to_string();
    if !caption.is_empty() {
        if let Some(caption_node) = dom
            .first_child(table)
            .filter(|&first| dom.tag(first) == "caption")
        {
            dom.unlink(caption_node);
        }
    }

    let mut node = node_of("NodeTable");
    node["TableAligns"] = json!(aligns);
    builder.enter(node);
    // 表格内容一律走可编辑区那套（thead/tbody/tr/td）
    gen_ast_contenteditable(dom, table, builder, options);
    builder.leave();
}

/// 标题块（protyle.go:1374-1403）。
fn gen_heading(dom: &mut Dom, id: NodeId, builder: &mut AstBuilder) {
    let text = dom.dom_text(id);

    // 表格单元格里的标题只是个带井号的段落
    if parent_is(dom, id, &["table"]) {
        let mut tokens = text.trim().to_string();
        while let Some(rest) = tokens.strip_prefix('#') {
            tokens = rest.to_string();
        }
        builder.push(json!({"Type": "NodeHeading", "Data": tokens}));
        return;
    }

    let mut level: u64 = dom
        .attr(id, "data-subtype")
        .unwrap_or("h1")
        .chars()
        .skip(1)
        .collect::<String>()
        .parse()
        .unwrap_or(1);

    let stripped = text.strip_prefix(' ').unwrap_or(&text).to_string();
    if stripped.starts_with('#') {
        // 允许用井号直接改标题级别（siyuan#7924）
        if let Some(index) = stripped
            .find(&format!(" {CARET}"))
            .filter(|index| *index > 0)
        {
            let head = stripped[..index].to_string();
            // 同步改一下 DOM 里的文本，后面生成正文时用的是它
            if let Some(first) = dom.first_child(id) {
                if let Some(grand) = dom.first_child(first) {
                    let data = dom.nodes[grand].data.clone();
                    let data = data.strip_prefix(&head).unwrap_or(&data).to_string();
                    dom.nodes[grand].data = data.strip_prefix(' ').unwrap_or(&data).to_string();
                }
            }
            level = head.matches('#').count() as u64;
        }
    }

    let mut node = node_of("NodeHeading");
    node["HeadingLevel"] = json!(level);
    builder.enter(node);
}

/// 列表项（protyle.go:1433-1476）。
///
/// 注意这里有个特殊之处：如果当前 tip 不是列表容器，Go 会临时造一个再挂上去，
/// 而且不配对出栈。照着做，否则嵌套列表的层级会和基准不一样。
fn gen_list_item_block(
    dom: &mut Dom,
    id: NodeId,
    builder: &mut AstBuilder,
    data_type: &str,
    entered: &mut bool,
) {
    let marker = dom.attr(id, "data-marker").unwrap_or("").to_string();
    let container_type = if data_type == "NodeMindmapItem" {
        "NodeMindmap"
    } else {
        "NodeList"
    };

    if builder.tip_type() != container_type {
        let mut parent = node_of(container_type);
        parent["ListData"] = list_data_for(dom, id, &marker, false);
        builder.enter(parent);
    }

    let mut node = node_of(data_type);
    node["ListData"] = list_data_for(dom, id, &marker, true);
    builder.enter(node);
    *entered = true;
}

/// 列表的 ListData。with_marker 为假时是「临时容器」，Go 那边不给它 Marker。
fn list_data_for(dom: &Dom, id: NodeId, marker: &str, with_marker: bool) -> Value {
    let mut list_data = json!({});
    match dom.attr(id, "data-subtype").unwrap_or("") {
        "u" => {
            list_data["Typ"] = json!(0);
            list_data["BulletChar"] = json!(42u64);
        }
        "o" => {
            list_data["Typ"] = json!(1);
            // marker 形如 3. ，去掉最后一个字符就是起始序号
            let number: i64 = marker
                .chars()
                .take(marker.chars().count().saturating_sub(1))
                .collect::<String>()
                .parse()
                .unwrap_or(0);
            list_data["Num"] = json!(number);
            list_data["Delimiter"] = json!(46u64);
        }
        "t" => {
            list_data["Typ"] = json!(3);
            list_data["BulletChar"] = json!(42u64);
        }
        _ => {}
    }
    if with_marker {
        list_data["Marker"] = json!(super::vditor_dom::base64_encode(marker.as_bytes()));
    }
    list_data
}

/// 围栏代码块（protyle.go:1498-1512）。
fn gen_code_block(dom: &mut Dom, id: NodeId, builder: &mut AstBuilder, entered: &mut bool) -> bool {
    let mut node = node_of("NodeCodeBlock");
    node["IsFencedCodeBlock"] = json!(true);
    if let Some(children) = node.get_mut("Children").and_then(Value::as_array_mut) {
        children.push(leaf_data("NodeCodeBlockFenceOpenMarker", FENCE));
    }

    // 有语言就直接在这里收工；没有语言得走 children，让 protyle-action 去补
    let language = dom.attr(id, "data-subtype").unwrap_or("").to_string();
    if !language.is_empty() {
        let content = dom.attr(id, "data-content").unwrap_or("").to_string();
        if let Some(children) = node.get_mut("Children").and_then(Value::as_array_mut) {
            children.push(json!({
                "Type": "NodeCodeBlockFenceInfoMarker",
                "CodeBlockInfo": super::vditor_dom::base64_encode(language.as_bytes()),
            }));
            children.push(json!({"Type": "NodeCodeBlockCode", "Data": content}));
            children.push(leaf_data("NodeCodeBlockFenceCloseMarker", FENCE));
        }
        builder.push(node);
        return false;
    }

    builder.enter(node);
    *entered = true;
    true
}

/// iframe / widget / video / audio：原样保留那段 HTML。
fn gen_media_block(
    dom: &Dom,
    id: NodeId,
    builder: &mut AstBuilder,
    node_type: &str,
    tag: &str,
) -> bool {
    let Some(wrapper) = dom.first_child(id) else {
        return false;
    };
    let Some(target) = dom_child(dom, wrapper, tag) else {
        return false;
    };
    builder.push(json!({"Type": node_type, "Data": dom.to_html(target)}));
    false
}

/// 提示块（protyle.go:1568-1592）。
fn gen_callout(dom: &mut Dom, id: NodeId, builder: &mut AstBuilder, options: &md::Options) {
    let mut node = node_of("NodeCallout");
    node["CalloutType"] = json!(dom.attr(id, "data-subtype").unwrap_or(""));

    // 图标：可能是图片，也可能是文本（emoji）
    let icon_node = dom_child_by_type_and_class(dom, id, "span", "callout-icon");
    let icon_child = icon_node.and_then(|span| dom.first_child(span));
    match icon_child {
        None => {
            let typ = dom.attr(id, "data-subtype").unwrap_or("");
            node["CalloutIcon"] = json!(get_callout_icon(typ));
        }
        Some(icon) => {
            if dom.kind(icon) == NodeKind::Element && dom.tag(icon) == "img" {
                node["CalloutIcon"] = json!(dom.attr(icon, "src").unwrap_or(""));
                node["CalloutIconType"] = json!(1);
            } else {
                node["CalloutIcon"] = json!(dom.dom_text(icon));
            }
        }
    }

    // 标题：把 callout-title 里面的 HTML 片段再走一次 BlockDOM2Md
    let title_dom = dom_child_by_type_and_class(dom, id, "span", "callout-title")
        .and_then(|span| dom.first_child(span));
    let mut title_html = String::new();
    if let Some(first) = title_dom {
        let mut current = Some(first);
        while let Some(item) = current {
            title_html.push_str(&dom.to_html(item));
            current = dom.next_sibling(item);
        }
    }
    let title = block_dom_to_md(&title_html, options, &RenderOptions::default())
        .trim()
        .to_string();
    node["CalloutTitle"] = json!(title);
    node["CalloutTitleExplicit"] = json!(true);

    builder.enter(node);
}

/// 对应 ast.GetCalloutIcon：内置类型给个默认 emoji。
fn get_callout_icon(typ: &str) -> &'static str {
    match typ {
        "NOTE" => "✏️",
        "TIP" => "💡",
        "IMPORTANT" => "❗",
        "WARNING" => "⚠️",
        "CAUTION" => "🚨",
        _ => "",
    }
}

/// 对应 tabTitleMarkdown（protyle_tabs.go:14-36）。
///
/// 做法是给标题加一圈边界文本再走 BlockDOM2Md，最后把边界去掉、
/// 把行首行尾的空格换成实体（否则 Markdown 会把它们吃掉）。
fn tab_title_markdown(dom: &Dom, title: NodeId, options: &md::Options) -> String {
    let mut html = String::from("LuteTabTitleStart");
    for &child in dom.children(title) {
        html.push_str(&dom.to_html(child));
    }
    html.push_str("LuteTabTitleEnd");

    let mut markdown = block_dom_to_md(&html, options, &RenderOptions::default());
    markdown = markdown.trim().to_string();
    markdown = markdown
        .strip_prefix("LuteTabTitleStart")
        .unwrap_or(&markdown)
        .to_string();
    markdown = markdown
        .strip_suffix("LuteTabTitleEnd")
        .unwrap_or(&markdown)
        .to_string();

    let leading = markdown.chars().take_while(|c| *c == ' ').count();
    let trailing = markdown.chars().rev().take_while(|c| *c == ' ').count();
    let total = markdown.chars().count();
    if leading == total {
        return "&#32;".repeat(leading);
    }
    let body: String = markdown.chars().skip(leading).take(total - leading - trailing).collect();
    format!(
        "{}{}{}",
        "&#32;".repeat(leading),
        body,
        "&#32;".repeat(trailing)
    )
}

// ---------- 节点构造小工具 ----------

/// 带 Children 的块级节点。
fn node_of(node_type: &str) -> Value {
    json!({"Type": node_type, "Children": []})
}

/// 不带 Data 的叶子节点。
fn leaf(node_type: &str) -> Value {
    json!({"Type": node_type})
}

/// 带 Data 的叶子节点。
fn leaf_data(node_type: &str, data: &str) -> Value {
    json!({"Type": node_type, "Data": data})
}

/// 文本节点。
fn text_node(data: &str) -> Value {
    json!({"Type": "NodeText", "Data": data})
}

// ============================================================
// genASTContenteditable
// ============================================================

/// 对应 genASTContenteditable（protyle.go:1644-2505）：可编辑区里的行内内容。
///
/// 这是整条路上最长的一段。分支按标签走，绝大多数样式元素先看 ParseOptions.TextMark：
/// 打开时统一变成 NodeTextMark（span 的形式），关掉时保留各自的节点类型和标记符。
fn gen_ast_contenteditable(
    dom: &mut Dom,
    id: NodeId,
    builder: &mut AstBuilder,
    options: &md::Options,
) {
    // 代码块和自定义块里的内容不再往下解析
    if matches!(builder.tip_type(), "NodeCodeBlock" | "NodeCustomBlock") {
        return;
    }
    if dom.kind(id) == NodeKind::Element {
        if dom.tag(id) == "colgroup" {
            return;
        }
        if dom.attr(id, "class") == Some("svg") {
            return;
        }
    }

    // 文本 / 注释 / 未知标签
    if dom.kind(id) != NodeKind::Element {
        gen_contenteditable_text(dom, id, builder);
        return;
    }

    let tag = dom.tag(id).to_string();
    let class = dom.attr(id, "class").unwrap_or("").to_string();
    // true 表示还要继续走子节点和收尾标记
    let mut descend = true;
    // true 表示这个分支已经把自己的节点压进了栈，收尾时要弹出来
    let mut entered = false;

    match tag.as_str() {
        "thead" => match dom.parent(dom.parent(id).unwrap_or(id)) {
            Some(grand) if dom.tag(grand) == "table" => {
                let text = dom.dom_text(grand).replace(CARET, "");
                builder.push(json!({"Type": "NodeTableHead", "Data": text.trim().to_string()}));
                descend = false;
            }
            _ => {
                builder.enter(node_of("NodeTableHead"));
                entered = true;
            }
        },
        "tbody" => {}
        "tr" => {
            builder.enter(node_of("NodeTableRow"));
            entered = true;
        }
        "th" | "td" => {
            let align = table_cell_align_value(
                dom.attr(id, "align").unwrap_or(""),
                dom.attr(id, "style").unwrap_or(""),
            );
            let mut node = node_of("NodeTableCell");
            // Go 造这个节点时是「先建 NodeText 再改类型」，所以 Tokens 里留着标签名
            // （th / td）。表格列宽计算会把它算进去，这里照抄。
            node["Data"] = json!(tag);
            node["TableCellAlign"] = json!(align);
            let mut ial = Ial::default();
            // 表格单元格的 IAL 是它的第一个孩子，不是兄弟
            if set_span_ial(dom, id, &mut ial) {
                if let Some(children) = node.get_mut("Children").and_then(Value::as_array_mut) {
                    children.insert(
                        0,
                        json!({"Type": "NodeKramdownSpanIAL", "Data": ial.tokens()}),
                    );
                }
            }
            builder.enter(node);
            entered = true;
        }
        "code" => {
            descend = gen_code_inline(dom, id, builder, options);
            entered = descend;
        }
        "span" => {
            let outcome = gen_span_contenteditable(dom, id, builder, options);
            descend = outcome.0;
            entered = outcome.1;
        }
        "sub" | "sup" | "u" | "kbd" | "em" | "i" | "strong" | "b" | "del" | "s" | "strike"
        | "mark" => {
            descend = gen_styled_inline(dom, id, builder, options, &tag);
            entered = descend;
        }
        "br" => {
            descend = gen_br(dom, id, builder);
        }
        "img" => {
            if class == "emoji" {
                let alt = dom.attr(id, "alt").unwrap_or("").to_string();
                let src = dom.attr(id, "src").unwrap_or("").to_string();
                let mut emoji_img = json!({
                    "Type": "NodeEmojiImg",
                    "Data": crate::md::inline::emoji::emoji_img_tokens(&alt, &src),
                    "Children": [],
                });
                if let Some(children) = emoji_img.get_mut("Children").and_then(Value::as_array_mut)
                {
                    children.push(json!({
                        "Type": "NodeEmojiAlias",
                        "Data": format!(":{alt}:"),
                    }));
                }
                builder.push(json!({
                    "Type": "NodeEmoji",
                    "Children": [emoji_img],
                }));
                descend = false;
            }
        }
        _ => {
            // 未知标签：Go 那边 DataAtom 是 0，落到 case 0 被当成一段文本，
            // 会把这个开标签本身写出去，然后继续走它的孩子。
            if !is_standard_tag(&tag) {
                gen_contenteditable_text(dom, id, builder);
            }
        }
    }

    if descend {
        for child in dom.children(id).to_vec() {
            gen_ast_contenteditable(dom, child, builder, options);
        }
        // 收尾标记（TextMark 模式下不出，因为整个元素会被 span 包住）
        if !options.text_mark {
            push_close_marker(dom, id, builder, &tag);
        }
    }

    if entered {
        builder.leave();
    }
}

/// 各个行内元素的收尾标记（protyle.go:2439-2503）。
fn push_close_marker(dom: &Dom, id: NodeId, builder: &mut AstBuilder, tag: &str) {
    match tag {
        "code" => builder.push(leaf("NodeCodeSpanCloseMarker")),
        "span" => {
            let data_type = dom.attr(id, "data-type").unwrap_or("");
            if data_type == "tag" {
                builder.push(leaf("NodeTagCloseMarker"));
            } else if data_type == "a" {
                builder.push(leaf("NodeCloseBracket"));
                builder.push(leaf("NodeOpenParen"));
                let href = super::vditor_ir_dom::trim_link_path(dom.attr(id, "data-href").unwrap_or(""));
                builder.push(json!({"Type": "NodeLinkDest", "Data": href}));
                let title = dom.attr(id, "data-title").unwrap_or("").to_string();
                if !title.is_empty() {
                    builder.push(leaf("NodeLinkSpace"));
                    // 尖括号不用转义，符合 Markdown 规范（siyuan#15023）
                    let title = title.replace("&lt;", "<").replace("&gt;", ">");
                    builder.push(json!({"Type": "NodeLinkTitle", "Data": title}));
                }
                builder.push(leaf("NodeCloseParen"));
            }
        }
        "sub" => builder.push(leaf("NodeSubCloseMarker")),
        "sup" => builder.push(leaf("NodeSupCloseMarker")),
        "u" => builder.push(leaf("NodeUnderlineCloseMarker")),
        "kbd" => builder.push(leaf("NodeKbdCloseMarker")),
        "em" | "i" => {
            let marker = marker_or(dom, id, "*");
            let node_type = if marker == "_" {
                "NodeEmU8eCloseMarker"
            } else {
                "NodeEmA6kCloseMarker"
            };
            builder.push(leaf_data(node_type, &marker));
        }
        "strong" | "b" => {
            let marker = marker_or(dom, id, "**");
            let node_type = if marker == "__" {
                "NodeStrongU8eCloseMarker"
            } else {
                "NodeStrongA6kCloseMarker"
            };
            builder.push(leaf_data(node_type, &marker));
        }
        "del" | "s" | "strike" => {
            let marker = dom.attr(id, "data-marker").unwrap_or("").to_string();
            let node_type = if marker == "~" {
                "NodeStrikethrough1CloseMarker"
            } else {
                "NodeStrikethrough2CloseMarker"
            };
            builder.push(leaf_data(node_type, &marker));
        }
        "mark" => {
            let marker = dom.attr(id, "data-marker").unwrap_or("").to_string();
            let node_type = if marker == "=" {
                "NodeMark1CloseMarker"
            } else {
                "NodeMark2CloseMarker"
            };
            builder.push(leaf_data(node_type, &marker));
        }
        _ => {}
    }
}

/// 取 data-marker，空的时候用默认值。
fn marker_or(dom: &Dom, id: NodeId, default: &str) -> String {
    let marker = dom.attr(id, "data-marker").unwrap_or("").to_string();
    if marker.is_empty() {
        default.to_string()
    } else {
        marker
    }
}


/// 对应 genASTContenteditable 的 case 0（protyle.go:1661-1746）。
fn gen_contenteditable_text(dom: &mut Dom, id: NodeId, builder: &mut AstBuilder) {
    let is_element = dom.kind(id) == NodeKind::Element;
    let mut content = if is_element {
        dom.tag(id).to_string()
    } else {
        dom.nodes[id].data.clone()
    };
    if content.is_empty() {
        return;
    }

    let mut node = text_node(&content);
    if is_element {
        // 未知标签原样写成尖括号形式
        node["Data"] = json!(format!("<{content}>"));
    }

    match builder.tip_type() {
        "NodeLink" => node["Type"] = json!("NodeLinkText"),
        "NodeHeading" => {
            content = content.replace('\n', "");
            node["Data"] = json!(content);
        }
        "NodeStrong" => {
            // 加粗里出现星号说明是残留标记，去掉
            content = content.replace("**", "");
            content = content.replace(&format!("*{CARET}"), CARET);
            content = content.replace(&format!("{CARET}*"), CARET);
            node["Data"] = json!(content);
        }
        _ => {}
    }

    // 表格单元格里的文本：竖线要转义，换行要变 br
    if parent_is(dom, id, &["table"]) {
        content = content.trim_end_matches('\n').to_string();
        let next_sibling = dom.next_sibling(id);
        let next_is_br = next_sibling.is_some_and(|next| dom.tag(next) == "br");
        // 外部内容粘贴进表格后编辑会丢换行（siyuan#7501）
        // 表格里有行内公式时编辑会产生换行（siyuan#2279）
        if (next_sibling.is_none() && !content.contains('\n'))
            || (next_is_br && content.starts_with('\n'))
        {
            content = content.replace('\n', "");
        }
        if content.contains('\\') {
            // 只输了一个反斜杠时它要转义自己（siyuan#7817）
            let stripped = content.replace('\\', "");
            if stripped.trim().is_empty() {
                content = content.replace('\\', "\\\\");
            }
        }
        let with_br = content.replace('\n', "<br />");
        let parts: Vec<String> =
            crate::md::table::split_without_backslash_escape(with_br.as_bytes(), b'|')
                .iter()
                .map(|part| String::from_utf8_lossy(part).to_string())
                .collect();
        node["Data"] = json!(parts.join("\\|"));
    }

    let tip = builder.tip_type().to_string();

    // 行内代码 / 行内公式：文本要塞进它们的 Content 子节点
    if tip == "NodeCodeSpan" || tip == "NodeInlineMath" {
        merge_into_inline_container(builder, &content, &tip);
        return;
    }

    if tip == "NodeTextMark" && builder.tip_tokens_str() == "code" {
        // 同上，表格里代码和竖线的问题（siyuan#4717）
        if merge_into_inline_container(builder, &content, &tip) {
            return;
        }
    }

    if tip == "NodeKbd" {
        // kbd 里的反斜杠要统一转义（siyuan#2242）
        let escaped = content.replace("\\\\", "\\").replace('\\', "\\\\");
        node["Data"] = json!(escaped);
        // 只剩插入符的 kbd 留不住（siyuan#4162）
        if node["Data"].as_str() == Some(CARET) {
            builder.abandon_tip();
            return;
        }
    }

    builder.push(node);
}

/// 把文本塞进当前行内容器（CodeSpan / InlineMath / TextMark 的 code）的第二个孩子。
///
/// 返回 true 表示已经处理过、调用方不要再往下走。
fn merge_into_inline_container(builder: &mut AstBuilder, content: &str, tip: &str) -> bool {
    let same_as_previous = builder.tip_previous_type() == tip;
    let Some(children) = builder
        .tip_mut()
        .get_mut("Children")
        .and_then(Value::as_array_mut)
    else {
        return false;
    };
    if children.len() < 2 {
        return false;
    }
    if same_as_previous {
        // 紧挨着另一个同样的节点：直接覆盖内容
        children[1]["Data"] = json!(content);
        return true;
    }

    let mut head = String::new();
    // 表格单元格里代码和竖线的问题（siyuan#4717）
    if children.len() > 2
        && children[2].get("Type").and_then(Value::as_str) == Some("NodeBackslash")
    {
        if let Some(data) = children[2]
            .get("Children")
            .and_then(Value::as_array)
            .and_then(|inner| inner.first())
            .and_then(|inner| inner.get("Data"))
            .and_then(Value::as_str)
        {
            head.push_str(data);
        }
        children.remove(2);
    }
    let existing = children[1]
        .get("Data")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    children[1]["Data"] = json!(format!("{head}{existing}{content}"));
    true
}


/// 样式元素：sub/sup/u/kbd/em/i/strong/b/del/s/strike/mark（protyle.go:2091-2428）。
fn gen_styled_inline(
    dom: &mut Dom,
    id: NodeId,
    builder: &mut AstBuilder,
    options: &md::Options,
    tag: &str,
) -> bool {
    let tag_name = node_type_for_tag(tag);
    let styled = matches!(
        tag,
        "em" | "i" | "strong" | "b" | "del" | "s" | "strike" | "mark"
    );

    if styled {
        let Some(first) = dom.first_child(id) else {
            return false;
        };
        if dom.kind(first) == NodeKind::Element && dom.tag(first) == "br" {
            return false;
        }

        // 加粗前面是反斜杠时要补成双反斜杠（siyuan#2969）
        if matches!(tag, "strong" | "b") {
            let last_text = builder.tip_last_child_text();
            if last_text.ends_with(&format!("\\{CARET}")) {
                replace_tip_last_text_suffix(builder, &format!("\\{CARET}"), &format!("\\\\{CARET}"));
            } else if last_text.ends_with('\\') {
                replace_tip_last_text_suffix(builder, "\\", "\\\\");
            }
        }

        // 开头是插入符加换行时，把这段换行挪到元素外面
        if starts_with_newline(dom, first) || dom.nodes[first].data.starts_with(&format!("{ZWSP}\n")) {
            let data = dom.nodes[first].data.clone();
            let trimmed = data
                .trim_start_matches(|c: char| c == '\u{200b}' || c == '\n')
                .to_string();
            dom.nodes[first].data = trimmed;
            builder.push(text_node(&format!("{ZWSP}\n")));
        }
    }

    let (caret, empty) = is_caret(dom, id);
    if caret {
        builder.push(text_node(CARET));
        return false;
    }
    if empty {
        return false;
    }

    if options.text_mark {
        push_text_mark_node(dom, id, builder, options);
        return false;
    }

    // 强调和加粗没写 data-marker 时有默认标记符，其余保持空串
    let raw_marker = dom.attr(id, "data-marker").unwrap_or("").to_string();
    let marker = match tag {
        "em" | "i" => {
            if raw_marker.is_empty() {
                "*".to_string()
            } else {
                raw_marker.clone()
            }
        }
        "strong" | "b" => {
            if raw_marker.is_empty() {
                "**".to_string()
            } else {
                raw_marker.clone()
            }
        }
        _ => raw_marker,
    };
    let mut node = node_of(tag_name);
    node["Data"] = json!(tag);
    let mut ial = Ial::default();
    let has_ial = set_span_ial(dom, id, &mut ial);

    // 开标记
    match tag {
        "sub" => push_child(&mut node, "NodeSubOpenMarker", ""),
        "sup" => push_child(&mut node, "NodeSupOpenMarker", ""),
        "u" => push_child(&mut node, "NodeUnderlineOpenMarker", ""),
        "kbd" => push_child(&mut node, "NodeKbdOpenMarker", ""),
        "em" | "i" => {
            let node_type = if marker == "_" {
                "NodeEmU8eOpenMarker"
            } else {
                "NodeEmA6kOpenMarker"
            };
            push_child(&mut node, node_type, &marker);
        }
        "strong" | "b" => {
            let node_type = if marker == "__" {
                "NodeStrongU8eOpenMarker"
            } else {
                "NodeStrongA6kOpenMarker"
            };
            push_child(&mut node, node_type, &marker);
        }
        "del" | "s" | "strike" => {
            let node_type = if marker == "~" {
                "NodeStrikethrough1OpenMarker"
            } else {
                "NodeStrikethrough2OpenMarker"
            };
            push_child(&mut node, node_type, &marker);
        }
        "mark" => {
            let node_type = if marker == "=" {
                "NodeMark1OpenMarker"
            } else {
                "NodeMark2OpenMarker"
            };
            push_child(&mut node, node_type, &marker);
        }
        _ => {}
    }

    // 结尾是「插入符 + 换行」时整块直接收工
    let ends_with_break = dom.first_child(id).is_some_and(|first| {
        dom.kind(first) == NodeKind::Text
            && dom.nodes[first].data == CARET
            && dom
                .children(id)
                .last()
                .is_some_and(|&last| dom.kind(last) == NodeKind::Element && dom.tag(last) == "br")
    });
    if ends_with_break {
        push_child(&mut node, "NodeText", CARET);
        let close = close_marker_type(tag, &marker);
        push_child(&mut node, close, &marker);
        builder.push(node);
        return false;
    }

    // 首尾空格要挪到标记外面，否则星号包住空格会让强调失效
    process_span_marker_space(dom, id, &mut node);
    // 元素内部残留的标记符要去掉
    let inner_marker = inner_marker_for(tag, &marker);
    if !inner_marker.is_empty() {
        remove_inner_marker(dom, id, inner_marker);
    }

    let following = if has_ial {
        vec![json!({"Type": "NodeKramdownSpanIAL", "Data": ial.tokens()})]
    } else {
        Vec::new()
    };
    builder.push_with_following(node, following);
    true
}

/// 内部残留标记符（要被删掉的那个）。
fn inner_marker_for(tag: &str, marker: &str) -> &'static str {
    match tag {
        "em" | "i" => {
            if marker == "_" {
                "_"
            } else {
                "*"
            }
        }
        "strong" | "b" => {
            if marker == "__" {
                "__"
            } else {
                "**"
            }
        }
        "del" | "s" | "strike" => {
            if marker == "~" {
                "~"
            } else {
                "~~"
            }
        }
        "mark" => {
            if marker == "=" {
                "="
            } else {
                "=="
            }
        }
        _ => "",
    }
}


/// span 分支（protyle.go:1804-2090）。返回 (还要走子节点?, 已进栈?)。
fn gen_span_contenteditable(
    dom: &mut Dom,
    id: NodeId,
    builder: &mut AstBuilder,
    options: &md::Options,
) -> (bool, bool) {
    let mut data_type = dom.attr(id, "data-type").unwrap_or("").to_string();
    if data_type.is_empty() {
        data_type = "text".to_string();
    }

    // 某些情况下复制过来的 DOM 是这种，按纯文本解析
    if data_type.contains("span") {
        builder.push(json!({"Type": "NodeText", "Data": dom.dom_text(id)}));
        return (false, false);
    }
    // 给文字和图片同时设置字体格式后图片会丢（siyuan#6297），统一按 img 处理
    if data_type.contains("img") {
        data_type = "img".to_string();
    }

    // 行级元素前输了个转义符（siyuan#6237）：得把它补成偶数个
    if !builder.tip_last_child_type().is_empty() {
        let mut previous_end_text = builder.tip_last_child_text();
        let backslash_caret = previous_end_text.ends_with(&format!("\\{CARET}"));
        if backslash_caret {
            previous_end_text = previous_end_text
                .strip_suffix(CARET)
                .unwrap_or(&previous_end_text)
                .to_string();
        }
        if previous_end_text.ends_with('\\') {
            let count = previous_end_text
                .chars()
                .rev()
                .take_while(|c| *c == '\\')
                .count();
            if count % 2 != 0 {
                if backslash_caret {
                    replace_tip_last_text_suffix(
                        builder,
                        &format!("\\{CARET}"),
                        &format!("\\\\{CARET}"),
                    );
                } else {
                    replace_tip_last_text_suffix(builder, "\\", "\\\\");
                }
            }
        }
    }

    match data_type.as_str() {
        "tag" => {
            let (caret, empty) = is_caret(dom, id);
            if caret {
                builder.push(text_node(CARET));
                return (false, false);
            }
            if empty {
                return (false, false);
            }
            if options.text_mark {
                push_text_mark_node(dom, id, builder, options);
                return (false, false);
            }
            if let Some(first) = dom.first_child(id) {
                let data = dom.nodes[first].data.clone();
                if data.contains(ZWSP) {
                    dom.nodes[first].data = data.replace(ZWSP, "");
                }
            }
            let mut node = node_of("NodeTag");
            node["Data"] = json!("span");
            push_child(&mut node, "NodeTagOpenMarker", "");
            // 首尾空格挪到标记外面
            process_span_marker_space(dom, id, &mut node);
            builder.enter(node);
            (true, true)
        }
        "inline-math" => {
            let content = inline_math_data(dom, id);
            if content.is_empty() {
                return (false, false);
            }
            if options.text_mark {
                push_text_mark_node(dom, id, builder, options);
                return (false, false);
            }
            let node = json!({
                "Type": "NodeInlineMath",
                "Data": "span",
                "Children": [
                    {"Type": "NodeInlineMathOpenMarker"},
                    {"Type": "NodeInlineMathContent", "Data": content},
                    {"Type": "NodeInlineMathCloseMarker"},
                ],
            });
            builder.push(node);
            (false, false)
        }
        "inline-memo" => {
            let (caret, empty) = is_caret(dom, id);
            if caret {
                builder.push(text_node(CARET));
                return (false, false);
            }
            if empty {
                return (false, false);
            }
            if options.text_mark {
                push_text_mark_node(dom, id, builder, options);
                return (false, false);
            }
            builder.push(json!({"Type": "NodeText", "Data": dom.dom_text(id)}));
            (false, false)
        }
        "a" => {
            if dom.first_child(id).is_none() {
                // 没有锚文本的链接直接丢
                return (false, false);
            }
            if builder.tip_type() == "NodeLink" {
                // 链接里套链接：跳出分派，走子节点
                return (true, false);
            }
            let (caret, empty) = is_caret(dom, id);
            if caret {
                builder.push(text_node(CARET));
                return (false, false);
            }
            if empty {
                return (false, false);
            }
            if options.text_mark {
                push_text_mark_node(dom, id, builder, options);
                return (false, false);
            }
            let mut node = node_of("NodeLink");
            node["Data"] = json!("span");
            push_child(&mut node, "NodeOpenBracket", "");
            builder.enter(node);
            (true, true)
        }
        "block-ref" => {
            let mut ref_text = dom.dom_text(id).trim().to_string();
            if ref_text.is_empty() {
                return (false, false);
            }
            if ref_text == CARET {
                builder.push(text_node(CARET));
                return (false, false);
            }
            if options.text_mark {
                push_text_mark_node(dom, id, builder, options);
                return (false, false);
            }
            let id_value = dom.attr(id, "data-id").unwrap_or("").to_string();
            let subtype = dom.attr(id, "data-subtype").unwrap_or("").to_string();
            let ref_type = if subtype == "s" || subtype.is_empty() {
                "NodeBlockRefText"
            } else {
                "NodeBlockRefDynamicText"
            };
            if parent_is(dom, id, &["table"]) {
                ref_text = ref_text.replace('|', "&#124;");
            }
            let node = json!({
                "Type": "NodeBlockRef",
                "Data": "span",
                "Children": [
                    {"Type": "NodeOpenParen"},
                    {"Type": "NodeOpenParen"},
                    {"Type": "NodeBlockRefID", "Data": id_value},
                    {"Type": "NodeBlockRefSpace"},
                    {"Type": ref_type, "Data": ref_text},
                    {"Type": "NodeCloseParen"},
                    {"Type": "NodeCloseParen"},
                ],
            });
            builder.push(node);
            (false, false)
        }
        "file-annotation-ref" => {
            let ref_text = dom.dom_text(id).trim().to_string();
            if ref_text.is_empty() {
                return (false, false);
            }
            if ref_text == CARET {
                builder.push(text_node(CARET));
                return (false, false);
            }
            if options.text_mark {
                push_text_mark_node(dom, id, builder, options);
                return (false, false);
            }
            let id_value = dom.attr(id, "data-id").unwrap_or("").to_string();
            let node = json!({
                "Type": "NodeFileAnnotationRef",
                "Data": "span",
                "Children": [
                    {"Type": "NodeLess"},
                    {"Type": "NodeLess"},
                    {"Type": "NodeFileAnnotationRefID", "Data": id_value},
                    {"Type": "NodeFileAnnotationRefSpace"},
                    {"Type": "NodeFileAnnotationRefText", "Data": ref_text},
                    {"Type": "NodeGreater"},
                    {"Type": "NodeGreater"},
                ],
            });
            builder.push(node);
            (false, false)
        }
        "img" => {
            let Some(img) = dom_child(dom, id, "img") else {
                return (false, false);
            };
            let mut alt = dom.attr(img, "alt").unwrap_or("").to_string();
            alt = alt.replace(CARET, "");
            let src = dom.attr(img, "data-src").unwrap_or("").trim().to_string();
            let title = dom.attr(img, "title").unwrap_or("").to_string();
            let mut children = vec![
                leaf("NodeBang"),
                leaf("NodeOpenBracket"),
                json!({"Type": "NodeLinkText", "Data": alt}),
                leaf("NodeCloseBracket"),
                leaf("NodeOpenParen"),
                json!({"Type": "NodeLinkDest", "Data": src}),
            ];
            if !title.is_empty() {
                children.push(leaf("NodeLinkSpace"));
                // 双引号要变实体，尖括号反而不用转义（siyuan#15023）
                let title = title
                    .replace('"', "&quot;")
                    .replace("&lt;", "<")
                    .replace("&gt;", ">");
                children.push(json!({"Type": "NodeLinkTitle", "Data": title}));
            }
            children.push(leaf("NodeCloseParen"));

            let mut node = json!({"Type": "NodeImage", "Data": "span", "Children": children});
            let mut ial = Ial::default();
            let has_ial = set_span_ial(dom, img, &mut ial);
            let following = if has_ial {
                vec![json!({"Type": "NodeKramdownSpanIAL", "Data": ial.tokens()})]
            } else {
                Vec::new()
            };
            if !following.is_empty() {
                // SetSpanIAL 是作用在刚挂上去的那个节点上的，这里先挂再补
                builder.push(node.clone());
                for sibling in following {
                    builder.push(sibling);
                }
                return (false, false);
            }
            node["Type"] = json!("NodeImage");
            builder.push(node);
            (false, false)
        }
        "backslash" => {
            let Some(first) = dom.first_child(id) else {
                return (false, false);
            };
            if dom.children(id).len() == 1 && dom.first_child(first).is_some() {
                // 转义符后面加行级样式会冒出标记符（siyuan#6134）
                return (false, false);
            }
            let mut node = json!({"Type": "NodeBackslash", "Data": "span"});
            let mut children: Vec<Value> = Vec::new();
            if dom.children(id).len() == 1 && dom.kind(first) == NodeKind::Text {
                children.push(json!({"Type": "NodeText", "Data": dom.nodes[first].data.clone()}));
                node["Children"] = json!(children);
                builder.push(node);
                return (false, false);
            }
            if let Some(second) = dom.next_sibling(first) {
                if dom.kind(second) == NodeKind::Text || dom.kind(second) == NodeKind::Element {
                    let data = if dom.kind(second) == NodeKind::Text {
                        dom.nodes[second].data.clone()
                    } else {
                        dom.dom_text(second)
                    };
                    let data = data.replace("\\\\", "\\");
                    children.push(json!({"Type": "NodeBackslashContent", "Data": data}));
                }
            }
            node["Children"] = json!(children);
            builder.push(node);
            (false, false)
        }
        _ => {
            // 其余都当 TextMark
            let (caret, empty) = is_caret(dom, id);
            if caret {
                builder.push(text_node(CARET));
                return (false, false);
            }
            if empty {
                return (false, false);
            }

            let cleaned = remove_temp_mark(&data_type);
            let tmp = cleaned.replace("backslash", "");
            let tmp = tmp.trim().to_string();
            if tmp.is_empty() {
                builder.push(json!({"Type": "NodeText", "Data": dom.dom_text(id)}));
                return (false, false);
            }
            dom.set_attr(id, "data-type", &cleaned);
            push_text_mark_node(dom, id, builder, options);
            (false, false)
        }
    }
}

/// 对应 util.GetTextMarkInlineMathData：取 data-content，换行转成固定字符串，解实体，去零宽空格。
fn inline_math_data(dom: &Dom, id: NodeId) -> String {
    let content = dom.attr(id, "data-content").unwrap_or("").to_string();
    let content = content.replace('\n', IAL_VAL_ESC_NEWLINE);
    let content = super::dom::unescape_entities(&content);
    content.replace(ZWSP, "")
}


/// 把 TextMark 节点连同它前后的空白一起挂到当前 tip 上。
///
/// Go 是先 AppendChild 再 SetTextMarkNode（里面有 InsertBefore/InsertAfter），
/// 这里改成「先算好、再按顺序挂」，效果一样但不用回头改父级。
fn push_text_mark_node(dom: &Dom, id: NodeId, builder: &mut AstBuilder, options: &md::Options) {
    let previous_text = builder.tip_last_child_text();
    let in_table = parent_is(dom, id, &["table"]);
    let outcome = build_text_mark(dom, id, &previous_text, in_table, options);
    for text in outcome.before {
        builder.push(text_node(&text));
    }
    builder.push(outcome.node);
    for text in outcome.after {
        builder.push(text_node(&text));
    }
    if let Some(tokens) = outcome.ial {
        builder.push(json!({"Type": "NodeKramdownSpanIAL", "Data": tokens}));
    }
}

/// build_text_mark 的结果：主体节点、前后要补的空白、以及兄弟位置的 span IAL。
struct TextMarkOutcome {
    node: Value,
    before: Vec<String>,
    after: Vec<String>,
    ial: Option<String>,
}

/// 对应 parse.SetTextMarkNode（parse/inline_html.go:731-848）。
fn build_text_mark(
    dom: &Dom,
    id: NodeId,
    previous_text: &str,
    in_table: bool,
    options: &md::Options,
) -> TextMarkOutcome {
    let mut data_type = dom.attr(id, "data-type").unwrap_or("").to_string();
    if data_type.is_empty() {
        if dom.tag(id) == "span" {
            data_type = "text".to_string();
        } else {
            // 原生标签映射成 textmark 的类型名
            data_type = match dom.tag(id) {
                "b" => "strong".to_string(),
                "i" => "em".to_string(),
                "del" | "strike" => "s".to_string(),
                other => other.to_string(),
            };
        }
    }

    let mut node = json!({
        "Type": "NodeTextMark",
        "TextMarkType": data_type.clone(),
        "Children": [],
    });
    node["TextMarkFlashcardOcclusionID"] =
        json!(dom.attr(id, "data-occlusion-id").unwrap_or(""));

    // a / inline-memo / block-ref / file-annotation-ref / inline-math 要排在类型串最前面
    let mut types: Vec<String> = data_type.split(' ').map(|item| item.to_string()).collect();
    if let Some(index) = types.iter().position(|typ| {
        matches!(
            typ.as_str(),
            "a" | "inline-memo" | "block-ref" | "file-annotation-ref" | "inline-math"
        )
    }) {
        let head = types.remove(index);
        types.insert(0, head);
    }

    let mut before: Vec<String> = Vec::new();
    let mut after: Vec<String> = Vec::new();
    let mut is_inline_math = false;

    for typ in &types {
        match typ.as_str() {
            "a" => {
                let href = super::html::escape_html_str(dom.attr(id, "data-href").unwrap_or(""));
                let title = super::html::escape_html_str(dom.attr(id, "data-title").unwrap_or(""))
                    .replace("&amp;lt;", "<")
                    .replace("&amp;gt;", ">");
                node["TextMarkAHref"] = json!(href);
                node["TextMarkATitle"] = json!(title);
                node["TextMarkTextContent"] = json!(text_mark_text_data(dom, id));
            }
            "inline-math" => {
                node["TextMarkInlineMathContent"] = json!(inline_math_data(dom, id));
                is_inline_math = true;
            }
            "block-ref" => {
                node["TextMarkBlockRefID"] = json!(dom.attr(id, "data-id").unwrap_or(""));
                let subtype = dom.attr(id, "data-subtype").unwrap_or("");
                node["TextMarkBlockRefSubtype"] = json!(if subtype.is_empty() { "s" } else { subtype });
                node["TextMarkTextContent"] = json!(text_mark_text_data(dom, id));
            }
            "file-annotation-ref" => {
                node["TextMarkFileAnnotationRefID"] = json!(dom.attr(id, "data-id").unwrap_or(""));
                node["TextMarkTextContent"] = json!(text_mark_text_data(dom, id));
            }
            "inline-memo" => {
                let mut content = dom.attr(id, "data-inline-memo-content").unwrap_or("").to_string();
                content = content.replace(ZWSP, "");
                content = content.replace('\n', IAL_VAL_ESC_NEWLINE);
                content = super::dom::unescape_entities(&content);
                node["TextMarkTextContent"] = json!(text_mark_text_data(dom, id));
                node["TextMarkInlineMemoContent"] = json!(content.replace('"', "&quot;"));
            }
            _ => {
                // 带字体样式的公式复制之后内容不对（siyuan#6799）
                if is_inline_math {
                    continue;
                }
                let mut content = text_mark_text_data_without_escape_quote(dom, id);
                if contains_text_mark_type(&data_type, &["strong", "em", "s", "mark", "sup", "sub"])
                {
                    // 让行内元素的 Markdown 更好编辑（siyuan#9999）
                    let (start_blank, end_blank) = start_end_blank(&content);
                    let mut end_blank = end_blank;
                    if start_blank == content {
                        // 纯空白节点只挪一次，否则会当作首尾各插一遍
                        end_blank = String::new();
                    }
                    if !start_blank.is_empty()
                        && !previous_text.ends_with(' ')
                        && !previous_text.ends_with('\u{3000}')
                    {
                        before.push(start_blank);
                    }
                    if !end_blank.is_empty() {
                        after.push(end_blank);
                    }
                    content = content.trim().to_string();
                    if !options.keep_escaped && !contains_text_mark_type(&data_type, &["code"]) {
                        // 粘贴块内容后的反转义（siyuan#16136）
                        content = super::dom::unescape_entities(&content);
                    }
                }
                if in_table && data_type == "code" {
                    // 表格里行内代码带竖线时用实体替换（siyuan#9252）
                    content = content.replace('|', "&#124;");
                }
                if data_type == "u" {
                    // 下划线里支持 Markdown 语法（siyuan#13768）
                    let marked = underline_inline_reparse(dom, id, &content, options);
                    content = marked.0;
                    if let Some(href) = marked.1 {
                        node["TextMarkType"] = json!(format!("{data_type} a"));
                        node["TextMarkAHref"] = json!(href);
                    }
                }
                node["TextMarkTextContent"] = json!(content);
            }
        }
    }

    // 行级 IAL（对应 SetSpanIAL）：只要 style 或 custom- 属性才有
    let mut ial = Ial::default();
    let has_ial = set_span_ial(dom, id, &mut ial);
    let ial = if has_ial { Some(ial.tokens()) } else { None };

    TextMarkOutcome {
        node,
        before,
        after,
        ial,
    }
}

/// 对应 util.GetTextMarkTextDataWithoutEscapeQuote（util/html.go:34-44）。
fn text_mark_text_data_without_escape_quote(dom: &Dom, id: NodeId) -> String {
    let mut content = dom.dom_text(id);
    content = content.replace(ZWSP, "");
    if let Some(head) = content.strip_suffix('\n') {
        content = head.to_string();
    }
    content = super::html::escape_html_str(&content);
    // 粘贴 Markdown 时行级元素里的双引号不再转成实体（siyuan#14503）
    content = content.replace("&quot;", "\"");
    while content.contains("\n\n") {
        content = content.replace("\n\n", "\n");
    }
    content
}

/// 对应 util.GetTextMarkTextData（util/html.go:46-54）。
fn text_mark_text_data(dom: &Dom, id: NodeId) -> String {
    let mut content = text_mark_text_data_without_escape_quote(dom, id);
    content = content.strip_prefix('\n').unwrap_or(&content).to_string();
    content = content.replace('\'', "&apos;");
    while content.contains("\n\n") {
        content = content.replace("\n\n", "\n");
    }
    content
}

/// 对应 parse.startEndBlank：取开头的空白和结尾的空白。
fn start_end_blank(text: &str) -> (String, String) {
    let mut start = String::new();
    let mut end = String::new();
    for ch in text.chars() {
        if ch == ' ' || ch == '\t' || ch == '\n' || ch == '\u{3000}' {
            start.push(ch);
        } else {
            break;
        }
    }
    for ch in text.chars().rev() {
        if ch == ' ' || ch == '\t' || ch == '\n' || ch == '\u{3000}' {
            end.push(ch);
        } else {
            break;
        }
    }
    // 结尾那份要按原顺序
    let end: String = end.chars().rev().collect();
    (start, end)
}

/// 对应 parse.ContainTextMark：类型串里有没有其中任意一个。
fn contains_text_mark_type(data_type: &str, targets: &[&str]) -> bool {
    data_type
        .split(' ')
        .any(|typ| targets.contains(&typ))
}

/// 下划线里的行内语法重新解析（对应 SetTextMarkNode 里那段 Inline 调用）。
///
/// 返回 (写回的内容, 可能的链接地址)。
fn underline_inline_reparse(
    dom: &Dom,
    id: NodeId,
    content: &str,
    options: &md::Options,
) -> (String, Option<String>) {
    // 下划线里套了链接时，先把链接还原成 Markdown 形式再解析
    let mut text = content.to_string();
    if let Some(first) = dom.first_child(id) {
        if dom.attr(first, "data-type") == Some("a") {
            text = format!("[{content}]({})", dom.attr(first, "data-href").unwrap_or(""));
        }
    }
    let tree = crate::md::parse_with(&format!("{text}\n"), options);
    let paragraph = tree
        .get("Children")
        .and_then(Value::as_array)
        .and_then(|children| children.first());
    let Some(paragraph) = paragraph else {
        return (content.to_string(), None);
    };
    let Some(first) = paragraph
        .get("Children")
        .and_then(Value::as_array)
        .and_then(|children| children.first())
    else {
        return (content.to_string(), None);
    };

    // 解析得到的是正文，写回文本标记前要把 HTML 实体还原回去
    let mut rebuilt = super::html::escape_html_str(&crate::lute::render_base::node_text(paragraph));
    rebuilt = rebuilt.replace("&quot;", "\"");

    // 下划线里只支持一个元素
    if paragraph
        .get("Children")
        .and_then(Value::as_array)
        .map(|children| children.len() == 1)
        .unwrap_or(false)
        && first.get("Type").and_then(Value::as_str) == Some("NodeLink")
    {
        let href = first
            .get("Children")
            .and_then(Value::as_array)
            .and_then(|children| {
                children
                    .iter()
                    .find(|child| child.get("Type").and_then(Value::as_str) == Some("NodeLinkDest"))
            })
            .and_then(|child| child.get("Data"))
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        return (rebuilt, Some(href));
    }
    (rebuilt, None)
}

/// 对应 parse.SetSpanIAL（parse/inline_html.go:596-717）：行级 IAL。
///
/// 返回 true 表示需要一个 NodeKramdownSpanIAL 兄弟节点。
fn set_span_ial(dom: &Dom, id: NodeId, ial: &mut Ial) -> bool {
    let mut inserted = false;

    if let Some(style) = dom.attr(id, "style").filter(|value| !value.is_empty()) {
        ial.set("style", &style_value(style));
        inserted = true;
    }

    let custom = dom_custom_attrs(dom, id);
    if !custom.is_empty() {
        for (key, value) in custom {
            ial.set(&key, &super::dom::unescape_entities(&value));
        }
        inserted = true;
    }

    if matches!(dom.tag(id), "th" | "td") {
        let colspan = dom.attr(id, "colspan").unwrap_or("").to_string();
        let rowspan = dom.attr(id, "rowspan").unwrap_or("").to_string();
        let class = dom.attr(id, "class").unwrap_or("").to_string();
        if !colspan.is_empty() {
            ial.set("colspan", &colspan);
        }
        if !rowspan.is_empty() {
            ial.set("rowspan", &rowspan);
        }
        if !class.is_empty() {
            ial.set("class", &class);
        }
        if !colspan.is_empty() || !rowspan.is_empty() || !class.is_empty() {
            inserted = true;
        }
    }

    if dom.tag(id) == "img" {
        // 图片外层（span）的样式要转到 IAL 上
        if let Some(parent) = dom.parent(id) {
            if let Some(style) = dom.attr(parent, "style").filter(|value| !value.is_empty()) {
                let merged = match ial.items.iter().find(|(key, _)| key == "style") {
                    Some((_, existing)) => format!("{existing}{style}"),
                    None => style.to_string(),
                };
                ial.set("style", &merged);
                inserted = true;
            }
            if let Some(grand) = dom.parent(parent) {
                if let Some(style) = dom.attr(grand, "style").filter(|value| !value.is_empty()) {
                    ial.set("parent-style", style);
                    inserted = true;
                }
            }
        }
    }

    inserted
}

/// 对应 lute.removeTempMark（protyle.go:2760-2765）。
fn remove_temp_mark(data_type: &str) -> String {
    data_type
        .replace("search-mark", "")
        .replace("virtual-block-ref", "")
        .trim()
        .to_string()
}


/// 判断标签是不是 HTML 解析器「认识」的标准标签。
///
/// Go 那边靠 DataAtom：x/net/html 的 atom 表里有的标签 DataAtom 非 0，
/// 于是走 switch 的对应分支；表里没有的（比如思源自己的 protyle-html、
/// SVG 里的 use/path）DataAtom 是 0，落到 case 0 被当成一段文本输出成开尖括号形式。
///
/// 这里用一张名单模拟同一件事：名单里的是标准标签，其余的按未知标签处理。
fn is_standard_tag(tag: &str) -> bool {
    matches!(
        tag,
        "a" | "abbr" | "acronym" | "address" | "applet" | "area" | "article" | "aside"
            | "audio" | "b" | "base" | "basefont" | "bdi" | "bdo" | "bgsound" | "big"
            | "blink" | "blockquote" | "body" | "br" | "button" | "canvas" | "caption"
            | "center" | "cite" | "code" | "col" | "colgroup" | "command" | "data"
            | "datalist" | "dd" | "del" | "details" | "dfn" | "dialog" | "dir" | "div"
            | "dl" | "dt" | "em" | "embed" | "fieldset" | "figcaption" | "figure" | "font"
            | "footer" | "form" | "frame" | "frameset" | "h1" | "h2" | "h3" | "h4" | "h5"
            | "h6" | "head" | "header" | "hgroup" | "hr" | "html" | "i" | "iframe" | "image"
            | "img" | "input" | "ins" | "isindex" | "kbd" | "keygen" | "label" | "legend"
            | "li" | "link" | "listing" | "main" | "map" | "mark" | "marquee" | "math"
            | "menu" | "menuitem" | "meta" | "meter" | "multicol" | "nav" | "nextid"
            | "nobr" | "noembed" | "noframes" | "noscript" | "object" | "ol" | "optgroup"
            | "option" | "output" | "p" | "param" | "picture" | "plaintext" | "pre"
            | "progress" | "q" | "rb" | "rp" | "rt" | "rtc" | "ruby" | "s" | "samp"
            | "script" | "section" | "select" | "shadow" | "slot" | "small" | "source"
            | "spacer" | "span" | "strike" | "strong" | "style" | "sub" | "summary" | "sup"
            | "svg" | "table" | "tbody" | "td" | "template" | "textarea" | "tfoot" | "th"
            | "thead" | "time" | "title" | "tr" | "track" | "tt" | "u" | "ul" | "var"
            | "video" | "wbr" | "xmp"
    )
}

/// 标签名转节点类型。
fn node_type_for_tag(tag: &str) -> &'static str {
    match tag {
        "sub" => "NodeSub",
        "sup" => "NodeSup",
        "u" => "NodeUnderline",
        "kbd" => "NodeKbd",
        "em" | "i" => "NodeEmphasis",
        "strong" | "b" => "NodeStrong",
        "del" | "s" | "strike" => "NodeStrikethrough",
        "mark" => "NodeMark",
        _ => "NodeText",
    }
}

/// 收标记的节点类型。
fn close_marker_type(tag: &str, marker: &str) -> &'static str {
    match tag {
        "em" | "i" => {
            if marker == "_" {
                "NodeEmU8eCloseMarker"
            } else {
                "NodeEmA6kCloseMarker"
            }
        }
        "strong" | "b" => {
            if marker == "__" {
                "NodeStrongU8eCloseMarker"
            } else {
                "NodeStrongA6kCloseMarker"
            }
        }
        "del" | "s" | "strike" => {
            if marker == "~" {
                "NodeStrikethrough1CloseMarker"
            } else {
                "NodeStrikethrough2CloseMarker"
            }
        }
        "mark" => {
            if marker == "=" {
                "NodeMark1CloseMarker"
            } else {
                "NodeMark2CloseMarker"
            }
        }
        _ => "NodeText",
    }
}

/// 往节点里塞一个孩子。
fn push_child(node: &mut Value, node_type: &str, data: &str) {
    let child = if data.is_empty() {
        leaf(node_type)
    } else {
        leaf_data(node_type, data)
    };
    if let Some(children) = node.get_mut("Children").and_then(Value::as_array_mut) {
        children.push(child);
    }
}

/// 对应 lute.startsWithNewline。
fn starts_with_newline(dom: &Dom, id: NodeId) -> bool {
    dom.kind(id) == NodeKind::Text && dom.nodes[id].data.starts_with('\n')
}

/// 把当前 tip 最后一个孩子 Data 末尾的某段换成另一段。
fn replace_tip_last_text_suffix(builder: &mut AstBuilder, from: &str, to: &str) {
    if let Some(last) = builder.tip_last_child_mut() {
        let data = last
            .get("Data")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        if let Some(head) = data.strip_suffix(from) {
            last["Data"] = json!(format!("{head}{to}"));
        }
    }
}

/// 对应 processSpanMarkerSpace（protyle.go:2706-2723）。
///
/// 首尾空格如果留在元素里面，渲染出来会变成「星号 空格 文字 空格 星号」，
/// 强调/加粗/删除线就都失效了。所以把它们挪到标记外面。
fn process_span_marker_space(dom: &mut Dom, id: NodeId, node: &mut Value) {
    let Some(first) = dom.first_child(id) else {
        return;
    };
    if dom.kind(first) != NodeKind::Text {
        return;
    }
    // 首孩子的兄弟情况：只有一个孩子时才算「首尾」
    let only_child = dom.children(id).len() == 1;

    let mut data = dom.nodes[first].data.clone();
    let mut before: Option<String> = None;
    let mut after: Vec<String> = Vec::new();

    if data.starts_with(' ') && dom.previous_sibling(first).is_none() {
        data = data.trim_start_matches(' ').to_string();
        before = Some(" ".to_string());
    }
    if data.ends_with(' ') && only_child {
        data = data.trim_end_matches(' ').to_string();
        after.push(" ".to_string());
    }
    if data.ends_with(&format!(" {CARET}")) && only_child {
        data = data.trim_end_matches(&format!(" {CARET}")).to_string();
        after.push(format!(" {CARET}"));
    }
    if data.ends_with('\n') && only_child {
        data = data.trim_end_matches('\n').to_string();
        after.push("\n".to_string());
    }
    dom.nodes[first].data = data;

    if let Some(text) = before {
        if let Some(children) = node.get_mut("Children").and_then(Value::as_array_mut) {
            children.insert(0, text_node(&text));
        }
    }
    for text in after {
        if let Some(children) = node.get_mut("Children").and_then(Value::as_array_mut) {
            children.push(text_node(&text));
        }
    }
}

/// 对应 lute.removeInnerMarker（protyle.go:2725-2758）：删掉元素内部残留的标记符。
fn remove_inner_marker(dom: &mut Dom, id: NodeId, marker: &str) {
    if marker.is_empty() {
        return;
    }
    for node_id in dom.descendants(id) {
        // 渲染出来的预览部分不碰
        if let Some(render) = dom.attr(node_id, "data-render") {
            if render == "1" || render == "2" {
                continue;
            }
        }
        if dom.kind(node_id) == NodeKind::Element {
            continue;
        }
        if dom.kind(node_id) == NodeKind::Text {
            let data = dom.nodes[node_id].data.clone();
            if data.contains(marker) {
                dom.nodes[node_id].data = data.replace(marker, "");
            }
        }
    }
}

/// br 标签（protyle.go:2183-2200）。
fn gen_br(dom: &mut Dom, id: NodeId, builder: &mut AstBuilder) -> bool {
    if builder.tip_type() == "NodeHeading" {
        return false;
    }
    // 表格里前面是换行的 br 不要（siyuan#7501 的配套）
    if parent_is(dom, id, &["table"]) {
        if let Some(prev) = dom.previous_sibling(id) {
            if dom.kind(prev) == NodeKind::Text && dom.nodes[prev].data == "\n" {
                return false;
            }
        }
    }
    if builder.tip_type() == "NodeParagraph" {
        // 段落里的硬换行转成软换行（siyuan#14481）
        builder.push(text_node("\n"));
        return false;
    }
    builder.push(json!({"Type": "NodeBr", "Data": "br"}));
    false
}

/// 行内 code 标签（protyle.go:1780-1803）。
fn gen_code_inline(
    dom: &mut Dom,
    id: NodeId,
    builder: &mut AstBuilder,
    options: &md::Options,
) -> bool {
    let (caret, empty) = is_caret(dom, id);
    if caret {
        builder.push(text_node(CARET));
        return false;
    }
    if empty {
        return false;
    }
    if options.text_mark {
        push_text_mark_node(dom, id, builder, options);
        return false;
    }

    let mut node = node_of("NodeCodeSpan");
    // Go 造节点时 Tokens 里留着标签名，表格列宽会把它算进去
    node["Data"] = json!("code");
    if let Some(children) = node.get_mut("Children").and_then(Value::as_array_mut) {
        children.push(leaf("NodeCodeSpanOpenMarker"));
        children.push(leaf("NodeCodeSpanContent"));
    }
    builder.enter(node);
    true
}

/// 对应 parse.TableCellAlignValue。
fn table_cell_align_value(align: &str, style: &str) -> u64 {
    match align {
        "left" => 1,
        "center" => 2,
        "right" => 3,
        _ => {
            // 没 align 就看 style 里的 text-align
            let style = style.replace(' ', "");
            if style.contains("text-align:left") {
                1
            } else if style.contains("text-align:center") {
                2
            } else if style.contains("text-align:right") {
                3
            } else {
                0
            }
        }
    }
}


