// 用 Vditor 真正加载的 lute.min.js 生成 Md2HTML 对照数据。
//
// lute.min.js 是 gopherjs 产物，开头会做全局对象探测：
//   typeof window != "undefined" ? $global = window : ...
//   if ($global === void 0 || $global.Array === void 0) throw
// 所以 window 必须是真实全局对象，不能给个空壳。
const fs = require('node:fs');
const vm = require('node:vm');

const code = fs.readFileSync('D:/dev/vditor/dist/js/lute/lute.min.js', 'utf8');
globalThis.window = globalThis;
vm.runInThisContext(code, { filename: 'lute.min.js' });

const Lute = globalThis.window.Lute ?? globalThis.Lute;
if (!Lute) {
  console.error('没有找到 Lute 导出');
  process.exit(1);
}
console.log('Lute 已加载');

const engine = Lute.New();
const cases = [
  '# hi',
  'para text',
  '**bold** and *em*',
  '`code` span',
  '- a\n- b',
  '1. one\n2. two',
  '> quote',
  '[link](https://a.com)',
  '![alt](b.png)',
  '```js\nvar x = 1\n```',
  '    indented code',
  '---',
];
for (const md of cases) {
  console.log(JSON.stringify(md) + ' => ' + JSON.stringify(engine.Md2HTML(md)));
}
