//! 三个渲染器各自注册了哪些节点类型。
//!
//! 本文件由 tools/jsprobe/gen_registered.cjs 从 Go 源码机械生成，不要手改。
//!
//! 为什么需要它：Lute 对**没有**登记渲染函数的节点会输出
//! `not found render function for node [type=…, Tokens=…]`，
//! 所以“某个类型到底算不算已注册”直接决定输出对不对。

pub const HTML: &[&str] = &[
    "NodeDocument", "NodeParagraph", "NodeText", "NodeCodeSpan",
    "NodeCodeSpanOpenMarker", "NodeCodeSpanContent", "NodeCodeSpanCloseMarker", "NodeCodeBlock",
    "NodeCodeBlockFenceOpenMarker", "NodeCodeBlockFenceInfoMarker", "NodeCodeBlockCode", "NodeCodeBlockFenceCloseMarker",
    "NodeMathBlock", "NodeMathBlockOpenMarker", "NodeMathBlockContent", "NodeMathBlockCloseMarker",
    "NodeInlineMath", "NodeInlineMathOpenMarker", "NodeInlineMathContent", "NodeInlineMathCloseMarker",
    "NodeEmphasis", "NodeEmA6kOpenMarker", "NodeEmA6kCloseMarker", "NodeEmU8eOpenMarker",
    "NodeEmU8eCloseMarker", "NodeStrong", "NodeStrongA6kOpenMarker", "NodeStrongA6kCloseMarker",
    "NodeStrongU8eOpenMarker", "NodeStrongU8eCloseMarker", "NodeBlockquote", "NodeBlockquoteMarker",
    "NodeHeading", "NodeHeadingC8hMarker", "NodeHeadingID", "NodeList",
    "NodeListItem", "NodeMindmap", "NodeMindmapItem", "NodeThematicBreak",
    "NodeHardBreak", "NodeSoftBreak", "NodeHTMLBlock", "NodeInlineHTML",
    "NodeLink", "NodeImage", "NodeBang", "NodeOpenBracket",
    "NodeCloseBracket", "NodeOpenParen", "NodeCloseParen", "NodeLess",
    "NodeGreater", "NodeOpenBrace", "NodeCloseBrace", "NodeLinkText",
    "NodeLinkSpace", "NodeLinkDest", "NodeLinkTitle", "NodeStrikethrough",
    "NodeStrikethrough1OpenMarker", "NodeStrikethrough1CloseMarker", "NodeStrikethrough2OpenMarker", "NodeStrikethrough2CloseMarker",
    "NodeTaskListItemMarker", "NodeTable", "NodeTableHead", "NodeTableRow",
    "NodeTableCell", "NodeEmoji", "NodeEmojiUnicode", "NodeEmojiImg",
    "NodeEmojiAlias", "NodeFootnotesDefBlock", "NodeFootnotesDef", "NodeFootnotesRef",
    "NodeToC", "NodeBackslash", "NodeBackslashContent", "NodeHTMLEntity",
    "NodeYamlFrontMatter", "NodeYamlFrontMatterOpenMarker", "NodeYamlFrontMatterContent", "NodeYamlFrontMatterCloseMarker",
    "NodeBlockRef", "NodeBlockRefID", "NodeBlockRefSpace", "NodeBlockRefText",
    "NodeBlockRefDynamicText", "NodeFileAnnotationRef", "NodeFileAnnotationRefID", "NodeFileAnnotationRefSpace",
    "NodeFileAnnotationRefText", "NodeMark", "NodeMark1OpenMarker", "NodeMark1CloseMarker",
    "NodeMark2OpenMarker", "NodeMark2CloseMarker", "NodeSup", "NodeSupOpenMarker",
    "NodeSupCloseMarker", "NodeSub", "NodeSubOpenMarker", "NodeSubCloseMarker",
    "NodeKramdownBlockIAL", "NodeKramdownSpanIAL", "NodeBlockQueryEmbed", "NodeBlockQueryEmbedScript",
    "NodeTag", "NodeTagOpenMarker", "NodeTagCloseMarker", "NodeLinkRefDefBlock",
    "NodeLinkRefDef", "NodeSuperBlock", "NodeSuperBlockOpenMarker", "NodeSuperBlockLayoutMarker",
    "NodeSuperBlockCloseMarker", "NodeGitConflict", "NodeGitConflictOpenMarker", "NodeGitConflictContent",
    "NodeGitConflictCloseMarker", "NodeIFrame", "NodeWidget", "NodeVideo",
    "NodeAudio", "NodeKbd", "NodeKbdOpenMarker", "NodeKbdCloseMarker",
    "NodeUnderline", "NodeUnderlineOpenMarker", "NodeUnderlineCloseMarker", "NodeBr",
    "NodeTextMark", "NodeAttributeView", "NodeCustomBlock", "NodeCallout",
    "NodeTabs", "NodeTabItem",
];

pub const WYSIWYG: &[&str] = &[
    "NodeDocument", "NodeParagraph", "NodeText", "NodeCodeSpan",
    "NodeCodeSpanOpenMarker", "NodeCodeSpanContent", "NodeCodeSpanCloseMarker", "NodeCodeBlock",
    "NodeCodeBlockFenceOpenMarker", "NodeCodeBlockFenceInfoMarker", "NodeCodeBlockCode", "NodeCodeBlockFenceCloseMarker",
    "NodeMathBlock", "NodeMathBlockOpenMarker", "NodeMathBlockContent", "NodeMathBlockCloseMarker",
    "NodeInlineMath", "NodeInlineMathOpenMarker", "NodeInlineMathContent", "NodeInlineMathCloseMarker",
    "NodeEmphasis", "NodeEmA6kOpenMarker", "NodeEmA6kCloseMarker", "NodeEmU8eOpenMarker",
    "NodeEmU8eCloseMarker", "NodeStrong", "NodeStrongA6kOpenMarker", "NodeStrongA6kCloseMarker",
    "NodeStrongU8eOpenMarker", "NodeStrongU8eCloseMarker", "NodeBlockquote", "NodeBlockquoteMarker",
    "NodeCallout", "NodeTabs", "NodeTabItem", "NodeHeading",
    "NodeHeadingC8hMarker", "NodeHeadingID", "NodeList", "NodeListItem",
    "NodeMindmap", "NodeMindmapItem", "NodeThematicBreak", "NodeHardBreak",
    "NodeSoftBreak", "NodeHTMLBlock", "NodeInlineHTML", "NodeLink",
    "NodeImage", "NodeBang", "NodeOpenBracket", "NodeCloseBracket",
    "NodeOpenParen", "NodeCloseParen", "NodeOpenBrace", "NodeCloseBrace",
    "NodeLinkText", "NodeLinkSpace", "NodeLinkDest", "NodeLinkTitle",
    "NodeStrikethrough", "NodeStrikethrough1OpenMarker", "NodeStrikethrough1CloseMarker", "NodeStrikethrough2OpenMarker",
    "NodeStrikethrough2CloseMarker", "NodeTaskListItemMarker", "NodeTable", "NodeTableHead",
    "NodeTableRow", "NodeTableCell", "NodeEmoji", "NodeEmojiUnicode",
    "NodeEmojiImg", "NodeEmojiAlias", "NodeFootnotesDefBlock", "NodeFootnotesDef",
    "NodeFootnotesRef", "NodeToC", "NodeBackslash", "NodeBackslashContent",
    "NodeHTMLEntity", "NodeYamlFrontMatter", "NodeYamlFrontMatterOpenMarker", "NodeYamlFrontMatterContent",
    "NodeYamlFrontMatterCloseMarker", "NodeMark", "NodeMark1OpenMarker", "NodeMark1CloseMarker",
    "NodeMark2OpenMarker", "NodeMark2CloseMarker", "NodeSup", "NodeSupOpenMarker",
    "NodeSupCloseMarker", "NodeSub", "NodeSubOpenMarker", "NodeSubCloseMarker",
    "NodeKramdownBlockIAL", "NodeLinkRefDefBlock", "NodeLinkRefDef",
];

pub const IR: &[&str] = &[
    "NodeDocument", "NodeParagraph", "NodeText", "NodeCodeSpan",
    "NodeCodeSpanOpenMarker", "NodeCodeSpanContent", "NodeCodeSpanCloseMarker", "NodeCodeBlock",
    "NodeCodeBlockFenceOpenMarker", "NodeCodeBlockFenceInfoMarker", "NodeCodeBlockCode", "NodeCodeBlockFenceCloseMarker",
    "NodeMathBlock", "NodeMathBlockOpenMarker", "NodeMathBlockContent", "NodeMathBlockCloseMarker",
    "NodeInlineMath", "NodeInlineMathOpenMarker", "NodeInlineMathContent", "NodeInlineMathCloseMarker",
    "NodeEmphasis", "NodeEmA6kOpenMarker", "NodeEmA6kCloseMarker", "NodeEmU8eOpenMarker",
    "NodeEmU8eCloseMarker", "NodeStrong", "NodeStrongA6kOpenMarker", "NodeStrongA6kCloseMarker",
    "NodeStrongU8eOpenMarker", "NodeStrongU8eCloseMarker", "NodeBlockquote", "NodeBlockquoteMarker",
    "NodeCallout", "NodeTabs", "NodeTabItem", "NodeHeading",
    "NodeHeadingC8hMarker", "NodeHeadingID", "NodeList", "NodeListItem",
    "NodeMindmap", "NodeMindmapItem", "NodeThematicBreak", "NodeHardBreak",
    "NodeSoftBreak", "NodeHTMLBlock", "NodeInlineHTML", "NodeLink",
    "NodeImage", "NodeBang", "NodeOpenBracket", "NodeCloseBracket",
    "NodeOpenParen", "NodeCloseParen", "NodeOpenBrace", "NodeCloseBrace",
    "NodeLinkText", "NodeLinkSpace", "NodeLinkDest", "NodeLinkTitle",
    "NodeStrikethrough", "NodeStrikethrough1OpenMarker", "NodeStrikethrough1CloseMarker", "NodeStrikethrough2OpenMarker",
    "NodeStrikethrough2CloseMarker", "NodeTaskListItemMarker", "NodeTable", "NodeTableHead",
    "NodeTableRow", "NodeTableCell", "NodeEmoji", "NodeEmojiUnicode",
    "NodeEmojiImg", "NodeEmojiAlias", "NodeFootnotesDefBlock", "NodeFootnotesDef",
    "NodeFootnotesRef", "NodeToC", "NodeBackslash", "NodeBackslashContent",
    "NodeHTMLEntity", "NodeYamlFrontMatter", "NodeYamlFrontMatterOpenMarker", "NodeYamlFrontMatterContent",
    "NodeYamlFrontMatterCloseMarker", "NodeMark", "NodeMark1OpenMarker", "NodeMark1CloseMarker",
    "NodeSup", "NodeSupOpenMarker", "NodeSupCloseMarker", "NodeSub",
    "NodeSubOpenMarker", "NodeSubCloseMarker", "NodeMark2OpenMarker", "NodeMark2CloseMarker",
    "NodeKramdownBlockIAL", "NodeLinkRefDefBlock", "NodeLinkRefDef",
];

pub const SV: &[&str] = &[
    "NodeDocument", "NodeParagraph", "NodeText", "NodeCodeSpan",
    "NodeCodeSpanOpenMarker", "NodeCodeSpanContent", "NodeCodeSpanCloseMarker", "NodeCodeBlock",
    "NodeCodeBlockFenceOpenMarker", "NodeCodeBlockFenceInfoMarker", "NodeCodeBlockCode", "NodeCodeBlockFenceCloseMarker",
    "NodeMathBlock", "NodeMathBlockOpenMarker", "NodeMathBlockContent", "NodeMathBlockCloseMarker",
    "NodeInlineMath", "NodeInlineMathOpenMarker", "NodeInlineMathContent", "NodeInlineMathCloseMarker",
    "NodeEmphasis", "NodeEmA6kOpenMarker", "NodeEmA6kCloseMarker", "NodeEmU8eOpenMarker",
    "NodeEmU8eCloseMarker", "NodeStrong", "NodeStrongA6kOpenMarker", "NodeStrongA6kCloseMarker",
    "NodeStrongU8eOpenMarker", "NodeStrongU8eCloseMarker", "NodeBlockquote", "NodeBlockquoteMarker",
    "NodeCallout", "NodeTabs", "NodeTabItem", "NodeHeading",
    "NodeHeadingC8hMarker", "NodeHeadingID", "NodeList", "NodeListItem",
    "NodeMindmap", "NodeMindmapItem", "NodeThematicBreak", "NodeHardBreak",
    "NodeSoftBreak", "NodeHTMLBlock", "NodeInlineHTML", "NodeLink",
    "NodeImage", "NodeBang", "NodeOpenBracket", "NodeCloseBracket",
    "NodeOpenParen", "NodeCloseParen", "NodeOpenBrace", "NodeCloseBrace",
    "NodeLinkText", "NodeLinkSpace", "NodeLinkDest", "NodeLinkTitle",
    "NodeStrikethrough", "NodeStrikethrough1OpenMarker", "NodeStrikethrough1CloseMarker", "NodeStrikethrough2OpenMarker",
    "NodeStrikethrough2CloseMarker", "NodeTaskListItemMarker", "NodeTable", "NodeTableHead",
    "NodeTableRow", "NodeTableCell", "NodeEmoji", "NodeEmojiUnicode",
    "NodeEmojiImg", "NodeEmojiAlias", "NodeFootnotesDefBlock", "NodeFootnotesDef",
    "NodeFootnotesRef", "NodeToC", "NodeBackslash", "NodeBackslashContent",
    "NodeHTMLEntity", "NodeYamlFrontMatter", "NodeYamlFrontMatterOpenMarker", "NodeYamlFrontMatterContent",
    "NodeYamlFrontMatterCloseMarker", "NodeMark", "NodeMark1OpenMarker", "NodeMark1CloseMarker",
    "NodeMark2OpenMarker", "NodeMark2CloseMarker", "NodeSup", "NodeSupOpenMarker",
    "NodeSupCloseMarker", "NodeSub", "NodeSubOpenMarker", "NodeSubCloseMarker",
    "NodeKramdownBlockIAL", "NodeLinkRefDefBlock", "NodeLinkRefDef",
];

pub const FORMAT: &[&str] = &[
    "NodeDocument", "NodeParagraph", "NodeText", "NodeCodeSpan",
    "NodeCodeSpanOpenMarker", "NodeCodeSpanContent", "NodeCodeSpanCloseMarker", "NodeCodeBlock",
    "NodeCodeBlockFenceOpenMarker", "NodeCodeBlockFenceInfoMarker", "NodeCodeBlockCode", "NodeCodeBlockFenceCloseMarker",
    "NodeMathBlock", "NodeMathBlockOpenMarker", "NodeMathBlockContent", "NodeMathBlockCloseMarker",
    "NodeInlineMath", "NodeInlineMathOpenMarker", "NodeInlineMathContent", "NodeInlineMathCloseMarker",
    "NodeEmphasis", "NodeEmA6kOpenMarker", "NodeEmA6kCloseMarker", "NodeEmU8eOpenMarker",
    "NodeEmU8eCloseMarker", "NodeStrong", "NodeStrongA6kOpenMarker", "NodeStrongA6kCloseMarker",
    "NodeStrongU8eOpenMarker", "NodeStrongU8eCloseMarker", "NodeBlockquote", "NodeBlockquoteMarker",
    "NodeHeading", "NodeHeadingC8hMarker", "NodeHeadingID", "NodeList",
    "NodeListItem", "NodeMindmap", "NodeMindmapItem", "NodeThematicBreak",
    "NodeHardBreak", "NodeSoftBreak", "NodeHTMLBlock", "NodeInlineHTML",
    "NodeLink", "NodeImage", "NodeBang", "NodeOpenBracket",
    "NodeCloseBracket", "NodeOpenParen", "NodeCloseParen", "NodeLess",
    "NodeGreater", "NodeOpenBrace", "NodeCloseBrace", "NodeLinkText",
    "NodeLinkSpace", "NodeLinkDest", "NodeLinkTitle", "NodeStrikethrough",
    "NodeStrikethrough1OpenMarker", "NodeStrikethrough1CloseMarker", "NodeStrikethrough2OpenMarker", "NodeStrikethrough2CloseMarker",
    "NodeTaskListItemMarker", "NodeTable", "NodeTableHead", "NodeTableRow",
    "NodeTableCell", "NodeEmoji", "NodeEmojiUnicode", "NodeEmojiImg",
    "NodeEmojiAlias", "NodeFootnotesDefBlock", "NodeFootnotesDef", "NodeFootnotesRef",
    "NodeToC", "NodeBackslash", "NodeBackslashContent", "NodeHTMLEntity",
    "NodeYamlFrontMatter", "NodeYamlFrontMatterOpenMarker", "NodeYamlFrontMatterContent", "NodeYamlFrontMatterCloseMarker",
    "NodeBlockRef", "NodeBlockRefID", "NodeBlockRefSpace", "NodeBlockRefText",
    "NodeBlockRefDynamicText", "NodeFileAnnotationRef", "NodeFileAnnotationRefID", "NodeFileAnnotationRefSpace",
    "NodeFileAnnotationRefText", "NodeMark", "NodeMark1OpenMarker", "NodeMark1CloseMarker",
    "NodeMark2OpenMarker", "NodeMark2CloseMarker", "NodeSup", "NodeSupOpenMarker",
    "NodeSupCloseMarker", "NodeSub", "NodeSubOpenMarker", "NodeSubCloseMarker",
    "NodeKramdownBlockIAL", "NodeKramdownSpanIAL", "NodeBlockQueryEmbed", "NodeBlockQueryEmbedScript",
    "NodeTag", "NodeTagOpenMarker", "NodeTagCloseMarker", "NodeLinkRefDefBlock",
    "NodeLinkRefDef", "NodeSuperBlock", "NodeSuperBlockOpenMarker", "NodeSuperBlockLayoutMarker",
    "NodeSuperBlockCloseMarker", "NodeGitConflict", "NodeGitConflictOpenMarker", "NodeGitConflictContent",
    "NodeGitConflictCloseMarker", "NodeIFrame", "NodeWidget", "NodeVideo",
    "NodeAudio", "NodeKbd", "NodeKbdOpenMarker", "NodeKbdCloseMarker",
    "NodeUnderline", "NodeUnderlineOpenMarker", "NodeUnderlineCloseMarker", "NodeBr",
    "NodeTextMark", "NodeAttributeView", "NodeCustomBlock", "NodeHTMLTag",
    "NodeHTMLTagOpen", "NodeHTMLTagClose", "NodeCallout", "NodeTabs",
    "NodeTabItem",
];

/// 判断某个节点类型是不是该渲染器登记过的。
pub fn is_registered(list: &[&str], node_type: &str) -> bool {
    list.contains(&node_type)
}

/// 对应 renderDefault：Lute 找不到渲染函数时写出的字面量。
///
/// 它是逐字输出到结果里的，所以内容必须一模一样；
/// 这个字符串也是发现“节点被默默丢掉”的最直接线索。
pub fn not_found(node_type: &str, tokens: &[u8]) -> String {
    format!(
        "not found render function for node [type={}, Tokens={}]",
        node_type,
        String::from_utf8_lossy(tokens)
    )
}
