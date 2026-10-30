const { execFileSync } = require('node:child_process');
const exe = 'D:/dev/rebec/target/release/rebec.exe';
const cases = ['```\n```', '```\n\n```', '```ruby\nx\n```'];
for (const md of cases) {
  const out = execFileSync(exe, ['md2html', md], { encoding: 'utf8' });
  console.log(JSON.stringify(md) + ' => ' + JSON.stringify(out));
}