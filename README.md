# rebec

Markdown 引擎 + DSH 会话日志解析 + 思源 `.sy` 双向转换。

工作区提供 Rust 库、命令行和单独构建的 Node 原生扩展（`rebec.node`）。

## 会话日志解析

DSH 把会话写成多帧 zstd 首尾相接的容器，每帧解压后是若干 JSONL 行：
第一行是会话头，其余每行一个事件。三个入口：

| 导出 | 用途 |
|---|---|
| `sessionFromLog(bytes)` | 整份读进内存，适合小会话/一次性转换 |
| `sessionFromJsonl(text)` | 同上，输入是未压缩的 JSONL |
| `sessionScanLog(path, fromOffset, limit)` | 从字节偏移续读一批事件，内存与会话总长度无关 |

JavaScript 按 UTF-16 截断工具输出时，可能留下孤立的 `\uD83D` 等代理项。
Rebec 在会话 JSON 和 Spin 还原中保留原始转义；只有正文将孤立项显示为可读的
`\uD83D` 字样。完整字符、字面量反斜杠照常解析，非法转义和残缺 JSON 依然报错。

`sessionScanLog` 返回 JSON 文本：

```json
{ "header": {...} | null, "events": [...], "nextOffset": 123, "done": false, "torn": false }
```

- `nextOffset` 一定落在帧边界，下次直接传回去；
- `header` 只在 `fromOffset = 0` 时给出；
- `torn` 表示文件尾部有不完整的帧（写入中的 append），那部分不算事件；
- 窗口只在帧边界收口，一帧的剩余事件会整帧返回，所以 `events.length` 可能略多于 `limit`。

### 用法

```js
const rebec = require('@leolee9086/rebec')

let offset = 0
for (;;) {
  const win = JSON.parse(rebec.sessionScanLog(path, offset, 2000))
  for (const event of win.events) { /* 处理事件 */ }
  offset = win.nextOffset
  if (win.done) break
}
```

## Markdown

`parseMarkdown` / `parseMarkdownToJson` 把 markdown 解析成 Lute 风格的 AST，
配置名支持 `commonmark` / `default` / `extended` / `siyuan`。

`inspectBlockFragment(data, dataType)` 用思源配置检查 `markdown` 或 `dom` 片段。
结果包含顶层内容块数 `rootBlocks`；恰好一块时返回 `outerType`；
外层是列表或思维导图时，`wrappedBlocks` 记录它的直接内容块数。

## 思源 .sy

`sessionToSy(sessionJson, spin, assetsDir)` 把会话装配成 `.sy` 文档，
`syToSession(sy)` 反向还原。`spin = true` 时在 callout 上挂原始事件，可逐字节还原。

## 平台

GitHub Release 的同一份 tarball 包含 Windows x64、Linux x64（glibc）和 macOS arm64 的原生扩展及命令行程序。
Node 入口按当前进程的平台与架构选用产物。可用 `pnpm exec rebec parse "# Markdown"` 检查 CLI。

从源码开发：先运行 `cargo build --workspace --locked --release`，再运行 `node scripts/stage-native.mjs`，
最后用 `node --test tests/native.test.cjs` 检查本机产物。需要安装包时用 `pnpm pack`。

## 许可

[AGPL-3.0-or-later](LICENSE)
