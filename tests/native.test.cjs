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
