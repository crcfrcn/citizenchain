import {ok} from 'node:assert/strict'; import {execFileSync, spawnSync} from 'node:child_process';
import {chmodSync, closeSync, cpSync, existsSync, lstatSync, mkdirSync, mkdtempSync, openSync, readFileSync, readSync, readdirSync, realpathSync, renameSync, rmSync, symlinkSync, writeFileSync} from 'node:fs';
import {homedir} from 'node:os';
import {createHash} from 'node:crypto';
import {pathToFileURL} from 'node:url'; import {basename, delimiter, dirname, join, relative, resolve, sep} from 'node:path';
import {product,applicationIdentifier,bundleName,moduleIds,moduleRelease,moduleVersionParts,moduleVersionGitHub,moduleVersionStore,bundledModuleVersions} from './config.mjs';

const applicationModules = ['personal', 'private', 'offbank', 'tuyufood', 'tuyuhotel', 'tuyuticket', 'tuyutour', 'tuyufactory'];

function tourStorePath(tools, env) {
  return env.CITIZENCHAIN_TOUR_STORE ??= join(tools, 'sources/tuyutour/pnpm');
}

// Linux ARM 和 macOS Runner 在线准备前置工具；缓存只是同版本工具的复用位置。
export function prepareRunnerTools(root, work, tools, env, needed) {
  mkdirSync(work, {recursive: true});
  ok(realpathSync(work) === work, '在线资源准备目录不能经过符号链接');
  const stage = mkdtempSync(join(work, 'tuyu-tools-'));
  const bin = join(tools, 'bin');
  const shared = JSON.parse(readFileSync(join(root, 'onapp/src/frappe/sources.lock.json')));
  const ticket = JSON.parse(readFileSync(join(root, 'onapp/tuyuticket/sources.lock.json')));
  const tour = JSON.parse(readFileSync(join(root, 'onapp/tuyutour/sources.lock.json')));
  const run = (command, args, cwd = stage) => execFileSync(command, args, {cwd, env, stdio: 'inherit'});
  const versionIs = (command, args, version) => {
    if (!existsSync(command)) return false;
    try { return execFileSync(command, args, {env, encoding: 'utf8', stdio: ['ignore', 'pipe', 'pipe']}).trim() === version; }
    catch { return false; }
  };
  const fetch = (url, destination, sha256) => {
    run('curl', ['--fail', '--silent', '--show-error', '--location', '--retry', '3', '--proto', '=https', '--proto-redir', '=https', url, '-o', destination]);
    if (sha256) ok(createHash('sha256').update(readFileSync(destination)).digest('hex') === sha256,
      `下载资源摘要与产品锁不符：${url}`);
  };
  const unpack = (url, label, sha256) => {
    const archive = join(stage, `${label}.tar`), source = join(stage, label);
    mkdirSync(source);
    fetch(url, archive, sha256);
    run('tar', ['-xf', archive, '--strip-components=1', '-C', source]);
    return source;
  };
  const npmTool = (name, version, executable) => {
    const directory = join(tools, name);
    if (!versionIs(env.NODE, [join(directory, executable), '--version'], version)) {
      const source = unpack(`https://registry.npmjs.org/${name}/-/${name}-${version}.tgz`, name);
      ok(versionIs(env.NODE, [join(source, executable), '--version'], version), `${name} 版本与产品锁不符`);
      rmSync(directory, {recursive: true, force: true});
      renameSync(source, directory);
    }
  };
  const install = (url, label, prefix, sha256, options) => {
    ok(/^[0-9a-f]{64}$/u.test(sha256), `${label} 缺少官方源码摘要`);
    const source = unpack(url, label, sha256);
    rmSync(prefix, {recursive: true, force: true});
    run('./configure', [`--prefix=${prefix}`, ...options], source);
    run('make', ['-j4'], source);
    if (label === 'python' && process.platform === 'darwin') {
      // CPython 还会安装 Launcher 等应用，所有安装目标都必须落在 Runner 暂存区。
      const dest = join(stage, 'python-install');
      mkdirSync(dest);
      run('make', ['install', 'DESTDIR=' + dest], source);
      renameSync(join(dest, prefix), prefix);
    } else {
      run('make', ['install'], source);
    }
  };
  try {
    mkdirSync(bin, {recursive: true});
    // GitHub Runner 的 Node/Git 路径每次重绑，不从缓存复用可执行入口。
    for (const [name, target] of [['node', env.NODE], ['git', '/usr/bin/git']]) {
      const link = join(bin, name);
      rmSync(link, {force: true});
      symlinkSync(realpathSync(target), link);
    }
    if (needed.frappe || needed.ticket) npmTool('yarn', shared.yarn, 'lib/cli.js');
    if (needed.frappe) {
      const prefix = join(tools, 'python');
      const mac = process.platform === 'darwin';
      const frameworks = join(prefix, 'Frameworks');
      const home = mac ? join(frameworks, 'Python.framework/Versions', shared.python.split('.').slice(0, 2).join('.')) : prefix;
      const python = join(home, 'bin/python3');
      const ready = () => versionIs(python, check, shared.python) && (!mac ||
        ['Python', 'Resources/Info.plist', 'Resources/Python.app/Contents/MacOS/Python'].every(path => existsSync(join(home, path))));
      const check = ['-c', 'import platform, ssl, zlib, ctypes; print(platform.python_version())'];
      if (!ready()) {
        install(`https://www.python.org/ftp/python/${shared.python}/Python-${shared.python}.tar.xz`, 'python', prefix,
          shared.pythonSourceSha256, ['--with-ensurepip=install', ...(mac ? [
            '--enable-framework=' + frameworks, '--with-openssl=' + env.OPENSSL_DIR,
          ] : [])]);
      }
      ok(ready(), 'Frappe Python 版本、标准库或框架布局与产品锁不符');
      const link = join(bin, 'python3');
      rmSync(link, {force: true});
      symlinkSync(python, link);
    }
    if (needed.ticket) {
      const prefix = env.CITIZENCHAIN_TICKET_PHP;
      const check = ['-n', '-r', `foreach (${JSON.stringify(ticket.phpExtensions)} as $ext) if (!extension_loaded($ext)) exit(1); echo PHP_VERSION;`];
      const php = join(prefix, 'bin/php');
      const cgi = join(prefix, 'bin/php-cgi');
      if (!versionIs(php, check, ticket.php) || !existsSync(cgi)) {
        install(`https://www.php.net/distributions/php-${ticket.php}.tar.xz`, 'php', prefix, ticket.phpSourceSha256, [
          ...(process.platform === 'darwin' ? ['--with-iconv=' + env.LIBICONV_PREFIX] : []),
          '--disable-phpdbg', '--enable-cgi', '--enable-bcmath', '--enable-intl', '--enable-mbstring',
          '--enable-pcntl', '--enable-sockets', '--enable-exif', '--enable-gd', '--with-jpeg', '--with-freetype', '--with-webp',
          '--with-curl', '--with-openssl', '--with-pdo-pgsql', '--with-zip', '--with-zlib',
          // PHP 的 gettext 配置会直接检查前缀下的 include/libintl.h。
          process.platform === 'darwin' ? '--with-gettext=' + env.GETTEXT_PREFIX : '--with-gettext',
          '--with-sodium',
        ]);
      }
      ok(versionIs(php, check, ticket.php) && existsSync(cgi), '票务 PHP 版本、扩展或 CGI 与产品锁不符');
      mkdirSync(env.CITIZENCHAIN_TICKET_YARN_CACHE, {recursive: true});
      if (!env.CITIZENCHAIN_TICKET_VENDOR) {
        const destination = env.CITIZENCHAIN_TICKET_COMPOSER;
        ok(/^[0-9a-f]{64}$/u.test(ticket.composerSha256), 'Composer 缺少官方归档摘要');
        if (!existsSync(destination) || createHash('sha256').update(readFileSync(destination)).digest('hex') !== ticket.composerSha256) {
          const composer = join(stage, 'composer.phar');
          fetch(`https://getcomposer.org/download/${ticket.composer}/composer.phar`, composer, ticket.composerSha256);
          mkdirSync(dirname(destination), {recursive: true});
          renameSync(composer, destination);
        }
      }
    }
    if (needed.tour) {
      npmTool('pnpm', tour.pnpm, 'bin/pnpm.cjs');
      mkdirSync(tourStorePath(tools, env), {recursive: true});
    }
  } finally {
    rmSync(stage, {recursive: true, force: true});
  }
}

export function requireDesktopApplications(platform, catalog) {
  const installed = new Set(catalog.map(module => module.id));
  const missing = applicationModules.filter(id => !installed.has(id));
  ok(missing.length === 0, `${platform} 整包缺少链上应用模块：${missing.join('、')}`);
}

export function prepareTicketPhp(resources, target, name) {
  const release = join(target, 'release');
  const bundle = join(release, 'bundle/macos', `${name}.app`, 'Contents/Resources');
  for (const directory of [resources, release, bundle]) {
    for (const executable of ['php', 'php-cgi']) {
      const file = join(directory, 'onapp-bin/modules/tuyuticket/runtime/php/bin', executable);
      const stat = lstatSync(file, {throwIfNoEntry: false});
      if (!stat && directory !== resources) continue;
      ok(stat?.isFile() && stat.nlink === 1 && realpathSync(file) === file, `票务 PHP 构建副本无效：${file}`);
      // Tauri 覆盖写入时沿用源模式，因此新副本和已存在的中转副本都需要所有者写权限。
      if ((stat.mode & 0o200) === 0) chmodSync(file, (stat.mode & 0o777) | 0o200);
    }
  }
}

// Tauri 在资源装配之后才生成主程序。签名前核对它的动态库，禁止运行时加载构建机上的 OpenSSL。
export function packageDarwinMain(artifact, root, run) {
  const contents = join(artifact, 'Contents');
  const executable = join(contents, 'MacOS', 'citizenchain');
  const packaged = join(contents, 'Resources', 'postgres', 'macos', 'lib');
  const libraries = () => [...run('/usr/bin/otool', ['-L', executable], root, 'pipe')
    .matchAll(/^\s+(.+?) \(compatibility version/gm)].map(match => match[1]);
  const changes = [];
  for (const lib of libraries()) {
    if (!lib.startsWith('/') || /^\/(?:System\/Library|usr\/lib)\//u.test(lib)) continue;
    const name = basename(lib);
    ok(['libssl.3.dylib', 'libcrypto.3.dylib'].includes(name), '主程序引用未知外部库 ' + lib);
    const target = join(packaged, name);
    ok(lstatSync(target).isFile() && realpathSync(target) === target, '主程序缺少随包库 ' + name);
    changes.push('-change', lib, '@loader_path/' + relative(dirname(executable), target));
  }
  if (changes.length) run('/usr/bin/install_name_tool', [...changes, executable]);
  for (const lib of libraries()) {
    if (/^\/(?:System\/Library|usr\/lib)\//u.test(lib)) continue;
    ok(lib.startsWith('@loader_path/'), '主程序动态库未定位到包内 ' + lib);
    const target = realpathSync(resolve(dirname(executable), lib.slice('@loader_path/'.length)));
    ok(target.startsWith(contents + sep) && lstatSync(target).isFile(), '主程序依赖越出应用包 ' + lib);
  }
}

export function relocateDarwinLibraries({resources, pgOut, root, run, copy, initialFiles, appResources, catalog = []}) {
  // 资源包包含网页和 Python 源文件；先读文件头，再让系统工具认定候选可执行件。
  const signatures = new Set([0xfeedface, 0xfeedfacf, 0xcefaedfe, 0xcffaedfe, 0xcafebabe, 0xbebafeca, 0xcafebabf, 0xbfbafeca]);
  const header = Buffer.alloc(4);
  const candidates = initialFiles ?? readdirSync(resources, {recursive: true, withFileTypes: true}).filter(entry => entry.isFile()).map(entry => join(entry.parentPath, entry.name));
  const files = candidates.filter(file => {
    const fd = openSync(file, 'r');
    try {
      return readSync(fd, header) === 4 && signatures.has(header.readUInt32BE())
        && run('/usr/bin/file', ['-b', file], root, 'pipe').startsWith('Mach-O');
    } finally { closeSync(fd); }
  });
  const originals = new Map();
  for (const file of files) {
    for (const [, lib] of run('/usr/bin/otool', ['-L', file], root, 'pipe').matchAll(/^\s+((?:\/|@loader_path\/|@rpath\/)[^\n]+?) \(compatibility version/gm)) {
      if (/^\/(usr\/lib|System\/Library)\//u.test(lib)) continue;
      let source = lib;
      if (lib.startsWith('@loader_path/')) {
        // 搬入独立模块目录的 dylib 可能仍依赖原目录的同级库，例如 ICU 数据。
        const neighbor = lib.slice('@loader_path/'.length);
        const original = originals.get(file);
        if (!original || existsSync(resolve(dirname(file), neighbor))) continue;
        source = resolve(dirname(original), neighbor);
      } else if (lib.startsWith('@rpath/')) {
        const original = originals.get(file);
        if (!original) continue;
        const sibling = lib.slice('@rpath/'.length);
        const rpaths = [...run('/usr/bin/otool', ['-l', original], root, 'pipe')
          .matchAll(/\bcmd LC_RPATH\s+cmdsize \d+\s+path (.+?) \(offset \d+\)/gu)]
          .map(([, directory]) => directory.replace(/^@loader_path(?=\/|$)/u, dirname(original)));
        source = [...rpaths, dirname(original)].filter(directory => directory.startsWith('/'))
          .map(directory => join(directory, sibling)).find(existsSync);
        ok(source, `随包库 ${basename(file)} 缺少 ${lib}`);
      }
      // Python wheel 的 dylib 安装标识可能指向供应方构建机。该条记录是库自身标识。
      if (basename(lib) === basename(file)
          && run('/usr/bin/otool', ['-D', file], root, 'pipe').split(/\r?\n/u).includes(lib)) continue;
      if (lib.endsWith('/Python.framework/Versions/3.14/Python')) {
        const module = catalog.find(entry => file.startsWith(join(appResources, 'modules', entry.id) + sep));
        const framework = module && join(appResources, 'modules', module.id, 'runtime', 'python',
          'Frameworks', 'Python.framework', 'Versions', '3.14', 'Python');
        if (framework && existsSync(framework)) {
          // Hardened Runtime 不依赖 DYLD_FRAMEWORK_PATH，解释器始终链接包内同签名库。
          if (file !== framework) {
            const packaged = '@loader_path/' + relative(dirname(file), framework);
            if (lib !== packaged) run('/usr/bin/install_name_tool', ['-change', lib, packaged, file]);
          }
          continue;
        }
      }
      // 某些 Python wheel 记录了构建机绝对路径，同一 wheel 的相邻库才是随包来源。
      if (source.startsWith('/') && !existsSync(source)) {
        const sibling = join(dirname(file), basename(source));
        if (existsSync(sibling)) source = sibling;
      }
      const moduleRoot = [join(resources, 'onstate-bin', 'modules'), join(appResources, 'modules')]
        .find(path => file.startsWith(path + sep));
      const moduleLib = moduleRoot && join(moduleRoot, relative(moduleRoot, file).split(sep)[0], 'lib');
      const dest = join(moduleLib ?? join(pgOut, 'lib'), basename(source));
      if (!existsSync(dest)) {
        copy(source, dest);
        chmodSync(dest, 0o755);
        originals.set(dest, source);
        files.push(dest);
      }
      const packaged = '@loader_path/' + relative(dirname(file), dest);
      if (packaged !== lib) run('/usr/bin/install_name_tool', ['-change', lib, packaged, file]);
    }
  }
  return files;
}

export function validateModuleArtifact(directory, id, platform, version) {
  const release = moduleRelease(id);
  moduleVersionParts(version);
  ok(product.platforms[platform]?.bundle, '模块平台不符');
  const contents = join(directory, 'Contents');
  const resources = join(contents, 'Resources');
  const program = release.group === 'onapp' ? 'onapp' : id === 'onstate' ? id : `onstate-${id}`;
  const executable = join(contents, platform === 'macos' ? 'MacOS' : 'bin',
    program + (platform === 'windows' ? '.exe' : ''));
  ok(lstatSync(executable).isFile() && lstatSync(executable).size > 0, '模块可执行文件缺失');
  const actual = JSON.parse(readFileSync(join(resources, 'module.json'), 'utf8'));
  ok(actual.id === id && actual.version === version && actual.target === platform && actual.interface === 2,
    '模块安装清单的平台或版本与发布目标不符');
  if (release.group === 'onstate') {
    const files = id === 'onstate' ? ['index.html'] : ['module.js', 'module.css'];
    for (const file of files) ok(lstatSync(join(resources, 'frontend', file)).size > 0, '链上中国前端缺失');
    if (id !== 'onstate') {
      // 独立模块的 JS 和 CSS 都带同一组模块标识。
      for (const file of files) {
        const header = readFileSync(join(resources, 'frontend', file), 'utf8').split('\n', 1)[0];
        const desc = JSON.parse(/^\/\*onstate:(.+)\*\/$/u.exec(header)?.[1] ?? '{}');
        ok(desc.id === id && desc.version === version, '链上中国前端版本与安装清单不符');
      }
    }
  } else if (id !== 'onapp') {
    const entries = JSON.parse(readFileSync(join(resources, 'modules.json'), 'utf8'));
    ok(entries.length === 1 && entries[0].id === id, '链上应用候选包必须只包含指定模块');
    if (id === 'offbank') {
      // 经营工作台独立交付，按宿主实际加载位置验包，禁止用公共登录页代替工作台。
      const [entry] = entries;
      ok(entry.name === release.title && entry.url === 'https://offbank.crcfrcn.com'
        && entry.icon === 'bank.svg', '清算银行模块名称、管理域名或图标声明无效');
      const file = (...parts) => {
        let path = resources;
        for (const [index,part] of parts.entries()) {
          path = join(path, part);
          const stat = lstatSync(path);
          ok(index === parts.length-1 ? stat.isFile() && stat.size > 0 : stat.isDirectory(),
            '清算银行资源缺失或类型错误：' + part);
        }
        return path;
      };
      const frontend = ['modules', id, 'frontend'];
      const html = readFileSync(file(...frontend, 'index.html'), 'utf8');
      ok(html.includes('src="/onapp-assets/assets/workspace.js"'), '清算银行工作台入口未引用独立脚本');
      file(...frontend, 'assets', 'workspace.js');
      const icon = readFileSync(file('icons', entry.icon));
      const original = readFileSync(join(import.meta.dirname, '../assets/icons/bank.svg'));
      ok(icon.equals(original) && icon.length <= 256 * 1024
        && !/<(?:script|foreignObject|image|use|style)\b|\bon[a-z]+\s*=|href\s*=|url\s*\(/iu.test(icon.toString('utf8')),
        '清算银行图标格式无效');
      const contract = JSON.parse(readFileSync(file('offbank.json'), 'utf8'));
      ok(contract.id === id && contract.routing === 'subject' && contract.host === actual.interface && contract.platform === platform
        && /^[0-9a-f]{64}$/u.test(contract.database), '清算银行宿主合同与平台不符');
    } else {
      ok(lstatSync(join(resources, 'frontend/index.html')).size > 0, '链上应用登录页缺失');
    }
  }
}

function signModule(directory) {
  const absolute = realpathSync(directory);
  const id = basename(absolute, '.app');
  const version = process.env.CITIZENCHAIN_MODULE_VERSION;
  validateModuleArtifact(absolute, id, 'macos', version);
  const identity = process.env.APPLE_SIGNING_IDENTITY;
  const keychain = process.env.MODULE_SIGN_KEYCHAIN;
  ok(process.platform === 'darwin' && identity && keychain, '缺少模块签名身份或专用钥匙串');
  const sign = path => execFileSync('/usr/bin/codesign',
    ['--force', '--timestamp', '--options', 'runtime', '--keychain', keychain, '--sign', identity, path],
    {stdio: 'inherit'});
  const nativeFiles = readdirSync(absolute, {recursive: true, withFileTypes: true})
    .filter(item => item.isFile()).map(item => join(item.parentPath, item.name))
    .filter(file => execFileSync('/usr/bin/file', ['-b', file], {encoding: 'utf8'}).startsWith('Mach-O'));
  for (const native of nativeFiles) sign(native);
  sign(absolute);
  const requirement = `-R=identifier "macOS.citizenchain.${id}" and anchor apple generic and certificate leaf[subject.OU] = "MHYMVRN6FC"`;
  execFileSync('/usr/bin/codesign', ['--verify', '--deep', '--strict', '--all-architectures', requirement, absolute], {stdio: 'inherit'});
}

if (import.meta.main && process.argv[2] === 'sign-module') {
  ok(process.argv.length === 4, '只接受一个本机模块候选包');
  signModule(process.argv[3]);
} else if (import.meta.main) {
const root = resolve(import.meta.dirname, '..'), local = process.argv[2] === 'compile', platform = process.argv[local ? 3 : 2], plan = product.platforms[platform];
const selected = process.argv[local ? 4 : 3];
const release = selected ? {...moduleRelease(selected), version: process.env.CITIZENCHAIN_MODULE_VERSION} : undefined;
if (release) moduleVersionParts(release.version);
const stateSelected = release?.group === 'onstate';
const stateModules = moduleIds.filter(id => id !== 'onstate' && moduleRelease(id).group === 'onstate');
ok(process.argv.length === (local ? 4 : 3) + Number(Boolean(selected)), '未知独立模块编译入口');

ok(plan?.bundle && process.platform === plan.host && process.arch === plan.arch
  && (!local || selected || platform === 'macos'), '构建必须在对应原生平台运行');
const work = join(root, 'target/build', selected ? join(platform, selected) : local ? 'local-darwin' : platform), output = join(work, 'artifact'), resources = join(work, 'resources'); const shared = join(homedir(), 'tataku'), target = join(work, 'cargo-target'), frontend = join(root, 'node/frontend'); const node = realpathSync(local && platform === 'macos' ? join(shared, 'bin/node') : process.execPath), npm = join(dirname(node), platform === 'windows' ? 'node_modules/npm/bin/npm-cli.js' : '../lib/node_modules/npm/bin/npm-cli.js');
const env = {...process.env, NODE: node, CITIZENCHAIN_SOURCE_ROOT: root, CITIZENCHAIN_WORK_DIR: work, CITIZENCHAIN_BUILD_PLATFORM: platform, CARGO_TARGET_DIR: target, SKIP_WASM_BUILD: '1', CITIZENCHAIN_FRONTEND_DIST: join(work, 'frontend')};
const versionRecords = {};
const included = new Map();
if (!selected) {
  const git = args => spawnSync('git', args, {cwd: root, encoding: 'utf8'});
  const sourceStatus = git(['status', '--porcelain', '--untracked-files=normal']);
  if (sourceStatus.status === 0 && !sourceStatus.stdout.trim()) {
    const api = moduleVersionGitHub(env.GH_TOKEN), versionStore = moduleVersionStore(api);
    await Promise.all(moduleIds.map(async id => {
      try { versionRecords[id] = (await versionStore.read(id)).state; }
      catch { console.error('内置模块使用源码声明版本：无法核对 ' + id + ' 的成功记录'); }
    }));
    const shallow = git(['rev-parse', '--is-shallow-repository']).stdout?.trim() === 'true';
    const head = git(['rev-parse', 'HEAD']).stdout?.trim();
    const sources = new Set(Object.values(versionRecords).flatMap(state => (state?.confirmed ?? [])
      .map(record => record.source).filter(source => /^[a-f0-9]{40}$/u.test(source))));
    await Promise.all([...sources].map(async source => {
      let includedInBuild = git(['merge-base', '--is-ancestor', source, 'HEAD']).status === 0;
      if (!includedInBuild && shallow && /^[a-f0-9]{40}$/u.test(head)) {
        try {
          const {status, value} = await api('/compare/' + source + '...' + head);
          includedInBuild = status === 200 && ['ahead', 'identical'].includes(value.status);
        } catch {
          // A build may still use its declared version when inclusion cannot be proven.
        }
      }
      included.set(source,includedInBuild);
    }));
  }
}
const bundleVersions = bundledModuleVersions(versionRecords, source => included.get(source) === true);
env.CITIZENCHAIN_MODULE_VERSION_MAP = JSON.stringify(selected ? {[selected]: release.version} : bundleVersions);
if (local && platform === 'macos') Object.assign(env, {PATH: [join(shared, 'bin'), '/opt/homebrew/bin', process.env.PATH].join(delimiter), RUSTUP_TOOLCHAIN: product.tools.rust, CARGO_HOME: join(shared, 'rust/cargo'), RUSTUP_HOME: join(shared, 'rust/rustup'), DEVELOPER_DIR: join(shared, 'Xcode.app/Contents/Developer'), PROTOC: process.env.PROTOC || '/opt/homebrew/bin/protoc', CARGO_PROFILE_RELEASE_BUILD_OVERRIDE_STRIP: 'none', LIBCLANG_PATH: join(shared, 'Xcode.app/Contents/Developer/Toolchains/XcodeDefault.xctoolchain/usr/lib'), OPENSSL_DIR: join(shared, 'libraries/openssl')});
// 独立编译只准备目标模块使用的锁定工具。
const tools = resolve(env.CITIZENCHAIN_TATAKU ?? shared);
env.CITIZENCHAIN_TATAKU = tools;
if (!selected || applicationModules.includes(selected)) {
  const exe = platform === 'windows' ? '.exe' : '';
  const inputs = {};
  const frappeNeeded = !selected || ['tuyufood', 'tuyuhotel', 'tuyufactory'].includes(selected);
  const ticketNeeded = !selected || selected === 'tuyuticket';
  const tourNeeded = !selected || selected === 'tuyutour';
  if (frappeNeeded) {
    env.CITIZENCHAIN_TUYUFOOD_WHEELS ??= join(tools, 'sources/tuyufood/wheels');
    inputs['Frappe Python'] = join(tools, 'bin', platform === 'windows' ? 'python.exe' : 'python3');
    inputs['Frappe wheel'] = env.CITIZENCHAIN_TUYUFOOD_WHEELS;
  }
  if (ticketNeeded) {
    env.CITIZENCHAIN_TICKET_PHP ??= join(tools, 'php');
    env.CITIZENCHAIN_TICKET_YARN_CACHE ??= join(tools, 'sources/tuyuticket/yarn');
    if (!env.CITIZENCHAIN_TICKET_VENDOR && !env.CITIZENCHAIN_TICKET_COMPOSER) {
      const vendor = join(tools, 'sources/tuyuticket/vendor');
      if (existsSync(vendor)) env.CITIZENCHAIN_TICKET_VENDOR = vendor;
      else env.CITIZENCHAIN_TICKET_COMPOSER = join(tools, 'composer/composer.phar');
    }
    inputs['票务 PHP'] = join(env.CITIZENCHAIN_TICKET_PHP, 'bin', 'php-cgi' + exe);
    inputs['票务 Yarn 缓存'] = env.CITIZENCHAIN_TICKET_YARN_CACHE;
    inputs['票务 Composer 或原锁依赖'] = env.CITIZENCHAIN_TICKET_VENDOR ?? env.CITIZENCHAIN_TICKET_COMPOSER;
  }
  if (tourNeeded) {
    env.CITIZENCHAIN_TOUR_PNPM ??= join(tools, 'pnpm/bin/pnpm.cjs');
    inputs['活动 pnpm'] = env.CITIZENCHAIN_TOUR_PNPM;
    inputs['活动原锁缓存'] = tourStorePath(tools, env);
  }
  if (Object.keys(inputs).length) {
    if (!selected || selected !== 'tuyutour') inputs.Yarn = join(tools, 'yarn/lib/cli.js');
    inputs.Git = join(tools, 'bin', 'git' + exe);
    if (env.CITIZENCHAIN_PREPARE_TUYU === '1') {
      ok(['linux-arm', 'macos'].includes(platform) && !local, '在线资源准备只用于 Linux ARM 和 macOS Runner');
      prepareRunnerTools(root, work, tools, env, {frappe: frappeNeeded, ticket: ticketNeeded, tour: tourNeeded});
      if (frappeNeeded) mkdirSync(env.CITIZENCHAIN_TUYUFOOD_WHEELS, {recursive: true});
    }
  }
  for (const [label, input] of Object.entries(inputs)) ok(existsSync(input), `${platform} 缺少已锁定的${label}：${input}`);
}
if (platform === 'macos' && env.LIBCLANG_PATH) {
  const clang = join(target, 'release/libclang.dylib'); mkdirSync(dirname(clang), {recursive: true}); if (!existsSync(clang)) symlinkSync(join(env.LIBCLANG_PATH, 'libclang.dylib'), clang);
}
if (local) { env.CARGO_NET_OFFLINE = 'true'; env.CITIZENCHAIN_LOCAL_BUILD = '1'; }
if (selected) env.CITIZENCHAIN_SELECTED_MODULE = selected;
else delete env.CITIZENCHAIN_SELECTED_MODULE;
if (local && platform === 'macos') { env.CARGO = join(env.RUSTUP_HOME, 'toolchains', product.tools.rust + '-' + plan.target, 'bin/cargo'); env.RUSTC = join(dirname(env.CARGO), 'rustc'); }
if (release) env.CITIZENCHAIN_RELEASE_VERSION = release.version;
else env.CITIZENCHAIN_RELEASE_VERSION ||= JSON.parse(readFileSync(join(root, 'node/tauri.conf.json'), 'utf8')).version;
// 本机安装任务收集标准输出，保留编译器的失败原因供重试诊断。
const run = (cmd, args, cwd = root, stdio = 'inherit') => execFileSync(cmd, args, {
  cwd, env, stdio: stdio === 'inherit' && local ? ['inherit', 'inherit', 1] : stdio, encoding: 'utf8',
});
mkdirSync(work, {recursive: true}); ok(realpathSync(work) === work); for (const path of [output, resources, join(work, 'onstate-modules')]) rmSync(path, {recursive: true, force: true});
// 每个产品只准备自己的锁。公民付通过运行时公开模块加载。
const locks = !selected ? product.locks.filter(path => path.endsWith('package-lock.json'))
  : selected === 'onapp' ? []
  : ['crates/protocol/web/package-lock.json', ...(stateSelected
      ? ['onstate/src/frontend/package-lock.json',
         ...(selected === 'onstate' ? [] : [`onstate/${selected}/frontend/package-lock.json`])]
      : [`onapp/${['personal', 'offbank'].includes(selected) ? selected : 'private'}/frontend/package-lock.json`])];
for (const lock of locks) {
  const packages = JSON.parse(readFileSync(join(root, lock), 'utf8')).packages;
  // 本地依赖可能由 npm 打包或创建链接，沿用各工程锁记录的形式。
  const installLinks = Object.values(packages).some(pkg => pkg.resolved?.startsWith('file:') && !pkg.link);
  run(node, [npm, 'ci', `--install-links=${installLinks}`, '--include=dev',
    selected && local ? '--offline' : '--prefer-offline'], join(root, dirname(lock)));
}
// Check both desktop TypeScript projects before building native modules or packaging resources.
if (!selected) {
  const tsc = join(frontend, 'node_modules/typescript/bin/tsc');
  run(node, [tsc, '-p', 'on/tsconfig.json'], frontend);
  run(node, [tsc, '-p', 'tsconfig.json'], frontend);
}
const copy = (from, to) => {
  mkdirSync(dirname(to), {recursive: true});
  cpSync(from, to, {recursive: true, dereference: true});
};
const executableName = name => name + (platform === 'windows' ? '.exe' : '');
function emitModule(source, executable, catalog = []) {
  const app = join(output, platform === 'macos' ? `${selected}.app` : selected);
  const contents = join(app, 'Contents');
  const binary = join(contents, platform === 'macos' ? 'MacOS' : 'bin', executableName(executable));
  const assets = join(contents, 'Resources');
  mkdirSync(contents, {recursive: true});
  // 暂存与候选同卷，保留 Frappe 资源树原本的相对链接及权限。
  renameSync(source, assets);
  copy(join(target, 'release', executableName(executable)), binary);
  writeFileSync(join(assets, 'module.json'), JSON.stringify({
    id: selected, version: release.version, target: platform, interface: 2,
  }) + '\n');
  if (platform === 'macos') {
    relocateDarwinLibraries({resources: contents, pgOut: join(contents, 'Frameworks'),
      root, run, copy, appResources: assets, catalog});
    const info = join(contents, 'Info.plist');
    run('/usr/bin/plutil', ['-create', 'xml1', info]);
    for (const [key, value] of Object.entries({
      CFBundleIdentifier: applicationIdentifier(platform) + '.' + selected,
      CFBundleExecutable: executable, CFBundlePackageType: 'APPL',
      CFBundleVersion: release.version, CFBundleShortVersionString: release.version,
    })) run('/usr/bin/plutil', ['-insert', key, '-string', value, info]);
  }
  validateModuleArtifact(app, selected, platform, release.version);
  console.log(`${release.title}·${plan.name}·v${release.version} 候选 ${app}`);
}
if (stateSelected) {
  run(node, ['scripts/onstate.mjs', 'native', '--module', selected]);
  const executable = selected === 'onstate' ? 'onstate' : `onstate-${selected}`;
  const source = join(resources, 'module');
  const frontend = selected === 'onstate' ? join(work, 'onstate-frontend', 'dist')
    : join(work, 'onstate-modules', selected, 'frontend');
  copy(frontend, join(source, 'frontend'));
  emitModule(source, executable);
} else if (selected === 'onapp') {
  const source = join(resources, 'module');
  mkdirSync(source, {recursive: true});
  run(env.CARGO || 'cargo', ['--config', 'config.toml', 'build', '--release', '--locked',
    ...(local ? ['--offline'] : []), '-p', 'onapp', '--bin', 'onapp', '--no-default-features', '--features', 'platform']);
  emitModule(source, 'onapp');
} else {
// 本机整包先验证共用登录和各工作台，再进入耗时的原生编译与运行件装配。
const localFrontend = local && !selected;
if (localFrontend) {
  delete env.CITIZENCHAIN_ONAPP_MODULE;
  run(node, ['onapp/src/frontend/build.mjs']);
}
if (!selected) {
  run(node, ['scripts/onstate.mjs', 'native']);
  for (const id of stateModules) {
    const module = join(work, 'onstate-modules', id);
    const executable = `onstate-${id}` + (platform === 'windows' ? '.exe' : '');
    for (const file of [executable, 'frontend/module.js', 'frontend/module.css']) {
      ok(existsSync(join(module, file)), `${platform} 整包缺少链上中国模块 ${id} 的 ${file}`);
    }
  }
}
// 模块声明与运行件配方归各自目录。节点为就绪的模块统一装配登录宿主。
const applications = join(root, 'onapp'), appResources = join(resources, 'onapp-bin');
const catalog = [];
const postgresAddons = [];
const frappe = join(applications, 'src', 'frappe');
for (const folder of readdirSync(applications, {withFileTypes: true}).filter(item => item.isDirectory()).map(item => item.name).sort()) {
  if (selected && selected !== folder) continue;
  const source = join(applications, folder), manifest = join(source, 'module.toml');
  if (!existsSync(manifest)) continue;
  const recipe = join(source, 'build.mjs');
  const {enabled, runtimeScripts, postgresAddon, iconSource} = await import(pathToFileURL(recipe));
  if (!enabled(env, local)) continue;
  const info = Object.fromEntries(readFileSync(manifest, 'utf8').trim().split(/\r?\n/u).map(line => {
    const entry = /^(id|name|icon|url|version) = ("[^"]+")$/u.exec(line);
    ok(entry, '应用安装声明无效');
    return [entry[1], JSON.parse(entry[2])];
  }));
  ok(moduleRelease(folder).version === info.version, '模块声明版本无效');
  delete info.version;
  const url = new URL(info.url);
  ok(info.id === folder && /^[a-z][a-z0-9-]*$/u.test(info.id)
    && info.icon === (folder === 'offbank' ? 'bank.svg' : info.id + '.png') && info.name.trim()
    && url.protocol === 'https:' && url.port === '' && url.pathname === '/' && !url.search && !url.hash && !url.username && !url.password);
  ok(!catalog.some(item => new URL(item.url).origin === url.origin), '应用地址重复');
  run(node, [recipe]);
  mkdirSync(join(appResources, 'icons'), {recursive: true});
  cpSync(join(source, iconSource), join(appResources, 'icons', info.icon));
  if (runtimeScripts !== false) {
    const scripts = join(appResources, 'modules', info.id, 'scripts');
    mkdirSync(scripts, {recursive: true});
    const scriptRoot = runtimeScripts === 'frappe' ? frappe : join(source, 'runtime');
    for (const file of readdirSync(scriptRoot).filter(file => file.endsWith('.py'))) {
      cpSync(join(scriptRoot, file), join(scripts, file));
    }
  }
  if (postgresAddon) postgresAddons.push(join(work, 'onapp', info.id, 'postgres'));
  catalog.push(info);
}
if (!selected) requireDesktopApplications(platform, catalog);
if (catalog.length) {
  if (selected) env.CITIZENCHAIN_ONAPP_MODULE = selected;
  else delete env.CITIZENCHAIN_ONAPP_MODULE;
  if (!localFrontend && selected !== 'offbank') run(node, ['onapp/src/frontend/build.mjs']);
  run(env.CARGO || 'cargo', ['--config', 'config.toml', 'build', '--release', '--locked',
    ...(selected ? [...(local ? ['--offline'] : []), '--no-default-features', '--features', selected] : []), '-p', 'onapp', '--bin', 'onapp']);
  const executable = platform === 'windows' ? 'onapp.exe' : 'onapp';
  cpSync(join(target, 'release', executable), join(appResources, executable));
  writeFileSync(join(appResources, 'modules.json'), JSON.stringify(catalog) + '\n');
  for (const entry of catalog) {
    // 与单模块安装器核对同一 ABI 和业务库合同。其它模块的锁变更不影响当前包。
    const contract = createHash('sha256').update(entry.id);
    // 上游锁变更可能触发站点迁移。单模块更新核对原来的机构库合同。
    if (['tuyufood', 'tuyuhotel', 'tuyufactory'].includes(entry.id)) {
      contract.update(readFileSync(join(frappe, 'sources.lock.json')));
    }
    for (const file of ['sources.lock.json', 'ury.lock.json']) {
      const lock = join(applications, entry.id, file);
      if (existsSync(lock)) contract.update(readFileSync(lock));
    }
    writeFileSync(join(appResources, `${entry.id}.json`), JSON.stringify({
      id: entry.id, host: 2, routing: 'subject', database: contract.digest('hex'), platform,
    }) + '\n');
  }
}
if (selected) {
  ok(catalog.length === 1 && catalog[0].id === selected, '选定模块运行件未产出');
  // 可执行文件由交付目录装配，资源目录只保留模块自己的资源。
  rmSync(join(appResources, executableName('onapp')));
  emitModule(appResources, 'onapp', catalog);
} else {
writeFileSync(join(resources, 'modules.json'), JSON.stringify(moduleIds.map(id => {
  const {manifest, ...info} = moduleRelease(id);
  return {...info, version: bundleVersions[id]};
})) + '\n');
const binary = name => name + (platform === 'windows' ? '.exe' : ''), os = platform.startsWith('linux') ? 'linux' : platform;
const pg = local ? join(shared, 'libraries/postgresql-19.0') : env.CITIZENCHAIN_PG_DIST, pgOut = join(resources, 'postgres', os), installer = join(resources, 'installer');
ok(pg && run(join(pg, 'bin', binary('postgres')), ['--version'], root, 'pipe').match(/PostgreSQL\) 19\.0(?:\s|$)/), '需要 PostgreSQL 19.0');
for (const name of ['bin', 'lib', 'share']) copy(join(pg, name), join(pgOut, name));
for (const addon of postgresAddons) copy(addon, pgOut);
copy(join(target, 'release', binary('onstate')), join(resources, 'onstate-bin', binary('onstate')));
copy(join(work, 'onstate-modules'), join(resources, 'onstate-bin/modules'));
// 安装包只交付行政区。本地地址副本按市下载。 / Bundle only administrative divisions; local address replicas are downloaded by city.
const {DatabaseSync}=await import('node:sqlite');
const addressAsset=join(resources,'china.sqlite');
const sourceAddress=new DatabaseSync(join(root,'onstate/registry/address/china.sqlite'),{readOnly:true});
try { sourceAddress.prepare('VACUUM INTO ?').run(addressAsset); } finally { sourceAddress.close(); }
const areasOnly=new DatabaseSync(addressAsset);
try { areasOnly.exec("DROP TABLE addresses; DELETE FROM metadata WHERE key GLOB 'address_*'; VACUUM;"); } finally { areasOnly.close(); }
copy(join(work, 'onstate-frontend'), join(resources, 'onstate-frontend')); mkdirSync(installer, {recursive: true}); if (os === 'linux') run('cc', ['node/desktop/installer/linux.c', '-o', join(installer, 'citizenchain-install'), ...run('pkg-config', ['--cflags', '--libs', 'gtk+-3.0', 'gio-2.0'], root, 'pipe').trim().split(/\s+/u)]);
if (os === 'linux') for (const file of readdirSync(join(pgOut, 'bin')).map(name => join(pgOut, 'bin', name))) run('patchelf', ['--set-rpath', '$ORIGIN/../lib', file]);
const version = env.CITIZENCHAIN_RELEASE_VERSION || JSON.parse(readFileSync(join(root, 'node/tauri.conf.json'), 'utf8')).version; env.CITIZENCHAIN_RELEASE_VERSION = version;
if (os === 'macos') {
  const bundle = join(installer, '安装公民链.app/Contents'), helper = join(bundle, 'MacOS/citizenchain-install'), info = join(bundle, 'Info.plist');
  const iconFile = 'icon.icns';
  copy(join(root, 'assets/icons', iconFile), join(bundle, 'Resources', iconFile));
  mkdirSync(dirname(helper), {recursive: true}); run('/usr/bin/plutil', ['-create', 'xml1', info]);
  for (const [key, value] of Object.entries({CFBundleIdentifier: applicationIdentifier(platform)+'.installer', CFBundleExecutable: 'citizenchain-install', CFBundlePackageType: 'APPL', CFBundleVersion: version, CFBundleShortVersionString: version, CFBundleIconFile: iconFile})) run('/usr/bin/plutil', ['-insert', key, '-string', value, info]);
  const settings = join(work, 'InstallerSigning.swift'); writeFileSync(settings, 'enum InstallerSigning { static let identifier = '+JSON.stringify(applicationIdentifier(platform))+'; static let team = "MHYMVRN6FC"; static let version = ' + JSON.stringify(version) + ' }\n');
  run('/usr/bin/xcrun', ['swiftc', '-O', 'node/desktop/installer/macos.swift', settings, '-o', helper]);
  relocateDarwinLibraries({resources, pgOut, root, run, copy, appResources, catalog});
  prepareTicketPhp(resources, target, bundleName(platform));
  if (!local) for (const file of [...readdirSync(resources, {recursive: true, withFileTypes: true}).filter(e => e.isFile() && run('/usr/bin/file', ['-b', join(e.parentPath,e.name)], root, 'pipe').startsWith('Mach-O')).map(e=>join(e.parentPath,e.name)), dirname(bundle)]) run('/usr/bin/codesign', ['--force', '--timestamp', '--options', 'runtime', '--sign', env.APPLE_SIGNING_IDENTITY, file]);
}
if (os === 'linux') {
  const desktop=join(installer,'citizenchain.desktop');
  writeFileSync(desktop,readFileSync(join(root,'node/desktop/installer/linux.desktop'),'utf8').replace('{{identifier}}',applicationIdentifier(platform)));
}
run(node, [join(frontend, 'node_modules/vite/bin/vite.js'), 'build'], frontend); const config = {productName:bundleName(platform),identifier:applicationIdentifier(platform),version, build: {beforeBuildCommand: null, frontendDist: env.CITIZENCHAIN_FRONTEND_DIST}, bundle: {...(os==='linux'?{linux:{deb:{desktopTemplate:join(installer,'citizenchain.desktop')}}}:{}),resources: {[resources + sep]: '.'}, ...(env.CITIZENCHAIN_MAC_PROFILE ? {macOS: {files: {'embedded.provisionprofile': env.CITIZENCHAIN_MAC_PROFILE}}} : {})}};
run(node, [join(frontend, 'node_modules/@tauri-apps/cli/tauri.js'), 'build', ...(local ? ['--runner', env.CARGO] : []), '--config', JSON.stringify(config), '--bundles', plan.bundle, '--ci', '--', '--locked', '--config', join(root, 'config.toml')], join(root, 'node'));
const bundles = join(target, 'release/bundle', os === 'macos' ? 'macos' : plan.bundle), files = readdirSync(bundles).filter(file => file.endsWith(plan.extension));
ok(files.length === 1); mkdirSync(output); const artifact = join(output, local ? 'citizenchain.app' : plan.output);
if (os === 'macos') {
  run('/usr/bin/ditto', [join(bundles, files[0]), artifact]);
  packageDarwinMain(artifact, root, run);
}
else if (os === 'linux') {
  // Wayland/GTK应用ID与桌面文件名保持一致，复用Debian打包工具。 / Match GTK/Wayland identity to the desktop filename using Debian tools.
  const stage=join(work,'deb-identity'); rmSync(stage,{recursive:true,force:true});
  run('dpkg-deb',['--raw-extract',join(bundles,files[0]),stage]);
  const oldName='usr/share/applications/citizenchain.desktop', newName=`usr/share/applications/${applicationIdentifier(platform)}.desktop`;
  renameSync(join(stage,oldName),join(stage,newName));
  const sums=join(stage,'DEBIAN/md5sums');
  if(existsSync(sums)) writeFileSync(sums,readFileSync(sums,'utf8').replaceAll(oldName,newName));
  run('dpkg-deb',['--build','--root-owner-group',stage,artifact]);
} else copy(join(bundles, files[0]), artifact);

}
}
}
