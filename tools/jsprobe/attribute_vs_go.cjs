// 用 Go 1.7.9 的 renderprobe 输出当基准，给三个（以后四个）渲染器做差分归因。
//
// 为什么不拿 lute.min.js 当主判据：Vditor 4.0.1 内置的是 lute.min.js 1.7.6，
// 思源内核和模块缓存都是 1.7.9。两份二进制在渲染细节上真的不一样，
// 拿 1.7.6 判 1.7.9 的移植会造出假差异。版本差异另用 attribute_renderers.cjs 看。
//
// 用法：
//   node attribute_vs_go.cjs                    # 三种全跑，打印 top 20 类
//   node attribute_vs_go.cjs ir                 # 只跑一种
//   node attribute_vs_go.cjs --dump out.json    # 写出全量差异清单
const fs = require('node:fs');

const ORACLE = 'D:/dev/rebec/tools/jsprobe/go-default-2197.json';
const REPORT_DIR = 'D:/dev/rebec/tools/jsprobe';

const argv = process.argv.slice(2);
const dumpIndex = argv.indexOf('--dump');
const dumpPath = dumpIndex >= 0 ? argv[dumpIndex + 1] : null;
const only = argv.filter((a) => !a.startsWith('--') && a !== dumpPath);

// oracle 字段名 vs rebec 产物文件名
const targets = {
  md2html: { field: 'md2html', file: 'rebec-md2html-2197.json' },
  vditor: { field: 'vditor', file: 'rebec-vditor-2197.json' },
  ir: { field: 'ir', file: 'rebec-ir-2197.json' },
  sv: { field: 'sv', file: 'rebec-sv-2197.json' },
};

const oracle = JSON.parse(fs.readFileSync(ORACLE, 'utf8'));
const names = only.length > 0 ? only : Object.keys(targets);
const dump = {};

function firstDiff(a, b) {
  const n = Math.min(a.length, b.length);
  for (let i = 0; i < n; i++) if (a[i] !== b[i]) return i;
  return a.length === b.length ? -1 : n;
}

function signature(want, got, at) {
  const from = Math.max(0, at - 14);
  const left = want.slice(from, at).replace(/\s+/g, '_');
  const w = want.slice(at, at + 22).replace(/\s+/g, '_');
  const g = got.slice(at, at + 22).replace(/\s+/g, '_');
  return left + ' || ' + w + ' => ' + g;
}

for (const name of names) {
  const target = targets[name];
  if (!target) {
    console.error('未知渲染器: ' + name);
    continue;
  }
  let actual = null;
  if (fs.existsSync(REPORT_DIR + '/' + target.file)) {
    actual = JSON.parse(fs.readFileSync(REPORT_DIR + '/' + target.file, 'utf8'));
  }

  const stats = { total: oracle.length, pass: 0, diff: 0, missing: 0, groups: new Map() };
  const list = [];

  for (let i = 0; i < oracle.length; i++) {
    const want = oracle[i][target.field];
    const record = actual ? actual[i] : null;
    if (!record || typeof record.html !== 'string') {
      stats.missing++;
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
    stats.groups.get(sig).push(oracle[i].example);
    list.push({
      example: oracle[i].example,
      file: oracle[i].file,
      at,
      sig,
      markdown: oracle[i].markdown,
      want: want.slice(Math.max(0, at - 60), at + 140),
      got: got.slice(Math.max(0, at - 60), at + 140),
    });
  }

  const judged = stats.total - stats.missing;
  console.log(
    '=== ' + name + ' === 通过 ' + stats.pass + '/' + judged +
      (stats.missing > 0 ? '（缺产物 ' + stats.missing + '）' : ''),
  );

  const ranked = [...stats.groups.entries()].sort((a, b) => b[1].length - a[1].length);
  for (const [sig, examples] of ranked.slice(0, 20)) {
    const shown = examples.slice(0, 12).join(',');
    console.log('  [' + examples.length + '] ' + shown + (examples.length > 12 ? ',…' : ''));
    console.log('      ' + sig.slice(0, 170));
  }
  if (ranked.length > 20) console.log('  ...还有 ' + (ranked.length - 20) + ' 类');

  dump[name] = {
    stats: { total: stats.total, pass: stats.pass, diff: stats.diff, missing: stats.missing },
    groups: ranked.map(([sig, examples]) => ({ sig, examples })),
    list,
  };
}

if (dumpPath) {
  fs.writeFileSync(dumpPath, JSON.stringify(dump, null, 1));
  console.log('全量差异已写入 ' + dumpPath);
}
