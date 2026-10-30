// 读 fixtures 里的 markdown，用 rebec 的 Md2HTML 渲染，输出 JSON。
//
// 判据是 Vditor 加载的 lute.min.js（见 tools/jsprobe/compare_md2html.cjs）。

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
        out.push(serde_json::json!({
            "example": example,
            "in": markdown,
            "html": engine.md2html(markdown),
        }));
    }
    println!("{}", serde_json::to_string(&out).expect("序列化失败"));
}