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
struct AstBuilder {
    stack: Vec<Value>,
}

impl AstBuilder {
    fn new() -> Self {
        Self {
            stack: vec![json!({"Type": "NodeDocument", "Children": []})],
        }
    }

    fn push(&mut self, node: Value) {
        let tip = self.stack.last_mut().expect("栈底永远在");
        if let Some(children) = tip.get_mut("Children").and_then(Value::as_array_mut) {
            children.push(node);
        }
    }

    /// 进入一个新节点：先挂上去，再把它当成新的栈顶。
    fn enter(&mut self, node: Value) {
        self.push(node);
        let tip = self.stack.last_mut().expect("栈底永远在");
        let taken = tip
            .get_mut("Children")
            .and_then(Value::as_array_mut)
            .and_then(|children| children.pop())
            .expect("刚挂上的孩子一定在");
        self.stack.push(taken);
    }

    fn leave(&mut self) {
        if self.stack.len() <= 1 {
            return;
        }
        let done = self.stack.pop().expect("栈里至少两层");
        self.push(done);
    }

    fn finish(mut self) -> Value {
        while self.stack.len() > 1 {
            self.leave();
        }
        self.stack.pop().expect("至少有个文档节点")
    }
}

/// 对应 VditorDOM2Md。
pub fn vditor_dom_to_md(html: &str, options: &RenderOptions) -> String {
    let mut cleaned = html.replace(FRONT_END_CARET, "");
    cleaned = cleaned.replace("\t\n", "\n");
    cleaned = cleaned.replace("    \n", "  \n");

    let (dom, root) = parse_html(&cleaned);
    let mut builder = AstBuilder::new();
    for child in dom.children(root).to_vec() {
        gen_ast(&dom, child, &mut builder, options);
    }
    let tree = builder.finish();

    let markdown = super::format::FormatRenderer::new(options).render(&tree);
    markdown.replace('\u{200b}', "")
}

/// 对应 genASTByVditorDOM。
///
/// 目前覆盖已读完源码的那部分标签；其余一律继续走孩子，避免静默丢内容。
fn gen_ast(dom: &Dom, id: NodeId, builder: &mut AstBuilder, options: &RenderOptions) {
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
        builder.push(json!({"Type": "NodeText", "Data": content}));
        return;
    }
    if dom.kind(id) != NodeKind::Element {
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
        "br" => {
            builder.push(json!({"Type": "NodeHardBreak", "Data": ""}));
        }
        "ul" | "ol" => {
            builder.enter(json!({"Type": "NodeList", "Children": []}));
            for child in dom.children(id).to_vec() {
                gen_ast(dom, child, builder, options);
            }
            builder.leave();
        }
        "li" => {
            builder.enter(json!({"Type": "NodeListItem", "Children": []}));
            for child in dom.children(id).to_vec() {
                gen_ast(dom, child, builder, options);
            }
            builder.leave();
        }
        "blockquote" => {
            builder.enter(json!({"Type": "NodeBlockquote", "Children": []}));
            for child in dom.children(id).to_vec() {
                gen_ast(dom, child, builder, options);
            }
            builder.leave();
        }
        _ => {
            for child in dom.children(id).to_vec() {
                gen_ast(dom, child, builder, options);
            }
        }
    }
}
