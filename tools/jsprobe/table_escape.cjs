// 表格转义竖线的对照测试。避开 pwsh 的转义问题，全部在 Node 里跑。
const fs = require('node:fs');
const vm = require('node:vm');
const { execFileSync } = require('node:child_process');

const cases = [
  '| a | b |\n| - | - |\n',
  '| a\\|b | c |\n| - | - |\n',
  '| $x$ | c |\n| - | - |\n',
  '| $a\\|b$ | c |\n| - | - |\n',
  '| `a\\|b` | c |\n| - | - |\n',
];

fs.writeFileSync('D:/dev/rebec/.tmp-t3.json', JSON.stringify(cases.map((markdown, i) => ({ example: i + 1, markdown }))));

const code = fs.readFileSync('D:/dev/vditor/dist/js/lute/lute.min.js', 'utf8');
globalThis.window = globalThis;
vm.runInThisContext(code, { filename: 'lute.min.js' });
const Lute = globalThis.window.Lute ?? globalThis.Lute;
const engine = Lute.New();

const rebecOut = execFileSync('D:/dev/rebec/target/release/examples/lutecases.exe', ['D:/dev/rebec/.tmp-t3.json'], { encoding: 'utf8' });
console.log(rebecOut.split('\n').slice(0, 3).join('\n'));
for (let i = 0; i < cases.length; i++) {
  const want = engine.RenderJSON(cases[i]);
  console.log('#' + (i + 1) + ' ' + JSON.stringify(cases[i]));
  console.log('   Lute  ' + want.slice(0, 220));
}