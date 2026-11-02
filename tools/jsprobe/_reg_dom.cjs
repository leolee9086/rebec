// 在 lute/mod.rs 里注册 dom 模块。
const fs = require('node:fs');
const path = 'D:/dev/rebec/src/lute/mod.rs';
let text = fs.readFileSync(path, 'utf8');
if (text.includes('pub mod dom;')) { console.log('已存在'); process.exit(0); }
const anchor = 'pub mod format;';
if (!text.includes(anchor)) throw new Error('没找到锚点');
text = text.replace(anchor, 'pub mod dom;\n' + anchor);
fs.writeFileSync(path, text);
console.log('已注册 dom');
