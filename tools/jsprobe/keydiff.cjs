// 统计 RenderJSON 里 Go 有、rebec 没有的字段出现次数。
const go = require('D:/dev/rebec/tools/jsprobe/go-default-2197.json');
const rs = require('D:/dev/rebec/tools/jsprobe/rebec-json-2197.json');
const byExample = new Map(rs.map((r) => [r.example, r.json]));
const missing = new Map();
let pairs = 0;
const walk = (a, b) => {
  if (!a || typeof a !== 'object' || !b || typeof b !== 'object') return;
  for (const key of Object.keys(a)) {
    if (Object.prototype.hasOwnProperty.call(b, key)) continue;
    missing.set(key, (missing.get(key) || 0) + 1);
  }
  const ac = a.Children || [];
  const bc = b.Children || [];
  for (let i = 0; i < Math.min(ac.length, bc.length); i++) walk(ac[i], bc[i]);
};
for (const item of go) {
  const mine = byExample.get(item.example);
  if (typeof mine !== 'string' || typeof item.json !== 'string') continue;
  let a, b;
  try { a = JSON.parse(item.json); b = JSON.parse(mine); } catch { continue; }
  pairs++;
  walk(a, b);
}
const rows = Array.from(missing.entries()).sort((x, y) => y[1] - x[1]);
console.log('配对', pairs, '缺失字段种类', rows.length);
for (const row of rows.slice(0, 15)) console.log(row[0], row[1]);
