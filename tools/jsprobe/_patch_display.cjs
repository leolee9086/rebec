// 一次性补丁：往 format.rs 里插入显示宽度函数（PowerShell 的 here-string 太难写）。
const fs = require('node:fs');
const path = 'D:/dev/rebec/src/lute/format.rs';
let text = fs.readFileSync(path, 'utf8');
const anchor = '/// 对应 ast.Node.TokenLen：子树里所有 Tokens 的字节数之和。';
if (!text.includes(anchor)) throw new Error('没找到锚点');
const add = [
  '/// 单个字符串的显示宽度：非 ASCII 算 2 格。',
  'fn text_display_width(text: &str) -> usize {',
  '    text.chars()',
  '        .map(|ch| if ch.len_utf8() > 1 { 2 } else { 1 })',
  '        .sum()',
  '}',
  '',
  '/// 子树的显示宽度。表格列宽用的是这个，不是字节数——',
  '/// `| 表头 |` 和 `| item1 |` 要能对齐。',
  'fn subtree_display_width(node: &Value) -> usize {',
  '    let mut total = text_display_width(&String::from_utf8_lossy(&data_bytes(node)));',
  '    if let Some(children) = node.get("Children").and_then(Value::as_array) {',
  '        for child in children {',
  '            total += subtree_display_width(child);',
  '        }',
  '    }',
  '    total',
  '}',
  '',
].join('\n');
text = text.replace(anchor, add + anchor);
fs.writeFileSync(path, text);
console.log('已插入');
