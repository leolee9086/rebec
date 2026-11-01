// 统计剩余 md2html 差异里高亮那一类到底需要多少工作：
// 分三档——只要补 code 的 class、只要加行包装、必须真的分词。
const d = require('D:/dev/rebec/tools/jsprobe/diff-vs-go.json');

const list = d.md2html.list.filter(
  (x) => x.want.includes('highlight-chroma') || x.got.includes('highlight-chroma'),
);
// 去掉行包装后还剩不剩 token span
const TOKEN_SPAN = /<span class="highlight-(?!line\b|cl\b)[a-z0-9]+">/;

let onlyClass = 0;
let lineWrap = 0;
let tokenize = 0;
const langs = {};
for (const x of list) {
  if (TOKEN_SPAN.test(x.want)) {
    tokenize++;
  } else if (x.want.includes('highlight-line')) {
    lineWrap++;
  } else {
    onlyClass++;
  }
  const m = x.markdown.match(/```([\w+-]*)/);
  const key = m ? m[1] || '(空)' : '(缩进块)';
  langs[key] = (langs[key] || 0) + 1;
}
console.log(
  '总数 ' + list.length +
    '：只需补 class ' + onlyClass +
    '，只需加行包装 ' + lineWrap +
    '，必须分词 ' + tokenize,
);
console.log('语言分布 ' + JSON.stringify(langs));

console.log('--- 需要分词的样本 ---');
for (const x of list.filter((y) => TOKEN_SPAN.test(y.want)).slice(0, 8)) {
  console.log('#' + x.example + ' ' + JSON.stringify(x.markdown).slice(0, 60));
}
