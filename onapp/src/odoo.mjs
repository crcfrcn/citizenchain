// 装配原锁 Odoo 运行件和公民链提供的简中导入文件。
import { execFileSync } from 'node:child_process';
import { cpSync, existsSync, mkdirSync, mkdtempSync, readFileSync, realpathSync, rmSync, writeFileSync } from 'node:fs';
import { basename, dirname, isAbsolute, join, resolve, sep } from 'node:path';
import { fileURLToPath } from 'node:url';
import { renderOdooPo } from '../../crates/language/src/prepare.mjs';

const root = realpathSync(fileURLToPath(new URL('../../', import.meta.url)));
export const odooLock = readFileSync(new URL('sources.lock.json', import.meta.url));

export function odooPython(resources, platform) {
  return platform === 'windows' ? join(resources, 'python/python.exe') : join(resources, 'python/bin/python3');
}

export function prepareOdooInput(input, work, platform, env) {
  const lock = JSON.parse(odooLock);
  const pins = lock.python[platform];
  if (!pins) throw new Error('Odoo 缺少该平台的锁定 Python 依赖：' + platform);
  if (['odoo', 'hotel', 'python', 'wheels'].every(name => existsSync(join(input, name)))) return realpathSync(input);
  if (env.CITIZENCHAIN_ODOO_DOWNLOAD !== '1') {
    throw new Error('缺少原锁 Odoo 输入目录中的源码、CPython 或 wheel：' + input);
  }
  const stage = mkdtempSync(join(work, 'odoo-input-'));
  process.once('exit', () => rmSync(stage, {recursive: true, force: true}));
  const childEnv = { ...env, HOME: stage, GIT_TERMINAL_PROMPT: '0', PYTHONHOME: '', PYTHONPATH: '' };
  const run = (tool, args, cwd = stage) => execFileSync(tool, args, { cwd, env: childEnv, stdio: 'inherit' });
  const git = '/usr/bin/git';
  for (const name of ['odoo', 'hotel']) {
    const path = join(stage, name);
    run(git, ['init', '-q', path]);
    run(git, ['-C', path, 'remote', 'add', 'origin', lock[name].repository]);
    run(git, ['-C', path, '-c', 'protocol.allow=never', '-c', 'protocol.https.allow=always',
      'fetch', '--no-tags', '--depth=1', 'origin', lock[name].commit]);
  }
  const archive = join(stage, 'python.tar.xz');
  run('curl', ['--fail', '--silent', '--show-error', '--location', '--proto', '=https',
    '--proto-redir', '=https', '--retry', '2', '--output', archive, lock.python.source]);
  const source = join(stage, 'source');
  mkdirSync(source);
  run('tar', ['-xf', archive, '--strip-components=1', '-C', source]);
  const configure = ['--prefix=' + join(stage, 'python'), '--with-ensurepip=install'];
  if (env.OPENSSL_DIR && existsSync(env.OPENSSL_DIR)) configure.push('--with-openssl=' + env.OPENSSL_DIR);
  run('./configure', configure, source);
  run('make', ['-j4'], source);
  run('make', ['install'], source);
  const requirements = join(stage, 'requirements.txt');
  writeFileSync(requirements, Object.entries(pins).map(([name, version]) => name + '==' + version).join('\n') + '\n');
  run(odooPython(stage, platform), ['-I', '-m', 'pip', '--isolated', '--no-cache-dir', '--disable-pip-version-check',
    'wheel', '--index-url', 'https://pypi.org/simple', '--no-deps', '-r', requirements, '-w', join(stage, 'wheels')]);
  rmSync(source, { recursive: true });
  rmSync(archive);
  rmSync(requirements);
  return stage;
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
    if (run(python, ['-I', '-c', 'import platform, ssl; print(platform.python_version())']).trim() !== lock.python.version) {
      throw new Error('Odoo Python 版本与原锁不符，要求 ' + lock.python.version);
    }
    const site = join(destination, 'python/site-packages');
    run(python, ['-I', '-m', 'pip', '--disable-pip-version-check', '--isolated', '--no-cache-dir',
      'install', '--no-index', '--no-deps', '--only-binary=:all:', '--find-links', join(input, 'wheels'),
      '--target', site, ...Object.entries(packages).map(([name, version]) => name + '==' + version)]);
    run(python, ['-I', '-B', '-c',
      'import sys; sys.path[:0] = sys.argv[1:]; import odoo, psycopg2, werkzeug',
      site, join(destination, 'odoo')]);

    cpSync(new URL('serve.py', import.meta.url), join(destination, 'serve.py'));
    const locale = join(destination, 'locale');
    mkdirSync(locale);
    prepareOdooTranslations(locale, ['hotel']);
  } finally {
    rmSync(stage, { recursive: true, force: true });
  }
}

export function prepareOdooTranslations(output, modules, addons) {
  if (!isAbsolute(output) || !modules.length || new Set(modules).size !== modules.length) {
    throw new Error('Odoo 翻译需要一个独立输出目录和唯一的模块清单');
  }
  const destination = realpathSync(output);
  if (destination === root || (destination.startsWith(root + sep)
      && !destination.startsWith(join(root, 'target') + sep))) {
    throw new Error('Odoo 翻译禁止写入公民链源码');
  }

  const origin = addons && realpathSync(addons);
  if (origin && (destination === origin || destination.startsWith(origin + sep)
      || origin.startsWith(destination + sep))) {
    throw new Error('Odoo 翻译禁止写入原版所在目录');
  }

  const files = modules.map(module => {
    const contents = renderOdooPo({ module });
    const path = origin
      ? join(destination, module, 'i18n_extra', 'zh_CN.po')
      : join(destination, `${module}.zh_CN.po`);
    return { path, contents, module };
  });
  for (const { path, contents, module } of files) {
    if (origin) {
      const target = join(destination, module);
      mkdirSync(target);
      cpSync(join(origin, module), target, { recursive: true, errorOnExist: true });
      mkdirSync(join(target, 'i18n_extra'), { recursive: true });
    }
    writeFileSync(path, contents, { flag: 'wx' });
  }
  return files.map(({ path }) => path);
}

if (import.meta.main) {
  const args = process.argv.slice(2);
  const addons = args[0] === '--addons' ? args.splice(0, 2)[1] : undefined;
  const [output, ...modules] = args;
  for (const path of prepareOdooTranslations(resolve(output ?? '.'), modules, addons)) console.log(path);
}
