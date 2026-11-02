// 撤掉行内代码标记的 Data：探针实测 Go 的 DOM 路径里标记层没有 Tokens，
// 列宽只由「标签名 4 + 内容」构成。
const fs = require('node:fs');
const path = 'D:/dev/rebec/src/lute/vditor_dom.rs';
let text = fs.readFileSync(path, 'utf8');
const old = [
  '                    {"Type": "NodeCodeSpanOpenMarker", "Data": marker.clone()},',
  '                    {"Type": "NodeCodeSpanContent", "Data": content},',
  '                    {"Type": "NodeCodeSpanCloseMarker", "Data": marker},',
].join('\n');
if (!text.includes(old)) throw new Error('没找到标记那三行');
const replacement = [
  '                    // 标记层不带 Data：探针实测 Go 的 DOM 路径里标记没有 Tokens',
  '                    {"Type": "NodeCodeSpanOpenMarker"},',
  '                    {"Type": "NodeCodeSpanContent", "Data": content},',
  '                    {"Type": "NodeCodeSpanCloseMarker"},',
].join('\n');
text = text.replace(old, replacement);
fs.writeFileSync(path, text);
console.log('标记 Data 已撤');
