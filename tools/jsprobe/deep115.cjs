// 单条深挖：拿 2197 条里的 #115-118，逐字节看差异。
const fs = require('node:fs');
const vm = require('node:vm');

const code = fs.readFileSync('D:/dev/vditor/dist/js/lute/lute.min.js', 'utf8');
globalThis.window = globalThis;
vm.runInThisContext(code, { filename: 'lute.min.js' });
const Lute = globalThis.window.Lute ?? globalThis.Lute;
const engine = Lute.New();

const cases = JSON.parse(fs.readFileSync('D:/dev/dsh-session-sy/.tmp-import/lute-cases.json', 'utf8'));
const actual = JSON.parse(fs.readFileSync('D:/dev/rebec/tools/jsprobe/rebec-md2html-2197.json', 'utf8'));

for (const want of [115, 116, 117, 118]) {
  const i = cases.findIndex((c) => c.example === want);
  if (i < 0) { console.log('#' + want + ' 找不到'); continue; }
  const md = cases[i].markdown;
  console.log('#' + want + ' ' + JSON.stringify(md));
  console.log('  Lute  ' + JSON.stringify(engine.Md2HTML(md)));
  console.log('  rebec ' + JSON.stringify(actual[i].html));
}