// 读 fixtures，走 md → Vditor DOM → markdown，输出 JSON。
//
// 这一列对应 Go 基准里的 vditor2md。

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
        let dom = engine.md2vditor_dom(markdown);
        out.push(serde_json::json!({
            "example": example,
            "in": markdown,
            "html": engine.vditor_dom_to_md(&dom),
        }));
    }
    println!("{}", serde_json::to_string(&out).expect("序列化失败"));
}
