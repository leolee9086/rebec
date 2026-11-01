// 通用差分：拿 rebec 某列的产物和 Go 基准的某一列逐条比。
//
// 用法：node compare_col.cjs <基准.json> <产物.json> <基准列> <产物列> [最多打印几条]
// 例：  node compare_col.cjs tools/jsprobe/go-default-2197.json tools/jsprobe/rebec-format-2197.json format html
const fs = require('node:fs');

const [wantPath, gotPath, wantField, gotField, limitText] = process.argv.slice(2);
const limit = Number(limitText || 5);

const want = JSON.parse(fs.readFileSync(wantPath, 'utf8'));
const got = JSON.parse(fs.readFileSync(gotPath, 'utf8'));
const gotByExample = new Map();
for (const item of got) gotByExample.set(item.example, item[gotField]);

let pass = 0, diff = 0, missing = 0, skipped = 0;
const diffs = [];
for (const item of want) {
  const expected = item[wantField];
  if (typeof expected !== 'string') { skipped++; continue; }
  // Lute 自己 panic 的用例没有真值可对齐，单独排除
  if (expected.startsWith('!!panic')) { skipped++; continue; }
  if (!gotByExample.has(item.example)) { missing++; continue; }
  const actual = gotByExample.get(item.example);
  if (actual === expected) { pass++; continue; }
  diff++;
  if (diffs.length < limit) diffs.push({ example: item.example, expected, actual, markdown: item.markdown });
}

console.log(wantField, '通过', pass, '差异', diff, '缺产物', missing, '跳过(Lute panic)', skipped);
for (const item of diffs) {
  console.log('--- #' + item.example + ' ' + JSON.stringify(item.markdown).slice(0, 70));
  console.log('  W:', JSON.stringify(item.expected).slice(0, 200));
  console.log('  G:', JSON.stringify(item.actual).slice(0, 200));
}
