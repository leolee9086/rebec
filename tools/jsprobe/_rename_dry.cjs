// 把 vditor_ir_dom.rs 里的 text_content 换成 dom_text（对应 Go 的 util.DomText）。
// 支持 --apply 才真正写回，默认只 dry-run 打印。
const fs = require('node:fs');
const path = 'D:/dev/rebec/src/lute/vditor_ir_dom.rs';
const apply = process.argv.includes('--apply');
const raw = fs.readFileSync(path, 'utf8');
const count = (raw.match(/\.text_content\(/g) || []).length;
console.log('将替换', count, '处');
for (const line of raw.split('\n')) {
  if (line.includes('.text_content(')) console.log('  ', line.trim());
}
if (!apply) {
  console.log('（dry-run，加 --apply 才写回）');
} else {
  const out = raw.replace(/\.text_content\(/g, '.dom_text(');
  fs.writeFileSync(path, out);
  console.log('已写回');
}
