// 构建 Frappe 基础资源，按原锁安装，并为各模块复用同一套 Python 配方。
import { existsSync, readFileSync, realpathSync } from 'node:fs';
import { cp, mkdir, readFile, readdir, symlink, writeFile } from 'node:fs/promises';
import { createHash } from 'node:crypto';
import { createRequire } from 'node:module';
import { basename, join } from 'node:path';
import { product } from '../../../scripts/config.mjs';
import { execFile } from 'node:child_process';
import { homedir } from 'node:os';
import { delimiter, dirname, isAbsolute, resolve } from 'node:path';
import { pathToFileURL } from 'node:url';
import { promisify } from 'node:util';

const exec = promisify(execFile);
const root = resolve(import.meta.dirname, '../../..');

export function readSharedLock(path = join(import.meta.dirname, 'sources.lock.json')) {
  const lock = JSON.parse(readFileSync(path, 'utf8'));
  const check = (entry, repository) => {
    if (entry?.repository !== repository || !/^[0-9a-f]{40}$/u.test(entry.commit)) {
      throw new Error(`Frappe 共用源码锁无效：${repository}`);
    }
  };
  for (const app of ['frappe', 'erpnext']) check(lock.apps?.[app], `https://github.com/tuyutata/${app}.git`);
  check(lock.airDatepicker, 'https://github.com/frappe/air-datepicker.git');
  for (const app of ['pypika', 'gunicorn']) check(lock.pythonSources?.[app], `https://github.com/frappe/${app}.git`);
  const checkArchive = (name, entry, extension) => {
    const filename = typeof entry?.url === 'string' && entry.url.match(
      /^https:\/\/files\.pythonhosted\.org\/packages\/[a-f0-9]{2}\/[a-f0-9]{2}\/[a-f0-9]{60}\/([a-zA-Z0-9_.-]+)$/u)?.[1];
    const suffix = `-${entry?.version}${extension}`;
    if (!/^[0-9]+(?:\.[0-9]+)+$/u.test(entry?.version) || !/^[a-f0-9]{64}$/u.test(entry?.sha256)
        || !filename?.endsWith(suffix) || filename.slice(0, -suffix.length).toLowerCase().replace(/_/gu, '-') !== name) {
      throw new Error(`Frappe Python 归档锁无效：${name}`);
    }
  };
  checkArchive('setuptools', lock.pythonWheelBuilder, '-py3-none-any.whl');
  if (!lock.pythonWheelSources || !Object.keys(lock.pythonWheelSources).length) {
    throw new Error('Frappe 缺少须从源码构建的 Python 依赖锁');
  }
  for (const [name, entry] of Object.entries(lock.pythonWheelSources)) checkArchive(name, entry, '.tar.gz');
  return lock;
}

export async function framework(bench, stage, paths, lock, run, suppliedCache, apps = ['frappe'], download = false) {
  const directory = name => join(bench, 'apps', name);
  const checkouts = await Promise.allSettled(apps.map(name => checkout(directory(name), lock.apps[name], run)));
  for (const result of checkouts) if (result.status === 'rejected') throw result.reason;
  const sites = join(bench, 'sites'), assets = join(sites, 'assets');
  await mkdir(assets, {recursive: true});
  await writeFile(join(sites, 'apps.txt'), apps.join('\n') + '\n');
  await writeFile(join(sites, 'common_site_config.json'), '{"webserver_port":8000}\n');
  const cache = download ? suppliedCache : join(stage, 'yarn');
  const stored = basename(suppliedCache) === 'v6' ? suppliedCache : join(suppliedCache, 'v6');
  if (!download && existsSync(stored)) {
    await mkdir(cache, {recursive: true});
    if (process.platform === 'darwin') await run('/bin/cp', ['-cR', stored, join(cache, 'v6')], stage);
    else await cp(stored, join(cache, 'v6'), {recursive: true});
  }
  if (await run(paths.node, ['--version'], stage) !== `v${product.tools.node}`
      || await run(paths.node, [paths.yarn, '--version'], stage) !== lock.yarn) {
    throw new Error('已有 Node 或 Yarn 版本与 Frappe 构建声明不一致');
  }
  const install = [paths.yarn, 'install', download ? '--prefer-offline' : '--offline', '--frozen-lockfile', '--ignore-scripts',
    '--non-interactive', '--cache-folder', cache];
  for (const name of apps) {
    const app = directory(name);
    await run(paths.node, install, app);
    if (name === 'erpnext') await run(paths.node, install, join(app, 'banking'));
    await symlink(join(app, 'node_modules'), join(app, name, 'public', 'node_modules'),
      process.platform === 'win32' ? 'junction' : 'dir');
  }
  await run(paths.node, ['esbuild', '--apps', apps.join(','), '--production'], directory('frappe'),
    {FRAPPE_BENCH_ROOT: bench, FRAPPE_DOCKER_BUILD: '1'});
  for (const name of apps.slice(1)) {
    await run(paths.node, [paths.yarn, 'run', 'build'], directory(name));
  }
  for (const name of apps) {
    const app = directory(name);
    await cp(join(app, name, 'public'), join(assets, name),
      {recursive: true, dereference: true, force: false, filter: excludeBuildFiles});
    if (await run('git', ['status','--porcelain','--untracked-files=no'], app)) {
      throw new Error(`构建修改了 ${name} 的固定源码`);
    }
  }
  await buildScanner(bench);
}

// 使用 Frappe 已锁定的 esbuild，将扫码适配随 Desk 资产交付。
export async function buildScanner(bench, esbuild = createRequire(join(bench, 'apps/frappe/package.json'))('esbuild')) {
  const protocol = join(root, 'crates/protocol/web');
  const wasm = await readFile(join(protocol, 'zxing.wasm'));
  const module = await readFile(join(protocol, 'zxing.mjs'));
  const build = await esbuild.build({
    entryPoints: [join(import.meta.dirname, 'scanner.js')],
    bundle: true, format: 'iife', platform: 'browser', write: false, minify: true,
    define: { 'import.meta.url': 'document.baseURI' },
  });
  const script = build.outputFiles[0].contents;
  const version = createHash('sha256').update(script).update(module).update(wasm).digest('hex');
  const assets = join(bench, 'sites/assets');
  const path = `frappe/onapp/${version}`;
  const output = join(assets, path);
  await mkdir(output, { recursive: true });
  await Promise.all([writeFile(join(output, 'scanner.js'), script),
    writeFile(join(output, 'zxing.mjs'), module), writeFile(join(output, 'zxing.wasm'), wasm)]);
  const index = join(assets, 'assets.json');
  const entries = JSON.parse(await readFile(index, 'utf8'));
  entries['onapp-scanner.bundle.js'] = `/assets/${path}/scanner.js`;
  await writeFile(index, JSON.stringify(entries) + '\n');
}

export function verifyRevision(name, expected, actual) {
  if (actual.trim() !== expected) throw new Error(`${name} 的实际提交与源码锁不一致`);
}

export async function checkout(dir, source, run) {
  await mkdir(dir, { recursive: true });
  await run('git', ['init', '-q'], dir);
  await run('git', ['fetch', '--no-tags', '--no-recurse-submodules', '--depth=1', source.repository, source.commit], dir);
  verifyRevision(basename(dir), source.commit, await run('git', ['rev-parse', 'FETCH_HEAD'], dir));
  await run('git', ['checkout', '-q', '--detach', source.commit], dir);
}


export function workDirectory(path, platform, module) {
  if (!isAbsolute(path ?? '')) throw new Error('CITIZENCHAIN_WORK_DIR 必须是绝对路径');
  const work = resolve(path);
  const build = join(root, 'target', 'build');
  if (!Object.hasOwn(product.platforms, platform) || platform === 'wasm') {
    throw new Error('Frappe 构建平台无效');
  }
  const directories = [join(build, platform), ...(platform === 'macos' ? [join(build, 'local-darwin')] : [])];
  if (['tuyufood', 'tuyuhotel', 'tuyuticket', 'tuyutour', 'tuyufactory'].includes(module)) {
    directories.push(join(build, platform, module));
  }
  if (!directories.includes(work)) {
    throw new Error('Frappe 构建只使用公民链默认的平台构建目录');
  }
  return work;
}

export function toolPaths(env, local) {
  const tataku = resolve(env.CITIZENCHAIN_TATAKU ?? join(homedir(), 'tataku'));
  const windows = process.platform === 'win32';
  const binary = (rel, name) => join(tataku, rel, name + (windows ? '.exe' : ''));
  return {
    node: local ? binary('bin', 'node') : env.NODE,
    python: binary('bin', windows ? 'python' : 'python3'),
    yarn: join(tataku, 'yarn', 'lib', 'cli.js'),
    yarnBin: join(tataku, 'yarn', 'bin'),
    bin: join(tataku, 'bin'),
    cache: join(tataku, 'sources', 'tuyufood'),
  };
}


export const excludeBuildFiles = path => !['.git', 'node_modules', '__pycache__', '.cache'].includes(basename(path));

const pip = ['-m', 'pip', '--isolated', '--disable-pip-version-check', '--no-cache-dir'];
const hashedArchive = ({ url, sha256 }) => `${url}#sha256=${sha256}`;

export async function installPythonWheels({ python, stdlib, stage, lock, wheels, packages, requirements, run, download }) {
  const install = [...pip, 'install', '--no-index', '--find-links', wheels,
    '--only-binary=:all:', '--no-compile', '--target', packages, ...requirements];
  try {
    await run(python, install, stage);
    return;
  } catch (error) {
    if (!download || !/No matching distribution found|Could not find a version that satisfies/u.test(error.message)) throw error;
  }

  // 只将已锁定的源码包构建成通用 wheel，其余依赖仍只从 PyPI 下载 wheel。
  await mkdir(wheels, { recursive: true });
  const stored = new Set(await readdir(wheels));
  const missing = Object.entries(lock.pythonWheelSources).filter(([name, { version }]) => {
    const stem = `${name.replace(/-/gu, '_')}-${version}`;
    return !stored.has(stem + '-py3-none-any.whl') && !stored.has(stem + '-py2.py3-none-any.whl');
  });
  if (missing.length) {
    const builder = join(stage, 'wheel-builder');
    await run(python, ['-m', 'venv', builder], stage);
    const interpreter = process.platform === 'win32' ? join(builder, 'Scripts', 'python.exe') : join(builder, 'bin', 'python');
    const backend = lock.pythonWheelBuilder;
    const bundled = join(stdlib, 'test', 'wheeldata', basename(new URL(backend.url).pathname));
    const url = existsSync(bundled) && createHash('sha256').update(await readFile(bundled)).digest('hex') === backend.sha256
      ? pathToFileURL(bundled).href : backend.url;
    await run(interpreter, [...pip, 'install', '--no-index', '--no-deps', '--require-hashes', hashedArchive({ ...backend, url })], stage);
    await run(interpreter, [...pip, 'wheel', '--no-index', '--no-deps', '--no-build-isolation', '--require-hashes',
      '--wheel-dir', wheels, ...missing.map(([, source]) => hashedArchive(source))], stage);
  }
  await run(python, [...pip, 'download', '--index-url', 'https://pypi.org/simple/', '--find-links', wheels,
    '--only-binary=:all:', '--dest', wheels, ...requirements], stage, { PIP_NO_INDEX: '0' });
  await run(python, install, stage);
}

export async function adaptSiteBootstrap(runtime) {
  const frappe = join(runtime, 'bench', 'apps', 'frappe', 'frappe');
  // 只修改交付副本。默认站点配置写入前，沿用 Frappe 已有的建站期内存缓存。
  const cache = join(frappe, 'utils', 'tuyu_postgres_backend.py');
  const restore = join(frappe, 'database', 'db_manager.py');
  const changes = [
    [cache, '\t\ttry:\n\t\t\tconnection = _connect()\n\t\t\t_ensure_tables(connection)',
      '\t\tif not frappe.conf.get("db_name") or not frappe.conf.get("db_user"):\n\t\t\treturn None\n\t\ttry:\n\t\t\tconnection = _connect()\n\t\t\t_ensure_tables(connection)'],
    // Frappe 用 shell 导入框架 SQL，给文件参数加引用以保留安装路径中的空格。
    [restore, 'command.extend(["cat", source, "|"])', 'command.extend(["cat", shlex.quote(source), "|"])'],
  ];
  const patched = changes.map(([path, original, replacement]) => {
    const source = readFileSync(path, 'utf8');
    if (source.split(original).length !== 2) throw new Error(`Frappe 建站适配与锁定源码不符：${basename(path)}`);
    return [path, source.replace(original, replacement)];
  });
  for (const [path, source] of patched) await writeFile(path, source);
}

export async function pythonRuntime(runtime, bench, stage, paths, lock, wheels, run, selected, supplements = [], download = false) {
  if (await run(paths.python, ['-c', 'import platform; print(platform.python_version())'], stage) !== lock.python) {
    throw new Error(`tataku 中的 Python 必须是 ${lock.python}`);
  }
  const profile = JSON.parse(await run(paths.python, ['-I', '-c', [
    'import json, sys, sysconfig',
    'print(json.dumps((sys.base_prefix, sys.executable, sysconfig.get_path("stdlib"))))',
  ].join('; ')], stage));
  const [prefix, executable, stdlib] = profile;
  const python = join(runtime, 'python');
  const win = process.platform === 'win32';
  const bin = join(python, 'bin');
  const target = join(bin, win ? 'python3.exe' : 'python3');
  const lib = win ? join(python, 'Lib') : join(python, 'lib', basename(stdlib));
  const packages = join(lib, 'site-packages');
  await mkdir(bin, { recursive: true });
  if (process.platform !== 'darwin') await cp(realpathSync(executable), target);
  await cp(stdlib, lib, {
    recursive: true,
    filter: path => !['site-packages', '__pycache__', 'test', 'tkinter', 'idlelib'].includes(basename(path))
      && !basename(path).startsWith('config-'),
  });
  if (process.platform === 'darwin') {
    // 按 macOS 版本化框架布局装配原版 Python，最终打包再重定位和签名。
    const bundle = join(python, 'Frameworks', 'Python.framework');
    const framework = join(bundle, 'Versions', '3.14');
    await mkdir(join(framework, 'Resources'), { recursive: true });
    await cp(join(prefix, 'Python'), join(framework, 'Python'));
    await cp(join(prefix, 'Resources', 'Info.plist'), join(framework, 'Resources', 'Info.plist'));
    await symlink('3.14', join(bundle, 'Versions', 'Current'), 'dir');
    await symlink('Versions/Current/Python', join(bundle, 'Python'));
    await symlink('Versions/Current/Resources', join(bundle, 'Resources'), 'dir');
    await cp(join(prefix, 'Resources', 'Python.app', 'Contents', 'MacOS', 'Python'), join(bin, 'python3.native'));
    await writeFile(target, [
      '#!/bin/sh',
      'home=$(CDPATH= cd -- "${0%/*}/.." && pwd) || exit 1',
      'export PYTHONHOME="$home"',
      'export DYLD_FRAMEWORK_PATH="$home/Frameworks"',
      'exec "$home/bin/python3.native" "$@"',
      '',
    ].join('\n'), { mode: 0o755 });
  } else if (win) {
    await cp(join(prefix, 'python314.dll'), join(bin, 'python314.dll'));
    await cp(join(prefix, 'DLLs'), join(python, 'DLLs'), { recursive: true });
  } else {
    const shared = join(prefix, 'lib', 'libpython3.14.so.1.0');
    if (existsSync(shared)) await cp(realpathSync(shared), join(python, 'lib', basename(shared)));
  }

  const requirements = JSON.parse(await run(paths.python, ['-I', '-c', [
    'import json,pathlib,sys,tomllib',
    'print(json.dumps([item for app in sys.argv[2:] for item in tomllib.loads((pathlib.Path(sys.argv[1])/app/"pyproject.toml").read_text())["project"].get("dependencies", [])]))',
  ].join('; '), join(bench, 'apps'), ...selected], stage));
  const regular = [...supplements];
  for (const item of new Set(requirements)) {
    if (item.startsWith('mysqlclient==')) continue; // 本模块只运行 PostgreSQL 站点。
    if (!item.includes(' @ ')) {
      regular.push(item);
      continue;
    }
    const [name, ref] = item.split(' @ ');
    const packageName = name.toLowerCase();
    const source = lock.pythonSources[packageName];
    if (!source || ref !== `git+${source.repository.replace(/\.git$/u, '')}@${source.commit}`) {
      throw new Error(`Python 直接依赖与源码锁不一致：${name}`);
    }
    const location = join(stage, packageName);
    await checkout(location, source, run);
    await mkdir(packages, { recursive: true });
    await cp(join(location, packageName), join(packages, packageName), { recursive: true, filter: excludeBuildFiles });
  }
  await installPythonWheels({ python: paths.python, stdlib, stage, lock, wheels, packages, requirements: regular, run, download });
  const runtimeEnv = {
    PYTHONHOME: python,
    PYTHONPATH: [packages, ...selected.map(app => join(bench, 'apps', app))].join(delimiter),
    TUYU_POSTGRES_ONLY: '1',
    ...(process.platform === 'linux' ? { LD_LIBRARY_PATH: join(python, 'lib') } : {}),
  };
  const probe = join(stage, 'probe', 'sites');
  await mkdir(probe, {recursive: true});
  await mkdir(join(dirname(probe), 'logs'), {recursive: true});
  await mkdir(join(stage, 'logs'), {recursive: true});
  await run(target, ['-B', '-S', '-c', 'import ' + [...selected, 'frappe.app', 'psycopg2', 'gunicorn', 'pypika'].join(', ')], probe, runtimeEnv);
  await run(target, ['-B', '-S', '-m', 'gunicorn', '--version'], stage, runtimeEnv);
}

export function runner(env, git) {
  return async (command, args, cwd, extra = {}) => {
    try {
      return (await exec(command === "git" ? git : command, args, {
        cwd, env: { ...env, ...extra }, maxBuffer: 16 * 1024 * 1024,
      })).stdout.trim();
    } catch (error) {
      throw new Error(`${basename(command)} 构建步骤失败：${error.stderr?.trim() || error.message}`, { cause: error });
    }
  };
}

