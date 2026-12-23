// 验证文档HTML引用稳定及目录更新前的重复封面清理。 / Verify the stability of the HTML reference of the document and clean up the duplicate cover before updating the directory.

import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import test from 'node:test';
import ts from 'typescript';

const sourcePath = `${process.cwd()}/control/LocalDocViewer.tsx`;
const sourceText = readFileSync(sourcePath, 'utf8');
const sourceFile = ts.createSourceFile(
  sourcePath,
  sourceText,
  ts.ScriptTarget.Latest,
  true,
  ts.ScriptKind.TSX,
);

function descendants(node: ts.Node) {
  const found: ts.Node[] = [];
  const visit = (child: ts.Node) => {
    found.push(child);
    ts.forEachChild(child, visit);
  };
  ts.forEachChild(node, visit);
  return found;
}

test('正文 HTML 属性使用依赖 html 的稳定引用', () => {
  const declaration = descendants(sourceFile)
    .filter(ts.isVariableDeclaration)
    .find((node) => ts.isIdentifier(node.name) && node.name.text === 'htmlPayload');

  assert.ok(declaration?.initializer && ts.isCallExpression(declaration.initializer));
  assert.equal(declaration.initializer.expression.getText(sourceFile), 'useMemo');
  assert.equal(declaration.initializer.arguments[0]?.getText(sourceFile), '() => ({ __html: html })');
  assert.equal(declaration.initializer.arguments[1]?.getText(sourceFile), '[html]');

  const htmlAttribute = descendants(sourceFile)
    .filter(ts.isJsxAttribute)
    .find((node) => node.name.getText(sourceFile) === 'dangerouslySetInnerHTML');

  assert.ok(htmlAttribute?.initializer && ts.isJsxExpression(htmlAttribute.initializer));
  assert.equal(htmlAttribute.initializer.expression?.getText(sourceFile), 'htmlPayload');
});

test('目录和重复封面移除保持在目录状态更新之前', () => {
  const effect = descendants(sourceFile)
    .filter(ts.isCallExpression)
    .find((node) => node.expression.getText(sourceFile) === 'useEffect' && node.getText(sourceFile).includes('stripInlineToc'));

  assert.ok(effect);
  const effectText = effect.getText(sourceFile);
  const stripIndex = effectText.indexOf('stripInlineToc(article)');
  const titleIndex = effectText.indexOf('stripWhitepaperCover(article)');
  const stateIndex = effectText.indexOf('setTocItems(roots)');

  assert.ok(stripIndex >= 0);
  assert.ok(titleIndex > stripIndex);
  assert.ok(stateIndex > titleIndex);
});

test('白皮书目录指向唯一的正文锚点，公民付位于 8.6', () => {
  const { JSDOM } = require('jsdom');
  const { marked } = require('marked');
  const markdown = readFileSync('../../CitizenChainWhitepaper.md', 'utf8');
  const document: Document = new JSDOM(marked.parse(markdown)).window.document;
  const names = [
    'normalizeDocHeading', 'slugify', 'inferTocLevel', 'buildTocTree',
    'shouldSkipTocHeading', 'getTocHeadingText', 'buildTocFromDom',
  ];
  const declarations = names.map(name => {
    const fn = sourceFile.statements.find(node => ts.isFunctionDeclaration(node) && node.name?.text === name);
    assert.ok(fn, name);
    return fn.getText(sourceFile);
  });
  const buildToc = new Function(ts.transpile(declarations.join('\n')) + '\nreturn buildTocFromDom;')();
  buildToc(document.body, { key: 'whitepaper' });
  const links = Array.from(document.querySelectorAll<HTMLAnchorElement>('a[href^="#"]'));
  assert.ok(links.length > 80);
  for (const link of links) {
    const id = decodeURIComponent(link.getAttribute('href')!.slice(1));
    const matches = Array.from(document.querySelectorAll<HTMLElement>('[id]')).filter(element => element.id === id);
    assert.equal(matches.length, 1, id);
    assert.match(matches[0].tagName, /^H[23]$/, id);
  }
  assert.match(document.getElementById('73清算银行')!.textContent!, /^7\.3\.清算银行/);
  assert.match(document.getElementById('710途遇厂家')!.textContent!, /^7\.10\.途遇厂家/);
  assert.equal(document.getElementById('77公民付'), null);
  assert.match(document.getElementById('86公民付')!.textContent!, /^8\.6\.公民付/);
});
