// 使用固定 Voyant checkout、原始 pnpm 解析结果和原版 Operator，只在产品打包时接入 Node 驱动。
import { existsSync, readFileSync, realpathSync } from 'node:fs';
import { cp, mkdir, mkdtemp, rename, rm } from 'node:fs/promises';
import { basename, delimiter, isAbsolute, join, resolve } from 'node:path';
import { homedir } from 'node:os';
import { pathToFileURL } from 'node:url';
import { checkout, runner, workDirectory } from '../src/frontend/build.mjs';

const lock = JSON.parse(readFileSync(join(import.meta.dirname, 'sources.lock.json'), 'utf8'));
export const iconSource = '../../assets/icons/tuyutour.png';
export const runtimeScripts = false;

export function enabled(env) {
  return Boolean(env.CITIZENCHAIN_TOUR_PNPM);
}

function pathInput(value, label) {
  if (!isAbsolute(value ?? '') || !existsSync(value)) throw new Error(`缺少已准备的${label}`);
  return realpathSync(value);
}

export async function build(env = process.env, {prepare = false} = {}) {
  const work = workDirectory(env.CITIZENCHAIN_WORK_DIR, env.CITIZENCHAIN_BUILD_PLATFORM, 'tuyutour');
  if (lock.repository !== 'https://github.com/tuyutata/voyant.git' || !/^[0-9a-f]{40}$/u.test(lock.commit)) {
    throw new Error('Voyant 源码锁无效');
  }
  const tools = pathInput(env.CITIZENCHAIN_TATAKU ?? join(homedir(), 'tataku'), 'tataku');
  const suffix = process.platform === 'win32' ? '.exe' : '';
  const node = pathInput(env.NODE ?? join(tools, 'bin/node' + suffix), 'Node');
  const pnpm = pathInput(env.CITIZENCHAIN_TOUR_PNPM, 'pnpm 10.18.0');
  const cache = env.CITIZENCHAIN_TOUR_STORE ?? join(tools, 'sources/tuyutour/pnpm');
  if (!isAbsolute(cache)) throw new Error('Voyant 依赖缓存须使用绝对路径');
  if (prepare) await mkdir(cache, {recursive:true});
  const store = pathInput(cache, 'Voyant 原锁依赖缓存');
  const task = join(work, 'onapp');
  await mkdir(task, {recursive:true});
  if (realpathSync(task) !== task) throw new Error('Voyant 构建目录不能经过符号链接');
  const stage = await mkdtemp(join(task, 'tuyutour-'));
  const source = join(stage, 'source');
  const runtime = join(stage, 'runtime');
  const app = join(runtime, 'operator');
  const git = realpathSync(join(tools,'bin/git'+suffix));
  const path = [join(tools,'bin'), env.PATH ?? ''].join(delimiter);
  const buildEnv = {
    PATH:path, TMPDIR:stage, TMP:stage, TEMP:stage,
    ...(process.platform === 'win32' ? {SystemRoot:env.SystemRoot} : {}),
    COREPACK_ENABLE_NETWORK:'0', PLAYWRIGHT_SKIP_BROWSER_DOWNLOAD:'1',
    NODE_OPTIONS:'--max-old-space-size=8192', CI:'true',
  };
  const run = runner({...env, ...buildEnv, GIT_TERMINAL_PROMPT:'0'}, git);
  const compile = runner(buildEnv, git);
  try {
    if (await run(node,['--version'],stage) !== `v${lock.node}`
        || await run(node,[pnpm,'--version'],stage) !== lock.pnpm) {
      throw new Error('已有 Node 或 pnpm 版本与 Voyant 声明不一致');
    }
    let repository = lock.repository;
    if (env.CITIZENCHAIN_TOUR_SOURCE) {
      const cached = pathInput(env.CITIZENCHAIN_TOUR_SOURCE, '已核对的 Voyant 检出');
      const [origin, head] = await Promise.all([
        run('git', ['remote','get-url','origin'], cached),
        run('git', ['rev-parse','HEAD'], cached),
      ]);
      if (origin !== lock.repository || head !== lock.commit) {
        throw new Error('本机 Voyant 检出的来源或提交与锁不符');
      }
      repository = cached;
    }
    await checkout(source, {repository,commit:lock.commit}, run);
    const install = [pnpm, '--filter', 'operator...', '--filter', '@voyantjs/workflows-orchestrator-node...',
      'install', '--frozen-lockfile', '--ignore-scripts', '--store-dir', store];
    if (prepare || env.CITIZENCHAIN_PREPARE_TUYU === '1') {
      await run(node, [...install, '--registry=https://registry.npmjs.org', '--prefer-offline'], source);
    } else {
      await compile(node, [...install, '--offline'], source);
    }
    if (prepare) return;
    const operator = join(source, 'templates/operator');
    await compile(node, ['scripts/build-tuyu.mjs'], operator, {TUYU_VOYANT_OUTPUT_DIR:app});
    await cp(join(source, 'packages/workflows-orchestrator-node/drizzle'), join(app, 'workflows'), {recursive:true});
    for (const file of ['server/index.mjs','migrations/meta/_journal.json','workflows/meta/_journal.json']) {
      if (!existsSync(join(app,file))) throw new Error('Voyant 原版 operator 构建不完整');
    }
    if (await run('git',['status','--porcelain','--untracked-files=no'],source)
        || await run('git',['rev-parse','HEAD'],source) !== lock.commit) {
      throw new Error('Voyant 固定上游源码不一致');
    }
    const localNode = join(runtime,'node/bin');
    await mkdir(localNode,{recursive:true});
    await cp(node,join(localNode,'node'+suffix));
    const bundle = join(work,'resources/onapp-bin/modules/tuyutour');
    await mkdir(bundle,{recursive:true});
    if (realpathSync(bundle) !== bundle) throw new Error('Voyant 运行件目录不能经过符号链接');
    const current = join(bundle,'runtime'), old = join(stage,'previous');
    if (existsSync(current)) await rename(current,old);
    try {
      await rename(runtime,current);
    } catch (error) {
      if (existsSync(old)) await rename(old,current);
      throw error;
    }
  } finally {
    await rm(stage,{recursive:true,force:true});
  }
}

if (process.argv[1] && import.meta.url === pathToFileURL(resolve(process.argv[1])).href) {
  try { await build(process.env,{prepare:process.argv[2] === '--prepare'}); }
  catch (error) { console.error(error.message); process.exitCode = 1; }
}
