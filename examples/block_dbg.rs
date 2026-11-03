// 调试 BlockDOM：给一条基准用例的 example 号，打印中间 AST 和最终 Markdown。
//
// 用法：block_dbg.exe <基准.json> <example> [ast|md]

use serde_json::Value;

fn main() {
    let path = std::env::args()
        .nth(1)
        .expect("用法: block_dbg <基准.json> <example> [ast|md]");
    let example: u64 = std::env::args()
        .nth(2)
        .expect("缺 example 号")
        .parse()
        .expect("example 号不是数字");
    let mode = std::env::args().nth(3).unwrap_or_else(|| "md".to_string());

    let text = std::fs::read_to_string(&path).expect("读不到基准");
    let cases: Vec<Value> = serde_json::from_str(&text).expect("不是 JSON 数组");
    let case = cases
        .iter()
        .find(|item| item.get("example").and_then(Value::as_u64) == Some(example))
        .expect("找不到这条用例");
    let dom = case.get("blockDOM").and_then(Value::as_str).unwrap_or("");

    let engine = rebec::lute::Lute::new();
    if mode == "ast" {
        let tree = engine.block_dom_to_ast(dom);
        println!("{}", serde_json::to_string_pretty(&tree).unwrap_or_default());
    } else {
        print!("{}", engine.block_dom_to_md(dom));
    }
}
