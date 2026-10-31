// 用 Vditor 真正加载的 lute.min.js 对比 Md2VditorDOM。
//
// 注意：Vditor 的 setLute 不调 SetVditorWYSIWYG——那个开关会改变解析器
// （链接目标保留反斜杠），设了就和真实使用不一致。
const fs = require('node:fs');
const vm = require('node:vm');
const code = fs.readFileSync('D:/dev/vditor/dist/js/lute/lute.min.js', 'utf8');
globalThis.window = globalThis;
vm.runInThisContext(code, { filename: 'lute.min.js' });
const Lute = globalThis.window.Lute ?? globalThis.Lute;

const engine = Lute.New();

const fixtures = JSON.parse(fs.readFileSync('D:/dev/rebec/tests/commonmark-fixtures.json', 'utf8'));
const actual = JSON.parse(fs.readFileSync('D:/dev/rebec/tools/jsprobe/rebec-vditor.json', 'utf8'));

let bad = 0;
const samples = [];
for (let i = 0; i < fixtures.length; i++) {
  const markdown = fixtures[i].markdown ?? '';
  const want = engine.Md2VditorDOM(markdown);
  const got = actual[i]?.html ?? '';
  if (want !== got) {
    bad++;
    if (samples.length < 10) samples.push({ example: fixtures[i].example, markdown, want, got });
  }
}
for (const s of samples) {
  console.log('#' + s.example + ' ' + JSON.stringify(s.markdown).slice(0, 70));
  console.log('   Lute  ' + JSON.stringify(s.want).slice(0, 200));
  console.log('   rebec ' + JSON.stringify(s.got).slice(0, 200));
}
console.log('共 ' + fixtures.length + ' 条，不一致 ' + bad + ' 条');