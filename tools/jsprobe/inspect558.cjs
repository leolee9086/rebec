const fs = require('node:fs');
const fixtures = JSON.parse(fs.readFileSync('D:/dev/rebec/tests/commonmark-fixtures.json', 'utf8'));
const c = fixtures.find((x) => x.example === 558);
console.log(c.tree);