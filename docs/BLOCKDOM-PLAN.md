# BlockDOM 全套实现计划

> 写在前面：这个文件是给下一个工作阶段直接照着做的，里面所有行号都对着
> `C:\Users\al765\go\pkg\mod\github.com\88250\lute@v1.7.9-0.20260926021905-c8cee1b0c658`。

## 现状

- rebec 里 **零实现**（`grep -r block_dom src` 只有注释）。
- 基准 `tools/jsprobe/go-default-2197.json` 里三列都有真实数据：
  `blockDOM`（2194 条非空）、`blockDOM2md`、`blockDOM2html`。也就是说**可以直接量**。
- 思源（Protyle）用的是这一套，不是 Vditor 那一套。

## 依赖关系（先做哪条）

```
Md2BlockDOM      = Parse(markdown) -> ProtyleRenderer.render      (render/protyle_renderer.go)
blockDOM2Md      = BlockDOM2Tree(html) -> FormatRenderer(protyle 选项)
BlockDOM2HTML    = blockDOM2Md -> Md2HTML          ← 白送
BlockDOM2RichHTML= BlockDOM2Tree -> HtmlRenderer(标准标签)
```

**建议顺序：先 `blockDOM2Md`**。它复用已经写好的 `Dom` 解析器和 `FormatRenderer`，
只差一个新的 AST 生成函数，一次能打通 `blockDOM2md` + `blockDOM2html` 两列。
`Md2BlockDOM` 要新写一整个 Protyle 渲染器（73KB），留到第二步。

## blockDOM2Md 的入口（protyle.go）

- `blockDOM2Md`：`protyle.go:1021-1025`
- `blockDOMTree2Md`：`protyle.go:1027-1045`
  关键在这几个渲染选项：`AutoSpace=false`、`FixTermTypo=false`、`KramdownBlockIAL=true`、
  `KramdownSpanIAL=true`、`KeepParagraphBeginningSpace=true`、`ProtyleWYSIWYG=true`、
  `SuperBlock=true`、`ExportNormalizeTaskListMarker=false`。
  **`KramdownBlockIAL` / `KramdownSpanIAL` / `KeepParagraphBeginningSpace` / `SuperBlock`
  这四个 rebec 的 RenderOptions 里目前可能没有，要先补齐。**
- `wrapTabItemFragments(tree)`：在渲染前调整 tree。

## BlockDOM2Tree 里那串预处理（按调用顺序）

从 `BlockDOM2Tree` 里依次调用（都在 protyle.go）：

- `normalizeProtyleInlineCodeCaret`：`1047-1058`（行级末尾的反引号移到元素外）
- `normalizeProtyleInlineCaretPlaceholders`：`1060-1068`
- `isProtyleInlineCaretContainer`：`1070-1084`（code/kbd，或 data-type 含 code/kbd/tag 的 span）
- `trimProtyleInlineCaretPlaceholder`：`1086-1097`（摘掉 ZWSP / FEFF / WordJoiner 前缀）
- `removeBlockDOMZwsp`：`1099-1108`（渲染前清 ZWSP）
- `normalizeSpinCaretNewline`：`1110-1147` + `spinStartsTabsFence` `1149-1170` +
  `spinHasContentAfter` `1172-1182` + `spinHasContent` `1184-1188`（只在 Spin 那条路用）

## 主体：genASTByBlockDOM

- 起点 `protyle.go:1190`，终点 `protyle.go:1643`（下一个函数 `genASTContenteditable` 在 1644）。
  **约 450 行**，比 IR 那次（650 行）还短一点。
- 之后紧跟 `genASTContenteditable`（`1644-2505`，约 860 行）——那是可编辑区域的另一套，
  先不管，`blockDOM2Md` 用不到。
- 结构和 `genASTByVditorIRDOM` 很像：先 `class := DomAttrValue(n, "class")`，再按 class/标签分派。

## 做法（照搬 IR 那次的成功经验）

1. 新建 `src/lute/block_dom.rs`，复用 `dom.rs` 的 `Dom`、`vditor_dom::AstBuilder`、`fixup_ast`。
2. 先只做「普通段落 / 标题 / 列表 / 引用 / 代码块」这几类，跑一次全量拿到**起点数字**。
3. 每次只补一类，改完 `cargo build --release` + `--examples`，重跑：
   ```
   $cases = 'D:\dev\dsh-session-sy\.tmp-import\lute-cases.json'
   .\target\release\examples\block_cases.exe $cases > tools\jsprobe\rebec-block-2197.json
   node tools\jsprobe\compare_col.cjs tools\jsprobe\go-default-2197.json tools\jsprobe\rebec-block-2197.json blockDOM2md blockDOM2md 0
   ```
   （`block_cases.exe` 还没写，照着 `spin_cases.rs` 复制一份改字段名即可。）
4. 每条结论必须有数字；改完不涨就回退并记录，不要留着。

## 已经验证过的两条通用规律（能省时间）

1. **内部 AST 里凡是 `[]byte` 的字段，JSON 表示都是 base64**（`Marker`、`CodeBlockInfo`、
   `ListData.Marker`…），写原始字符串渲染器会认不出来。
2. **`Data` 不一定是渲染器读的那个键**。代码块 info 读的是 `CodeBlockInfo`，不读 `Data`。
   接一个新节点类型前，先去 `src/lute/format.rs` 找到对应分支看它读哪个键。
