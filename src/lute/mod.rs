//! Lute 的公开接口层。
//!
//! 目标是「对着 Lute 的方法名照抄」：Vditor 和思源怎么调 Lute，这里就怎么暴露，
//! 行为与 Lute 一致。实现上复用 rebec 自己的 `md` 解析器，不另起一套。
//!
//! 这一层和 `md` 的区别：`md` 只产出 JSON AST（对标 RenderJSON），
//! 这里要把 AST 渲染成 Vditor DOM、HTML、Markdown 等各种形状。

pub mod html;
pub mod highlight;
pub mod mindmap;
pub mod node_id;
pub mod options;
pub mod registered;
pub mod render;
pub mod render_base;
pub mod block_dom;
pub mod dom;
pub mod format;
pub mod fragment;
pub mod protyle;
pub mod space;
pub mod transform;
pub mod vditor;
pub mod vditor_dom;
pub mod vditor_ir;
pub mod vditor_ir_dom;
pub mod vditor_sv;

use std::collections::HashMap;

use crate::md;

/// Emoji 图片路径的占位符，Lute 表里有值的项用它表示「这是一张图片」。
const EMOJI_SITE_PLACEHOLDER: &str = "${emojiSite}";

/// 对应 Lute 的 `Lute` 结构体：一个引擎实例，持有解析与渲染两套选项。
///
/// Lute 是 Go 的，`lute.New()` 返回指针，所有 `Set*` 都改在实例上。
/// 这里用普通结构体，改选项要 `&mut self`——和 Go 的可变语义对齐。
pub struct Lute {
    /// 解析选项，对应 `Lute.ParseOptions`。
    pub parse_options: md::Options,
    /// 渲染选项，对应 `Lute.RenderOptions`。
    pub render_options: options::RenderOptions,
}

impl Default for Lute {
    fn default() -> Self {
        Self::new()
    }
}

impl Lute {
    /// 对应 `lute.New()`。
    pub fn new() -> Self {
        Self {
            parse_options: md::Options::default(),
            render_options: options::RenderOptions::default(),
        }
    }

    // ---------- 文本工具 ----------

    /// 对应 `Space`：在中西文之间插入空格。
    pub fn space(&self, text: &str) -> String {
        space::space0(text)
    }

    /// 对应 `EscapeHTMLStr`：转义 `&` `<` `>` `"`（不转单引号）。
    pub fn escape_html_str(&self, text: &str) -> String {
        html::escape_html_str(text)
    }

    /// 对应 `NewNodeID`：生成思源风格的块 id。
    pub fn new_node_id(&self) -> String {
        node_id::new_node_id()
    }

    /// 对应 `IsValidLinkDest`：判断字符串是不是一个合法的链接地址。
    ///
    /// Lute 的做法是「拿它当 markdown 解析一遍，看树是不是恰好一个块、块里第一个行内节点是链接」。
    /// 注意：以 `[` 开头的直接判否——这是 `IsValidLinkDest` 独有的前置检查，
    /// `GetLinkDest` 没有（所以 `[foo](bar)` 的 GetLinkDest 会给 "bar"）。
    pub fn is_valid_link_dest(&self, text: &str) -> bool {
        if text.trim().starts_with('[') {
            return false;
        }
        self.link_dest_node(text).is_some()
    }

    /// 对应 `GetLinkDest`：取出链接地址；不是合法链接时返回空串。
    pub fn get_link_dest(&self, text: &str) -> String {
        let trimmed = text.trim();
        if trimmed.starts_with("file://") {
            return trimmed.to_string();
        }
        match self.link_dest_node(trimmed) {
            Some(node) => node
                .get("Children")
                .and_then(|items| items.as_array())
                .and_then(|items| {
                    items
                        .iter()
                        .find(|item| item.get("Type").and_then(|t| t.as_str()) == Some("NodeLinkDest"))
                })
                .and_then(|node| node.get("Data"))
                .and_then(|data| data.as_str())
                .unwrap_or("")
                .to_string(),
            None => String::new(),
        }
    }

    /// Lute 里 `IsValidLinkDest` / `GetLinkDest` 共用这段「解析一遍看树形」的逻辑。
    fn link_dest_node(&self, text: &str) -> Option<serde_json::Value> {
        let trimmed = text.trim();
        let mut options = self.parse_options.clone();
        options.gfm_auto_link = true;
        let mut source = trimmed.to_string();
        if !source.ends_with('\n') {
            source.push('\n');
        }
        let tree = md::parse_with(&source, &options);
        let children = tree.get("Children").and_then(|items| items.as_array())?;
        // 必须恰好一个块
        if children.len() != 1 {
            return None;
        }
        let block = &children[0];
        let inline = block.get("Children").and_then(|items| items.as_array())?;
        // Lute 只看第一个行内节点是不是 NodeLink，不要求整块只有一个节点。
        // 所以 "https://a.com/with space" 也算合法链接，目标取到空格为止。
        let first = inline.first()?;
        if first.get("Type").and_then(|t| t.as_str()) != Some("NodeLink") {
            return None;
        }
        Some(first.clone())
    }

    // ---------- Emoji ----------

    /// 对应 `GetEmojis`：返回别名到 Unicode / 图片路径的字典。
    ///
    /// 值里的 `${emojiSite}` 会替换成当前配置的站点前缀。
    pub fn get_emojis(&self) -> HashMap<String, String> {
        let mut out = HashMap::new();
        let site = &self.parse_options.emoji_site;
        let mut push = |key: &str, value: &str| {
            let resolved = if value.contains(EMOJI_SITE_PLACEHOLDER) {
                value.replace(EMOJI_SITE_PLACEHOLDER, site)
            } else {
                value.to_string()
            };
            out.insert(key.to_string(), resolved);
        };
        match self.parse_options.alias_emoji.as_deref() {
            Some(table) => {
                for (key, value) in table {
                    push(key, value);
                }
            }
            None => {
                for (key, value) in crate::md::builtin_emoji_map() {
                    push(key, value);
                }
            }
        }
        out
    }

    /// 对应 `PutEmojis`：把给定的 emoji 字典合并进已有字典。
    pub fn put_emojis(&mut self, emojis: HashMap<String, String>) {
        let mut table = self.get_emojis();
        table.extend(emojis);
        self.parse_options.alias_emoji = Some(std::sync::Arc::new(table));
    }

    /// 对应 `RemoveEmoji`：删掉文本里出现的 Emoji Unicode。
    pub fn remove_emoji(&self, text: &str) -> String {
        let mut out = text.to_string();
        // Lute 遍历的是「Unicode → 别名」的反向表
        for (value, _) in self
            .parse_options
            .alias_emoji
            .as_deref()
            .map(|table| table.iter().map(|(k, v)| (v.clone(), k.clone())).collect::<Vec<_>>())
            .unwrap_or_default()
        {
            if !value.contains('.') && !value.contains(EMOJI_SITE_PLACEHOLDER) {
                out = out.replace(&value, "");
            }
        }
        out.trim().to_string()
    }

    // ---------- 术语 ----------

    /// 对应 `GetTerms`。
    pub fn get_terms(&self) -> HashMap<String, String> {
        self.render_options.terms.clone()
    }

    /// 对应 `PutTerms`：把给定的术语合并进已有字典。
    pub fn put_terms(&mut self, terms: HashMap<String, String>) {
        self.render_options.terms.extend(terms);
    }

    // ---------- 渲染 ----------

    /// 对应 `Md2HTML`：markdown → HTML。
    ///
    /// 对标的是 Vditor 加载的 JS 版 Lute——它不做语法高亮。
    pub fn md2html(&self, markdown: &str) -> String {
        let mut source = markdown.to_string();
        if !source.ends_with('\n') {
            source.push('\n');
        }
        let tree = md::parse_with(&source, &self.parse_options);
        render::HtmlRenderer::new(&self.render_options).render(&tree)
    }

    /// 对应 `Md2VditorDOM`：markdown → Vditor 所见即所得 DOM。
    pub fn md2vditor_dom(&self, markdown: &str) -> String {
        let mut source = markdown.to_string();
        if !source.ends_with('\n') {
            source.push('\n');
        }
        // 注意：不要设 vditor_wysiwyg。那个开关会让解析器保留链接目标里的反斜杠，
        // 而 Vditor 的 setLute 从来不设它——设了就和真实使用不一致。
        let tree = md::parse_with(&source, &self.parse_options);
        vditor::VditorRenderer::new(&self.render_options).render(&tree)
    }

    /// 对应 `Md2VditorIRDOM`：markdown → Vditor 即时渲染 DOM。
    pub fn md2vditor_ir_dom(&self, markdown: &str) -> String {
        let mut source = markdown.to_string();
        if !source.ends_with('\n') {
            source.push('\n');
        }
        let tree = md::parse_with(&source, &self.parse_options);
        vditor_ir::IrRenderer::new(&self.render_options).render(&tree)
    }

    /// 对应 `Md2VditorSVDOM`：markdown → Vditor 分屏预览 DOM。
    pub fn md2vditor_sv_dom(&self, markdown: &str) -> String {
        let mut source = markdown.to_string();
        if !source.ends_with('\n') {
            source.push('\n');
        }
        let tree = md::parse_with(&source, &self.parse_options);
        // 对应 Md2VditorSVDOM 最后那一步：整段输出里把插入符换成 <wbr>
        vditor_sv::SvRenderer::new(&self.render_options)
            .render(&tree)
            .replace('\u{2038}', "<wbr>")
    }

    /// 对应 `Format`：把 Markdown 重新格式化（解析成 AST 再渲染回 Markdown）。
    pub fn format(&self, markdown: &str) -> String {
        let mut source = markdown.to_string();
        if !source.ends_with('\n') {
            source.push('\n');
        }
        let tree = md::parse_with(&source, &self.parse_options);
        format::FormatRenderer::new(&self.render_options).render(&tree)
    }

    /// 对应 `VditorDOM2Md`：Vditor DOM → markdown。
    ///
    /// 注意 Go 的公开入口会把零宽空格**在进内部实现前全部删掉**，出来之后再删一次
    /// （`vditor_wysiwyg.go:83-88`）。这一步影响很大：`<li>ZWSP</li>` 删掉之后
    /// 就是个空列表项，空列表项不输出任何东西，整段嵌套列表会塔缩成一根 `-`。
    pub fn vditor_dom_to_md(&self, dom: &str) -> String {
        let stripped = dom.replace(vditor::ZWSP, "");
        let markdown = vditor_dom::vditor_dom_to_md(&stripped, &self.render_options);
        markdown.replace(vditor::ZWSP, "")
    }
    /// 只做 Vditor DOM → AST，不渲染。调试用。
    pub fn vditor_dom_to_ast(&self, dom: &str) -> serde_json::Value {
        vditor_dom::vditor_dom_to_ast(dom, &self.render_options)
    }

    /// 走内部那个不删零宽空格的 `vditorDOM2Md`。调试用。
    ///
    /// Lute 没有这个公开 API；它只在 `SpinVditorDOM` 内部被调用。拿出来是为了
    /// 能分别看「DOM→Md」和「Md→DOM」两半各自把零宽空格怎么了。
    pub fn vditor_dom_to_md_debug(&self, dom: &str) -> String {
        vditor_dom::vditor_dom_to_md(dom, &self.render_options)
    }

    /// 走内部的 IR 转换（不删零宽空格）。调试用。
    pub fn vditor_ir_dom_to_md_debug(&self, dom: &str) -> String {
        vditor_ir_dom::vditor_ir_dom_to_md(dom, &self.render_options)
    }

    /// IR DOM → AST，不渲染。调试用。
    pub fn vditor_ir_dom_to_ast(&self, dom: &str) -> serde_json::Value {
        vditor_ir_dom::vditor_ir_dom_to_ast(dom, &self.render_options)
    }

    /// 对应 `SpinVditorDOM`：所见即所得模式下编辑时的自旋。
    ///
    /// 做法就是 Go 那三步：前端插入符换成一内部插入符 → 转成 markdown →
    /// 再渲染回 Vditor DOM，最后把内部插入符换回前端的形式。
    pub fn spin_vditor_dom(&self, dom: &str) -> String {
        let text = dom.replace(vditor::FRONT_END_CARET, &vditor::CARET.to_string());
        // 注意用的是**内部**那个 vditorDOM2Md：Go 的 SpinVditorDOM 直接调
        // `lute.vditorDOM2Md`，不经过公开的 `VditorDOM2Md`，所以**不删零宽空格**。
        // 用公开版会把 DOM 里撑空元素的 ZWSP 吃掉，输出就短一截。
        let markdown = vditor_dom::vditor_dom_to_md(&text, &self.render_options);
        let output = self.md2vditor_dom(&markdown);
        output.replace(vditor::CARET, vditor::FRONT_END_CARET)
    }

    /// 对应 `SpinVditorIRDOM`。
    ///
    /// **注意：这里还没对**。Go 用的是 `vditorIRDOM2Md`（它走 `genASTByVditorIRDOM`），
    /// 我们暂时拿所见即所得的 `vditor_dom_to_md` 顶上，于是 IR DOM 里那些
    /// `vditor-ir__marker` 标记 span 会被重复算进去：`**莠**` 会变成 `****莠****`。
    /// 要么把 `genASTByVditorIRDOM` 实现出来，要么这个方法就不能用。
    pub fn spin_vditor_ir_dom(&self, dom: &str) -> String {
        let text = dom.replace(vditor::FRONT_END_CARET, &vditor::CARET.to_string());
        // 同 SpinVditorDOM：走内部那个不删 ZWSP 的转换（`vditor_ir.go:85-140`）。
        let markdown = vditor_ir_dom::vditor_ir_dom_to_md(&text, &self.render_options);
        let output = self.md2vditor_ir_dom(&markdown);
        output.replace(vditor::CARET, vditor::FRONT_END_CARET)
    }

    /// 对应 `VditorIRDOM2HTML`：Vditor 即时渲染 DOM → 标准 HTML（Vditor.getHTML()）。
    ///
    /// 注意它走的是**内部** `vditorIRDOM2Md`（`vditor_ir.go:59-63`），不删零宽空格；
    /// 用公开版会把 ZWSP 吃掉，输出就对不上了。
    pub fn vditor_ir_dom_to_html(&self, dom: &str) -> String {
        let markdown = self.vditor_ir_dom_to_md_debug(dom);
        self.md2html(&markdown)
    }

    /// 对应 `VditorIRDOM2Md`：Vditor 即时渲染 DOM → markdown。
    ///
    /// 公开入口和 `VditorDOM2Md` 一样，进内部实现前后各删一次零宽空格
    /// （`vditor_ir.go:78-83`）。
    pub fn vditor_ir_dom_to_md(&self, dom: &str) -> String {
        let stripped = dom.replace(vditor::ZWSP, "");
        let markdown = vditor_ir_dom::vditor_ir_dom_to_md(&stripped, &self.render_options);
        markdown.replace(vditor::ZWSP, "")
    }

    /// 对应 `SpinVditorSVDOM`：注意它吃的是 **markdown**，不是 DOM。
    ///
    /// 和另外两个 Spin 不一样，它**没有入口替换**（`vditor_sv.go:22-35`）：
    /// 直接把 markdown 拿去渲染，只在出口把 `‸` 换回 `<wbr>`。
    /// 入口多换一次会把正文里本来就有的 `<wbr>` 文本当成插入符。
    pub fn spin_vditor_sv_dom(&self, markdown: &str) -> String {
        // 对应 Go 里那个「只有插入符」的特殊情况
        if markdown.trim() == vditor::CARET.to_string() {
            return "<span data-type=\"text\"><wbr></span><span data-type=\"newline\"><br /><span style=\"display: none\">\n</span></span>".to_string();
        }
        let output = self.md2vditor_sv_dom(markdown);
        output.replace(vditor::CARET, vditor::FRONT_END_CARET)
    }

    /// 对应 `VditorDOM2HTML`：Vditor DOM → 标准 HTML（Vditor.getHTML()）。
    ///
    /// 同样走**内部** `vditorDOM2Md`（`vditor_wysiwyg.go:63-68`），不删零宽空格。
    pub fn vditor_dom_to_html(&self, dom: &str) -> String {
        let markdown = self.vditor_dom_to_md_debug(dom);
        self.md2html(&markdown)
    }
    /// 对应 `Md2BlockDOM`：markdown → 思源的块级 DOM。
    ///
    /// Go 那边会把 ParseOptions.KeepEscaped 临时打开（protyle.go:190-194），
    /// 解析完再跑两步树变换，然后交给 ProtyleRenderer。
    pub fn md2block_dom(&self, markdown: &str) -> String {
        let mut source = markdown.to_string();
        if !source.ends_with('\n') {
            source.push('\n');
        }
        let mut options = self.parse_options.clone();
        options.keep_escaped = true;
        let mut tree = md::parse_with(&source, &options);
        // 对应 protyle.go:198-199 那两步树变换
        transform::text_marks_to_inlines(&mut tree, &options);
        transform::nested_inlines_to_flatted_spans(&mut tree);
        protyle::ProtyleRenderer::new(&self.render_options).render(&tree)
    }

    /// 对应 `BlockDOM2Md`：思源的块级 DOM → kramdown Markdown。
    ///
    /// 注意它和 BlockDOM2HTML 走的不是同一个内部函数：这个公开入口会开 KeepEscaped
    /// 并在最后删掉零宽空格，而 BlockDOM2HTML 用的是不带这两步的内部版。
    pub fn block_dom_to_md(&self, dom: &str) -> String {
        block_dom::block_dom_to_md(dom, &self.parse_options, &self.render_options)
    }

    /// 对应 `BlockDOM2HTML`：走的是内部那个 blockDOM2Md，不删零宽空格。
    pub fn block_dom_to_html(&self, dom: &str) -> String {
        let markdown =
            block_dom::block_dom_to_md_inner(dom, &self.parse_options, &self.render_options);
        self.md2html(&markdown)
    }

    /// 只做 BlockDOM → AST，不渲染。调试用。
    pub fn block_dom_to_ast(&self, dom: &str) -> serde_json::Value {
        block_dom::block_dom_to_tree(dom, &self.parse_options)
    }

    /// 对应 `RenderJSON`：markdown → Lute 风格的 JSON AST。
    pub fn render_json(&self, markdown: &str) -> String {
        let mut source = markdown.to_string();
        if !source.ends_with('\n') {
            source.push('\n');
        }
        md::parse_to_json_with(&source, &self.parse_options)
    }

    // ---------- 解析选项 ----------

    /// 对应 `SetGFMTable`。
    pub fn set_gfm_table(&mut self, value: bool) {
        self.parse_options.gfm_table = value;
    }
    /// 对应 `SetGFMTaskListItem`。
    pub fn set_gfm_task_list_item(&mut self, value: bool) {
        self.parse_options.gfm_task_list_item = value;
    }
    /// 对应 `SetArbitraryTaskListItemMarker`。
    pub fn set_arbitrary_task_list_item_marker(&mut self, value: bool) {
        self.parse_options.arbitrary_task_list_item_marker = value;
    }
    /// 对应 `SetGFMStrikethrough`。
    pub fn set_gfm_strikethrough(&mut self, value: bool) {
        self.parse_options.gfm_strikethrough = value;
    }
    /// 对应 `SetGFMStrikethrough1`。
    pub fn set_gfm_strikethrough1(&mut self, value: bool) {
        self.parse_options.gfm_strikethrough1 = value;
    }
    /// 对应 `SetFullWidthStrikethrough`。
    pub fn set_full_width_strikethrough(&mut self, value: bool) {
        self.parse_options.full_width_strikethrough = value;
    }
    /// 对应 `SetGFMAutoLink`。
    pub fn set_gfm_auto_link(&mut self, value: bool) {
        self.parse_options.gfm_auto_link = value;
    }
    /// 对应 `SetFootnotes`。
    pub fn set_footnotes(&mut self, value: bool) {
        self.parse_options.footnotes = value;
    }
    /// 对应 `SetToC`。
    pub fn set_toc(&mut self, value: bool) {
        self.parse_options.toc = value;
        self.render_options.toc = value;
    }
    /// 对应 `SetHeadingID`。
    pub fn set_heading_id(&mut self, value: bool) {
        self.parse_options.heading_id = value;
        self.render_options.heading_id = value;
    }
    /// 对应 `SetEmoji`。
    pub fn set_emoji(&mut self, value: bool) {
        self.parse_options.emoji = value;
    }
    /// 对应 `SetEmojiSite`。
    pub fn set_emoji_site(&mut self, value: &str) {
        self.parse_options.emoji_site = value.to_string();
    }
    /// 对应 `SetVditorWYSIWYG`。
    pub fn set_vditor_wysiwyg(&mut self, value: bool) {
        self.parse_options.vditor_wysiwyg = value;
        self.render_options.vditor_wysiwyg = value;
    }
    /// 对应 `SetVditorIR`。
    pub fn set_vditor_ir(&mut self, value: bool) {
        self.parse_options.vditor_ir = value;
        self.render_options.vditor_ir = value;
    }
    /// 对应 `SetVditorSV`。
    pub fn set_vditor_sv(&mut self, value: bool) {
        self.parse_options.vditor_sv = value;
        self.render_options.vditor_sv = value;
    }
    /// 对应 `SetProtyleWYSIWYG`。
    pub fn set_protyle_wysiwyg(&mut self, value: bool) {
        self.parse_options.protyle_wysiwyg = value;
        self.render_options.protyle_wysiwyg = value;
    }
    /// 对应 `SetInlineMath`。
    pub fn set_inline_math(&mut self, value: bool) {
        self.parse_options.inline_math = value;
    }
    /// 对应 `SetInlineMathAllowDigitAfterOpenMarker`。
    pub fn set_inline_math_allow_digit_after_open_marker(&mut self, value: bool) {
        self.parse_options.inline_math_allow_digit_after_open_marker = value;
    }
    /// 对应 `SetSetext`。
    pub fn set_setext(&mut self, value: bool) {
        self.parse_options.setext = value;
    }
    /// 对应 `SetYamlFrontMatter`。
    pub fn set_yaml_front_matter(&mut self, value: bool) {
        self.parse_options.yaml_front_matter = value;
    }
    /// 对应 `SetBlockRef`。
    pub fn set_block_ref(&mut self, value: bool) {
        self.parse_options.block_ref = value;
    }
    /// 对应 `SetFileAnnotationRef`。
    pub fn set_file_annotation_ref(&mut self, value: bool) {
        self.parse_options.file_annotation_ref = value;
    }
    /// 对应 `SetMark`。
    pub fn set_mark(&mut self, value: bool) {
        self.parse_options.mark = value;
    }
    /// 对应 `SetKramdownIAL`（Lute 里它同时开块级和行级）。
    pub fn set_kramdown_ial(&mut self, value: bool) {
        self.parse_options.kramdown_block_ial = value;
        self.parse_options.kramdown_span_ial = value;
        self.render_options.kramdown_block_ial = value;
        self.render_options.kramdown_span_ial = value;
    }
    /// 对应 `SetKramdownBlockIAL`。
    pub fn set_kramdown_block_ial(&mut self, value: bool) {
        self.parse_options.kramdown_block_ial = value;
        self.render_options.kramdown_block_ial = value;
    }
    /// 对应 `SetKramdownSpanIAL`。
    pub fn set_kramdown_span_ial(&mut self, value: bool) {
        self.parse_options.kramdown_span_ial = value;
        self.render_options.kramdown_span_ial = value;
    }
    /// 对应 `SetKramdownIALIDRenderName`。
    pub fn set_kramdown_ial_id_render_name(&mut self, value: &str) {
        self.render_options.kramdown_ial_id_render_name = value.to_string();
    }
    /// 对应 `SetTag`。
    pub fn set_tag(&mut self, value: bool) {
        self.parse_options.tag = value;
    }
    /// 对应 `SetImgPathAllowSpace`。
    pub fn set_img_path_allow_space(&mut self, value: bool) {
        self.parse_options.img_path_allow_space = value;
    }
    /// 对应 `SetSuperBlock`。
    pub fn set_super_block(&mut self, value: bool) {
        self.parse_options.super_block = value;
        self.render_options.super_block = value;
    }
    /// 对应 `SetCustomBlock`。
    pub fn set_custom_block(&mut self, value: bool) {
        self.parse_options.custom_block = value;
    }
    /// 对应 `SetSup`。
    pub fn set_sup(&mut self, value: bool) {
        self.parse_options.sup = value;
    }
    /// 对应 `SetSub`。
    pub fn set_sub(&mut self, value: bool) {
        self.parse_options.sub = value;
    }
    /// 对应 `SetInlineAsterisk`。
    pub fn set_inline_asterisk(&mut self, value: bool) {
        self.parse_options.inline_asterisk = value;
    }
    /// 对应 `SetInlineUnderscore`。
    pub fn set_inline_underscore(&mut self, value: bool) {
        self.parse_options.inline_underscore = value;
    }
    /// 对应 `SetGitConflict`。
    pub fn set_git_conflict(&mut self, value: bool) {
        self.parse_options.git_conflict = value;
    }
    /// 对应 `SetLinkRef`。
    pub fn set_link_ref(&mut self, value: bool) {
        self.parse_options.link_ref = value;
    }
    /// 对应 `SetIndentCodeBlock`。
    pub fn set_indent_code_block(&mut self, value: bool) {
        self.parse_options.indent_code_block = value;
    }
    /// 对应 `SetParagraphBeginningSpace`。
    pub fn set_paragraph_beginning_space(&mut self, value: bool) {
        self.parse_options.paragraph_beginning_space = value;
    }
    /// 对应 `SetDataImage`。
    pub fn set_data_image(&mut self, value: bool) {
        self.parse_options.data_image = value;
    }
    /// 对应 `SetTextMark`。
    pub fn set_text_mark(&mut self, value: bool) {
        self.parse_options.text_mark = value;
    }
    /// 对应 `SetSpin`。
    pub fn set_spin(&mut self, value: bool) {
        self.parse_options.spin = value;
    }
    /// 对应 `SetCallout`。
    pub fn set_callout(&mut self, value: bool) {
        self.parse_options.callout = value;
    }
    /// 对应 `SetTabs`。
    pub fn set_tabs(&mut self, value: bool) {
        self.parse_options.tabs = value;
    }
    /// 对应 `SetEnsureListItemParagraph`。
    pub fn set_ensure_list_item_paragraph(&mut self, value: bool) {
        self.parse_options.ensure_list_item_paragraph = value;
    }
    /// 对应 `SetHTMLTag2TextMark`。
    pub fn set_html_tag2_text_mark(&mut self, value: bool) {
        self.parse_options.html_tag2_text_mark = value;
    }

    // ---------- 渲染选项 ----------

    /// 对应 `SetAutoSpace`。
    pub fn set_auto_space(&mut self, value: bool) {
        self.render_options.auto_space = value;
    }
    /// 对应 `SetFixTermTypo`。
    pub fn set_fix_term_typo(&mut self, value: bool) {
        self.render_options.fix_term_typo = value;
    }
    /// 对应 `SetSanitize`。
    pub fn set_sanitize(&mut self, value: bool) {
        self.render_options.sanitize = value;
    }
    /// 对应 `SetHeadingAnchor`。
    pub fn set_heading_anchor(&mut self, value: bool) {
        self.render_options.heading_anchor = value;
    }
    /// 对应 `SetChineseParagraphBeginningSpace`。
    pub fn set_chinese_paragraph_beginning_space(&mut self, value: bool) {
        self.render_options.chinese_paragraph_beginning_space = value;
    }
    /// 对应 `SetRenderListStyle`。
    pub fn set_render_list_style(&mut self, value: bool) {
        self.render_options.render_list_style = value;
    }
    /// 对应 `SetLinkBase`。
    pub fn set_link_base(&mut self, value: &str) {
        self.render_options.link_base = value.to_string();
    }
    /// 对应 `SetLinkPrefix`。
    pub fn set_link_prefix(&mut self, value: &str) {
        self.render_options.link_prefix = value.to_string();
    }
    /// 对应 `SetImageLazyLoading`。
    pub fn set_image_lazy_loading(&mut self, value: &str) {
        self.render_options.image_lazy_loading = value.to_string();
    }
    /// 对应 `SetVditorCodeBlockPreview`。
    pub fn set_vditor_code_block_preview(&mut self, value: bool) {
        self.render_options.vditor_code_block_preview = value;
    }
    /// 对应 `SetVditorMathBlockPreview`。
    pub fn set_vditor_math_block_preview(&mut self, value: bool) {
        self.render_options.vditor_math_block_preview = value;
    }
    /// 对应 `SetVditorHTMLBlockPreview`。
    pub fn set_vditor_html_block_preview(&mut self, value: bool) {
        self.render_options.vditor_html_block_preview = value;
    }
    /// 对应 `SetGFMTaskListItemClass`。
    pub fn set_gfm_task_list_item_class(&mut self, value: &str) {
        self.render_options.gfm_task_list_item_class = value.to_string();
    }
    /// 对应 `SetDataTask`。
    pub fn set_data_task(&mut self, value: bool) {
        self.render_options.data_task = value;
    }
    /// 对应 `SetSoftBreak2HardBreak`。
    pub fn set_soft_break2_hard_break(&mut self, value: bool) {
        self.render_options.soft_break2_hard_break = value;
    }
    /// 对应 `SetUnorderedListMarker`。
    pub fn set_unordered_list_marker(&mut self, value: &str) {
        self.render_options.unordered_list_marker = value.to_string();
    }
    /// 对应 `SetImgTag`。
    pub fn set_img_tag(&mut self, value: bool) {
        self.render_options.img_tag = value;
    }
    /// 对应 `SetPreventEncodeLinkSpace`。
    pub fn set_prevent_encode_link_space(&mut self, value: bool) {
        self.render_options.prevent_encode_link_space = value;
    }
    /// 对应 `SetExportNormalizeTaskListMarker`。
    pub fn set_export_normalize_task_list_marker(&mut self, value: bool) {
        self.render_options.export_normalize_task_list_marker = value;
    }
    /// 对应 `SetSpellcheck`。
    pub fn set_spellcheck(&mut self, value: bool) {
        self.render_options.spellcheck = value;
    }
}
