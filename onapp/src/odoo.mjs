// 装配原锁 Odoo 运行件和公民链提供的简中导入文件。
import { execFileSync } from 'node:child_process';
import { cpSync, mkdirSync, mkdtempSync, readFileSync, realpathSync, rmSync, writeFileSync } from 'node:fs';
import { basename, dirname, isAbsolute, join, resolve, sep } from 'node:path';
import { fileURLToPath } from 'node:url';
import { renderOdooPo } from '../../crates/language/src/prepare.mjs';

const root = realpathSync(fileURLToPath(new URL('../../', import.meta.url)));
export const odooLock = readFileSync(new URL('sources.lock.json', import.meta.url));

export function odooPython(resources, platform) {
  return platform === 'windows' ? join(resources, 'python/python.exe') : join(resources, 'python/bin/python3');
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
