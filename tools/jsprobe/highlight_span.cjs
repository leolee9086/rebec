// 从 renderprobe 的基准里抽出代码块高亮片段，便于逐字符对比分词。
//
// 用法：node highlight_span.cjs <基准.json> <用例号,...>
const fs = require('node:fs');

const file = process.argv[2];
const want = process.argv[3].split(',').map((x) => Number(x));
const data = JSON.parse(fs.readFileSync(file, 'utf8'));

for (const item of data) {
  if (!want.includes(item.example)) continue;
  console.log('===== #' + item.example + ' ' + JSON.stringify(item.markdown));
  const html = item.md2html;
  const at = html.indexOf('highlight-chroma');
  if (at < 0) {
    console.log('(没有高亮)');
    continue;
  }
  const from = html.lastIndexOf('<pre', at);
  const to = html.indexOf('</code>', at);
  console.log(html.slice(from, to + 7));
}
