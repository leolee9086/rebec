// 统计基准里每一列的情况：panic 条数、空串条数、与输入相同条数。
// 用法：node probe_stats.cjs [基准.json]
const fs = require('node:fs');
const path = process.argv[2] || 'D:/dev/rebec/tools/jsprobe/go-default-2197.json';
const data = JSON.parse(fs.readFileSync(path, 'utf8'));
const fields = Object.keys(data[0]).filter((key) => !['example', 'section', 'file', 'markdown'].includes(key));
console.log('用例数', data.length);
for (const field of fields) {
  let panic = 0, empty = 0, same = 0, total = 0;
  for (const item of data) {
    const value = item[field];
    if (typeof value !== 'string') continue;
    total++;
    if (value.startsWith('!!panic')) panic++;
    else if (value === '') empty++;
    else if (value === item.markdown) same++;
  }
  console.log(field.padEnd(14), 'panic', String(panic).padStart(4), ' empty', String(empty).padStart(4), ' 同输入', String(same).padStart(4), ' 共', total);
}
