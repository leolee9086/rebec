// 注册 vditor_dom 模块，并给 Lute 加 vditor_dom_to_md 方法。
const fs = require('node:fs');
const path = 'D:/dev/rebec/src/lute/mod.rs';
let text = fs.readFileSync(path, 'utf8');
if (!text.includes('pub mod vditor_dom;')) {
  const anchor = 'pub mod vditor_ir;';
  if (!text.includes(anchor)) throw new Error('没找到模块锚点');
  text = text.replace(anchor, 'pub mod vditor_dom;\n' + anchor);
}
if (!text.includes('pub fn vditor_dom_to_md')) {
  const anchor2 = '    /// 对应 `RenderJSON`：markdown → Lute 风格的 JSON AST。';
  if (!text.includes(anchor2)) throw new Error('没找到方法锚点');
  const method = [
    '    /// 对应 `VditorDOM2Md`：Vditor DOM → markdown。',
    '    pub fn vditor_dom_to_md(&self, dom: &str) -> String {',
    '        vditor_dom::vditor_dom_to_md(dom, &self.render_options)',
    '    }',
    '',
  ].join('\n');
  text = text.replace(anchor2, method + anchor2);
}
fs.writeFileSync(path, text);
console.log('已接线');
