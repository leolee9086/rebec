// 给 Lute 加 vditor_dom_to_ast 方法。
const fs = require('node:fs');
const path = 'D:/dev/rebec/src/lute/mod.rs';
let text = fs.readFileSync(path, 'utf8');
if (text.includes('pub fn vditor_dom_to_ast')) { console.log('已存在'); process.exit(0); }
const anchor = '    /// 对应 `RenderJSON`：markdown → Lute 风格的 JSON AST。';
if (!text.includes(anchor)) throw new Error('没找到锚点');
const method = [
  '    /// 只做 Vditor DOM → AST，不渲染。调试用。',
  '    pub fn vditor_dom_to_ast(&self, dom: &str) -> serde_json::Value {',
  '        vditor_dom::vditor_dom_to_ast(dom, &self.render_options)',
  '    }',
  '',
].join('\n');
text = text.replace(anchor, method + anchor);
fs.writeFileSync(path, text);
console.log('已接线');
