// 比对 blockDOM 列。这一列的 data-node-id 是随机生成的，
// 所以比之前必须先把 id 归一化，否则每次跑都对不上。
//
// 用法：node compare_block.cjs <基准.json> <产物.json> <基准列> <产物列> [最多打印几条]

const fs = require('node:fs');

const [wantPath, gotPath, wantField, gotField, limitText] = process.argv.slice(2);
const limit = Number(limitText || 5);

// 思源块 id：14 位数字 + '-' + 7 位小写字母数字
const ID = /\d{14}-[a-z0-9]{7}/g;
const norm = (text) => (typeof text === 'string' ? text.replace(ID, 'ID') : text);

const want = JSON.parse(fs.readFileSync(wantPath, 'utf8'));
const got = JSON.parse(fs.readFileSync(gotPath, 'utf8'));
const gotByExample = new Map();
for (const item of got) gotByExample.set(item.example, item[gotField]);

let pass = 0, diff = 0, missing = 0, skipped = 0;
const diffs = [];
for (const item of want) {
  const expected = item[wantField];
  if (typeof expected !== 'string') { skipped++; continue; }
  if (expected.startsWith('!!panic')) { skipped++; continue; }
  if (!gotByExample.has(item.example)) { missing++; continue; }
  const actual = gotByExample.get(item.example);
  if (norm(actual) === norm(expected)) { pass++; continue; }
  diff++;
  if (diffs.length < limit) diffs.push({ example: item.example, expected, actual, markdown: item.markdown });
}

console.log(wantField, '通过', pass, '差异', diff, '缺产物', missing, '跳过', skipped);
for (const item of diffs) {
  const w = norm(item.expected);
  const g = norm(item.actual);
  let i = 0;
  while (i < w.length && i < g.length && w[i] === g[i]) i++;
  console.log('--- #' + item.example + ' ' + JSON.stringify(item.markdown).slice(0, 60));
  console.log('  W:', JSON.stringify(w.slice(Math.max(0, i - 50), i + 140)));
  console.log('  G:', JSON.stringify(g.slice(Math.max(0, i - 50), i + 140)));
}
