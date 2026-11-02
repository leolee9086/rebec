// 对照 Go 的 Spin 系列：把一个 markdown 走一遍四种自旋/转换，打印结果。
//
// 用法：spin_dbg "- [ ] foo"

fn main() {
    let markdown = std::env::args().nth(1).unwrap_or_default();
    let engine = rebec::lute::Lute::new();
    let dom = engine.md2vditor_dom(&markdown);
    println!("DOM  : {:?}", dom);
    println!("FORMAT: {:?}", engine.format(&markdown));
    println!("V2MD : {:?}", engine.vditor_dom_to_md(&dom));
    println!("D2HTML: {:?}", engine.vditor_dom_to_html(&dom));
    println!("SPIN : {:?}", engine.spin_vditor_dom(&dom));
    let ir_dom = engine.md2vditor_ir_dom(&markdown);
    println!("IRD  : {:?}", ir_dom);
    println!("IRMD : {:?}", engine.vditor_dom_to_md(&ir_dom));
    println!("SPINIR: {:?}", engine.spin_vditor_ir_dom(&ir_dom));
    println!("SPINSV: {:?}", engine.spin_vditor_sv_dom(&markdown));
}
