// Md2BlockDOM 差分：只归一化输出中声明、且未出现在 Markdown 输入里的块 ID。
// 输入 ID、普通文本里的 ID 形字符串及重复/引用关系必须保留。
// 用法：node compare_block.cjs <基准.json> <产物.json> blockDOM blockDOM [打印数]
const fs = require('node:fs');
const ID_SOURCE = String.raw`\d{14}-[a-z0-9]{7}`;

function normalizeBlockDOM(text, markdown) {
  if (typeof text !== 'string' || typeof markdown !== 'string') {
    throw new TypeError('BlockDOM 和原始 Markdown 必须是字符串');
  }
  const protectedIds = new Set(markdown.match(new RegExp(ID_SOURCE, 'g')) || []);
  const generated = new Map();
  // 只从真实开标签的 data-node-id 属性认领新 ID；跳过注释，允许属性值含 >。
  const tags = /<!--[\s\S]*?-->|<[A-Za-z][^\s/>]*(?:[^"'<>]|"[^"]*"|'[^']*')*>/g;
  for (const match of text.matchAll(tags)) {
    if (match[0].startsWith('<!--')) continue;
    const attrs = /([^\s=<>/]+)\s*=\s*(?:"([^"]*)"|'([^']*)')/g;
    for (const attr of match[0].matchAll(attrs)) {
      const value = attr[2] ?? attr[3];
      if (attr[1] !== 'data-node-id' || !new RegExp(`^${ID_SOURCE}$`).test(value)) continue;
      if (!protectedIds.has(value) && !generated.has(value)) {
        generated.set(value, generated.size);
      }
    }
  }
  // 使用 token 数组而非固定占位字符串，避免占位符与正文碰撞。
  // 同一个生成 ID 的每次出现共用编号，不能把不同 ID 都压成同一个 ID。
  const tokens = [];
  let from = 0;
  for (const match of text.matchAll(new RegExp(ID_SOURCE, 'g'))) {
    if (!generated.has(match[0])) continue;
    tokens.push(text.slice(from, match.index), { generatedId: generated.get(match[0]) });
    from = match.index + match[0].length;
  }
  tokens.push(text.slice(from));
  return JSON.stringify(tokens);
}

function compare(want, got, wantField, gotField, limit = 5) {
  if (!Array.isArray(want) || !Array.isArray(got)) throw new TypeError('语料必须是数组');
  const gotByExample = new Map();
  for (const item of got) {
    if (item.example == null || gotByExample.has(item.example)) throw new Error('产物 example 缺失或重复');
    gotByExample.set(item.example, item);
  }
  const seen = new Set();
  const result = { pass: 0, diff: 0, missing: 0, oracleError: 0, invalid: 0, extra: 0, diffs: [] };
  for (const item of want) {
    if (item.example == null || seen.has(item.example)) throw new Error('基准 example 缺失或重复');
    seen.add(item.example);
    const expected = item[wantField];
    if (typeof expected !== 'string' || typeof item.markdown !== 'string') { result.invalid++; continue; }
    if (expected.startsWith('!!panic')) { result.oracleError++; continue; }
    if (!gotByExample.has(item.example)) { result.missing++; continue; }
    const actual = gotByExample.get(item.example)[gotField];
    if (typeof actual !== 'string') { result.invalid++; continue; }
    const w = normalizeBlockDOM(expected, item.markdown);
    const g = normalizeBlockDOM(actual, item.markdown);
    if (w === g) { result.pass++; continue; }
    result.diff++;
    if (result.diffs.length < limit) result.diffs.push({ example: item.example, markdown: item.markdown, w, g });
  }
  result.extra = [...gotByExample.keys()].filter(id => !seen.has(id)).length;
  return result;
}

if (require.main === module) {
  const [wantPath, gotPath, wantField, gotField, limitText] = process.argv.slice(2);
  // 其它入口的实际输入未必是 Markdown，禁止沿用错误的 ID 保护范围。
  if (wantField !== 'blockDOM' || gotField !== 'blockDOM') throw new Error('此脚本仅用于 Md2BlockDOM；其它转换需按实际输入建立 ID 保护集合');
  const result = compare(JSON.parse(fs.readFileSync(wantPath, 'utf8')), JSON.parse(fs.readFileSync(gotPath, 'utf8')), wantField, gotField, Number(limitText ?? 5));
  const { diffs, ...counts } = result;
  console.log(wantField, counts);
  for (const { example, markdown, w, g } of diffs) {
    let i = 0;
    while (i < w.length && i < g.length && w[i] === g[i]) i++;
    console.log('--- #' + example + ' ' + JSON.stringify(markdown).slice(0, 80));
    console.log('  W:', w.slice(Math.max(0, i - 50), i + 140));
    console.log('  G:', g.slice(Math.max(0, i - 50), i + 140));
  }
  if (result.diff || result.missing || result.invalid || result.extra) process.exitCode = 1;
}
module.exports = { normalizeBlockDOM, compare };
