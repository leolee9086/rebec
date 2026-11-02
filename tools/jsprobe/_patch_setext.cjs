// 一次性补丁：format 的 renderText 里补上「列表段落中的 setext 标记要转义」。
const fs = require('node:fs');
const path = 'D:/dev/rebec/src/lute/format.rs';
let text = fs.readFileSync(path, 'utf8');
const anchor = [
  '                self.write(&tokens);',
  '                Status::Continue',
  '            }',
  '            "NodeHeading" => {',
].join('\n');
if (!text.includes(anchor)) throw new Error('没找到 renderText 锚点');
const patched = [
  '                // 列表段落里看起来像 setext 标记的行要插反斜杠，',
  '                // 否则回写 Markdown 会被当成标题线（和 SV 渲染器共用同一套规则）',
  '                let tokens = super::vditor_sv::escape_setext_markers_in_list_paragraph(',
  '                    node, ancestors, tokens);',
  '                self.write(&tokens);',
  '                Status::Continue',
  '            }',
  '            "NodeHeading" => {',
].join('\n');
text = text.replace(anchor, patched);
fs.writeFileSync(path, text);
console.log('setext 转义已接入');
