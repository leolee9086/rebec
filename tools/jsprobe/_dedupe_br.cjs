// 删掉后面那个重复（不可达）的 br 分支。
const fs = require('node:fs');
const path = 'D:/dev/rebec/src/lute/vditor_dom.rs';
let text = fs.readFileSync(path, 'utf8');
const old = [
  '        "br" => {',
  '            builder.push(json!({"Type": "NodeHardBreak", "Data": ""}));',
  '        }',
  '',
].join('\n');
const first = text.indexOf(old);
if (first < 0) throw new Error('没找到旧 br 分支');
const second = text.indexOf(old, first + 1);
if (second < 0) throw new Error('只有一个 br 分支，不需要删');
text = text.slice(0, second) + text.slice(second + old.length);
fs.writeFileSync(path, text);
console.log('已删除重复的 br');
