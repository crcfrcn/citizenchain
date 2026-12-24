import {browserOutput} from './config.mjs';
import {readNodeCatalog} from '../crates/language/src/prepare.mjs';
import {execFileSync} from 'node:child_process';
import {cpSync, existsSync, readFileSync, writeFileSync} from 'node:fs';
import {createRequire} from 'node:module';
import {basename, dirname, join, resolve, sep} from 'node:path'; import {pathToFileURL} from 'node:url';
const root = resolve(import.meta.dirname, '..'), host = join(root, 'onstate/src/frontend');
const json = dir => JSON.parse(readFileSync(join(dir, 'package.json'), 'utf8'));
const req = dir => createRequire(join(dir, 'package.json'));
const load = (dir, name) => import(pathToFileURL(req(dir).resolve(name)).href);
const cargo = (args, env = process.env, stdio = 'inherit') => execFileSync(env.CARGO || 'cargo', ['--config', 'config.toml', ...args], {cwd: root, env, stdio, encoding: 'utf8'});
// 节点的浏览器扫码组件使用当前工作台已锁定的 React 和 UI 依赖。
const browserPackages = ['react', 'react-dom', 'antd', '@ant-design/icons', '@citizenchain/protocol', '@noble/hashes'];
async function front(dir, action, outDir, module) {
  if (action === 'typecheck') {
    const ts = req(dir)('typescript'), options = {target: ts.ScriptTarget.ES2022, module: ts.ModuleKind.ESNext, moduleResolution: ts.ModuleResolutionKind.Bundler, jsx: ts.JsxEmit.ReactJSX, strict: true, skipLibCheck: true, noEmit: true, allowJs: true, types: ['node', 'vite/client']};
    const modules = join(host, 'node_modules');
    options.paths = {
      'language': [join(root, 'crates/language/src/index.mjs')],
      'react': [join(modules, '@types/react/index.d.ts')],
      'react/*': [join(modules, '@types/react/*')],
      'react-dom': [join(modules, '@types/react-dom/index.d.ts')],
      'react-dom/*': [join(modules, '@types/react-dom/*')],
      'antd': [join(modules, 'antd')],
      '@ant-design/icons': [join(modules, '@ant-design/icons')],
      '@citizenchain/protocol': [join(modules, '@citizenchain/protocol/index.ts')],
    };
    // 当前工作区的公开导出包含对节点扫码源码的相对引用，类型检查必须从源码位置解析。
    const platform = json(host);
    for (const [key, entry] of Object.entries(platform.exports)) {
      const source = typeof entry === 'string' ? entry : entry.types;
      if (source) options.paths[platform.name + key.slice(1)] = [resolve(host, source)];
    }
    const compiler = ts.createCompilerHost(options); compiler.getCurrentDirectory = () => dir;
    const diagnostics = ts.getPreEmitDiagnostics(ts.createProgram(ts.sys.readDirectory(dir, ['.ts', '.tsx'], ['node_modules', 'build']), options, compiler));
    if (diagnostics.length) throw Error(ts.formatDiagnosticsWithColorAndContext(diagnostics, compiler)); return;
  }
  const vite = await load(dir, 'vite'), project = json(dir);
  const config = {configFile: false, root: dir, resolve: {dedupe: ['react', 'react-dom']}, oxc: {jsx: {runtime: 'automatic'}}, build: {outDir, emptyOutDir: true}};
  if (module) {
    const {id, version, interface_version, frontend_exports, frontend_source} = module, header = '/*onstate:' + JSON.stringify({id, version, interface_version}) + '*/';
    const entry = resolve(dir, project.exports['./' + frontend_source]), shared = json(host);
    const sdkEntry = resolve(host, shared.exports['.']);
    const sdk = new Map([...readFileSync(sdkEntry, 'utf8').matchAll(/export \* as (\w+) from ["'](\.[^"']*)["']/gu)].map(([, key, file]) => [resolve(dirname(sdkEntry), file), key]));
    const names = ['react', 'react-dom/client', 'react/jsx-runtime', 'react/jsx-dev-runtime', 'antd', '@ant-design/icons', 'dayjs'];
    const globals = Object.fromEntries(names.map(key => [key, 'OnStatePlatform.' + key.replace(/^@/u, '').replace(/[-/]/gu, '_')]));
    for (const [key, file] of Object.entries(shared.exports)) if (typeof file === 'string' && sdk.has(resolve(host, file.replace(/\.tsx?$/u, '')))) globals[shared.name + key.slice(1)] = 'OnStatePlatform.' + sdk.get(resolve(host, file.replace(/\.tsx?$/u, '')));
    for (const [key, file] of Object.entries(shared.exports)) {
      if (file === './index.ts') globals[shared.name + key.slice(1)] = 'OnStatePlatform';
    }
    config.plugins = [{name: 'onstate-module', resolveId: id => basename(id) === 'onstate-entry' ? '\0onstate-entry' : undefined,
      load: id => id === '\0onstate-entry' ? 'export {' + frontend_exports.join(',') + '} from ' + JSON.stringify(entry.replaceAll('\\', '/')) + '; export const __onstate=' + JSON.stringify({id: module.id, version, interface_version}) : undefined}];
    config.build.lib = {entry: 'onstate-entry', name: 'OnStateModule', formats: ['iife'], fileName: () => 'module.js', cssFileName: 'module'};
    config.build.rolldownOptions = {external: Object.keys(globals), output: {globals, footer: 'globalThis.OnStateModules[' + JSON.stringify(id) + '] = OnStateModule;'}};
    await vite.build(config);
    for (const name of ['module.js', 'module.css']) { const file = join(outDir, name); writeFileSync(file, header + '\n' + (existsSync(file) ? readFileSync(file, 'utf8') : '')); } return;
  }
  config.build.rolldownOptions = {output: browserOutput()};
  config.resolve.alias = browserPackages.map(name => ({find: name, replacement: join(host, 'node_modules', name)}));
  config.server = {fs: {allow: [host, join(root, 'node/frontend/on'),
    join(root, 'node/frontend/client'), join(root, 'crates/protocol/web')]}};

  const {developmentTLS, qrWasmDefinition, qrNoticePlugin} = await import('../node/frontend/vite.config.ts');
  // 宿主直接使用共享格式化模块，生产与开发都须注入所属语言资源。
  Object.assign(config, {publicDir: false, plugins: [qrNoticePlugin()], define: {__LANGUAGE_CATALOG__: JSON.stringify(readNodeCatalog()), __CITIZEN_QR_WASM__: qrWasmDefinition()}});
  if (action === 'build') return vite.build(config);
  const https = developmentTLS(process.env.ONSTATE_TLS_CERT_FILE, process.env.ONSTATE_TLS_KEY_FILE);
  if (action === 'dev') { const server = await vite.createServer({...config, server: {...config.server, https}}); await server.listen(); return server.printUrls(); }
  (await vite.preview({...config, preview: {https}})).printUrls(); }
const [action, flag, folder] = process.argv.slice(2), selected = flag === '--frontend' ? resolve(folder) : undefined;
const nativeModule = flag === '--module' && action === 'native' ? folder : undefined;
if (flag && !selected && !['onstate','registry','legislation','judicial','citizenpay'].includes(nativeModule)) {
  throw Error('无效链上中国模块编译命令');
}
const work = resolve(process.env.CITIZENCHAIN_WORK_DIR || join(root, 'target/build/onstate')), cargoTarget = join(work, 'cargo-target'), dist = join(work, 'onstate-frontend/dist');
if (!['native', 'build', 'typecheck', 'dev', 'preview'].includes(action) || selected && !selected.startsWith(join(root, 'onstate') + sep)) throw Error('无效链上中国编译命令');
if (selected && (action !== 'build' || selected === host)) await front(selected, action, dist);
else {
  const packages = JSON.parse(cargo(['metadata', '--locked', '--no-deps', '--format-version', '1'], process.env, 'pipe')).packages.filter(p => p.metadata?.onstate).map(p => ({dir: resolve(dirname(p.manifest_path), p.metadata.onstate.frontend), name: p.name, bin: p.targets.find(t => t.kind.includes('bin')).name})).filter(p => (!selected || p.dir === selected) && (!nativeModule || p.bin === (nativeModule === 'onstate' ? nativeModule : `onstate-${nativeModule}`)));
  if (nativeModule && packages.length !== 1) throw Error('未找到指定链上中国模块');
  cargo(['build', '--locked', '--release', ...(process.env.CARGO_NET_OFFLINE === 'true' ? ['--offline'] : []), ...packages.flatMap(p => ['-p', p.name, '--bin', p.bin])], {...process.env, CARGO_TARGET_DIR: cargoTarget, SKIP_WASM_BUILD: '1'});
  for (const p of packages) { const exe = join(cargoTarget, 'release', p.bin + (process.platform === 'win32' ? '.exe' : ''));
    if (p.name === 'onstate') { await front(p.dir, 'build', dist); continue; }
    const module = JSON.parse(execFileSync(exe, ['--describe'], {encoding: 'utf8', timeout: 10000})), dir = join(work, 'onstate-modules', module.id);
    await front(p.dir, 'build', join(dir, 'frontend'), module); cpSync(exe, join(dir, basename(exe))); }
}
