const fs = require('node:fs');
const vm = require('node:vm');
const code = fs.readFileSync('D:/dev/vditor/dist/js/lute/lute.min.js', 'utf8');
globalThis.window = globalThis;
vm.runInThisContext(code, { filename: 'lute.min.js' });
const Lute = globalThis.window.Lute ?? globalThis.Lute;
const md = '[foo](/bar\\* "ti\\*tle")';

const a = Lute.New();
console.log('不设 WYSIWYG 的 VDOM: ' + JSON.stringify(a.Md2VditorDOM(md)));
console.log('  同一引擎的 JSON   : ' + JSON.stringify(a.RenderJSON(md)));

const b = Lute.New();
b.SetVditorWYSIWYG(true);
console.log('设了 WYSIWYG 的 VDOM: ' + JSON.stringify(b.Md2VditorDOM(md)));
console.log('  同一引擎的 JSON   : ' + JSON.stringify(b.RenderJSON(md)));