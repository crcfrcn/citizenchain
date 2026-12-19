// 冻结构建只补录锁头的原声明，解析部分快照保持原样。
import assert from 'node:assert/strict';
import { test } from 'node:test';
import { frozenInput, nodeInterop } from '../build.mjs';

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
