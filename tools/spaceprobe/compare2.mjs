import { readFileSync } from 'node:fs';
import { execFileSync } from 'node:child_process';
import { join } from 'node:path';

const here = 'D:/dev/rebec/tools/spaceprobe';
const pairs = JSON.parse(readFileSync(join(here, 'lute-space2.json'), 'utf8'));
const input = pairs.map((p) => p.in).join('\n') + '\n';
const out = execFileSync('D:/dev/rebec/target/release/rebec.exe', ['space'], { input, encoding: 'utf8', maxBuffer: 1 << 28 });
const ours = out.split('\n');

let bad = 0;
const samples = [];
for (let i = 0; i < pairs.length; i++) {
  if (pairs[i].out !== (ours[i] ?? '')) {
    bad++;
    if (samples.length < 15) {
      samples.push([pairs[i].in, pairs[i].out, ours[i] ?? '']);
    }
  }
}
for (const [input, expected, actual] of samples) {
  console.log('输入 ' + JSON.stringify(input));
  console.log('   Lute  ' + JSON.stringify(expected));
  console.log('   rebec ' + JSON.stringify(actual));
}
console.log('共 ' + pairs.length + ' 条，不一致 ' + bad + ' 条');
