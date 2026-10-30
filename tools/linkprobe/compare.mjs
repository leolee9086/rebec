import { readFileSync } from 'node:fs';
import { execFileSync } from 'node:child_process';

const here = 'D:/dev/rebec/tools/linkprobe';
const expected = JSON.parse(readFileSync(here + '/lute-link.json', 'utf8'));
const input = expected.map((row) => row.in).join('\n') + '\n';
const out = execFileSync('D:/dev/rebec/target/release/rebec.exe', ['link'], { input, encoding: 'utf8' });
const actual = JSON.parse(out);

let bad = 0;
for (let i = 0; i < expected.length; i++) {
  const e = expected[i];
  const a = actual[i] ?? {};
  if (e.valid !== a.valid || e.dest !== a.dest) {
    bad++;
    console.log(JSON.stringify(e.in));
    console.log('   Lute  valid=' + e.valid + ' dest=' + JSON.stringify(e.dest));
    console.log('   rebec valid=' + a.valid + ' dest=' + JSON.stringify(a.dest));
  }
}
console.log('共 ' + expected.length + ' 条，不一致 ' + bad + ' 条');
