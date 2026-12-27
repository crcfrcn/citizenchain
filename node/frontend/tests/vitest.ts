import {readBuildNodeCatalog,readNodeCatalog} from '../../../crates/language/src/prepare.mjs';
// 提供节点前端测试共用的Vitest辅助接口。 / Provide the Vitest auxiliary interface shared by the node front-end test.

import { defineConfig, type UserConfig } from 'vitest/config';
import {createRequire} from 'node:module';
import { fileURLToPath } from 'node:url';
import {readFileSync,existsSync} from 'node:fs';
import {resolve, relative} from 'node:path';

// 费率与协议夹具均读取所属真源，不导入已删除的编译脚本。 / Both rates and protocol fixtures read the true source and do not import deleted compiled scripts.
const feePolicy = readFileSync(new URL('../../../runtime/genesis/src/core.rs',import.meta.url),'utf8');
const fee = /^pub const FLAT_FEE: u128 = ([0-9]+);$/m.exec(feePolicy);
if (!fee) throw Error('费率真源未声明FLAT_FEE');
const FLAT_FEE = Number(fee[1]);
const protocol = readFileSync(new URL('../../../crates/protocol/test/qr.wasm',import.meta.url)).toString('base64');
const signingPolicy = readFileSync(new URL('../../../crates/protocol/src/sign.rs',import.meta.url),'utf8');
const signingLifetime = /^pub const QR_SIGN_REQUEST_LIFETIME_SECS: u64 = (\d+);$/m.exec(signingPolicy);
if (!signingLifetime) throw Error('缺少签名二维码有效期');
const strictLanguage = process.env.CITIZENCHAIN_STRICT_LANGUAGE==='1';
const languageCatalog = strictLanguage ? readNodeCatalog() : readBuildNodeCatalog();
if (!strictLanguage) {
  // 交互用例使用固定的测试词，不依赖语言资源维护进度。
  Object.assign(languageCatalog.resources.en.translation, {
    languageName:'English', followSystem:'Follow system language', '选择语言':'Select language',
    '公民链':'CitizenChain', '中国':'China', '交易记录':'Transactions',
    '国家代码 {{v0}}':'Country code {v0}', '收款地址':'Recipient address',
    '转出金额':'Amount to send', '查看并核对转账':'Review transfer',
    '最少到账金额':'Minimum received amount', 'LP费率':'LP fee rate', '核对兑换':'Review swap',
  });
  Object.assign(languageCatalog.resources['zh-CN'].translation, {
    languageName:'简体中文', followSystem:'跟随系统', '选择语言':'选择语言',
    '公民链':'公民链', '中国':'中国', '国家代码 {{v0}}':'国家代码 {v0}',
  });
  Object.assign(languageCatalog.resources['zh-TW'].translation, {'公民链':'公民鏈','中国':'中國'});
  languageCatalog.parameters['国家代码 {{v0}}']=['v0'];
}
const testRoot = process.cwd();
const browserDependencies = resolve(testRoot, 'node_modules');
// 只有链上中国的业务测试和个人公民付联验需要加载公民付的公开宿主依赖。
const repository = fileURLToPath(new URL('../../../', import.meta.url));
const onstateFrontendWithTestDirectory = [
  'onstate/registry/frontend',
  'onstate/src/frontend',
  'onstate/legislation/frontend',
  'onstate/judicial/frontend',
  'onstate/courtyard/frontend',
  'onstate/citizenpay/frontend',
].some(folder => testRoot === resolve(repository, folder));
const desktopFrontend = testRoot === resolve(repository, 'node/frontend');
const onappFrontendWithTestDirectory = [
  'onapp/personal/frontend', 'onapp/private/frontend', 'onapp/offbank/frontend',
].some(folder => testRoot === resolve(repository, folder));
const hasSiblingTests = onstateFrontendWithTestDirectory || onappFrontendWithTestDirectory;
const platformAliases = () => {
  if (relative(repository, testRoot).split(/[\\/]/)[0] !== 'onstate' &&
      testRoot !== resolve(repository, 'onapp/personal/frontend')) return [];
  const host = resolve(repository, 'onstate/src/frontend');
  const pkg = JSON.parse(readFileSync(resolve(host, 'package.json'), 'utf8'));
  const desktop = resolve(repository, 'node/frontend');
  const shared = JSON.parse(readFileSync(resolve(desktop, 'package.json'), 'utf8')).exports;
  const appCardStyles = testRoot === resolve(repository, 'onapp/personal/frontend')
    ? resolve(repository, 'onapp/src/frontend/cards.tsx') : null;
  return Object.entries(pkg.exports as Record<string, string | { types: string }>)
    .filter(([key]) => key !== '.')
    .map(([key, entry]) => ({find: pkg.name + key.slice(1), replacement: key === './controls/cardStyles' && appCardStyles
      ? appCardStyles
      : shared[key] && entry === './index.ts' ? resolve(desktop, shared[key]) : resolve(host, typeof entry === 'string' ? entry : entry.types)}));
};

export default defineConfig(async (): Promise<UserConfig> => ({
  // 测试根固定为前端包，避免从仓库根启动时在根目录生成测试缓存。 / The test root is fixed as a front-end package to avoid generating a test cache in the root directory when starting from the repository root.
  root: testRoot,
  esbuild: { jsx: 'automatic' },
  ssr: { noExternal: ['language', '@citizenchain/protocol', 'qrcode.react'] },
  define: { __SIGNING_QR_LIFETIME_SECONDS__: signingLifetime[1], __LANGUAGE_CATALOG__: JSON.stringify(languageCatalog), FLAT_FEE: JSON.stringify(FLAT_FEE), __CITIZEN_QR_WASM__: JSON.stringify(protocol) },
  resolve: {
    alias: [{ find: '@citizenchain/protocol', replacement: resolve(repository, 'crates/protocol/web/index.ts') }, ...platformAliases(), ...['antd', '@ant-design/icons'].map(name => ({ find: name, replacement: resolve(browserDependencies, name) }))],
    // 只统一宿主上下文和协议实例；语言包依赖由其所属包正常解析，不强制转向测试根。
    dedupe: ['react', 'react-dom', '@citizenchain/protocol', ...(desktopFrontend ? ['@testing-library/react', '@testing-library/dom'] : [])],
  },
  server: { fs: { allow: [fileURLToPath(new URL('../', import.meta.url)), fileURLToPath(new URL('../../../assets/icons', import.meta.url)), fileURLToPath(new URL('../../../crates/protocol', import.meta.url)),fileURLToPath(new URL('../../../crates/language', import.meta.url)), ...(hasSiblingTests ? [resolve(testRoot, '..')] : []), ...(desktopFrontend ? [resolve(repository, 'onapp/src')] : [])] } },
  test: {
    environment: 'jsdom',
    env: {ONSTATE_TEST_DOM: createRequire(resolve(testRoot, 'package.json')).resolve('jsdom')},
    // Node 25宿主的实验性WebStorage不得覆盖jsdom提供的浏览器存储。 / The experimental WebStorage of the Node 25 host shall not override the browser storage provided by jsdom.
    poolOptions: { forks: { execArgv: ['--no-experimental-webstorage'] } },
    include: desktopFrontend
      ? ['tests/*.ts', 'tests/*.tsx', '../../onapp/src/tests/*.ts', '../../onapp/src/tests/*.tsx']
      : hasSiblingTests
        ? ['../tests/*.ts', '../tests/*.tsx']
        : ['tests/**/*.test.ts', 'tests/**/*.test.tsx', 'test/**/*.test.ts', 'test/**/*.test.tsx', '*.test.ts', '*.test.tsx'],
    exclude: desktopFrontend ? ['tests/docs.tsx', 'tests/setup.ts', 'tests/vitest.ts'] : [],
    setupFiles: existsSync(resolve(testRoot, 'tests/setup.ts')) ? ['tests/setup.ts'] : [],
    restoreMocks: true,
  },
}));
