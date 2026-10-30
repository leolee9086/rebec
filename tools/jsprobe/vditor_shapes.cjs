const fs = require('node:fs');
const vm = require('node:vm');
const code = fs.readFileSync('D:/dev/vditor/dist/js/lute/lute.min.js', 'utf8');
globalThis.window = globalThis;
vm.runInThisContext(code, { filename: 'lute.min.js' });
const Lute = globalThis.window.Lute ?? globalThis.Lute;
const engine = Lute.New();
engine.SetVditorWYSIWYG(true);
const cases = ['# hi', 'para text', '**bold** and *em*', '`code` span', '- a\n- b', '1. one', '> quote', '```js\nx\n```', '---', '[link](https://a.com)', '![alt](b.png)', 'a\nb'];
for (const md of cases) {
  console.log(JSON.stringify(md) + ' =>');
  console.log('  ' + JSON.stringify(engine.Md2VditorDOM(md)));
}