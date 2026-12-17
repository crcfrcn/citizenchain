import {ok} from 'node:assert/strict'; import {execFileSync} from 'node:child_process';
import {chmodSync, cpSync, existsSync, mkdirSync, readFileSync, readdirSync, realpathSync, renameSync, rmSync, symlinkSync, writeFileSync} from 'node:fs';
import {homedir} from 'node:os'; import {basename, delimiter, dirname, join, relative, resolve, sep} from 'node:path';
import {product,applicationIdentifier,bundleName} from './config.mjs';
const root = resolve(import.meta.dirname, '..'), local = process.argv[2] === 'compile', platform = process.argv[local ? 3 : 2], plan = product.platforms[platform];
ok(plan?.bundle && process.platform === plan.host && process.arch === plan.arch && (!local || platform === 'macos'), '构建必须在对应原生平台运行');
const work = join(root, 'target/build', local ? 'local-darwin' : platform), output = join(work, 'artifact'), resources = join(work, 'resources'); const shared = join(homedir(), 'tataku'), target = join(work, 'cargo-target'), frontend = join(root, 'node/frontend'); const node = realpathSync(local ? join(shared, 'bin/node') : process.execPath), npm = join(dirname(node), platform === 'windows' ? 'node_modules/npm/bin/npm-cli.js' : '../lib/node_modules/npm/bin/npm-cli.js');
const env = {...process.env, NODE: node, CITIZENCHAIN_SOURCE_ROOT: root, CITIZENCHAIN_WORK_DIR: work, CITIZENCHAIN_BUILD_PLATFORM: platform, CARGO_TARGET_DIR: target, SKIP_WASM_BUILD: '1', CITIZENCHAIN_FRONTEND_DIST: join(work, 'frontend')};
if (local) Object.assign(env, {PATH: [join(shared, 'bin'), '/opt/homebrew/bin', process.env.PATH].join(delimiter), RUSTUP_TOOLCHAIN: product.tools.rust, CARGO_HOME: join(shared, 'rust/cargo'), RUSTUP_HOME: join(shared, 'rust/rustup'), DEVELOPER_DIR: join(shared, 'Xcode.app/Contents/Developer'), PROTOC: process.env.PROTOC || '/opt/homebrew/bin/protoc', CARGO_PROFILE_RELEASE_BUILD_OVERRIDE_STRIP: 'none', LIBCLANG_PATH: join(shared, 'Xcode.app/Contents/Developer/Toolchains/XcodeDefault.xctoolchain/usr/lib'), OPENSSL_DIR: join(shared, 'libraries/openssl')});
if (platform === 'macos' && env.LIBCLANG_PATH) {
  const clang = join(target, 'release/libclang.dylib'); mkdirSync(dirname(clang), {recursive: true}); if (!existsSync(clang)) symlinkSync(join(env.LIBCLANG_PATH, 'libclang.dylib'), clang);
}
if (local) { env.CARGO = join(env.RUSTUP_HOME, 'toolchains', product.tools.rust + '-' + plan.target, 'bin/cargo'); env.RUSTC = join(dirname(env.CARGO), 'rustc'); }
const run = (cmd, args, cwd = root, stdio = 'inherit') => execFileSync(cmd, args, {cwd, env, stdio, encoding: 'utf8'});
mkdirSync(work, {recursive: true}); ok(realpathSync(work) === work); for (const path of [output, resources, join(work, 'onchina-modules')]) rmSync(path, {recursive: true, force: true});
for (const lock of product.locks.filter(path => path.endsWith('package-lock.json'))) run(node, [npm, 'ci', `--install-links=${lock.startsWith('onchina/')}`, '--include=dev', '--prefer-offline'], join(root, dirname(lock)));
run(node, ['scripts/onchina.mjs', 'native']);
const binary = name => name + (platform === 'windows' ? '.exe' : ''), os = platform.startsWith('linux') ? 'linux' : platform;
const pg = local ? join(shared, 'libraries/postgresql-19.0') : env.CITIZENCHAIN_PG_DIST, pgOut = join(resources, 'postgres', os), installer = join(resources, 'installer');
ok(pg && run(join(pg, 'bin', binary('postgres')), ['--version'], root, 'pipe').match(/PostgreSQL\) 19\.0(?:\s|$)/), '需要 PostgreSQL 19.0');
const copy = (from, to) => {mkdirSync(dirname(to), {recursive: true}); cpSync(from, to, {recursive: true, dereference: true});};
for (const name of ['bin', 'lib', 'share']) copy(join(pg, name), join(pgOut, name));
copy(join(target, 'release', binary('onchina')), join(resources, 'onchina-bin', binary('onchina')));
copy(join(work, 'onchina-modules'), join(resources, 'onchina-bin/modules'));
// 安装包只交付行政区。本地地址副本按市下载。 / Bundle only administrative divisions; local address replicas are downloaded by city.
const {DatabaseSync}=await import('node:sqlite');
const addressAsset=join(resources,'china.sqlite');
const sourceAddress=new DatabaseSync(join(root,'onchina/registry/address/china.sqlite'),{readOnly:true});
try { sourceAddress.prepare('VACUUM INTO ?').run(addressAsset); } finally { sourceAddress.close(); }
const areasOnly=new DatabaseSync(addressAsset);
try { areasOnly.exec("DROP TABLE addresses; DELETE FROM metadata WHERE key GLOB 'address_*'; VACUUM;"); } finally { areasOnly.close(); }
copy(join(work, 'onchina-frontend'), join(resources, 'onchina-frontend')); mkdirSync(installer, {recursive: true}); if (os === 'linux') run('cc', ['node/desktop/installer/linux.c', '-o', join(installer, 'citizenchain-install'), ...run('pkg-config', ['--cflags', '--libs', 'gtk+-3.0', 'gio-2.0'], root, 'pipe').trim().split(/\s+/u)]);
if (os === 'linux') for (const file of readdirSync(join(pgOut, 'bin')).map(name => join(pgOut, 'bin', name))) run('patchelf', ['--set-rpath', '$ORIGIN/../lib', file]);
const version = env.CITIZENCHAIN_RELEASE_VERSION || JSON.parse(readFileSync(join(root, 'node/tauri.conf.json'), 'utf8')).version; env.CITIZENCHAIN_RELEASE_VERSION = version;
if (os === 'macos') {
  const bundle = join(installer, '安装公民链.app/Contents'), helper = join(bundle, 'MacOS/citizenchain-install'), info = join(bundle, 'Info.plist');
  mkdirSync(dirname(helper), {recursive: true}); run('/usr/bin/plutil', ['-create', 'xml1', info]);
  for (const [key, value] of Object.entries({CFBundleIdentifier: applicationIdentifier(platform)+'.installer', CFBundleExecutable: 'citizenchain-install', CFBundlePackageType: 'APPL', CFBundleVersion: version, CFBundleShortVersionString: version})) run('/usr/bin/plutil', ['-insert', key, '-string', value, info]);
  const settings = join(work, 'InstallerSigning.swift'); writeFileSync(settings, 'enum InstallerSigning { static let identifier = '+JSON.stringify(applicationIdentifier(platform))+'; static let team = "MHYMVRN6FC"; static let version = ' + JSON.stringify(version) + ' }\n');
  run('/usr/bin/xcrun', ['swiftc', '-O', 'node/desktop/installer/macos.swift', settings, '-o', helper]);
  const files = readdirSync(resources, {recursive: true, withFileTypes: true}).filter(entry => entry.isFile()).map(entry => join(entry.parentPath, entry.name));
  for (const file of files) { if (!run('/usr/bin/file', ['-b', file], root, 'pipe').startsWith('Mach-O')) continue;
    for (const [, lib] of run('/usr/bin/otool', ['-L', file], root, 'pipe').matchAll(/^\s+(\/[^\n]+?) \(compatibility version/gm)) {
      if (/^\/(usr\/lib|System\/Library)\//u.test(lib)) continue;
      const module = relative(join(resources, 'onchina-bin/modules'), file).split(sep)[0];
      const dest = join(module && module !== '..' ? join(resources, 'onchina-bin/modules', module, 'lib') : join(pgOut, 'lib'), basename(lib));
      if (!existsSync(dest)) { copy(lib, dest); chmodSync(dest, 0o755); files.push(dest); }
      run('/usr/bin/install_name_tool', ['-change', lib, '@loader_path/' + relative(dirname(file), dest), file]);
    }
  }
  if (!local) for (const file of [...readdirSync(resources, {recursive: true, withFileTypes: true}).filter(e => e.isFile() && run('/usr/bin/file', ['-b', join(e.parentPath,e.name)], root, 'pipe').startsWith('Mach-O')).map(e=>join(e.parentPath,e.name)), dirname(bundle)]) run('/usr/bin/codesign', ['--force', '--timestamp', '--options', 'runtime', '--sign', env.APPLE_SIGNING_IDENTITY, file]);
}
if (os === 'linux') {
  const desktop=join(installer,'citizenchain.desktop');
  writeFileSync(desktop,readFileSync(join(root,'node/desktop/installer/linux.desktop'),'utf8').replace('{{identifier}}',applicationIdentifier(platform)));
}
run(node, [npm, 'run', 'build'], frontend); const config = {productName:bundleName(platform),identifier:applicationIdentifier(platform),version, build: {beforeBuildCommand: null, frontendDist: env.CITIZENCHAIN_FRONTEND_DIST}, bundle: {...(os==='linux'?{linux:{deb:{desktopTemplate:join(installer,'citizenchain.desktop')}}}:{}),resources: {[resources + sep]: '.'}, ...(env.CITIZENCHAIN_MAC_PROFILE ? {macOS: {files: {'embedded.provisionprofile': env.CITIZENCHAIN_MAC_PROFILE}}} : {})}};
run(node, [join(frontend, 'node_modules/@tauri-apps/cli/tauri.js'), 'build', ...(local ? ['--runner', env.CARGO] : []), '--config', JSON.stringify(config), '--bundles', plan.bundle, '--ci', '--', '--locked', '--config', join(root, 'config.toml')], join(root, 'node'));
const bundles = join(target, 'release/bundle', os === 'macos' ? 'macos' : plan.bundle), files = readdirSync(bundles).filter(file => file.endsWith(plan.extension));
ok(files.length === 1); mkdirSync(output); const artifact = join(output, local ? 'citizenchain.app' : plan.output);
if (os === 'macos') run('/usr/bin/ditto', [join(bundles, files[0]), artifact]);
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
