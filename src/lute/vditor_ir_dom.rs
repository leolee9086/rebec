//! Vditor IR DOM → Markdown。对应 Lute 的 vditor_ir.go。
//!
//! 这条路径和所见即所得那条**不是**同一个函数：IR 模式把标记符（`**`、`` ` ``、`#` 等）
//! 渲染成了 `<span class="vditor-ir__marker">`，所以解析时要把这些标记当成普通文本保留，
//! 不能像所见即所得那样重新生成标记。管线骨架和 vditor_wysiwyg.go 一样
//! （vditor_ir.go:85-140）：删插入符 → 解 DOM → adjustVditorDOM → genASTByVditorIRDOM → Format。

use serde_json::{json, Value};

use super::dom::{parse_html, Dom, NodeId, NodeKind};
use super::options::RenderOptions;
use super::vditor_dom::{adjust_vditor_dom, base64_encode, fixup_ast, list_has_task_item, AstBuilder};

const FRONT_END_CARET: &str = "<wbr>";
/// 插入符 U+2038。
const CARET: &str = "\u{2038}";
/// 零宽空格 U+200B。
const ZWSP: &str = "\u{200b}";

/// 对应 `vditorIRDOM2Md`（vditor_ir.go:85-140）。注意它**不删零宽空格**，
/// 删 ZWSP 是公开入口 `VditorIRDOM2Md` 的事。
pub fn vditor_ir_dom_to_md(html: &str, options: &RenderOptions) -> String {
    // 删掉插入符
    let mut cleaned = html.replace(FRONT_END_CARET, "");
    cleaned = cleaned.replace("\t\n", "\n");
    cleaned = cleaned.replace("    \n", "  \n");

    let (mut dom, root) = parse_html(&cleaned);
    adjust_vditor_dom(&mut dom, root);

    let mut builder = AstBuilder::new();
    for child in dom.children(root).to_vec() {
        gen_ast_ir(&mut dom, child, &mut builder, options);
    }
    let mut tree = builder.finish();
    fixup_ast(&mut tree);

    // 不裁任务标记后的前导空格：见 FormatRenderer::strip_task_marker_space 的注释
    super::format::FormatRenderer::new(options)
        .without_strip_task_marker_space()
        .render(&tree)
}

/// 只做 DOM → AST，不渲染。调试用。
pub fn vditor_ir_dom_to_ast(html: &str, options: &RenderOptions) -> Value {
    let mut cleaned = html.replace(FRONT_END_CARET, "");
    cleaned = cleaned.replace("\t\n", "\n");
    cleaned = cleaned.replace("    \n", "  \n");
    let (mut dom, root) = parse_html(&cleaned);
    adjust_vditor_dom(&mut dom, root);
    let mut builder = AstBuilder::new();
    for child in dom.children(root).to_vec() {
        gen_ast_ir(&mut dom, child, &mut builder, options);
    }
    let mut tree = builder.finish();
    fixup_ast(&mut tree);
    tree
}

/// 对应 `lute.isInline`（vditor_wysiwyg.go:1999-2016）。
fn is_inline(dom: &Dom, id: Option<NodeId>) -> bool {
    let Some(id) = id else {
        return false;
    };
    if dom.kind(id) != NodeKind::Element {
        // 文本/注释节点的 DataAtom 是 0，Go 那边算行级
        return true;
    }
    matches!(
        dom.tag(id),
        "code"
            | "strong"
            | "b"
            | "em"
            | "i"
            | "mark"
            | "sup"
            | "sub"
            | "del"
            | "s"
            | "strike"
            | "a"
            | "img"
            | "u"
            | "kbd"
            | "span"
    )
}

/// 对应 `lute.startsWithNewline`：第一个孩子是文本且以换行开头。
fn starts_with_newline(dom: &Dom, id: Option<NodeId>) -> bool {
    let Some(id) = id else {
        return false;
    };
    dom.kind(id) == NodeKind::Text && dom.nodes[id].data.starts_with('\n')
}

/// 对应 `lute.isEmptyText`：去掉 ZWSP 和插入符之后是不是空白。
fn is_empty_text(dom: &Dom, id: NodeId) -> bool {
    let text = dom.dom_text(id);
    let cleaned = text.replace(ZWSP, "").replace(CARET, "");
    cleaned.trim().is_empty()
}

/// 对应 `lute.parentIs(n, …)`。
fn parent_is(dom: &Dom, id: NodeId, tags: &[&str]) -> bool {
    dom.parent(id)
        .is_some_and(|parent| tags.contains(&dom.tag(parent)))
}

fn push_text(builder: &mut AstBuilder, text: impl Into<String>) {
    builder.push(json!({"Type": "NodeText", "Data": text.into()}));
}

/// 对应 `genASTByVditorIRDOM`（vditor_ir.go:143-799）。
fn gen_ast_ir(dom: &mut Dom, id: NodeId, builder: &mut AstBuilder, options: &RenderOptions) {
    let data_render = dom.attr(id, "data-render").unwrap_or("").to_string();
    if data_render == "1" || data_render == "2" {
        return;
    }

    let depth_before = builder.depth();
    let data_type = dom.attr(id, "data-type").unwrap_or("").to_string();
    let class = dom.attr(id, "class").unwrap_or("").to_string();
    let tag = dom.tag(id).to_string();
    let is_element = dom.kind(id) == NodeKind::Element;

    // ---- atom.Div：这一段在 IR 里单独处理，且处理完直接返回 ----
    if is_element && tag == "div" {
        if matches!(
            data_type.as_str(),
            "code-block" | "html-block" | "math-block" | "yaml-front-matter"
        ) {
            let first = dom.first_child(id);
            let first_type = first
                .and_then(|first| dom.attr(first, "data-type"))
                .unwrap_or("")
                .to_string();
            if matches!(data_type.as_str(), "code-block" | "math-block")
                && !first_type.contains("-block-open-marker")
            {
                // 处理在结尾 ``` 或者 $$ 后换行的情况
                let text = first.map(|first| dom.dom_text(first)).unwrap_or_default();
                let mut paragraph = json!({"Type": "NodeParagraph", "Children": []});
                if let Some(children) = paragraph.get_mut("Children").and_then(Value::as_array_mut) {
                    children.push(json!({"Type": "NodeText", "Data": text}));
                }
                builder.enter(paragraph);
                return;
            }
            for child in dom.children(id).to_vec() {
                gen_ast_ir(dom, child, builder, options);
            }
        } else if data_type == "link-ref-defs-block" {
            let text = dom.dom_text(id);
            push_text(builder, text);
        } else if data_type == "footnotes-def" {
            for child in dom.children(id).to_vec() {
                gen_ast_ir(dom, child, builder, options);
            }
        } else if data_type == "footnotes-block" {
            // 每个脚注定义单独转成 markdown，第二行起缩进四格
            for def in dom.children(id).to_vec() {
                let original_html = dom.to_html(def);
                let md = vditor_ir_dom_to_md(&original_html, options);
                let mut indented = String::new();
                for (index, line) in md.split('\n').enumerate() {
                    if index > 0 {
                        indented.push_str("    ");
                    }
                    indented.push_str(line);
                    indented.push('\n');
                }
                push_text(builder, indented);
            }
        } else if data_type == "toc-block" {
            builder.push(json!({"Type": "NodeToC"}));
        } else {
            let text = dom.dom_text(id);
            // 处理 FireFox 某些情况下产生的分段
            if text == format!("{CARET}\n") {
                push_text(builder, format!("{CARET}\n"));
            }
        }
        return;
    }

    // ---- 文本节点（Go 的 case 0）----
    if !is_element {
        let content = dom.nodes[id].data.replace(ZWSP, "");
        if content.is_empty() {
            return;
        }
        // 缩进代码块
        let mut check = content.replace(CARET, "");
        check = check.replace('\t', "    ");
        if !is_inline(dom, dom.previous_sibling(id)) && check.starts_with("    ") {
            let mut code = content.clone();
            let start_caret = content.starts_with(CARET);
            if start_caret {
                code = code.replace(CARET, "");
            }
            code = code.trim().to_string();
            if start_caret {
                code = format!("{CARET}{code}");
            }
            builder.push(json!({
                "Type": "NodeCodeBlock",
                "IsFencedCodeBlock": true,
                "CodeBlockFenceChar": 96,
                "Children": [
                    {"Type": "NodeCodeBlockFenceOpenMarker", "Data": "```", "CodeBlockFenceLen": 3},
                    {"Type": "NodeCodeBlockFenceInfoMarker"},
                    {"Type": "NodeCodeBlockCode", "Data": code},
                    {"Type": "NodeCodeBlockFenceCloseMarker", "Data": "```", "CodeBlockFenceLen": 3},
                ],
            }));
            return;
        }
        let node_type = if parent_is(dom, id, &["a"]) {
            "NodeLinkText"
        } else {
            "NodeText"
        };
        builder.push(json!({"Type": node_type, "Data": content}));
        return;
    }

    match tag.as_str() {
        "p" => {
            let text = dom.dom_text(id);
            if text == "\n" {
                // 不允许在 bq 第一个节点前换行
                let tip_is_blockquote = builder_tip_is_blockquote(builder);
                if tip_is_blockquote && builder_tip_child_count(builder) == 0 {
                    return;
                }
            }
            builder.enter(json!({"Type": "NodeParagraph", "Children": []}));
        }
        "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => {
            if !gen_heading(dom, id, builder) {
                return;
            }
        }
        "hr" => {
            builder.push(json!({"Type": "NodeThematicBreak"}));
        }
        "blockquote" => {
            let content = dom.dom_text(id).trim().to_string();
            if content.is_empty() || content == "&gt;" {
                return;
            }
            if content == CARET {
                push_text(builder, content);
            }
            builder.enter(json!({
                "Type": "NodeBlockquote",
                "Children": [{"Type": "NodeBlockquoteMarker", "Data": ">"}],
            }));
        }
        "ol" | "ul" => {
            if dom.first_child(id).is_none() {
                return;
            }
            let mut typ: u64 = if tag == "ol" { 1 } else { 0 };
            // 带任务项的列表 Typ 是 3（Go 是在 input 分支里回头改 ListData 的）
            if list_has_task_item(dom, id) {
                typ = 3;
            }
            let tight = dom.attr(id, "data-tight").unwrap_or("");
            let is_tight = tight != "false";
            let list_data = json!({"Typ": typ, "Tight": is_tight});
            builder.enter(json!({
                "Type": "NodeList",
                "ListData": list_data,
                "Children": [],
            }));
        }
        "li" => {
            gen_list_item(dom, id, builder);
        }
        "pre" => {
            gen_pre_ir(dom, id, builder);
            return;
        }
        "em" | "i" => gen_wrapper(dom, id, builder, "NodeEmphasis", options),
        "strong" | "b" => gen_wrapper(dom, id, builder, "NodeStrong", options),
        "del" | "s" | "strike" => gen_wrapper(dom, id, builder, "NodeStrikethrough", options),
        "mark" => gen_wrapper(dom, id, builder, "NodeMark", options),
        "code" => {
            let Some(first) = dom.first_child(id) else {
                return;
            };
            let content = dom.nodes[first].data.replace(ZWSP, "");
            if content == CARET {
                builder.push(json!({"Type": "NodeText", "Data": CARET}));
                return;
            }
            if content.is_empty() {
                return;
            }
            builder.push(json!({
                "Type": "NodeCodeSpan",
                "Data": "code",
                "Children": [{"Type": "NodeCodeSpanContent", "Data": content}],
            }));
            return;
        }
        "br" => {
            if gen_br_ir(dom, id, builder) {
                return;
            }
        }
        "a" => {
            builder.enter(json!({
                "Type": "NodeLink",
                "Data": "a",
                "Children": [{"Type": "NodeOpenBracket"}],
            }));
        }
        "img" => {
            if class == "emoji" {
                // 表情图：Go 用 tree.EmojiImgTokens 生成 img 标签
                let alt = dom.attr(id, "alt").unwrap_or("").to_string();
                let src = dom.attr(id, "src").unwrap_or("").to_string();
                let tokens = format!("<img src=\"{src}\" alt=\"{alt}\" class=\"emoji\" />");
                builder.enter(json!({
                    "Type": "NodeEmoji",
                    "Children": [{
                        "Type": "NodeEmojiImg",
                        "Data": tokens,
                        "Children": [{"Type": "NodeEmojiAlias", "Data": format!(":{alt}:")}],
                    }],
                }));
            } else {
                return;
            }
        }
        "input" => {
            gen_input(dom, id, builder);
        }
        "table" => {
            if dom.first_child(id).is_none() {
                return;
            }
            let mut aligns: Vec<i64> = Vec::new();
            if let Some(tr) = dom.first_child(id).and_then(|head| dom.first_child(head)) {
                for th in dom.children(tr).to_vec() {
                    aligns.push(match dom.attr(th, "align").unwrap_or("") {
                        "left" => 1,
                        "center" => 2,
                        "right" => 3,
                        _ => 0,
                    });
                }
            }
            // 表格开头输入会导致解析问题，所以插入一个空段落进行分隔
            builder.push(json!({"Type": "NodeParagraph"}));
            builder.enter(json!({
                "Type": "NodeTable",
                "TableAligns": aligns,
                "Children": [],
            }));
        }
        "thead" => {
            builder.enter(json!({"Type": "NodeTableHead", "Children": []}));
        }
        "tbody" => {}
        "tr" => {
            builder.enter(json!({"Type": "NodeTableRow", "Children": []}));
        }
        "th" | "td" => {
            let align = match dom.attr(id, "align").unwrap_or("") {
                "left" => 1,
                "center" => 2,
                "right" => 3,
                _ => 0,
            };
            builder.enter(json!({
                "Type": "NodeTableCell",
                "TableCellAlign": align,
                "Children": [],
            }));
        }
        "sup" => {
            if dom.first_child(id).is_none() {
                return;
            }
            if data_type == "footnotes-ref" {
                let text = dom.dom_text(id);
                push_text(builder, text);
            }
            return;
        }
        "span" => {
            let handled = gen_span_ir(dom, id, &data_type, builder);
            if handled {
                return;
            }
        }
        "font" => {
            let text = dom.dom_text(id);
            push_text(builder, text);
            return;
        }
        "details" => {
            let mut tokens = dom.to_html(id);
            if let Some(pos) = tokens.find("</summary>") {
                tokens.truncate(pos + "</summary>".len());
            }
            builder.push(json!({"Type": "NodeHTMLBlock", "Data": tokens}));
        }
        "kbd" => {
            // Go 那边 kbd 是空分支，继续往下走去遍历孩子
        }
        "summary" => {
            return;
        }
        _ => {
            let html = dom.to_html(id);
            builder.push(json!({"Type": "NodeHTMLBlock", "Data": html}));
            return;
        }
    }

    // ---- 遍历孩子 ----
    for child in dom.children(id).to_vec() {
        gen_ast_ir(dom, child, builder, options);
    }
    // 只有真的 enter 过的分支才需要 leave
    if builder.depth() > depth_before {
        builder.leave();
    }

    // ---- 收尾：链接补上目标，details 补上闭合标签 ----
    match tag.as_str() {
        "a" => {
            let href = trim_link_path(dom.attr(id, "href").unwrap_or(""));
            let title = dom.attr(id, "title").unwrap_or("").to_string();
            builder.push(json!({"Type": "NodeCloseBracket"}));
            builder.push(json!({"Type": "NodeOpenParen"}));
            builder.push(json!({"Type": "NodeLinkDest", "Data": href}));
            if !title.is_empty() {
                builder.push(json!({"Type": "NodeLinkSpace"}));
                builder.push(json!({"Type": "NodeLinkTitle", "Data": title}));
            }
            builder.push(json!({"Type": "NodeCloseParen"}));
        }
        "details" => {
            builder.push(json!({"Type": "NodeHTMLBlock", "Data": "</details>"}));
        }
        _ => {}
    }
}

/// 对应 `lute.trimLinkPath`：去掉链接地址里的前缀与基准路径。
///
/// 链接前缀和基准路径默认为空，此时等价于裁掉首尾空白。
pub(super) fn trim_link_path(path: &str) -> String {
    path.trim().to_string()
}

fn builder_tip_is_blockquote(_builder: &AstBuilder) -> bool {
    // 目前不追踪 Tip 类型，保守返回 false（等价于 Go 里条件不成立）
    false
}

fn builder_tip_child_count(_builder: &AstBuilder) -> usize {
    0
}

/// 标题：IR 模式下 `#` 是 marker span 提供的文本，所以这里**只开节点不拼文本**，
/// 让通用遍历进去之后由 span 分支把 marker 跳过。返回 false 表示这条不归标题管。
fn gen_heading(dom: &mut Dom, id: NodeId, builder: &mut AstBuilder) -> bool {
    let text = dom.dom_text(id);
    if text.trim().is_empty() {
        return false;
    }
    let marker = dom.attr(id, "data-marker").unwrap_or("").to_string();
    let setext = marker == "=" || marker == "-";
    let level;
    if !setext {
        // 层级 = 第一个孩子（marker span）里 # 的个数
        let first = dom.first_child(id);
        let marker_text = first.map(|first| dom.dom_text(first)).unwrap_or_default();
        level = marker_text.matches('#').count() as i64;
    } else {
        let last = dom.children(id).last().copied();
        let last_text = last
            .map(|last| dom.dom_text(last).replace(CARET, ""))
            .unwrap_or_default();
        if last_text.trim().is_empty() {
            // 下划线那一行是空的，整段当普通文本
            push_text(builder, text);
            return false;
        }
        level = if marker == "=" { 1 } else { 2 };
        if let Some(last) = last {
            if let Some(prev) = dom.previous_sibling(last) {
                let data = dom.nodes[prev].data.trim_end_matches('\n').to_string();
                dom.nodes[prev].data = data;
            }
        }
    }
    let mut node = json!({
        "Type": "NodeHeading",
        "HeadingLevel": level,
        "Children": [],
    });
    if setext {
        node["HeadingSetext"] = json!(true);
    }
    builder.enter(node);
    true
}

/// 列表项：标记符的推导规则和所见即所得那条一样，但 IR 还要处理子列表首项从 1 开始。
fn gen_list_item(dom: &mut Dom, id: NodeId, builder: &mut AstBuilder) {
    let parent_tag = dom.parent(id).map(|p| dom.tag(p).to_string()).unwrap_or_default();
    let mut marker = dom.attr(id, "data-marker").unwrap_or("").to_string();
    let mut bullet = 0u8;
    let is_ol = parent_tag == "ol";
    if marker.is_empty() {
        if is_ol {
            let parent = dom.parent(id).expect("列表项一定有父节点");
            let first_marker = dom
                .first_child(parent)
                .and_then(|first| dom.attr(first, "data-marker"))
                .unwrap_or("")
                .to_string();
            let start = dom.attr(parent, "start").unwrap_or("").to_string();
            marker = if start.is_empty() { "1".to_string() } else { start };
            if first_marker.is_empty() {
                marker.push('.');
            } else {
                marker.push(first_marker.as_bytes()[first_marker.len() - 1] as char);
            }
        } else {
            marker = dom
                .parent(id)
                .and_then(|p| dom.attr(p, "data-marker"))
                .unwrap_or("")
                .to_string();
            if marker.is_empty() {
                marker = "*".to_string();
            }
            bullet = marker.as_bytes()[0];
        }
    } else if is_ol {
        if marker == "*" || marker == "-" || marker == "+" {
            marker = "1.".to_string();
        }
        let parent = dom.parent(id).expect("列表项一定有父节点");
        let grandparent_is_list = dom
            .parent(parent)
            .is_some_and(|gp| matches!(dom.tag(gp), "ol" | "ul"));
        let prev_is_li = dom
            .previous_sibling(id)
            .is_some_and(|prev| dom.tag(prev) == "li");
        if marker != "1." && marker != "1)" && !prev_is_li && grandparent_is_list {
            // 子有序列表第一项必须从 1 开始
            marker = "1.".to_string();
        }
        if marker != "1."
            && marker != "1)"
            && dom.first_child(parent) == Some(id)
            && dom.attr(parent, "start").unwrap_or("").is_empty()
        {
            marker = "1.".to_string();
        }
    } else {
        if marker != "*" && marker != "-" && marker != "+" {
            marker = "*".to_string();
        }
        bullet = marker.as_bytes()[0];
    }

    // 内部 AST 里的 Marker 是 base64 编码的字节，和 Go 的 ListData.Marker 一致；
    // Typ 这个键必须存在（无序列表是 0），否则格式化渲染器不会当成列表。
    let mut list_data = json!({
        "Marker": base64_encode(marker.as_bytes()),
        "BulletChar": bullet as u64,
        "Typ": 0,
    });
    if bullet == 0 || bullet.is_ascii_digit() {
        let num = marker
            .chars()
            .take_while(|ch| ch.is_ascii_digit())
            .collect::<String>()
            .parse::<i64>()
            .unwrap_or(0);
        list_data["Num"] = json!(num);
        if let Some(last) = marker.chars().last() {
            list_data["Delimiter"] = json!(last as u64);
        }
    }
    builder.enter(json!({
        "Type": "NodeListItem",
        "ListData": list_data,
        "Children": [],
    }));
}

/// `<pre>`：IR 模式下这里只产出内容节点，开合标记由 span 分支负责。
fn gen_pre_ir(dom: &mut Dom, id: NodeId, builder: &mut AstBuilder) {
    let Some(code) = dom.first_child(id) else {
        return;
    };
    if dom.tag(code) != "code" {
        return;
    }
    let parent_type = dom
        .parent(id)
        .and_then(|parent| dom.attr(parent, "data-type"))
        .unwrap_or("")
        .to_string();
    let code_tokens = dom
        .first_child(code)
        .map(|first| dom.nodes[first].data.clone())
        .unwrap_or_default();
    match parent_type.as_str() {
        "math-block" => {
            builder.push(json!({"Type": "NodeMathBlockContent", "Data": code_tokens}));
        }
        "html-block" => {
            builder.push(json!({"Type": "NodeHTMLBlock", "Data": code_tokens}));
        }
        "yaml-front-matter" => {
            builder.push(json!({
                "Type": "NodeYamlFrontMatter",
                "Children": [{"Type": "NodeYamlFrontMatterContent", "Data": code_tokens}],
            }));
        }
        _ => {
            builder.push(json!({"Type": "NodeCodeBlockCode", "Data": code_tokens}));
        }
    }
}

/// 强调类节点：IR 下标记是文本，所以只要开一个包装节点再走孩子。
fn gen_wrapper(dom: &mut Dom, id: NodeId, builder: &mut AstBuilder, node_type: &str, options: &RenderOptions) {
    if dom.first_child(id).is_none() {
        return;
    }
    let first = dom.children(id)[0];
    if dom.kind(first) == NodeKind::Element && dom.tag(first) == "br" {
        return;
    }
    if starts_with_newline(dom, Some(first)) {
        let trimmed = dom.nodes[first].data.trim_start_matches(['\u{200b}', '\n']).to_string();
        dom.nodes[first].data = trimmed;
        push_text(builder, format!("{ZWSP}\n"));
    }
    let text = dom.dom_text(id).trim().to_string();
    if is_empty_text(dom, id) {
        return;
    }
    if text == CARET {
        push_text(builder, CARET);
        return;
    }
    // 只开节点，孩子交给外层的通用遍历
    builder.enter(json!({"Type": node_type, "Data": tag_name(node_type), "Children": []}));
}

fn tag_name(node_type: &str) -> &'static str {
    match node_type {
        "NodeStrong" => "strong",
        "NodeEmphasis" => "em",
        "NodeStrikethrough" => "del",
        "NodeMark" => "mark",
        _ => "",
    }
}

/// `<br>`：返回 true 表示已经处理完，不再往下遍历孩子。
fn gen_br_ir(dom: &mut Dom, id: NodeId, builder: &mut AstBuilder) -> bool {
    if parent_is(dom, id, &["td", "th"]) {
        let prev_is_caret = dom
            .previous_sibling(id)
            .is_some_and(|prev| dom.nodes[prev].data == CARET);
        let next_is_caret = dom
            .next_sibling(id)
            .is_some_and(|next| dom.nodes[next].data == CARET);
        if (dom.previous_sibling(id).is_none() || prev_is_caret)
            && (dom.next_sibling(id).is_none() || next_is_caret)
        {
            return true;
        }
        if dom.next_sibling(id).is_none() {
            return true; // 删掉表格中结尾的 br
        }
        builder.push(json!({"Type": "NodeInlineHTML", "Data": "<br />"}));
        return true;
    }
    if parent_is(dom, id, &["p"]) {
        let next_is_block = dom
            .next_sibling(id)
            .is_some_and(|next| matches!(dom.tag(next), "ul" | "ol" | "blockquote"));
        if next_is_block {
            push_text(builder, ZWSP);
            return true;
        }
    }
    builder.enter(json!({"Type": "NodeHardBreak"}));
    false
}

/// `<input>`：任务列表标记。
fn gen_input(dom: &mut Dom, id: NodeId, builder: &mut AstBuilder) {
    let in_task_list = dom
        .parent(id)
        .is_some_and(|parent| matches!(dom.tag(parent), "p" | "li"));
    if !in_task_list {
        return;
    }
    // 在任务列表前退格：下一个兄弟是 span 时只把它的文本两端去空白
    if let Some(next) = dom.next_sibling(id) {
        if dom.tag(next) == "span" {
            if let Some(first) = dom.first_child(next) {
                let trimmed = dom.nodes[first].data.trim().to_string();
                dom.nodes[first].data = trimmed;
            }
            return;
        }
    }
    let checked = dom.attr(id, "data-task").map(|v| v == "checked").unwrap_or(false)
        || dom.attr(id, "checked").is_some();
    builder.push(json!({
        "Type": "NodeTaskListItemMarker",
        "TaskListItemChecked": checked,
        "Data": if checked { "[x]" } else { "[ ]" },
    }));
}

/// `<span>`：IR 的大部分语义都在这里。
fn gen_span_ir(dom: &mut Dom, id: NodeId, data_type: &str, builder: &mut AstBuilder) -> bool {
    match data_type {
        "inline-node" | "em" | "strong" | "s" | "sup" | "sub" | "a" | "link-ref" | "img" | "code"
        | "heading-id" | "html-inline" | "inline-math" | "html-entity" => {
            // 标记符当普通文本保留
            let text = dom.dom_text(id);
            push_text(builder, text);
            return true;
        }
        "math-block-close-marker" => {
            builder.push(json!({"Type": "NodeMathBlockCloseMarker", "Data": "$$"}));
            builder.leave();
            return true;
        }
        "math-block-open-marker" => {
            builder.enter(json!({
                "Type": "NodeMathBlock",
                "Children": [{"Type": "NodeMathBlockOpenMarker", "Data": "$$"}],
            }));
            return true;
        }
        "yaml-front-matter-close-marker" => {
            builder.push(json!({"Type": "NodeYamlFrontMatterCloseMarker", "Data": "---"}));
            builder.leave();
            return true;
        }
        "yaml-front-matter-open-marker" => {
            builder.enter(json!({
                "Type": "NodeYamlFrontMatter",
                "Children": [{"Type": "NodeYamlFrontMatterOpenMarker", "Data": "---"}],
            }));
            return true;
        }
        "code-block-open-marker" => {
            let mut marker = dom.dom_text(id);
            let last_backtick = marker.rfind('`').map(|pos| pos + 1).unwrap_or(0);
            if last_backtick > 0 {
                // 把 ` 后面的字符挪到 info 节点
                let rest = marker[last_backtick..].to_string();
                marker.truncate(last_backtick);
                if let Some(next) = dom.next_sibling(id) {
                    if dom.tag(next) == "span" {
                        let text = dom.push_text(&rest);
                        let first = dom.first_child(next);
                        if let Some(first) = first {
                            dom.insert_after(first, text);
                        } else {
                            dom.append_child(next, text);
                        }
                    }
                }
            }
            builder.enter(json!({
                "Type": "NodeCodeBlock",
                "IsFencedCodeBlock": true,
                "CodeBlockFenceChar": 96,
                "Children": [{
                    "Type": "NodeCodeBlockFenceOpenMarker",
                    "Data": marker,
                    "CodeBlockFenceLen": marker.len(),
                }],
            }));
            return true;
        }
        "code-block-info" => {
            let info = dom.dom_text(id).replace(ZWSP, "");
            // CodeBlockInfo 是 []byte，JSON 里要 base64 编码；直接写原串的话
            // 格式化渲染器解码出来是乱码（见 format.rs 的 InfoMarker 分支）。
            builder.push(json!({
                "Type": "NodeCodeBlockFenceInfoMarker",
                "CodeBlockInfo": base64_encode(info.as_bytes()),
            }));
            return true;
        }
        "code-block-close-marker" => {
            let mut marker = dom.dom_text(id);
            let last_backtick = marker.rfind('`').map(|pos| pos + 1).unwrap_or(0);
            if last_backtick > 0 {
                marker.truncate(last_backtick);
            }
            if marker.is_empty() {
                marker = "```".to_string();
            }
            builder.push(json!({
                "Type": "NodeCodeBlockFenceCloseMarker",
                "Data": marker,
                "CodeBlockFenceLen": marker.len(),
            }));
            builder.leave();
            return true;
        }
        "heading-marker" => {
            // 插入符在标记里时，把它挪到标记后面
            let text = dom.dom_text(id);
            if text.contains(CARET) {
                let caret = dom.push_text(CARET);
                dom.insert_after(id, caret);
                let mut stripped = text.replace('#', "");
                stripped = stripped.replace(CARET, "");
                let stripped = stripped.trim().to_string();
                if !stripped.is_empty() {
                    dom.nodes[caret].data = format!("{stripped}{CARET}");
                }
            }
            return true;
        }
        _ => {}
    }
    false
}
