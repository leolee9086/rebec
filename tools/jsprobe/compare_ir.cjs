const fs = require('node:fs');
const vm = require('node:vm');
const code = fs.readFileSync('D:/dev/vditor/dist/js/lute/lute.min.js', 'utf8');
globalThis.window = globalThis;
vm.runInThisContext(code, { filename: 'lute.min.js' });
const Lute = globalThis.window.Lute ?? globalThis.Lute;
const engine = Lute.New();
const fixtures = JSON.parse(fs.readFileSync('D:/dev/rebec/tests/commonmark-fixtures.json', 'utf8'));
const actual = JSON.parse(fs.readFileSync('D:/dev/rebec/tools/jsprobe/rebec-ir.json', 'utf8'));

// 命令行：node compare_ir.cjs [样本数] [只看某个 example 号]
const sampleLimit = Number(process.argv[2] ?? 8);
const only = process.argv[3] ? Number(process.argv[3]) : null;

let bad = 0;
const samples = [];
for (let i = 0; i < fixtures.length; i++) {
  const markdown = fixtures[i].markdown ?? '';
  const want = engine.Md2VditorIRDOM(markdown);
  const got = actual[i]?.html ?? '';
  if (want !== got) {
    bad++;
    if (only !== null ? fixtures[i].example === only : samples.length < sampleLimit) {
      samples.push({ example: fixtures[i].example, markdown, want, got });
    }
  }
}

// 找第一个不同的位置，打印它前后一段，这样才知道差在哪儿
function firstDiff(a, b) {
  const n = Math.min(a.length, b.length);
  for (let i = 0; i < n; i++) if (a[i] !== b[i]) return i;
  return a.length === b.length ? -1 : n;
}

for (const s of samples) {
  console.log('#' + s.example + ' ' + JSON.stringify(s.markdown).slice(0, 70));
  const at = firstDiff(s.want, s.got);
  if (at < 0) {
    console.log('   （两者相同）');
    continue;
  }
  const from = Math.max(0, at - 40);
  console.log('   差异位置 ' + at + '（Lute 长度 ' + s.want.length + '，rebec 长度 ' + s.got.length + '）');
  console.log('   Lute  ...' + JSON.stringify(s.want.slice(from, at + 80)));
  console.log('   rebec ...' + JSON.stringify(s.got.slice(from, at + 80)));
}
console.log('共 ' + fixtures.length + ' 条，不一致 ' + bad + ' 条');