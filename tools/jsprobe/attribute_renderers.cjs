// 2197 条渲染差分归因：把所有不一致按「差异签名」聚成类，而不是只看前 5 条样本。
//
// 和 compare_renderers.cjs 的区别：
//  1. oracle 自己抛错、rebec 缺产出的用例单独统计，绝不算通过；
//  2. 每条差异都算一个签名字（差异两侧的短上下文），按签名聚合出频次和样本编号；
//  3. 可以只跑某一种渲染器，也可以导出全量清单给后续逐条处理。
//
// 用法：
//   node attribute_renderers.cjs                  # 三种全跑，打印 top 20 类
//   node attribute_renderers.cjs ir               # 只跑一种
//   node attribute_renderers.cjs --dump out.json  # 写出全量差异清单
const fs = require('node:fs');
const vm = require('node:vm');

const LUTE_JS = 'D:/dev/vditor/dist/js/lute/lute.min.js';
const CASES = 'D:/dev/dsh-session-sy/.tmp-import/lute-cases.json';
const REPORT_DIR = 'D:/dev/rebec/tools/jsprobe';

const argv = process.argv.slice(2);
const dumpIndex = argv.indexOf('--dump');
const dumpPath = dumpIndex >= 0 ? argv[dumpIndex + 1] : null;
const only = argv.filter((a) => !a.startsWith('--') && a !== dumpPath);

const code = fs.readFileSync(LUTE_JS, 'utf8');
globalThis.window = globalThis;
vm.runInThisContext(code, { filename: 'lute.min.js' });
const Lute = globalThis.window.Lute ?? globalThis.Lute;
const engine = Lute.New();

const cases = JSON.parse(fs.readFileSync(CASES, 'utf8'));
const actual = {
  md2html: JSON.parse(fs.readFileSync(REPORT_DIR + '/rebec-md2html-2197.json', 'utf8')),
  vditor: JSON.parse(fs.readFileSync(REPORT_DIR + '/rebec-vditor-2197.json', 'utf8')),
  ir: JSON.parse(fs.readFileSync(REPORT_DIR + '/rebec-ir-2197.json', 'utf8')),
};
const methods = {
  md2html: (md) => engine.Md2HTML(md),
  vditor: (md) => engine.Md2VditorDOM(md),
  ir: (md) => engine.Md2VditorIRDOM(md),
};

const names = only.length > 0 ? only : Object.keys(methods);
const dump = {};

function firstDiff(a, b) {
  const n = Math.min(a.length, b.length);
  for (let i = 0; i < n; i++) if (a[i] !== b[i]) return i;
  return a.length === b.length ? -1 : n;
}

/**
 * 差异签名：取第一个差异位置两侧的片段，并把空白压成下划线，
 * 这样「同一个结构问题、只是文字不同」的用例能聚到一起。
 */
function signature(want, got, at) {
  const from = Math.max(0, at - 12);
  const left = want.slice(from, at).replace(/\s+/g, '_');
  const w = want.slice(at, at + 18).replace(/\s+/g, '_');
  const g = got.slice(at, at + 18).replace(/\s+/g, '_');
  return left + ' || ' + w + ' => ' + g;
}

for (const name of names) {
  const stats = { total: 0, pass: 0, diff: 0, oracleErr: 0, missing: 0, groups: new Map() };
  const list = [];

  for (let i = 0; i < cases.length; i++) {
    stats.total++;
    const markdown = cases[i].markdown ?? '';
    let want;
    try {
      want = methods[name](markdown);
    } catch (err) {
      // oracle 自己抛错：这条用例对本渲染器没有有效期望值，单独计数
      stats.oracleErr++;
      continue;
    }
    const record = actual[name][i];
    if (!record || typeof record.html !== 'string') {
      // rebec 没给产出，不能当成空串去比——那会把崩溃算成「输出为空」
      stats.missing++;
      list.push({ example: cases[i].example, file: cases[i].file, kind: 'missing', markdown });
      continue;
    }
    const got = record.html;
    if (want === got) {
      stats.pass++;
      continue;
    }
    stats.diff++;
    const at = firstDiff(want, got);
    const sig = signature(want, got, at);
    if (!stats.groups.has(sig)) stats.groups.set(sig, []);
    stats.groups.get(sig).push(cases[i].example);
    list.push({
      example: cases[i].example,
      file: cases[i].file,
      kind: 'diff',
      at,
      sig,
      markdown,
      want: want.slice(Math.max(0, at - 60), at + 120),
      got: got.slice(Math.max(0, at - 60), at + 120),
    });
  }

  const judged = stats.total - stats.oracleErr;
  console.log(
    '=== ' + name + ' ===' +
      ' 通过 ' + stats.pass + '/' + judged +
      '（oracle 抛错 ' + stats.oracleErr + '，缺产出 ' + stats.missing + '）',
  );

  const ranked = [...stats.groups.entries()].sort((a, b) => b[1].length - a[1].length);
  for (const [sig, examples] of ranked.slice(0, 20)) {
    const shown = examples.slice(0, 12).join(',');
    console.log('  [' + examples.length + '] ' + shown + (examples.length > 12 ? ',…' : ''));
    console.log('      ' + sig.slice(0, 160));
  }
  if (ranked.length > 20) {
    console.log('  ...还有 ' + (ranked.length - 20) + ' 类');
  }
  dump[name] = { stats: { ...stats, groups: undefined }, groups: ranked.map(([sig, ex]) => ({ sig, examples: ex })), list };
}

if (dumpPath) {
  fs.writeFileSync(dumpPath, JSON.stringify(dump, null, 1));
  console.log('全量差异已写入 ' + dumpPath);
}
