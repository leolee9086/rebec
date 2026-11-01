//! 三个渲染器共用的输出原语与节点查询辅助。
//!
//! HTML、Vditor 所见即所得、Vditor 即时渲染这三个渲染器，结构完全一样：
//! 深度优先遍历 + 一张「节点类型 → 处理函数」的表 + 带 LastOut 跟踪的输出缓冲。
//! 差别只在各节点的具体输出。所以把这些共同部分抽到这里，避免三份拷贝
//! （一开始图快复制粘贴，结果同一个 bug 要在三个文件里各修一遍）。

use serde_json::Value;

/// 遍历状态，对应 Lute 的 ast.WalkStatus。
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Status {
    Stop,
    SkipChildren,
    Continue,
}

/// 输出缓冲。
///
/// `last_out` 用来实现 Lute 的 Newline 语义（只在最后一个字节不是换行时才写），
/// `disable_tags` 用来实现 DisableTags 计数（图片 alt 里嵌链接时把内层标签吞掉）。
pub struct Writer {
    pub out: String,
    pub last_out: u8,
    pub disable_tags: i32,
}

impl Default for Writer {
    fn default() -> Self {
        Self::new()
    }
}

impl Writer {
    pub fn new() -> Self {
        Self {
            out: String::with_capacity(4096),
            last_out: b'\n',
            disable_tags: 0,
        }
    }

    pub fn write(&mut self, content: &[u8]) {
        if content.is_empty() {
            return;
        }
        self.out.push_str(&String::from_utf8_lossy(content));
        self.last_out = *content.last().unwrap();
    }

    pub fn write_str(&mut self, content: &str) {
        if let Some(last) = content.as_bytes().last() {
            self.out.push_str(content);
            self.last_out = *last;
        }
    }

    pub fn write_byte(&mut self, byte: u8) {
        self.out.push(byte as char);
        self.last_out = byte;
    }

    /// 对应 Lute 的 Newline：只在最新输出不是换行时写一个。
    pub fn newline(&mut self) {
        if self.last_out != b'\n' {
            self.out.push('\n');
            self.last_out = b'\n';
        }
    }

    /// 对应 Lute 的 Tag。DisableTags 大于 0 时整个跳过。
    pub fn tag(&mut self, name: &str, attrs: &[(&str, String)], self_closing: bool) {
        if self.disable_tags > 0 {
            return;
        }
        let mut text = String::with_capacity(name.len() + 16);
        text.push('<');
        text.push_str(name);
        for (key, value) in attrs {
            text.push(' ');
            text.push_str(key);
            text.push_str("=\"");
            text.push_str(value);
            text.push('"');
        }
        if self_closing {
            text.push_str(" /");
        }
        text.push('>');
        self.write_str(&text);
    }

    /// 同 tag，但属性名是运行时字符串。
    ///
    /// 块级 IAL 的键来自文档（`id`、`style`、`type`……），没法写成静态字面量，
    /// 所以单独开一个接收 `(String, String)` 的版本。
    pub fn tag_owned(&mut self, name: &str, attrs: &[(String, String)], self_closing: bool) {
        if self.disable_tags > 0 {
            return;
        }
        let mut text = String::with_capacity(name.len() + 16);
        text.push('<');
        text.push_str(name);
        for (key, value) in attrs {
            text.push(' ');
            text.push_str(key);
            text.push_str("=\"");
            text.push_str(value);
            text.push('"');
        }
        if self_closing {
            text.push_str(" /");
        }
        text.push('>');
        self.write_str(&text);
    }

    /// 输出 span.vditor-ir__marker[.extra_class] + 内容 + /span。
    pub fn marker_span(&mut self, extra_class: &str, content: &str) {
        if self.disable_tags > 0 {
            return;
        }
        let class = if extra_class.is_empty() {
            "vditor-ir__marker".to_string()
        } else {
            format!("vditor-ir__marker {extra_class}")
        };
        self.tag("span", &[("class", class)], false);
        self.write_str(content);
        self.tag("/span", &[], false);
    }
}

/// 渲染器要实现的三个钩子。
pub trait Renderer {
    fn writer_mut(&mut self) -> &mut Writer;
    fn enter(
        &mut self,
        node: &Value,
        ancestors: &[&Value],
        previous: Option<&Value>,
        next: Option<&Value>,
    ) -> Status;
    fn exit(&mut self, node: &Value, ancestors: &[&Value]) -> Status;
}

/// 深度优先遍历，对应 Lute 的 ast.Walk。
///
/// enter → children → exit；SkipChildren 跳过子节点但**仍然调 exit**。
pub fn walk<R: Renderer>(
    renderer: &mut R,
    node: &Value,
    ancestors: &[&Value],
    previous: Option<&Value>,
    next: Option<&Value>,
) -> Status {
    let status = renderer.enter(node, ancestors, previous, next);
    if status == Status::Stop {
        return Status::Stop;
    }
    if status != Status::SkipChildren {
        if let Some(children) = node.get("Children").and_then(Value::as_array) {
            let mut chain: Vec<&Value> = ancestors.to_vec();
            chain.push(node);
            for (index, child) in children.iter().enumerate() {
                let last = if index > 0 { Some(&children[index - 1]) } else { None };
                let follow = children.get(index + 1);
                if walk(renderer, child, &chain, last, follow) == Status::Stop {
                    return Status::Stop;
                }
            }
        }
    }
    renderer.exit(node, ancestors)
}

// ---------- 节点查询辅助 ----------

/// 节点的 Data 字段（Lute 的 Tokens 序列化后的名字）。
pub fn data_bytes(node: &Value) -> Vec<u8> {
    node.get("Data")
        .and_then(Value::as_str)
        .map(|text| text.as_bytes().to_vec())
        .unwrap_or_default()
}

pub fn data_string(node: &Value) -> String {
    node.get("Data")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string()
}

pub fn first_child_tokens(node: &Value) -> Vec<u8> {
    node.get("Children")
        .and_then(Value::as_array)
        .and_then(|items| items.first())
        .map(data_bytes)
        .unwrap_or_default()
}

/// 把节点的 Properties 摊成属性对，对应 Lute 里 `append(attrs, node.KramdownIAL...)`。
///
/// 注意两者不是一回事：Lute 的 `KramdownIAL` 是保持文档顺序的 `[][]string`，
/// rebec 这边存的是 serde_json 的 Map（没开 preserve_order，所以按键名排序）。
/// 常见 IAL（`id` 在前、其余一个）两种顺序一样，只有键顺序特别的 IAL 才会差。
pub fn properties_attrs(node: &Value) -> Vec<(String, String)> {
    let Some(props) = node.get("Properties").and_then(Value::as_object) else {
        return Vec::new();
    };
    props
        .iter()
        .map(|(key, value)| (key.clone(), value.as_str().unwrap_or("").to_string()))
        .collect()
}

/// 对应 Lute 的 ChildByType：**只找直接子节点**。
///
/// 别和 ChildrenByType 搞混——那个用 Walk 实现，是递归的。
/// 图片的 dest 必须用这个，否则 ![foo ![bar](/url)](/url2) 会取到内层的 /url。
pub fn child_tokens_opt(node: &Value, node_type: &str) -> Option<Vec<u8>> {
    find_child_by_type(node, node_type).map(data_bytes)
}

pub fn child_tokens(node: &Value, node_type: &str) -> Vec<u8> {
    child_tokens_opt(node, node_type).unwrap_or_default()
}

pub fn find_child_by_type<'a>(node: &'a Value, node_type: &str) -> Option<&'a Value> {
    let children = node.get("Children").and_then(Value::as_array)?;
    children
        .iter()
        .find(|child| child.get("Type").and_then(Value::as_str) == Some(node_type))
}

/// 对应 Lute 的 ChildrenByType：递归找第一个（用 Walk 实现的那个）。
pub fn deep_child_tokens_opt(node: &Value, node_type: &str) -> Option<Vec<u8>> {
    if node.get("Type").and_then(Value::as_str) == Some(node_type) {
        return Some(data_bytes(node));
    }
    let children = node.get("Children").and_then(Value::as_array)?;
    for child in children {
        if let Some(tokens) = deep_child_tokens_opt(child, node_type) {
            return Some(tokens);
        }
    }
    None
}

/// 递归收集节点里的文本，对应 ast.Node.Text()。
pub fn node_text(node: &Value) -> String {
    let mut out = String::new();
    fn visit(node: &Value, out: &mut String) {
        let node_type = node.get("Type").and_then(Value::as_str).unwrap_or("");
        match node_type {
            // 严格跟着 ast.Node.Text() 的类型表，不多不少。
            // 特别注意：不包含 NodeEmojiAlias / NodeEmojiUnicode，
            // 所以两个 emoji 相邻时 PreviousNodeText 是空的，会补零宽空格。
            "NodeText" | "NodeLinkText" | "NodeBlockRefText" | "NodeBlockRefDynamicText"
            | "NodeFileAnnotationRefText" | "NodeFootnotesRef" => {
                out.push_str(node.get("Data").and_then(Value::as_str).unwrap_or(""));
            }
            "NodeTextMark" => {
                out.push_str(
                    node.get("TextMarkTextContent")
                        .and_then(Value::as_str)
                        .unwrap_or(""),
                );
            }
            _ => {}
        }
        if let Some(children) = node.get("Children").and_then(Value::as_array) {
            for child in children {
                visit(child, out);
            }
        }
    }
    visit(node, &mut out);
    out
}

/// 对应 ast.Node.ParentIs：沿祖先链**递归**找类型，不是只看直接父节点。
///
/// 这个语义很容易被误当成直接父判断。比如行内数学内容在表格单元格里时，
/// 它的直接父是 NodeInlineMath，只有沿链往上才能碰到 NodeTableCell。
pub fn parent_is(ancestors: &[&Value], node_type: &str) -> bool {
    ancestors
        .iter()
        .rev()
        .take(128)
        .any(|node| node.get("Type").and_then(Value::as_str) == Some(node_type))
}

/// 前一个兄弟的文本，对应 node.PreviousNodeText()。
pub fn previous_text(previous: Option<&Value>) -> String {
    match previous {
        Some(node) => node_text(node),
        None => String::new(),
    }
}

/// 列表标记，对应 renderList / renderListItem 里那几个 switch。
pub fn list_marker(node: &Value, typ: u64) -> Option<String> {
    let list_data = node.get("ListData")?;
    let bullet_char = list_data
        .get("BulletChar")
        .and_then(Value::as_u64)
        .unwrap_or(0);
    // ListData.Marker 是 []byte，JSON 里按 base64 存
    let marker = || {
        list_data
            .get("Marker")
            .and_then(Value::as_str)
            .map(|text| String::from_utf8_lossy(&base64_decode(text)).into_owned())
    };
    let ordered = || {
        let num = list_data.get("Num").and_then(Value::as_i64).unwrap_or(0);
        let delimiter = list_data
            .get("Delimiter")
            .and_then(Value::as_u64)
            .unwrap_or(0);
        Some(format!("{num}{}", delimiter as u8 as char))
    };
    match typ {
        0 => marker(),
        1 => ordered(),
        3 => {
            if bullet_char == 0 {
                ordered()
            } else {
                marker()
            }
        }
        _ => None,
    }
}

/// 判断列表项是不是任务列表项。
///
/// Lute 两个渲染器（wysiwyg 和 IR）用的都是严格的三层结构 li.p.task，
/// 也就是列表项的第一个孩子必须是段落，段落的第一个孩子必须是任务标记。
/// 早先这里还额外放过「第一个孩子直接就是标记」的情况，那是错的：
/// 引用块开头的任务项会被误判成任务项，多挂一个 class。
pub fn is_task_list_item(node: &Value) -> bool {
    node.get("Children")
        .and_then(Value::as_array)
        .and_then(|items| items.first())
        .and_then(|first| first.get("Children"))
        .and_then(Value::as_array)
        .and_then(|items| items.first())
        .map(|item| item.get("Type").and_then(Value::as_str) == Some("NodeTaskListItemMarker"))
        .unwrap_or(false)
}

pub fn task_list_item_checked(node: &Value) -> bool {
    let Some(first) = node
        .get("Children")
        .and_then(Value::as_array)
        .and_then(|items| items.first())
    else {
        return false;
    };
    let marker = if first.get("Type").and_then(Value::as_str) == Some("NodeTaskListItemMarker") {
        first
    } else {
        match first
            .get("Children")
            .and_then(Value::as_array)
            .and_then(|items| items.first())
        {
            Some(item) => item,
            None => return false,
        }
    };
    marker
        .get("TaskListItemChecked")
        .and_then(Value::as_bool)
        .unwrap_or(false)
}

/// 这些语言不走高亮，用 div 包裹，对应 NoHighlight。
///
/// 注意 Lute 里是大小写敏感的完全相等比较，不是切片包含。
pub fn no_highlight(language: &str) -> bool {
    if language.is_empty() {
        return false;
    }
    matches!(
        language,
        "mermaid" | "echarts" | "abc" | "graphviz" | "mindmap" | "flowchart" | "plantuml"
            | "infographic"
    )
}

/// 解开 base64。Lute 的 []byte 字段在 JSON 里都是 base64。
pub fn base64_decode(input: &str) -> Vec<u8> {
    let mut out = Vec::with_capacity(input.len() * 3 / 4 + 3);
    let mut buffer = 0u32;
    let mut bits = 0u32;
    for byte in input.bytes() {
        let value = match byte {
            b'A'..=b'Z' => byte - b'A',
            b'a'..=b'z' => byte - b'a' + 26,
            b'0'..=b'9' => byte - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            b'=' => break,
            _ => continue,
        } as u32;
        buffer = (buffer << 6) | value;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((buffer >> bits) as u8);
        }
    }
    out
}

/// 裁掉首尾空白，对应 Go 的 bytes.TrimSpace。
pub fn trim_space(tokens: &[u8]) -> Vec<u8> {
    String::from_utf8_lossy(tokens).trim().as_bytes().to_vec()
}

/// 对应 LinkPath：先套 LinkBase 再套 LinkPrefix。
pub fn link_path(link_base: &str, link_prefix: &str, dest: &[u8]) -> Vec<u8> {
    let mut out = dest.to_vec();
    if !link_base.is_empty() && is_relative_path(&out) {
        let mut base = link_base.as_bytes().to_vec();
        if !base.ends_with(b"/") {
            base.push(b'/');
        }
        let mut next = base.clone();
        next.extend_from_slice(&out);
        if next != base {
            out = next;
        }
    }
    if !link_prefix.is_empty() {
        let mut next = link_prefix.as_bytes().to_vec();
        next.extend_from_slice(&out);
        out = next;
    }
    out
}

pub fn is_relative_path(dest: &[u8]) -> bool {
    if dest.is_empty() {
        return true;
    }
    if dest[0] == b'/' {
        return false;
    }
    for byte in dest {
        if *byte == b':' {
            return false;
        }
        if *byte == b'/' {
            break;
        }
    }
    true
}

/// 在字节串里找子串，对应 bytes.Index。
pub fn find_bytes(haystack: &[u8], needle: &[u8]) -> Option<usize> {    if needle.is_empty() || haystack.len() < needle.len() {
        return None;
    }
    haystack.windows(needle.len()).position(|w| w == needle)
}

/// 对应 bytes.ReplaceAll：把 needle 全部换成 replacement。
pub fn replace_all_bytes(haystack: &[u8], needle: &[u8], replacement: &[u8]) -> Vec<u8> {
    if needle.is_empty() {
        return haystack.to_vec();
    }
    let mut out = Vec::with_capacity(haystack.len());
    let mut rest = haystack;
    while let Some(index) = find_bytes(rest, needle) {
        out.extend_from_slice(&rest[..index]);
        out.extend_from_slice(replacement);
        rest = &rest[index + needle.len()..];
    }
    out.extend_from_slice(rest);
    out
}

/// 对应 BaseRenderer.tagSrcPath：HTML 块里 `src="…"` 后面那整段走一遍 LinkPath，
/// 结果以 `//` 开头（协议相对地址）的补上 `https:`。
///
/// Go 里 `src` 取的是 `src="` 之后的**全部**内容而不是到引号为止，
/// 再拿它去 ReplaceAll，所以实际效果就是给那个 URL 补协议头。这里照实复刻。
pub fn tag_src_path(
    link_base: &str,
    link_prefix: &str,
    caret: char,
    tokens: &[u8],
) -> Vec<u8> {
    let needle = b"src=\"";
    // Go 的写法是 `0 < srcIndex`，等于零也跳过
    let Some(index) = find_bytes(tokens, needle) else {
        return tokens.to_vec();
    };
    if index == 0 {
        return tokens.to_vec();
    }
    let src = &tokens[index + needle.len()..];
    // 插入符不算内容，见 Go 里的 bytes.ReplaceAll(src, CaretTokens, nil)
    let mut caret_bytes = [0u8; 4];
    let caret_str = caret.encode_utf8(&mut caret_bytes).as_bytes();
    let src_without_caret = replace_all_bytes(src, caret_str, b"");
    if src_without_caret.is_empty() {
        return tokens.to_vec();
    }
    let target = link_path(link_base, link_prefix, src);
    let origin = if target.starts_with(b"//") {
        let mut next = b"https:".to_vec();
        next.extend_from_slice(&target);
        next
    } else {
        target
    };
    replace_all_bytes(tokens, src, &origin)
}

/// 取 NodeLinkRefDef 里第一个 NodeLink 的 NodeLinkDest 文本。
pub fn first_link_dest(node: &Value) -> String {
    let Some(children) = node.get("Children").and_then(Value::as_array) else {
        return String::new();
    };
    for child in children {
        if child.get("Type").and_then(Value::as_str) != Some("NodeLink") {
            continue;
        }
        if let Some(tokens) = child_tokens_opt(child, "NodeLinkDest") {
            return String::from_utf8_lossy(&tokens).into_owned();
        }
    }
    String::new()
}

/// 对应 linkRefFoldKey：取 SimpleFold 折叠环里最小的字符当键。
///
/// 目前只做 ASCII 大写化。Lute 对非 ASCII 还会取 SimpleFold 环的最小字符，
/// 那需要一张从 Go 导出的表。
pub fn fold_key(label: &str) -> String {
    label
        .chars()
        .map(|ch| {
            if ch.is_ascii_lowercase() {
                ch.to_ascii_uppercase()
            } else {
                ch
            }
        })
        .collect()
}

/// 收集链接引用定义：label（折叠后）→ (dest, title)。
pub fn collect_link_ref_defs(tree: &Value) -> std::collections::HashMap<String, (String, String)> {
    let mut out = std::collections::HashMap::new();
    fn visit(node: &Value, out: &mut std::collections::HashMap<String, (String, String)>) {
        if node.get("Type").and_then(Value::as_str) == Some("NodeLinkRefDef") {
            let label = data_string(node);
            let dest = first_link_dest(node);
            // 层级是 NodeLinkRefDef -> NodeLink -> NodeLinkTitle
            let title = find_child_by_type(node, "NodeLink")
                .and_then(|link| child_tokens_opt(link, "NodeLinkTitle"))
                .map(|tokens| String::from_utf8_lossy(&tokens).into_owned())
                .unwrap_or_default();
            out.insert(fold_key(&label), (dest, title));
        }
        if let Some(children) = node.get("Children").and_then(Value::as_array) {
            for child in children {
                visit(child, out);
            }
        }
    }
    visit(tree, &mut out);
    out
}

/// 按文档顺序算出所有标题的规范化 id，对应 Lute 的 headingID0。
pub fn collect_heading_ids(tree: &Value) -> Vec<String> {
    let mut ids: Vec<String> = Vec::new();
    let mut seen: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
    let mut stack: Vec<&Value> = vec![tree];
    while let Some(node) = stack.pop() {
        if node.get("Type").and_then(Value::as_str) == Some("NodeHeading") {
            let mut id = normalize_heading_id(node);
            while seen.contains_key(&id) {
                id.push('-');
            }
            seen.insert(id.clone(), 1);
            ids.push(id);
        }
        if let Some(children) = node.get("Children").and_then(Value::as_array) {
            for child in children.iter().rev() {
                stack.push(child);
            }
        }
    }
    ids
}

pub fn heading_id_tokens(node: &Value) -> String {
    child_tokens_opt(node, "NodeHeadingID")
        .map(|tokens| String::from_utf8_lossy(&tokens).into_owned())
        .unwrap_or_default()
}

/// 对应 normalizeHeadingID。
pub fn normalize_heading_id(heading: &Value) -> String {
    let custom = heading_id_tokens(heading);
    let id = if custom.is_empty() {
        node_text(heading)
    } else {
        custom
    };
    let trimmed = id.trim_start_matches('#');
    let mut out = String::with_capacity(trimmed.len());
    for ch in trimmed.chars() {
        if ch == '\u{2038}' {
            continue;
        }
        if ch.is_alphanumeric() {
            out.push(ch);
        } else {
            out.push('-');
        }
    }
    out
}

/// 按文档顺序（DFS，enter 序）收集所有 NodeFootnotesDef，
/// 对应 Tree.indexFootnotesDefs。
///
/// 渲染器自己也要按同样顺序收一份（Go 的 BaseRenderer.FootnotesDefs），
/// 两边顺序一致是 ref 序号能对上的前提。
pub fn collect_footnotes_defs(tree: &Value) -> Vec<Value> {
    fn visit(node: &Value, defs: &mut Vec<Value>) {
        if node.get("Type").and_then(Value::as_str) == Some("NodeFootnotesDef") {
            defs.push(node.clone());
        }
        if let Some(children) = node.get("Children").and_then(Value::as_array) {
            for child in children {
                visit(child, defs);
            }
        }
    }
    let mut defs = Vec::new();
    visit(tree, &mut defs);
    defs
}

/// 对应 Tree.FindFootnotesDef：按标签（忽略大小写）找定义，
/// 返回 1 基序号（就是脚注显示的数字）和定义节点。
///
/// 注意：Lute 在 Vditor 和 Protyle 模式下会把标签里的插入符先删掉再比。
pub fn find_footnotes_def<'a>(
    defs: &'a [Value],
    label: &[u8],
    strip_caret: bool,
) -> Option<(usize, &'a Value)> {
    let mut label = String::from_utf8_lossy(label).into_owned();
    if strip_caret {
        label = label.replace('\u{2038}', "");
    }
    let key = fold_key(&label);
    let index = defs
        .iter()
        .position(|def| fold_key(&data_string(def)) == key)?;
    Some((index + 1, &defs[index]))
}

/// 对应 SubStr：按字符（不是字节）截前 length 个。
pub fn sub_str(text: &str, length: usize) -> String {
    text.chars().take(length).collect()
}

/// 对应 setextHeadingLen：按最后一行的显示宽度算（非 ASCII 算 2），空则 3。
///
/// IR 和 SV 两个渲染器都要用它算 setext 标题下面那条线要画多长。
pub fn setext_heading_len(node: &Value) -> usize {
    fn visit(node: &Value, out: &mut String) {
        let node_type = node.get("Type").and_then(Value::as_str).unwrap_or("");
        if node_type == "NodeText" || node_type == "NodeLinkText" || node_type == "NodeSoftBreak" {
            out.push_str(node.get("Data").and_then(Value::as_str).unwrap_or(""));
        }
        if let Some(children) = node.get("Children").and_then(Value::as_array) {
            for child in children {
                visit(child, out);
            }
        }
    }
    let mut content = String::new();
    visit(node, &mut content);
    let content = content.replace('\u{2038}', "");
    let last_line = content.split('\n').next_back().unwrap_or("");
    let mut len = 0usize;
    for ch in last_line.chars() {
        if ch.len_utf8() > 1 {
            len += 2;
        } else {
            len += 1;
        }
    }
    if len == 0 {
        len = 3;
    }
    len
}

/// 按标签去重，只保留首次出现的定义，对应 renderFootnotesDef 里那段 found 判断。
pub fn dedup_footnotes(defs: &[Value]) -> Vec<Value> {
    let mut out: Vec<Value> = Vec::with_capacity(defs.len());
    let mut seen: Vec<String> = Vec::with_capacity(defs.len());
    for def in defs {
        let key = fold_key(&data_string(def));
        if seen.contains(&key) {
            continue;
        }
        seen.push(key);
        out.push(def.clone());
    }
    out
}

/// 把新节点插到「最后一个最深子节点」之后，对应 Node.LastDeepestChild + InsertAfter。
///
/// next_sibling 为 None 时就是追加到末尾。
fn push_after_last_deepest(node: &mut Value, child: Value) {
    // 先看清最深那条链的路径（每层取最后一个下标）
    let mut path: Vec<usize> = Vec::new();
    {
        let mut current = &*node;
        loop {
            let children = match current.get("Children").and_then(Value::as_array) {
                Some(list) if !list.is_empty() => list,
                _ => break,
            };
            path.push(children.len() - 1);
            current = &children[children.len() - 1];
        }
    }
    // 退回一层：真正要插入的是最深节点的父节点的 Children 末尾
    let mut current = node;
    if let Some((_, parents)) = path.split_last() {
        for index in parents {
            current = current
                .get_mut("Children")
                .and_then(Value::as_array_mut)
                .expect("Children 一定存在")
                .get_mut(*index)
                .expect("下标来自前面的遍历");
        }
    }
    // 没有子节点的定义也要能挂上回跳链接，所以这里缺 Children 就建一个
    let list = current
        .as_object_mut()
        .expect("节点一定是对象")
        .entry("Children")
        .or_insert_with(|| Value::Array(Vec::new()));
    list.as_array_mut()
        .expect("Children 一定是数组")
        .push(child);
}

/// 造一个 NodeInlineHTML 节点，对应 ast.Node{Type: NodeInlineHTML, Tokens: …}。
pub fn inline_html_node(html: &str) -> Value {
    serde_json::json!({"Type": "NodeInlineHTML", "Data": html})
}

/// 对应 RenderFootnotes：把收集到的脚注定义渲染成文末的定义块。
///
/// 每个定义会单独起一个渲染器渲染，并在它最后插入回跳链接。
pub fn render_footnotes_tail<F>(defs: &[Value], mut render_def: F) -> String
where
    F: FnMut(&Value) -> String,
{
    if defs.is_empty() {
        return String::new();
    }
    let mut out = String::from("<div class=\"footnotes-defs-div\">");
    out.push_str("<hr class=\"footnotes-defs-hr\" />\n");
    out.push_str("<ol class=\"footnotes-defs-ol\">");
    for (index, def) in defs.iter().enumerate() {
        out.push_str(&format!("<li id=\"footnotes-def-{}\">", index + 1));
        let mut def = def.clone();
        // 回跳链接要按引用出现顺序排在定义末尾，所以逆序插到同一位置
        if let Some(refs) = def.get("FootnotesRefs").and_then(Value::as_array) {
            let links: Vec<String> = refs
                .iter()
                .map(|item| {
                    let id = item
                        .get("FootnotesRefId")
                        .and_then(Value::as_str)
                        .unwrap_or("");
                    format!(
                        " <a href=\"#footnotes-ref-{id}\" class=\"vditor-footnotes__goto-ref\">↩</a>"
                    )
                })
                .collect();
            // 逆序插入到「最后一个最深子节点」之后，最终顺序就是正序
            for link in links.iter().rev() {
                push_after_last_deepest(&mut def, inline_html_node(link));
            }
        }
        out.push_str(&render_def(&def));
        out.push_str("</li>\n");
    }
    out.push_str("</ol></div>");
    out
}