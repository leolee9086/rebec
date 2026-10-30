const { execFileSync } = require('node:child_process');
const exe = 'D:/dev/rebec/target/release/rebec.exe';
const out = execFileSync(exe, ['parse', '```ruby\nx\n```', '--config', 'default'], { encoding: 'utf8' });
console.log(out);