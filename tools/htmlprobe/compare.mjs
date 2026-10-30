import { readFileSync } from 'node:fs';
import { execFileSync } from 'node:child_process';

const here = 'D:/dev/rebec/tools/htmlprobe';
const expected = JSON.parse(readFileSync(here + '/lute-html.json', 'utf8'));
const input = expected.map((row) => row.in).join('\n') + '\n';
const exe = 'D:/dev/rebec/target/release/rebec.exe';

const modes = [
  ['escape', 'escaped'],
  ['attr', 'attrVal'],
  ['encode', 'encoded'],
  ['decode', 'decoded'],
];

let total = 0;
for (const [mode, key] of modes) {
  const out = execFileSync(exe, ['html', mode], { input, encoding: 'utf8' });
  const actual = JSON.parse(out);
  let bad = 0;
  for (let i = 0; i < expected.length; i++) {
    const want = expected[i][key];
    const got = (actual[i] ?? {}).out ?? '';
    if (want !== got) {
      bad++;
      if (bad <= 3) {
        console.log('[' + mode + '] ' + JSON.stringify(expected[i].in));
        console.log('   Lute  ' + JSON.stringify(want));
        console.log('   rebec ' + JSON.stringify(got));
      }
    }
  }
  console.log(mode + ': ' + expected.length + ' 条，不一致 ' + bad);
  total += bad;
}
console.log('合计不一致 ' + total);
