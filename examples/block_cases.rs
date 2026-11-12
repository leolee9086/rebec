// 读基准里的 blockDOM 列，跑 BlockDOM2Md / BlockDOM2HTML，输出 JSON 便于逐条比对。
//
// 输入是**基准里已有的 blockDOM**（那是 Go 的 Md2BlockDOM 产物），
// 因为 rebec 的 Protyle 渲染器还没写，没法自己造输入。
//
// 用法：block_cases.exe <基准.json>

use serde_json::Value;

fn main() {
    let path = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "tools/jsprobe/go-default-2197.json".to_string());
    let text = std::fs::read_to_string(&path).expect("读不到基准");
    let cases: Vec<Value> = serde_json::from_str(&text).expect("不是 JSON 数组");

    let engine = rebec::lute::Lute::new();
    let mut out: Vec<Value> = Vec::with_capacity(cases.len());
    for case in &cases {
        let dom = case.get("blockDOM").and_then(Value::as_str).unwrap_or("");
        let markdown = case.get("markdown").and_then(Value::as_str).unwrap_or("");
        let example = case.get("example").and_then(Value::as_u64).unwrap_or(0);
        out.push(serde_json::json!({
            "example": example,
            // 反向那两列吃的是基准里的 blockDOM
            "blockDOM2md": engine.block_dom_to_md(dom),
            "blockDOM2html": engine.block_dom_to_html(dom),
            // 正向：markdown 自己渲染出 blockDOM
            "blockDOM": engine.md2block_dom(markdown),
        }));
    }
    println!("{}", serde_json::to_string(&out).expect("序列化失败"));
}
