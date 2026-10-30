//! rebec：把 agent 会话日志转成思源 `.sy` 文档，也能转回来。
//!
//! 判据只认外部实现：
//!   1. 思源自己的解析器（tools/sycheck，调 dataparser.ParseJSON）能读 `.sy`；
//!   2. 转回来的会话与原始 JSONL 逐字段深等；
//!   3. Markdown 层的树与 Lute 的 RenderJSON 逐字节相等。
//!
//! 用法：
//!   rebec render <session.jsonl.zstd> <out.sy> [--spin] [--assets DIR]
//!   rebec restore <doc.sy> [<session.jsonl.zstd>] [--out <path>]
//!   rebec conformance <fixtures.json> [section] [--config <preset>]
//!   rebec parse <markdown> [--config <preset>]

use std::fs;
use std::process::ExitCode;

use serde_json::Value;

use rebec::{md, render, session};

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let result = match args.first().map(String::as_str) {
        Some("conformance") => cmd_conformance(&args[1..]),
        Some("space") => cmd_space(&args[1..]),
        Some("link") => cmd_link(&args[1..]),
        Some("html") => cmd_html(&args[1..]),
        Some("md2html") => cmd_md2html(&args[1..]),
        Some("parse") => cmd_parse(&args[1..]),
        Some("render") => cmd_render(&args[1..]),
        Some("restore") => cmd_restore(&args[1..]),
        _ => {
            usage();
            return ExitCode::from(2);
        }
    };
    match result {
        Ok(text) => {
            println!("{text}");
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}

fn usage() {
    eprintln!("用法:");
    eprintln!("  rebec render <session.jsonl.zstd> <out.sy> [--spin] [--assets DIR]");
    eprintln!("  rebec restore <doc.sy> [<session.jsonl.zstd>] [--out <path>]");
    eprintln!("  rebec conformance <fixtures.json> [section] [--config <preset>]");
    eprintln!("  rebec parse <markdown> [--config <preset>]");
    eprintln!("  rebec space <text>        （不给参数时读 stdin 逐行处理）");
    eprintln!("  rebec link <text>         （不给参数时读 stdin 输出 JSON）");
    eprintln!("  rebec html <escape|attr|encode|decode>   读 stdin 逐行输出 JSON");
    eprintln!("  rebec md2html <markdown>  （不给参数时读 stdin 输出 JSON）");
}

/// 找第一处差异，便于定位；相同返回空串。
fn first_difference(left: &Value, right: &Value, path: &str) -> String {
    match (left, right) {
        (Value::Object(a), Value::Object(b)) => {
            for key in a.keys() {
                if !b.contains_key(key) {
                    return format!("{path}.{key}: 左侧有、右侧无");
                }
            }
            for key in b.keys() {
                if !a.contains_key(key) {
                    return format!("{path}.{key}: 右侧有、左侧无");
                }
            }
            for (key, value) in a {
                let found = first_difference(value, &b[key], &format!("{path}.{key}"));
                if !found.is_empty() {
                    return found;
                }
            }
            String::new()
        }
        (Value::Array(a), Value::Array(b)) => {
            if a.len() != b.len() {
                return format!("{path}: 长度不同 {} vs {}", a.len(), b.len());
            }
            for (index, (x, y)) in a.iter().zip(b.iter()).enumerate() {
                let found = first_difference(x, y, &format!("{path}[{index}]"));
                if !found.is_empty() {
                    return found;
                }
            }
            String::new()
        }
        _ => {
            if left == right {
                String::new()
            } else {
                format!("{path}: {} vs {}", shorten(left), shorten(right))
            }
        }
    }
}

/// 报差异时截断长值，免得日志被一整段正文撑爆。
fn shorten(value: &Value) -> String {
    let text = value.to_string();
    if text.len() <= 120 {
        return text;
    }
    let head: String = text.chars().take(60).collect();
    format!("{head}…（共 {} 字节）", text.len())
}




/// 从 spin 版 .sy 还原事件；给了原始会话就逐条比对。
fn cmd_restore(args: &[String]) -> Result<String, String> {
    let doc_path = args.first().ok_or("restore 需要 .sy 文件")?;
    let text = fs::read_to_string(doc_path).map_err(|error| error.to_string())?;
    let document: Value = serde_json::from_str(&text).map_err(|error| error.to_string())?;
    let (header, events) = render::restore(&document)?;

    // --out <path>：把事件写成 DSH 认的 jsonl（每行一个事件）
    if let Some(position) = args.iter().position(|item| item == "--out") {
        let out_path = args.get(position + 1).ok_or("--out 需要路径")?;
        let mut text = String::new();
        // 第一行是会话头，和 DSH 的日志布局一致
        text.push_str(&serde_json::to_string(&header).map_err(|error| error.to_string())?);
        text.push('\n');
        for event in &events {
            text.push_str(&serde_json::to_string(event).map_err(|error| error.to_string())?);
            text.push('\n');
        }
        fs::write(out_path, text).map_err(|error| error.to_string())?;
        return Ok(format!("写出 {out_path}（{} 个事件）", events.len()));
    }

    let Some(session_path) = args.get(1) else {
        return Ok(format!("还原出 {} 个事件", events.len()));
    };
    let session = session::read(session_path)?;
    if session.header != header {
        return Err("会话头不一致".into());
    }
    if session.events.len() != events.len() {
        return Err(format!(
            "事件数不一致：原始 {}，还原 {}",
            session.events.len(),
            events.len()
        ));
    }
    for (index, (left, right)) in session.events.iter().zip(events.iter()).enumerate() {
        if left != right {
            return Err(format!("第 {index} 个事件不一致"));
        }
    }
    Ok(format!("{} 个事件逐条一致", events.len()))
}

/// 把会话渲染成 .sy：默认 clean，加 --spin 则携带原文。
fn cmd_render(args: &[String]) -> Result<String, String> {
    let session_path = args.first().ok_or("render 需要会话文件")?;
    let out_path = args.get(1).ok_or("render 需要输出路径")?;
    let profile = if args.iter().any(|item| item == "--spin") {
        render::Profile::Spin
    } else {
        render::Profile::Clean
    };
    // --assets <dir>：思源的 data/assets 目录，图片会复制到这里
    let assets = args
        .iter()
        .position(|item| item == "--assets")
        .and_then(|position| args.get(position + 1))
        .map(std::path::PathBuf::from);
    let session = session::read(session_path)?;
    let document = render::document(&session, profile, assets.as_deref());
    let text = serde_json::to_string_pretty(&document).map_err(|error| error.to_string())?;
    fs::write(out_path, text).map_err(|error| error.to_string())?;
    Ok(format!(
        "写出 {out_path}（{} 个块）",
        document
            .get("Children")
            .and_then(Value::as_array)
            .map(|items| items.len())
            .unwrap_or(0)
    ))
}

/// 在中西文之间插空格，对应 Lute 的 `render.Space0`。
///
/// 不传参数时读 stdin 的每一行，逐行处理后再逐行输出，方便批量对照。
fn cmd_space(args: &[String]) -> Result<String, String> {
    if let Some(text) = args.first() {
        return Ok(rebec::lute::space::space0(text));
    }
    use std::io::Read;
    let mut input = String::new();
    std::io::stdin()
        .read_to_string(&mut input)
        .map_err(|error| error.to_string())?;
    let mut out = String::new();
    for line in input.lines() {
        out.push_str(&rebec::lute::space::space0(line));
        out.push('\n');
    }
    Ok(out.trim_end_matches('\n').to_string())
}

/// markdown → HTML，对应 Lute 的 `Md2HTML`。
///
/// 不给参数时读 stdin，输出 JSON 数组（每行一条），方便批量对照。
fn cmd_md2html(args: &[String]) -> Result<String, String> {
    use rebec::lute::Lute;
    let engine = Lute::new();
    if let Some(text) = args.first() {
        return Ok(engine.md2html(text));
    }
    use std::io::Read;
    let mut input = String::new();
    std::io::stdin()
        .read_to_string(&mut input)
        .map_err(|error| error.to_string())?;
    let rows: Vec<serde_json::Value> = input
        .lines()
        .map(|line| {
            let markdown = line.replace("\\n", "\n");
            serde_json::json!({ "in": markdown, "html": engine.md2html(&markdown) })
        })
        .collect();
    serde_json::to_string(&rows).map_err(|error| error.to_string())
}

/// HTML 转义与 URL 编解码，对应 Lute 的 `html` 包。
///
/// 用法：`rebec html <escape|attr|encode|decode>`，读 stdin 逐行输出 JSON。
fn cmd_html(args: &[String]) -> Result<String, String> {
    use rebec::lute::html;
    let mode = args.first().map(String::as_str).unwrap_or("escape");
    use std::io::Read;
    let mut input = String::new();
    std::io::stdin()
        .read_to_string(&mut input)
        .map_err(|error| error.to_string())?;
    let rows: Vec<serde_json::Value> = input
        .lines()
        .filter(|line| !line.is_empty())
        .map(|line| {
            let value = match mode {
                "attr" => html::escape_attr_val(line),
                "encode" => String::from_utf8_lossy(&html::encode_destination(line.as_bytes())).into_owned(),
                "decode" => String::from_utf8_lossy(&html::decode_destination(line.as_bytes())).into_owned(),
                _ => html::escape_html_str(line),
            };
            serde_json::json!({ "in": line, "out": value })
        })
        .collect();
    serde_json::to_string(&rows).map_err(|error| error.to_string())
}

/// 判断链接地址是否合法，并取出地址。对应 Lute 的 `IsValidLinkDest` / `GetLinkDest`。
///
/// 不给参数时读 stdin 的每一行，输出 JSON 数组，方便批量对照。
fn cmd_link(args: &[String]) -> Result<String, String> {
    use rebec::lute::Lute;
    let engine = Lute::new();
    if let Some(text) = args.first() {
        return Ok(format!(
            "valid={} dest={:?}",
            engine.is_valid_link_dest(text),
            engine.get_link_dest(text)
        ));
    }
    use std::io::Read;
    let mut input = String::new();
    std::io::stdin()
        .read_to_string(&mut input)
        .map_err(|error| error.to_string())?;
    let rows: Vec<serde_json::Value> = input
        .lines()
        .filter(|line| !line.is_empty())
        .map(|line| {
            serde_json::json!({
                "in": line,
                "valid": engine.is_valid_link_dest(line),
                "dest": engine.get_link_dest(line),
            })
        })
        .collect();
    serde_json::to_string(&rows).map_err(|error| error.to_string())
}

/// 从命令行里取 `--config` 指定的引擎配置，缺省是 commonmark。
fn parse_config(args: &[String]) -> Result<md::Options, String> {
    if let Some(position) = args.iter().position(|item| item == "--config") {
        if let Some(name) = args.get(position + 1) {
            return match name.as_str() {
                "siyuan" => Ok(md::Options::siyuan()),
                "extended" => Ok(md::Options::extended()),
                "default" => Ok(md::Options::default()),
                "commonmark" => Ok(md::Options::commonmark()),
                other => Err(format!("未知配置: {other}")),
            };
        }
    }
    Ok(md::Options::commonmark())
}

/// 把一段 markdown 解析成 Lute 风格的 AST，用于对照参考实现。
///
/// `--config commonmark|default|siyuan` 选择引擎配置，默认 commonmark。
fn cmd_parse(args: &[String]) -> Result<String, String> {
    let text = args.first().ok_or("parse 需要一段 markdown")?;
    let options = parse_config(args)?;
    let mut source = text.clone();
    if !source.ends_with('\n') {
        source.push('\n');
    }
    let tree = md::parse_with(&source, &options);
    serde_json::to_string_pretty(&tree).map_err(|error| error.to_string())
}

/// 跑 CommonMark 规范的等价测试：同一段 markdown，Rust 的 AST 必须等于 Lute 的 AST。
fn cmd_conformance(args: &[String]) -> Result<String, String> {
    let path = args.first().ok_or("conformance 需要 fixture 路径")?;
    let options = parse_config(args)?;
    let only_section = args
        .get(1)
        .filter(|item| !item.starts_with("--"))
        .map(String::as_str);
    let text = fs::read_to_string(path).map_err(|error| error.to_string())?;
    let cases: Vec<Value> = serde_json::from_str(&text).map_err(|error| error.to_string())?;
    let mut pass = 0usize;
    let mut failures: Vec<String> = Vec::new();
    for case in &cases {
        let markdown = case.get("markdown").and_then(Value::as_str).unwrap_or("");
        let expected: Value = case
            .get("tree")
            .and_then(Value::as_str)
            .and_then(|tree| serde_json::from_str(tree).ok())
            .unwrap_or(Value::Null);
        let actual = md::parse_with(markdown, &options);
        if actual == expected {
            pass += 1;
            continue;
        }
        let section = case.get("section").and_then(Value::as_str).unwrap_or("");
        if only_section.is_some_and(|wanted| wanted != section) {
            continue;
        }
        if failures.len() < 8 {
            failures.push(format!(
                "#{} {} markdown={:?}\n  差异 {}",
                case.get("example").and_then(Value::as_u64).unwrap_or(0),
                section,
                markdown,
                first_difference(&expected, &actual, ""),
            ));
        }
    }
    // 按章节统计，方便看缺口集中在哪些规则上。
    let mut sections: std::collections::BTreeMap<String, (usize, usize)> = std::collections::BTreeMap::new();
    for case in &cases {
        let markdown = case.get("markdown").and_then(Value::as_str).unwrap_or("");
        let expected: Value = case
            .get("tree")
            .and_then(Value::as_str)
            .and_then(|tree| serde_json::from_str(tree).ok())
            .unwrap_or(Value::Null);
        let actual = md::parse_with(markdown, &options);
        let section = case.get("section").and_then(Value::as_str).unwrap_or("?").to_owned();
        let entry = sections.entry(section).or_insert((0usize, 0usize));
        entry.1 += 1;
        if actual == expected {
            entry.0 += 1;
        }
    }
    let mut summary: Vec<(usize, String)> = Vec::new();
    for (section, (ok, total)) in &sections {
        if ok < total {
            summary.push((total - ok, format!("{section}: {ok}/{total}")));
        }
    }
    summary.sort_by(|a, b| b.0.cmp(&a.0));
    let mut report = format!("通过 {pass}/{}", cases.len());
    for (_, line) in summary.iter().take(18) {
        report.push_str("\n  ");
        report.push_str(line);
    }
    for failure in &failures {
        report.push('\n');
        report.push_str(failure);
    }
    Ok(report)
}

