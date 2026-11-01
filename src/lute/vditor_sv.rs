//! Vditor 分屏预览 DOM 渲染器，逐函数对照 Lute 的 render/vditor_sv_renderer.go。
//!
//! 和前两个 Vditor 渲染器最大的不同：它用**节点级的输出缓冲栈**。
//! 行内节点进入时把输出切到一个新 buffer，退出时把这整段 buffer 加上标签、合并回上层。
//! 所以强调整块最后变成 `<span class="em">…` 而不是像 IR 那样在标记两侧插 span。
//!
//! 换行也特殊：不是写 `\n`，而是写 `NewlineSV` 那个固定 HTML 片段，
//! 而且 `Newline()` 是幂等的（上一次输出已经是 NewlineSV 就不重复写）。

use serde_json::Value;

use super::html;
use super::options::RenderOptions;
use super::render_base::{data_bytes, trim_space, Renderer, Status, Writer};

/// 对应 NewlineSV：SV 模式里的“换行”是一个 HTML 片段，不是一个 `\n`。
pub const NEWLINE_SV: &str =
    "<span data-type=\"newline\"><br /><span style=\"display: none\">\n</span></span>";

/// 插入符，对应 editor.Caret。
#[allow(dead_code)]
const CARET: char = '\u{2038}';

pub struct SvRenderer<'a> {
    /// 渲染选项。链接、图片、行内代码的清洗规则都要读它，下一批节点会用到。
    #[allow(dead_code)]
    options: &'a RenderOptions,
    /// 输出缓冲栈。栈顶是当前正在写的 buffer。
    stack: Vec<String>,
    /// 最近输出的若干字节，用来实现幂等的 `Newline()`。
    last_out: String,
    /// 只为满足 Renderer trait 的 disable_tags 计数；SV 的输出不走它。
    writer: Writer,
}

impl<'a> SvRenderer<'a> {
    pub fn new(options: &'a RenderOptions) -> Self {
        Self {
            options,
            stack: vec![String::new()],
            last_out: String::new(),
            writer: Writer::new(),
        }
    }

    pub fn render(mut self, tree: &Value) -> String {
        self.walk(tree, &[], None, None);
        // 对应 renderDocument 退出时的 bytes.Trim：首尾空白全裁掉
        self.stack.pop().unwrap_or_default().trim_matches([' ', '\t', '\n']).to_string()
    }

    // ---------- 输出 ----------

    fn current(&mut self) -> &mut String {
        self.stack.last_mut().expect("栈底永远存在")
    }

    fn write_str(&mut self, content: &str) {
        if content.is_empty() {
            return;
        }
        self.current().push_str(content);
        self.last_out.push_str(content);
        if self.last_out.len() > 1024 {
            // 只留末尾 512 字节左右就够判 HasSuffix；切点必须落在字符边界上，
            // 否则遇到 emoji 这类多字节字符会 panic。
            let mut keep = self.last_out.len() - 512;
            while !self.last_out.is_char_boundary(keep) {
                keep += 1;
            }
            self.last_out = self.last_out[keep..].to_string();
        }
    }

    fn write(&mut self, content: &[u8]) {
        self.write_str(&String::from_utf8_lossy(content));
    }

    /// 对应 Newline()：上一次输出已经是 NewlineSV 就什么都不做。
    fn newline(&mut self) {
        if !self.last_out.ends_with(NEWLINE_SV) {
            self.write_str(NEWLINE_SV);
        }
    }

    fn tag(&mut self, name: &str, attrs: &[(&str, String)], self_closing: bool) {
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

    /// 写一个 marker span：`<span class="vditor-sv__marker…">内容</span>`。
    fn marker(&mut self, extra_class: &str, content: &str) {
        let class = if extra_class.is_empty() {
            "vditor-sv__marker".to_string()
        } else {
            format!("vditor-sv__marker--{extra_class}")
        };
        self.tag("span", &[("class", class)], false);
        self.write_str(content);
        self.tag("/span", &[], false);
    }

    // ---------- 缓冲栈 ----------

    fn push_buffer(&mut self) {
        self.stack.push(String::new());
    }

    /// 把栈顶 buffer 合并回上层，不加类。对应 popWriter。
    fn pop_writer(&mut self) {
        let done = self.stack.pop().unwrap_or_default();
        self.current().push_str(&done);
        self.last_out.push_str(&done);
    }

    /// 把栈顶 buffer 的每个顶层元素加上 class，再合并回去。对应 popWriteClass + renderClass。
    fn pop_write_class(&mut self, class: &str) {
        let done = self.stack.pop().unwrap_or_default();
        let patched = add_class_to_top_level(&done, class);
        self.current().push_str(&patched);
        self.last_out.push_str(&patched);
    }

    fn walk(
        &mut self,
        node: &Value,
        ancestors: &[&Value],
        previous: Option<&Value>,
        next: Option<&Value>,
    ) -> Status {
        super::render_base::walk(self, node, ancestors, previous, next)
    }
}

/// 对应 renderClass：给 HTML 片段的**每个顶层元素**的开始标签加上 class。
///
/// 不写完整 HTML 解析器：只扫顶层元素开始标签，就地改它的 `class` 属性，其余字节原样保留。
/// 这样和 Go 的“解析→改属性→重新序列化”语义一致，又不会引入属性顺序差异。
fn add_class_to_top_level(fragment: &str, class: &str) -> String {
    let mut out = String::with_capacity(fragment.len() + class.len() * 2);
    let bytes = fragment.as_bytes();
    let mut index = 0usize;
    let mut depth = 0usize;
    while index < bytes.len() {
        if bytes[index] != b'<' {
            out.push(bytes[index] as char);
            index += 1;
            continue;
        }
        // 找到这个标签的结尾
        let Some(close) = fragment[index..].find('>').map(|pos| index + pos) else {
            out.push_str(&fragment[index..]);
            break;
        };
        let tag_text = &fragment[index..=close];
        let is_end = tag_text.starts_with("</");
        let is_self_closing = tag_text.ends_with("/>");
        if is_end {
            depth = depth.saturating_sub(1);
            out.push_str(tag_text);
        } else if depth == 0 {
            // 顶层开始标签：给它加 class
            out.push_str(&patch_start_tag(tag_text, class));
            if !is_self_closing {
                depth += 1;
            }
        } else {
            out.push_str(tag_text);
            if !is_self_closing {
                depth += 1;
            }
        }
        index = close + 1;
    }
    out
}

/// 给一个开始标签加入 class：已有就追加，没有就插在标签名后面。
fn patch_start_tag(tag: &str, class: &str) -> String {
    if let Some(pos) = tag.find(" class=\"") {
        let value_start = pos + " class=\"".len();
        if let Some(rel_end) = tag[value_start..].find('"') {
            let value_end = value_start + rel_end;
            let mut out = String::with_capacity(tag.len() + class.len() + 1);
            out.push_str(&tag[..value_end]);
            out.push(' ');
            out.push_str(class);
            out.push_str(&tag[value_end..]);
            return out;
        }
    }
    // 没有 class，插在标签名之后
    let name_end = tag
        .find(|c: char| c.is_whitespace() || c == '>' || c == '/')
        .unwrap_or(tag.len());
    let mut out = String::with_capacity(tag.len() + class.len() + 9);
    out.push_str(&tag[..name_end]);
    out.push_str(" class=\"");
    out.push_str(class);
    out.push('"');
    out.push_str(&tag[name_end..]);
    out
}

impl<'a> Renderer for SvRenderer<'a> {
    fn writer_mut(&mut self) -> &mut Writer {
        &mut self.writer
    }

    fn enter(
        &mut self,
        node: &Value,
        ancestors: &[&Value],
        previous: Option<&Value>,
        next: Option<&Value>,
    ) -> Status {
        SvRenderer::enter(self, node, ancestors, previous, next)
    }

    fn exit(&mut self, node: &Value, ancestors: &[&Value]) -> Status {
        SvRenderer::exit(self, node, ancestors)
    }
}

impl<'a> SvRenderer<'a> {
    fn enter(
        &mut self,
        node: &Value,
        ancestors: &[&Value],
        previous: Option<&Value>,
        next: Option<&Value>,
    ) -> Status {
        let _ = (ancestors, previous, next);
        let Some(node_type) = node.get("Type").and_then(Value::as_str) else {
            return Status::Continue;
        };
        match node_type {
            "NodeDocument" | "NodeParagraph" => {
                self.push_buffer();
                Status::Continue
            }
            "NodeText" => {
                // 表格里整块走原文，行内不再渲染
                if super::render_base::parent_is(ancestors, "NodeTableCell") {
                    return Status::Continue;
                }
                let tokens = data_bytes(node);
                let trimmed = String::from_utf8_lossy(&tokens).trim_end_matches('\n').to_string();
                self.tag("span", &[("data-type", "text".to_string())], false);
                let escaped = html::escape_html(trimmed.as_bytes());
                self.write(&escaped);
                self.tag("/span", &[], false);
                Status::Continue
            }
            "NodeEmphasis" | "NodeStrong" | "NodeStrikethrough" | "NodeMark" | "NodeSup"
            | "NodeSub" => {
                self.push_buffer();
                Status::Continue
            }
            "NodeEmA6kOpenMarker" | "NodeEmA6kCloseMarker" => {
                self.marker("bi", "*");
                Status::Continue
            }
            "NodeEmU8eOpenMarker" | "NodeEmU8eCloseMarker" => {
                self.marker("bi", "_");
                Status::Continue
            }
            "NodeStrongA6kOpenMarker" | "NodeStrongA6kCloseMarker" => {
                self.marker("bi", "**");
                Status::Continue
            }
            "NodeStrongU8eOpenMarker" | "NodeStrongU8eCloseMarker" => {
                self.marker("bi", "__");
                Status::Continue
            }
            "NodeStrikethrough1OpenMarker" | "NodeStrikethrough1CloseMarker" => {
                self.marker("", "~");
                Status::Continue
            }
            "NodeStrikethrough2OpenMarker" | "NodeStrikethrough2CloseMarker" => {
                self.marker("", "~~");
                Status::Continue
            }
            "NodeMark1OpenMarker" | "NodeMark1CloseMarker" => {
                self.marker("", "=");
                Status::Continue
            }
            "NodeMark2OpenMarker" | "NodeMark2CloseMarker" => {
                self.marker("", "==");
                Status::Continue
            }
            "NodeSupOpenMarker" | "NodeSupCloseMarker" | "NodeSubOpenMarker"
            | "NodeSubCloseMarker" => {
                self.marker("", "^");
                Status::Continue
            }
            "NodeHardBreak" | "NodeSoftBreak" => {
                self.newline();
                Status::Continue
            }
            "NodeCodeSpanOpenMarker" => {
                let markers = code_span_markers(ancestors, node);
                // 下一个兄弟以反引号开头时补一个空格，否则会和标记符黏在一起
                let needs_space = next
                    .map(|follow| data_bytes(follow).starts_with(b"`"))
                    .unwrap_or(false);
                let text = if needs_space {
                    format!("{markers} ")
                } else {
                    markers
                };
                self.marker("", &text);
                self.tag("span", &[], false);
                Status::Continue
            }
            "NodeCodeSpanCloseMarker" => {
                self.tag("/span", &[], false);
                let markers = code_span_markers(ancestors, node);
                let needs_space = previous
                    .map(|before| data_bytes(before).ends_with(b"`"))
                    .unwrap_or(false);
                let text = if needs_space {
                    format!(" {markers}")
                } else {
                    markers
                };
                self.marker("", &text);
                Status::Continue
            }
            "NodeCodeSpanContent" => {
                let tokens = data_bytes(node);
                let escaped = html::escape_html(&tokens);
                self.write(&escaped);
                Status::Continue
            }
            "NodeCodeBlockFenceOpenMarker" => {
                let tokens = data_bytes(node);
                let text = String::from_utf8_lossy(&tokens).into_owned();
                self.tag(
                    "span",
                    &[
                        ("data-type", "code-block-open-marker".to_string()),
                        ("class", "vditor-sv__marker".to_string()),
                    ],
                    false,
                );
                self.write_str(&text);
                self.tag("/span", &[], false);
                Status::Continue
            }
            "NodeCodeBlockFenceInfoMarker" => {
                let info = node
                    .get("CodeBlockInfo")
                    .and_then(Value::as_str)
                    .map(super::render_base::base64_decode)
                    .unwrap_or_default();
                self.tag(
                    "span",
                    &[
                        ("class", "vditor-sv__marker--info".to_string()),
                        ("data-type", "code-block-info".to_string()),
                    ],
                    false,
                );
                self.write(&info);
                self.tag("/span", &[], false);
                self.newline();
                Status::Continue
            }
            "NodeCodeBlockCode" | "NodeMathBlockContent" | "NodeYamlFrontMatterContent" => {
                self.tag("span", &[("data-type", "text".to_string())], false);
                let tokens = trim_space(&data_bytes(node));
                let escaped = html::escape_html(&tokens);
                let text = String::from_utf8_lossy(&escaped).into_owned();
                let joined = text.replace(
                    '\n',
                    &format!("<span data-type=\"padding\"></span>{NEWLINE_SV}"),
                );
                self.write_str(&joined);
                self.tag("/span", &[], false);
                Status::Continue
            }
            "NodeThematicBreak" => {
                self.marker("", "***");
                self.newline();
                self.write_str(NEWLINE_SV);
                Status::Continue
            }
            _ => self.render_default(node),
        }
    }

    fn exit(&mut self, node: &Value, _ancestors: &[&Value]) -> Status {
        let Some(node_type) = node.get("Type").and_then(Value::as_str) else {
            return Status::Continue;
        };
        match node_type {
            "NodeDocument" => {
                self.pop_writer();
                Status::Continue
            }
            "NodeParagraph" => {
                self.newline();
                self.pop_writer();
                Status::Continue
            }
            "NodeEmphasis" => {
                self.pop_write_class("em");
                Status::Continue
            }
            "NodeStrong" => {
                self.pop_write_class("strong");
                Status::Continue
            }
            "NodeStrikethrough" => {
                self.pop_write_class("s");
                Status::Continue
            }
            "NodeMark" => {
                self.pop_write_class("mark");
                Status::Continue
            }
            "NodeSup" => {
                self.pop_write_class("sup");
                Status::Continue
            }
            "NodeSub" => {
                self.pop_write_class("sub");
                Status::Continue
            }
            _ => self.render_default(node),
        }
    }

    /// 未实现的节点。SV 还没写完，先用 Lute 那句 not found 把缺口暴露出来。
    fn render_default(&mut self, node: &Value) -> Status {
        let node_type = node.get("Type").and_then(Value::as_str).unwrap_or("");
        let tokens = data_bytes(node);
        self.write_str(&super::registered::not_found(node_type, &tokens));
        Status::Continue
    }
}

/// 行内代码的标记符：长度取父节点的 CodeMarkerLen。
fn code_span_markers(ancestors: &[&Value], _node: &Value) -> String {
    let len = ancestors
        .last()
        .and_then(|parent| parent.get("CodeMarkerLen"))
        .and_then(Value::as_u64)
        .unwrap_or(1) as usize;
    "`".repeat(len)
}
