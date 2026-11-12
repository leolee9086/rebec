//! Protyle 渲染前的两步树变换，对照 Lute 的 parse/transform.go。
//!
//! Md2BlockDOM 会先跑 TextMarks2Inlines 和 NestedInlines2FlattedSpansHybrid：
//! 前者把 TextMark 还原成 inline 节点，后者把**嵌套**的 inline 节点拍平成
//! 一串平级的 span[data-type]。Protyle 的 DOM 里没有嵌套的 strong/em，
//! 全靠这一步。
//!
//! 实现方式和 Go 不一样：Go 是 walk 时在 exit 阶段把节点摘出来插到前面，
//! 这里改成「递归返回展开后的节点列表」，效果一样但不用维护兄弟指针。

use serde_json::{json, Value};

/// 对应 NestedInlines2FlattedSpansHybrid（transform.go:23-199）。
pub fn nested_inlines_to_flatted_spans(tree: &mut Value) {
    let mut tags: Vec<String> = Vec::new();
    flatten_children(tree, &mut tags, false);
}

/// 把 node 的 Children 逐个展开，结果写回 Children。
fn flatten_children(node: &mut Value, tags: &mut Vec<String>, in_table: bool) {
    // 表格单元格里的公式要额外处理竖线（siyuan#9227）
    let in_table = in_table
        || node.get("Type").and_then(Value::as_str) == Some("NodeTableCell");
    let Some(children) = node.get_mut("Children").and_then(Value::as_array_mut) else {
        return;
    };
    let old = std::mem::take(children);
    let mut out: Vec<Value> = Vec::with_capacity(old.len());
    for child in old {
        let mut produced = flatten_node(child, tags, in_table);
        out.append(&mut produced);
    }
    if let Some(children) = node.get_mut("Children").and_then(Value::as_array_mut) {
        *children = out;
    }
}

/// 展开单个节点，返回它在该位置应该产生的节点序列。
fn flatten_node(node: Value, tags: &mut Vec<String>, in_table: bool) -> Vec<Value> {
    let node_type = node
        .get("Type")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();

    // 行级容器：把它的内容展平，自己不留
    if let Some(tag) = inline_tag(&node_type) {
        tags.push(tag.to_string());
        let mut node = node;
        flatten_children(&mut node, tags, in_table);
        tags.pop();

        // 链接特殊：内容变成带 href 的 TextMark
        if node_type == "NodeLink" {
            let href = children_of(&node)
                .iter()
                .find(|child| child.get("Type").and_then(Value::as_str) == Some("NodeLinkDest"))
                .map(data_str)
                .unwrap_or_default();
            let title = children_of(&node)
                .iter()
                .find(|child| child.get("Type").and_then(Value::as_str) == Some("NodeLinkTitle"))
                .map(data_str)
                .unwrap_or_default();
            let mut out = children_of(&node).to_vec();
            for child in &mut out {
                if child.get("Type").and_then(Value::as_str) == Some("NodeTextMark") {
                    child["TextMarkAHref"] = json!(href);
                    if !title.is_empty() {
                        child["TextMarkATitle"] = json!(title);
                    }
                }
            }
            return out;
        }
        return children_of(&node).to_vec();
    }

    // 文本类：在外层有 tag 时包成 TextMark
    if is_inline_text(&node_type) {
        if tags.is_empty() {
            return vec![node];
        }
        let mark_type = merge_text_mark_types(&[tags.join(" ").as_str()], &[]);
        if node_type == "NodeInlineMathContent" {
            return vec![json!({
                "Type": "NodeTextMark",
                "TextMarkType": mark_type,
                "TextMarkTextContent": "",
                "TextMarkInlineMathContent": escape_html(&data_str(&node)),
                "Children": [],
            })];
        }
        if node_type == "NodeBackslash" {
            let content = children_of(&node)
                .iter()
                .find(|child| {
                    child.get("Type").and_then(Value::as_str) == Some("NodeBackslashContent")
                })
                .map(|child| escape_html(&data_str(child)))
                .unwrap_or_default();
            return vec![json!({
                "Type": "NodeTextMark",
                "TextMarkType": mark_type,
                "TextMarkTextContent": content,
                "Children": [],
            })];
        }
        let mut content = escape_html(&data_str(&node));
        // 粘贴 Markdown 时行级元素里的双引号不再转成实体（siyuan#14503）
        content = content.replace("&quot;", "\"");
        return vec![json!({
            "Type": "NodeTextMark",
            "TextMarkType": mark_type,
            "TextMarkTextContent": content,
            "Children": [],
        })];
    }

    // 已有的 TextMark：把外层类型合并进去
    if node_type == "NodeTextMark" {
        if tags.is_empty() {
            return vec![node];
        }
        let mut node = node;
        let own = node
            .get("TextMarkType")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        let merged = merge_text_mark_types(&[tags.join(" ").as_str()], &[own.as_str()]);
        if !merged.is_empty() {
            node["TextMarkType"] = json!(merged);
        }
        flatten_children(&mut node, &mut Vec::new(), in_table);
        return vec![node];
    }

    // 其它节点：递归处理孩子，自己留着
    let mut node = node;
    flatten_children(&mut node, tags, in_table);
    vec![node]
}

/// 行级容器 → 对应的 data-type 名。
fn inline_tag(node_type: &str) -> Option<&'static str> {
    match node_type {
        "NodeCodeSpan" => Some("code"),
        "NodeTag" => Some("tag"),
        "NodeInlineMath" => Some("inline-math"),
        "NodeEmphasis" => Some("em"),
        "NodeStrong" => Some("strong"),
        "NodeStrikethrough" => Some("s"),
        "NodeMark" => Some("mark"),
        "NodeUnderline" => Some("u"),
        "NodeSub" => Some("sub"),
        "NodeSup" => Some("sup"),
        "NodeKbd" => Some("kbd"),
        "NodeLink" => Some("a"),
        "NodeBlockRef" => Some("block-ref"),
        _ => None,
    }
}

/// 会被包成 TextMark 的文本类节点。
fn is_inline_text(node_type: &str) -> bool {
    matches!(
        node_type,
        "NodeText"
            | "NodeCodeSpanContent"
            | "NodeInlineMathContent"
            | "NodeLinkText"
            | "NodeBlockRefID"
            | "NodeHTMLEntity"
            | "NodeBackslash"
    )
}

fn children_of(node: &Value) -> &[Value] {
    node.get("Children")
        .and_then(Value::as_array)
        .map(|children| children.as_slice())
        .unwrap_or(&[])
}

fn data_str(node: &Value) -> String {
    node.get("Data")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string()
}

/// 对应 html.EscapeHTML：只转义 & < > "。
fn escape_html(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            other => out.push(other),
        }
    }
    out
}

/// 对应 mergeTextMarkTypes：去重合并，跳过空串和 text。
fn merge_text_mark_types(groups: &[&str], extra: &[&str]) -> String {
    let mut merged: Vec<String> = Vec::new();
    for group in groups.iter().chain(extra.iter()) {
        for typ in group.split(' ') {
            if typ.is_empty() || typ == "text" {
                continue;
            }
            if !merged.iter().any(|existing| existing == typ) {
                merged.push(typ.to_string());
            }
        }
    }
    merged.join(" ")
}

/// 对应 TextMarks2Inlines（transform.go:444-512）。
///
/// default 配置下 AST 里本来就没有 TextMark（那是 DOM 那边才有的），
/// 但 Md2BlockDOM 一样会跑，所以这里也要实现：把 TextMark 还原成 inline 节点。
pub fn text_marks_to_inlines(tree: &mut Value, parse_options: &crate::md::Options) {
    let Some(children) = tree.get_mut("Children").and_then(Value::as_array_mut) else {
        return;
    };
    let old = std::mem::take(children);
    let mut out: Vec<Value> = Vec::with_capacity(old.len());
    for child in old {
        out.push(text_mark_to_inline(child, parse_options));
    }
    if let Some(children) = tree.get_mut("Children").and_then(Value::as_array_mut) {
        *children = out;
    }
}

fn text_mark_to_inline(mut node: Value, parse_options: &crate::md::Options) -> Value {
    if let Some(children) = node.get_mut("Children").and_then(Value::as_array_mut) {
        let old = std::mem::take(children);
        let mut out: Vec<Value> = Vec::with_capacity(old.len());
        for child in old {
            out.push(text_mark_to_inline(child, parse_options));
        }
        if let Some(children) = node.get_mut("Children").and_then(Value::as_array_mut) {
            *children = out;
        }
    }

    if node.get("Type").and_then(Value::as_str) != Some("NodeTextMark") {
        return node;
    }
    let occlusion = node
        .get("TextMarkFlashcardOcclusionID")
        .and_then(Value::as_str)
        .unwrap_or("");
    if !occlusion.is_empty() {
        return node;
    }
    let mark_type = node
        .get("TextMarkType")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let (node_type, open, close) = match mark_type.as_str() {
        "sup" => ("NodeSup", "NodeSupOpenMarker", "NodeSupCloseMarker"),
        "sub" => ("NodeSub", "NodeSubOpenMarker", "NodeSubCloseMarker"),
        "em" => ("NodeEmphasis", "NodeEmA6kOpenMarker", "NodeEmA6kCloseMarker"),
        "strong" => (
            "NodeStrong",
            "NodeStrongA6kOpenMarker",
            "NodeStrongA6kCloseMarker",
        ),
        "mark" => ("NodeMark", "NodeMark2OpenMarker", "NodeMark2CloseMarker"),
        "s" => (
            "NodeStrikethrough",
            "NodeStrikethrough2OpenMarker",
            "NodeStrikethrough2CloseMarker",
        ),
        _ => return node,
    };

    // 把内容当成一段 Markdown 行内语法重新解析
    let content = node
        .get("TextMarkTextContent")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let parsed = crate::md::parse_with(&format!("{content}\n"), parse_options);
    let nodes = parsed
        .get("Children")
        .and_then(Value::as_array)
        .and_then(|children| children.first())
        .and_then(|paragraph| paragraph.get("Children"))
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();

    let mut children: Vec<Value> = Vec::with_capacity(nodes.len() + 2);
    children.push(json!({"Type": open}));
    for child in nodes {
        children.push(child);
    }
    children.push(json!({"Type": close}));

    let mut out = json!({"Type": node_type, "Children": children});
    if let Some(props) = node.get("Properties") {
        out["Properties"] = props.clone();
    }
    out
}
