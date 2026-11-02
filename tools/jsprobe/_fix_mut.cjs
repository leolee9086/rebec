// 修一处：vditor_dom_to_md 里还在用 &dom。
const fs = require('node:fs');
const path = 'D:/dev/rebec/src/lute/vditor_dom.rs';
let text = fs.readFileSync(path, 'utf8');
const from = '    let (dom, root) = parse_html(&cleaned);';
const to = '    let (mut dom, root) = parse_html(&cleaned);';
if (!text.includes(from)) throw new Error('没找到 parse_html 那行');
text = text.replace(from, to);
text = text.replace('gen_ast(&dom, child, &mut builder, options);', 'gen_ast(&mut dom, child, &mut builder, options);');
fs.writeFileSync(path, text);
console.log('已修');
