const fs = require('node:fs');
const vm = require('node:vm');
const code = fs.readFileSync('D:/dev/vditor/dist/js/lute/lute.min.js', 'utf8');
globalThis.window = globalThis;
vm.runInThisContext(code, { filename: 'lute.min.js' });
const Lute = globalThis.window.Lute ?? globalThis.Lute;
const engine = Lute.New();
const cases = ['# hi', 'para text', '**bold** and *em*', '- a\n- b', '```js\nx\n```', '[link](https://a.com)', '![alt](b.png)', '`code` span', '> quote'];
for (const md of cases) {
  console.log(JSON.stringify(md) + ' =>');
  console.log('  IR: ' + JSON.stringify(engine.Md2VditorIRDOM(md)));
}