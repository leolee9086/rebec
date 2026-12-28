const assert = require('node:assert/strict');
const { execFileSync } = require('node:child_process');
const path = require('node:path');
const test = require('node:test');
const rebec = require('..');

test('原生扩展与包同版，CLI 可运行', () => {
    assert.equal(rebec.version(), require('../package.json').version);
    const heading = JSON.parse(rebec.parseMarkdownToJson('# 示例', 'siyuan'));
    assert.equal(heading.Children[0].Type, 'NodeHeading');
    const cli = path.join(__dirname, '../bin/rebec.cjs');
    const output = execFileSync(process.execPath, [cli, 'parse', '# Example', '--config', 'siyuan'], { encoding: 'utf8' });
    assert.equal(JSON.parse(output).Children[0].Type, 'NodeHeading');
});

test('区分并列块、属性、容器和真正的第二个列表项', () => {
    const shape = data => rebec.inspectBlockFragment(data, 'markdown');
    assert.equal(shape('# 标题\n\n正文').rootBlocks, 2);
    assert.equal(shape('首段\n# 标题').rootBlocks, 2);
    assert.equal(shape('    第一段\n\n    第二段').rootBlocks, 2);
    assert.equal(shape('[ref]: /url\n\n第二段').rootBlocks, 2);
    assert.equal(shape('~~~ aa ``` ~~~\nfoo\n~~~').rootBlocks, 2);
    assert.equal(shape('<textarea>\n\n第一段\n\n第二段\n\n</textarea>').rootBlocks, 4);
    assert.equal(shape('首段\n{: id="20261206123456-abcdefg"}\n{: id="20261206123456-abcdefh"}\n\n正文').rootBlocks, 3);
    assert.equal(shape('* foo\n‸* bar').wrappedBlocks, 2);
    assert.equal(shape('').rootBlocks, 0);
    assert.equal(shape('~~~ts\na\n\nb\n~~~').rootBlocks, 1);
    assert.equal(shape('段落\n{: id="20261206123456-abcdefg"}').rootBlocks, 1);
    assert.deepEqual(shape('- 外层\n  - 内层'), { rootBlocks: 1, wrappedBlocks: 1, outerType: 'NodeList' });
    assert.deepEqual(shape('- 一\n- 二'), { rootBlocks: 1, wrappedBlocks: 2, outerType: 'NodeList' });
});

test('Block DOM 按解析后的同级块计数', () => {
    const paragraph = (id, text) => '<div data-node-id="' + id + '" data-type="NodeParagraph" class="p"><div contenteditable="true">' + text + '</div></div>';
    const a = paragraph('20261206123456-abcdefg', '一');
    const b = paragraph('20261206123456-abcdefh', '二');
    assert.equal(rebec.inspectBlockFragment(a, 'dom').rootBlocks, 1);
    assert.equal(rebec.inspectBlockFragment(a + b, 'dom').rootBlocks, 2);
    const annotated = a.replace('data-type=', 'title="前 > 后" data-type=');
    assert.equal(rebec.inspectBlockFragment(annotated + '<!-- 注释中有 > <div> -->' + b, 'dom').rootBlocks, 2);
});

test('会话工具结果截断在代理对中间，读取和 Spin 往返无损，正文仍可用', () => {
    const header = { type: "session", id: "s", createdAt: 1, note: "\udc00" };
    const text = "结果😀\ud83d\n[截断]";
    const events = [
        { type: "step/start", seq: 0, data: { note: "\udc00" } },
        { type: "tool/result", seq: 1, data: { message: { content: [{ type: "text", text }] } } },
        { type: "step/end", seq: 2, data: { "\ud800": "\ud800", "\\ud800": "字面量" } },
    ];
    const log = [header, ...events].map(row => JSON.stringify(row)).join("\n") + "\n";
    const parsed = rebec.sessionFromJsonl(log);
    assert.deepEqual(JSON.parse(parsed), { header, events });
    const clean = rebec.sessionToSy(parsed, false);
    assert.ok(clean.includes("结果😀\\\\ud83d"));
    assert.ok(clean.includes("[截断]"));
    const spin = rebec.sessionToSy(parsed, true);
    assert.deepEqual(JSON.parse(rebec.syToSession(spin)), { header, events });
    assert.throws(() => rebec.sessionFromJsonl('{}\n{"bad":"\\uD8"}\n'), /第 2 行/);
});

test('分批读取：跨帧的代理项不中断，只有真正的残尾才标为 torn', () => {
    const { mkdtempSync, rmSync, writeFileSync } = require('node:fs');
    const { tmpdir } = require('node:os');
    const { zstdCompressSync } = require('node:zlib');
    const dir = mkdtempSync(path.join(tmpdir(), 'rebec-scan-'));
    const file = path.join(dir, 'session.zstd');
    try {
        // 第一帧已经达到 limit，但后一条记录在第二帧才结束。
        const frames = ['{}\n{"seq":0}\n{"seq":1,"text":"\\ud83', 'd"}\n', '{"seq":2}\n']
            .map(line => zstdCompressSync(Buffer.from(line)));
        const bytes = Buffer.concat(frames);
        assert.equal(JSON.parse(rebec.sessionFromLog(bytes)).events.length, 3);
        writeFileSync(file, bytes.subarray(0, bytes.length - 1));
        const a = JSON.parse(rebec.sessionScanLog(file, 0, 1));
        assert.equal(a.done, false);
        assert.equal(a.torn, false);
        assert.deepEqual(a.events, [{ seq: 0 }, { seq: 1, text: "\ud83d" }]);
        assert.equal(a.nextOffset, frames[0].length + frames[1].length);
        const b = JSON.parse(rebec.sessionScanLog(file, a.nextOffset, 1));
        assert.equal(b.done, true);
        assert.equal(b.torn, true);
        assert.deepEqual(b.events, []);
        writeFileSync(file, bytes);
        const c = JSON.parse(rebec.sessionScanLog(file, b.nextOffset, 1));
        assert.equal(c.done, true);
        assert.equal(c.torn, false);
        assert.deepEqual(c.events, [{ seq: 2 }]);
    } finally {
        rmSync(dir, { recursive: true });
    }
});
