// 使用锁定 Kamra 已随源码交付的网页，以及原锁构建的 Frappe 运行资源。
import { existsSync, readFileSync, realpathSync } from 'node:fs';
import { cp, mkdir, mkdtemp, rename, rm } from 'node:fs/promises';
import { basename, delimiter, join, resolve } from 'node:path';
import { pathToFileURL } from 'node:url';
import { product } from '../../scripts/config.mjs';
import { adaptSiteBootstrap, checkout, excludeBuildFiles, framework, pythonRuntime, readSharedLock, runner, toolPaths, workDirectory } from '../src/frappe/build.mjs';

export const iconSource = '../../assets/icons/tuyuhotel.png';
export const runtimeScripts = 'frappe';

export function enabled(env, local) {
  return local || Boolean(env.CITIZENCHAIN_TUYUFOOD_WHEELS);
}

const lockPath = join(import.meta.dirname, 'sources.lock.json');
export function source() {
  const {kamra, pythonPackages} = JSON.parse(readFileSync(lockPath, 'utf8'));
  if (kamra?.repository !== 'https://github.com/tuyutata/kamra-pms.git' || !/^[0-9a-f]{40}$/u.test(kamra.commit)
      || !Array.isArray(pythonPackages) || pythonPackages.some(pkg => !/^packaging==[0-9]+\.[0-9]+$/u.test(pkg))
      || pythonPackages.length !== 1) {
    throw new Error('Kamra 源码锁无效');
  }
  return {kamra, pythonPackages};
}

function verify(bench) {
  const assets = join(bench, 'sites', 'assets');
  const map = JSON.parse(readFileSync(join(assets, 'assets.json'), 'utf8'));
  if (!Object.keys(map).length || !Object.values(map).every(url =>
    /^\/assets\/frappe\/[a-zA-Z0-9_./-]+$/u.test(url) && !url.split('/').includes('..')
    && existsSync(join(assets, url.slice(8))))) {
    throw new Error('Frappe 资源索引不完整');
  }
  const root = join(assets, 'kamra', 'frontend');
  const shell = readFileSync(join(root, 'index.html'), 'utf8');
  const resources = [...shell.matchAll(/(?:src|href)="\/assets\/kamra\/frontend\/([^"]+)"/gu)];
  if (!resources.some(([, name]) => name.endsWith('.js'))
      || !resources.some(([, name]) => name.endsWith('.css'))
      || resources.some(([, name]) => name.split('/').includes('..') || !existsSync(join(root, name)))) {
    throw new Error('固定 Kamra 网页资源不完整');
  }
}

export async function build(env = process.env) {
  const platform = env.CITIZENCHAIN_BUILD_PLATFORM;
  const work = workDirectory(env.CITIZENCHAIN_WORK_DIR, platform, 'tuyuhotel');
  const plan = product.platforms[platform];
  if (plan.host !== process.platform || plan.arch !== process.arch) {
    throw new Error('Kamra 需在对应原生平台构建');
  }
  const paths = toolPaths(env, env.CITIZENCHAIN_LOCAL_BUILD === '1' || basename(work) === 'local-darwin');
  const download = env.CITIZENCHAIN_PREPARE_TUYU === '1';
  const task = join(work, 'onapp');
  await mkdir(task, {recursive: true});
  if (realpathSync(task) !== task) throw new Error('酒店构建目录不能经过符号链接');
  const stage = await mkdtemp(join(task, 'tuyuhotel-'));
  const git = join(paths.bin, process.platform === 'win32' ? 'git.exe' : 'git');
  const run = runner({
    ...env, PATH: [paths.bin, paths.yarnBin, env.PATH ?? ''].join(delimiter),
    TMPDIR: stage, TMP: stage, TEMP: stage, GIT_TERMINAL_PROMPT: '0',
    PIP_NO_INDEX: '1', COREPACK_ENABLE_NETWORK: '0',
  }, existsSync(git) ? realpathSync(git) : 'git');
  try {
    const lock = readSharedLock(), hotel = source(), bench = join(stage, 'bench'), kamra = join(bench, 'apps', 'kamra');
    const checks = await Promise.allSettled([
      checkout(kamra, hotel.kamra, run),
      framework(bench, stage, paths, lock, run, env.YARN_CACHE_FOLDER ?? join(paths.cache, 'yarn'), ['frappe'], download),
    ]);
    for (const check of checks) if (check.status === 'rejected') throw check.reason;
    const publicDir = join(kamra, 'kamra', 'public');
    await cp(publicDir, join(bench, 'sites', 'assets', 'kamra'), {recursive: true, filter: excludeBuildFiles});
    const runtime = join(stage, 'runtime');
    await cp(bench, join(runtime, 'bench'), {recursive: true, verbatimSymlinks: true, filter: excludeBuildFiles});
    await adaptSiteBootstrap(runtime);
    await rm(join(runtime, 'bench/sites/common_site_config.json'));
    await pythonRuntime(runtime, join(runtime, 'bench'), stage, paths, lock,
      env.CITIZENCHAIN_TUYUFOOD_WHEELS ?? join(paths.cache, 'wheels'), run, ['frappe', 'kamra'], hotel.pythonPackages, download);
    verify(join(runtime, 'bench'));
    if (await run('git', ['status','--porcelain','--untracked-files=no'], kamra)) {
      throw new Error('构建修改了 Kamra 固定源码');
    }
    const output = join(work, 'resources/onapp-bin/modules/tuyuhotel');
    await mkdir(output, {recursive: true});
    if (realpathSync(output) !== output) throw new Error('酒店装包目录不能经过符号链接');
    const current = join(output, 'runtime');
    const old = join(stage, 'previous');
    if (existsSync(current)) await rename(current, old);
    try {
      await rename(runtime, current);
    } catch (error) {
      if (existsSync(old)) await rename(old, current);
      throw error;
    }
  } finally {
    await rm(stage, {recursive: true, force: true});
  }
}

if (process.argv[1] && import.meta.url === pathToFileURL(resolve(process.argv[1])).href) {
  try { await build(); }
  catch (error) { console.error(error.message); process.exitCode = 1; }
}
