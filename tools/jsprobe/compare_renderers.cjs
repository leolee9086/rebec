// 拿 Lute 自己 test/*.go 里抽出来的 2197 条语料，扩三个渲染器的判据。
//
// 这批用例原本只带 RenderJSON 的期望值，没有渲染器输出，
// 所以这里现算：用 Vditor 真正加载的 lute.min.js 当基准。
//
// 用法：node compare_renderers.cjs
const fs = require('node:fs');
const vm = require('node:vm');

const code = fs.readFileSync('D:/dev/vditor/dist/js/lute/lute.min.js', 'utf8');
globalThis.window = globalThis;
vm.runInThisContext(code, { filename: 'lute.min.js' });
const Lute = globalThis.window.Lute ?? globalThis.Lute;
const engine = Lute.New();

const cases = JSON.parse(
  fs.readFileSync('D:/dev/dsh-session-sy/.tmp-import/lute-cases.json', 'utf8'),
);
const actual = {
  md2html: JSON.parse(fs.readFileSync('D:/dev/rebec/tools/jsprobe/rebec-md2html-2197.json', 'utf8')),
  vditor: JSON.parse(fs.readFileSync('D:/dev/rebec/tools/jsprobe/rebec-vditor-2197.json', 'utf8')),
  ir: JSON.parse(fs.readFileSync('D:/dev/rebec/tools/jsprobe/rebec-ir-2197.json', 'utf8')),
};
const methods = {
  md2html: (md) => engine.Md2HTML(md),
  vditor: (md) => engine.Md2VditorDOM(md),
  ir: (md) => engine.Md2VditorIRDOM(md),
};

const stats = {};
for (const name of Object.keys(methods)) stats[name] = { bad: 0, samples: [] };

for (let i = 0; i < cases.length; i++) {
  const markdown = cases[i].markdown ?? '';
  for (const name of Object.keys(methods)) {
    let want;
    try {
      want = methods[name](markdown);
    } catch (err) {
      // lute.min.js 自己抛错的不算我们的问题，跳过
      continue;
    }
    const got = actual[name][i]?.html ?? '';
    if (want !== got) {
      stats[name].bad++;
      if (stats[name].samples.length < 5) {
        stats[name].samples.push({
          example: cases[i].example,
          file: cases[i].file,
          markdown,
          want,
          got,
        });
      }
    }
  }
}

function firstDiff(a, b) {
  const n = Math.min(a.length, b.length);
  for (let i = 0; i < n; i++) if (a[i] !== b[i]) return i;
  return a.length === b.length ? -1 : n;
}

for (const name of Object.keys(methods)) {
  const s = stats[name];
  console.log('=== ' + name + ' === ' + (cases.length - s.bad) + '/' + cases.length);
  for (const sample of s.samples) {
    console.log('  #' + sample.example + ' [' + sample.file + '] ' + JSON.stringify(sample.markdown).slice(0, 60));
    const at = firstDiff(sample.want, sample.got);
    if (at < 0) continue;
    const from = Math.max(0, at - 30);
    console.log('    位置 ' + at + '  Lute ...' + JSON.stringify(sample.want.slice(from, at + 60)));
    console.log('              rebec ...' + JSON.stringify(sample.got.slice(from, at + 60)));
  }
}