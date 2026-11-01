// 把某一列的差异按“首个不同位置前后的片段”聚成组，方便看大头在哪。
// 用法：node group_diff.cjs <基准.json> <产物.json> <基准列> <产物列> [组数]
const fs = require('node:fs');
const [wantPath, gotPath, wantField, gotField, limitText] = process.argv.slice(2);
const limit = Number(limitText || 10);
const want = JSON.parse(fs.readFileSync(wantPath, 'utf8'));
const got = JSON.parse(fs.readFileSync(gotPath, 'utf8'));
const gotByExample = new Map();
for (const item of got) gotByExample.set(item.example, item[gotField]);
const groups = new Map();
for (const item of want) {
  const expected = item[wantField];
  if (typeof expected !== 'string' || expected.startsWith('!!panic')) continue;
  const actual = gotByExample.get(item.example);
  if (actual === expected) continue;
  const a = expected; const b = actual || '';
  let i = 0;
  while (i < a.length && i < b.length && a[i] === b[i]) i++;
  const sig = JSON.stringify(a.slice(Math.max(0, i - 20), i + 30)) + ' || ' + JSON.stringify(b.slice(Math.max(0, i - 20), i + 30));
  if (!groups.has(sig)) groups.set(sig, []);
  groups.get(sig).push(item.example);
}
const sorted = [...groups.entries()].sort((x, y) => y[1].length - x[1].length);
console.log('差异组数', sorted.length);
for (const [sig, examples] of sorted.slice(0, limit)) {
  console.log('[' + examples.length + '] ' + examples.slice(0, 6).join(',') + '  ' + sig.slice(0, 130));
}
