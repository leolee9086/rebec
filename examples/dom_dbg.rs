// 调试用：把一个 markdown 走一遍 Vditor DOM 再转回来，把中间产物都打出来。
//
// 用法：dom_dbg "- foo"
//       dom_dbg --ast "| `a\\|b` |"   只打印 DOM→AST 那棵树

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let want_ast = args.first().map(|item| item == "--ast").unwrap_or(false);
    let markdown = if want_ast {
        args.get(1).cloned().unwrap_or_default()
    } else {
        args.first().cloned().unwrap_or_default()
    };
    let engine = rebec::lute::Lute::new();
    let dom = engine.md2vditor_dom(&markdown);
    if want_ast {
        println!("DOM: {}", dom.replace('\n', "\\n"));
        println!(
            "AST: {}",
            serde_json::to_string_pretty(&engine.vditor_dom_to_ast(&dom)).expect("序列化失败")
        );
        return;
    }
    println!("DOM:  {}", dom.replace('\n', "\\n"));
    println!("BACK: {}", engine.vditor_dom_to_md(&dom).replace('\n', "\\n"));
}
