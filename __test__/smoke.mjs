// napi 冒烟测试：确认 .node 能被 Node 加载，五个导出都在。
import { createRequire } from 'node:module';
const require = createRequire(import.meta.url);
const rebec = require('../rebec.node');

console.log('version      =', rebec.version());
console.log('导出清单     =', Object.keys(rebec).sort().join(', '));

const tree = JSON.parse(rebec.parseMarkdownToJson('# hi\n\n- a\n- b', 'default'));
console.log('parse_to_json =', tree.Type, 'children=' + tree.Children.length);

const same = JSON.parse(rebec.parseMarkdown('**x**', 'default'));
console.log('parse        =', JSON.stringify(same).slice(0, 80));

try {
  rebec.parseMarkdown('x', '不存在的配置');
} catch (error) {
  console.log('非法配置报错 =', error.message);
}
