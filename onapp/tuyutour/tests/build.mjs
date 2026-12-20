// 冻结构建只补录锁头的原声明，解析部分快照保持原样。
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import { frozenInput, mirroredInput, nodeInterop } from '../build.mjs';

const overrides = {
  '@vercel/node>typescript': '^5.9.0',
  '@vercel/node>ts-node': '10.9.2',
  '@prisma/instrumentation>@opentelemetry/instrumentation': '0.204.0',
  'import-in-the-middle': '1.15.0',
  'require-in-the-middle': '7.5.2',
  axios: '>=1.15.0',
};

test('Voyant 补录锁元数据时保留解析记录', () => {
  const entries = '\nimporters:\n  .: {}\n\npackages:\n  axios@1.15.2: {}\n';
  const original = "lockfileVersion: '9.0'\n" + entries;
  const result = frozenInput(original, overrides);
  assert.match(result, /overrides:\n/u);
  assert.match(result, /"axios": ">=1.15.0"/u);
  assert.ok(result.endsWith(entries));
  assert.throws(() => frozenInput(result, overrides));
  assert.throws(() => frozenInput(original, {axios:'>=1.15.0'}));
});

test('Voyant 镜像只给登记的归档补地址并保留原锁完整性校验', () => {
  const { archiveMirror } = JSON.parse(readFileSync(new URL('../sources.lock.json', import.meta.url)));
  const resolution = '    resolution: {integrity: sha512-YWJjZA==}';
  const source = ['packages:', ...archiveMirror.packages.flatMap(name => [`  '${name}':`, resolution]),
    "  '@voyantjs/unrelated@1.0.0':", resolution, ''].join('\n');
  const result = mirroredInput(source);
  assert.equal(result.match(/tarball:/gu)?.length, archiveMirror.packages.length);
  assert.equal(result.replace(/, tarball: https:[^}]+/gu, ''), source);
  assert.match(result, /integrity: sha512-YWJjZA==, tarball: https:\/\/registry\.npmmirror\.com\/@voyantjs\/connect-adapter\/-\/connect-adapter-0\.2\.11\.tgz/u);
  assert.throws(() => mirroredInput(source.replace(resolution, '    resolution: {}')), /缺少原锁完整性校验/u);
});

test('Node 运行件为缺少默认导出的 tslib 使用 CommonJS 兼容值', () => {
  const source = `(mod, isNodeMode) => {
    const __hasOwnProp = Object.prototype.hasOwnProperty;
    const __defProp = Object.defineProperty;
    const target = {};
    return isNodeMode || !mod || !mod.__esModule ? __defProp(target, "default", { value: mod }) : mod;
  }`;
  const convert = Function(`return (${nodeInterop(source)})`)();
  const tslib = { __esModule: true, __extends() {}, __awaiter() {} };
  assert.equal(convert(tslib).default, tslib);
  const ordinary = { ...tslib, default: 'native' };
  assert.equal(convert(ordinary).default, 'native');
  const unrelated = { __esModule: true };
  assert.equal(convert(unrelated), unrelated);
  assert.throws(() => nodeInterop(''));
  assert.throws(() => nodeInterop(source + source));
});
