// 从 Go 源码里抽出三个渲染器各自注册了哪些节点类型，生成 src/lute/registered.rs。
//
// 为什么要抽而不是手抄：Lute 对没有注册渲染函数的节点会输出
// `not found render function for node [type=…, Tokens=…]`，
// “哪些类型算已注册”直接决定输出对不对，手抄一份迟早会错。
//
// 用法：node tools/jsprobe/gen_registered.cjs
const fs = require('node:fs');

const BASE = 'C:/Users/al765/go/pkg/mod/github.com/88250/lute@v1.7.9-0.20260926021905-c8cee1b0c658/render/';
const FILES = {
  HTML: 'html_renderer.go',
  WYSIWYG: 'vditor_wysiwyg_renderer.go',
  IR: 'vditor_ir_renderer.go',
  SV: 'vditor_sv_renderer.go',
  FORMAT: 'format_renderer.go',
};
const OUT = 'D:/dev/rebec/src/lute/registered.rs';

const header = `//! 三个渲染器各自注册了哪些节点类型。
//!
//! 本文件由 tools/jsprobe/gen_registered.cjs 从 Go 源码机械生成，不要手改。
//!
//! 为什么需要它：Lute 对**没有**登记渲染函数的节点会输出
//! \`not found render function for node [type=…, Tokens=…]\`，
//! 所以“某个类型到底算不算已注册”直接决定输出对不对。

`;

let out = header;
for (const [name, file] of Object.entries(FILES)) {
  const text = fs.readFileSync(BASE + file, 'utf8');
  const types = [
    ...new Set([...text.matchAll(/ret\.RendererFuncs\[ast\.(\w+)\]/g)].map((m) => m[1])),
  ];
  out += `pub const ${name}: &[&str] = &[\n`;
  for (let i = 0; i < types.length; i += 4) {
    out += '    ' + types.slice(i, i + 4).map((t) => `"${t}"`).join(', ') + ',\n';
  }
  out += '];\n\n';
}

out += `/// 判断某个节点类型是不是该渲染器登记过的。
pub fn is_registered(list: &[&str], node_type: &str) -> bool {
    list.contains(&node_type)
}

/// 对应 renderDefault：Lute 找不到渲染函数时写出的字面量。
///
/// 它是逐字输出到结果里的，所以内容必须一模一样；
/// 这个字符串也是发现“节点被默默丢掉”的最直接线索。
pub fn not_found(node_type: &str, tokens: &[u8]) -> String {
    format!(
        "not found render function for node [type={}, Tokens={}]",
        node_type,
        String::from_utf8_lossy(tokens)
    )
}
`;

fs.writeFileSync(OUT, out);
console.log('已生成 ' + OUT);
