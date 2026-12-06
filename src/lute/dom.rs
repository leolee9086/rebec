//! 一个够用的 HTML DOM：分词 + 建树，外加 Arena 式的节点操作。
//!
//! 为什么要自己写：Lute 的 DOM 转换（`VditorDOM2Md` / `HTML2Md` / `BlockDOM2Md`）都建立在
//! `golang.org/x/net/html` 之上，rebec 之前只有行内 HTML 的扫描器，没有树。
//!
//! 刻意不做完整 HTML5 解析：输入是 Vditor / 思源自己产出的 DOM，结构是良构的。
//! 所以这里只覆盖：文本、开始标签（含属性与自闭合）、结束标签、注释、doctype，
//! 以及空元素表。遇到没闭合的标签就按栈补，不玩“隐含结束标签”那套插入规则。
//!
//! 节点之间用 Arena 下标互相引用（Parent / FirstChild / NextSibling），
//! 因为 Lute 那边的算法到处在沿着这些指针走。

/// 节点下标。0 永远是文档节点。
pub type NodeId = usize;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum NodeKind {
    /// 整个文档（虚拟根）
    Document,
    Element,
    Text,
    Comment,
    Doctype,
}

pub struct DomNode {
    pub kind: NodeKind,
    /// 元素名（小写）。非元素为空。
    pub name: String,
    pub attrs: Vec<(String, String)>,
    pub children: Vec<NodeId>,
    pub parent: Option<NodeId>,
    /// 文本/注释/doctype 的内容。
    pub data: String,
}

pub struct Dom {
    pub nodes: Vec<DomNode>,
}

/// 空元素：没有结束标签，也不入栈。
const VOID_ELEMENTS: &[&str] = &[
    "area", "base", "br", "col", "embed", "hr", "img", "input", "link", "meta", "param", "source",
    "track", "wbr",
];

/// 内容按原文处理的元素：里面的 `<` 不当标签。
const RAW_TEXT_ELEMENTS: &[&str] = &["script", "style"];

/// 遇到这些开始标签时，当前打开的 `<p>` 会自动闭合（HTML 规范里 p 的结束标记省略规则）。
const CLOSES_P: &[&str] = &[
    "address", "article", "aside", "blockquote", "details", "div", "dl", "fieldset", "figcaption",
    "figure", "footer", "form", "h1", "h2", "h3", "h4", "h5", "h6", "header", "hgroup", "hr",
    "main", "menu", "nav", "ol", "p", "pre", "section", "table", "ul",
];

impl Dom {
    fn push_node(&mut self, node: DomNode) -> NodeId {
        self.nodes.push(node);
        self.nodes.len() - 1
    }

    pub fn kind(&self, id: NodeId) -> NodeKind {
        self.nodes[id].kind
    }

    /// 元素名，小写。非元素返回空串。
    pub fn tag(&self, id: NodeId) -> &str {
        &self.nodes[id].name
    }

    pub fn attr(&self, id: NodeId, name: &str) -> Option<&str> {
        self.nodes[id]
            .attrs
            .iter()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.as_str())
    }

    pub fn set_attr(&mut self, id: NodeId, name: &str, value: &str) {
        for (key, existing) in self.nodes[id].attrs.iter_mut() {
            if key == name {
                *existing = value.to_string();
                return;
            }
        }
        self.nodes[id]
            .attrs
            .push((name.to_string(), value.to_string()));
    }

    pub fn remove_attr(&mut self, id: NodeId, name: &str) {
        self.nodes[id].attrs.retain(|(key, _)| key != name);
    }

    pub fn parent(&self, id: NodeId) -> Option<NodeId> {
        self.nodes[id].parent
    }

    pub fn children(&self, id: NodeId) -> &[NodeId] {
        &self.nodes[id].children
    }

    pub fn first_child(&self, id: NodeId) -> Option<NodeId> {
        self.nodes[id].children.first().copied()
    }

    /// 子树里所有节点（含自己），先序遍历。
    ///
    /// Lute 里这些「遍历整棵子树做归一化」的地方都是直接递归，
    /// 但 Rust 这边一边改一边递归会撞借用检查，所以先取一份下标清单再逐个改。
    pub fn descendants(&self, id: NodeId) -> Vec<NodeId> {
        let mut out = Vec::new();
        let mut stack = vec![id];
        while let Some(current) = stack.pop() {
            out.push(current);
            // 逆序入栈，保证出栈顺序是正序
            for &child in self.nodes[current].children.iter().rev() {
                stack.push(child);
            }
        }
        out
    }

    /// 下一个兄弟节点。
    pub fn next_sibling(&self, id: NodeId) -> Option<NodeId> {
        let parent = self.nodes[id].parent?;
        let siblings = &self.nodes[parent].children;
        let index = siblings.iter().position(|&child| child == id)?;
        siblings.get(index + 1).copied()
    }

    pub fn previous_sibling(&self, id: NodeId) -> Option<NodeId> {
        let parent = self.nodes[id].parent?;
        let siblings = &self.nodes[parent].children;
        let index = siblings.iter().position(|&child| child == id)?;
        if index == 0 {
            return None;
        }
        siblings.get(index - 1).copied()
    }

    pub fn append_child(&mut self, parent: NodeId, child: NodeId) {
        if let Some(old) = self.nodes[child].parent {
            self.nodes[old].children.retain(|&item| item != child);
        }
        self.nodes[child].parent = Some(parent);
        self.nodes[parent].children.push(child);
    }

    /// 把 child 插到 parent 的最前面。
    pub fn prepend_child(&mut self, parent: NodeId, child: NodeId) {
        if let Some(old) = self.nodes[child].parent {
            self.nodes[old].children.retain(|&item| item != child);
        }
        self.nodes[child].parent = Some(parent);
        self.nodes[parent].children.insert(0, child);
    }

    /// 新建一个元素节点（还没挂到树上）。
    pub fn push_element(&mut self, name: &str, attrs: Vec<(String, String)>) -> NodeId {
        self.push_node(DomNode {
            kind: NodeKind::Element,
            name: name.to_string(),
            attrs,
            children: Vec::new(),
            parent: None,
            data: String::new(),
        })
    }
    /// 新建一个文本节点（还没挂到树上）。
    pub fn push_text(&mut self, data: &str) -> NodeId {
        self.push_node(DomNode {
            kind: NodeKind::Text,
            name: String::new(),
            attrs: Vec::new(),
            children: Vec::new(),
            parent: None,
            data: data.to_string(),
        })
    }

    /// 把 child 插到 anchor 前面（同一个父节点）。
    pub fn insert_before(&mut self, anchor: NodeId, child: NodeId) {
        let Some(parent) = self.nodes[anchor].parent else {
            return;
        };
        if let Some(old) = self.nodes[child].parent {
            self.nodes[old].children.retain(|&item| item != child);
        }
        self.nodes[child].parent = Some(parent);
        let index = self.nodes[parent]
            .children
            .iter()
            .position(|&item| item == anchor)
            .unwrap_or(0);
        self.nodes[parent].children.insert(index, child);
    }
    /// 把 child 插到 anchor 后面（同一个父节点）。
    pub fn insert_after(&mut self, anchor: NodeId, child: NodeId) {
        let Some(parent) = self.nodes[anchor].parent else {
            return;
        };
        if let Some(old) = self.nodes[child].parent {
            self.nodes[old].children.retain(|&item| item != child);
        }
        self.nodes[child].parent = Some(parent);
        let index = self.nodes[parent]
            .children
            .iter()
            .position(|&item| item == anchor)
            .unwrap_or(self.nodes[parent].children.len());
        self.nodes[parent].children.insert(index + 1, child);
    }

    /// 摘掉一个节点（它的子树还留在 Arena 里，但不再挂在树上）。
    pub fn unlink(&mut self, id: NodeId) {
        if let Some(parent) = self.nodes[id].parent {
            self.nodes[parent].children.retain(|&item| item != id);
            self.nodes[id].parent = None;
        }
    }

    /// 整棵子树的纯文本（对应 html.Node 的 Text()）。
    pub fn text_content(&self, id: NodeId) -> String {
        let mut out = String::new();
        self.collect_text(id, &mut out);
        out
    }

    fn collect_text(&self, id: NodeId, out: &mut String) {
        match self.nodes[id].kind {
            NodeKind::Text => out.push_str(&self.nodes[id].data),
            NodeKind::Element | NodeKind::Document => {
                for &child in &self.nodes[id].children {
                    self.collect_text(child, out);
                }
            }
            _ => {}
        }
    }

    /// 对应 Go 的 `util.DomText`（`util/html.go:235-249`）：取子树文本，
    /// 但**跳过** `data-render` 是 1 或 2 的子树（浮动工具栏、代码块预览等）。
    ///
    /// 不跳过的话，数学公式那种「一份标记 + 一份预览」的结构会把内容算两遍，
    /// `$foo$` 会变成 `$foofoo$`。
    pub fn dom_text(&self, id: NodeId) -> String {
        let mut out = String::new();
        if self.nodes[id].kind == NodeKind::Text {
            out.push_str(&self.nodes[id].data);
            return out;
        }
        for &child in &self.nodes[id].children {
            self.collect_dom_text(child, &mut out);
        }
        out
    }

    fn collect_dom_text(&self, id: NodeId, out: &mut String) {
        if let Some(render) = self.attr(id, "data-render") {
            if render == "1" || render == "2" {
                return;
            }
        }
        match self.nodes[id].kind {
            NodeKind::Text => out.push_str(&self.nodes[id].data),
            NodeKind::Element | NodeKind::Document => {
                for &child in &self.nodes[id].children {
                    self.collect_dom_text(child, out);
                }
            }
            _ => {}
        }
    }

    /// 序列化回 HTML，用来核对“解析再输出”是否稳定。
    pub fn to_html(&self, id: NodeId) -> String {
        let mut out = String::new();
        self.write_node(id, &mut out);
        out
    }

    fn write_node(&self, id: NodeId, out: &mut String) {
        let node = &self.nodes[id];
        match node.kind {
            NodeKind::Document => {
                for &child in &node.children {
                    self.write_node(child, out);
                }
            }
            NodeKind::Text => out.push_str(&node.data),
            NodeKind::Comment => {
                out.push_str("<!--");
                out.push_str(&node.data);
                out.push_str("-->");
            }
            NodeKind::Doctype => {
                out.push_str("<!DOCTYPE ");
                out.push_str(&node.data);
                out.push('>');
            }
            NodeKind::Element => {
                out.push('<');
                out.push_str(&node.name);
                for (key, value) in &node.attrs {
                    out.push(' ');
                    out.push_str(key);
                    out.push_str("=\"");
                    out.push_str(&escape_attr_value(value));
                    out.push('"');
                }
                if VOID_ELEMENTS.contains(&node.name.as_str()) {
                    // Lute 的 html.Render 对空元素输出自闭合形式（html/render.go:172-178），
                    // 脚注里的 <hr class="footnotes-defs-hr"/> 就是靠这个保住斜杠的。
                    out.push_str("/>");
                } else {
                    out.push('>');
                    for &child in &node.children {
                        self.write_node(child, out);
                    }
                    out.push_str("</");
                    out.push_str(&node.name);
                    out.push('>');
                }
            }
        }
    }
}

/// 对应 Go html 包里 Render 对属性值的转义。
///
/// 注意它和 `escape_html_str` 不是一套：这里双引号写成 `&#34;`、单引号写成 `&#39;`，
/// 而 `escape_html_str` 用的是 `&quot;`。Protyle 的 data-content 属性靠这个还原。
fn escape_attr_value(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for ch in value.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '\'' => out.push_str("&#39;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&#34;"),
            '\r' => out.push_str("&#13;"),
            other => out.push(other),
        }
    }
    out
}

/// 解析一段 HTML，返回 Arena 和文档节点下标。
pub fn parse_html(input: &str) -> (Dom, NodeId) {
    let mut dom = Dom {
        nodes: Vec::with_capacity(64),
    };
    let root = dom.push_node(DomNode {
        kind: NodeKind::Document,
        name: String::new(),
        attrs: Vec::new(),
        children: Vec::new(),
        parent: None,
        data: String::new(),
    });

    // 打开的元素栈，栈底是文档
    let mut stack: Vec<NodeId> = vec![root];
    let bytes = input.as_bytes();
    let mut index = 0usize;
    let mut text_start = 0usize;

    let flush_text = |dom: &mut Dom, stack: &[NodeId], from: usize, to: usize| {
        if to <= from {
            return;
        }
        let raw = &input[from..to];
        if raw.is_empty() {
            return;
        }
        let data = unescape_entities(raw);
        let node = dom.push_node(DomNode {
            kind: NodeKind::Text,
            name: String::new(),
            attrs: Vec::new(),
            children: Vec::new(),
            parent: None,
            data,
        });
        let parent = *stack.last().unwrap();
        dom.append_child(parent, node);
    };

    while index < bytes.len() {
        if bytes[index] != b'<' {
            index += 1;
            continue;
        }
        // 属性和注释中的 > 不结束当前标签。
        let rest = &input[index + 1..];
        let end = if let Some(body) = rest.strip_prefix("!--") {
            body.find("-->").map(|at| at + 5)
        } else {
            tag_end(rest.as_bytes())
        };
        let Some(end) = end else { break };
        let close = index + 1 + end;
        let inner = &input[index + 1..close];
        if inner.starts_with('!') {
            flush_text(&mut dom, &stack, text_start, index);
            let body = inner.trim_start_matches('!');
            let (kind, data) = if body.as_bytes().get(..7).is_some_and(|prefix| prefix.eq_ignore_ascii_case(b"doctype")) {
                (NodeKind::Doctype, body[7..].trim().to_string())
            } else {
                let comment = body.trim_start_matches('-').trim_end_matches('-');
                (NodeKind::Comment, comment.to_string())
            };
            let node = dom.push_node(DomNode {
                kind,
                name: String::new(),
                attrs: Vec::new(),
                children: Vec::new(),
                parent: None,
                data,
            });
            let parent = *stack.last().unwrap();
            dom.append_child(parent, node);
            index = close + 1;
            text_start = index;
            continue;
        }
        if inner.starts_with('/') {
            flush_text(&mut dom, &stack, text_start, index);
            let name = inner[1..].trim().to_ascii_lowercase();
            // 找到栈里最近的同名元素并弹到它
            if let Some(position) = stack
                .iter()
                .rposition(|&id| id != root && dom.tag(id) == name)
            {
                stack.truncate(position);
            }
            index = close + 1;
            text_start = index;
            continue;
        }
        // 开始标签：名字后面是属性
        let name_end = inner
            .find(|ch: char| ch.is_whitespace() || ch == '/')
            .unwrap_or(inner.len());
        let name = inner[..name_end].to_ascii_lowercase();
        if name.is_empty() {
            index += 1;
            continue;
        }
        flush_text(&mut dom, &stack, text_start, index);
        // HTML 规范里 p 的结束标记可以省略：遇到这些块级开始标签时，
        // 当前打开的 `<p>` 会先被关掉。Vditor 的 DOM 里常见
        // `<p>lu<div data-type="math-block">…</div>te</p>` 这种写法，
        // 标准解析器会把它拆成 `<p>lu</p><div>…</div>te<p></p>`，
        // 后续的 AST 结构完全取决于这一步。
        if CLOSES_P.contains(&name.as_str()) {
            while stack.len() > 1 && dom.tag(*stack.last().unwrap()) == "p" {
                stack.pop();
            }
        }
        let self_closing = inner.trim_end().ends_with('/');
        let attrs = parse_attrs(&inner[name_end..]);
        let node = dom.push_node(DomNode {
            kind: NodeKind::Element,
            name: name.clone(),
            attrs,
            children: Vec::new(),
            parent: None,
            data: String::new(),
        });
        let parent = *stack.last().unwrap();
        dom.append_child(parent, node);
        index = close + 1;
        text_start = index;

        if RAW_TEXT_ELEMENTS.contains(&name.as_str()) && !self_closing {
            // script/style 里的内容按原文收，直到对应的结束标签
            let closing = format!("</{name}");
            let lowered = input[index..].to_ascii_lowercase();
            if let Some(rel) = lowered.find(&closing) {
                let raw = &input[index..index + rel];
                if !raw.is_empty() {
                    let text_node = dom.push_node(DomNode {
                        kind: NodeKind::Text,
                        name: String::new(),
                        attrs: Vec::new(),
                        children: Vec::new(),
                        parent: None,
                        data: raw.to_string(),
                    });
                    dom.append_child(node, text_node);
                }
                let end = input[index + rel..].find('>').map(|pos| index + rel + pos + 1);
                index = end.unwrap_or(bytes.len());
                text_start = index;
            }
            continue;
        }
        if !self_closing && !VOID_ELEMENTS.contains(&name.as_str()) {
            stack.push(node);
        }
    }
    flush_text(&mut dom, &stack, text_start, bytes.len());
    (dom, root)
}

fn tag_end(bytes: &[u8]) -> Option<usize> {
    let mut quote = None;
    for (index, byte) in bytes.iter().copied().enumerate() {
        match quote {
            Some(mark) if byte == mark => quote = None,
            None if matches!(byte, b'"' | b'\'') => quote = Some(byte),
            None if byte == b'>' => return Some(index),
            _ => {}
        }
    }
    None
}

/// 解析开始标签里的属性串。
fn parse_attrs(input: &str) -> Vec<(String, String)> {
    let mut attrs = Vec::new();
    let bytes = input.as_bytes();
    let mut index = 0usize;
    while index < bytes.len() {
        while index < bytes.len() && (bytes[index].is_ascii_whitespace() || bytes[index] == b'/') {
            index += 1;
        }
        if index >= bytes.len() {
            break;
        }
        let name_start = index;
        while index < bytes.len()
            && !bytes[index].is_ascii_whitespace()
            && bytes[index] != b'='
            && bytes[index] != b'/'
        {
            index += 1;
        }
        let name = input[name_start..index].to_ascii_lowercase();
        while index < bytes.len() && bytes[index].is_ascii_whitespace() {
            index += 1;
        }
        let mut value = String::new();
        if index < bytes.len() && bytes[index] == b'=' {
            index += 1;
            while index < bytes.len() && bytes[index].is_ascii_whitespace() {
                index += 1;
            }
            if index < bytes.len() && (bytes[index] == b'"' || bytes[index] == b'\'') {
                let quote = bytes[index];
                index += 1;
                let value_start = index;
                while index < bytes.len() && bytes[index] != quote {
                    index += 1;
                }
                value = unescape_entities(&input[value_start..index]);
                index += 1;
            } else {
                let value_start = index;
                while index < bytes.len()
                    && !bytes[index].is_ascii_whitespace()
                    && bytes[index] != b'/'
                {
                    index += 1;
                }
                value = unescape_entities(&input[value_start..index]);
            }
        }
        if !name.is_empty() {
            attrs.push((name, value));
        }
    }
    attrs
}

/// 解 HTML 实体。完整实体表在 Lute 的 html/entity.go（101 KB），这里只覆盖常用与数字实体。
pub fn unescape_entities(input: &str) -> String {
    if !input.contains('&') {
        return input.to_string();
    }
    let mut out = String::with_capacity(input.len());
    let mut rest = input;
    while let Some(pos) = rest.find('&') {
        out.push_str(&rest[..pos]);
        let tail = &rest[pos..];
        // HTML 实体名最长可以到三十几个字符（`CounterClockwiseContourIntegral`），
        // 这里的上限只是防跑飞，别设太小——`ZeroWidthSpace` 就有 14 个字符。
        let Some(end) = tail.find(';').filter(|&end| end <= 40) else {
            out.push('&');
            rest = &tail[1..];
            continue;
        };
        let entity = &tail[1..end];
        let decoded = match entity {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            "nbsp" => Some('\u{a0}'),
            "ZeroWidthSpace" => Some('\u{200b}'),
            "zwnj" => Some('\u{200c}'),
            "zwj" => Some('\u{200d}'),
            "thinsp" => Some('\u{2009}'),
            "ensp" => Some('\u{2002}'),
            "emsp" => Some('\u{2003}'),
            "hellip" => Some('\u{2026}'),
            "mdash" => Some('\u{2014}'),
            "ndash" => Some('\u{2013}'),
            "lsquo" => Some('\u{2018}'),
            "rsquo" => Some('\u{2019}'),
            "ldquo" => Some('\u{201c}'),
            "rdquo" => Some('\u{201d}'),
            "middot" => Some('\u{00b7}'),
            "times" => Some('\u{00d7}'),
            _ => entity.strip_prefix('#').and_then(|number| {
                let code = if let Some(hex) = number.strip_prefix('x').or(number.strip_prefix('X')) {
                    u32::from_str_radix(hex, 16).ok()?
                } else {
                    number.parse::<u32>().ok()?
                };
                char::from_u32(code)
            }),
        };
        match decoded {
            Some(ch) => {
                out.push(ch);
                rest = &tail[end + 1..];
            }
            None => {
                out.push('&');
                rest = &tail[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn first_element(dom: &Dom, id: NodeId) -> NodeId {
        dom.first_child(id).expect("应有子元素")
    }

    #[test]
    fn 解析标签与属性() {
        let (dom, root) = parse_html("<p id=\"x\" class='y'>hi</p>");
        let p = first_element(&dom, root);
        assert_eq!(dom.tag(p), "p");
        assert_eq!(dom.attr(p, "id"), Some("x"));
        assert_eq!(dom.attr(p, "class"), Some("y"));
        assert_eq!(dom.text_content(p), "hi");
    }

    #[test]
    fn 空元素不入栈() {
        let (dom, root) = parse_html("<p>a<br>b</p>");
        let p = first_element(&dom, root);
        assert_eq!(dom.children(p).len(), 3, "br 应该是 p 的孩子，而不是包住后面的文本");
    }

    #[test]
    fn 解实体() {
        let (dom, root) = parse_html("<p>&lt;a&gt; &amp; &#66;</p>");
        let p = first_element(&dom, root);
        assert_eq!(dom.text_content(p), "<a> & B");
    }

    #[test]
    fn 序列化能回环() {
        let html = "<div><p>a</p><p>b</p></div>";
        let (dom, root) = parse_html(html);
        assert_eq!(dom.to_html(root), html);
    }
}
