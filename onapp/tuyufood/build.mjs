// 拉取固定的餐饮上游源码，用现有工具构建随节点交付的运行件。
import { existsSync, readFileSync, realpathSync, statSync } from 'node:fs';
import { cp, mkdir, mkdtemp, rename, rm, symlink, writeFile } from 'node:fs/promises';
import { basename, delimiter, dirname, isAbsolute, join, resolve } from 'node:path';
import { product } from '../../scripts/config.mjs';
import { adaptSiteBootstrap, buildScanner, checkout, excludeBuildFiles, pythonRuntime, readSharedLock, runner, toolPaths, verifyRevision, workDirectory } from '../src/frappe/build.mjs';

const apps = ['frappe', 'erpnext', 'hrms', 'ury'];
const uryWorkspaces = Object.freeze({ pos: 'pos', frontend: 'ury', 'self-order': 'order' });
const uryPages = Object.values(uryWorkspaces);
const sha = /^[0-9a-f]{40}$/u;
const root = resolve(import.meta.dirname, '../..');
const lockfile = join(import.meta.dirname, 'sources.lock.json');
const uryLock = join(import.meta.dirname, 'ury.lock.json');
const read = path => JSON.parse(readFileSync(path, 'utf8'));

// 餐饮运行件的平台工具归模块判断，共用打包入口只处理已就绪的模块。
export const iconSource = '../../assets/icons/tuyufood.png';
export const runtimeScripts = 'frappe';

export function enabled(env, local) {
  return local || Boolean(env.CITIZENCHAIN_TUYUFOOD_WHEELS);
}

export function readLock(path = lockfile) {
  const shared = readSharedLock();
  const own = read(path);
  const lock = { ...shared, ...own, apps: { ...shared.apps, ...own.apps } };
  const check = (entry, repository) => {
    if (entry?.repository !== repository || !sha.test(entry.commit)) {
      throw new Error(`餐饮源码锁无效：${repository}`);
    }
  };
  if (Object.keys(lock.apps ?? {}).sort().join(',') !== [...apps].sort().join(',')) {
    throw new Error('餐饮源码锁必须包含 Frappe、ERPNext、HRMS 和 URY');
  }
  for (const app of apps) check(lock.apps[app], `https://github.com/tuyutata/${app}.git`);
  check(lock.frappeUi, 'https://github.com/frappe/frappe-ui.git');
  check(lock.airDatepicker, 'https://github.com/frappe/air-datepicker.git');
  for (const app of ['pypika', 'gunicorn']) {
    check(lock.pythonSources?.[app], `https://github.com/frappe/${app}.git`);
  }
  return lock;
}

async function checkoutApps(directory, lock, run) {
  // 各仓在独立检出中构建。某个检出失败后先等其它进程收尾，再清理任务目录。
  const results = await Promise.allSettled(apps.map(app =>
    checkout(join(directory, app), lock.apps[app], run)));
  const first = results.find(result => result.status === 'rejected');
  if (first) throw first.reason;
  const hrms = join(directory, 'hrms');
  const ui = (await run('git', ['ls-tree', 'HEAD', '--', 'frappe-ui'], hrms)).trim();
  const match = /^160000 commit ([0-9a-f]{40})\s+frappe-ui$/u.exec(ui);
  verifyRevision('Frappe UI', lock.frappeUi.commit, match?.[1] ?? '');
  await checkout(join(hrms, 'frappe-ui'), lock.frappeUi, run);
  const frappe = join(directory, 'frappe');
  const yarnLock = readFileSync(join(frappe, 'yarn.lock'), 'utf8');
  const air = `https://codeload.github.com/frappe/air-datepicker/tar.gz/${lock.airDatepicker.commit}`;
  if (!yarnLock.includes(air)) throw new Error('Frappe 的 air-datepicker 提交与源码锁不一致');
}

function yarnDirectories(bench) {
  const dir = (...parts) => join(bench, 'apps', ...parts);
  return [
    dir('frappe'), dir('erpnext'), dir('erpnext', 'banking'),
    dir('hrms', 'frappe-ui'), dir('hrms', 'frontend'), dir('hrms', 'roster'), dir('hrms'),
  ];
}

export function requireFrontendLocks(bench) {
  const missing = yarnDirectories(bench).filter(dir => !existsSync(join(dir, 'yarn.lock')));
  if (missing.length) {
    const paths = missing.map(dir => dir.slice(join(bench, 'apps').length + 1));
    throw new Error(`上游缺少前端依赖锁：${paths.join('、')}`);
  }
}

function localInput(path, name) {
  if (!isAbsolute(path) || !existsSync(path) || !statSync(path).isDirectory()) {
    throw new Error(`${name}必须是现有的绝对目录`);
  }
  return realpathSync(path);
}

// npm ci 最终核验传递依赖；先确认每个活动工作区的直接依赖在锁中完整声明。
export function verifyUryLock(app, lockPath = join(app, 'package-lock.json')) {
  const lock = read(lockPath);
  if (lock.lockfileVersion !== 3 || !lock.packages?.['']) {
    throw new Error('URY npm 锁格式无效');
  }
  const missing = [];
  for (const name of Object.keys(uryWorkspaces)) {
    const manifest = read(join(app, name, 'package.json'));
    for (const group of ['dependencies', 'devDependencies', 'optionalDependencies', 'peerDependencies']) {
      for (const [dependency, spec] of Object.entries(manifest[group] ?? {})) {
        if (lock.packages[name]?.[group]?.[dependency] !== spec) missing.push(`${name}/${dependency}`);
      }
    }
  }
  if (missing.length) throw new Error(`URY npm 锁与固定源码不一致：${missing.join('、')}`);
  // 本产品的四个主机平台分别使用 esbuild 和 Rollup 的同版原生依赖。
  for (const [tool, names] of [
    ['esbuild', ['darwin-arm64', 'linux-arm64', 'linux-x64', 'win32-x64']],
    ['rollup', ['rollup-darwin-arm64', 'rollup-linux-arm64-gnu', 'rollup-linux-x64-gnu', 'rollup-win32-x64-msvc']],
  ]) {
    const parent = lock.packages[`node_modules/${tool}`];
    if (!parent) continue;
    for (const name of names) {
      const id = `@${tool}/${name}`;
      if (!parent.optionalDependencies?.[id]
          || lock.packages[`node_modules/${id}`]?.version !== parent.optionalDependencies[id]) {
        throw new Error(`URY npm 锁缺少同版本的原生依赖：${id}`);
      }
    }
  }
}

async function copyUryAssets(bench, source) {
  const app = join(bench, 'apps', 'ury', 'ury');
  for (const page of uryPages) {
    const entry = join(source, 'public', page, 'index.html');
    if (!existsSync(entry) || !statSync(entry).isFile()) {
      throw new Error(`URY 前端产物缺少入口：${page}`);
    }
  }
  await mkdir(join(app, 'www'), { recursive: true });
  const legacy = ['urypos', 'mosaic'].filter(page =>
    existsSync(join(source, 'public', page, 'index.html')));
  for (const page of [...uryPages, ...legacy]) {
    const from = join(source, 'public', page);
    await cp(from, join(app, 'public', page), { recursive: true, dereference: true });
    // 与固定版本中的各工作区 copy-html-entry 入口保持一致。
    await cp(join(from, 'index.html'), join(app, 'www', `${page}.html`));
  }
}

export async function prepareUry(bench, { locks, assets } = {}) {
  if (locks && assets) throw new Error('URY 前端锁和已验收产物需选择一种输入');
  if (assets) {
    await copyUryAssets(bench, localInput(assets, 'URY 前端产物目录'));
    return { prebuilt: true };
  }
  const app = join(bench, 'apps', 'ury');
  const path = locks ? join(localInput(locks, 'URY 前端锁目录'), 'package-lock.json')
    : uryLock;
  verifyUryLock(app, path);
  return { prebuilt: false, lock: path };
}

async function buildUry(bench, stage, paths, run, env, input) {
  if (input.prebuilt) return;
  // npm 使用独立工作副本，外部锁只覆盖该副本中的锁文件，四个 Git 检出保持原样。
  const dir = join(stage, 'ury-npm');
  await cp(join(bench, 'apps', 'ury'), dir, { recursive: true, filter: excludeBuildFiles });
  await cp(input.lock, join(dir, 'package-lock.json'));
  const download = env.CITIZENCHAIN_PREPARE_TUYU === '1';
  const source = env.CITIZENCHAIN_TUYUFOOD_NPM_CACHE ?? join(paths.cache, 'npm');
  const cache = download ? source : join(stage, 'npm');
  if (!download && existsSync(join(source, '_cacache'))) await cp(join(source, '_cacache'), join(cache, '_cacache'), { recursive: true });
  const npm = join(dirname(realpathSync(paths.node)), process.platform === 'win32'
    ? 'node_modules/npm/bin/npm-cli.js' : '../lib/node_modules/npm/bin/npm-cli.js');
  await run(paths.node, [npm, 'ci', download ? '--prefer-offline' : '--offline', '--ignore-scripts', '--no-audit', '--no-fund', '--cache', cache], dir);
  for (const name of Object.keys(uryWorkspaces)) {
    await run(paths.node, [npm, 'run', 'build', '--workspace', name, '--offline', '--cache', cache], dir);
  }
  await copyUryAssets(bench, join(dir, 'ury'));
}

export function verifyAssets(bench) {
  const assets = join(bench, 'sites', 'assets');
  const map = read(join(assets, 'assets.json'));
  if (!map || Array.isArray(map) || Object.keys(map).length === 0) {
    throw new Error('Frappe 资产索引为空');
  }
  for (const [name, url] of Object.entries(map)) {
    if (typeof url !== 'string' || !/^\/assets\/[a-z]+\/[a-zA-Z0-9_./-]+$/u.test(url)
        || url.split('/').includes('..') || !existsSync(join(assets, url.slice(8)))
        || !realpathSync(join(assets, url.slice(8))).startsWith(realpathSync(assets) + (process.platform === 'win32' ? '\\' : '/'))) {
      throw new Error(`资产索引指向不存在或无效的文件：${name}`);
    }
  }
  for (const page of uryPages) {
    if (!existsSync(join(assets, 'ury', page, 'index.html'))) {
      throw new Error(`缺少 URY 前端运行件：${page}`);
    }
  }
}

async function frontend(bench, work, paths, run, env, ury) {
  const assets = join(bench, 'sites', 'assets');
  await mkdir(assets, { recursive: true });
  await writeFile(join(bench, 'sites', 'apps.txt'), apps.join('\n') + '\n');
  // ERPNext/Vite 读取站点开发代理设置。这个最小文件只用于构建，营业站点由宿主配置。
  const buildConfig = join(bench, 'sites', 'common_site_config.json');
  await writeFile(buildConfig, JSON.stringify({ webserver_port: 8000 }) + '\n');
  const download = env.CITIZENCHAIN_PREPARE_TUYU === '1';
  const supplied = env.YARN_CACHE_FOLDER ?? join(paths.cache, 'yarn');
  const cache = download ? supplied : join(work, 'yarn');
  const cached = basename(supplied) === 'v6' ? supplied : join(supplied, 'v6');
  if (!download && existsSync(cached)) {
    if (process.platform === 'darwin') {
      await mkdir(cache, { recursive: true });
      await run('/bin/cp', ['-cR', cached, join(cache, 'v6')], work);
    } else {
      await cp(cached, join(cache, 'v6'), { recursive: true });
    }
  }
  const install = ['install', download ? '--prefer-offline' : '--offline', '--frozen-lockfile', '--ignore-scripts', '--non-interactive', '--cache-folder', cache];
  // 不执行上游安装钩子，避免构建阶段的包管理器私自安装或下载其它工具。
  for (const dir of yarnDirectories(bench)) await run(paths.node, [paths.yarn, ...install], dir);
  // 沿用 Frappe 构建视图中 public/node_modules 的布局，打包时排除整个构建依赖目录。
  for (const app of ['frappe', 'erpnext', 'hrms']) {
    const source = join(bench, 'apps', app);
    const link = join(source, app, 'public', 'node_modules');
    await symlink(join(source, 'node_modules'), link, process.platform === 'win32' ? 'junction' : 'dir');
  }
  const frappe = join(bench, 'apps', 'frappe');
  const buildApps = apps.filter(app => app !== 'ury');
  await run(paths.node, ['esbuild', '--apps', buildApps.join(','), '--production'], frappe, {
    FRAPPE_BENCH_ROOT: bench, FRAPPE_DOCKER_BUILD: '1',
  });
  for (const app of buildApps.slice(1)) {
    await run(paths.node, [paths.yarn, 'run', 'build'], join(bench, 'apps', app));
  }
  await buildUry(bench, work, paths, run, env, ury);
  for (const app of apps) {
    const from = join(bench, 'apps', app, app, 'public');
    if (existsSync(from)) await cp(from, join(assets, app), { recursive: true, dereference: true, force: false, filter: excludeBuildFiles });
  }
  await buildScanner(bench);
  verifyAssets(bench);
  await rm(buildConfig);
}

export async function build(env = process.env, { sourcesOnly = false } = {}) {
  const platform = env.CITIZENCHAIN_BUILD_PLATFORM;
  const work = workDirectory(env.CITIZENCHAIN_WORK_DIR, platform, 'tuyufood');
  if (product.platforms[platform].host !== process.platform || product.platforms[platform].arch !== process.arch) {
    throw new Error('餐饮运行件必须在对应原生平台构建');
  }
  const local = env.CITIZENCHAIN_LOCAL_BUILD === '1' || basename(work) === 'local-darwin';
  const paths = toolPaths(env, local);
  const lock = readLock();
  await mkdir(work, { recursive: true });
  if (realpathSync(work) !== work) throw new Error('餐饮构建目录不能经过符号链接');
  const task = join(work, 'onapp');
  await mkdir(task, { recursive: true });
  if (realpathSync(task) !== task) throw new Error('餐饮任务目录不能经过符号链接');
  const stage = await mkdtemp(join(task, 'tuyufood-'));
  // macOS 的 git 由可执行件真实位置解析 HTTPS 帮助程序，用工具目录内的符号链接会丢失该路径。
  const git = join(paths.bin, process.platform === 'win32' ? 'git.exe' : 'git');
  const run = runner({ ...env, PATH: [paths.bin, paths.yarnBin, env.PATH ?? ''].join(delimiter),
    TMPDIR: stage, TMP: stage, TEMP: stage, YARN_CACHE_FOLDER: join(stage, 'yarn'),
    GIT_TERMINAL_PROMPT: '0', PIP_NO_INDEX: '1', COREPACK_ENABLE_NETWORK: '0' },
  existsSync(git) ? realpathSync(git) : 'git');
  const bench = join(stage, 'bench');
  try {
    await checkoutApps(join(bench, 'apps'), lock, run);
    if (sourcesOnly) return;
    const ury = await prepareUry(bench, {
      locks: env.CITIZENCHAIN_TUYUFOOD_URY_LOCKS, assets: env.CITIZENCHAIN_TUYUFOOD_URY_ASSETS,
    });
    requireFrontendLocks(bench);
    const wheels = env.CITIZENCHAIN_TUYUFOOD_WHEELS ?? join(paths.cache, 'wheels');
    if (!wheels || !isAbsolute(wheels) || !existsSync(wheels) || !statSync(wheels).isDirectory()) {
      throw new Error('缺少餐饮运行依赖的离线 wheel 目录（CITIZENCHAIN_TUYUFOOD_WHEELS）');
    }
    if (!paths.node || await run(paths.node, ['--version'], stage) !== `v${product.tools.node}`
        || await run(paths.node, [paths.yarn, '--version'], stage) !== lock.yarn) {
      throw new Error('已有 Node 或 Yarn 版本与餐饮构建声明不一致');
    }
    await frontend(bench, stage, paths, run, env, ury);
    for (const app of apps) {
      const changed = await run('git', ['status', '--porcelain', '--untracked-files=no'], join(bench, 'apps', app));
      if (changed) throw new Error(`${app} 的构建修改了已跟踪的上游文件`);
    }
    const runtime = join(stage, 'runtime');
    await cp(bench, join(runtime, 'bench'), { recursive: true, verbatimSymlinks: true, filter: excludeBuildFiles });
    await adaptSiteBootstrap(runtime);
    const node = join(runtime, 'node', 'bin');
    await mkdir(node, { recursive: true });
    await cp(realpathSync(paths.node), join(node, process.platform === 'win32' ? 'node.exe' : 'node'));
    await pythonRuntime(runtime, join(runtime, 'bench'), stage, paths, lock, wheels, run, apps, [], env.CITIZENCHAIN_PREPARE_TUYU === '1');
    verifyAssets(join(runtime, 'bench'));
    let bundle = work;
    for (const segment of ['resources', 'onapp-bin', 'modules', 'tuyufood']) {
      bundle = join(bundle, segment);
      await mkdir(bundle, { recursive: true });
      if (realpathSync(bundle) !== bundle) throw new Error('餐饮装包目录不能经过符号链接');
    }
    const output = join(bundle, 'runtime');
    if (existsSync(output)) throw new Error('餐饮运行件输出已存在，请使用本轮独占构建现场');
    await rename(runtime, output);
    console.log(`途遇餐饮运行件：${output}`);
  } finally {
    await rm(stage, { recursive: true, force: true });
  }
}

if (import.meta.main) {
  const flag = process.argv[2];
  if (process.argv.length > 3 || (flag !== undefined && flag !== '--verify-sources')) {
    throw new Error('用法：node onapp/tuyufood/build.mjs [--verify-sources]');
  }
  try {
    await build(process.env, { sourcesOnly: flag === '--verify-sources' });
  } catch (error) {
    console.error(error.message);
    process.exitCode = 1;
  }
}
