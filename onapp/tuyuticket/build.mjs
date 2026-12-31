// 使用固定的 Hi.Events 后端、原始 Composer/Yarn 锁和原版浏览器工作台。
import { existsSync, readFileSync, realpathSync } from 'node:fs';
import { cp, mkdir, mkdtemp, readdir, rename, rm } from 'node:fs/promises';
import { join, resolve, basename, isAbsolute, delimiter, relative } from 'node:path';
import { pathToFileURL } from 'node:url';
import { checkout, runner, workDirectory } from '../src/frontend/build.mjs';

const lock = JSON.parse(readFileSync(join(import.meta.dirname, 'sources.lock.json'), 'utf8'));
export const iconSource = '../../assets/icons/tuyuticket.png';
export const runtimeScripts = false;
export const postgresAddon = true;

export function enabled(env) {
  return Boolean(env.CITIZENCHAIN_TICKET_PHP);
}

function input(value, label) {
  if (!isAbsolute(value ?? '') || !existsSync(value)) throw new Error(`缺少已安装的${label}`);
  return realpathSync(value);
}

function packable(path) {
  return !['.git', '.env', 'node_modules', 'vendor', 'dist', '.DS_Store'].includes(basename(path));
}

export function verifyPhpExtensions(backend, loaded) {
  const manifest = JSON.parse(readFileSync(join(backend, 'composer.json'), 'utf8'));
  const composerLock = JSON.parse(readFileSync(join(backend, 'composer.lock'), 'utf8'));
  const requirements = [manifest.require, composerLock.platform, ...composerLock.packages.map(entry => entry.require)];
  const required = new Set(['pdo_pgsql']);
  for (const dependencies of requirements) {
    for (const name of Object.keys(dependencies ?? {})) {
      if (name.startsWith('ext-')) required.add(name.slice(4).toLowerCase());
    }
  }
  if (JSON.stringify([...required].sort()) !== JSON.stringify(lock.phpExtensions)) {
    throw new Error('票务 PHP 扩展清单与原始 Composer 生产依赖锁不符');
  }
  const enabled = new Set(loaded.toLowerCase().split(/\s+/u));
  const missing = lock.phpExtensions.filter(name => !enabled.has(name));
  if (missing.length) throw new Error(`票务缺少锁定的 PHP 扩展：${missing.join('、')}`);
}

export function verifyVendor(backend, vendor) {
  const read = path => JSON.parse(readFileSync(path, 'utf8'));
  const expected = read(join(backend, 'composer.lock')).packages;
  const installed = read(join(vendor, 'composer/installed.json')).packages;
  const actual = new Map(installed.map(entry => [entry.name, entry]));
  if (!existsSync(join(vendor, 'autoload.php')) || !expected.every(entry => {
    const match = actual.get(entry.name);
    return match?.version === entry.version
      && (match?.dist?.reference ?? match?.source?.reference) === (entry.dist?.reference ?? entry.source?.reference);
  })) throw new Error('Hi.Events 的本机 PHP 依赖与原始 Composer 锁不一致');
}

// PostgreSQL 基础包可能只带 plpgsql。用同一 19.0 的 PGXS 构建原版 contrib。
export async function buildPostgres(env = process.env, {test = false} = {}) {
  const work = workDirectory(env.CITIZENCHAIN_WORK_DIR, env.CITIZENCHAIN_BUILD_PLATFORM, 'tuyuticket');
  const local = env.CITIZENCHAIN_LOCAL_BUILD === '1' || basename(work) === 'local-darwin';
  const tools = input(env.CITIZENCHAIN_TATAKU, 'tataku 工具目录');
  const pg = input(env.CITIZENCHAIN_PG_DIST ?? (local ? join(tools, 'libraries/postgresql-19.0') : undefined), 'PostgreSQL 19.0');
  const suffix = process.platform === 'win32' ? '.exe' : '';
  const git = realpathSync(join(tools, 'bin/git' + suffix));
  const run = runner({...env, GIT_TERMINAL_PROMPT:'0'}, git);
  const bin = join(pg, 'bin', 'pg_config' + suffix);
  if (await run(bin, ['--version'], work) !== `PostgreSQL ${lock.postgres.version}`
      || lock.postgres.repository !== 'https://github.com/postgres/postgres.git'
      || !/^[0-9a-f]{40}$/u.test(lock.postgres.commit)) {
    throw new Error('票务扩展与 PostgreSQL 源码锁不一致');
  }
  const [share, lib] = await Promise.all([
    run(bin, ['--sharedir'], work),run(bin, ['--pkglibdir'], work),
  ]);
  const library = 'pg_trgm' + (process.platform === 'darwin' ? '.dylib' : process.platform === 'win32' ? '.dll' : '.so');
  const extension = join(share, 'extension');
  const installed = existsSync(join(extension, 'pg_trgm.control')) && existsSync(join(lib, library));
  const task = join(work, 'onapp');
  await mkdir(task, {recursive:true});
  const stage = await mkdtemp(join(task, 'ticket-pg-'));
  try {
    let from = {extension, lib};
    if (!installed) {
      if (process.platform === 'win32') throw new Error('Windows PostgreSQL 19.0 交付目录缺少原版 pg_trgm');
      const source = join(stage, 'source');
      await mkdir(source);
      await run('git', ['init','-q'],source);
      await run('git', ['remote','add','origin',lock.postgres.repository],source);
      await run('git', ['sparse-checkout','set','--cone','contrib/pg_trgm'],source);
      await run('git', ['fetch','--quiet','--depth=1','--filter=blob:none','--no-tags','origin',lock.postgres.commit],source);
      if (await run('git',['rev-parse','FETCH_HEAD'],source) !== lock.postgres.commit) throw new Error('PostgreSQL 扩展提交不一致');
      await run('git',['checkout','-q','--detach',lock.postgres.commit],source);
      const directory = join(source,'contrib/pg_trgm'), dest = join(stage,'install');
      const make = ['USE_PGXS=1','PG_CONFIG='+bin];
      await run('make',['-j4',...make],directory);
      await run('make',[...make,'DESTDIR='+dest,'install'],directory);
      from = {extension:join(dest,extension),lib:join(dest,lib)};
    }
    const addon = join(stage, 'postgres');
    if (test) {
      for (const name of ['bin','share','lib']) {
        await cp(join(pg,name),join(addon,name),{recursive:true,dereference:true});
      }
    }
    const put = (base, file) => join(addon, relative(pg,base), file);
    await mkdir(put(extension,''),{recursive:true});
    await mkdir(put(lib,''),{recursive:true});
    for (const name of await readdir(from.extension)) {
      if (name === 'pg_trgm.control' || /^pg_trgm--.+\.sql$/u.test(name)) {
        await cp(join(from.extension,name),put(extension,name));
      }
    }
    await cp(join(from.lib,library),put(lib,library));
    const output = join(work, test ? 'onapp/ticket-test/postgres' : 'onapp/tuyuticket/postgres');
    await mkdir(join(output,'..'),{recursive:true});
    await rm(output,{recursive:true,force:true});
    await rename(addon,output);
  } finally {
    await rm(stage,{recursive:true,force:true});
  }
}

export async function build(env = process.env, {backendOnly = false} = {}) {
  const platform = env.CITIZENCHAIN_BUILD_PLATFORM;
  const work = workDirectory(env.CITIZENCHAIN_WORK_DIR, platform, 'tuyuticket');
  if (lock.repository !== 'https://github.com/tuyutata/Hi.Events.git' || !/^[0-9a-f]{40}$/u.test(lock.commit)) {
    throw new Error('Hi.Events 源码锁无效');
  }
  const tools = input(env.CITIZENCHAIN_TATAKU, 'tataku 工具目录');
  const phpRoot = input(env.CITIZENCHAIN_TICKET_PHP, 'PHP 运行环境');
  const suffix = process.platform === 'win32' ? '.exe' : '';
  const php = name => input(join(phpRoot, 'bin', name + suffix), name);
  const node = input(join(tools, 'bin/node' + suffix), 'Node');
  const yarn = input(join(tools, 'yarn/lib/cli.js'), 'Yarn Classic');
  const git = realpathSync(join(tools, 'bin/git' + suffix));
  const download = env.CITIZENCHAIN_PREPARE_TUYU === '1';
  const task = join(work, 'onapp');
  await mkdir(task, {recursive: true});
  if (realpathSync(task) !== task) throw new Error('票务构建目录不能经过符号链接');
  const stage = await mkdtemp(join(task, 'tuyuticket-'));
  const source = join(stage, 'source');
  const product = join(stage, 'runtime');
  const path = [join(tools, 'bin'), env.PATH ?? ''].join(delimiter);
  const buildEnv = {...env, PATH: path, TMPDIR: stage, GIT_TERMINAL_PROMPT: '0', COREPACK_ENABLE_NETWORK: '0'};
  if (download) {
    delete buildEnv.COMPOSER_DISABLE_NETWORK;
    buildEnv.COMPOSER_CACHE_DIR = join(tools, 'sources/tuyuticket/composer');
  } else {
    buildEnv.COMPOSER_DISABLE_NETWORK = '1';
  }
  const run = runner(buildEnv, git);
  try {
    await checkout(source, {repository:lock.repository,commit:lock.commit}, run);
    if (await run(php('php'), ['-n','-r','echo PHP_VERSION;'], stage) !== lock.php
        || await run(node, [yarn,'--version'], stage) !== lock.yarn) {
      throw new Error('已有 PHP 或 Yarn 版本与票务锁不一致');
    }
    const backend = join(source, 'backend');
    verifyPhpExtensions(backend, await run(php('php'), ['-n', '-m'], stage));
    let vendor;
    if (env.CITIZENCHAIN_TICKET_VENDOR) {
      vendor = input(env.CITIZENCHAIN_TICKET_VENDOR, '已准备的 Composer vendor');
    } else {
      const composer = input(env.CITIZENCHAIN_TICKET_COMPOSER, 'Composer');
      await run(php('php'), ['-n',composer,'install','--no-dev','--no-plugins','--no-scripts','--no-interaction','--prefer-dist'], backend);
      vendor = join(backend, 'vendor');
    }
    verifyVendor(backend, vendor);
    if (!backendOnly) {
      // 独立候选沿用节点已交付的 pg_trgm，只有节点整包生成该扩展。
      if (env.CITIZENCHAIN_SELECTED_MODULE !== 'tuyuticket') await buildPostgres(env);
      const frontend = join(source, 'frontend');
      const cache = input(env.CITIZENCHAIN_TICKET_YARN_CACHE, '票务 Yarn 缓存');
      await run(node, [yarn,'install',download ? '--prefer-offline' : '--offline','--frozen-lockfile','--ignore-scripts','--non-interactive','--cache-folder',cache], frontend);
      const manifest = readFileSync(join(import.meta.dirname, 'module.toml'), 'utf8');
      const entry = /^url = ("[^"]+")$/mu.exec(manifest);
      if (!entry) throw new Error('票务模块缺少入口网址');
      const url = new URL(JSON.parse(entry[1]));
      if (url.protocol !== 'https:' || url.href !== url.origin + '/') throw new Error('票务模块入口必须是 HTTPS 源');
      // 上游 Vite 会将构建进程环境注入网页。只提供工作台需要的公开配置。
      const browser = runner({PATH: path, TMPDIR: stage, TEMP: stage, TMP: stage,
        ...(process.platform === 'win32' ? {SystemRoot: env.SystemRoot, WINDIR: env.WINDIR} : {}),
        VITE_API_URL_CLIENT: '/api', VITE_FRONTEND_URL: url.origin}, git);
      await browser(node, ['node_modules/vite/bin/vite.js','build'], frontend);
      const dist = join(frontend, 'dist');
      const shell = readFileSync(join(dist, 'index.html'), 'utf8');
      const script = shell.match(/src="\/(assets\/[^"]+\.js)"/u)?.[1];
      if (!script || !existsSync(join(dist, script))) throw new Error('Hi.Events 工作台构建不完整');
      await cp(dist, join(product, 'frontend'), {recursive:true});
    }
    if (await run('git', ['status','--porcelain','--untracked-files=no'], source)) {
      throw new Error('Hi.Events 构建改变了固定源码');
    }
    await cp(backend, join(product, 'backend'), {recursive:true,filter:packable});
    await cp(vendor, join(product, 'backend/vendor'), {recursive:true,dereference:true});
    const phpBin = join(product, 'php/bin');
    await mkdir(phpBin, {recursive:true});
    for (const name of ['php','php-cgi']) await cp(php(name), join(phpBin, name + suffix));
    if (process.platform === 'win32') {
      // Windows 的同版本 PHP 发行包通过 bin 内的动态库提供运行时。
      const {readdir} = await import('node:fs/promises');
      for (const entry of await readdir(join(phpRoot,'bin'))) {
        if (entry.endsWith('.dll')) await cp(join(phpRoot,'bin',entry), join(phpBin,entry));
      }
    }
    await run(join(phpBin,'php'+suffix), ['-n','-r',
      'require "vendor/autoload.php"; exit(extension_loaded("pdo_pgsql") ? 0 : 1);'], join(product,'backend'));
    const output = join(work, backendOnly ? 'onapp/ticket-test' : 'resources/onapp-bin/modules/tuyuticket');
    await mkdir(output, {recursive:true});
    if (realpathSync(output) !== output) throw new Error('票务输出目录不能经过符号链接');
    const current = join(output, 'runtime'), old = join(stage, 'previous');
    if (existsSync(current)) await rename(current, old);
    try {
      await rename(product, current);
    } catch (error) {
      if (existsSync(old)) await rename(old, current);
      throw error;
    }
  } finally {
    await rm(stage, {recursive:true,force:true});
  }
}

if (process.argv[1] && import.meta.url === pathToFileURL(resolve(process.argv[1])).href) {
  try {
    if (process.argv[2] === '--test-postgres') await buildPostgres(process.env, {test:true});
    else await build(process.env, {backendOnly: process.argv[2] === '--test-backend'});
  } catch (error) {
    console.error(error.message);
    process.exitCode = 1;
  }
}
