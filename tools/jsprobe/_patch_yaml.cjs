// 一次性补丁：往 format.rs 里插入 YAML 头渲染分支。
const fs = require('node:fs');
const path = 'D:/dev/rebec/src/lute/format.rs';
let text = fs.readFileSync(path, 'utf8');
const anchor = '            "NodeFootnotesRef" => {';
if (!text.includes(anchor)) throw new Error('没找到插入锚点');
const yaml = [
  '            "NodeYamlFrontMatter" => {',
  '                self.newline();',
  '                Status::Continue',
  '            }',
  '            "NodeYamlFrontMatterOpenMarker" | "NodeYamlFrontMatterCloseMarker" => {',
  '                self.write_str("---");',
  '                self.write_str("\\n");',
  '                Status::Continue',
  '            }',
  '            "NodeYamlFrontMatterContent" => {',
  '                let tokens = data_bytes(node);',
  '                self.write(&tokens);',
  '                self.write_str("\\n");',
  '                Status::Continue',
  '            }',
  ''
].join('\n');
text = text.replace(anchor, yaml + anchor);
fs.writeFileSync(path, text);
console.log('YAML 已插入');
