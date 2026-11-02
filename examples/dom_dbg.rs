// 调试用：把一个 markdown 走一遍 Vditor DOM 再转回来，把中间产物都打出来。
//
// 用法：dom_dbg "- foo"

fn main() {
    let markdown = std::env::args().nth(1).unwrap_or_default();
    let engine = rebec::lute::Lute::new();
    let dom = engine.md2vditor_dom(&markdown);
    println!("DOM:  {}", dom.replace('\n', "\\n"));
    println!("BACK: {}", engine.vditor_dom_to_md(&dom).replace('\n', "\\n"));
}
