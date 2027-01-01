// 装配原锁 Odoo 运行件和公民链提供的简中导入文件。
import { execFileSync } from 'node:child_process';
import { cpSync, existsSync, mkdirSync, mkdtempSync, readFileSync, readdirSync, realpathSync, rmSync, symlinkSync, writeFileSync } from 'node:fs';
import { basename, dirname, isAbsolute, join, resolve, sep } from 'node:path';
import { fileURLToPath } from 'node:url';
import { renderOdooPo } from '../../crates/language/src/prepare.mjs';

const root = realpathSync(fileURLToPath(new URL('../../', import.meta.url)));
export const odooLock = readFileSync(new URL('sources.lock.json', import.meta.url));

export function odooPython(resources, platform) {
  return platform === 'windows' ? join(resources, 'python/python.exe') : join(resources, 'python/bin/python3');
}

export function prepareOdoo(input, work, platform, env) {
  const lock = JSON.parse(odooLock);
  const pins = lock.python[platform];
  if (!pins) throw new Error('Odoo 缺少该平台的锁定 Python 依赖：' + platform);
  const stage = mkdtempSync(join(work, 'odoo-'));
  process.once('exit', () => rmSync(stage, {recursive: true, force: true}));
  const runtime = join(stage, 'odoo');
  const driver = `psycopg2-${pins.psycopg2}.tar.gz`;
  const local = platform === 'macos' && ['odoo', 'hotel', 'wheels', 'python.tar.xz', driver]
    .every(name => existsSync(join(input, name)));
  if (!local && ['odoo', 'hotel', 'python', 'wheels'].every(name => existsSync(join(input, name)))) {
    return prepareOdooRuntime(runtime, input, platform);
  }
  if (!local && env.CITIZENCHAIN_ODOO_DOWNLOAD !== '1') {
    throw new Error('缺少原锁 Odoo 输入目录中的源码、CPython 或 wheel：' + input);
  }

  const sources = join(stage, 'input');
  mkdirSync(sources);
  const childEnv = { ...env, HOME: stage, GIT_TERMINAL_PROMPT: '0', PYTHONHOME: '', PYTHONPATH: '' };
  const run = (tool, args, cwd = stage, extra = {}) =>
    execFileSync(tool, args, { cwd, env: { ...childEnv, ...extra }, stdio: 'inherit' });
  for (const name of ['odoo', 'hotel']) {
    const path = join(sources, name);
    if (local) {
      symlinkSync(realpathSync(join(input, name)), path);
      continue;
    }
    run('/usr/bin/git', ['init', '-q', path]);
    run('/usr/bin/git', ['-C', path, 'remote', 'add', 'origin', lock[name].repository]);
    run('/usr/bin/git', ['-C', path, '-c', 'protocol.allow=never', '-c', 'protocol.https.allow=always',
      'fetch', '--no-tags', '--depth=1', 'origin', lock[name].commit]);
  }

  const archive = join(local ? input : stage, 'python.tar.xz');
  const source = join(stage, 'source');
  mkdirSync(source);
  if (!local) run('curl', ['--fail', '--silent', '--show-error', '--location', '--proto', '=https',
    '--proto-redir', '=https', '--retry', '2', '--output', archive, lock.python.source]);
  run('tar', ['-xf', archive, '--strip-components=1', '-C', source]);

  // 只把静态库交给链接器，产物不会记录构建机上的动态库路径。
  const postgres = env.CITIZENCHAIN_PG_DIST ?? join(env.CITIZENCHAIN_TATAKU, 'libraries/postgresql-19.0');
  const openssl = env.OPENSSL_DIR ?? join(env.CITIZENCHAIN_TATAKU, 'libraries/openssl');
  const prefix = name => execFileSync('pkg-config', ['--variable=prefix', name], {env: childEnv, encoding: 'utf8'}).trim();
  const mpdec = prefix('libmpdec');
  const lzma = prefix('liblzma');
  const native = join(stage, 'native');
  const libraries = join(native, 'lib');
  mkdirSync(libraries, {recursive: true});
  symlinkSync(realpathSync(join(openssl, 'include')), join(native, 'include'));
  const crypto = ['libssl.a', 'libcrypto.a'].map(name => realpathSync(join(openssl, 'lib', name)));
  for (const library of crypto) symlinkSync(library, join(libraries, basename(library)));
  // 驱动通过 -lpq 取得完整静态客户端，包括 libpq 所需的 OpenSSL 符号。
  run('/usr/bin/libtool', ['-static', '-o', join(libraries, 'libpq.a'),
    ...['libpq.a', 'libpgcommon_shlib.a', 'libpgport_shlib.a'].map(name => realpathSync(join(postgres, 'lib', name))),
    ...crypto]);
  const linker = '-Wl,-search_paths_first -L' + JSON.stringify(libraries);
  const pythonEnv = {
    LDFLAGS: linker,
    LIBMPDEC_CFLAGS: '-I' + join(mpdec, 'include'), LIBMPDEC_LIBS: realpathSync(join(mpdec, 'lib/libmpdec.a')),
    LIBLZMA_CFLAGS: '-I' + join(lzma, 'include'), LIBLZMA_LIBS: realpathSync(join(lzma, 'lib/liblzma.a')),
  };
  run('./configure', ['--prefix=' + join(sources, 'python'), '--with-ensurepip=install',
    '--with-openssl=' + native, '--with-openssl-rpath=no', '--with-system-libmpdec'], source, pythonEnv);
  run('make', ['-j4'], source, pythonEnv);
  run('make', ['install'], source, pythonEnv);

  const wheels = join(sources, 'wheels');
  let wheelArgs;
  if (local) {
    // 复用其余原锁 wheel，仅编译 PostgreSQL 驱动。
    const cachedWheels = join(input, 'wheels');
    cpSync(cachedWheels, wheels, {recursive: true, filter: path => !basename(path).startsWith('psycopg2-')});
    wheelArgs = ['--no-index', '--find-links', cachedWheels,
      '--find-links', join(source, 'Lib/test/wheeldata'), join(input, driver)];
  } else {
    const requirements = join(stage, 'requirements.txt');
    writeFileSync(requirements, Object.entries(pins).map(([name, version]) => name + '==' + version).join('\n') + '\n');
    wheelArgs = ['--index-url', 'https://pypi.org/simple', '-r', requirements];
  }
  run(odooPython(sources, platform), ['-I', '-m', 'pip', '--isolated', '--no-cache-dir', '--disable-pip-version-check',
    'wheel', '--no-deps', '--no-binary=psycopg2', '-w', wheels, ...wheelArgs], stage, {
    PATH: join(postgres, 'bin') + ':' + env.PATH,
    LDFLAGS: linker,
  });
  return prepareOdooRuntime(runtime, sources, platform);
}

// 静态链接的扩展只应引用 macOS 系统库。输入不合格时在装配阶段报出实际路径。
function checkMacLibraries(directory, extensions) {
  for (const name of readdirSync(directory)) {
    if (!extensions.some(extension => name.startsWith(extension + '.')) || !name.endsWith('.so')) continue;
    const binary = join(directory, name);
    const libraries = execFileSync('/usr/bin/otool', ['-L', binary], {encoding: 'utf8'});
    for (const [, library] of libraries.matchAll(/^\s+(.+?) \(compatibility version /gmu)) {
      if (!library.startsWith('/usr/lib/') && !library.startsWith('/System/Library/')) {
        throw new Error('Odoo 原生扩展引用包外库：' + binary + ' → ' + library);
      }
    }
  }
}

export function prepareOdooRuntime(output, inputs, platform) {
  const lock = JSON.parse(odooLock);
  const packages = lock.python[platform];
  if (!packages || typeof packages !== 'object') {
    throw new Error('Odoo 缺少该平台的锁定 Python 依赖：' + platform);
  }
  const requested = resolve(output);
  const parent = realpathSync(dirname(requested));
  const destination = join(parent, basename(requested));
  if (!isAbsolute(output) || destination === root
      || (destination.startsWith(root + sep) && !destination.startsWith(join(root, 'target') + sep))) {
    throw new Error('Odoo 运行件只能写入构建或隔离验收现场');
  }
  const input = realpathSync(inputs);
  if (destination === input || destination.startsWith(input + sep) || input.startsWith(destination + sep)) {
    throw new Error('Odoo 输入和输出必须各自独立');
  }
  const env = { ...process.env, PYTHONHOME: '', PYTHONPATH: '', PIP_CONFIG_FILE: process.platform === 'win32' ? 'NUL' : '/dev/null' };
  const run = (command, args) => execFileSync(command, args, { encoding: 'utf8', env, stdio: ['ignore', 'pipe', 'pipe'] });
  mkdirSync(destination);
  const stage = mkdtempSync(join(destination, 'prepare-'));
  try {
    for (const name of ['odoo', 'hotel']) {
      const source = join(input, name);
      const revision = lock[name].commit;
      if (run('git', ['-C', source, 'remote', 'get-url', 'origin']).trim() !== lock[name].repository
          || run('git', ['-C', source, 'rev-parse', '--verify', revision + '^{commit}']).trim() !== revision) {
        throw new Error('Odoo 源码来源或提交与原锁不符：' + name);
      }
      const archive = join(stage, name + '.tar');
      const target = join(destination, name);
      mkdirSync(target);
      run('git', ['-C', source, 'archive', '--format=tar', '--output=' + archive, revision]);
      run('tar', ['-xf', archive, '-C', target]);
    }

    const pythonSource = join(input, 'python');
    cpSync(pythonSource, join(destination, 'python'), { recursive: true, verbatimSymlinks: true, force: false, errorOnExist: true });
    const python = odooPython(destination, platform);
    if (!realpathSync(python).startsWith(join(destination, 'python') + sep)) {
      throw new Error('Odoo Python 必须随包提供');
    }
    if (platform === 'macos') {
      const version = lock.python.version.split('.').slice(0, 2).join('.');
      checkMacLibraries(join(destination, `python/lib/python${version}/lib-dynload`),
        ['_ssl', '_hashlib', '_decimal', '_lzma']);
    }
    if (run(python, ['-I', '-c', 'import platform, ssl; print(platform.python_version())']).trim() !== lock.python.version) {
      throw new Error('Odoo Python 版本与原锁不符，要求 ' + lock.python.version);
    }
    const site = join(destination, 'python/site-packages');
    run(python, ['-I', '-m', 'pip', '--disable-pip-version-check', '--isolated', '--no-cache-dir',
      'install', '--no-index', '--no-deps', '--only-binary=:all:', '--find-links', join(input, 'wheels'),
      '--target', site, ...Object.entries(packages).map(([name, version]) => name + '==' + version)]);
    if (platform === 'macos') checkMacLibraries(join(site, 'psycopg2'), ['_psycopg']);
    const imports = platform === 'macos' ? ', _hashlib, _decimal, _lzma' : '';
    run(python, ['-I', '-B', '-c',
      'import sys; sys.path[:0] = sys.argv[1:]; import odoo, psycopg2, werkzeug' + imports,
      site, join(destination, 'odoo')]);

    cpSync(new URL('serve.py', import.meta.url), join(destination, 'serve.py'));
    const locale = join(destination, 'locale');
    mkdirSync(locale);
    writeFileSync(join(locale, 'hotel.zh_CN.po'), renderOdooPo({module: 'hotel'}));
    return destination;
  } finally {
    rmSync(stage, { recursive: true, force: true });
  }
}
