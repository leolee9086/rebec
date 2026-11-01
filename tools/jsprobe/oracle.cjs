// 单条／批量查 Lute 真实输出的小工具：拿不准某个 markdown 在 Vditor 里到底会渲染成什么时用它。
//
// 判据是 Vditor 真正加载的 lute.min.js，加载方式和 Vditor 一致（window 指向 globalThis）。
// 注意：不要传空壳 window，gopherjs 会报 no global object found。
//
// 用法：
//   node oracle.cjs <file.md> [方法名...]
//   echo 内容 | node oracle.cjs - ir
// 方法名：md2html | vditor | ir | sv | json（默认全跑）
const fs = require('node:fs');
const vm = require('node:vm');

const LUTE_JS = 'D:/dev/vditor/dist/js/lute/lute.min.js';

const code = fs.readFileSync(LUTE_JS, 'utf8');
globalThis.window = globalThis;
vm.runInThisContext(code, { filename: 'lute.min.js' });
const Lute = globalThis.window.Lute ?? globalThis.Lute;
const engine = Lute.New();

const methods = {
  md2html: (md) => engine.Md2HTML(md),
  vditor: (md) => engine.Md2VditorDOM(md),
  ir: (md) => engine.Md2VditorIRDOM(md),
  sv: (md) => engine.Md2VditorSVDOM(md),
  json: (md) => engine.RenderJSON(md),
};

const file = process.argv[2];
if (!file) {
  console.error('用法: node oracle.cjs <file.md|-> [md2html|vditor|ir|sv|json ...]');
  process.exit(2);
}
const source = file === '-' ? fs.readFileSync(0, 'utf8') : fs.readFileSync(file, 'utf8');
const wanted = process.argv.slice(3);
const names = wanted.length > 0 ? wanted : Object.keys(methods);

for (const name of names) {
  if (!methods[name]) {
    console.error('未知方法: ' + name);
    process.exit(2);
  }
  let out;
  try {
    out = methods[name](source);
  } catch (err) {
    console.log('=== ' + name + ' === oracle 抛错: ' + err.message);
    continue;
  }
  console.log('=== ' + name + ' ===');
  console.log(out);
  console.log('--- repr: ' + JSON.stringify(out));
}
