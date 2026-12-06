const { test } = require('node:test');
const assert = require('node:assert/strict');
const { normalizeBlockDOM: norm, compare } = require('./compare_block.cjs');
const a = '20261103120000-aaaaaaa';
const b = '20261103120001-bbbbbbb';
const c = '20261103120002-ccccccc';
const d = '20261103120003-ddddddd';
const block = id => `<div data-node-id="${id}"></div>`;

test('独立生成 ID 可以不同，但重复关系必须一致', () => {
  assert.equal(norm(block(a) + block(b), ''), norm(block(c) + block(d), ''));
  assert.notEqual(norm(block(a) + block(b), ''), norm(block(c) + block(c), ''));
});
test('输入已有 ID 必须逐字保留', () => {
  assert.notEqual(norm(block(a), a), norm(block(b), a));
});
test('引用必须指向同一个生成块', () => {
  const ref = id => `<span data-id="${id}"></span>`;
  assert.equal(norm(block(a) + block(b) + ref(a), ''), norm(block(c) + block(d) + ref(c), ''));
  assert.notEqual(norm(block(a) + block(b) + ref(a), ''), norm(block(c) + block(d) + ref(d), ''));
});
test('正文、注释与属性文本不能凭长得像 ID 就被改掉', () => {
  assert.notEqual(norm(a, ''), norm(b, ''));
  assert.notEqual(norm(`<!--${block(a)}-->`, ''), norm(`<!--${block(b)}-->`, ''));
  assert.notEqual(norm(`<div title='data-node-id="${a}"'></div>`, ''), norm(`<div title='data-node-id="${b}"'></div>`, ''));
  assert.notEqual(norm(`<span data-id="${a}"></span>`, ''), norm(`<span data-id="${b}"></span>`, ''));
});
test('相邻属性含大于号不打断标签扫描', () => {
  assert.equal(norm(`<div title=">" data-node-id="${a}"></div>`, ''), norm(`<div title=">" data-node-id="${b}"></div>`, ''));
});
test('错误、缺列、缺产物和多余产物不能算通过', () => {
  const want = [
    { example: 1, markdown: '', blockDOM: '' },
    { example: 2, markdown: '', blockDOM: '!!panic: oracle' },
    { example: 3, markdown: '', blockDOM: '' },
    { example: 4, markdown: '', blockDOM: '' },
  ];
  const got = [{ example: 1, blockDOM: '' }, { example: 3 }, { example: 9, blockDOM: '' }];
  const counts = compare(want, got, 'blockDOM', 'blockDOM');
  assert.deepEqual(counts, { pass: 1, diff: 0, missing: 1, oracleError: 1, invalid: 1, extra: 1, diffs: [] });
  assert.throws(() => compare(want, [got[0], got[0]], 'blockDOM', 'blockDOM'), /重复/);
  assert.throws(() => norm(undefined, ''), TypeError);
});
