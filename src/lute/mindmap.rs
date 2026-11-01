//! 脑图：把列表 Markdown 原文转成 ECharts 树图 JSON，对应 Lute 的 render/mindmap.go。
//!
//! 用途是给 Vditor 和思源的脑图代码块提供 `data-code` 属性，前端直接拿去渲染。
//!
//! 两个入口不一样：
//! - `echarts_mindmap_str` 返回原始 JSON（对应 `EChartsMindmapStr`）；
//! - `echarts_mindmap` 再把 JSON 做一遍 URL 编码（对应 `EChartsMindmap`），
//!   写进 HTML 属性的是后面这个。

use serde_json::Value;

use super::render_base::{data_bytes, find_child_by_type};

const CARET: char = '\u{2038}';

/// 对应 `EChartsMindmap`：先出 JSON 再做 URL 编码，返回值直接写进属性。
pub fn echarts_mindmap(list_content: &str) -> String {
    let encoded = super::html::encode_destination(echarts_mindmap_str(list_content).as_bytes());
    String::from_utf8_lossy(&encoded).into_owned()
}

/// 对应 `EChartsMindmapStr`：只出 JSON。
pub fn echarts_mindmap_str(list_content: &str) -> String {
    let source = list_content.replace(CARET, "");
    // Lute 这里用 parse.NewOptions() 重新解析一遍，rebec 的 md 默认配置就是对齐它的
    let tree: Value = match serde_json::from_str(&crate::md::parse_to_json(&source)) {
        Ok(tree) => tree,
        Err(_) => return "{}".to_string(),
    };

    let children = tree.get("Children").and_then(Value::as_array);
    let first_is_list = children
        .and_then(|items| items.first())
        .map(|first| first.get("Type").and_then(Value::as_str) == Some("NodeList"))
        .unwrap_or(false);
    if !first_is_list {
        return "{}".to_string();
    }

    let lists: Vec<&Value> = children
        .map(|items| {
            items
                .iter()
                .filter(|item| item.get("Type").and_then(Value::as_str) == Some("NodeList"))
                .collect()
        })
        .unwrap_or_default();

    let mut buf = String::new();
    if need_root(&lists) {
        buf.push_str("{\"name\": \"Root\", \"children\": [");
        write_items(&lists, &mut buf);
        buf.push_str("]}");
    } else {
        write_items(&lists, &mut buf);
    }
    buf
}

/// 对应 `needRoot`：根下不是“恰好一个列表、列表里恰好一个项”就要包一层 Root。
fn need_root(lists: &[&Value]) -> bool {
    if lists.len() != 1 {
        return true;
    }
    list_items(lists[0]).len() != 1
}

fn list_items<'a>(list: &'a Value) -> Vec<&'a Value> {
    list.get("Children")
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter(|item| {
                    item.get("Type").and_then(Value::as_str) == Some("NodeListItem")
                })
                .collect()
        })
        .unwrap_or_default()
}

/// 把所有列表下的列表项用 `, ` 连起来，对应 Lute 退出时补逗号的那段。
fn write_items(lists: &[&Value], buf: &mut String) {
    let mut first = true;
    for list in lists {
        for item in list_items(list) {
            if !first {
                buf.push_str(", ");
            }
            first = false;
            write_item(item, buf);
        }
    }
}

fn write_item(item: &Value, buf: &mut String) {
    let children_list = find_child_by_type(item, "NodeList");
    let label = item
        .get("Children")
        .and_then(Value::as_array)
        .and_then(|items| items.first())
        .map(item_text)
        .unwrap_or_default();
    buf.push_str("{\"name\": \"");
    buf.push_str(&label);
    buf.push('"');
    if let Some(list) = children_list {
        buf.push_str(", \"children\": [");
        let items = list_items(list);
        for (index, child) in items.iter().enumerate() {
            if index > 0 {
                buf.push_str(", ");
            }
            write_item(child, buf);
        }
        buf.push(']');
    }
    buf.push('}');
}

/// 对应 `text`：只收 NodeText 和 NodeLinkText，然后转义反斜杠、双引号，去掉插入符。
fn item_text(node: &Value) -> String {
    fn visit(node: &Value, out: &mut String) {
        let node_type = node.get("Type").and_then(Value::as_str).unwrap_or("");
        if node_type == "NodeList" || node_type == "NodeListItem" {
            // 对应 Lute 里遇到列表/列表项就继续往上走，不往下收文本
            return;
        }
        if node_type == "NodeText" || node_type == "NodeLinkText" {
            out.push_str(&String::from_utf8_lossy(&data_bytes(node)));
        }
        if let Some(children) = node.get("Children").and_then(Value::as_array) {
            for child in children {
                visit(child, out);
            }
        }
    }
    let mut out = String::new();
    visit(node, &mut out);
    out.replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace(CARET, "")
}
