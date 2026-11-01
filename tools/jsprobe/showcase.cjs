// 把 renderprobe 输出里的指定字段按用例打出来，避开 pwsh 里内联 node -e 的引号地狱。
//
// 用法：node showcase.cjs <probe输出.json> <字段名> [用例号,...]
// 例：  node showcase.cjs tools/jsprobe/_lxo.json md2html
const fs = require('node:fs');

const file = process.argv[2];
const field = process.argv[3] || 'md2html';
const only = process.argv[4]
  ? process.argv[4].split(',').map((x) => Number(x))
  : null;

const data = JSON.parse(fs.readFileSync(file, 'utf8'));
for (const item of data) {
  if (only && !only.includes(item.example)) continue;
  console.log('===== #' + item.example + ' ' + JSON.stringify(item.markdown));
  console.log(item[field]);
}
