# BlockDOM 进度（第一轮，已完成）

> 计划见 `BLOCKDOM-PLAN.md`。这份记录落盘时的状态。

## 结果

| 列 | 通过 | 说明 |
|---|---|---|
| blockDOM2md | **2153 / 2154** | 剩 1 条（#1792 脚注定义块） |
| blockDOM2html | **2182 / 2197** | 差异里 13 条是 blockDOM2md 传导的，2 条是代码块 chroma 高亮 |
| 其余七列 spin | 与上一轮一致 | 无退化 |
| format | 2195 / 2196 | 无退化 |
| CommonMark | 652 / 652 | 无退化 |

（`blockDOM2md` 的分母 2154 = 2197 减去 43 条 Lute 自己 panic 的用例。）

## 做了什么

1. **`src/lute/block_dom.rs`（新文件，约 2900 行）**
   - `BlockDOM2Tree` 全套预处理
   - `genASTByBlockDOM`（protyle.go:1190-1643）全部 case
   - `genASTContenteditable`（protyle.go:1644-2505）全部分支
   - `setBlockIAL` / `SetSpanIAL` / `SetTextMarkNode`
   - `MergeSameSpan` / `MergeSameTextMark`（收尾合并相邻节点）

2. **`src/lute/format.rs` 补的渲染**
   - `NodeTextMark`（输出 `<span data-type=...>`）
   - `NodeKramdownBlockIAL` / `NodeKramdownSpanIAL`
   - `NodeUnderline` / `NodeKbd` 的开闭标记
   - `NodeBr`（表格里输出 `<br />`）
   - ProtyleWYSIWYG 对表格的影响（单元格不吃对齐空格、分隔行不带尾随空格）
   - `render()` 在保留段首空格时只裁行首换行

3. **`src/lute/dom.rs`**
   - 空元素输出自闭合（`<hr/>`）
   - 属性值按 Go 的规则转义（`"` → `&#34;`）

4. **工具**
   - `examples/block_cases.exe`：跑 blockDOM2md / blockDOM2html 两列
   - `examples/block_dbg.exe <基准.json> <example> [ast|md]`：看单条中间树
   - `D:/dev/dsh-session-sy/tools/sycheck/godebug`：Go 侧对照，能打印某个节点的 Tokens 和 TokenLen

## 剩下的 1 条（#1792 脚注）

`blockDOM2md` 的差异在脚注定义块：Go 输出的 `<li>` 带一个**新生成**的
`data-node-id`（blockDOM 原文里没有这个 id），rebec 输出的是原始 `<li>`。
也就是说 Go 在这里不是原样输出 HTML，而是走了脚注渲染器（`renderFootnotesDefBlock`）
给每个定义生成 id。要补齐得先看 Go 那一段渲染函数。

`blockDOM2html` 另外 2 条是代码块的 chroma 高亮（和 md2html 那 3 条同源）。

## 踩到的坑（都验证过，别再踩）

1. **Go 的 early return 在 enter 和 exit 两趟都会执行**。
   `renderKramdownBlockIAL` 开头那句「前一个是列表项就返回」，只在 enter 里判断而漏掉
   exit，列表项之间就会多出一个空行。

2. **`without_kramdown_block_ial(block, ancestors)` 的祖先链层级要减一**。
   rebec 用祖先链代替 Go 的 `node.Next`；当传进来的是「当前节点的父级」时，
   祖先链要去掉最后一层，否则 `sibling_after` 找不到自己，判断全反。

3. **atom 表决定未知标签的行为**。Go 靠 `n.DataAtom`：表里有的走 switch，没有的
   （`protyle-html`、SVG 的 `use`）落到 `case 0` 被输出成开标签。rebec 没有 atom，
   用 `is_standard_tag` 名单模拟。`svg` 在表里、`use` 不在，所以 `<svg>` 不输出而
   `<use>` 输出——这是基准里的真实行为，不是我漏了。

4. **表格列宽算的是 `TokenLen`，会把节点的 `Tokens` 一起算**。Go 造节点时是
   「先建 NodeText 再把类型改掉」，所以单元格节点的 `Tokens` 里留着标签名
   （`th` / `tr` / `span` / `code`…）。rebec 必须在这些节点上补 `Data` = 标签名，
   否则列宽少几格。

5. **`lex.BytesShowLength` 里零宽空格算 2 格**（多字节字符都算 2），
   不是 0。之前按 0 算是错的。

6. **`KeepParagraphBeginningSpace` 打开时，`renderDocument` 左边只裁换行**，
   不裁空格——不然 `&nbsp;&nbsp;foo` 开头的两个空格会没。

## 复用而不是重写

这一轮一开始写了几份重复实现，后来都改成复用：

- `escape_html_str` → `lute::html::escape_html_str`
- `escape_attr_val` → `lute::html::escape_attr_val`
- `split_without_backslash_escape` → `md::table`（改成 `pub(crate)`）
- `trim_link_path` → `vditor_ir_dom`（改成 `pub(super)`）

教训：写之前先 grep 一遍有没有现成的。
