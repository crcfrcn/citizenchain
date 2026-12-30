// 厂家运行件复用节点已有 Frappe 和 ERPNext 固定版本，以原锁构建两项应用。
import { existsSync, readFileSync, realpathSync } from 'node:fs';
import { cp, mkdir, mkdtemp, rename, rm } from 'node:fs/promises';
import { basename, delimiter, join } from 'node:path';
import { product } from '../../scripts/config.mjs';
import { adaptSiteBootstrap, excludeBuildFiles, framework, pythonRuntime, readSharedLock, runner, toolPaths, workDirectory } from '../src/frappe/build.mjs';

export const iconSource = '../../assets/icons/tuyufactory.png';
export const runtimeScripts = 'frappe';

export function enabled(env, local) {
  return local || Boolean(env.CITIZENCHAIN_TUYUFOOD_WHEELS);
}

export function source() {
  const { apps } = JSON.parse(readFileSync(join(import.meta.dirname, 'sources.lock.json'), 'utf8'));
  if (!Array.isArray(apps) || apps.length !== 2 || apps[0] !== 'frappe' || apps[1] !== 'erpnext') {
    throw new Error('厂家固定运行件须依次加载 Frappe 和 ERPNext');
  }
  return { apps, lock: readSharedLock() };
}

export function verifyAssets(bench) {
  const assets = realpathSync(join(bench, 'sites', 'assets'));
  const entries = Object.values(JSON.parse(readFileSync(join(assets, 'assets.json'), 'utf8')));
  for (const app of source().apps) {
    if (!entries.some(url => typeof url === 'string' && url.startsWith(`/assets/${app}/`))) {
      throw new Error(`缺少 ${app} 原版资源`);
    }
  }
  for (const url of entries) {
    if (typeof url !== 'string' || !/^\/assets\/(frappe|erpnext)\/[a-zA-Z0-9_./-]+$/u.test(url) || url.split('/').includes('..')
        || !existsSync(join(assets, url.slice(8)))) {
      throw new Error('厂家资产索引包含无效入口');
    }
  }
}

export async function build(env = process.env) {
  const platform = env.CITIZENCHAIN_BUILD_PLATFORM;
  const work = workDirectory(env.CITIZENCHAIN_WORK_DIR, platform, 'tuyufactory');
  const plan = product.platforms[platform];
  if (plan.host !== process.platform || plan.arch !== process.arch) {
    throw new Error('厂家运行件必须在对应的原生平台构建');
  }
  const paths = toolPaths(env, env.CITIZENCHAIN_LOCAL_BUILD === '1' || basename(work) === 'local-darwin');
  const download = env.CITIZENCHAIN_PREPARE_TUYU === '1';
  const task = join(work, 'onapp');
  await mkdir(task, {recursive: true});
  if (realpathSync(task) !== task) throw new Error('厂家构建目录不能经过符号链接');
  const stage = await mkdtemp(join(task, 'tuyufactory-'));
  const git = join(paths.bin, process.platform === 'win32' ? 'git.exe' : 'git');
  const run = runner({
    ...env, PATH: [paths.bin, paths.yarnBin, env.PATH ?? ''].join(delimiter),
    TMPDIR: stage, TMP: stage, TEMP: stage, GIT_TERMINAL_PROMPT: '0',
    PIP_NO_INDEX: '1', COREPACK_ENABLE_NETWORK: '0', YARN_CACHE_FOLDER: join(stage, 'yarn'),
  }, existsSync(git) ? realpathSync(git) : 'git');

  try {
    const { apps, lock } = source();
    const bench = join(stage, 'bench');
    const runtime = join(stage, 'runtime');
    await framework(bench, stage, paths, lock, run, env.YARN_CACHE_FOLDER ?? join(paths.cache, 'yarn'), apps, download);
    await rm(join(bench, 'sites', 'common_site_config.json'));
    await cp(bench, join(runtime, 'bench'), {recursive: true, verbatimSymlinks: true, filter: excludeBuildFiles});
    await adaptSiteBootstrap(runtime);
    const node = join(runtime, 'node', 'bin');
    await mkdir(node, {recursive: true});
    await cp(realpathSync(paths.node), join(node, process.platform === 'win32' ? 'node.exe' : 'node'));
    await pythonRuntime(runtime, join(runtime, 'bench'), stage, paths, lock,
      env.CITIZENCHAIN_TUYUFOOD_WHEELS ?? join(paths.cache, 'wheels'), run, apps, [], download);
    verifyAssets(join(runtime, 'bench'));
    // Python 只在本模块的 Frappe 子进程中加载厂家适配，固定源码目录保持原样。
    const adapter = join(runtime, 'adapter');
    await mkdir(adapter);
    await cp(join(import.meta.dirname, 'src', 'postgres.py'), join(adapter, 'sitecustomize.py'));

    const output = join(work, 'resources/onapp-bin/modules/tuyufactory');
    await mkdir(output, {recursive: true});
    if (realpathSync(output) !== output) throw new Error('厂家装包目录不能经过符号链接');
    const current = join(output, 'runtime');
    const previous = join(stage, 'previous');
    if (existsSync(current)) await rename(current, previous);
    try {
      await rename(runtime, current);
    } catch (error) {
      if (existsSync(previous)) await rename(previous, current);
      throw error;
    }
  } finally {
    await rm(stage, {recursive: true, force: true});
  }
}

if (import.meta.main) {
  try { await build(); }
  catch (error) { console.error(error.message); process.exitCode = 1; }
}
