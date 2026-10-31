const fs = require('node:fs');
const vm = require('node:vm');
const code = fs.readFileSync('D:/dev/vditor/dist/js/lute/lute.min.js', 'utf8');
globalThis.window = globalThis;
vm.runInThisContext(code, { filename: 'lute.min.js' });
const Lute = globalThis.window.Lute ?? globalThis.Lute;
console.log('Version: ' + Lute.Version);
const e = Lute.New();
console.log('引擎上的方法: ' + Object.keys(e).filter((k) => k.startsWith('Md2') || k.startsWith('HTML2') || k.startsWith('Vditor') || k.startsWith('Spin')).sort().join(', '));