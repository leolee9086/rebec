const fs = require('node:fs');
const vm = require('node:vm');
const code = fs.readFileSync('D:/dev/vditor/dist/js/lute/lute.min.js', 'utf8');
globalThis.window = globalThis;
vm.runInThisContext(code, { filename: 'lute.min.js' });
const Lute = globalThis.window.Lute ?? globalThis.Lute;
const engine = Lute.New();
const cases = ['```ruby\nx\n```', '```\n```', '```\n\n```', '[ẞ]\n\n[SS]: /url\n', '[SS]\n\n[SS]: /url\n'];
for (const md of cases) {
  const json = engine.RenderJSON(md);
  const tree = JSON.parse(json);
  console.log('=== ' + JSON.stringify(md));
  console.log('HTML: ' + JSON.stringify(engine.Md2HTML(md)));
  const walk = (n, depth) => {
    console.log('  '.repeat(depth) + n.Type + (n.Data !== undefined ? ' Data=' + JSON.stringify(n.Data) : '') + (n.CodeBlockInfo !== undefined ? ' Info=' + JSON.stringify(n.CodeBlockInfo) : ''));
    for (const c of n.Children ?? []) walk(c, depth + 1);
  };
  walk(tree, 1);
}