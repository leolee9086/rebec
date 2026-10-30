const { execFileSync } = require('node:child_process');
const exe = 'D:/dev/rebec/target/release/rebec.exe';
try {
  const out = execFileSync(exe, ['md2html', '```ruby\nx\n```'], { encoding: 'utf8' });
  console.log('OUT: ' + JSON.stringify(out));
} catch (e) { console.log('ERR: ' + e.stderr); }