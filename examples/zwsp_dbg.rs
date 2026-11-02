// 调试零宽空格（U+200B）在两条路上会不会被吃掉。
//
// 用法（内容都从标准输入读，避免 PowerShell 吃掉参数里的特殊字符）：
//   zwsp_dbg md2dom      markdown → Vditor DOM
//   zwsp_dbg dom2md      Vditor DOM → markdown（内部版，不删 ZWSP）
//   zwsp_dbg count       只数一下标准输入里有几个 U+200B

use std::io::Read;

fn main() {
    let mode = std::env::args().nth(1).unwrap_or_else(|| "count".to_string());
    let mut input = String::new();
    std::io::stdin().read_to_string(&mut input).expect("读不到标准输入");
    let engine = rebec::lute::Lute::new();
    let count = |s: &str| s.matches('\u{200b}').count();
    match mode.as_str() {
        "md2dom" => {
            let dom = engine.md2vditor_dom(&input);
            println!("IN  ZWSP: {}", count(&input));
            println!("OUT ZWSP: {}", count(&dom));
            println!("OUT: {dom:?}");
        }
        "domast" => {
            println!("{}", engine.vditor_dom_to_ast(&input));
        }
        "irast" => {
            println!("{}", engine.vditor_ir_dom_to_ast(&input));
        }
        "ir2md" => {
            let md = engine.vditor_ir_dom_to_md_debug(&input);
            println!("OUT ZWSP: {}", count(&md));
            println!("OUT: {md:?}");
        }
        "dom2md" => {
            let md = engine.vditor_dom_to_md_debug(&input);
            println!("IN  ZWSP: {}", count(&input));
            println!("OUT ZWSP: {}", count(&md));
            println!("OUT: {md:?}");
        }
        _ => println!("ZWSP: {}", count(&input)),
    }
}
