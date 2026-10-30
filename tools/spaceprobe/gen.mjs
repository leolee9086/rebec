// 生成全表用例：每个码位分别和「中」「a」组合，覆盖零宽、标点、符号、全角。
import { writeFileSync } from 'node:fs';

const lines = [];
const push = (s) => {
  if (!s.includes('\n') && !s.includes('\r')) lines.push(s);
};
for (let cp = 0x20; cp <= 0x2fff; cp++) {
  const ch = String.fromCodePoint(cp);
  push('中' + ch + 'a');
  push('a' + ch + '中');
}
// 再补 CJK 区、全角区、emoji 区
for (let cp = 0x3000; cp <= 0x303f; cp++) push('中' + String.fromCodePoint(cp) + 'a');
for (let cp = 0xff00; cp <= 0xffef; cp++) push('中' + String.fromCodePoint(cp) + 'a');
for (let cp = 0xfe00; cp <= 0xfe0f; cp++) push('中' + String.fromCodePoint(cp) + 'a');
for (let cp = 0x1f300; cp <= 0x1f3ff; cp += 7) push('中' + String.fromCodePoint(cp) + 'a');

writeFileSync('D:/dev/rebec/tools/spaceprobe/cases2.txt', lines.join('\n') + '\n', 'utf8');
console.log('生成 ' + lines.length + ' 条');
