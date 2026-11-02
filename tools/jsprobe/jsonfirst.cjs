// 找出 RenderJSON 每条差异的第一个不同点，打印那个节点的 Type。
const go = require('D:/dev/rebec/tools/jsprobe/go-default-2197.json');
const rs = require('D:/dev/rebec/tools/jsprobe/rebec-json-2197.json');
const byExample = new Map(rs.map((r) => [r.example, r.json]));
const buckets = new Map();
const samples = new Map();
for (const item of go) {
  const mine = byExample.get(item.example);
  if (typeof mine !== 'string' || typeof item.json !== 'string') continue;
  if (item.json === mine) continue;
  const a = JSON.parse(item.json);
  const b = JSON.parse(mine);
  const hit = firstDiff(a, b);
  const type = hit ? (hit.a && hit.a.Type) || '?' : '?';
  buckets.set(type, (buckets.get(type) || 0) + 1);
  if (!samples.has(type)) samples.set(type, item.example);
}
function firstDiff(a, b) {
  if (a === null || typeof a !== 'object' || b === null || typeof b !== 'object') return null;
  const ak = Object.keys(a);
  const bk = Object.keys(b);
  for (let i = 0; i < Math.min(ak.length, bk.length); i++) {
    if (ak[i] !== bk[i]) return { a, key: ak[i], other: bk[i] };
  }
  for (const key of ak) {
    if (!(key in b)) return { a, key, other: '缺' };
    const r = firstDiff(a[key], b[key]);
    if (r) return r;
  }
  return null;
}
const rows = Array.from(buckets.entries()).sort((x, y) => y[1] - x[1]);
for (const row of rows) console.log(row[1], row[0], '例', samples.get(row[0]));
