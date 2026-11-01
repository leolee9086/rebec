const fs = require('node:fs');
const vm = require('node:vm');
const NL = String.fromCharCode(10);
const code = fs.readFileSync('D:/dev/vditor/dist/js/lute/lute.min.js', 'utf8');
globalThis.window = globalThis;
vm.runInThisContext(code, { filename: 'lute.min.js' });
const Lute = globalThis.window.Lute ?? globalThis.Lute;
const engine = Lute.New();

const cases = [
  '| $foo' + '\\' + '|bar$ |' + NL + '| - |' + NL,
  '| a' + '\\' + '|b |' + NL + '| - |' + NL,
  '| $x$ |' + NL + '| - |' + NL,
];
const fixtures = cases.map((markdown, i) => ({ example: i + 1, markdown, tree: engine.RenderJSON(markdown) }));
fs.writeFileSync('D:/dev/rebec/.tmp-cf2.json', JSON.stringify(fixtures));
for (const f of fixtures) {
  console.log('#' + f.example + ' ' + JSON.stringify(f.markdown));
  console.log('   ' + f.tree.slice(0, 180));
}