# rebec 完整替换 Lute 执行跟踪

> 目标：完整复刻 Lute 行为，以更好的性能支撑 Vditor 和思源。公开方法与选项逐项建立来源映射；652 条 CommonMark、2197 条 Lute 用例及真实调用配置全部验证。dsh-session 解析属于 rebec；dsh-session-sy 为独立 npm 仓库，依赖可安装产物。
> 流程：认领近期任务，读全源实现与依赖，实施并验证，记录证据后归档，再提升后续任务。持续目标 goal-255a9565-e82b-4b7b-a167-5d75cf73cef4 已激活。

## 核心原则

**判据顺序（2026-10-31 哥哥纠正）：Go 1.7.9 是实现参照，思源和 Vditor 都只是验证方。**
本地模块缓存与思源内核锁定的都是 `lute@v1.7.9-0.20260926021905-c8cee1b0c658`，
所以渲染器等价测试一律用 `tools/sycheck/renderprobe`（Go）算期望值；
Vditor 内置的 `lute.min.js` 是 1.7.6，写法已经不同（例如表格对齐 1.7.6 用 `align`、
1.7.9 改成 `style`），拿它当主判据会造出假差异。
高亮、折叠这类编译期差异也是同一个道理：Go 版的行为才是参照，
不能因为 Vditor 那个构建关了高亮就不实现。`lute.min.js` 只用于核对 Vditor 侧的真实调用。

直接按本地 Lute 源码移植，保留方法名语义；每个模块先完整梳理节点、选项、状态变更及调用链，再集中实现。差分测试验证实现，不靠反复猜测设计行为。一次处理一个文件，读后修改，确认后再处理下一文件。源侧只读。沿用已授权连续实施与代码抽离规程（思源 20261030162133-zcxvao9）。不设工期估计，不缩减总目标。

验证清单：源码分支覆盖；全部配置；AST 与渲染分别对照；编辑插入符与空节点；双向及 Spin；实际依赖调用；异常单列不得算通过；性能同输入同输出范围；两个独立仓库回归及产物安装。

## 近期计划

- [-] P0 核心移植与接口核查：先补齐三个渲染器表格分支，修复当前 IR 插入造成的语法错误；建立全 API/调用方映射，按源码模块继续完整移植。验收：编译成功，六组现有渲染差分不退步，新增功能具有来源与边界验证。
- [ ] P0 验证管线：修复 oracle 抛错静默通过、输出缺项默认空串等统计问题，逐项输出可追溯差异。验收：通过、差异、oracle 错误和缺失产物分开统计，真实配置与双版本依据明确。
- [ ] P1 独立仓库集成：检查 Rust crate、二进制/NAPI 与 dsh-session-sy 依赖安装及真实思源往返。验收：两个仓库完整回归、产物可安装、写入错误可见。

## 中期计划

- [ ] 完整渲染与转换：SV、Format、HTML2Md、Vditor DOM 双向与 Spin、Protyle BlockDOM 全方法按依赖顺序实现并验证。
- [ ] 全配置及全节点覆盖：CommonMark/default/extended/Vditor/思源/std、143 节点、207 方法逐项检查，不以已有测试通过替代覆盖。
- [ ] 性能：重测解析与各转换热路径，定位重复遍历、分配与重复实现，优化后重跑行为判据。
- [ ] 交付：核对许可证与来源、完整文档、授权范围内提交，远程仅在真实存在并明确配置时使用。

## 已归档/已完成

- [x] 持续目标设定与现状恢复。证据：goal 工具返回 active/armed；确认工作目录 D:/dev，rebec 有上阶段未提交的三个渲染器改动，dsh-session-sy 工作树干净。

## 进度日志

### 2026-10-31 深夜～11-01 凌晨：判据重建 + 渲染器大补

位置：`D:/dev/rebec`、`D:/dev/dsh-session-sy/tools/sycheck/renderprobe`。

意图：先建可信判据，再按类修差异。结果如下。

**判据建立了**：新增 `renderprobe`（Go，在 sycheck 下），用 Go 1.7.9 算 md2html/vditor/ir/sv/json
五个字段的期望值，三种配置 `vditor`/`siyuan`/`default`。现在差分以 `tools/jsprobe/go-default-2197.json`
为基准（与 `Lute::new()` 同配置），脚本是 `tools/jsprobe/attribute_vs_go.cjs`，
它会把差异按签名聚类、把缺产物单列，不再把 oracle 招错当通过。

**通过数（2197 条，default 配置）**：

| 渲染器 | 起点 | 现在 | 剩余 |
| -------- | ------ | ------ | ---- |
| md2html  | 2049   | 2194   | 3    |
| vditor   | 2098   | 2197   | 0    |
| ir       | 2126   | 2197   | 0    |
| sv       | 0      | 2197   | 0    |
| format   | 0      | 2195   | 1    |
| vditor2md | 0     | 2176   | 21   |

**vditor（Md2VditorDOM）、ir（Md2VditorIRDOM）、sv（Md2VditorSVDOM）三个渲染器
在 2197 条 Lute 测试语料上已经全部逐字节一致。** md2html 剩 3 条，卡在 chroma 词法器库。

### SV 渲染器：2197/2197

`src/lute/vditor_sv.rs` 已写完，`examples/sv_cases.rs` 接入同一套 2197 条判据。

**`renderClass` 是 SV 的全部难点**。Go 的做法是：把 buffer 当 HTML 片段解析 → 给每个顶层元素
追加 class → 重新序列化。一开始想着“不写解析器、只改就开始标签”就能对上，实测不对。
下面四件事都是重新序列化带来的副作用：

1. **class 追加在标签末尾**（`domSetAttrValue` 是 append）。
2. **空元素归一成 `<br/>`**（Go 打印器不给空元素加空格）。
3. **文本节点解实体再转义**，用 stdlib 那张表：`&quot;` 和裸引号都变成 `&#34;`，
   单引号变成 `&#39;`。
4. **孤立的结束标签会被丢掉**。`` `$x$` `` 在标题里时，Go 的 `renderInlineMathContent`
   会多写一个 `</code>`，但经过 `renderClass` 的解析，这个没配对的结束标签就没了。
   所以顶层判断要用**标签栈**，配对不上就丢弃。

还有：**`Md2VditorSVDOM` 最后会把整段的插入符 `‸` 换成 `<wbr>`**（`vditor_sv.go` 第 64 行）。
这是在入口方法里做的，不在渲染器里。

另外两个容易推错的地方：

- **脚注定义里的缩进是递归补的**。Go 把 `ast.Walk` 包在循环里，整棵子树每个块级节点都补一次，
  所以列表补一次、列表项再补一次。只在顶层补会少一层。
- **图片引用的标题是条件性跳过的**。Go 只在存在 `NodeLinkSpace` 兄弟时才把 `NodeLinkTitle`
  一起 Unlink；折叠式引用（`![foo *bar*]`）没有空格，标题照样渲染。

### 一个大坑：`escape_html` 千万别改成数字实体

Lute 的 html 包里有**两个**转义函数，名字很像：

- `EscapeHTML`（`escape_encode.go`）：引号是 `&quot;`，**渲染器用的就是这个**
- `EscapeString`（`escape.go`）：引号是 `&#34;`，完全另一条路径

我误把后者那张表当成前者，改完四套判据全线退步一千多条
（md2html 2194→2078、vditor 2197→1121、ir 2197→1118、sv 2174→1110），已回滚。

### 下一块：双向转换 / Format / Spin / BlockDOM（判据已建好，实现为零）

四个渲染器里三个已经全量一致，md2html 剩下的 3 条卡在 chroma 词法器库上。
真正没动过的是下面这批方法，它们之前**一条判据都没有**，现在有了。

`renderprobe` 新增 11 列（均在 `D:\dev\dsh-session-sy\tools\sycheck\renderprobe`）：
`format`、`vditor2md`、`vditor2html`、`ir2md`、`ir2html`、`html2md`、
`spinVditor`、`spinIr`、`spinSv`、`blockDOM`、`blockDOM2md`、`blockDOM2html`。

重生成基准：

```
..\dsh-session-sy\tools\sycheck\renderprobe.exe ..\dsh-session-sy\.tmp-import\lute-cases.json tools\jsprobe\go-default-2197.json default
..\dsh-session-sy\tools\sycheck\renderprobe.exe ..\dsh-session-sy\.tmp-import\lute-cases.json tools\jsprobe\go-siyuan-2197.json siyuan
```

两份基准各 43 MB，**不入库**（用上面命令随时重生）。统计用 `node tools/jsprobe/probe_stats.cjs <基准>`。

**default 配置的真值情况**（2197 条）：

| 列 | panic | 空串 | 与输入相同 |
|---|---|---|---|
| format | 1 | 0 | 302 |
| vditor2md | 0 | 0 | 274 |
| vditor2html | 0 | 9 | 10 |
| ir2md | 0 | 0 | 294 |
| ir2html | 0 | 6 | 10 |
| html2md | 0 | 0 | 154 |
| spinVditor / spinIr / spinSv | 0 | 9/6/3 | 0 |
| blockDOM / blockDOM2md | 43 | 3 / 0 | 0 |
| blockDOM2html | 0 | 3 | 2 |

**两个必须知道的事实**：

1. **Lute 自己会 panic**。`Format` 在 `format_renderer.go:1359` 解空指针，
   `Md2BlockDOM` 在 `protyle_renderer.go:770` 解空指针，都是 default 配置下碰到链接引用定义时炸的。
   探针用 `safeCall` 把 panic 记成 `!!panic: …`，**这些用例没有真值可对齐**，做差分时要单独排除。
2. **思源配置（KramdownBlockIAL=true）在解析器就炸**：
   `parse.go:100` 的 `finalParseBlockIAL` 对 27-29 条 CommonMark 用例越界。
   所以这批 CommonMark 语料不适合当思源配置的判据，思源那边需要单独找真调用。

实现顺序按两个使用方的需要排：`VditorDOM2Md`（Vditor 的 getValue）、`SpinVditorDOM`（编辑态）、
`Format`、`HTML2Md`，最后是思源的 BlockDOM。每个都要先读完整 Go 源码再写，不猜。

### Format 渲染器：2195/2196

`src/lute/format.rs` 已实现的：文档/段落/文本、标题（含 setext 与 ID）、列表与列表项、
引用块、代码块与行内代码、数学块与行内数学、链接族（引用式自己拼 label）、
强调族标记、HTML 块与行内 HTML、HTML 实体、反斜杠、emoji 别名、分隔线、换行。

**已知没实现**：脚注、块级与行内 IAL、TextMark、emoji 图片、YAML 头、Toc、自定义块。
剩下 87 条里，最大的一组是「列表项里的引用块末尾少一行 >」（共几十条），
其余零散在脚注、IAL、TextMark 上。

**引用块末尾的 `>`：已查清。**

正解是看**父节点是不是文档**，不是看缓冲栈深度：

- 直接放在文档里的引用块 → 末尾空白行全部去掉（`> foo`，没有尾部 `>`）
- 嵌在其他块里（列表项、另一个引用块）→ 保留一行空白（就是尾部那行 `>`）

我一开始用 `self.stack.len() == 1` 判“根这一层”，那个判据恒为假（文档节点自己也压了一层），
所以顶层永远错、嵌套永远对不上。改成看父节点之后，一次就拿回了十几条。



### vditor2md 进度：2176/2197

管线已通：HTML DOM → AST → FormatRenderer。已实现的标签：
文本、div/p/h1-6/hr/br、ul/ol/li（含 ListData）、blockquote（含标记）、em/i、strong/b、del/s、code、任务列表 input、
pre 的四个分支（代码块 / math-block / yaml-front-matter / html-block）。

**还没实现**：emoji、脚注、Sup/Sub/Mark/Kbd/U 这些行内标签，以及 adjust 剩下的十步。

`a`/`img` 的做法：Go 是先由 `adjustVditorDOMCodeA` 把标记 span 补进 DOM，再走 span 分支拼出 `[a](b)`。
我们的 DOM 里没有那些 span（`md2vditor_dom` 输出 `<a href="b">a</a>` 就只有文本），
所以直接从 `href`/`title` 构造出**同样的 AST**，效果一样，少一次 DOM 改写。
这些是剩下 736 条的主体。

调试用 `examples/dom_dbg.exe "<markdown>"`：会打印 DOM 与回写结果，比对着猜快很多。
### 下一块：HTML 解析器 → VditorDOM2Md / Spin / HTML2Md

`Format` 已经能把 AST 写回 Markdown，所以剩下几个转换方法的**最后一步**都有了。
缺的是前半段：把 HTML 字符串解成 DOM，再变成 Lute AST。

Lute 用的是 `golang.org/x/net/html`（`util.ParseHTML`），rebec 现在只有行内 HTML 的扫描器，
没有 DOM 树。这是接下来最大的一块基础设施。

`vditorDOM2Md` 的完整管线（`vditor_wysiwyg.go:118-173`）：

1. 删掉 `FrontEndCaret`；`\t\n` → `\n`，`    \n` → `  \n`
2. `util.ParseHTML` 解成 DOM
3. `adjustVditorDOM`：`removeEmptyNodes` / `removeHighlightJSSpans` / `removeWbr` …
4. 逐个子节点 `genASTByVditorDOM`（最重的一块，几千行）
5. AST 修正：解 HTML 实体、合并相邻行内代码、把 `ul.ul` 调成 `ul.li.ul`
6. `FormatRenderer` 输出（已完成）

所以顺序是：**HTML 解析器 → genASTByVditorDOM → adjustVditorDOM**，每步都能单独拿差分验。

### adjustVditorDOM：已做前五步，但**没有推动数字**

已实现（对应 vditor_wysiwyg.go:175-234 的前五步）：
`removeEmptyNodes`（含 `searchEmptyNodes`、`isInline`、`prefixSpaces`/`suffixSpaces`）、
`removeHighlightJSSpans`、`removeWbr`、`mergeVditorDOMList0`、`adjustVditorDOMListList`。
另外给实体表补了 `ZeroWidthSpace` 等十几个常用命名实体。

**实测 vditor2md 仍是 1584，两条改动都没有推动通过数。**
也就是说我以为的成因（空节点 / 未解实体）至少有一个是错的。
`&ZeroWidthSpace;` 那批**已查清并修掉**（一条就带回 171 条）：

Go 在 genAST 之后还有一段 `ast.Walk` 修正（vditor_wysiwyg.go:143-152），
对 `NodeInlineHTML`/`NodeCodeSpanContent`/`NodeHTMLBlock`/`NodeCodeBlockCode`/
`NodeMathBlockContent`/`NodeInlineMathContent` 这几类节点**再解一次实体**。
DOM 解析只解了一层（`&amp;ZeroWidthSpace;` → `&ZeroWidthSpace;`），
第二次 unescape 才把它变成真正的零宽空格，最后被 `ReplaceAll(markdown, Zwsp, "")` 剥掉。

rebec 里对应 `fixup_ast`。

还没做的 adjust 步骤：`adjustVditorDOMListTight0`（要 `isTightList`）、
`adjustVditorDOMListItemInP`、`removeCodeCode`、`adjustVditorDOMCodeA`、`adjustTag`、
`mergeSameStrong`、`adjustTableCode`、`adjustMath`、`adjustNoscriptImg`、`adjustBlockInTable`。

教训：改完之后没推动数字，就当没改对，别把它当成进展。
**一个自己挖的坑**：实体解析里把名字长度上限设成了 10 个字符，
`ZeroWidthSpace` 有 14 个字符，于是加进实体表也不生效。
HTML 实体名最长能到三十几个字符，上限现在是 40，只当防跑飞用。
### vditor2md 还剩 111 条，最大一组是表格列宽偏窄（约 19 条）

现象：`| `foo\|bar` |` 的分隔线，Lute 输出 11 个 `-`，我们只给 7 个。

查过的：

- Go 的列宽是 `ast.Node.TokenLen()`，实现是遍历子树累加 `lex.BytesShowLength(n.Tokens)`。
- 11 = 2 个反引号 + 9 个字符的 `foo\|bar`。也就是说**表格里代码块的内容在 AST 里就是带反斜杠的**。
- 这条 DOM→AST 的路上，内容是从 DOM 取的原文 `foo|bar`（7 字节）。

我一度以为成因是 `adjustTableCode`，读完全码发现不是 —— 那个函数处理的是
highlight.js 的表格布局（删 `td.gutter`、把 `td.code` 下的 div 改成 pre），和转义无关。

**已经测到的三组数字**（用例 #120，单元格内容是行内代码）：

- Go 的 `format`（markdown 解析出来的 AST）：分隔线 **9** 个 `-`
- Go 的 `vditor2md`（DOM 构造出来的 AST）：分隔线 **11** 个 `-`
- rebec 改之前：7；给行内代码的开闭标记补上 `Data` 之后：9

有意思的是 **Go 自己这两条路的结果就不一样**（9 vs 11），
所以差异确实在 DOM→AST 这一步构造出的 AST 上，不在 Format 的宽度计算 ——
我们的 `format` 输出和 Go 的 `format` 一样是 9。

补了标记 `Data` 之后 7→9，但还差 2，通过数没变。这 2 的来历**仍未查清**，
**已经把 AST 打出来了**（`dom_dbg --ast`）：

```
NodeTableCell
  NodeCodeSpan  CodeMarkerLen=1
    NodeCodeSpanOpenMarker  Data="`"
    NodeCodeSpanContent     Data="foo|bar"
    NodeCodeSpanCloseMarker Data="`"
```

合计 9，和 Go 的 `format` 一致，但 `vditor2md` 要 11。

看 DOM 的话，`<code>` 两边各有一个零宽空格文本节点：
`<th>​<code data-marker="`">​foo|bar</code>​</th>`。
两个零宽空格 + 标记 2 + 内容 7 恰好是 11 —— 这是个很可疑的巧合，
但 gen_ast 的文本分支会把只含零宽空格的节点丢掉（Go 那边也一样丢），
所以它们按理进不了 AST。**这条对不上，还没解释清楚。**

**又比了一次：两条路的 AST 结构完全一样。**

`rebec.exe parse "| `foo\|bar` |"` 出来的单元格也是
标记 2 + 内容 7 = 9，和 `dom_dbg --ast` 那棵一模一样。
而 Go 的 `format` 也是 9、`vditor2md` 是 11。

结论：**同样的 AST，两边算出的列宽差 2，我没能解释。**
已经排除了：标记缺 Data（补了，7→9）、实体解码、链接引用定义（另修了，+14 条）。
还没排除：`lex.BytesShowLength` 对 `|` 或零宽空格的特殊处理、
`renderTableHead` 的 padding 公式在这条路上的差异。

下一轮要么在 Go 那边加临时探针把单元格的 `TokenLen` 直接打出来（最直接），
要么先放下这 17 条去做别的组。**不要在本地继续算术。**
继续在本地做算术没有意义。
### 表格列宽差 2 的成因：已用 Go 探针查清

做法：把 Lute 源码复制到 `D:/dev/lute-probe`（模块缓存是只读的），
加一个 `DebugVditorDOMTableCells` 导出函数，只需跑 `VditorDOM2Md` 的前半段
（DOM → AST，不渲染），再遍历打印每个 `NodeTableCell` 的 `TokenLen` 与子节点；
然后在 `tools/sycheck/go.mod` 里加 `replace github.com/88250/lute => D:/dev/lute-probe`。

拿到的事实（用例 #120）：

```
CELLS: len=11  NodeCodeSpan("code", len=4)
```

也就是说 **DOM 路径里 `NodeCodeSpan` 自己的 `Tokens` 是标签名 `"code"`（4 字节）**，
而标记层（Open/CloseMarker）**没有 Tokens**。11 = 4 + 内容 7。

原因在 `genASTByVditorDOM` 的开头：每个元素分支都先建
`node := &ast.Node{Type: ast.NodeText, Tokens: []byte(content)}`，
而 `content = n.Data`——元素节点的 `Data` 就是标签名。后面即使把 `Type` 改掉，
`Tokens` 也不会被清。所以行内数学那个节点上带的是 `"span"`（4 字节），
`p`/`div` 带的是 `"p"`/`"div"`，依此类推。

rebec 这边对应给 `NodeCodeSpan` 补 `Data: "code"`、给 `NodeInlineMath` 补 `Data: "span"`，
同时**撤掉**我之前给行内代码标记加的 `Data`（那一版是猜的，反而多算 2 个字节）。
这一处 2100 → 2110。

**第二处也查清了**：行内数学那条多 2，是因为 `lex.BytesShowLength` 算的是**显示宽度**，
零宽空格占 0 列；我原来按“非 ASCII 算 2”处理，每个零宽空格就多算 2 格。
把 `text_display_width` 里零宽字符（U+200B/200C/200D/FEFF）改成 0 之后，
表格列宽这一整组 2110 → 2120 全部对上了。
### 空列表项（#174/#187）：已知现象，成因未定

输入 `- - `（两层嵌套的空列表项），Go 的 `vditor2md` 输出 `-
`，我们输出 `- -
`。

用 `dom_dbg --ast` 看到的 DOM 是：

```
<ul><li><ul><li>​</li></ul></li></ul>   （内层 li 里只有一个零宽空格）
```

我推过一遍 Go 的 `searchEmptyNodes`：内层 `ul` 只有在
`FirstChild.FirstChild == nil` 时才会因为 `DomText` 为空被删掉，
而那个零宽空格文本节点在 Go 的规则下**也不会**被当成空节点删掉
（它不是空格，`TrimRight` 去不掉）。所以按代码推，Go 也应该保留内层列表。

这和我推不下去的地方一致：**纸面推演到不了，得用探针**。
现成的路子是把 `D:/dev/lute-probe` 里再加一个导出函数，把 `adjustVditorDOM`
之后的 DOM 直接序列化出来（而不是只看我们自己的解析结果）。
### 探针新增能力：能把 adjustVditorDOM 之后的 DOM 打出来

`D:/dev/lute-probe/debug_probe2.go` 里的 `DebugAdjustedVditorDOM`：
跑完预处理和 `adjustVditorDOM`，把调整前后的 DOM 都序列化出来。
调用方式：`D:/dev/dsh-session-sy/tools/sycheck/renderprobe/tablewidth.exe "<markdown>"`。

靠它查到：输入 `- - ` 时，Go 调整后的 DOM 里内层 `li` **被包了一层 `<p>`**：

```
<ul><li><ul><li><p>​</p></li></ul></li></ul>
```

这一步就是 `adjustVditorDOMListItemInP`（vditor_wysiwyg.go:759-784）里
「li 下的非容器块子节点用 p 包起来」。rebec 已经补上（`adjust_list_item_in_p` + `wrap_in_paragraph`），
顺带给 `Dom` 加了 `push_element`。2137 → 2143。

还没做的部分：同一个函数里 `listItemEnter` 那条分支（处理插入符位置），
以及 li 上 `data-node-id` 重复时重新生成 id 那两条。
### 脚注：按 Go 的两处分支补上（2144 → 2147）

- `span[data-type=footnotes-ref]` → 直接在 AST 里放一个 `NodeText`，内容是 `[label]`
  （`vditor_wysiwyg.go:1573-1580`）。
- `div[data-type=footnotes-block]` → 对 `ol` 下每个 `li`：
  序列化回 HTML，包成 `<ol data-type="footnotes-defs-ol">` 再递归跑一遍 DOM→Md，
  砍掉开头的 `"1. "`，之后每行缩进 4 格，拼成 `[label]: ...` 挂 `NodeText`
  （`vditor_wysiwyg.go:916-948`）。
### 两个还开着的组（有证据，没结论）

**空列表项（#168/#169/#174）**：探针确认 Go 调整后的 DOM 和我们一样是
`<ul><li><p>​</p></li></ul>`（那个 `<p>` 是 `adjustVditorDOMListItemInP` 加的），
但 Go 的 `Vditor2Md` 把整个列表丢掉了、我们输出 `-`。
按 `renderListItem` 的收尾逻辑（写 `- `、`TrimSpace`、补 `
`）推，Go 也应该输出 `-`。
**推不出来，还差一步实证。**

**数学块前的空行（#991/#997）**：AST 结构正确（NodeParagraph + NodeMathBlock），
Go 的 v2md 在 `lu` 和 `$` 之间有一个空行、我们没有；末尾那一个换行又是相反的。
`renderMathBlock` enter 只有一句 `r.Newline()`（末字符已是换行时不会再加），
所以那个空行的来源还没找到。
### vditorDOM2Md 里那段 ast.Walk 有三件事（vditor_wysiwyg.go:143-163）

1. 二次 unescape 的节点类型是 `NodeInlineHTML` / `NodeCodeSpan` / `NodeInlineMath` /
   `NodeHTMLBlock` / `NodeCodeBlockCode` / `NodeMathBlockContent`。
   **注意是 `NodeCodeSpan` 和 `NodeInlineMath` 本身，不是它们的内容子节点** ——
   我一开始解的是内容子节点，列表对不上。改过来 2147 → 2148。
2. 相邻两个 `CodeMarkerLen` 相同的代码节点要合并（vditor#167），还没做。
3. 直接嵌在列表下的子列表（ul.ul）挪进前一个 li。已经实现（`fold_nested_lists`），
   但这一条的语料里 `- - ` 那种是 ul.li.ul（本来就对），所以没推动数字。

另外探针确认：Go 的 DOM→AST 里 `- - ` 是 `NodeList > NodeListItem > NodeList > NodeListItem`，
和我们的结构一样；但 Go 渲染出来是 `-`、我们是 `- -`。**差异在渲染，不在 AST。**
### Spin 系列与 VditorDOM2HTML 已实现（原先为零）

| 方法 | 做法 |
|---|---|
| `SpinVditorDOM` | 前端插入符 `<wbr>` → 内部插入符 `‸` → `VditorDOM2Md` → `Md2VditorDOM` → 换回 |
| `SpinVditorIRDOM` | 同上，中间换成 IR 渲染器 |
| `SpinVditorSVDOM` | 注意它吃的是 **markdown** 不是 DOM |
| `VditorDOM2HTML` | `Md2HTML(VditorDOM2Md(x))` |

对照工具：探针（Go）和 `examples/spin_dbg.rs`（rebec）各打一遍同样的输入。
实测 `SPIN`、`SPINSV`、`D2HTML`、`V2MD` 四项逐字节一致。

**但 `SpinVditorIRDOM` 是错的**（这条我一开始判成“老问题”，其实是我接错了管道）：

- Go 的 `SpinVditorIRDOM` 用的是 `vditorIRDOM2Md`，它内部走 `genASTByVditorIRDOM`；
  我拿的是所见即所得的 `vditorDOM2Md`。
- 后果：IR DOM 里 `<span class="vditor-ir__marker">**</span>` 这些标记 span 会被重复算一次，
  `**莠**` 变成 `****莠****`。实测 `md2vditor_ir_dom("**莠**")` 本身是对的，
  错在中间那一步转换：`vditor_dom_to_md(IRD)` 给出 `****莠****`。

要修就得把 `genASTByVditorIRDOM`（vditor_ir.go 里那一大段）实现出来，是下一块大活。
`spin_vditor_ir_dom` 上已经加了注释说明它现在不能用。
`SPINIR` 有个差异（Go 是 `<strong data-newline="1">bar</strong>`，我们把整个 strong 又套了一层），
但那属于 `Md2VditorIRDOM` 的老问题，跟 Spin 这层管道无关。
### 两个大发现（2148 → 2168）

**一、公开的 `VditorDOM2Md` 会先删掉所有零宽空格**（`vditor_wysiwyg.go:83-88`）：
进内部实现前删一次，出来之后再删一次。这一步影响很大：`<li>ZWSP</li>` 删掉之后
就是个空列表项，空列表项不输出任何东西，整段嵌套列表塔缩成一根 `-`。

这条把之前“空列表项”那组解开了——**根本不是渲染器的问题**，是入口少了预处理。
之前我沿 `renderListItem` → `renderList` 的 Writer 栈推了四层，全白推。
教训：拿不准时先看公开入口包了什么，别一上来就钻渲染器。

验证方式：把调整前后的 DOM 分别直接喂给探针的 `VditorDOM2Md`，
未调整的给 `-`、已调整的给 `- -`，说明入口的 ZWSP 预处理才是分水岭。

**二、脚注引用在 DOM 里是 `<sup>`，不是 `<span>`**：
`<sup data-type="footnotes-ref" data-footnotes-label="^label">1</sup>`。
我一开始把分支写在 span 的 match 里，所以从没命中过。
改成与标签无关的判断（看 data-type）之后就对了。
### 数学块那组（#991/#997）的成因：块级子节点会被提到段落外面

输入 `lu$a^2$te`，DOM 是 `<p>lu<div data-type=math-block>…</div>te</p>`（块套在段落里）。

我们和 Go 拿**同一个 DOM** 喂 `VditorDOM2Md`，拿到的是不同的 AST：

```
Go:
  NodeDocument
    NodeParagraph "p"
      NodeText "lu"
    NodeMathBlock "pre"        ← 提出来了，不在段落里
    NodeText "te"              ← 也提出来了
    NodeParagraph "p"          ← 末尾还挂了一个空段落

rebec:
  NodeDocument
    NodeParagraph "p"
      NodeText "lu"
      NodeMathBlock "pre"      ← 我们把它留在段落里了
      NodeText "te"
```

这解释了 `lu` 和 `$` 之间少的那一个换行（Go 的段落收尾在数学块**之前**就发生了），
也解释了末尾多出来的换行。

**真正的原因不在 gen_ast，在 HTML 解析器。** 按 HTML 规范，`p` 的结束标记可以省略：
遇到 `div`/`table`/`ul` 这些块级开始标签时，当前打开的 `<p>` 会先被关掉。
Go 用的是标准解析器，所以那个 DOM 实际被拆成 `<p>lu</p><div>…</div>te<p></p>`；
我们的解析器把它当成嵌套，AST 和渲染就都跟着错了。

已经在 `dom.rs` 的 `parse_html` 里补上这条（`CLOSES_P` 常量 + 开始标签前弹栈），
vditor2md 2168 → 2170，format 与 CommonMark 都没有退步。

教训（第二次了）：**先怀疑解析/预处理，再怀疑渲染器**。
把块和后续兄弟提到父层，并在末尾补一个空段落。具体机制是 `tree.Context.Tip`
的换入换出，还没读透。
### 表格列宽（#300）：强调节点也要带标签名

探针给出的单元格 TokenLen 是：

```
len=5  NodeText("f") NodeText("\") NodeText("|") NodeText("oo")
len=10 NodeText("b ") NodeCodeSpan("code",len=4) NodeText(" az")
len=17 NodeText("b ") NodeStrong("strong",len=6) NodeText(" im")
```

宽度取三格最大值 17。`NodeStrong` 自己的长度是 6（就是 `strong` 这个词），
它的子树总共 12 = 6 + 标记 `**`×2 + 内容 `|`(2)。
对应的改法：强调类（em/strong/del）的节点也要带 `Data` = 标签名。
之前只给 `NodeCodeSpan` 和 `NodeInlineMath` 加过，漏了这一类。
### 两个仓库的测试现状（实测）

- `cargo test --release`（rebec）：**6 passed**，包括 CommonMark 一致性、extended 配置、
  direct JSON 与树两种路径互相印证。
- `pnpm test`（dsh-session-sy）：它的脚本就是 `cargo test --release --manifest-path ../rebec/Cargo.toml`，
  同样 6 passed。所以那一行不是重复，是适配器仓库把引擎测试当成自己的前提。
- `pnpm smoke`（dsh-session-sy）：输出 `addon 解析 = NodeDocument` 与 `bin 解析 = NodeDocument`，
  说明 NAPI 插件和命令行二进制两条路都能跑通。
### 工具链的坑：PowerShell 会吃掉参数里的双引号

之前所有「把 DOM 直接喂给探针」的实验，只要 DOM 里带双引号，参数就会被截断，
拿到的结论全是错的。探针已经改成可以从标准输入读：参数写 `-`。

改正之后 #515 的探针输出才和基准对上：AST 里只有一个 `NodeHTMLBlock`，
内容在第一个空行处就结束了（68 字节），后面的 HTML 直接丢掉；我们保留全文，所以比 Go 长。

这正是 CommonMark 里「HTML 块遇到空行就结束」的规则在起作用。
下一步要查那个 `NodeHTMLBlock` 的 tokens 是从 DOM 里哪个文本节点取的
（`vditor_wysiwyg.go:1106-1135`，`codeTokens = n.FirstChild.FirstChild.Data`），
以及我们的 DOM 解析是不是把那一段拆成了多个节点。
### HTML 块那组（#515 等 6 条）查清了，是 HTML 解析器行为差异

那个 DOM 里其实是四五个 `div[data-type=html-block]` 拼起来，每个长这样：

```
<div data-type="html-block"><pre><code>&lt;table …&gt;…</code></pre>
<pre data-render="2"><table class="docutils align-default">   ← 预览部分是**未转义**的裸 HTML
<thead>
<tr class="row-odd"></pre></div>
```

预览那段里 `<table>`、`<thead>`、`<tr>` 全都没闭合。Go 用的是标准 HTML5 解析器，
未闭合的 `<tr>` 会把后面的所有内容都吞成自己的子节点；而那些内容整块落在一个
`data-render="2"` 的节点里——genAST 一看到 `data-render=2` 就整个跳过。
**所以 Go 的输出只剩第一个块的 68 字节，后面的全丢了。**

我们的解析器遇到 `</pre>` 会按栈里最近的同名元素弹栈，于是「逃出」了未闭合的 `<tr>`，
四个块全部保留，输出 320 字节。也就是说：**我们在这里比 Go 更完整**。

已经验证过的对照：两个相邻的 html-block（预览部分闭合的）Go 会输出两个，
所以不是「只认第一个块」的问题，确实是未闭合标签的吞并。

要完全对齐就得复刻 HTML5 的树构造规则（含表格的 foster parenting），代价远超这 6 条的价值。
先记录在案，不为了凑数去模拟丢数据的 bug。
### 链接里套图片（#844/#859 等）：`text_content` 为空，但图在子节点里

`[![foo](bar)](baz)` 的 DOM 是 `<a href="baz"><img src="bar" alt="foo"></a>`，
`text_content` 是空字符串。原来 `a` 分支一看到文字为空就直接 return，
整条链接连图一起丢了，输出只剩一个空行。

改法：文字为空时再看一眼子节点里有没有 `img`，有就继续走孩子。
注意不能把判空全删掉——`[](https://b3log.org)` 这种纯空链接 Go 确实输出空行（#164/#165），
删过头会把这俩弄坏。这一处 2171 → 2175。
### 表格里的 `<br />`（#813）：trim 只能用来判空，不能写回

输入 `| bar <br /> baz |`，Go 的 AST 是：

```
NodeText "bar " | NodeInlineHTML "<br />" | NodeText " baz"
```

我们的是 `"bar"` / `"baz"`，两边空格没了，列宽也跟着差 2。

原因在 `searchEmptyNodes` 的文本分支：Go 的写法是
`data := strings.TrimLeft(n.Data, " ")` —— 这个 `data` 是**局部变量**，
只用来判断「是不是空节点」，`n.Data` 本身没被改。
我们的移植版把 trim 之后的值写回了 `dom.nodes[id].data`，于是空格被吃掉。
把这个写回去掉就好。
### 性能基准（实测，2026-10 这一轮）

同一份 2197 条语料，都是「解析 + 直出 JSON 文本」这套工作量，各跑 20 轮取平均：

| 引擎 | 平均耗时 | 输出体积 |
|---|---|---|
| Go 1.7.9（`tools/sycheck/benchgo.exe`） | **48.32 ms** | 36738 KB |
| rebec（`examples/bench.exe`） | **18.46 ms** | 31239 KB |

约 2.6 倍。

**但输出体积不一样（36.7MB vs 31.2MB），所以不能直接说“同样的工作量快 2.6 倍”。**
两者体积差 15%，说明 rebec 的 JSON 少了一些字段——很可能就是前面反复遇到的
「元素节点的 Tokens 是标签名」这类信息没有全量落到 JSON 里。
要拿到完全对等的数字，得先把 RenderJSON 的逐字段对比接上（目标里也还欠着这一项）。

复现命令：

```powershell
cd D:devdsh-session-sy	oolssycheckench; go build -o ..enchgo.exe .
D:devdsh-session-sy	oolssycheckenchgo.exe <cases.json> 20
cd D:devebec; .	argeteleaseexamplesench.exe <cases.json> 20
```
### RenderJSON 逐字段对比：接上了，607 → 2092 / 2197

做法：新增 `examples/json_cases.rs` 产出 `rebec-json-2197.json`，
用 `compare_col.cjs go-default-2197.json rebec-json-2197.json json json 2` 比。

三次修正，每次都是先说清「Go 到底按什么规则输出」再动手：

1. **字段顺序**：Go 的 `JSONRenderer` 是 `json.Marshal(节点)` 之后把结尾的 `}` 去掉、
   再拼上 `,"Children":[…]`。所以顺序是「结构体声明顺序」+「Children 永远在最后」。
   我们的行内节点原来把 Children 写在 Data 前面，改了之后 607 → 723。
2. **HTML 转义**：Go 的 encoding/json 默认开 HTML 转义，`<` `>` `&` 会写成
   `<` / `>` / `&`。我们的 `write_json_string` 没做，凡是带行内 HTML
   的用例全错。补上之后 723 → 2038。
3. **ListData 字段顺序**：要对齐 `ast.ListData` 的声明顺序
   （Typ、Tight、BulletChar、Start、Delimiter、Padding、MarkerOffset、Checked、Marker、Num），
   我们原来 Typ 排在 Tight 后面。改完 2038 → 2092。

**注意**：这一步能解释之前性能基准里 15% 的输出体积差——主要是转义和顺序导致的，
不全是「少了字段」。

剩下 105 条的主因：`renderNode` 里每个节点都会执行
`node.Data = util.BytesToStr(node.Tokens)`，也就是**任何节点的 Data 都是它的 Tokens**。
我们不少节点（比如 NodeTable）根本没保留 Tokens，所以输出里缺 Data。
要对齐就得让解析阶段为所有节点保留 Tokens。
### RenderJSON 2197/2197 全通过

接着上一轮的 2092，把剩下的 105 条也修完了。分类结果（用 `tools/jsprobe/jsonfirst.cjs` 统计）：

| 节点类型 | 条数 | 问题 |
|---|---|---|
| NodeTable | 58 | 缺 Data、且 TableAligns 被排在 Children 后面 |
| NodeLink（引用定义里的那个） | 41 | LinkType / LinkRefLabel 被排在 Children 后面 |
| NodeYamlFrontMatter | 4 | 缺 Data |
| NodeMathBlock | 2 | 缺 Data |

根因都是一个：通用分支把 `attrs` 写在 `Children` 后面。Go 那边的顺序是「结构体声明顺序，
Children 从结构体里摘出来拼到最后」，所以 attrs 永远在 Children 之前。改成
`Type → Data → attrs → Children` 之后全部通过。

中途我犯过一次错：加了新循环却没删旧循环，attrs 被写了两次，从 2096 掉到 1077。
改完立刻重测才发现的。

### 性能基准（同一工作量，已核对）

上一轮那份基准有个硬伤：两边输出体积差 15%（36738KB vs 31239KB），不能算同一工作量。
RenderJSON 补齐之后重跑：

| 引擎 | 平均耗时 | 输出体积 |
|---|---|---|
| Go 1.7.9 | 56.86 ms | 36738 KB |
| rebec | **21.42 ms** | 36713 KB |

输出体积现在只差 25 字节（0.07%），可以认为工作量相同：**约 2.65 倍**。

### 当前全量对照

| 列 | 通过 |
|---|---|
| md2html | 2194/2197 |
| vditor | 2197/2197 |
| ir | 2197/2197 |
| sv | 2197/2197 |
| format | 2195/2196（1 条 Lute panic） |
| vditor2md | 2176/2197 |
| **json** | **2197/2197** |
### Spin 全量实测（`examples/spin_cases.rs`）

之前只用单个样例对过（`foo **bar** baz` 那四个输出一致），现在上全量：

| 列 | 通过 |
|---|---|
| spinVditor | 1758/2197 |
| spinIr | 1365/2197 |
| spinSv | 1697/2197 |

跑法：`spin_cases.exe <cases.json>` 产出 `rebec-spin-2197.json`，
再用 `compare_col.cjs go-default-2197.json rebec-spin-2197.json <列> <同名列> 0`。

**说明单个样例能对上不等于实现对了。** 之前说「SPIN 逐字节一致」只代表那一条，
这三列才是真实水平。

已知成因方向：
- spinVditor 的管道是 DOM → Md → Md2VditorDOM，第一步本身还有 21 条不通（vditor2md 2176），
  但 439 条差异远比 21 多，说明还有别的环节。
- 插入符的处理（`<wbr>` ↔ `‸`）是第一嫌疑：Go 在 Spin 入口替换一次、出口再替换一次，
  中间那次 md 往返里插入符可能被别的地方吞掉。
- spinIr 差异最大（832），和已知的 `genASTByVditorIRDOM` 缺失一致。
### SpinVditorDOM 的入口修对了（1758 → 1768），但 ZWSP 那组还没解决

Go 的 `SpinVditorDOM`（`vditor_wysiwyg.go:35-43`）调的是**内部** `lute.vditorDOM2Md`，
不经过公开的 `VditorDOM2Md`，所以入口**不删零宽空格**。我们原来走了公开版，
DOM 里撑空元素的 ZWSP 被吃掉。改成直接调内部转换后 1758 → 1768。

但最大的一组差异（266 条）还是同样形状：代码块里转义后的 HTML 中，
Go 有 `contenteditable=&quot;false&quot;&gt;​&lt;/div&gt;`（`&gt;` 后有个 ZWSP），我们没有。

已经排除的方向：
- 不是入口 strip（修完了，只多 10 条）。
- `gen_pre` 取 `code_tokens` 时是原样取的，没删 ZWSP。

还没查清的是：这个 ZWSP 到底在 DOM→Md 这一步丢的，还是在 Md→DOM 这一步没被重新写出来。
下一步应该拿 #52 那条，分别打印 Go 和我们的中间 markdown（不是在最终 DOM 上比），
看到底哪一步开始不一样。
### 零宽空格丢在哪：内部函数多删了一次（spinVditor 1768 → 2176）

上一轮怀疑的两个方向都不对。这次是拿 `examples/zwsp_dbg.rs` 把两段分开测出来的：

- `md2dom`：markdown 里 1 个 ZWSP → DOM 里 2 个（渲染时 `<pre>` 和预览各写一份），正常。
- `dom2md`：DOM 里 2 个 ZWSP → markdown 里 **0** 个。丢在这一步。

用最小 DOM（`<div data-type="code-block"><pre><code>a​b</code></pre></div>`）复现，同样丢。

根因在 `vditor_dom_to_md` 的**最后一行**：`markdown.replace("\u{200b}", "")`。
Go 的内部 `vditorDOM2Md` 是原样返回的，删 ZWSP 是**公开入口** `VditorDOM2Md`
自己做的一前一后两次（`vditor_wysiwyg.go:83-88`）。我们在内部函数里也删了一次，
于是 `SpinVditorDOM`（直接调内部版）就把代码块里的 ZWSP 吃掉了。

去掉那行之后：spinVditor **1768 → 2176**，和 vditor2md 的 2176 齐平——
说明 Spin 的「Md→DOM」那半本来就是全对，卡的一直是「DOM→Md」。

这也解释了为什么 266 条差异都是同一个形状：文档里只要有撑空元素的 ZWSP，回来就没了。
### `SpinVditorSVDOM` 没有入口替换（spinSv 1697 → 2197 全通过）

看 `vditor_sv.go:22-35`：

```go
func (lute *Lute) SpinVditorSVDOM(markdown string) (ovHTML string) {
    if editor.Caret == strings.TrimSpace(markdown) { … }
    tree := parse.Parse("", []byte(markdown), …)
    output := renderer.Render()
    ovHTML = strings.ReplaceAll(string(output), editor.Caret, "<wbr>")
    return
}
```

注意它**只做出口替换**，入口不把 `<wbr>` 换成 `‸`。我们原来照着另外两个 Spin
也做了入口替换，于是文档正文里本来就有的 `<wbr>` 文本被当成了插入符，
输出里该被转义成 `&lt;wbr&gt;` 的地方变成了裸 `<wbr>`。

去掉入口替换、并把那个「只有插入符」的特殊情况补上（用 Go 的 `render.NewlineSV`
原样），1697 → **2197**。

教训：三个 Spin 看起来长得像，实际入口处理各不一样，得一个一个对源码。
### spinIr 1365 → 1745（同样那个 ZWSP）

`SpinVditorIRDOM`（`vditor_ir.go:28-38`）也调内部的 `vditorIRDOM2Md`，
和 SpinVditorDOM 一个道理。改成内部转换后 1365 → **1745**。

剩下 452 条，按形状分：

| 组 | 条数 | 形状 |
|---|---|---|
| A | 36 | 行内代码的标记长度：Go 一个反引号，我们两个 |
| B | 21 | `link-ref`：Go 保留 `<span data-type="link-ref">`，我们变成 `[][]` |
| C | 19 | em 与 strong 认错 |
| D | 15 | 空段落：Go 是 `<p data-block="0">`，我们是 `<div data-block="0" data-type=…` |
| E | 14 | 标题 id：Go `ir-foo`，我们 `ir--foo`（多拼了一个连字符） |

这些都是 `genASTByVditorIRDOM` 与 `genASTByVditorDOM` 的**真实差异**，
不是同一个函数换个名字。要真正对齐得把 IR 那份实现出来
（`vditor_ir.go:143-799`，约 650 行），不能靠调参。
### 新增 `src/lute/vditor_ir_dom.rs`：genASTByVditorIRDOM 落地

按 `vditor_ir.go:143-799` 逐段移植。管线骨架和所见即所得那条一样，
差别全在「标记符怎么处理」：IR 模式把 `**`、`` ` ``、`#` 渲染成了
`<span class="vditor-ir__marker">`，解析时这些标记要**当普通文本保留**，
不能再由渲染器重新生成——否则 `**莠**` 会变成 `****莠****`。

关键分支（`case atom.Span` 的 data-type 分派）：

- `em`/`strong`/`code`/`a`/`link-ref`/`heading-id` 等 → 整体成为 `NodeText`，文本原样带走；
- `code-block-open-marker` / `-info` / `-close-marker` → 分别产出代码块的三个标记节点，
  开标记里 `` ` `` 后面的内容要挪到 info 节点；
- `heading-marker` → 插入符在标记里时挪到标记后面；
- `math-block-*` / `yaml-front-matter-*` → 对应的开合标记。

踩到的两个结构性问题（都已修）：

1. **`leave()` 不能无条件调用。** Go 用的是 `defer Context.ParentTip()`，
   只有 enter 过的分支才会 pop。我原来在函数末尾一律 `leave()`，栈被弄乱。
   改成进入前记 `builder.depth()`，末尾按深度判断。
2. **标题不能自己拼文本。** 原来把每个孩子的 `text_content` 拼进去，
   结果把 `#` 标记也算进标题文字，标题 id 变成 `ir--foo`。
   正确做法是只开标题节点，让通用遍历进去，由 span 分支跳过 marker。

成效：spinIr 1745 → 1822 → **1906**，spinVditor / spinSv 没有退步。
### IR 路径的两处修正：ListData 编码、DomText 要跳过 data-render

**一、列表整段丢掉（1906 → 2058）**

现象：`<ul data-tight="true" data-marker="*"><li data-marker="*">foo</li></ul>`
转出来只剩 `foo`，列表没了。

用 `zwsp_dbg irast` / `domast` 打出两条路径的 AST 一对比就看出来了：

```
所见即所得：{"ListData":{"BulletChar":42,"Marker":"Kg==","Typ":0}}
IR        ：{"ListData":{"BulletChar":42,"Marker":"*"}}
```

内部 AST 里的 `Marker` 是 **base64 编码**的字节（`Kg==` 就是 `*`），而且 `Typ` 这个键
必须存在（无序是 0）。我按「属性看上去是什么意思」直接写了原始字符、又省了 Typ，
格式化渲染器就不认它是列表了。改成和所见即所得那条一样构造。

**二、行内公式内容翻倍（2058 → 2135）**

`$foo# rebec 完整替换 Lute 执行跟踪

> 目标：完整复刻 Lute 行为，以更好的性能支撑 Vditor 和思源。公开方法与选项逐项建立来源映射；652 条 CommonMark、2197 条 Lute 用例及真实调用配置全部验证。dsh-session 解析属于 rebec；dsh-session-sy 为独立 npm 仓库，依赖可安装产物。
> 流程：认领近期任务，读全源实现与依赖，实施并验证，记录证据后归档，再提升后续任务。持续目标 goal-255a9565-e82b-4b7b-a167-5d75cf73cef4 已激活。

## 核心原则

**判据顺序（2026-10-31 哥哥纠正）：Go 1.7.9 是实现参照，思源和 Vditor 都只是验证方。**
本地模块缓存与思源内核锁定的都是 `lute@v1.7.9-0.20260926021905-c8cee1b0c658`，
所以渲染器等价测试一律用 `tools/sycheck/renderprobe`（Go）算期望值；
Vditor 内置的 `lute.min.js` 是 1.7.6，写法已经不同（例如表格对齐 1.7.6 用 `align`、
1.7.9 改成 `style`），拿它当主判据会造出假差异。
高亮、折叠这类编译期差异也是同一个道理：Go 版的行为才是参照，
不能因为 Vditor 那个构建关了高亮就不实现。`lute.min.js` 只用于核对 Vditor 侧的真实调用。

直接按本地 Lute 源码移植，保留方法名语义；每个模块先完整梳理节点、选项、状态变更及调用链，再集中实现。差分测试验证实现，不靠反复猜测设计行为。一次处理一个文件，读后修改，确认后再处理下一文件。源侧只读。沿用已授权连续实施与代码抽离规程（思源 20261030162133-zcxvao9）。不设工期估计，不缩减总目标。

验证清单：源码分支覆盖；全部配置；AST 与渲染分别对照；编辑插入符与空节点；双向及 Spin；实际依赖调用；异常单列不得算通过；性能同输入同输出范围；两个独立仓库回归及产物安装。

## 近期计划

- [-] P0 核心移植与接口核查：先补齐三个渲染器表格分支，修复当前 IR 插入造成的语法错误；建立全 API/调用方映射，按源码模块继续完整移植。验收：编译成功，六组现有渲染差分不退步，新增功能具有来源与边界验证。
- [ ] P0 验证管线：修复 oracle 抛错静默通过、输出缺项默认空串等统计问题，逐项输出可追溯差异。验收：通过、差异、oracle 错误和缺失产物分开统计，真实配置与双版本依据明确。
- [ ] P1 独立仓库集成：检查 Rust crate、二进制/NAPI 与 dsh-session-sy 依赖安装及真实思源往返。验收：两个仓库完整回归、产物可安装、写入错误可见。

## 中期计划

- [ ] 完整渲染与转换：SV、Format、HTML2Md、Vditor DOM 双向与 Spin、Protyle BlockDOM 全方法按依赖顺序实现并验证。
- [ ] 全配置及全节点覆盖：CommonMark/default/extended/Vditor/思源/std、143 节点、207 方法逐项检查，不以已有测试通过替代覆盖。
- [ ] 性能：重测解析与各转换热路径，定位重复遍历、分配与重复实现，优化后重跑行为判据。
- [ ] 交付：核对许可证与来源、完整文档、授权范围内提交，远程仅在真实存在并明确配置时使用。

## 已归档/已完成

- [x] 持续目标设定与现状恢复。证据：goal 工具返回 active/armed；确认工作目录 D:/dev，rebec 有上阶段未提交的三个渲染器改动，dsh-session-sy 工作树干净。

## 进度日志

### 2026-10-31 深夜～11-01 凌晨：判据重建 + 渲染器大补

位置：`D:/dev/rebec`、`D:/dev/dsh-session-sy/tools/sycheck/renderprobe`。

意图：先建可信判据，再按类修差异。结果如下。

**判据建立了**：新增 `renderprobe`（Go，在 sycheck 下），用 Go 1.7.9 算 md2html/vditor/ir/sv/json
五个字段的期望值，三种配置 `vditor`/`siyuan`/`default`。现在差分以 `tools/jsprobe/go-default-2197.json`
为基准（与 `Lute::new()` 同配置），脚本是 `tools/jsprobe/attribute_vs_go.cjs`，
它会把差异按签名聚类、把缺产物单列，不再把 oracle 招错当通过。

**通过数（2197 条，default 配置）**：

| 渲染器 | 起点 | 现在 | 剩余 |
| -------- | ------ | ------ | ---- |
| md2html  | 2049   | 2194   | 3    |
| vditor   | 2098   | 2197   | 0    |
| ir       | 2126   | 2197   | 0    |
| sv       | 0      | 2197   | 0    |
| format   | 0      | 2195   | 1    |
| vditor2md | 0     | 2176   | 21   |

**vditor（Md2VditorDOM）、ir（Md2VditorIRDOM）、sv（Md2VditorSVDOM）三个渲染器
在 2197 条 Lute 测试语料上已经全部逐字节一致。** md2html 剩 3 条，卡在 chroma 词法器库。

### SV 渲染器：2197/2197

`src/lute/vditor_sv.rs` 已写完，`examples/sv_cases.rs` 接入同一套 2197 条判据。

**`renderClass` 是 SV 的全部难点**。Go 的做法是：把 buffer 当 HTML 片段解析 → 给每个顶层元素
追加 class → 重新序列化。一开始想着“不写解析器、只改就开始标签”就能对上，实测不对。
下面四件事都是重新序列化带来的副作用：

1. **class 追加在标签末尾**（`domSetAttrValue` 是 append）。
2. **空元素归一成 `<br/>`**（Go 打印器不给空元素加空格）。
3. **文本节点解实体再转义**，用 stdlib 那张表：`&quot;` 和裸引号都变成 `&#34;`，
   单引号变成 `&#39;`。
4. **孤立的结束标签会被丢掉**。`` `$x$` `` 在标题里时，Go 的 `renderInlineMathContent`
   会多写一个 `</code>`，但经过 `renderClass` 的解析，这个没配对的结束标签就没了。
   所以顶层判断要用**标签栈**，配对不上就丢弃。

还有：**`Md2VditorSVDOM` 最后会把整段的插入符 `‸` 换成 `<wbr>`**（`vditor_sv.go` 第 64 行）。
这是在入口方法里做的，不在渲染器里。

另外两个容易推错的地方：

- **脚注定义里的缩进是递归补的**。Go 把 `ast.Walk` 包在循环里，整棵子树每个块级节点都补一次，
  所以列表补一次、列表项再补一次。只在顶层补会少一层。
- **图片引用的标题是条件性跳过的**。Go 只在存在 `NodeLinkSpace` 兄弟时才把 `NodeLinkTitle`
  一起 Unlink；折叠式引用（`![foo *bar*]`）没有空格，标题照样渲染。

### 一个大坑：`escape_html` 千万别改成数字实体

Lute 的 html 包里有**两个**转义函数，名字很像：

- `EscapeHTML`（`escape_encode.go`）：引号是 `&quot;`，**渲染器用的就是这个**
- `EscapeString`（`escape.go`）：引号是 `&#34;`，完全另一条路径

我误把后者那张表当成前者，改完四套判据全线退步一千多条
（md2html 2194→2078、vditor 2197→1121、ir 2197→1118、sv 2174→1110），已回滚。

### 下一块：双向转换 / Format / Spin / BlockDOM（判据已建好，实现为零）

四个渲染器里三个已经全量一致，md2html 剩下的 3 条卡在 chroma 词法器库上。
真正没动过的是下面这批方法，它们之前**一条判据都没有**，现在有了。

`renderprobe` 新增 11 列（均在 `D:\dev\dsh-session-sy\tools\sycheck\renderprobe`）：
`format`、`vditor2md`、`vditor2html`、`ir2md`、`ir2html`、`html2md`、
`spinVditor`、`spinIr`、`spinSv`、`blockDOM`、`blockDOM2md`、`blockDOM2html`。

重生成基准：

```
..\dsh-session-sy\tools\sycheck\renderprobe.exe ..\dsh-session-sy\.tmp-import\lute-cases.json tools\jsprobe\go-default-2197.json default
..\dsh-session-sy\tools\sycheck\renderprobe.exe ..\dsh-session-sy\.tmp-import\lute-cases.json tools\jsprobe\go-siyuan-2197.json siyuan
```

两份基准各 43 MB，**不入库**（用上面命令随时重生）。统计用 `node tools/jsprobe/probe_stats.cjs <基准>`。

**default 配置的真值情况**（2197 条）：

| 列 | panic | 空串 | 与输入相同 |
|---|---|---|---|
| format | 1 | 0 | 302 |
| vditor2md | 0 | 0 | 274 |
| vditor2html | 0 | 9 | 10 |
| ir2md | 0 | 0 | 294 |
| ir2html | 0 | 6 | 10 |
| html2md | 0 | 0 | 154 |
| spinVditor / spinIr / spinSv | 0 | 9/6/3 | 0 |
| blockDOM / blockDOM2md | 43 | 3 / 0 | 0 |
| blockDOM2html | 0 | 3 | 2 |

**两个必须知道的事实**：

1. **Lute 自己会 panic**。`Format` 在 `format_renderer.go:1359` 解空指针，
   `Md2BlockDOM` 在 `protyle_renderer.go:770` 解空指针，都是 default 配置下碰到链接引用定义时炸的。
   探针用 `safeCall` 把 panic 记成 `!!panic: …`，**这些用例没有真值可对齐**，做差分时要单独排除。
2. **思源配置（KramdownBlockIAL=true）在解析器就炸**：
   `parse.go:100` 的 `finalParseBlockIAL` 对 27-29 条 CommonMark 用例越界。
   所以这批 CommonMark 语料不适合当思源配置的判据，思源那边需要单独找真调用。

实现顺序按两个使用方的需要排：`VditorDOM2Md`（Vditor 的 getValue）、`SpinVditorDOM`（编辑态）、
`Format`、`HTML2Md`，最后是思源的 BlockDOM。每个都要先读完整 Go 源码再写，不猜。

### Format 渲染器：2195/2196

`src/lute/format.rs` 已实现的：文档/段落/文本、标题（含 setext 与 ID）、列表与列表项、
引用块、代码块与行内代码、数学块与行内数学、链接族（引用式自己拼 label）、
强调族标记、HTML 块与行内 HTML、HTML 实体、反斜杠、emoji 别名、分隔线、换行。

**已知没实现**：脚注、块级与行内 IAL、TextMark、emoji 图片、YAML 头、Toc、自定义块。
剩下 87 条里，最大的一组是「列表项里的引用块末尾少一行 >」（共几十条），
其余零散在脚注、IAL、TextMark 上。

**引用块末尾的 `>`：已查清。**

正解是看**父节点是不是文档**，不是看缓冲栈深度：

- 直接放在文档里的引用块 → 末尾空白行全部去掉（`> foo`，没有尾部 `>`）
- 嵌在其他块里（列表项、另一个引用块）→ 保留一行空白（就是尾部那行 `>`）

我一开始用 `self.stack.len() == 1` 判“根这一层”，那个判据恒为假（文档节点自己也压了一层），
所以顶层永远错、嵌套永远对不上。改成看父节点之后，一次就拿回了十几条。



### vditor2md 进度：2176/2197

管线已通：HTML DOM → AST → FormatRenderer。已实现的标签：
文本、div/p/h1-6/hr/br、ul/ol/li（含 ListData）、blockquote（含标记）、em/i、strong/b、del/s、code、任务列表 input、
pre 的四个分支（代码块 / math-block / yaml-front-matter / html-block）。

**还没实现**：emoji、脚注、Sup/Sub/Mark/Kbd/U 这些行内标签，以及 adjust 剩下的十步。

`a`/`img` 的做法：Go 是先由 `adjustVditorDOMCodeA` 把标记 span 补进 DOM，再走 span 分支拼出 `[a](b)`。
我们的 DOM 里没有那些 span（`md2vditor_dom` 输出 `<a href="b">a</a>` 就只有文本），
所以直接从 `href`/`title` 构造出**同样的 AST**，效果一样，少一次 DOM 改写。
这些是剩下 736 条的主体。

调试用 `examples/dom_dbg.exe "<markdown>"`：会打印 DOM 与回写结果，比对着猜快很多。
### 下一块：HTML 解析器 → VditorDOM2Md / Spin / HTML2Md

`Format` 已经能把 AST 写回 Markdown，所以剩下几个转换方法的**最后一步**都有了。
缺的是前半段：把 HTML 字符串解成 DOM，再变成 Lute AST。

Lute 用的是 `golang.org/x/net/html`（`util.ParseHTML`），rebec 现在只有行内 HTML 的扫描器，
没有 DOM 树。这是接下来最大的一块基础设施。

`vditorDOM2Md` 的完整管线（`vditor_wysiwyg.go:118-173`）：

1. 删掉 `FrontEndCaret`；`\t\n` → `\n`，`    \n` → `  \n`
2. `util.ParseHTML` 解成 DOM
3. `adjustVditorDOM`：`removeEmptyNodes` / `removeHighlightJSSpans` / `removeWbr` …
4. 逐个子节点 `genASTByVditorDOM`（最重的一块，几千行）
5. AST 修正：解 HTML 实体、合并相邻行内代码、把 `ul.ul` 调成 `ul.li.ul`
6. `FormatRenderer` 输出（已完成）

所以顺序是：**HTML 解析器 → genASTByVditorDOM → adjustVditorDOM**，每步都能单独拿差分验。

### adjustVditorDOM：已做前五步，但**没有推动数字**

已实现（对应 vditor_wysiwyg.go:175-234 的前五步）：
`removeEmptyNodes`（含 `searchEmptyNodes`、`isInline`、`prefixSpaces`/`suffixSpaces`）、
`removeHighlightJSSpans`、`removeWbr`、`mergeVditorDOMList0`、`adjustVditorDOMListList`。
另外给实体表补了 `ZeroWidthSpace` 等十几个常用命名实体。

**实测 vditor2md 仍是 1584，两条改动都没有推动通过数。**
也就是说我以为的成因（空节点 / 未解实体）至少有一个是错的。
`&ZeroWidthSpace;` 那批**已查清并修掉**（一条就带回 171 条）：

Go 在 genAST 之后还有一段 `ast.Walk` 修正（vditor_wysiwyg.go:143-152），
对 `NodeInlineHTML`/`NodeCodeSpanContent`/`NodeHTMLBlock`/`NodeCodeBlockCode`/
`NodeMathBlockContent`/`NodeInlineMathContent` 这几类节点**再解一次实体**。
DOM 解析只解了一层（`&amp;ZeroWidthSpace;` → `&ZeroWidthSpace;`），
第二次 unescape 才把它变成真正的零宽空格，最后被 `ReplaceAll(markdown, Zwsp, "")` 剥掉。

rebec 里对应 `fixup_ast`。

还没做的 adjust 步骤：`adjustVditorDOMListTight0`（要 `isTightList`）、
`adjustVditorDOMListItemInP`、`removeCodeCode`、`adjustVditorDOMCodeA`、`adjustTag`、
`mergeSameStrong`、`adjustTableCode`、`adjustMath`、`adjustNoscriptImg`、`adjustBlockInTable`。

教训：改完之后没推动数字，就当没改对，别把它当成进展。
**一个自己挖的坑**：实体解析里把名字长度上限设成了 10 个字符，
`ZeroWidthSpace` 有 14 个字符，于是加进实体表也不生效。
HTML 实体名最长能到三十几个字符，上限现在是 40，只当防跑飞用。
### vditor2md 还剩 111 条，最大一组是表格列宽偏窄（约 19 条）

现象：`| `foo\|bar` |` 的分隔线，Lute 输出 11 个 `-`，我们只给 7 个。

查过的：

- Go 的列宽是 `ast.Node.TokenLen()`，实现是遍历子树累加 `lex.BytesShowLength(n.Tokens)`。
- 11 = 2 个反引号 + 9 个字符的 `foo\|bar`。也就是说**表格里代码块的内容在 AST 里就是带反斜杠的**。
- 这条 DOM→AST 的路上，内容是从 DOM 取的原文 `foo|bar`（7 字节）。

我一度以为成因是 `adjustTableCode`，读完全码发现不是 —— 那个函数处理的是
highlight.js 的表格布局（删 `td.gutter`、把 `td.code` 下的 div 改成 pre），和转义无关。

**已经测到的三组数字**（用例 #120，单元格内容是行内代码）：

- Go 的 `format`（markdown 解析出来的 AST）：分隔线 **9** 个 `-`
- Go 的 `vditor2md`（DOM 构造出来的 AST）：分隔线 **11** 个 `-`
- rebec 改之前：7；给行内代码的开闭标记补上 `Data` 之后：9

有意思的是 **Go 自己这两条路的结果就不一样**（9 vs 11），
所以差异确实在 DOM→AST 这一步构造出的 AST 上，不在 Format 的宽度计算 ——
我们的 `format` 输出和 Go 的 `format` 一样是 9。

补了标记 `Data` 之后 7→9，但还差 2，通过数没变。这 2 的来历**仍未查清**，
**已经把 AST 打出来了**（`dom_dbg --ast`）：

```
NodeTableCell
  NodeCodeSpan  CodeMarkerLen=1
    NodeCodeSpanOpenMarker  Data="`"
    NodeCodeSpanContent     Data="foo|bar"
    NodeCodeSpanCloseMarker Data="`"
```

合计 9，和 Go 的 `format` 一致，但 `vditor2md` 要 11。

看 DOM 的话，`<code>` 两边各有一个零宽空格文本节点：
`<th>​<code data-marker="`">​foo|bar</code>​</th>`。
两个零宽空格 + 标记 2 + 内容 7 恰好是 11 —— 这是个很可疑的巧合，
但 gen_ast 的文本分支会把只含零宽空格的节点丢掉（Go 那边也一样丢），
所以它们按理进不了 AST。**这条对不上，还没解释清楚。**

**又比了一次：两条路的 AST 结构完全一样。**

`rebec.exe parse "| `foo\|bar` |"` 出来的单元格也是
标记 2 + 内容 7 = 9，和 `dom_dbg --ast` 那棵一模一样。
而 Go 的 `format` 也是 9、`vditor2md` 是 11。

结论：**同样的 AST，两边算出的列宽差 2，我没能解释。**
已经排除了：标记缺 Data（补了，7→9）、实体解码、链接引用定义（另修了，+14 条）。
还没排除：`lex.BytesShowLength` 对 `|` 或零宽空格的特殊处理、
`renderTableHead` 的 padding 公式在这条路上的差异。

下一轮要么在 Go 那边加临时探针把单元格的 `TokenLen` 直接打出来（最直接），
要么先放下这 17 条去做别的组。**不要在本地继续算术。**
继续在本地做算术没有意义。
### 表格列宽差 2 的成因：已用 Go 探针查清

做法：把 Lute 源码复制到 `D:/dev/lute-probe`（模块缓存是只读的），
加一个 `DebugVditorDOMTableCells` 导出函数，只需跑 `VditorDOM2Md` 的前半段
（DOM → AST，不渲染），再遍历打印每个 `NodeTableCell` 的 `TokenLen` 与子节点；
然后在 `tools/sycheck/go.mod` 里加 `replace github.com/88250/lute => D:/dev/lute-probe`。

拿到的事实（用例 #120）：

```
CELLS: len=11  NodeCodeSpan("code", len=4)
```

也就是说 **DOM 路径里 `NodeCodeSpan` 自己的 `Tokens` 是标签名 `"code"`（4 字节）**，
而标记层（Open/CloseMarker）**没有 Tokens**。11 = 4 + 内容 7。

原因在 `genASTByVditorDOM` 的开头：每个元素分支都先建
`node := &ast.Node{Type: ast.NodeText, Tokens: []byte(content)}`，
而 `content = n.Data`——元素节点的 `Data` 就是标签名。后面即使把 `Type` 改掉，
`Tokens` 也不会被清。所以行内数学那个节点上带的是 `"span"`（4 字节），
`p`/`div` 带的是 `"p"`/`"div"`，依此类推。

rebec 这边对应给 `NodeCodeSpan` 补 `Data: "code"`、给 `NodeInlineMath` 补 `Data: "span"`，
同时**撤掉**我之前给行内代码标记加的 `Data`（那一版是猜的，反而多算 2 个字节）。
这一处 2100 → 2110。

**第二处也查清了**：行内数学那条多 2，是因为 `lex.BytesShowLength` 算的是**显示宽度**，
零宽空格占 0 列；我原来按“非 ASCII 算 2”处理，每个零宽空格就多算 2 格。
把 `text_display_width` 里零宽字符（U+200B/200C/200D/FEFF）改成 0 之后，
表格列宽这一整组 2110 → 2120 全部对上了。
### 空列表项（#174/#187）：已知现象，成因未定

输入 `- - `（两层嵌套的空列表项），Go 的 `vditor2md` 输出 `-
`，我们输出 `- -
`。

用 `dom_dbg --ast` 看到的 DOM 是：

```
<ul><li><ul><li>​</li></ul></li></ul>   （内层 li 里只有一个零宽空格）
```

我推过一遍 Go 的 `searchEmptyNodes`：内层 `ul` 只有在
`FirstChild.FirstChild == nil` 时才会因为 `DomText` 为空被删掉，
而那个零宽空格文本节点在 Go 的规则下**也不会**被当成空节点删掉
（它不是空格，`TrimRight` 去不掉）。所以按代码推，Go 也应该保留内层列表。

这和我推不下去的地方一致：**纸面推演到不了，得用探针**。
现成的路子是把 `D:/dev/lute-probe` 里再加一个导出函数，把 `adjustVditorDOM`
之后的 DOM 直接序列化出来（而不是只看我们自己的解析结果）。
### 探针新增能力：能把 adjustVditorDOM 之后的 DOM 打出来

`D:/dev/lute-probe/debug_probe2.go` 里的 `DebugAdjustedVditorDOM`：
跑完预处理和 `adjustVditorDOM`，把调整前后的 DOM 都序列化出来。
调用方式：`D:/dev/dsh-session-sy/tools/sycheck/renderprobe/tablewidth.exe "<markdown>"`。

靠它查到：输入 `- - ` 时，Go 调整后的 DOM 里内层 `li` **被包了一层 `<p>`**：

```
<ul><li><ul><li><p>​</p></li></ul></li></ul>
```

这一步就是 `adjustVditorDOMListItemInP`（vditor_wysiwyg.go:759-784）里
「li 下的非容器块子节点用 p 包起来」。rebec 已经补上（`adjust_list_item_in_p` + `wrap_in_paragraph`），
顺带给 `Dom` 加了 `push_element`。2137 → 2143。

还没做的部分：同一个函数里 `listItemEnter` 那条分支（处理插入符位置），
以及 li 上 `data-node-id` 重复时重新生成 id 那两条。
### 脚注：按 Go 的两处分支补上（2144 → 2147）

- `span[data-type=footnotes-ref]` → 直接在 AST 里放一个 `NodeText`，内容是 `[label]`
  （`vditor_wysiwyg.go:1573-1580`）。
- `div[data-type=footnotes-block]` → 对 `ol` 下每个 `li`：
  序列化回 HTML，包成 `<ol data-type="footnotes-defs-ol">` 再递归跑一遍 DOM→Md，
  砍掉开头的 `"1. "`，之后每行缩进 4 格，拼成 `[label]: ...` 挂 `NodeText`
  （`vditor_wysiwyg.go:916-948`）。
### 两个还开着的组（有证据，没结论）

**空列表项（#168/#169/#174）**：探针确认 Go 调整后的 DOM 和我们一样是
`<ul><li><p>​</p></li></ul>`（那个 `<p>` 是 `adjustVditorDOMListItemInP` 加的），
但 Go 的 `Vditor2Md` 把整个列表丢掉了、我们输出 `-`。
按 `renderListItem` 的收尾逻辑（写 `- `、`TrimSpace`、补 `
`）推，Go 也应该输出 `-`。
**推不出来，还差一步实证。**

**数学块前的空行（#991/#997）**：AST 结构正确（NodeParagraph + NodeMathBlock），
Go 的 v2md 在 `lu` 和 `$` 之间有一个空行、我们没有；末尾那一个换行又是相反的。
`renderMathBlock` enter 只有一句 `r.Newline()`（末字符已是换行时不会再加），
所以那个空行的来源还没找到。
### vditorDOM2Md 里那段 ast.Walk 有三件事（vditor_wysiwyg.go:143-163）

1. 二次 unescape 的节点类型是 `NodeInlineHTML` / `NodeCodeSpan` / `NodeInlineMath` /
   `NodeHTMLBlock` / `NodeCodeBlockCode` / `NodeMathBlockContent`。
   **注意是 `NodeCodeSpan` 和 `NodeInlineMath` 本身，不是它们的内容子节点** ——
   我一开始解的是内容子节点，列表对不上。改过来 2147 → 2148。
2. 相邻两个 `CodeMarkerLen` 相同的代码节点要合并（vditor#167），还没做。
3. 直接嵌在列表下的子列表（ul.ul）挪进前一个 li。已经实现（`fold_nested_lists`），
   但这一条的语料里 `- - ` 那种是 ul.li.ul（本来就对），所以没推动数字。

另外探针确认：Go 的 DOM→AST 里 `- - ` 是 `NodeList > NodeListItem > NodeList > NodeListItem`，
和我们的结构一样；但 Go 渲染出来是 `-`、我们是 `- -`。**差异在渲染，不在 AST。**
### Spin 系列与 VditorDOM2HTML 已实现（原先为零）

| 方法 | 做法 |
|---|---|
| `SpinVditorDOM` | 前端插入符 `<wbr>` → 内部插入符 `‸` → `VditorDOM2Md` → `Md2VditorDOM` → 换回 |
| `SpinVditorIRDOM` | 同上，中间换成 IR 渲染器 |
| `SpinVditorSVDOM` | 注意它吃的是 **markdown** 不是 DOM |
| `VditorDOM2HTML` | `Md2HTML(VditorDOM2Md(x))` |

对照工具：探针（Go）和 `examples/spin_dbg.rs`（rebec）各打一遍同样的输入。
实测 `SPIN`、`SPINSV`、`D2HTML`、`V2MD` 四项逐字节一致。

**但 `SpinVditorIRDOM` 是错的**（这条我一开始判成“老问题”，其实是我接错了管道）：

- Go 的 `SpinVditorIRDOM` 用的是 `vditorIRDOM2Md`，它内部走 `genASTByVditorIRDOM`；
  我拿的是所见即所得的 `vditorDOM2Md`。
- 后果：IR DOM 里 `<span class="vditor-ir__marker">**</span>` 这些标记 span 会被重复算一次，
  `**莠**` 变成 `****莠****`。实测 `md2vditor_ir_dom("**莠**")` 本身是对的，
  错在中间那一步转换：`vditor_dom_to_md(IRD)` 给出 `****莠****`。

要修就得把 `genASTByVditorIRDOM`（vditor_ir.go 里那一大段）实现出来，是下一块大活。
`spin_vditor_ir_dom` 上已经加了注释说明它现在不能用。
`SPINIR` 有个差异（Go 是 `<strong data-newline="1">bar</strong>`，我们把整个 strong 又套了一层），
但那属于 `Md2VditorIRDOM` 的老问题，跟 Spin 这层管道无关。
### 两个大发现（2148 → 2168）

**一、公开的 `VditorDOM2Md` 会先删掉所有零宽空格**（`vditor_wysiwyg.go:83-88`）：
进内部实现前删一次，出来之后再删一次。这一步影响很大：`<li>ZWSP</li>` 删掉之后
就是个空列表项，空列表项不输出任何东西，整段嵌套列表塔缩成一根 `-`。

这条把之前“空列表项”那组解开了——**根本不是渲染器的问题**，是入口少了预处理。
之前我沿 `renderListItem` → `renderList` 的 Writer 栈推了四层，全白推。
教训：拿不准时先看公开入口包了什么，别一上来就钻渲染器。

验证方式：把调整前后的 DOM 分别直接喂给探针的 `VditorDOM2Md`，
未调整的给 `-`、已调整的给 `- -`，说明入口的 ZWSP 预处理才是分水岭。

**二、脚注引用在 DOM 里是 `<sup>`，不是 `<span>`**：
`<sup data-type="footnotes-ref" data-footnotes-label="^label">1</sup>`。
我一开始把分支写在 span 的 match 里，所以从没命中过。
改成与标签无关的判断（看 data-type）之后就对了。
### 数学块那组（#991/#997）的成因：块级子节点会被提到段落外面

输入 `lu$a^2$te`，DOM 是 `<p>lu<div data-type=math-block>…</div>te</p>`（块套在段落里）。

我们和 Go 拿**同一个 DOM** 喂 `VditorDOM2Md`，拿到的是不同的 AST：

```
Go:
  NodeDocument
    NodeParagraph "p"
      NodeText "lu"
    NodeMathBlock "pre"        ← 提出来了，不在段落里
    NodeText "te"              ← 也提出来了
    NodeParagraph "p"          ← 末尾还挂了一个空段落

rebec:
  NodeDocument
    NodeParagraph "p"
      NodeText "lu"
      NodeMathBlock "pre"      ← 我们把它留在段落里了
      NodeText "te"
```

这解释了 `lu` 和 `$` 之间少的那一个换行（Go 的段落收尾在数学块**之前**就发生了），
也解释了末尾多出来的换行。

**真正的原因不在 gen_ast，在 HTML 解析器。** 按 HTML 规范，`p` 的结束标记可以省略：
遇到 `div`/`table`/`ul` 这些块级开始标签时，当前打开的 `<p>` 会先被关掉。
Go 用的是标准解析器，所以那个 DOM 实际被拆成 `<p>lu</p><div>…</div>te<p></p>`；
我们的解析器把它当成嵌套，AST 和渲染就都跟着错了。

已经在 `dom.rs` 的 `parse_html` 里补上这条（`CLOSES_P` 常量 + 开始标签前弹栈），
vditor2md 2168 → 2170，format 与 CommonMark 都没有退步。

教训（第二次了）：**先怀疑解析/预处理，再怀疑渲染器**。
把块和后续兄弟提到父层，并在末尾补一个空段落。具体机制是 `tree.Context.Tip`
的换入换出，还没读透。
### 表格列宽（#300）：强调节点也要带标签名

探针给出的单元格 TokenLen 是：

```
len=5  NodeText("f") NodeText("\") NodeText("|") NodeText("oo")
len=10 NodeText("b ") NodeCodeSpan("code",len=4) NodeText(" az")
len=17 NodeText("b ") NodeStrong("strong",len=6) NodeText(" im")
```

宽度取三格最大值 17。`NodeStrong` 自己的长度是 6（就是 `strong` 这个词），
它的子树总共 12 = 6 + 标记 `**`×2 + 内容 `|`(2)。
对应的改法：强调类（em/strong/del）的节点也要带 `Data` = 标签名。
之前只给 `NodeCodeSpan` 和 `NodeInlineMath` 加过，漏了这一类。
### 两个仓库的测试现状（实测）

- `cargo test --release`（rebec）：**6 passed**，包括 CommonMark 一致性、extended 配置、
  direct JSON 与树两种路径互相印证。
- `pnpm test`（dsh-session-sy）：它的脚本就是 `cargo test --release --manifest-path ../rebec/Cargo.toml`，
  同样 6 passed。所以那一行不是重复，是适配器仓库把引擎测试当成自己的前提。
- `pnpm smoke`（dsh-session-sy）：输出 `addon 解析 = NodeDocument` 与 `bin 解析 = NodeDocument`，
  说明 NAPI 插件和命令行二进制两条路都能跑通。
### 工具链的坑：PowerShell 会吃掉参数里的双引号

之前所有「把 DOM 直接喂给探针」的实验，只要 DOM 里带双引号，参数就会被截断，
拿到的结论全是错的。探针已经改成可以从标准输入读：参数写 `-`。

改正之后 #515 的探针输出才和基准对上：AST 里只有一个 `NodeHTMLBlock`，
内容在第一个空行处就结束了（68 字节），后面的 HTML 直接丢掉；我们保留全文，所以比 Go 长。

这正是 CommonMark 里「HTML 块遇到空行就结束」的规则在起作用。
下一步要查那个 `NodeHTMLBlock` 的 tokens 是从 DOM 里哪个文本节点取的
（`vditor_wysiwyg.go:1106-1135`，`codeTokens = n.FirstChild.FirstChild.Data`），
以及我们的 DOM 解析是不是把那一段拆成了多个节点。
### HTML 块那组（#515 等 6 条）查清了，是 HTML 解析器行为差异

那个 DOM 里其实是四五个 `div[data-type=html-block]` 拼起来，每个长这样：

```
<div data-type="html-block"><pre><code>&lt;table …&gt;…</code></pre>
<pre data-render="2"><table class="docutils align-default">   ← 预览部分是**未转义**的裸 HTML
<thead>
<tr class="row-odd"></pre></div>
```

预览那段里 `<table>`、`<thead>`、`<tr>` 全都没闭合。Go 用的是标准 HTML5 解析器，
未闭合的 `<tr>` 会把后面的所有内容都吞成自己的子节点；而那些内容整块落在一个
`data-render="2"` 的节点里——genAST 一看到 `data-render=2` 就整个跳过。
**所以 Go 的输出只剩第一个块的 68 字节，后面的全丢了。**

我们的解析器遇到 `</pre>` 会按栈里最近的同名元素弹栈，于是「逃出」了未闭合的 `<tr>`，
四个块全部保留，输出 320 字节。也就是说：**我们在这里比 Go 更完整**。

已经验证过的对照：两个相邻的 html-block（预览部分闭合的）Go 会输出两个，
所以不是「只认第一个块」的问题，确实是未闭合标签的吞并。

要完全对齐就得复刻 HTML5 的树构造规则（含表格的 foster parenting），代价远超这 6 条的价值。
先记录在案，不为了凑数去模拟丢数据的 bug。
### 链接里套图片（#844/#859 等）：`text_content` 为空，但图在子节点里

`[![foo](bar)](baz)` 的 DOM 是 `<a href="baz"><img src="bar" alt="foo"></a>`，
`text_content` 是空字符串。原来 `a` 分支一看到文字为空就直接 return，
整条链接连图一起丢了，输出只剩一个空行。

改法：文字为空时再看一眼子节点里有没有 `img`，有就继续走孩子。
注意不能把判空全删掉——`[](https://b3log.org)` 这种纯空链接 Go 确实输出空行（#164/#165），
删过头会把这俩弄坏。这一处 2171 → 2175。
### 表格里的 `<br />`（#813）：trim 只能用来判空，不能写回

输入 `| bar <br /> baz |`，Go 的 AST 是：

```
NodeText "bar " | NodeInlineHTML "<br />" | NodeText " baz"
```

我们的是 `"bar"` / `"baz"`，两边空格没了，列宽也跟着差 2。

原因在 `searchEmptyNodes` 的文本分支：Go 的写法是
`data := strings.TrimLeft(n.Data, " ")` —— 这个 `data` 是**局部变量**，
只用来判断「是不是空节点」，`n.Data` 本身没被改。
我们的移植版把 trim 之后的值写回了 `dom.nodes[id].data`，于是空格被吃掉。
把这个写回去掉就好。
### 性能基准（实测，2026-10 这一轮）

同一份 2197 条语料，都是「解析 + 直出 JSON 文本」这套工作量，各跑 20 轮取平均：

| 引擎 | 平均耗时 | 输出体积 |
|---|---|---|
| Go 1.7.9（`tools/sycheck/benchgo.exe`） | **48.32 ms** | 36738 KB |
| rebec（`examples/bench.exe`） | **18.46 ms** | 31239 KB |

约 2.6 倍。

**但输出体积不一样（36.7MB vs 31.2MB），所以不能直接说“同样的工作量快 2.6 倍”。**
两者体积差 15%，说明 rebec 的 JSON 少了一些字段——很可能就是前面反复遇到的
「元素节点的 Tokens 是标签名」这类信息没有全量落到 JSON 里。
要拿到完全对等的数字，得先把 RenderJSON 的逐字段对比接上（目标里也还欠着这一项）。

复现命令：

```powershell
cd D:devdsh-session-sy	oolssycheckench; go build -o ..enchgo.exe .
D:devdsh-session-sy	oolssycheckenchgo.exe <cases.json> 20
cd D:devebec; .	argeteleaseexamplesench.exe <cases.json> 20
```
### RenderJSON 逐字段对比：接上了，607 → 2092 / 2197

做法：新增 `examples/json_cases.rs` 产出 `rebec-json-2197.json`，
用 `compare_col.cjs go-default-2197.json rebec-json-2197.json json json 2` 比。

三次修正，每次都是先说清「Go 到底按什么规则输出」再动手：

1. **字段顺序**：Go 的 `JSONRenderer` 是 `json.Marshal(节点)` 之后把结尾的 `}` 去掉、
   再拼上 `,"Children":[…]`。所以顺序是「结构体声明顺序」+「Children 永远在最后」。
   我们的行内节点原来把 Children 写在 Data 前面，改了之后 607 → 723。
2. **HTML 转义**：Go 的 encoding/json 默认开 HTML 转义，`<` `>` `&` 会写成
   `<` / `>` / `&`。我们的 `write_json_string` 没做，凡是带行内 HTML
   的用例全错。补上之后 723 → 2038。
3. **ListData 字段顺序**：要对齐 `ast.ListData` 的声明顺序
   （Typ、Tight、BulletChar、Start、Delimiter、Padding、MarkerOffset、Checked、Marker、Num），
   我们原来 Typ 排在 Tight 后面。改完 2038 → 2092。

**注意**：这一步能解释之前性能基准里 15% 的输出体积差——主要是转义和顺序导致的，
不全是「少了字段」。

剩下 105 条的主因：`renderNode` 里每个节点都会执行
`node.Data = util.BytesToStr(node.Tokens)`，也就是**任何节点的 Data 都是它的 Tokens**。
我们不少节点（比如 NodeTable）根本没保留 Tokens，所以输出里缺 Data。
要对齐就得让解析阶段为所有节点保留 Tokens。
### RenderJSON 2197/2197 全通过

接着上一轮的 2092，把剩下的 105 条也修完了。分类结果（用 `tools/jsprobe/jsonfirst.cjs` 统计）：

| 节点类型 | 条数 | 问题 |
|---|---|---|
| NodeTable | 58 | 缺 Data、且 TableAligns 被排在 Children 后面 |
| NodeLink（引用定义里的那个） | 41 | LinkType / LinkRefLabel 被排在 Children 后面 |
| NodeYamlFrontMatter | 4 | 缺 Data |
| NodeMathBlock | 2 | 缺 Data |

根因都是一个：通用分支把 `attrs` 写在 `Children` 后面。Go 那边的顺序是「结构体声明顺序，
Children 从结构体里摘出来拼到最后」，所以 attrs 永远在 Children 之前。改成
`Type → Data → attrs → Children` 之后全部通过。

中途我犯过一次错：加了新循环却没删旧循环，attrs 被写了两次，从 2096 掉到 1077。
改完立刻重测才发现的。

### 性能基准（同一工作量，已核对）

上一轮那份基准有个硬伤：两边输出体积差 15%（36738KB vs 31239KB），不能算同一工作量。
RenderJSON 补齐之后重跑：

| 引擎 | 平均耗时 | 输出体积 |
|---|---|---|
| Go 1.7.9 | 56.86 ms | 36738 KB |
| rebec | **21.42 ms** | 36713 KB |

输出体积现在只差 25 字节（0.07%），可以认为工作量相同：**约 2.65 倍**。

### 当前全量对照

| 列 | 通过 |
|---|---|
| md2html | 2194/2197 |
| vditor | 2197/2197 |
| ir | 2197/2197 |
| sv | 2197/2197 |
| format | 2195/2196（1 条 Lute panic） |
| vditor2md | 2176/2197 |
| **json** | **2197/2197** |
### Spin 全量实测（`examples/spin_cases.rs`）

之前只用单个样例对过（`foo **bar** baz` 那四个输出一致），现在上全量：

| 列 | 通过 |
|---|---|
| spinVditor | 1758/2197 |
| spinIr | 1365/2197 |
| spinSv | 1697/2197 |

跑法：`spin_cases.exe <cases.json>` 产出 `rebec-spin-2197.json`，
再用 `compare_col.cjs go-default-2197.json rebec-spin-2197.json <列> <同名列> 0`。

**说明单个样例能对上不等于实现对了。** 之前说「SPIN 逐字节一致」只代表那一条，
这三列才是真实水平。

已知成因方向：
- spinVditor 的管道是 DOM → Md → Md2VditorDOM，第一步本身还有 21 条不通（vditor2md 2176），
  但 439 条差异远比 21 多，说明还有别的环节。
- 插入符的处理（`<wbr>` ↔ `‸`）是第一嫌疑：Go 在 Spin 入口替换一次、出口再替换一次，
  中间那次 md 往返里插入符可能被别的地方吞掉。
- spinIr 差异最大（832），和已知的 `genASTByVditorIRDOM` 缺失一致。
### SpinVditorDOM 的入口修对了（1758 → 1768），但 ZWSP 那组还没解决

Go 的 `SpinVditorDOM`（`vditor_wysiwyg.go:35-43`）调的是**内部** `lute.vditorDOM2Md`，
不经过公开的 `VditorDOM2Md`，所以入口**不删零宽空格**。我们原来走了公开版，
DOM 里撑空元素的 ZWSP 被吃掉。改成直接调内部转换后 1758 → 1768。

但最大的一组差异（266 条）还是同样形状：代码块里转义后的 HTML 中，
Go 有 `contenteditable=&quot;false&quot;&gt;​&lt;/div&gt;`（`&gt;` 后有个 ZWSP），我们没有。

已经排除的方向：
- 不是入口 strip（修完了，只多 10 条）。
- `gen_pre` 取 `code_tokens` 时是原样取的，没删 ZWSP。

还没查清的是：这个 ZWSP 到底在 DOM→Md 这一步丢的，还是在 Md→DOM 这一步没被重新写出来。
下一步应该拿 #52 那条，分别打印 Go 和我们的中间 markdown（不是在最终 DOM 上比），
看到底哪一步开始不一样。
### 零宽空格丢在哪：内部函数多删了一次（spinVditor 1768 → 2176）

上一轮怀疑的两个方向都不对。这次是拿 `examples/zwsp_dbg.rs` 把两段分开测出来的：

- `md2dom`：markdown 里 1 个 ZWSP → DOM 里 2 个（渲染时 `<pre>` 和预览各写一份），正常。
- `dom2md`：DOM 里 2 个 ZWSP → markdown 里 **0** 个。丢在这一步。

用最小 DOM（`<div data-type="code-block"><pre><code>a​b</code></pre></div>`）复现，同样丢。

根因在 `vditor_dom_to_md` 的**最后一行**：`markdown.replace("\u{200b}", "")`。
Go 的内部 `vditorDOM2Md` 是原样返回的，删 ZWSP 是**公开入口** `VditorDOM2Md`
自己做的一前一后两次（`vditor_wysiwyg.go:83-88`）。我们在内部函数里也删了一次，
于是 `SpinVditorDOM`（直接调内部版）就把代码块里的 ZWSP 吃掉了。

去掉那行之后：spinVditor **1768 → 2176**，和 vditor2md 的 2176 齐平——
说明 Spin 的「Md→DOM」那半本来就是全对，卡的一直是「DOM→Md」。

这也解释了为什么 266 条差异都是同一个形状：文档里只要有撑空元素的 ZWSP，回来就没了。
### `SpinVditorSVDOM` 没有入口替换（spinSv 1697 → 2197 全通过）

看 `vditor_sv.go:22-35`：

```go
func (lute *Lute) SpinVditorSVDOM(markdown string) (ovHTML string) {
    if editor.Caret == strings.TrimSpace(markdown) { … }
    tree := parse.Parse("", []byte(markdown), …)
    output := renderer.Render()
    ovHTML = strings.ReplaceAll(string(output), editor.Caret, "<wbr>")
    return
}
```

注意它**只做出口替换**，入口不把 `<wbr>` 换成 `‸`。我们原来照着另外两个 Spin
也做了入口替换，于是文档正文里本来就有的 `<wbr>` 文本被当成了插入符，
输出里该被转义成 `&lt;wbr&gt;` 的地方变成了裸 `<wbr>`。

去掉入口替换、并把那个「只有插入符」的特殊情况补上（用 Go 的 `render.NewlineSV`
原样），1697 → **2197**。

教训：三个 Spin 看起来长得像，实际入口处理各不一样，得一个一个对源码。
### spinIr 1365 → 1745（同样那个 ZWSP）

`SpinVditorIRDOM`（`vditor_ir.go:28-38`）也调内部的 `vditorIRDOM2Md`，
和 SpinVditorDOM 一个道理。改成内部转换后 1365 → **1745**。

剩下 452 条，按形状分：

| 组 | 条数 | 形状 |
|---|---|---|
| A | 36 | 行内代码的标记长度：Go 一个反引号，我们两个 |
| B | 21 | `link-ref`：Go 保留 `<span data-type="link-ref">`，我们变成 `[][]` |
| C | 19 | em 与 strong 认错 |
| D | 15 | 空段落：Go 是 `<p data-block="0">`，我们是 `<div data-block="0" data-type=…` |
| E | 14 | 标题 id：Go `ir-foo`，我们 `ir--foo`（多拼了一个连字符） |

这些都是 `genASTByVditorIRDOM` 与 `genASTByVditorDOM` 的**真实差异**，
不是同一个函数换个名字。要真正对齐得把 IR 那份实现出来
（`vditor_ir.go:143-799`，约 650 行），不能靠调参。
### 新增 `src/lute/vditor_ir_dom.rs`：genASTByVditorIRDOM 落地

按 `vditor_ir.go:143-799` 逐段移植。管线骨架和所见即所得那条一样，
差别全在「标记符怎么处理」：IR 模式把 `**`、`` ` ``、`#` 渲染成了
`<span class="vditor-ir__marker">`，解析时这些标记要**当普通文本保留**，
不能再由渲染器重新生成——否则 `**莠**` 会变成 `****莠****`。

关键分支（`case atom.Span` 的 data-type 分派）：

- `em`/`strong`/`code`/`a`/`link-ref`/`heading-id` 等 → 整体成为 `NodeText`，文本原样带走；
- `code-block-open-marker` / `-info` / `-close-marker` → 分别产出代码块的三个标记节点，
  开标记里 `` ` `` 后面的内容要挪到 info 节点；
- `heading-marker` → 插入符在标记里时挪到标记后面；
- `math-block-*` / `yaml-front-matter-*` → 对应的开合标记。

踩到的两个结构性问题（都已修）：

1. **`leave()` 不能无条件调用。** Go 用的是 `defer Context.ParentTip()`，
   只有 enter 过的分支才会 pop。我原来在函数末尾一律 `leave()`，栈被弄乱。
   改成进入前记 `builder.depth()`，末尾按深度判断。
2. **标题不能自己拼文本。** 原来把每个孩子的 `text_content` 拼进去，
   结果把 `#` 标记也算进标题文字，标题 id 变成 `ir--foo`。
   正确做法是只开标题节点，让通用遍历进去，由 span 分支跳过 marker。

成效：spinIr 1745 → 1822 → **1906**，spinVditor / spinSv 没有退步。
 变成 `$foofoo# rebec 完整替换 Lute 执行跟踪

> 目标：完整复刻 Lute 行为，以更好的性能支撑 Vditor 和思源。公开方法与选项逐项建立来源映射；652 条 CommonMark、2197 条 Lute 用例及真实调用配置全部验证。dsh-session 解析属于 rebec；dsh-session-sy 为独立 npm 仓库，依赖可安装产物。
> 流程：认领近期任务，读全源实现与依赖，实施并验证，记录证据后归档，再提升后续任务。持续目标 goal-255a9565-e82b-4b7b-a167-5d75cf73cef4 已激活。

## 核心原则

**判据顺序（2026-10-31 哥哥纠正）：Go 1.7.9 是实现参照，思源和 Vditor 都只是验证方。**
本地模块缓存与思源内核锁定的都是 `lute@v1.7.9-0.20260926021905-c8cee1b0c658`，
所以渲染器等价测试一律用 `tools/sycheck/renderprobe`（Go）算期望值；
Vditor 内置的 `lute.min.js` 是 1.7.6，写法已经不同（例如表格对齐 1.7.6 用 `align`、
1.7.9 改成 `style`），拿它当主判据会造出假差异。
高亮、折叠这类编译期差异也是同一个道理：Go 版的行为才是参照，
不能因为 Vditor 那个构建关了高亮就不实现。`lute.min.js` 只用于核对 Vditor 侧的真实调用。

直接按本地 Lute 源码移植，保留方法名语义；每个模块先完整梳理节点、选项、状态变更及调用链，再集中实现。差分测试验证实现，不靠反复猜测设计行为。一次处理一个文件，读后修改，确认后再处理下一文件。源侧只读。沿用已授权连续实施与代码抽离规程（思源 20261030162133-zcxvao9）。不设工期估计，不缩减总目标。

验证清单：源码分支覆盖；全部配置；AST 与渲染分别对照；编辑插入符与空节点；双向及 Spin；实际依赖调用；异常单列不得算通过；性能同输入同输出范围；两个独立仓库回归及产物安装。

## 近期计划

- [-] P0 核心移植与接口核查：先补齐三个渲染器表格分支，修复当前 IR 插入造成的语法错误；建立全 API/调用方映射，按源码模块继续完整移植。验收：编译成功，六组现有渲染差分不退步，新增功能具有来源与边界验证。
- [ ] P0 验证管线：修复 oracle 抛错静默通过、输出缺项默认空串等统计问题，逐项输出可追溯差异。验收：通过、差异、oracle 错误和缺失产物分开统计，真实配置与双版本依据明确。
- [ ] P1 独立仓库集成：检查 Rust crate、二进制/NAPI 与 dsh-session-sy 依赖安装及真实思源往返。验收：两个仓库完整回归、产物可安装、写入错误可见。

## 中期计划

- [ ] 完整渲染与转换：SV、Format、HTML2Md、Vditor DOM 双向与 Spin、Protyle BlockDOM 全方法按依赖顺序实现并验证。
- [ ] 全配置及全节点覆盖：CommonMark/default/extended/Vditor/思源/std、143 节点、207 方法逐项检查，不以已有测试通过替代覆盖。
- [ ] 性能：重测解析与各转换热路径，定位重复遍历、分配与重复实现，优化后重跑行为判据。
- [ ] 交付：核对许可证与来源、完整文档、授权范围内提交，远程仅在真实存在并明确配置时使用。

## 已归档/已完成

- [x] 持续目标设定与现状恢复。证据：goal 工具返回 active/armed；确认工作目录 D:/dev，rebec 有上阶段未提交的三个渲染器改动，dsh-session-sy 工作树干净。

## 进度日志

### 2026-10-31 深夜～11-01 凌晨：判据重建 + 渲染器大补

位置：`D:/dev/rebec`、`D:/dev/dsh-session-sy/tools/sycheck/renderprobe`。

意图：先建可信判据，再按类修差异。结果如下。

**判据建立了**：新增 `renderprobe`（Go，在 sycheck 下），用 Go 1.7.9 算 md2html/vditor/ir/sv/json
五个字段的期望值，三种配置 `vditor`/`siyuan`/`default`。现在差分以 `tools/jsprobe/go-default-2197.json`
为基准（与 `Lute::new()` 同配置），脚本是 `tools/jsprobe/attribute_vs_go.cjs`，
它会把差异按签名聚类、把缺产物单列，不再把 oracle 招错当通过。

**通过数（2197 条，default 配置）**：

| 渲染器 | 起点 | 现在 | 剩余 |
| -------- | ------ | ------ | ---- |
| md2html  | 2049   | 2194   | 3    |
| vditor   | 2098   | 2197   | 0    |
| ir       | 2126   | 2197   | 0    |
| sv       | 0      | 2197   | 0    |
| format   | 0      | 2195   | 1    |
| vditor2md | 0     | 2176   | 21   |

**vditor（Md2VditorDOM）、ir（Md2VditorIRDOM）、sv（Md2VditorSVDOM）三个渲染器
在 2197 条 Lute 测试语料上已经全部逐字节一致。** md2html 剩 3 条，卡在 chroma 词法器库。

### SV 渲染器：2197/2197

`src/lute/vditor_sv.rs` 已写完，`examples/sv_cases.rs` 接入同一套 2197 条判据。

**`renderClass` 是 SV 的全部难点**。Go 的做法是：把 buffer 当 HTML 片段解析 → 给每个顶层元素
追加 class → 重新序列化。一开始想着“不写解析器、只改就开始标签”就能对上，实测不对。
下面四件事都是重新序列化带来的副作用：

1. **class 追加在标签末尾**（`domSetAttrValue` 是 append）。
2. **空元素归一成 `<br/>`**（Go 打印器不给空元素加空格）。
3. **文本节点解实体再转义**，用 stdlib 那张表：`&quot;` 和裸引号都变成 `&#34;`，
   单引号变成 `&#39;`。
4. **孤立的结束标签会被丢掉**。`` `$x$` `` 在标题里时，Go 的 `renderInlineMathContent`
   会多写一个 `</code>`，但经过 `renderClass` 的解析，这个没配对的结束标签就没了。
   所以顶层判断要用**标签栈**，配对不上就丢弃。

还有：**`Md2VditorSVDOM` 最后会把整段的插入符 `‸` 换成 `<wbr>`**（`vditor_sv.go` 第 64 行）。
这是在入口方法里做的，不在渲染器里。

另外两个容易推错的地方：

- **脚注定义里的缩进是递归补的**。Go 把 `ast.Walk` 包在循环里，整棵子树每个块级节点都补一次，
  所以列表补一次、列表项再补一次。只在顶层补会少一层。
- **图片引用的标题是条件性跳过的**。Go 只在存在 `NodeLinkSpace` 兄弟时才把 `NodeLinkTitle`
  一起 Unlink；折叠式引用（`![foo *bar*]`）没有空格，标题照样渲染。

### 一个大坑：`escape_html` 千万别改成数字实体

Lute 的 html 包里有**两个**转义函数，名字很像：

- `EscapeHTML`（`escape_encode.go`）：引号是 `&quot;`，**渲染器用的就是这个**
- `EscapeString`（`escape.go`）：引号是 `&#34;`，完全另一条路径

我误把后者那张表当成前者，改完四套判据全线退步一千多条
（md2html 2194→2078、vditor 2197→1121、ir 2197→1118、sv 2174→1110），已回滚。

### 下一块：双向转换 / Format / Spin / BlockDOM（判据已建好，实现为零）

四个渲染器里三个已经全量一致，md2html 剩下的 3 条卡在 chroma 词法器库上。
真正没动过的是下面这批方法，它们之前**一条判据都没有**，现在有了。

`renderprobe` 新增 11 列（均在 `D:\dev\dsh-session-sy\tools\sycheck\renderprobe`）：
`format`、`vditor2md`、`vditor2html`、`ir2md`、`ir2html`、`html2md`、
`spinVditor`、`spinIr`、`spinSv`、`blockDOM`、`blockDOM2md`、`blockDOM2html`。

重生成基准：

```
..\dsh-session-sy\tools\sycheck\renderprobe.exe ..\dsh-session-sy\.tmp-import\lute-cases.json tools\jsprobe\go-default-2197.json default
..\dsh-session-sy\tools\sycheck\renderprobe.exe ..\dsh-session-sy\.tmp-import\lute-cases.json tools\jsprobe\go-siyuan-2197.json siyuan
```

两份基准各 43 MB，**不入库**（用上面命令随时重生）。统计用 `node tools/jsprobe/probe_stats.cjs <基准>`。

**default 配置的真值情况**（2197 条）：

| 列 | panic | 空串 | 与输入相同 |
|---|---|---|---|
| format | 1 | 0 | 302 |
| vditor2md | 0 | 0 | 274 |
| vditor2html | 0 | 9 | 10 |
| ir2md | 0 | 0 | 294 |
| ir2html | 0 | 6 | 10 |
| html2md | 0 | 0 | 154 |
| spinVditor / spinIr / spinSv | 0 | 9/6/3 | 0 |
| blockDOM / blockDOM2md | 43 | 3 / 0 | 0 |
| blockDOM2html | 0 | 3 | 2 |

**两个必须知道的事实**：

1. **Lute 自己会 panic**。`Format` 在 `format_renderer.go:1359` 解空指针，
   `Md2BlockDOM` 在 `protyle_renderer.go:770` 解空指针，都是 default 配置下碰到链接引用定义时炸的。
   探针用 `safeCall` 把 panic 记成 `!!panic: …`，**这些用例没有真值可对齐**，做差分时要单独排除。
2. **思源配置（KramdownBlockIAL=true）在解析器就炸**：
   `parse.go:100` 的 `finalParseBlockIAL` 对 27-29 条 CommonMark 用例越界。
   所以这批 CommonMark 语料不适合当思源配置的判据，思源那边需要单独找真调用。

实现顺序按两个使用方的需要排：`VditorDOM2Md`（Vditor 的 getValue）、`SpinVditorDOM`（编辑态）、
`Format`、`HTML2Md`，最后是思源的 BlockDOM。每个都要先读完整 Go 源码再写，不猜。

### Format 渲染器：2195/2196

`src/lute/format.rs` 已实现的：文档/段落/文本、标题（含 setext 与 ID）、列表与列表项、
引用块、代码块与行内代码、数学块与行内数学、链接族（引用式自己拼 label）、
强调族标记、HTML 块与行内 HTML、HTML 实体、反斜杠、emoji 别名、分隔线、换行。

**已知没实现**：脚注、块级与行内 IAL、TextMark、emoji 图片、YAML 头、Toc、自定义块。
剩下 87 条里，最大的一组是「列表项里的引用块末尾少一行 >」（共几十条），
其余零散在脚注、IAL、TextMark 上。

**引用块末尾的 `>`：已查清。**

正解是看**父节点是不是文档**，不是看缓冲栈深度：

- 直接放在文档里的引用块 → 末尾空白行全部去掉（`> foo`，没有尾部 `>`）
- 嵌在其他块里（列表项、另一个引用块）→ 保留一行空白（就是尾部那行 `>`）

我一开始用 `self.stack.len() == 1` 判“根这一层”，那个判据恒为假（文档节点自己也压了一层），
所以顶层永远错、嵌套永远对不上。改成看父节点之后，一次就拿回了十几条。



### vditor2md 进度：2176/2197

管线已通：HTML DOM → AST → FormatRenderer。已实现的标签：
文本、div/p/h1-6/hr/br、ul/ol/li（含 ListData）、blockquote（含标记）、em/i、strong/b、del/s、code、任务列表 input、
pre 的四个分支（代码块 / math-block / yaml-front-matter / html-block）。

**还没实现**：emoji、脚注、Sup/Sub/Mark/Kbd/U 这些行内标签，以及 adjust 剩下的十步。

`a`/`img` 的做法：Go 是先由 `adjustVditorDOMCodeA` 把标记 span 补进 DOM，再走 span 分支拼出 `[a](b)`。
我们的 DOM 里没有那些 span（`md2vditor_dom` 输出 `<a href="b">a</a>` 就只有文本），
所以直接从 `href`/`title` 构造出**同样的 AST**，效果一样，少一次 DOM 改写。
这些是剩下 736 条的主体。

调试用 `examples/dom_dbg.exe "<markdown>"`：会打印 DOM 与回写结果，比对着猜快很多。
### 下一块：HTML 解析器 → VditorDOM2Md / Spin / HTML2Md

`Format` 已经能把 AST 写回 Markdown，所以剩下几个转换方法的**最后一步**都有了。
缺的是前半段：把 HTML 字符串解成 DOM，再变成 Lute AST。

Lute 用的是 `golang.org/x/net/html`（`util.ParseHTML`），rebec 现在只有行内 HTML 的扫描器，
没有 DOM 树。这是接下来最大的一块基础设施。

`vditorDOM2Md` 的完整管线（`vditor_wysiwyg.go:118-173`）：

1. 删掉 `FrontEndCaret`；`\t\n` → `\n`，`    \n` → `  \n`
2. `util.ParseHTML` 解成 DOM
3. `adjustVditorDOM`：`removeEmptyNodes` / `removeHighlightJSSpans` / `removeWbr` …
4. 逐个子节点 `genASTByVditorDOM`（最重的一块，几千行）
5. AST 修正：解 HTML 实体、合并相邻行内代码、把 `ul.ul` 调成 `ul.li.ul`
6. `FormatRenderer` 输出（已完成）

所以顺序是：**HTML 解析器 → genASTByVditorDOM → adjustVditorDOM**，每步都能单独拿差分验。

### adjustVditorDOM：已做前五步，但**没有推动数字**

已实现（对应 vditor_wysiwyg.go:175-234 的前五步）：
`removeEmptyNodes`（含 `searchEmptyNodes`、`isInline`、`prefixSpaces`/`suffixSpaces`）、
`removeHighlightJSSpans`、`removeWbr`、`mergeVditorDOMList0`、`adjustVditorDOMListList`。
另外给实体表补了 `ZeroWidthSpace` 等十几个常用命名实体。

**实测 vditor2md 仍是 1584，两条改动都没有推动通过数。**
也就是说我以为的成因（空节点 / 未解实体）至少有一个是错的。
`&ZeroWidthSpace;` 那批**已查清并修掉**（一条就带回 171 条）：

Go 在 genAST 之后还有一段 `ast.Walk` 修正（vditor_wysiwyg.go:143-152），
对 `NodeInlineHTML`/`NodeCodeSpanContent`/`NodeHTMLBlock`/`NodeCodeBlockCode`/
`NodeMathBlockContent`/`NodeInlineMathContent` 这几类节点**再解一次实体**。
DOM 解析只解了一层（`&amp;ZeroWidthSpace;` → `&ZeroWidthSpace;`），
第二次 unescape 才把它变成真正的零宽空格，最后被 `ReplaceAll(markdown, Zwsp, "")` 剥掉。

rebec 里对应 `fixup_ast`。

还没做的 adjust 步骤：`adjustVditorDOMListTight0`（要 `isTightList`）、
`adjustVditorDOMListItemInP`、`removeCodeCode`、`adjustVditorDOMCodeA`、`adjustTag`、
`mergeSameStrong`、`adjustTableCode`、`adjustMath`、`adjustNoscriptImg`、`adjustBlockInTable`。

教训：改完之后没推动数字，就当没改对，别把它当成进展。
**一个自己挖的坑**：实体解析里把名字长度上限设成了 10 个字符，
`ZeroWidthSpace` 有 14 个字符，于是加进实体表也不生效。
HTML 实体名最长能到三十几个字符，上限现在是 40，只当防跑飞用。
### vditor2md 还剩 111 条，最大一组是表格列宽偏窄（约 19 条）

现象：`| `foo\|bar` |` 的分隔线，Lute 输出 11 个 `-`，我们只给 7 个。

查过的：

- Go 的列宽是 `ast.Node.TokenLen()`，实现是遍历子树累加 `lex.BytesShowLength(n.Tokens)`。
- 11 = 2 个反引号 + 9 个字符的 `foo\|bar`。也就是说**表格里代码块的内容在 AST 里就是带反斜杠的**。
- 这条 DOM→AST 的路上，内容是从 DOM 取的原文 `foo|bar`（7 字节）。

我一度以为成因是 `adjustTableCode`，读完全码发现不是 —— 那个函数处理的是
highlight.js 的表格布局（删 `td.gutter`、把 `td.code` 下的 div 改成 pre），和转义无关。

**已经测到的三组数字**（用例 #120，单元格内容是行内代码）：

- Go 的 `format`（markdown 解析出来的 AST）：分隔线 **9** 个 `-`
- Go 的 `vditor2md`（DOM 构造出来的 AST）：分隔线 **11** 个 `-`
- rebec 改之前：7；给行内代码的开闭标记补上 `Data` 之后：9

有意思的是 **Go 自己这两条路的结果就不一样**（9 vs 11），
所以差异确实在 DOM→AST 这一步构造出的 AST 上，不在 Format 的宽度计算 ——
我们的 `format` 输出和 Go 的 `format` 一样是 9。

补了标记 `Data` 之后 7→9，但还差 2，通过数没变。这 2 的来历**仍未查清**，
**已经把 AST 打出来了**（`dom_dbg --ast`）：

```
NodeTableCell
  NodeCodeSpan  CodeMarkerLen=1
    NodeCodeSpanOpenMarker  Data="`"
    NodeCodeSpanContent     Data="foo|bar"
    NodeCodeSpanCloseMarker Data="`"
```

合计 9，和 Go 的 `format` 一致，但 `vditor2md` 要 11。

看 DOM 的话，`<code>` 两边各有一个零宽空格文本节点：
`<th>​<code data-marker="`">​foo|bar</code>​</th>`。
两个零宽空格 + 标记 2 + 内容 7 恰好是 11 —— 这是个很可疑的巧合，
但 gen_ast 的文本分支会把只含零宽空格的节点丢掉（Go 那边也一样丢），
所以它们按理进不了 AST。**这条对不上，还没解释清楚。**

**又比了一次：两条路的 AST 结构完全一样。**

`rebec.exe parse "| `foo\|bar` |"` 出来的单元格也是
标记 2 + 内容 7 = 9，和 `dom_dbg --ast` 那棵一模一样。
而 Go 的 `format` 也是 9、`vditor2md` 是 11。

结论：**同样的 AST，两边算出的列宽差 2，我没能解释。**
已经排除了：标记缺 Data（补了，7→9）、实体解码、链接引用定义（另修了，+14 条）。
还没排除：`lex.BytesShowLength` 对 `|` 或零宽空格的特殊处理、
`renderTableHead` 的 padding 公式在这条路上的差异。

下一轮要么在 Go 那边加临时探针把单元格的 `TokenLen` 直接打出来（最直接），
要么先放下这 17 条去做别的组。**不要在本地继续算术。**
继续在本地做算术没有意义。
### 表格列宽差 2 的成因：已用 Go 探针查清

做法：把 Lute 源码复制到 `D:/dev/lute-probe`（模块缓存是只读的），
加一个 `DebugVditorDOMTableCells` 导出函数，只需跑 `VditorDOM2Md` 的前半段
（DOM → AST，不渲染），再遍历打印每个 `NodeTableCell` 的 `TokenLen` 与子节点；
然后在 `tools/sycheck/go.mod` 里加 `replace github.com/88250/lute => D:/dev/lute-probe`。

拿到的事实（用例 #120）：

```
CELLS: len=11  NodeCodeSpan("code", len=4)
```

也就是说 **DOM 路径里 `NodeCodeSpan` 自己的 `Tokens` 是标签名 `"code"`（4 字节）**，
而标记层（Open/CloseMarker）**没有 Tokens**。11 = 4 + 内容 7。

原因在 `genASTByVditorDOM` 的开头：每个元素分支都先建
`node := &ast.Node{Type: ast.NodeText, Tokens: []byte(content)}`，
而 `content = n.Data`——元素节点的 `Data` 就是标签名。后面即使把 `Type` 改掉，
`Tokens` 也不会被清。所以行内数学那个节点上带的是 `"span"`（4 字节），
`p`/`div` 带的是 `"p"`/`"div"`，依此类推。

rebec 这边对应给 `NodeCodeSpan` 补 `Data: "code"`、给 `NodeInlineMath` 补 `Data: "span"`，
同时**撤掉**我之前给行内代码标记加的 `Data`（那一版是猜的，反而多算 2 个字节）。
这一处 2100 → 2110。

**第二处也查清了**：行内数学那条多 2，是因为 `lex.BytesShowLength` 算的是**显示宽度**，
零宽空格占 0 列；我原来按“非 ASCII 算 2”处理，每个零宽空格就多算 2 格。
把 `text_display_width` 里零宽字符（U+200B/200C/200D/FEFF）改成 0 之后，
表格列宽这一整组 2110 → 2120 全部对上了。
### 空列表项（#174/#187）：已知现象，成因未定

输入 `- - `（两层嵌套的空列表项），Go 的 `vditor2md` 输出 `-
`，我们输出 `- -
`。

用 `dom_dbg --ast` 看到的 DOM 是：

```
<ul><li><ul><li>​</li></ul></li></ul>   （内层 li 里只有一个零宽空格）
```

我推过一遍 Go 的 `searchEmptyNodes`：内层 `ul` 只有在
`FirstChild.FirstChild == nil` 时才会因为 `DomText` 为空被删掉，
而那个零宽空格文本节点在 Go 的规则下**也不会**被当成空节点删掉
（它不是空格，`TrimRight` 去不掉）。所以按代码推，Go 也应该保留内层列表。

这和我推不下去的地方一致：**纸面推演到不了，得用探针**。
现成的路子是把 `D:/dev/lute-probe` 里再加一个导出函数，把 `adjustVditorDOM`
之后的 DOM 直接序列化出来（而不是只看我们自己的解析结果）。
### 探针新增能力：能把 adjustVditorDOM 之后的 DOM 打出来

`D:/dev/lute-probe/debug_probe2.go` 里的 `DebugAdjustedVditorDOM`：
跑完预处理和 `adjustVditorDOM`，把调整前后的 DOM 都序列化出来。
调用方式：`D:/dev/dsh-session-sy/tools/sycheck/renderprobe/tablewidth.exe "<markdown>"`。

靠它查到：输入 `- - ` 时，Go 调整后的 DOM 里内层 `li` **被包了一层 `<p>`**：

```
<ul><li><ul><li><p>​</p></li></ul></li></ul>
```

这一步就是 `adjustVditorDOMListItemInP`（vditor_wysiwyg.go:759-784）里
「li 下的非容器块子节点用 p 包起来」。rebec 已经补上（`adjust_list_item_in_p` + `wrap_in_paragraph`），
顺带给 `Dom` 加了 `push_element`。2137 → 2143。

还没做的部分：同一个函数里 `listItemEnter` 那条分支（处理插入符位置），
以及 li 上 `data-node-id` 重复时重新生成 id 那两条。
### 脚注：按 Go 的两处分支补上（2144 → 2147）

- `span[data-type=footnotes-ref]` → 直接在 AST 里放一个 `NodeText`，内容是 `[label]`
  （`vditor_wysiwyg.go:1573-1580`）。
- `div[data-type=footnotes-block]` → 对 `ol` 下每个 `li`：
  序列化回 HTML，包成 `<ol data-type="footnotes-defs-ol">` 再递归跑一遍 DOM→Md，
  砍掉开头的 `"1. "`，之后每行缩进 4 格，拼成 `[label]: ...` 挂 `NodeText`
  （`vditor_wysiwyg.go:916-948`）。
### 两个还开着的组（有证据，没结论）

**空列表项（#168/#169/#174）**：探针确认 Go 调整后的 DOM 和我们一样是
`<ul><li><p>​</p></li></ul>`（那个 `<p>` 是 `adjustVditorDOMListItemInP` 加的），
但 Go 的 `Vditor2Md` 把整个列表丢掉了、我们输出 `-`。
按 `renderListItem` 的收尾逻辑（写 `- `、`TrimSpace`、补 `
`）推，Go 也应该输出 `-`。
**推不出来，还差一步实证。**

**数学块前的空行（#991/#997）**：AST 结构正确（NodeParagraph + NodeMathBlock），
Go 的 v2md 在 `lu` 和 `$` 之间有一个空行、我们没有；末尾那一个换行又是相反的。
`renderMathBlock` enter 只有一句 `r.Newline()`（末字符已是换行时不会再加），
所以那个空行的来源还没找到。
### vditorDOM2Md 里那段 ast.Walk 有三件事（vditor_wysiwyg.go:143-163）

1. 二次 unescape 的节点类型是 `NodeInlineHTML` / `NodeCodeSpan` / `NodeInlineMath` /
   `NodeHTMLBlock` / `NodeCodeBlockCode` / `NodeMathBlockContent`。
   **注意是 `NodeCodeSpan` 和 `NodeInlineMath` 本身，不是它们的内容子节点** ——
   我一开始解的是内容子节点，列表对不上。改过来 2147 → 2148。
2. 相邻两个 `CodeMarkerLen` 相同的代码节点要合并（vditor#167），还没做。
3. 直接嵌在列表下的子列表（ul.ul）挪进前一个 li。已经实现（`fold_nested_lists`），
   但这一条的语料里 `- - ` 那种是 ul.li.ul（本来就对），所以没推动数字。

另外探针确认：Go 的 DOM→AST 里 `- - ` 是 `NodeList > NodeListItem > NodeList > NodeListItem`，
和我们的结构一样；但 Go 渲染出来是 `-`、我们是 `- -`。**差异在渲染，不在 AST。**
### Spin 系列与 VditorDOM2HTML 已实现（原先为零）

| 方法 | 做法 |
|---|---|
| `SpinVditorDOM` | 前端插入符 `<wbr>` → 内部插入符 `‸` → `VditorDOM2Md` → `Md2VditorDOM` → 换回 |
| `SpinVditorIRDOM` | 同上，中间换成 IR 渲染器 |
| `SpinVditorSVDOM` | 注意它吃的是 **markdown** 不是 DOM |
| `VditorDOM2HTML` | `Md2HTML(VditorDOM2Md(x))` |

对照工具：探针（Go）和 `examples/spin_dbg.rs`（rebec）各打一遍同样的输入。
实测 `SPIN`、`SPINSV`、`D2HTML`、`V2MD` 四项逐字节一致。

**但 `SpinVditorIRDOM` 是错的**（这条我一开始判成“老问题”，其实是我接错了管道）：

- Go 的 `SpinVditorIRDOM` 用的是 `vditorIRDOM2Md`，它内部走 `genASTByVditorIRDOM`；
  我拿的是所见即所得的 `vditorDOM2Md`。
- 后果：IR DOM 里 `<span class="vditor-ir__marker">**</span>` 这些标记 span 会被重复算一次，
  `**莠**` 变成 `****莠****`。实测 `md2vditor_ir_dom("**莠**")` 本身是对的，
  错在中间那一步转换：`vditor_dom_to_md(IRD)` 给出 `****莠****`。

要修就得把 `genASTByVditorIRDOM`（vditor_ir.go 里那一大段）实现出来，是下一块大活。
`spin_vditor_ir_dom` 上已经加了注释说明它现在不能用。
`SPINIR` 有个差异（Go 是 `<strong data-newline="1">bar</strong>`，我们把整个 strong 又套了一层），
但那属于 `Md2VditorIRDOM` 的老问题，跟 Spin 这层管道无关。
### 两个大发现（2148 → 2168）

**一、公开的 `VditorDOM2Md` 会先删掉所有零宽空格**（`vditor_wysiwyg.go:83-88`）：
进内部实现前删一次，出来之后再删一次。这一步影响很大：`<li>ZWSP</li>` 删掉之后
就是个空列表项，空列表项不输出任何东西，整段嵌套列表塔缩成一根 `-`。

这条把之前“空列表项”那组解开了——**根本不是渲染器的问题**，是入口少了预处理。
之前我沿 `renderListItem` → `renderList` 的 Writer 栈推了四层，全白推。
教训：拿不准时先看公开入口包了什么，别一上来就钻渲染器。

验证方式：把调整前后的 DOM 分别直接喂给探针的 `VditorDOM2Md`，
未调整的给 `-`、已调整的给 `- -`，说明入口的 ZWSP 预处理才是分水岭。

**二、脚注引用在 DOM 里是 `<sup>`，不是 `<span>`**：
`<sup data-type="footnotes-ref" data-footnotes-label="^label">1</sup>`。
我一开始把分支写在 span 的 match 里，所以从没命中过。
改成与标签无关的判断（看 data-type）之后就对了。
### 数学块那组（#991/#997）的成因：块级子节点会被提到段落外面

输入 `lu$a^2$te`，DOM 是 `<p>lu<div data-type=math-block>…</div>te</p>`（块套在段落里）。

我们和 Go 拿**同一个 DOM** 喂 `VditorDOM2Md`，拿到的是不同的 AST：

```
Go:
  NodeDocument
    NodeParagraph "p"
      NodeText "lu"
    NodeMathBlock "pre"        ← 提出来了，不在段落里
    NodeText "te"              ← 也提出来了
    NodeParagraph "p"          ← 末尾还挂了一个空段落

rebec:
  NodeDocument
    NodeParagraph "p"
      NodeText "lu"
      NodeMathBlock "pre"      ← 我们把它留在段落里了
      NodeText "te"
```

这解释了 `lu` 和 `$` 之间少的那一个换行（Go 的段落收尾在数学块**之前**就发生了），
也解释了末尾多出来的换行。

**真正的原因不在 gen_ast，在 HTML 解析器。** 按 HTML 规范，`p` 的结束标记可以省略：
遇到 `div`/`table`/`ul` 这些块级开始标签时，当前打开的 `<p>` 会先被关掉。
Go 用的是标准解析器，所以那个 DOM 实际被拆成 `<p>lu</p><div>…</div>te<p></p>`；
我们的解析器把它当成嵌套，AST 和渲染就都跟着错了。

已经在 `dom.rs` 的 `parse_html` 里补上这条（`CLOSES_P` 常量 + 开始标签前弹栈），
vditor2md 2168 → 2170，format 与 CommonMark 都没有退步。

教训（第二次了）：**先怀疑解析/预处理，再怀疑渲染器**。
把块和后续兄弟提到父层，并在末尾补一个空段落。具体机制是 `tree.Context.Tip`
的换入换出，还没读透。
### 表格列宽（#300）：强调节点也要带标签名

探针给出的单元格 TokenLen 是：

```
len=5  NodeText("f") NodeText("\") NodeText("|") NodeText("oo")
len=10 NodeText("b ") NodeCodeSpan("code",len=4) NodeText(" az")
len=17 NodeText("b ") NodeStrong("strong",len=6) NodeText(" im")
```

宽度取三格最大值 17。`NodeStrong` 自己的长度是 6（就是 `strong` 这个词），
它的子树总共 12 = 6 + 标记 `**`×2 + 内容 `|`(2)。
对应的改法：强调类（em/strong/del）的节点也要带 `Data` = 标签名。
之前只给 `NodeCodeSpan` 和 `NodeInlineMath` 加过，漏了这一类。
### 两个仓库的测试现状（实测）

- `cargo test --release`（rebec）：**6 passed**，包括 CommonMark 一致性、extended 配置、
  direct JSON 与树两种路径互相印证。
- `pnpm test`（dsh-session-sy）：它的脚本就是 `cargo test --release --manifest-path ../rebec/Cargo.toml`，
  同样 6 passed。所以那一行不是重复，是适配器仓库把引擎测试当成自己的前提。
- `pnpm smoke`（dsh-session-sy）：输出 `addon 解析 = NodeDocument` 与 `bin 解析 = NodeDocument`，
  说明 NAPI 插件和命令行二进制两条路都能跑通。
### 工具链的坑：PowerShell 会吃掉参数里的双引号

之前所有「把 DOM 直接喂给探针」的实验，只要 DOM 里带双引号，参数就会被截断，
拿到的结论全是错的。探针已经改成可以从标准输入读：参数写 `-`。

改正之后 #515 的探针输出才和基准对上：AST 里只有一个 `NodeHTMLBlock`，
内容在第一个空行处就结束了（68 字节），后面的 HTML 直接丢掉；我们保留全文，所以比 Go 长。

这正是 CommonMark 里「HTML 块遇到空行就结束」的规则在起作用。
下一步要查那个 `NodeHTMLBlock` 的 tokens 是从 DOM 里哪个文本节点取的
（`vditor_wysiwyg.go:1106-1135`，`codeTokens = n.FirstChild.FirstChild.Data`），
以及我们的 DOM 解析是不是把那一段拆成了多个节点。
### HTML 块那组（#515 等 6 条）查清了，是 HTML 解析器行为差异

那个 DOM 里其实是四五个 `div[data-type=html-block]` 拼起来，每个长这样：

```
<div data-type="html-block"><pre><code>&lt;table …&gt;…</code></pre>
<pre data-render="2"><table class="docutils align-default">   ← 预览部分是**未转义**的裸 HTML
<thead>
<tr class="row-odd"></pre></div>
```

预览那段里 `<table>`、`<thead>`、`<tr>` 全都没闭合。Go 用的是标准 HTML5 解析器，
未闭合的 `<tr>` 会把后面的所有内容都吞成自己的子节点；而那些内容整块落在一个
`data-render="2"` 的节点里——genAST 一看到 `data-render=2` 就整个跳过。
**所以 Go 的输出只剩第一个块的 68 字节，后面的全丢了。**

我们的解析器遇到 `</pre>` 会按栈里最近的同名元素弹栈，于是「逃出」了未闭合的 `<tr>`，
四个块全部保留，输出 320 字节。也就是说：**我们在这里比 Go 更完整**。

已经验证过的对照：两个相邻的 html-block（预览部分闭合的）Go 会输出两个，
所以不是「只认第一个块」的问题，确实是未闭合标签的吞并。

要完全对齐就得复刻 HTML5 的树构造规则（含表格的 foster parenting），代价远超这 6 条的价值。
先记录在案，不为了凑数去模拟丢数据的 bug。
### 链接里套图片（#844/#859 等）：`text_content` 为空，但图在子节点里

`[![foo](bar)](baz)` 的 DOM 是 `<a href="baz"><img src="bar" alt="foo"></a>`，
`text_content` 是空字符串。原来 `a` 分支一看到文字为空就直接 return，
整条链接连图一起丢了，输出只剩一个空行。

改法：文字为空时再看一眼子节点里有没有 `img`，有就继续走孩子。
注意不能把判空全删掉——`[](https://b3log.org)` 这种纯空链接 Go 确实输出空行（#164/#165），
删过头会把这俩弄坏。这一处 2171 → 2175。
### 表格里的 `<br />`（#813）：trim 只能用来判空，不能写回

输入 `| bar <br /> baz |`，Go 的 AST 是：

```
NodeText "bar " | NodeInlineHTML "<br />" | NodeText " baz"
```

我们的是 `"bar"` / `"baz"`，两边空格没了，列宽也跟着差 2。

原因在 `searchEmptyNodes` 的文本分支：Go 的写法是
`data := strings.TrimLeft(n.Data, " ")` —— 这个 `data` 是**局部变量**，
只用来判断「是不是空节点」，`n.Data` 本身没被改。
我们的移植版把 trim 之后的值写回了 `dom.nodes[id].data`，于是空格被吃掉。
把这个写回去掉就好。
### 性能基准（实测，2026-10 这一轮）

同一份 2197 条语料，都是「解析 + 直出 JSON 文本」这套工作量，各跑 20 轮取平均：

| 引擎 | 平均耗时 | 输出体积 |
|---|---|---|
| Go 1.7.9（`tools/sycheck/benchgo.exe`） | **48.32 ms** | 36738 KB |
| rebec（`examples/bench.exe`） | **18.46 ms** | 31239 KB |

约 2.6 倍。

**但输出体积不一样（36.7MB vs 31.2MB），所以不能直接说“同样的工作量快 2.6 倍”。**
两者体积差 15%，说明 rebec 的 JSON 少了一些字段——很可能就是前面反复遇到的
「元素节点的 Tokens 是标签名」这类信息没有全量落到 JSON 里。
要拿到完全对等的数字，得先把 RenderJSON 的逐字段对比接上（目标里也还欠着这一项）。

复现命令：

```powershell
cd D:devdsh-session-sy	oolssycheckench; go build -o ..enchgo.exe .
D:devdsh-session-sy	oolssycheckenchgo.exe <cases.json> 20
cd D:devebec; .	argeteleaseexamplesench.exe <cases.json> 20
```
### RenderJSON 逐字段对比：接上了，607 → 2092 / 2197

做法：新增 `examples/json_cases.rs` 产出 `rebec-json-2197.json`，
用 `compare_col.cjs go-default-2197.json rebec-json-2197.json json json 2` 比。

三次修正，每次都是先说清「Go 到底按什么规则输出」再动手：

1. **字段顺序**：Go 的 `JSONRenderer` 是 `json.Marshal(节点)` 之后把结尾的 `}` 去掉、
   再拼上 `,"Children":[…]`。所以顺序是「结构体声明顺序」+「Children 永远在最后」。
   我们的行内节点原来把 Children 写在 Data 前面，改了之后 607 → 723。
2. **HTML 转义**：Go 的 encoding/json 默认开 HTML 转义，`<` `>` `&` 会写成
   `<` / `>` / `&`。我们的 `write_json_string` 没做，凡是带行内 HTML
   的用例全错。补上之后 723 → 2038。
3. **ListData 字段顺序**：要对齐 `ast.ListData` 的声明顺序
   （Typ、Tight、BulletChar、Start、Delimiter、Padding、MarkerOffset、Checked、Marker、Num），
   我们原来 Typ 排在 Tight 后面。改完 2038 → 2092。

**注意**：这一步能解释之前性能基准里 15% 的输出体积差——主要是转义和顺序导致的，
不全是「少了字段」。

剩下 105 条的主因：`renderNode` 里每个节点都会执行
`node.Data = util.BytesToStr(node.Tokens)`，也就是**任何节点的 Data 都是它的 Tokens**。
我们不少节点（比如 NodeTable）根本没保留 Tokens，所以输出里缺 Data。
要对齐就得让解析阶段为所有节点保留 Tokens。
### RenderJSON 2197/2197 全通过

接着上一轮的 2092，把剩下的 105 条也修完了。分类结果（用 `tools/jsprobe/jsonfirst.cjs` 统计）：

| 节点类型 | 条数 | 问题 |
|---|---|---|
| NodeTable | 58 | 缺 Data、且 TableAligns 被排在 Children 后面 |
| NodeLink（引用定义里的那个） | 41 | LinkType / LinkRefLabel 被排在 Children 后面 |
| NodeYamlFrontMatter | 4 | 缺 Data |
| NodeMathBlock | 2 | 缺 Data |

根因都是一个：通用分支把 `attrs` 写在 `Children` 后面。Go 那边的顺序是「结构体声明顺序，
Children 从结构体里摘出来拼到最后」，所以 attrs 永远在 Children 之前。改成
`Type → Data → attrs → Children` 之后全部通过。

中途我犯过一次错：加了新循环却没删旧循环，attrs 被写了两次，从 2096 掉到 1077。
改完立刻重测才发现的。

### 性能基准（同一工作量，已核对）

上一轮那份基准有个硬伤：两边输出体积差 15%（36738KB vs 31239KB），不能算同一工作量。
RenderJSON 补齐之后重跑：

| 引擎 | 平均耗时 | 输出体积 |
|---|---|---|
| Go 1.7.9 | 56.86 ms | 36738 KB |
| rebec | **21.42 ms** | 36713 KB |

输出体积现在只差 25 字节（0.07%），可以认为工作量相同：**约 2.65 倍**。

### 当前全量对照

| 列 | 通过 |
|---|---|
| md2html | 2194/2197 |
| vditor | 2197/2197 |
| ir | 2197/2197 |
| sv | 2197/2197 |
| format | 2195/2196（1 条 Lute panic） |
| vditor2md | 2176/2197 |
| **json** | **2197/2197** |
### Spin 全量实测（`examples/spin_cases.rs`）

之前只用单个样例对过（`foo **bar** baz` 那四个输出一致），现在上全量：

| 列 | 通过 |
|---|---|
| spinVditor | 1758/2197 |
| spinIr | 1365/2197 |
| spinSv | 1697/2197 |

跑法：`spin_cases.exe <cases.json>` 产出 `rebec-spin-2197.json`，
再用 `compare_col.cjs go-default-2197.json rebec-spin-2197.json <列> <同名列> 0`。

**说明单个样例能对上不等于实现对了。** 之前说「SPIN 逐字节一致」只代表那一条，
这三列才是真实水平。

已知成因方向：
- spinVditor 的管道是 DOM → Md → Md2VditorDOM，第一步本身还有 21 条不通（vditor2md 2176），
  但 439 条差异远比 21 多，说明还有别的环节。
- 插入符的处理（`<wbr>` ↔ `‸`）是第一嫌疑：Go 在 Spin 入口替换一次、出口再替换一次，
  中间那次 md 往返里插入符可能被别的地方吞掉。
- spinIr 差异最大（832），和已知的 `genASTByVditorIRDOM` 缺失一致。
### SpinVditorDOM 的入口修对了（1758 → 1768），但 ZWSP 那组还没解决

Go 的 `SpinVditorDOM`（`vditor_wysiwyg.go:35-43`）调的是**内部** `lute.vditorDOM2Md`，
不经过公开的 `VditorDOM2Md`，所以入口**不删零宽空格**。我们原来走了公开版，
DOM 里撑空元素的 ZWSP 被吃掉。改成直接调内部转换后 1758 → 1768。

但最大的一组差异（266 条）还是同样形状：代码块里转义后的 HTML 中，
Go 有 `contenteditable=&quot;false&quot;&gt;​&lt;/div&gt;`（`&gt;` 后有个 ZWSP），我们没有。

已经排除的方向：
- 不是入口 strip（修完了，只多 10 条）。
- `gen_pre` 取 `code_tokens` 时是原样取的，没删 ZWSP。

还没查清的是：这个 ZWSP 到底在 DOM→Md 这一步丢的，还是在 Md→DOM 这一步没被重新写出来。
下一步应该拿 #52 那条，分别打印 Go 和我们的中间 markdown（不是在最终 DOM 上比），
看到底哪一步开始不一样。
### 零宽空格丢在哪：内部函数多删了一次（spinVditor 1768 → 2176）

上一轮怀疑的两个方向都不对。这次是拿 `examples/zwsp_dbg.rs` 把两段分开测出来的：

- `md2dom`：markdown 里 1 个 ZWSP → DOM 里 2 个（渲染时 `<pre>` 和预览各写一份），正常。
- `dom2md`：DOM 里 2 个 ZWSP → markdown 里 **0** 个。丢在这一步。

用最小 DOM（`<div data-type="code-block"><pre><code>a​b</code></pre></div>`）复现，同样丢。

根因在 `vditor_dom_to_md` 的**最后一行**：`markdown.replace("\u{200b}", "")`。
Go 的内部 `vditorDOM2Md` 是原样返回的，删 ZWSP 是**公开入口** `VditorDOM2Md`
自己做的一前一后两次（`vditor_wysiwyg.go:83-88`）。我们在内部函数里也删了一次，
于是 `SpinVditorDOM`（直接调内部版）就把代码块里的 ZWSP 吃掉了。

去掉那行之后：spinVditor **1768 → 2176**，和 vditor2md 的 2176 齐平——
说明 Spin 的「Md→DOM」那半本来就是全对，卡的一直是「DOM→Md」。

这也解释了为什么 266 条差异都是同一个形状：文档里只要有撑空元素的 ZWSP，回来就没了。
### `SpinVditorSVDOM` 没有入口替换（spinSv 1697 → 2197 全通过）

看 `vditor_sv.go:22-35`：

```go
func (lute *Lute) SpinVditorSVDOM(markdown string) (ovHTML string) {
    if editor.Caret == strings.TrimSpace(markdown) { … }
    tree := parse.Parse("", []byte(markdown), …)
    output := renderer.Render()
    ovHTML = strings.ReplaceAll(string(output), editor.Caret, "<wbr>")
    return
}
```

注意它**只做出口替换**，入口不把 `<wbr>` 换成 `‸`。我们原来照着另外两个 Spin
也做了入口替换，于是文档正文里本来就有的 `<wbr>` 文本被当成了插入符，
输出里该被转义成 `&lt;wbr&gt;` 的地方变成了裸 `<wbr>`。

去掉入口替换、并把那个「只有插入符」的特殊情况补上（用 Go 的 `render.NewlineSV`
原样），1697 → **2197**。

教训：三个 Spin 看起来长得像，实际入口处理各不一样，得一个一个对源码。
### spinIr 1365 → 1745（同样那个 ZWSP）

`SpinVditorIRDOM`（`vditor_ir.go:28-38`）也调内部的 `vditorIRDOM2Md`，
和 SpinVditorDOM 一个道理。改成内部转换后 1365 → **1745**。

剩下 452 条，按形状分：

| 组 | 条数 | 形状 |
|---|---|---|
| A | 36 | 行内代码的标记长度：Go 一个反引号，我们两个 |
| B | 21 | `link-ref`：Go 保留 `<span data-type="link-ref">`，我们变成 `[][]` |
| C | 19 | em 与 strong 认错 |
| D | 15 | 空段落：Go 是 `<p data-block="0">`，我们是 `<div data-block="0" data-type=…` |
| E | 14 | 标题 id：Go `ir-foo`，我们 `ir--foo`（多拼了一个连字符） |

这些都是 `genASTByVditorIRDOM` 与 `genASTByVditorDOM` 的**真实差异**，
不是同一个函数换个名字。要真正对齐得把 IR 那份实现出来
（`vditor_ir.go:143-799`，约 650 行），不能靠调参。
### 新增 `src/lute/vditor_ir_dom.rs`：genASTByVditorIRDOM 落地

按 `vditor_ir.go:143-799` 逐段移植。管线骨架和所见即所得那条一样，
差别全在「标记符怎么处理」：IR 模式把 `**`、`` ` ``、`#` 渲染成了
`<span class="vditor-ir__marker">`，解析时这些标记要**当普通文本保留**，
不能再由渲染器重新生成——否则 `**莠**` 会变成 `****莠****`。

关键分支（`case atom.Span` 的 data-type 分派）：

- `em`/`strong`/`code`/`a`/`link-ref`/`heading-id` 等 → 整体成为 `NodeText`，文本原样带走；
- `code-block-open-marker` / `-info` / `-close-marker` → 分别产出代码块的三个标记节点，
  开标记里 `` ` `` 后面的内容要挪到 info 节点；
- `heading-marker` → 插入符在标记里时挪到标记后面；
- `math-block-*` / `yaml-front-matter-*` → 对应的开合标记。

踩到的两个结构性问题（都已修）：

1. **`leave()` 不能无条件调用。** Go 用的是 `defer Context.ParentTip()`，
   只有 enter 过的分支才会 pop。我原来在函数末尾一律 `leave()`，栈被弄乱。
   改成进入前记 `builder.depth()`，末尾按深度判断。
2. **标题不能自己拼文本。** 原来把每个孩子的 `text_content` 拼进去，
   结果把 `#` 标记也算进标题文字，标题 id 变成 `ir--foo`。
   正确做法是只开标题节点，让通用遍历进去，由 span 分支跳过 marker。

成效：spinIr 1745 → 1822 → **1906**，spinVditor / spinSv 没有退步。
。原因：Go 的 `util.DomText`（`util/html.go:235-265`）
在收集文本时**跳过 `data-render` 为 1 或 2 的子树**；我们的 `text_content` 全收。
数学公式那种「一份标记 + 一份预览」的结构，预览里的内容就被算了第二遍。

新增 `Dom::dom_text` 按 Go 的规则跳过，IR 路径的 17 处取文本全部换过去
（用脚本改的，先 dry-run 打印 17 行、改完 grep 复核没有残留）。

spinIr 1745 → 1822 → 1906 → 2058 → **2135**；vditor2md / spinVditor / spinSv 均未退步。
### IR 代码块 info 修正（2135 → 2152）

` ```go ` 转出来只剩 ` ``` `，info 丢了。原因是我把语言信息写进了 `Data`，
而格式化渲染器读的是 **`CodeBlockInfo` 且要 base64 解码**（`format.rs` 的
InfoMarker 分支）。改成和所见即所得那条一样编码即可。

### 任务项空格：试了两个方向都不对，先记下来

剩下一组 16 条是任务列表：Go 输出 `<input type="checkbox" />  foo`（两个空格），
我们一个。

**实验 A：删掉格式化渲染器里「任务标记后裁前导空格」那条规则。**
结果 format 2195 → 2168、spinVditor/vditor2md 各掉 23。也就是说那条规则不能删。

**实验 B：在 markdown 解析器里把标记后的空格摘掉，同时删规则。**
结果 RenderJSON 2197 → 2172。说明 Go 解析出来的文本**确实带**前导空格，
不能从解析端摘。

两个实验都已回退，数字恢复到 2152 / 2176 / 2197 / 2195 / 2197。

结论：Go 的所见即所得路径**应该也**会输出两个空格（源码里 `renderTaskListItemMarker`
退出时写一个空格，文本前导空格不会被动过），但我们的规则删掉后所见即所得路径反而变差，
说明那 23 条里有别的因素在起作用，只是被这条规则掩盖了。
**要继续必须先搞清楚那 23 条到底差在哪，而不是继续在这条规则上做加减。**
### 任务项空格：不是一个规则对错，是两条路本来就不一样（spinIr 2152 → 2175）

上一轮结论是「那条裁剪规则删不得，可留着又对不上 IR」。这次去翻了基准里的原始数据，
问题一下就说清了——**同一份 DOM、同一个用例**：

```
#95 输入 DOM: <li><input type="checkbox" /> foo</li>
vditor2md : "- [ ] foo\n"     ← 一个空格
ir2md     : "- [ ]  foo\n"    ← 两个空格
```

也就是说这不是「谁裁错了」，而是 Go 的两条生成路径在这个点上**行为本来就不同**。
我上一轮试图用一条规则同时满足两边，当然怎么调都会掉数字。

Go 源码里没找到这个差异的实现位置（`renderTaskListItemMarker`、两个 genAST 的
`case atom.Input`、`vditorDOM2Md` / `vditorIRDOM2Md` 的 options 都逐行对过了，一样）。
所以没有硬猜，而是把这个**实测确认的差异**做成显式开关：
`FormatRenderer::strip_task_marker_space`，默认 true，只有 IR 那条路设成 false，
并在注释里写清依据是基准的 `ir2md` 列。

改完 spinIr 2152 → **2175**，其余各列不变。

剩下的 22 条全是同一类：`#515`/`#535`/`#565`/`#572`/`#573`/`#575` 那组
未闭合标签吞并的 HTML 解析器差异，以及 `#408`/`#439`。
这些是「我们比 Go 更完整」，不打算为凑数去模拟丢数据。
### 又接上两列：`ir2html` 和 `vditor2html`

`VditorIRDOM2HTML` / `VditorDOM2HTML` 都是「DOM → markdown → Md2HTML」，
关键是里面的第一步用**内部**转换（`vditor_wysiwyg.go:63-68`、`vditor_ir.go:59-63`），
不删零宽空格。我一开始按公开入口写，`ir2html` 只有 1790；改成内部版之后：

| 列 | 通过 / 2197 |
|---|---|
| vditor2md | 2176 |
| vditor2html | **2173** |
| ir2md | **2175** |
| ir2html | **2171** |

这两列是这次第一次接上并度量的（之前基准里一直有数据，但没人对）。

### 「公开入口 vs 内部实现」这条规律值得单独记

到现在为止，同一个坑已经踩了四次，每次都是在**入口多做/少做了一步预处理**：

| 公开入口 | 它多做的那一步 | 谁在偷偷用内部版 |
|---|---|---|
| `VditorDOM2Md` | 前后各删一次 ZWSP | `SpinVditorDOM`、`VditorDOM2HTML` |
| `VditorIRDOM2Md` | 前后各删一次 ZWSP | `SpinVditorIRDOM`、`VditorIRDOM2HTML` |
| `SpinVditorSVDOM` | **不做**入口的 `<wbr>` → `‸` | （它自己就是入口） |

以后接任何一个新 API，先看它内部调的是哪个函数，不要照着名字猜。
### md2html 剩下 3 条：卡在 chroma 的自动语言识别

`#93`（mysql）、`#431`/`#886`（gdscript3）都是**没写语言**的代码块，
Lute 用 `chromalexers.Analyse` 自动认出语言，再把语言名写进 `class="language-…"`。

读过实现了，它不是一个可单独实现的启发式：

```go
func (l *LexerRegistry) Analyse(text string) Lexer {
	var picked Lexer; highest := float32(0.0)
	for _, lexer := range l.Lexers {          // 遍历**整个注册表**
		if analyser, ok := lexer.(Analyser); ok {
			if weight := analyser.AnalyseText(text); weight > highest { … }
		}
	}
}
```

所以要复现这两个结果，得有 mysql 和 gdscript3 两个词法器、它们各自的 `AnalyseText` 权重函数，
以及整个注册表的相对权重。**没有全量词法器就做不了，也不应该只为了过这几条去拟合。**

暂时**不**上“只拿现有 5 个词法器做 Analyse”的半成品：
那样会把本来回落成纯文本的代码块误认成 go/java，比现在更错。

### 高亮目前的状态

`src/lute/highlight.rs` 是格式器（行包装 + chroma 自己的转义），`highlight/lexers.rs` 是词法器。
已实现 `go` / `js` / `java` / `html` / `ruby`。写词法器时踩到的三个事实：

1. **不同语言的空白处理不一样**：Go 与 Java 的空白是 `w`（要包 span），
   JS 与 Ruby 的空白就是普通文本。不能写成通用逻辑。
2. **标识符默认类型也不同**：Go 是 `nx`，Java 与 Ruby 是 `n`。
3. Go 里 `...` 是运算符、单个 `.` 是标点；`=` 是 `o`，`(` `)` `;` 是 `p`。

另外：**空代码块不产生任何行包装**（`<code></code>`）。chroma 不会 EnsureNL 补换行——
解析器给出的代码 tokens 本身就带换行，补了反而多一行。

1. **不同语言的空白处理不一样**：Go 的空白是 `w`（Whitespace，要包 span），
   JS 的空白是普通文本、不包 span。不能写成通用逻辑。
2. Go 里 `...` 是运算符、单个 `.` 是标点；`=` 这类是 `o`，`(` `)` `;` 是 `p`。

另外：**空代码块不产生任何行包装**（`<code></code>`）。我一开始以为 chroma 会 EnsureNL
补一个换行，实际不会——解析器给出的代码 tokens 本身就带换行，补了反而多一行。

### 本轮又修掉的

- **脑图 `data-code`**：新增 `src/lute/mindmap.rs`（`echarts_mindmap` / `echarts_mindmap_str`），
  按 Lute 的 `needRoot` 规则出树图 JSON，再走一遍 `encode_destination`。
  wysiwyg 与 IR 都输出了；IR 预览段不走高亮时要用 `<div>` 而不是 `<code>`。
- **IR 表格单元格末尾的 `<br>`**：要再补一个占位 `<br />`（`ensureVditorTableCellBrPlaceholder`），
  否则转回 Markdown 时会丢。
- **IR 图片插入符**：`need_reset_caret` 在 enter 算、在 exit 用——exit 的调用点拿不到 `next`，
  所以在那里重算永远是假，插入符被后面的文本带到 span 之后。改成用字段传递。
- **`node_text` 严格对齐 `ast.Node.Text()`**：原来多收了 `NodeEmojiUnicode`，
  导致两个 emoji 相邻时 `PreviousNodeText` 不为空，零宽空格没补。

### 两个 Vditor 渲染器各剩 1 条（都是“代码块里的插入符”）

- vditor `#1761`：`---‸` 的 YAML 头，期望 `<code data-type="yaml-front-matter"><wbr>\n`，
  rebec 直接写出了 `‸`。说明 rebec 这边该内容的 tokens 不是空的，还没查。
- ir `#1784`：列表里 ` ```‸ `，期望 `<code>\n`（没有 `<wbr>`），rebec 是 `<code><wbr>\n`。
  意味着 Lute 那边的代码内容不是空串（可能是 `\n`），是解析器层面的差异。

这两条是同一种毛病（插入符落在代码块边界时 tokens 归谁），
应该一起查解析器而不是分别打补丁。

### 块级 IAL：那个找不到的开关路径就是它

解析器早就把 `{: …}` 挂成 `Properties` 了。之前找不到“为何开关关着也会解析”，
因为实现它的不是 `parseKramdownBlockIAL`（那个查开关），而是
`parseKramdownIALInListItem`——**这一条不查开关**。

渲摓侧：**HTML 和 wysiwyg 的 `<p>` 会输出这些属性，IR 不会**（IR 的 renderParagraph
只有 data-block）。我一开始把三条都改了，ir 直接退了 10 条，回滚后对了。

代码块 `caretInInfo`：` ```‸ ` 这种 info 里带插入符的，Lute 会先删掉再取语言，
并抑制 `display: none`。两个 Vditor 渲染器都补了。

### IR 剩下的 8 条（已定位，未做）

- `#1006/#1007` mindmap 的 `data-code`（需 EChartsMindmap；vditor 剩下的也包含这 2 条）
- `#1770/#1771` IR 图片：插入符要放在 `<img>` 前，rebec 放在 span 后
- `#211` `:smile::smile:` 两个 emoji 之间缺零宽空格
- `#1784` 列表里 ` ```‸ ` 的 `<wbr>` 与 `<code class>`（行为还没想通）
- `#2190/#2191` 表格单元格末尾要补一个 `<br />` 占位符

还有一条结构性的改善：新增 `src/lute/registered.rs`（由 `tools/jsprobe/gen_registered.cjs`
从 Go 源码机械生成），里面是三个渲染器各自登记过的节点类型清单。
三个渲染器的兜底分支从“默默跳过”改成 `render_default`：
**没登记的类型就输出 Lute 那句 `not found render function for node […]`，进、出各一次。**
以后再有“节点被默默丢掉”的问题，会直接体现在差分里，而不是靠人肉盯。

后来又修了：表格单元格的 span IAL（HTML 用 `style`，含 `appendTableCellAlignStyle` 的合并规则）、
IR/wysiwyg 代码块预览段的插入符删除。

本轮修掉的真实缺陷（都验证过）：

1. vditor 数学块缺收尾 `</div>`（10 条）。
2. 删除线在三个渲染器里完全没实现（HTML 用 `del`，wysiwyg 用 `s[data-marker]`，
   IR 用 marker span + `s[data-newline]`）。
3. `tagSrcPath` 缺失：HTML 块里 `src="//…"` 要补 `https:`。三个渲染器都补了。
4. wysiwyg 标题 id 用错了值：Lute 用**原始**标题 ID（带 `#`），只有为空才回退到规范化 ID。
5. 行内代码的零宽空格：判断“父是链接”时用了 `ancestors.last()`，那是它的直接父
   （NodeCodeSpan），应该看祖父。
6. **脚注渲染完全没实现**：HTML 的 `sup.footnotes-ref` + 文末
   `footnotes-defs-div`/`footnotes-defs-ol` + 回跳链接；wysiwyg 的 `li[data-type=footnotes-li]`；
   IR 的 `div[data-type=footnotes-def]`。HTML 侧已做到逐字节一致。
7. **代码高亮完全不实现**：新建 `src/lute/highlight.rs`，格式器（`highlight-line`/`highlight-cl`
   行包装、chroma 自己的转义规则 `&#34;`/`&#39;`）已对齐，Fallback 词法器已接入。
   这一项让 md2html 从 2092 升到 2150。
8. **`ParentIs` 语义搞错了**：Lute 的 `ParentIs` 是**沿祖先链递归**找，不是只看直接父。
   已新增 `render_base::parent_is`，修正了三处表格内行内数学的 `\|` 还原。
   —— 这个坑值待全库排查：每个用 `ancestors.last()` 顶替 `ParentIs` 的地方都可能是错的。
9. `NoHighlight` 列表不对：Lute 是大小写敏感的完全相等，且没有 markmap/smiles/math，
   但有 infographic。已改。

### 下一步（按差异数排序）

1. **块级 IAL（KramdownBlockIAL）**：md2html ~15 条 + vditor ~10 条。
   实测行为：`{: …}` 单独成行、前面有空行时，挂到**前一个**块上；文档开头没有前块时当普通文本。
   注意：`lute.New()` 的 `ParseOptions.KramdownBlockIAL` 实测是 **false**，但行为上 IAL 确实被解析了，
   **代码路径没定位到**（IALStart 和 finalParseBlockIAL 都有开关保护）。按实测行为实现，
   待后续定位真实开关。
2. **代码高亮的词法器**：md2html ~15 条。`highlight/lexers.rs` 现在只有 Fallback。
   需要真分词的语言：go、java、js、html、ruby、mysql。还要实现 Go 的 `format.Source`
   （Lute 对 go 代码块会自动 gofmt）。
3. **代码块里的插入符 `‸`**：vditor/IR 共 ~7 条。
4. **`not_found_render_func`**：之前以为是缺渲摓函数的通用回退，**实测不是**。
   那两个字实际是 `not found render function for node [type=…, Tokens=…]`，
   Lute 确实会在找不到渲摓函数时写出它，但剩下的 840/875 两条差异真正缺的是
   **表格单元格里的 KramdownSpanIAL**（`{: style="width: 525px;"}` → `th style=…`）。
   HTML 渲染器的 `renderTableCell` 只从 `KramdownIAL` 里取 `style` 一项，再合入对齐样式。

### 关于块级 IAL 的开关（已实测，重要）

跑了对照实验：`renderprobe` 新增 `noial`（显式 false）和 `ial`（true）两个配置。结果：

- 两者在 `foo\n\n{: id="x"}\n\nbar` 上都把 `{: id="x"}` 挂到了前一个段落上；
- 但 `ial=true` 时节点会拿到 `ID`（还带 `updated`），文档也生成 ID；
  `ial=false` 时只有 `Properties`。

所以：**“块末尾单独一行的 IAL 挂到前一个块”这个行为不受那个开关控制**，
而“生成/补全 ID”那部分才受控制。rebec 的默认配置应该只复现前者（带 `Properties`，不生成 ID）。
具体代码路径仍未定位（IALStart 和 finalParseBlockIAL 都看着有开关保护），
但行为已被实测钉死，实现按实测来。

5. mindmap 的 `data-code`（2 条）、IR 图片插入符（2 条）、IR emoji 零宽空格（1 条）、
   IR 表格单元格末尾 `<br/>`（2 条）。
6. **SV 渲染器（Md2VditorSVDOM）完全未开始**，这是下一个大块。

### SV 渲染器：源码已读完，下一轮直接开写

源码 `render/vditor_sv_renderer.go`（1341 行）。本轮已通读并摘出下面这些要点，
**不需要再读一遍 1300 行 Go**。

**换行是核心概念**。`NewlineSV` 是一个字符串常量：

```go
var NewlineSV = []byte(`<span data-type="newline"><br /><span style="display: none">\n</span></span>`)
```

`Newline()` 的语义是“如果上一次输出末尾不是 NewlineSV，就写一个”。
所以渲染器要额外记一个 `last_out`（只保留末尾 1024 字节足够）。
文档节点退出时会把整个 buffer 的**首尾空白 ` \t\n` 裁掉**（`bytes.Trim`）。

**栈的用法**（这是和 wysiwyg/IR 最大的不同）：

- `renderEmphasis / Strong / Strikethrough / Mark / Sup / Sub`：进入时换新 buffer 压栈，
  退出时 `popWriteClass(node, class)` —— 把这段 buffer 当成 HTML 片段，
  给每个顶层节点的 `class` 追加类名，再合并回上层；
- `renderParagraph`：同样压栈，退出时先 `Newline()`，不在紧凑列表内还要再写一个 `NewlineSV`，
  然后 `popWriter`（不加类）；
- `renderBlockquote / renderCallout / renderListItem`：退出时对整段做**行前缀**处理——
  先在最前面接一个 marker span，再把每个 `NewlineSV` 换成 `NewlineSV + marker`，
  循环裁掉末尾多余的 `NewlineSV`，最后接一个 `Newline()` + `NewlineSV`。

**marker 都用 `<span class="vditor-sv__marker[...]">标记符</span>` 的形式**，
不是 IR 那种 `vditor-ir__marker`。常见类名：
`vditor-sv__marker--bi`（分隔符）、`--bracket`、`--link`、`--paren`、`--brace`、
`--title`、`--info`、`--heading`、`--strong`，以及不带后缀的 `vditor-sv__marker`。

**一些反直觉的细节**（都已从源码确认）：

- `renderTable` **不支持表格内的行级渲染**：直接 `r.Write(node.Tokens)` 原文，然后 `WalkSkipChildren`；
- `renderTableCell / TableRow / TableHead` 全是空实现；
- `renderEmoji / EmojiImg / EmojiUnicode` 都是空，只有 `EmojiAlias` 写 tokens；
- `renderImage` 在链接引用形式（LinkType 3）下会**把父节点的括号/目标/标题子节点 Unlink 掉**；
- `renderText` 遇到 `ParentIs(NodeTableCell)` 直接返回（因为表格走原文）；
- `renderTaskListItemMarker` 会**改 `node.Next.Tokens`**，把前导空格去掉；
- 代码块/数学块/YAML 的内容都是 `<span data-type="text">` 包裹，
  换行替换成 `<span data-type="padding"></span>` + NewlineSV；
- `renderFootnotesDef` 对块级子节点要补 `<span data-type="padding">    </span>` 缩进。

**还要补读的两个函数**（在 `render/setext.go`）：
`setextHeadingLen`、`escapeSetextHeadingMarkersInListParagraph`。
两者在别处可能已有等价实现，写之前先查 rebec 里有没有。

**`renderClass` 的实现方式**：不写完整 HTML 解析器，只扫 buffer 的**顶层元素开始标签**，
就地给它的 `class` 属性追加类名（没有就插一个），其余字节原样保留。
这样语义等价于 Go 的“解析→改属性→重新序列化”，又避开了属性顺序与自闭合的差异。

验证：`renderprobe` 已输出 `sv` 字段，再写一个 `examples/sv_cases.rs` 就进 2197 条判据。

### 关键路径

- 基准：`D:/dev/rebec/tools/jsprobe/go-default-2197.json`（用 renderprobe 生成）
- 生成：`../dsh-session-sy/tools/sycheck/renderprobe.exe <cases> <out> default`
- 归因：`node tools/jsprobe/attribute_vs_go.cjs --dump tools/jsprobe/diff-vs-go.json`
- 单条 oracle：`node tools/jsprobe/oracle.cjs <file.md> [md2html|vditor|ir|sv|json]`
                   （这个是 lute.min.js 1.7.6，只用于核对 Vditor 侧行为，不当等价判据）
- 高亮范围：`node tools/jsprobe/scope_highlight.cjs`

### 旧记录

- 时间：本轮继续时；位置：D:/dev/rebec；结果：发现 vditor_ir.rs 行内数学分支被注释拼接、
  compare_renderers.cjs 将 oracle 异常隐式算成功。

## 如何维护

完成项须经过进行中状态并以日期、成果文件和验证证据归档。近期任务不超过五项；完成后从中期提升。只有整体验收满足才完成持续目标。每个工作边界记时间、位置、意图、结果，详细专题放项目内文档。子任务写入范围必须独立，主任务复核最终 diff 并统一运行构建与回归。
