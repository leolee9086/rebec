const fs = require('node:fs');
const fixtures = JSON.parse(fs.readFileSync('D:/dev/rebec/tests/commonmark-fixtures.json', 'utf8'));
for (const ex of [4, 15, 21, 23]) {
  const c = fixtures.find((x) => x.example === ex);
  if (!c) continue;
  console.log('=== #' + ex + ' ' + JSON.stringify(c.markdown));
  console.log(c.tree);
}