// 用 Vditor 真正加载的 lute.min.js 给 fixtures 生成 Md2HTML 期望，再和 rebec 比。
const fs = require('node:fs');
const vm = require('node:vm');

const LUTE = 'D:/dev/vditor/dist/js/lute/lute.min.js';
const code = fs.readFileSync(LUTE, 'utf8');
globalThis.window = globalThis;
vm.runInThisContext(code, { filename: 'lute.min.js' });
const Lute = globalThis.window.Lute ?? globalThis.Lute;
if (!Lute) { console.error('没有找到 Lute 导出'); process.exit(1); }

const fixtures = JSON.parse(fs.readFileSync('D:/dev/rebec/tests/commonmark-fixtures.json', 'utf8'));
const engine = Lute.New();

const actualText = fs.readFileSync('D:/dev/rebec/tools/jsprobe/rebec-md2html.json', 'utf8');
const actual = JSON.parse(actualText);

let bad = 0;
const samples = [];
for (let i = 0; i < fixtures.length; i++) {
  const markdown = fixtures[i].markdown ?? '';
  const want = engine.Md2HTML(markdown);
  const got = actual[i]?.html ?? '';
  if (want !== got) {
    bad++;
    if (samples.length < 12) samples.push({ example: fixtures[i].example, markdown, want, got });
  }
}
for (const s of samples) {
  console.log('#' + s.example + ' ' + JSON.stringify(s.markdown).slice(0, 80));
  console.log('   Lute  ' + JSON.stringify(s.want).slice(0, 200));
  console.log('   rebec ' + JSON.stringify(s.got).slice(0, 200));
}
console.log('共 ' + fixtures.length + ' 条，不一致 ' + bad + ' 条');