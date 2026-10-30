const fs = require('node:fs');
const fixtures = JSON.parse(fs.readFileSync('D:/dev/rebec/tests/commonmark-fixtures.json', 'utf8'));
for (const ex of [130, 540]) {
  const c = fixtures.find((x) => x.example === ex);
  if (!c) { console.log('#' + ex + ' 不在 fixtures 里'); continue; }
  console.log('=== #' + ex + ' ' + JSON.stringify(c.markdown));
  const tree = JSON.parse(c.tree);
  const walk = (n, d) => {
    console.log('  '.repeat(d) + n.Type + (n.Data !== undefined ? ' Data=' + JSON.stringify(n.Data) : ''));
    for (const x of n.Children ?? []) walk(x, d + 1);
  };
  walk(tree, 1);
}