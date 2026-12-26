// 使用固定 Voyant checkout、原始 pnpm 解析结果和原版 Operator，只在产品打包时接入 Node 驱动。
import { existsSync, readFileSync, realpathSync } from 'node:fs';
import { cp, mkdir, mkdtemp, readdir, rename, rm, writeFile } from 'node:fs/promises';
import { basename, delimiter, isAbsolute, join, resolve } from 'node:path';
import { homedir } from 'node:os';
import { pathToFileURL } from 'node:url';
import { checkout, runner, workDirectory } from '../src/frappe/build.mjs';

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

export function frozenInput(original, overrides) {
  const names = ['@vercel/node>typescript', '@vercel/node>ts-node',
    '@prisma/instrumentation>@opentelemetry/instrumentation',
    'import-in-the-middle', 'require-in-the-middle', 'axios'];
  if (!overrides || Object.keys(overrides).length !== names.length
      || !names.every(name => typeof overrides[name] === 'string')
      || !original.startsWith("lockfileVersion: '9.0'")
      || original.includes('\noverrides:\n')) throw new Error('Voyant 原锁补充条件不符');
  // pnpm 10 的冻结校验需要清单里的 overrides 副本，补录不改变解析项。
  const header = names.map(name => `  ${JSON.stringify(name)}: ${JSON.stringify(overrides[name])}`).join('\n');
  const input = original.replace('\nimporters:\n', `\noverrides:\n${header}\n\nimporters:\n`);
  if (input === original) throw new Error('Voyant 原锁缺少导入者记录');
  return input;
}

// 仅对官方登记站缺失的原版归档补下载地址，原锁的版本和完整性校验继续生效。
export function mirroredInput(input) {
  const lines = input.split('\n');
  for (const artifact of lock.archiveMirror.packages) {
    const [, name, version] = /^(@voyantjs\/[a-z-]+)@([0-9]+\.[0-9]+\.[0-9]+)$/u.exec(artifact) ?? [];
    const index = lines.indexOf(`  '${artifact}':`);
    const resolution = lines[index + 1];
    if (!name || index < 0 || !/^    resolution: \{integrity: sha512-[A-Za-z0-9+/=]+\}$/u.test(resolution)) {
      throw new Error(`Voyant 镜像归档缺少原锁完整性校验：${artifact}`);
    }
    const address = new URL(`${name}/-/${basename(name)}-${version}.tgz`, lock.archiveMirror.registry);
    lines[index + 1] = `${resolution.slice(0, -1)}, tarball: ${address.href}}`;
  }
  return lines.join('\n');
}

// 固定 Nitro 版打包 TypeScript 的 CommonJS helper 时缺少 default。
// 只在生成的 Node 文件内补给 tslib，并保留模块本身提供的 default。
export function nodeInterop(source) {
  const marker = 'isNodeMode || !mod || !mod.__esModule ? __defProp';
  if (source.split(marker).length !== 2) throw new Error('Voyant 的 Rolldown 运行件与固定版本不符');
  return source.replace(marker, 'isNodeMode || !mod || !mod.__esModule'
    + ' || (!__hasOwnProp.call(mod, "default") && typeof mod.__extends === "function"'
    + ' && typeof mod.__awaiter === "function") ? __defProp');
}

async function packageOperator(node, compile, mirror, output) {
  const root = join(mirror,'templates/operator');
  // 流程状态仍由 Voyant 实现及持久化，宿主只选择原版 PostgreSQL Node 驱动。
  await writeFile(join(root,'onapp-adapter.mjs'), `
export * from "./src/api/operator-runtime-adapter.ts";
import { getDbFromEnv } from "./src/api/lib/db.ts";
import { createNodeStandaloneDriver } from "../../packages/workflows-orchestrator-node/src/node-standalone-driver.ts";

export function createOperatorWorkflowDriver(bindings) {
  return createNodeStandaloneDriver({ db: getDbFromEnv(bindings), defaultEnvironment: "production" });
}
`);
  await writeFile(join(root,'onapp-build.mjs'), `
import { fileURLToPath } from "node:url";
import { createBuilder, normalizePath } from "vite";

const adapter = normalizePath(fileURLToPath(new URL("./onapp-adapter.mjs", import.meta.url)));
const composition = normalizePath(fileURLToPath(new URL("./src/api/app.ts", import.meta.url)));
const builder = await createBuilder({
  plugins: [{
    name: "onapp-workflow-driver",
    enforce: "pre",
    resolveId(id, importer) {
      if (id === "./operator-runtime-adapter" && importer === composition) return adapter;
    },
  }],
});
await builder.buildApp();
`);
  await compile(node,['onapp-build.mjs'],root,{
    TUYU_BOOKING_RUNTIME:'1', TUYU_VOYANT_OUTPUT_DIR:output,
  });
  const ssr = join(output,'server/_ssr');
  const chunks = (await readdir(ssr)).filter(file => /^rolldown-runtime-.*\.mjs$/u.test(file));
  if (chunks.length !== 1) throw new Error('缺少单一的 Voyant Rolldown 运行件');
  const runtime = join(ssr,chunks[0]);
  await writeFile(runtime,nodeInterop(readFileSync(runtime,'utf8')));
  await cp(join(root,'migrations'),join(output,'migrations'),{recursive:true});
  await cp(join(mirror,'packages/workflows-orchestrator-node/drizzle'),join(output,'workflows'),{recursive:true});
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
  const mirror = join(stage, 'build');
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
    await cp(source, mirror, {recursive:true,filter:path=>basename(path) !== '.git'});
    const manifest = JSON.parse(readFileSync(join(source,'package.json'),'utf8'));
    const original = readFileSync(join(source,'pnpm-lock.yaml'),'utf8');
    const input = frozenInput(original, manifest.pnpm.overrides);
    const buildLock = join(mirror, 'pnpm-lock.yaml');
    await writeFile(buildLock, input);
    const install = [pnpm,'--filter','operator...','--filter','@voyantjs/workflows-orchestrator-node...',
      'install','--frozen-lockfile',
      '--ignore-scripts','--store-dir',store];
    const diagnostic = error => `${error.cause?.stdout ?? ''}\n${error.message}`;
    try {
      try {
        await compile(node, [...install, '--offline', '--reporter=append-only'], mirror);
      } catch (offlineError) {
        if (!(prepare || env.CITIZENCHAIN_PREPARE_TUYU === '1')
            || !/ERR_PNPM_NO_OFFLINE_(?:TARBALL|META)/u.test(diagnostic(offlineError))) throw offlineError;
        const online = [...install, '--registry=https://registry.npmjs.org', '--prefer-offline', '--reporter=append-only'];
        try {
          await run(node, online, mirror);
        } catch (onlineError) {
          const error = diagnostic(onlineError);
          const missing = error.split('\n').filter(line => line.includes('ERR_PNPM_FETCH_404'));
          if (!missing.some(line => lock.archiveMirror.packages.some(artifact => {
            const name = artifact.slice(0, artifact.lastIndexOf('@'));
            return line.replace(/%40/gi, '@').replace(/%2f/gi, '/').includes(name);
          }))) throw onlineError;
          await writeFile(buildLock, mirroredInput(input));
          await run(node, online, mirror);
        }
      }
    } catch (error) {
      const failure = diagnostic(error).split('\n').find(line => line.includes('ERR_PNPM_'))?.trim();
      throw new Error(failure ? `Voyant 冻结安装失败：${failure}` : error.message, {cause:error});
    }
    if (prepare) return;
    await packageOperator(node,compile,mirror,app);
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
