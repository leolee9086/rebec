// 给 dom.rs 补一组单元测试。
const fs = require('node:fs');
const path = 'D:/dev/rebec/src/lute/dom.rs';
let text = fs.readFileSync(path, 'utf8');
if (text.includes('#[cfg(test)]')) { console.log('已有测试'); process.exit(0); }
text += `
#[cfg(test)]
mod tests {
    use super::*;

    fn first_element(dom: &Dom, id: NodeId) -> NodeId {
        dom.first_child(id).expect("应有子元素")
    }

    #[test]
    fn 解析标签与属性() {
        let (dom, root) = parse_html("<p id=\\"x\\" class='y'>hi</p>");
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
`;
fs.writeFileSync(path, text);
console.log('已加测试');
