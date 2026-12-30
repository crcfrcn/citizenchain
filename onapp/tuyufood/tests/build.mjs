// 验证使用固定 fork、发现前端缺件以及餐饮资产交付的失败边界。
import assert from 'node:assert/strict';
import { mkdir, mkdtemp, readFile, rm, writeFile } from 'node:fs/promises';
import { join, resolve } from 'node:path';
import { test } from 'node:test';
import { prepareUry, readLock, requireFrontendLocks, verifyAssets, verifyUryLock } from '../build.mjs';
import { adaptSiteBootstrap, installPythonWheels, readSharedLock, verifyRevision, workDirectory } from '../../src/frappe/build.mjs';

const root = resolve(import.meta.dirname, '../../..');
const platform = process.platform === 'darwin' ? 'macos'
  : process.platform === 'win32' ? 'windows'
    : process.arch === 'arm64' ? 'linux-arm' : 'linux-amd';
const testRoot = join(root, 'target', 'build', platform === 'macos' ? 'local-darwin' : platform);

async function fixture(t) {
  await mkdir(join(testRoot, 'onapp'), { recursive: true });
  const scratch = await mkdtemp(join(testRoot, 'onapp', 'test-'));
  t.after(() => rm(scratch, { recursive: true, force: true }));
  return scratch;
}

async function file(root, path, value = '') {
  const parts = path.split('/');
  const name = parts.pop();
  const parent = join(root, ...parts);
  await mkdir(parent, { recursive: true });
  await writeFile(join(parent, name), value);
}

test('共用建站跳过无角色的缓存连接并引用 SQL 文件路径', async t => {
  const scratch = await fixture(t);
  const frappe = 'bench/apps/frappe/frappe';
  const cache = `${frappe}/utils/tuyu_postgres_backend.py`;
  const restore = `${frappe}/database/db_manager.py`;
  const original = '\t\ttry:\n\t\t\tconnection = _connect()\n\t\t\t_ensure_tables(connection)';
  await file(scratch, cache, original);
  await file(scratch, restore, 'command.extend(["cat", source, "|"])');
  await adaptSiteBootstrap(scratch);
  assert.match(await readFile(join(scratch, cache), 'utf8'), /if not frappe\.conf\.get\("db_name"\) or not frappe\.conf\.get\("db_user"\):\n\s+return None/);
  assert.equal(await readFile(join(scratch, restore), 'utf8'), 'command.extend(["cat", shlex.quote(source), "|"])');
  await assert.rejects(adaptSiteBootstrap(scratch), /Frappe 建站适配与锁定源码不符/u);
});

test('组织 fork、固定提交和嵌套源码的构建金标', async t => {
  const lock = readLock();
  assert.deepEqual(Object.fromEntries(Object.entries(lock.apps).map(([id, info]) =>
    [id, [info.repository, info.commit]])), {
    frappe: ['https://github.com/tuyutata/frappe.git', 'efe1520babc9ed31be11a38fbad34c62188deb8d'],
    erpnext: ['https://github.com/tuyutata/erpnext.git', '2c0ff8a59d096f306ec0508c6cfb24a40b76e95b'],
    hrms: ['https://github.com/tuyutata/hrms.git', '6fd318b404c0fddc2519d5cdc603c546fe081342'],
    ury: ['https://github.com/tuyutata/ury.git', '4d2c559d3219cc61687cae6586af8560993ea70c'],
  });
  assert.equal(lock.frappeUi.commit, '863eaae9ada2edb287fc09fb21d05212bb5eebe9');
  assert.equal(lock.airDatepicker.commit, 'ed37b94d95c68d8544357e330be0c89d044a3eea');
  assert.deepEqual(Object.keys(lock.pythonSources).sort(), ['gunicorn', 'pypika']);
  const frozen = JSON.parse(await readFile(join(root, 'onapp/tuyufood/ury.lock.json'), 'utf8'));
  assert.equal(frozen.packages.frontend.dependencies['date-fns'], '^4.1.0');
  assert.equal(frozen.packages['node_modules/@rollup/rollup-win32-x64-msvc'].version,
    frozen.packages['node_modules/rollup'].optionalDependencies['@rollup/rollup-win32-x64-msvc']);
  assert.equal(frozen.packages['node_modules/@esbuild/darwin-arm64'].version,
    frozen.packages['node_modules/esbuild'].optionalDependencies['@esbuild/darwin-arm64']);
  verifyRevision('URY', lock.apps.ury.commit, `${lock.apps.ury.commit}\n`);
  assert.throws(() => verifyRevision('URY', lock.apps.ury.commit, lock.apps.frappe.commit), /与源码锁不一致/u);

  const scratch = await fixture(t);
  lock.apps.ury.commit = 'main';
  await file(scratch, 'mutable.json', JSON.stringify(lock));
  assert.throws(() => readLock(join(scratch, 'mutable.json')), /餐饮源码锁无效/u);
  lock.apps.ury.commit = readLock().apps.ury.commit;
  lock.apps.ury.repository = 'https://github.com/ury-erp/ury.git';
  await file(scratch, 'different-origin.json', JSON.stringify(lock));
  assert.throws(() => readLock(join(scratch, 'different-origin.json')), /餐饮源码锁无效/u);
});

test('本机和正式构建只能使用各自的默认平台现场', () => {
  assert.equal(workDirectory(join(root, 'target/build/local-darwin'), 'macos'), join(root, 'target/build/local-darwin'));
  assert.equal(workDirectory(join(root, 'target/build/macos/tuyufood'), 'macos', 'tuyufood'),
    join(root, 'target/build/macos/tuyufood'));
  assert.throws(() => workDirectory(join(root, 'target/build/macos/tuyuhotel'), 'macos', 'tuyufood'), /默认的平台构建目录/u);
  assert.equal(workDirectory(join(root, 'target/build/linux-arm'), 'linux-arm'), join(root, 'target/build/linux-arm'));
  assert.throws(() => workDirectory(join(root, 'target/build/windows'), 'linux-arm'), /默认的平台构建目录/u);
  assert.throws(() => workDirectory(join(root, 'target/build/wasm'), 'wasm'), /构建平台无效/u);
  assert.throws(() => workDirectory('target/build/macos', 'macos'), /绝对路径/u);
  for (const platform of ['macos','windows','linux-arm','linux-amd']) {
    for (const id of ['tuyufood','tuyuhotel','tuyuticket','tuyutour','tuyufactory']) {
      const directory = join(root, 'target/build', platform, id);
      assert.equal(workDirectory(directory, platform, id), directory);
      assert.throws(() => workDirectory(directory, platform, 'unregistered'), /默认的平台构建目录/u);
    }
  }
});

test('Frappe 锁定 Python 源码归档的来源、版本与摘要', async t => {
  const lock = readSharedLock();
  assert.deepEqual(Object.fromEntries(Object.entries(lock.pythonWheelSources).map(([name, source]) => [name, source.version])), {
    docopt: '0.6.2', googlemaps: '4.10.0', 'plaid-python': '7.2.1', pyqrcode: '1.2.1', rauth: '0.7.3',
  });
  const scratch = await fixture(t);
  const path = join(scratch, 'sources.json');
  const source = lock.pythonWheelSources.pyqrcode;
  assert.equal(source.sha256, 'fdbf7634733e56b72e27f9bce46e4550b75a3a2c420414035cae9d9d26b234d5');
  for (const changes of [{ sha256: '' }, { url: source.url.replace('files.pythonhosted.org', 'example.org') }, { version: '1.2.0' }]) {
    lock.pythonWheelSources.pyqrcode = { ...source, ...changes };
    await writeFile(path, JSON.stringify(lock));
    assert.throws(() => readSharedLock(path), /Python 归档锁无效：pyqrcode/u);
  }
});

test('离线安装缺件时保留原错误并跳过源码构建', async () => {
  const missing = new Error('No matching distribution found for PyQRCode');
  const calls = [];
  const run = async (_, args) => {
    calls.push(args);
    throw missing;
  };
  await assert.rejects(installPythonWheels({ python: '/fixture/python', stage: '/fixture',
    lock: readSharedLock(), wheels: '/fixture/wheels', packages: '/fixture/packages',
    requirements: ['PyQRCode~=1.2.1'], run, download: false }), error => error === missing);
  assert.equal(calls.length, 1);
  assert.ok(calls[0].includes('--no-index'));
  assert.ok(calls[0].includes('--only-binary=:all:'));
});

test('Frappe、ERPNext、HRMS 的 Yarn 安装依赖原锁', async t => {
  const scratch = await fixture(t);
  const packages = ['frappe', 'erpnext', 'erpnext/banking', 'hrms', 'hrms/frappe-ui', 'hrms/frontend', 'hrms/roster'];
  for (const pkg of packages) await file(scratch, `apps/${pkg}/yarn.lock`, '# fixture lock');
  requireFrontendLocks(scratch);
  await rm(join(scratch, 'apps/hrms/roster/yarn.lock'));
  assert.throws(() => requireFrontendLocks(scratch), /上游缺少前端依赖锁：hrms[\/]roster/u);
});

test('补齐 npm 锁之前拒绝缺失项，替换锁只读且与固定源码工作区一致', async t => {
  const bench = await fixture(t);
  const supplied = await fixture(t);
  const app = join(bench, 'apps', 'ury');
  const lock = { lockfileVersion: 3, packages: { '': { workspaces: ['pos', 'frontend', 'self-order'] } } };
  for (const workspace of ['pos', 'frontend', 'self-order']) {
    const manifest = workspace === 'frontend' ? { dependencies: { 'date-fns': '^4.1.0' } } : {};
    await file(app, `${workspace}/package.json`, JSON.stringify(manifest));
    lock.packages[workspace] = {};
  }
  await file(app, 'package-lock.json', JSON.stringify(lock));
  assert.throws(() => verifyUryLock(app), /frontend\/date-fns/u);
  lock.packages.frontend.dependencies = { 'date-fns': '^4.1.0' };
  await file(supplied, 'package-lock.json', JSON.stringify(lock));
  const prepared = await prepareUry(bench, { locks: supplied });
  assert.deepEqual(prepared, { prebuilt: false, lock: join(supplied, 'package-lock.json') });
  assert.throws(() => verifyUryLock(app), /frontend\/date-fns/u);
});

test('使用已验收 URY 产物时，完整校验三个新版页面后才物化', async t => {
  const bench = await fixture(t);
  const supplied = await fixture(t);
  const pages = ['pos', 'ury', 'order'];
  for (const page of pages.slice(0, -1)) await file(supplied, `public/${page}/index.html`, page);
  await assert.rejects(prepareUry(bench, { assets: supplied }), /缺少入口：order/u);
  await assert.rejects(readFile(join(bench, 'apps/ury/ury/www/pos.html')), { code: 'ENOENT' });
  await file(supplied, 'public/order/index.html', 'order');
  assert.deepEqual(await prepareUry(bench, { assets: supplied }), { prebuilt: true });
  assert.equal(await readFile(join(bench, 'apps/ury/ury/www/order.html'), 'utf8'), 'order');
});

test('资产索引与餐饮入口必须指向真实的本地运行件', async t => {
  const scratch = await fixture(t);
  const index = 'sites/assets/assets.json';
  const output = 'sites/assets/frappe/dist/js/desk.bundle.ABC.js';
  const manifest = JSON.stringify({ 'desk.bundle.js': '/assets/frappe/dist/js/desk.bundle.ABC.js' });
  await file(scratch, index, manifest);
  assert.throws(() => verifyAssets(scratch), /资产索引指向不存在/u);
  await file(scratch, output);
  assert.throws(() => verifyAssets(scratch), /缺少 URY 前端运行件：pos/u);
  for (const page of ['pos', 'ury', 'order']) {
    await file(scratch, `sites/assets/ury/${page}/index.html`, '<html>app</html>');
  }
  verifyAssets(scratch);
  await file(scratch, index, JSON.stringify({ unsafe: '/assets/frappe/../../secrets.json' }));
  assert.throws(() => verifyAssets(scratch), /资产索引指向不存在或无效/u);
});

test('节点构建按已交付的模块声明装包，依赖锁纳入公民链构建输入', async () => {
  const { readFile } = await import('node:fs/promises');
  const script = await readFile(join(root, 'scripts/build.mjs'), 'utf8');
  const config = await readFile(join(root, 'scripts/config.mjs'), 'utf8');
  const { enabled } = await import('../build.mjs');
  assert.equal(enabled({}, true), true);
  assert.equal(enabled({}, false), false);
  assert.equal(enabled({CITIZENCHAIN_TUYUFOOD_WHEELS:'/fixture/wheels'}, false), true);
  assert.match(script, /join\(source, 'module\.toml'\)/u);
  assert.match(script, /run\(node, \[recipe\]\)/u);
  assert.match(script, /JSON\.stringify\(catalog\)/u);
  assert.match(config, /'onapp\/tuyufood\/sources\.lock\.json','onapp\/tuyufood\/ury\.lock\.json'/u);
});
