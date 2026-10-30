// 对照 Lute 的 render.Space0 与 rebec 的 space0。
import { readFileSync } from 'node:fs';
import { execFileSync } from 'node:child_process';
import { join } from 'node:path';

const here = 'D:/dev/rebec/tools/spaceprobe';
const pairs = JSON.parse(readFileSync(join(here, 'lute-space.json'), 'utf8'));
const input = pairs.map((p) => p.in).join('\n') + '\n';
const exe = 'D:/dev/rebec/target/release/rebec.exe';
const out = execFileSync(exe, ['space'], { input, encoding: 'utf8' });
const ours = out.split('\n');

let bad = 0;
for (let i = 0; i < pairs.length; i++) {
  const expected = pairs[i].out;
  const actual = ours[i] ?? '';
  if (expected !== actual) {
    bad++;
    console.log('#' + i + ' 输入 ' + JSON.stringify(pairs[i].in));
    console.log('   Lute  ' + JSON.stringify(expected));
    console.log('   rebec ' + JSON.stringify(actual));
  }
}
console.log('共 ' + pairs.length + ' 条，不一致 ' + bad + ' 条');
