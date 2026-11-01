// 打印某条差异的首个不同位置附近窗口，避免整串太长看不清。
// 用法：node diff_window.cjs <字段> <用例号>
const fs = require('node:fs');
const field = process.argv[2] || 'sv';
const example = Number(process.argv[3]);
const data = JSON.parse(fs.readFileSync('D:/dev/rebec/tools/jsprobe/diff-vs-go.json', 'utf8'));
const item = data[field].list.find((x) => x.example === example);
if (!item) { console.log('没有这条'); process.exit(1); }
const a = item.want; const b = item.got;
let i = 0;
while (i < a.length && i < b.length && a[i] === b[i]) i++;
console.log('首个不同位置:', i, ' want 长', a.length, ' got 长', b.length);
const from = Math.max(0, i - 60);
console.log('W:', JSON.stringify(a.slice(from, i + 220)));
console.log('G:', JSON.stringify(b.slice(from, i + 220)));
