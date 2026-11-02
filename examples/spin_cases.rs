// 读 fixtures，跑 Spin 系列，输出 JSON 便于和 Go 逐条比对。

use serde_json::Value;

fn main() {
    let path = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "tests/commonmark-fixtures.json".to_string());
    let text = std::fs::read_to_string(&path).expect("读不到 fixtures");
    let cases: Vec<Value> = serde_json::from_str(&text).expect("不是 JSON 数组");

    let engine = rebec::lute::Lute::new();
    let mut out: Vec<Value> = Vec::with_capacity(cases.len());
    for case in &cases {
        let markdown = case.get("markdown").and_then(Value::as_str).unwrap_or("");
        let example = case.get("example").and_then(Value::as_u64).unwrap_or(0);
        // Spin 系列吃的是各自模式的 DOM；这里按 Vditor 自己的调用方式来：
        // 先由 markdown 渲染出该模式的 DOM，再拿去 Spin。
        let vditor_dom = engine.md2vditor_dom(markdown);
        let ir_dom = engine.md2vditor_ir_dom(markdown);
        out.push(serde_json::json!({
            "example": example,
            "in": markdown,
            "vditor2md": engine.vditor_dom_to_md(&vditor_dom),
            "vditor2html": engine.vditor_dom_to_html(&vditor_dom),
            "ir2md": engine.vditor_ir_dom_to_md(&ir_dom),
            "ir2html": engine.vditor_ir_dom_to_html(&ir_dom),
            "spinVditor": engine.spin_vditor_dom(&vditor_dom),
            "spinIr": engine.spin_vditor_ir_dom(&ir_dom),
            "spinSv": engine.spin_vditor_sv_dom(markdown),
        }));
    }
    println!("{}", serde_json::to_string(&out).expect("序列化失败"));
}
