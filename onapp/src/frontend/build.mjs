// 个人与私权入口使用应用自己的锁定依赖。整包及商业登录使用同一套私权前端工具。
import {ok} from 'node:assert/strict';
import {execFileSync, spawnSync} from 'node:child_process';
import {createHash, randomBytes} from 'node:crypto';
import {closeSync, cpSync, existsSync, lstatSync, mkdirSync, mkdtempSync, openSync, readFileSync, readdirSync, realpathSync, rmSync, symlinkSync, writeFileSync} from 'node:fs';
import {homedir, tmpdir} from 'node:os';
import {browserOutput, moduleIds, moduleRelease, product} from '../../../scripts/config.mjs';
import { readBuildNodeCatalog } from '../../../crates/language/src/prepare.mjs';
import { createRequire } from 'node:module';
import {basename, delimiter, dirname, isAbsolute, join, resolve, sep} from 'node:path';
import { pathToFileURL } from 'node:url';
const root = resolve(import.meta.dirname, '../../..');
const moduleRoot = pathToFileURL(root + sep);
const foodNpmLock = join(root,'onapp/tuyufood/ury.lock.json');
const sourcesLock = join(root,'onapp/src/sources.lock.json');
const readJson = path => JSON.parse(readFileSync(path,'utf8'));
const uryPages = new Map([['pos','pos'],['frontend','ury'],['self-order','order']]);

function applicationFeatures(base) {
  const manifest = readFileSync(new URL('onapp/src/Cargo.toml',base),'utf8');
  return manifest.split(/^\[/mu).find(section => section.startsWith('features]')) ?? '';
}

function hasRecipe(id,base) {
  return lstatSync(new URL('onapp/' + id + '/build.mjs',base),{throwIfNoEntry:false})?.isFile() === true;
}

export function applicationBundleFeature({platform,local}) {
  return platform === 'macos' && local ? 'all-macos-local' : 'all';
}

export function deliversModule(id, base = moduleRoot, feature = 'all') {
  const {group} = moduleRelease(id);
  if (group !== 'onapp' || id === group) return true;
  const declared = applicationFeatures(base);
  const members = name => {
    const line = declared.split('\n').find(entry => entry.split('=',1)[0].trim() === name);
    ok(line,'链上应用整包特性声明无效：' + name);
    const value = JSON.parse(line.slice(line.indexOf('=') + 1));
    ok(Array.isArray(value),'链上应用整包特性声明无效：' + name);
    return value;
  };
  const bundled = members(feature).flatMap(name => name === 'all' ? members('all') : [name]);
  return bundled.includes(id) && hasRecipe(id,base);
}

export function requireModuleDelivery(id,base = moduleRoot) {
  const {group} = moduleRelease(id);
  if (group !== 'onapp' || id === group) return;
  const features = applicationFeatures(base);
  const feature = features.split('\n').some(line => line.split('=',1)[0].trim() === id && line.includes('='));
  ok(feature && hasRecipe(id,base),'模块缺少可交付的后端或构建配方：' + id);
}

function applicationEntries() {
  return moduleIds.filter(id => moduleRelease(id).group === 'onapp' && id !== 'onapp');
}

function applicationModules(feature,base) {
  return applicationEntries().filter(id => deliversModule(id,base,feature));
}

export function frontendLocks(id) {
  if (id === 'onapp') return [];
  const owner = ['personal','offbank'].includes(id) ? id : 'private';
  return ['crates/protocol/web/package-lock.json',`onapp/${owner}/frontend/package-lock.json`];
}

export function requireDesktopApplications(platform,catalog,{local = false,base = moduleRoot} = {}) {
  const allowed = applicationModules(applicationBundleFeature({platform,local}),base);
  const actual = new Set(catalog.map(({id}) => id));
  const missing = allowed.filter(id => !actual.has(id));
  const extra = [...actual].filter(id => !allowed.includes(id));
  ok(!missing.length,`${platform} 整包缺少链上应用模块：${missing.join('、')}`);
  ok(!extra.length,`${platform} 整包包含未交付模块：${extra.join('、')}`);
}

export function validateResources(resources,{id,title},platform,abi) {
  if (id === 'onapp') return;
  const entries = readJson(join(resources,'modules.json'));
  ok(entries.length === 1 && entries[0].id === id,'链上应用候选包必须只包含指定模块');
  if (id !== 'offbank') {
    ok(lstatSync(join(resources,'frontend/index.html')).size > 0,'链上应用登录页缺失');
    if (['tuyufood','tuyuhotel','tuyufactory'].includes(id)) verifyFrappeRuntime(id,join(resources,'modules',id,'runtime'));
    return;
  }
  const [entry] = entries;
  ok(entry.name === title && entry.url === 'https://offbank.crcfrcn.com' && entry.icon === 'bank.svg',
    '清算银行模块名称、管理域名或图标声明无效');
  const file = (...parts) => {
    let path = resources;
    for (const [index,part] of parts.entries()) {
      path = join(path,part);
      const stat = lstatSync(path);
      ok(index === parts.length - 1 ? stat.isFile() && stat.size > 0 : stat.isDirectory(),
        '清算银行资源缺失或类型错误：' + part);
    }
    return path;
  };
  const frontend = ['modules',id,'frontend'];
  const html = readFileSync(file(...frontend,'index.html'),'utf8');
  ok(html.includes('src="/onapp-assets/assets/workspace.js"'),'清算银行工作台入口未引用独立脚本');
  file(...frontend,'assets','workspace.js');
  const icon = readFileSync(file('icons',entry.icon));
  ok(icon.equals(readFileSync(join(root,'assets/icons/bank.svg'))) && icon.length <= 256 * 1024
    && !/<(?:script|foreignObject|image|use|style)\b|\bon[a-z]+\s*=|href\s*=|url\s*\(/iu.test(icon.toString('utf8')),
    '清算银行图标格式无效');
  const contract = readJson(file('offbank.json'));
  ok(contract.id === id && contract.routing === 'subject' && contract.host === abi && contract.platform === platform
    && /^[0-9a-f]{64}$/u.test(contract.database),'清算银行宿主合同与平台不符');
}

const git = '/usr/bin/git';
const offlineGit = {...process.env,GIT_NO_LAZY_FETCH:'1',GIT_ALLOW_PROTOCOL:'file',GIT_TERMINAL_PROMPT:'0'};
const sandbox = '/usr/bin/sandbox-exec';

function npmCached(cache, integrity) {
  return integrity.split(/\s+/u).some(entry => {
    const match = /^(sha1|sha256|sha384|sha512)-([A-Za-z0-9+/]+=*)(?:\?.*)?$/u.exec(entry);
    if (!match) return false;
    const hash = Buffer.from(match[2],'base64').toString('hex');
    return existsSync(join(cache,'_cacache/content-v2',match[1],hash.slice(0,2),hash.slice(2,4),hash.slice(4)));
  });
}

function supportsTarget(choices = [], target) {
  return !choices.includes('!' + target)
    && (choices.includes('any') || choices.includes(target) || choices.every(value => value.startsWith('!')));
}

function npmPackages(lock) {
  return Object.entries(lock.packages).filter(([,entry]) =>
    entry.integrity && supportsTarget(entry.os,process.platform) && supportsTarget(entry.cpu,process.arch));
}

function airDatepickerReferences({repository,commit}) {
  const gitUrl = repository.replace(/\.git$/u,'');
  return [
    `https://codeload.github.com${new URL(gitUrl).pathname}/tar.gz/${commit}`,
    `git+${gitUrl}#${commit}`,
    `git+${repository}#${commit}`,
  ];
}

function airDatepickerLocked(yarnLock,pin) {
  const references = airDatepickerReferences(pin);
  const entries = yarnLock.split(/\r?\n(?=\S)/u).filter(entry => /^"?air-datepicker@/u.test(entry));
  return entries.length > 0 && entries.every(entry => {
    const resolved = /^  resolved "([^"]+)"\r?$/mu.exec(entry)?.[1];
    return references.includes(resolved);
  });
}

function versionMismatch(binary,args,expected) {
  const result = existsSync(binary) && spawnSync(binary,args,{encoding:'utf8',timeout:3000});
  return result?.status !== 0 || result.stdout.trim() !== expected;
}

function hasKamraAssets(shell,contains) {
  const resources = [...shell.matchAll(/(?:src|href)="\/assets\/kamra\/frontend\/([^"]+)"/gu)].map(([,name])=>name);
  return resources.some(name=>name.endsWith('.js')) && resources.some(name=>name.endsWith('.css'))
    && resources.every(name=>/^[a-zA-Z0-9_.\/-]+$/u.test(name) && !name.startsWith('/')
      && !name.split('/').includes('..') && contains(name));
}

function checkKamraAssets(source,missing) {
  const directory = join(source.path,'kamra/public/frontend');
  const index = join(directory,'index.html');
  const shell = existsSync(index) ? readFileSync(index,'utf8') : '';
  if (!hasKamraAssets(shell,name=>lstatSync(join(directory,name),{throwIfNoEntry:false})?.isFile())) {
    missing.push({name:'Kamra 原版前端成品',commit:source.commit,path:directory});
  }
}

function checkTicketVendor({source,php,cache,missing}) {
  const vendor = join(cache.vendor,'composer/installed.json');
  if (!existsSync(join(cache.vendor,'autoload.php')) || !existsSync(vendor)) {
    missing.push({name:'Hi.Events Composer vendor',path:cache.vendor});
    return;
  }
  const original = JSON.parse(lockedText(source,'backend/composer.lock'));
  const installed = readJson(vendor);
  const packages = new Map((installed.packages ?? installed).map(pkg => [pkg.name,pkg]));
  const reference = pkg => pkg?.source?.reference ?? pkg?.dist?.reference;
  for (const pkg of original.packages) {
    const actual = packages.get(pkg.name);
    if (actual?.version !== pkg.version || reference(actual) !== reference(pkg)) {
      missing.push({name:pkg.name,version:pkg.version,path:cache.vendor});
    }
  }
  if (!existsSync(php)) return;
  const modules = new Set(execFileSync(php,['-n','-m'],{encoding:'utf8'}).trim().toLowerCase().split(/\r?\n/u));
  const requirements = [original.platform,...original.packages.map(pkg => pkg.require ?? {})];
  const extensions = new Set(requirements.flatMap(requirement => Object.keys(requirement ?? {}))
    .filter(name => name.startsWith('ext-')).map(name => name.slice(4)));
  extensions.add('pdo_pgsql');
  for (const name of extensions) {
    if (!modules.has(name)) missing.push({name:'PHP 扩展 ' + name,path:php});
  }
}

function lockedText(source,file) {
  return source.inRepo
    ? readFileSync(join(source.path,file),'utf8')
    : execFileSync(git,['-C',source.path,'show',source.commit+':'+file],{
      encoding:'utf8',env:offlineGit,
    });
}

function checkDependencies(id,{tools = join(homedir(),'tataku'),input = join(tools,'sources',id),
  env = process.env,sourceLock = sourcesLock,npmLock = foodNpmLock,archiveUpstream = false} = {}) {
  const food = id === 'tuyufood';
  const uryCache = food ? env.CITIZENCHAIN_ONAPP_URY_NPM_CACHE : undefined;
  ok([tools,input].every(isAbsolute),'工具和依赖输入路径必须为绝对路径');
  const shared = readJson(sourceLock);
  const module = shared.modules[id];
  ok(module,'未知途遇依赖声明');
  const apps = Object.fromEntries(module.apps.map(name => [name,shared.apps[name]]));
  const frappe = module.apps.includes('frappe');
  const lock = {...shared,apps,pythonWheels:{...shared.pythonWheels,...module.pythonWheels}};
  const sharedInput = join(tools,'sources/tuyufood');
  const common = name => existsSync(join(input,name)) ? join(input,name) : join(sharedInput,name);
  const node = join(tools,'bin/node'), python = join(tools,'bin/python3'), yarn = join(tools,'yarn/lib/cli.js');
  const database = join(tools,'libraries','postgresql-' + product.tools.postgres);
  const postgres = join(database,'bin/postgres'), php = join(tools,'php/bin/php'), pnpm = join(tools,'pnpm/bin/pnpm.cjs');
  const npm = existsSync(node) ? join(dirname(realpathSync(node)),'../lib/node_modules/npm/bin/npm-cli.js') : null;
  const cache = {npm:uryCache ?? join(input,'npm'),
    yarn:frappe ? common('yarn') : join(input,'yarn'),
    wheels:common('wheels'),vendor:join(input,'vendor'),pnpm:join(input,'pnpm')};
  ok(isAbsolute(cache.npm),'npm 缓存路径必须为绝对路径');
  const missing = [], runtimeMissing = [];
  const check = (name,path,binary,args,version) => {
    if (!existsSync(path) || versionMismatch(binary,args,version)) missing.push({name,version,path});
  };
  check('Node',node,node,['--version'],'v' + product.tools.node);
  check('PostgreSQL',postgres,postgres,['--version'],'postgres (PostgreSQL) ' + product.tools.postgres);
  if (frappe) check('Python',python,python,['-I','-B','--version'],'Python ' + lock.python);
  if (frappe || module.php) check('Yarn',yarn,node,[yarn,'--version'],lock.yarn);
  if (module.pnpm) check('pnpm',pnpm,node,[pnpm,'--version'],module.pnpm);
  if (module.php) {
    check('PHP',php,php,['-n','-r','echo PHP_VERSION;'],module.php);
    const cgi = join(tools,'php/bin/php-cgi');
    if (!existsSync(cgi)) missing.push({name:'PHP CGI',version:module.php,path:cgi});
    for (const name of module.postgresExtensions) {
      const extension = join(database,'share/postgresql/extension');
      const suffix = process.platform === 'darwin' ? '.dylib' : '.so';
      for (const path of [join(database,'lib',name + suffix),join(extension,name + '.control')]) {
        if (!existsSync(path)) runtimeMissing.push({name,version:product.tools.postgres,path});
      }
      if (!existsSync(extension) || !readdirSync(extension).some(file=>file.startsWith(name + '--') && file.endsWith('.sql'))) {
        runtimeMissing.push({name,version:product.tools.postgres,path:extension});
      }
    }
  }
  if (food && (!npm || !existsSync(npm))) missing.push({name:'npm',path:npm});
  if (!existsSync(sandbox)) missing.push({name:'macOS 离线执行沙箱',path:sandbox});

  const pins = {...apps,...(apps.hrms && {'frappe-ui':lock.frappeUi}),...(frappe && lock.pythonSources)};
  const sources = Object.fromEntries(Object.entries(pins).map(([name,pin]) => {
    if (pin.path && !archiveUpstream) {
      const path = resolve(root,pin.path);
      ok(!isAbsolute(pin.path) && path.startsWith(join(root,'onapp')+sep),'仓内上游源码路径无效');
      const available = lstatSync(path,{throwIfNoEntry:false})?.isDirectory() === true && realpathSync(path) === path;
      if (!available) missing.push({name,...pin,path});
      return [name,{...pin,path,available,inRepo:true}];
    }
    const path = common(name + '.git');
    const args = ['-C',path];
    const origin = existsSync(path) && spawnSync(git,[...args,'config','--get','remote.origin.url'],
      {encoding:'utf8',env:offlineGit});
    const commit = origin?.status === 0 && origin.stdout.trim() === pin.repository
      && spawnSync(git,[...args,'cat-file','-t',pin.commit],{encoding:'utf8',env:offlineGit});
    if (commit?.status !== 0 || commit.stdout.trim() !== 'commit') missing.push({name,...pin,path});
    return [name,{...pin,path,available:commit?.status === 0 && commit.stdout.trim() === 'commit'}];
  }));
  const yarnCache = join(cache.yarn,'v6');
  if (sources.frappe?.available) {
    const source = sources.frappe;
    try {
      if (!airDatepickerLocked(lockedText(source,'yarn.lock'),lock.airDatepicker)) {
        missing.push({name:'Frappe 的 air-datepicker 提交与锁不一致',...lock.airDatepicker,path:source.path});
      }
    } catch {
      missing.push({name:'Frappe Yarn 锁',path:source.path,commit:source.commit});
    }
  }
  const air = airDatepickerReferences(lock.airDatepicker);
  const airCached = frappe && existsSync(yarnCache) && readdirSync(yarnCache).some(name => {
    if (!name.startsWith('npm-air-datepicker-')) return false;
    const path = join(yarnCache,name,'node_modules/air-datepicker/.yarn-metadata.json');
    if (!existsSync(path)) return false;
    const {remote,manifest} = readJson(path);
    return [remote,manifest?._remote].some(entry => entry && [
      entry.reference, entry.resolved, `git+${entry.reference?.replace(/^git\+/u,'')}#${entry.hash}`,
    ].some(reference => air.includes(reference)));
  });
  if (frappe && !airCached) missing.push({name:'air-datepicker',...lock.airDatepicker,path:yarnCache});
  if (module.php && !existsSync(yarnCache)) missing.push({name:'票务 Yarn 缓存',path:yarnCache});
  if (module.pnpm && !existsSync(cache.pnpm)) missing.push({name:'Voyant pnpm 缓存',path:cache.pnpm});
  const wheelFiles = frappe && existsSync(cache.wheels) ? readdirSync(cache.wheels) : [];
  for (const [name,version] of Object.entries(frappe ? lock.pythonWheels : {})) {
    const stem = name.replaceAll('-','_') + '-' + version + '-';
    if (!wheelFiles.some(file => file.startsWith(stem) && file.endsWith('-none-any.whl'))) {
      missing.push({name,version,path:cache.wheels});
    }
  }
  const npmInput = food ? readJson(npmLock) : null;
  if (sources.ury?.available) {
    for (const workspace of uryPages.keys()) {
      const manifest = readJson(join(sources.ury.path,workspace,'package.json'));
      for (const group of ['dependencies','devDependencies','optionalDependencies','peerDependencies']) {
        for (const [name,spec] of Object.entries(manifest[group]??{})) {
          ok(npmInput.packages[workspace]?.[group]?.[name]===spec,
            'URY npm 锁与固定提交的依赖声明不符：' + workspace + '/' + name + ' (' + npmLock + ')');
        }
      }
    }
  }
  const packages = npmInput ? npmPackages(npmInput) : [];
  if (food && !uryCache && packages.some(([,entry])=>!npmCached(cache.npm,entry.integrity))) {
    const preparedCache = common('ury-beta-npm');
    if (packages.every(([,entry])=>npmCached(preparedCache,entry.integrity))) cache.npm = preparedCache;
  }
  for (const [name,entry] of packages) {
    if (!npmCached(cache.npm,entry.integrity)) {
      missing.push({name,version:entry.version,source:entry.resolved,path:cache.npm});
    }
  }
  if (sources.kamra?.available) checkKamraAssets(sources.kamra,missing);
  if (module.php && sources['hi-events'].available) {
    checkTicketVendor({source:sources['hi-events'],php,cache,missing});
  }
  return {id,lock,sources,node,python,npm,npmLock,yarn,pnpm,php,postgres,sandbox,cache,missing,runtimeMissing,
    npmPackages:packages.length};
}

export function checkFoodDependencies(options) {
  return checkDependencies('tuyufood',options);
}

function withOfflineSources({sources,sandbox,node,yarn}, consume) {
  const archiveGit = execFileSync('/usr/bin/xcrun',['--find','git'],{encoding:'utf8'}).trim();
  const stage = mkdtempSync(join(realpathSync(tmpdir()),'onapp-'));
  try {
    const policy = `(version 1)(allow default)(deny network*)(deny file-write*)(allow file-write* (subpath ${JSON.stringify(stage)})(literal "/dev/null"))`;
    const run = (cmd,args,cwd = stage,extra = {}) => execFileSync(sandbox,['-p',policy,cmd,...args],{
      cwd,encoding:'utf8',maxBuffer:16 * 1024 * 1024,stdio:['ignore','pipe','inherit'],
      env:{...process.env,...extra,PATH:[dirname(node),join(dirname(yarn),'../bin'),'/usr/bin','/bin'].join(delimiter),
        HOME:stage,TMPDIR:stage,PIP_NO_INDEX:'1',COREPACK_ENABLE_NETWORK:'0',npm_config_offline:'true'},
    });
    const extract = (name,destination) => {
      const pin = sources[name];
      if (pin.inRepo) {
        // 在独占现场准备依赖，仓内原件及其原锁保留原样。
        mkdirSync(dirname(destination),{recursive:true});
        run('/bin/cp',['-cR',pin.path,destination]);
        return;
      }
      const archive = join(stage,name + '.tar');
      mkdirSync(destination,{recursive:true});
      run(archiveGit,['-C',pin.path,'archive','--format=tar','--output=' + archive,pin.commit],stage,offlineGit);
      run('/usr/bin/tar',['-xf',archive,'-C',destination]);
      rmSync(archive);
    };
    return consume({stage,run,extract,archiveGit});
  } finally {
    rmSync(stage,{recursive:true,force:true});
  }
}

function withFrappeSources(dependencies, consume) {
  const {lock,sources} = dependencies;
  return withOfflineSources(dependencies, ({stage,run,extract,archiveGit}) => {
    const bench = join(stage,'bench'), apps = Object.keys(lock.apps);
    for (const name of apps) extract(name,join(bench,'apps',name));
    if (sources.hrms) {
      const {path,commit} = sources.hrms;
      const gitlink = run(archiveGit,['-C',path,'ls-tree',commit,'--','frappe-ui'],stage,offlineGit).trim();
      ok(gitlink === `160000 commit ${lock.frappeUi.commit}\tfrappe-ui`,'HRMS 的 Frappe UI 提交与锁不一致');
      extract('frappe-ui',join(bench,'apps/hrms/frappe-ui'));
    }
    const yarnLock = readFileSync(join(bench,'apps/frappe/yarn.lock'),'utf8');
    ok(airDatepickerLocked(yarnLock,lock.airDatepicker),
      'Frappe 的 air-datepicker 提交与锁不一致');
    for (const name of Object.keys(lock.pythonSources)) extract(name,join(stage,name));
    return consume({bench,stage,apps,run});
  });
}

function prepareFrappePython({bench,stage,apps,run},{cache,lock,python},site = false) {
  const appPaths = apps.map(app => join(bench,'apps',app)), packages = join(stage,'site-packages');
  const requirements = JSON.parse(run(python,['-I','-B','-c',
    'import json, pathlib, sys, tomllib; print(json.dumps([d for a in sys.argv[1:] for d in tomllib.loads((pathlib.Path(a)/"pyproject.toml").read_text())["project"].get("dependencies", [])]))',
    ...appPaths]));
  const pythonPaths = [packages,...appPaths], wheels = [];
  for (const requirement of new Set(requirements)) {
    if (requirement.startsWith('mysqlclient==')) continue; // 途遇运行件使用 PostgreSQL。
    const source = /^(pypika|gunicorn) @ (git\+https:\/\/[^ ]+)$/iu.exec(requirement);
    if (!source) {
      ok(!/@|:\/\//u.test(requirement),'途遇依赖含未锁定的直接来源');
      wheels.push(requirement);
      continue;
    }
    const name = source[1].toLowerCase(), pin = lock.pythonSources[name];
    ok(source[2] === `git+${pin.repository.replace(/\.git$/u,'')}@${pin.commit}`,
      'Python 直接依赖与源码锁不一致：' + name);
    pythonPaths.push(join(stage,name));
  }
  for (const [name,version] of Object.entries(lock.pythonWheels)) wheels.push(`${name}==${version}`);
  run(python,['-I','-B','-m','pip','--isolated','--disable-pip-version-check','install',
    '--no-index','--find-links',cache.wheels,'--only-binary=:all:','--no-compile','--target',packages,...wheels]);
  mkdirSync(join(bench,'logs'),{recursive:true});
  mkdirSync(join(bench,'sites'),{recursive:true});
  const imports = site
    ? 'from ury.ury.api.minimal.setup_organization import complete_wizard_setup, get_wizard_status'
    : `import ${['frappe.app',...apps.filter(name=>name!=='frappe'),'psycopg2','pypika','gunicorn'].join(', ')}`;
  run(python,['-B','-S','-c',imports],
    join(bench,'sites'),{PYTHONPATH:pythonPaths.join(delimiter),TUYU_POSTGRES_ONLY:'1',PYTHONNOUSERSITE:'1'});
}

function readApplicationEntry(root, folder) {
    const manifest = join(root,'onapp',folder,'module.toml');
    const info = Object.fromEntries(readFileSync(manifest,'utf8').trim().split(/\r?\n/u).map(line => {
      const entry = /^(id|name|icon|url|version) = ("[^"]+")$/u.exec(line);
      ok(entry, '应用安装声明无效');
      return [entry[1],JSON.parse(entry[2])];
    }));
    delete info.version;
    const url = new URL(info.url);
    ok(info.id === folder && /^[a-z][a-z0-9-]*$/u.test(info.id)
      && info.icon === (folder === 'offbank' ? 'bank.svg' : info.id + '.png') && info.name.trim()
      && url.protocol === 'https:' && url.port === '' && url.pathname === '/' && !url.search && !url.hash
      && !url.username && !url.password, '应用安装声明无效');
    return info;
}

export async function stageApplications({root, node, run, env, local, selected, platform}, source) {
  const base = pathToFileURL(root + sep);
  if (selected) requireModuleDelivery(selected,base);
  const allowed = selected ? [selected] : applicationModules(applicationBundleFeature({platform,local}),base);
  const catalog = [];
  const entries = (selected ? [selected] : applicationEntries()).sort().map(id => readApplicationEntry(root,id));
  ok(new Set(entries.map(({url})=>new URL(url).origin)).size===entries.length, '应用地址重复');
  mkdirSync(join(source,'icons'),{recursive:true});
  for (const info of entries) {
    if (!allowed.includes(info.id)) continue;
    const moduleDir = join(root,'onapp',info.id), recipe = join(moduleDir,'build.mjs');
    const module = await import(pathToFileURL(recipe));
    if (!module.enabled(env,local)) continue;
    run(node,[recipe]);
    cpSync(join(moduleDir,module.iconSource),join(source,'icons',info.icon));
    catalog.push(info);
  }
  if (selected) ok(catalog.length === 1 && catalog[0].id === selected, '选定模块运行件未产出');
  else {
    requireDesktopApplications(platform,catalog,{local,base});
    // 桌面入口和自启偏好读取产品声明，运行清单只记录本包交付的宿主。
    for (const {id,icon} of entries) {
      if (!allowed.includes(id)) cpSync(join(root,'assets/icons',icon),join(source,'icons',icon));
    }
    writeFileSync(join(source,'entries.json'),JSON.stringify(entries)+'\n');
  }
  return catalog;
}

export function writeApplications({target, platform, selected, run, root}, source, catalog) {
  const filename = platform === 'windows' ? 'onapp.exe' : 'onapp';
  const binary = join(target,'release',filename);
  for (const {id} of catalog) {
    try {
      run(binary,['supports-module',id],root,'pipe');
    } catch (cause) {
      throw Error('链上应用构建产物缺少业务后端：' + id,{cause});
    }
  }
  if (!selected) cpSync(binary,join(source,filename));
  writeFileSync(join(source,'modules.json'),JSON.stringify(catalog)+'\n');
  for (const {id} of catalog) {
    const database = createHash('sha256').update(id).digest('hex');
    writeFileSync(join(source,`${id}.json`),JSON.stringify({id,host:2,routing:'subject',database,platform})+'\n');
  }
}

function prepareYarn({stage,run},{node,yarn,cache},directories) {
  const yarnCache = join(stage,'yarn');
  mkdirSync(yarnCache);
  run('/bin/cp',['-cR',join(cache.yarn,'v6'),join(yarnCache,'v6')]);
  for (const directory of directories) {
    ok(existsSync(join(directory,'yarn.lock')), '缺少上游 Yarn 锁：' + directory);
    run(node,[yarn,'install','--offline','--frozen-lockfile','--ignore-scripts','--non-interactive','--cache-folder',yarnCache],directory);
  }
}

function prepareFrappeYarn(workspace, dependencies) {
  const {bench,apps,run} = workspace;
  const {node,yarn} = dependencies;
  const projects = ['frappe'];
  const islands = [];
  if (apps.includes('erpnext')) {
    projects.push('erpnext','erpnext/banking');
    islands.push('erpnext/islands');
  }
  if (apps.includes('hrms')) projects.push('hrms','hrms/frappe-ui','hrms/frontend','hrms/roster');
  projects.push(...islands);
  prepareYarn(workspace,dependencies,projects.map(name=>join(bench,'apps',name)));
  for (const project of islands) run(node,[yarn,'run','postinstall'],join(bench,'apps',project));
}

function buildFrappeFrontend(workspace, dependencies) {
  const {bench,stage,apps,run} = workspace, {node,yarn} = dependencies;
  const assets=join(bench,'sites/assets'), app=name=>join(bench,'apps',name);
  const config=join(bench,'sites/common_site_config.json');
  mkdirSync(assets,{recursive:true});
  writeFileSync(join(bench,'sites/apps.txt'),apps.join('\n')+'\n');
  writeFileSync(config,'{"webserver_port":8000}\n');
  prepareFrappeYarn(workspace,dependencies);
  const framework = apps.filter(id => ['frappe','erpnext','hrms'].includes(id));
  for (const id of framework) {
    symlinkSync(join(app(id),'node_modules'),join(app(id),id,'public/node_modules'),'dir');
  }
  run(node,['esbuild','--apps',framework.join(','),'--production'],app('frappe'),
    {FRAPPE_BENCH_ROOT:bench,FRAPPE_DOCKER_BUILD:'1'});
  for (const id of framework.filter(id=>id!=='frappe')) run(node,[yarn,'run','build'],app(id));
  if (apps.includes('ury')) buildUryFrontend(workspace,dependencies);
  collectFrappeAssets(workspace,assets);
  rmSync(config);
}

function buildUryFrontend({bench,stage,run},{node,npm,npmLock,cache}) {
  const app = name => join(bench,'apps',name), npmCache = join(stage,'npm');
  const ury=join(stage,'ury-build');
  cpSync(app('ury'),ury,{recursive:true});
  mkdirSync(npmCache);
  run('/bin/cp',['-cR',join(cache.npm,'_cacache'),join(npmCache,'_cacache')]);
  cpSync(npmLock,join(ury,'package-lock.json'));
  run(node,[npm,'ci','--offline','--ignore-scripts','--no-audit','--no-fund','--cache',npmCache],ury);
  for (const [workspace,page] of uryPages) {
    run(node,[npm,'run','build','--workspace',workspace,'--offline','--cache',npmCache],ury);
    const frontend=join(ury,'ury/public',page);
    ok(lstatSync(join(frontend,'index.html')).size>0,'缺少 URY 前端入口：'+page);
    cpSync(frontend,join(app('ury'),'ury/public',page),{recursive:true});
    const web=join(app('ury'),'ury/www');
    mkdirSync(web,{recursive:true});
    cpSync(join(frontend,'index.html'),join(web,page+'.html'));
  }
}

function collectFrappeAssets({bench,stage,apps}, assets) {
  const app = name => join(bench,'apps',name);
  for (const id of apps) {
    const from=join(app(id),id,'public'), destination=join(assets,id);
    if (existsSync(from) && (!existsSync(destination) || realpathSync(destination)!==realpathSync(from))) {
      cpSync(from,destination,{recursive:true,dereference:true,force:false,filter:path=>basename(path)!=='node_modules'});
    }
  }
  const index=JSON.parse(readFileSync(join(assets,'assets.json'),'utf8'));
  ok(Object.keys(index).length>0,'Frappe 资产索引为空');
  for (const path of Object.values(index)) {
    ok(typeof path==='string' && /^\/assets\/[a-z]+\/[a-zA-Z0-9_./-]+$/u.test(path)
      && !path.split('/').includes('..'),'Frappe 资产索引无效');
    const file=join(assets,path.slice(8));
    ok(existsSync(file) && realpathSync(file).startsWith(stage+sep),'Frappe 资产缺失或越出临时现场');
  }
}

function verifyFrappeRuntime(id,runtime) {
  const pages = {
    tuyufood:['ury','pos','order'].map(page=>join('bench/apps/ury/ury/www',page + '.html')),
    tuyuhotel:['bench/apps/kamra/kamra/www/kamra.py','bench/sites/assets/kamra/frontend/index.html'],
    tuyufactory:['bench/apps/frappe/frappe/www/desk.html','bench/apps/erpnext/erpnext/hooks.py'],
  }[id];
  for (const path of ['runtime.py','python/bin/python3','bench/sites/apps.txt','bench/sites/assets/assets.json',...pages]) {
    const file = join(runtime,path);
    ok(existsSync(file) && realpathSync(file).startsWith(realpathSync(runtime) + sep) && statIsNonempty(file),
      id + ' 运行件缺少包内资源：' + path);
  }
  const assets = join(runtime,'bench/sites/assets');
  const index = readJson(join(assets,'assets.json'));
  ok(Object.keys(index).length && Object.values(index).every(path =>
    typeof path === 'string' && path.startsWith('/assets/') && !path.split('/').includes('..')
    && existsSync(join(assets,path.slice(8))) && realpathSync(join(assets,path.slice(8))).startsWith(realpathSync(assets) + sep)),
    id + ' 资产索引与成品不符');
  if (id === 'tuyuhotel') {
    const frontend = join(assets,'kamra/frontend');
    const html = readFileSync(join(frontend,'index.html'),'utf8');
    ok(hasKamraAssets(html,name=>{
      const path = join(frontend,name);
      return existsSync(path) && realpathSync(path).startsWith(realpathSync(frontend) + sep) && statIsNonempty(path);
    }), '酒店原版工作台资源不完整');
  }
}

function statIsNonempty(file) {
  const stat = lstatSync(realpathSync(file));
  return stat.isFile() && stat.size > 0;
}

function assembleFrappe({bench,stage}, runtime) {
  mkdirSync(runtime,{recursive:true});
  cpSync(join(root,'onapp/src/runtime.py'),join(runtime,'runtime.py'));
  for (const path of ['apps','sites/assets','sites/apps.txt']) {
    cpSync(join(bench,path),join(runtime,'bench',path),{
      recursive:true,dereference:true,filter:name=>!['node_modules','__pycache__'].includes(basename(name)),
    });
  }
  for (const path of ['site-packages','pypika','gunicorn']) {
    cpSync(join(stage,path),join(runtime,path),{recursive:true});
  }
}

function portablePython(platform,version,env) {
  // 本机解释器可供离线验证。装配时使用按目标架构准备的独立运行件。
  const local = platform === 'macos'
    ? join(env.CITIZENCHAIN_TATAKU ?? join(homedir(),'tataku'),'libraries','python-' + version,'macos-' + process.arch)
    : undefined;
  const input = env.CITIZENCHAIN_ONAPP_PYTHON ?? (local && existsSync(local) ? local : undefined);
  ok(input && isAbsolute(input),'缺少可随包运行的 Python 3.14.3：CITIZENCHAIN_ONAPP_PYTHON');
  const python = join(input,'bin/python3');
  ok(existsSync(python),'Python 运行件缺少 bin/python3');
  const actual = execFileSync(python,['-IB','--version'],{encoding:'utf8'}).trim();
  ok(actual === 'Python ' + version,'Python 运行件与锁定版本不一致');
  if (platform === 'macos') {
    const links = execFileSync('/usr/bin/otool',['-L',python],{encoding:'utf8'});
    ok(!links.split('\n').slice(1).some(line=>/^\s+\/(?!usr\/lib\/|System\/Library\/)/u.test(line)),
      'Python 运行件仍链接构建机动态库');
  }
  return input;
}

export function buildFrappeRuntime(id,env) {
  const platform = env.CITIZENCHAIN_BUILD_PLATFORM;
  ok(platform === 'macos',id + ' 缺少当前目标平台的离线运行闭包：' + platform);
  const work = env.CITIZENCHAIN_WORK_DIR;
  ok(work && resolve(work).startsWith(join(root,'target','build') + sep),'业务装配目录无效');
  const dependencies = checkDependencies(id,{
    tools:env.CITIZENCHAIN_TATAKU,input:env.CITIZENCHAIN_ONAPP_INPUT,env,
    archiveUpstream:id === 'tuyufactory',
  });
  ok(!dependencies.missing.length,id + ' 缺少离线构建依赖：' + JSON.stringify(dependencies.missing));
  const python = portablePython(platform,dependencies.lock.python,env);
  const runtime = join(work,'resources/onapp-bin/modules',id,'runtime');
  withFrappeSources(dependencies,workspace=>{
    prepareFrappePython(workspace,dependencies,id === 'tuyufood');
    buildFrappeFrontend(workspace,dependencies);
    assembleFrappe(workspace,runtime);
  });
  cpSync(python,join(runtime,'python'),{recursive:true,verbatimSymlinks:true});
  verifyFrappeRuntime(id,runtime);
}

function verifyFrappeSite(workspace, dependencies) {
  const {stage} = workspace, {id,postgres,python,sandbox,lock} = dependencies;
  const restaurant = id === 'tuyufood';
  const database = 'fixture_' + id, schema = 'module_' + id;
  const probe = process.env.CITIZENCHAIN_ONAPP_PYTHON
    ? join(portablePython('macos',lock.python,process.env),'bin/python3') : python;
  const pg = dirname(postgres), data = join(stage,'pg'), socket = join(stage,'s');
  const socketFile = JSON.stringify(join(socket,'.s.PGSQL.5432'));
  mkdirSync(socket,{mode:0o700});
  const policy = '(version 1)(allow default)(deny network*)'
    + '(allow network-bind (local unix-socket (literal ' + socketFile + ')))'
    + '(allow network-inbound (local unix-socket (literal ' + socketFile + ')))'
    + '(allow network-outbound (remote unix-socket (literal ' + socketFile + ')))'
    + '(deny file-write*)(allow file-write* (subpath ' + JSON.stringify(stage) + ')(literal "/dev/null"))';
  const env = {HOME:stage,TMPDIR:stage,PATH:[pg,'/usr/bin','/bin'].join(delimiter),
    LC_ALL:'C',PYTHONDONTWRITEBYTECODE:'1',PYTHONNOUSERSITE:'1'};
  const run = (bin,args,input,probe = false) => {
    const trace = join(stage,'site.log');
    const stderr = probe ? openSync(trace,'w',0o600) : 'pipe';
    try {
      return execFileSync(sandbox,['-p',policy,bin,...args],{env,cwd:stage,input,
        encoding:'utf8',maxBuffer:16 * 1024 * 1024,stdio:['pipe','pipe',stderr],
        timeout:probe ? 480_000 : undefined});
    } catch (cause) {
      // 探针只回报程序阶段和失败位置，数据库配置和凭据留在隔离现场。
      const location = (probe ? readFileSync(trace,'utf8') : String(cause.stderr ?? '')).split('\n')
        .find(line=>/^站点运行失败：[a-zA-Z]+ [a-zA-Z0-9_]+\.py:[0-9]+$/u.test(line));
      throw Error(`${basename(bin)} ${location ?? '退出码 ' + (cause.status ?? cause.code)}`);
    } finally {
      if (probe) {
        closeSync(stderr);
        for (const line of readFileSync(trace,'utf8').split('\n')) {
          if (/^(站点计时 (开始|结束) [\w.]+( [\d.]+s)?|缓存计时 [\w.]+ \d+ [\d.]+s|站点校验 [\w.]+ \w+ [\w.]+:\d+ \w+)$/u.test(line)) console.log(line);
        }
      }
    }
  };
  const sql = (db,statement) => run(join(pg,'psql'),['-XAt','-v','ON_ERROR_STOP=1','-h',socket,
    '-U','fixture_admin','-d',db,'-c',statement]).trim();
  const control = (...args) => run(join(pg,'pg_ctl'),['-D',data,...args]);
  const runtime = join(stage,'runtime');
  assembleFrappe(workspace,runtime);
  run(join(pg,'initdb'),['-D',data,'-U','fixture_admin','--auth-local=trust','--auth-host=reject','--no-locale','--encoding=UTF8']);
  try {
    control('-l',join(stage,'postgres.log'),'-o',"-c listen_addresses='' -k " + socket,'-w','-t','15','start');
    ok(sql('postgres',"SELECT current_setting('server_version_num') || ':' || current_setting('listen_addresses')")==='190000:');
    sql('postgres','CREATE ROLE fixture_operator LOGIN');
    sql('postgres','CREATE DATABASE ' + database);
    sql(database,'CREATE SCHEMA ' + schema + ' AUTHORIZATION fixture_operator');
    sql(database,'ALTER ROLE fixture_operator IN DATABASE ' + database + ' SET search_path TO ' + schema + ', pg_catalog');
    const config = {
      module:id,site:'merchant.test',origin:'https://merchant.test',
      database,db_host:socket,db_port:5432,db_user:'fixture_operator',
      schema,data:join(stage,'tenant'),company:restaurant ? 'Fixture Restaurant' : 'Fixture Hotel',
      company_abbr:'URY',country:'China',db_password:randomBytes(24).toString('hex'),
      admin_password:randomBytes(24).toString('hex'),
    };
    for (const phase of ['首次','再次']) {
      const start = Date.now();
      let output;
      try {
        output = run(probe,['-IB',join(runtime,'runtime.py'),'probe'],JSON.stringify(config)+'\n',true);
      } finally {
        console.log('数据库提交／回滚 ' + sql(database,
          "SELECT xact_commit || '/' || xact_rollback FROM pg_stat_database WHERE datname=current_database()"));
      }
      const verified = JSON.parse(output.trim().split('\n').at(-1));
      ok(verified.ready === true,id + ' 原生工作台验收失败');
      console.log(`${phase}${id} 站点核验通过，耗时 ${((Date.now()-start)/1000).toFixed(1)} 秒`);
    }
  } finally {
    if (existsSync(join(data,'postmaster.pid'))) control('-m','fast','-w','-t','20','stop');
  }
}

function prepareVoyant({stage,run,extract},{node,pnpm,cache}) {
  const directory = join(stage,'voyant'), store = join(stage,'pnpm');
  extract('voyant',directory);
  run('/bin/cp',['-cR',cache.pnpm,store]);
  const path = join(directory,'pnpm-lock.yaml'), original = readFileSync(path,'utf8');
  const {overrides} = readJson(join(directory,'package.json')).pnpm ?? {};
  // 上游清单中的 overrides 写入临时冻结输入，原始解析项保持不变。
  if (overrides && !original.includes('\noverrides:\n')) {
    ok(original.includes('\nimporters:\n'),'Voyant 原锁缺少 importer 段');
    const rows = Object.entries(overrides).map(([name,version])=>`  ${JSON.stringify(name)}: ${JSON.stringify(version)}`);
    writeFileSync(path,original.replace('\nimporters:\n',`\noverrides:\n${rows.join('\n')}\n\nimporters:\n`));
  }
  // 工作区名称由原锁及运营模板声明。
  run(node,[pnpm,'--filter','operator...',
    'install','--offline','--frozen-lockfile','--ignore-scripts','--store-dir',store],directory,
    {npm_config_manage_package_manager_versions:'false'});
  return directory;
}

function nativeRuntime(id, env) {
  const platform = env.CITIZENCHAIN_BUILD_PLATFORM;
  const work = env.CITIZENCHAIN_WORK_DIR;
  ok(platform === 'macos', id + ' 缺少目标平台运行闭包：' + platform);
  ok(work && resolve(work).startsWith(join(root, 'target', 'build') + sep), '业务装配目录无效');
  const dependencies = checkDependencies(id, {
    tools:env.CITIZENCHAIN_TATAKU, input:env.CITIZENCHAIN_ONAPP_INPUT, env, archiveUpstream:true,
  });
  ok(!dependencies.missing.length && !dependencies.runtimeMissing.length,
    id + ' 缺少原锁运行依赖：' + JSON.stringify([...dependencies.missing, ...dependencies.runtimeMissing]));
  return { dependencies, output: join(work, 'resources/onapp-bin/modules', id, 'runtime') };
}

export function buildTicketRuntime(env) {
  const {dependencies,output} = nativeRuntime('tuyuticket', env);
  withOfflineSources(dependencies, workspace => {
    const {stage,run,extract} = workspace;
    const source = join(stage,'hi-events');
    extract('hi-events',source);
    const frontend = join(source,'frontend');
    prepareYarn(workspace,dependencies,[frontend]);
    run(dependencies.node,[dependencies.yarn,'run','build'],frontend);
    for (const resource of ['dist/client','dist/server','server.js']) {
      ok(existsSync(join(frontend,resource)),'Hi.Events 前端构建件缺失：' + resource);
    }
    mkdirSync(output,{recursive:true});
    cpSync(join(source,'backend'),join(output,'backend'),{recursive:true});
    cpSync(dependencies.cache.vendor,join(output,'backend/vendor'),{recursive:true});
    cpSync(frontend,join(output,'frontend'),{recursive:true,verbatimSymlinks:true});
    cpSync(dirname(dirname(dependencies.php)),join(output,'php'),{
      recursive:true,verbatimSymlinks:true,
    });
  });
}

export function buildTourRuntime(env) {
  const {dependencies,output} = nativeRuntime('tuyutour', env);
  withOfflineSources(dependencies, workspace => {
    const directory = prepareVoyant(workspace,dependencies);
    const template = join(directory,'templates/operator');
    ok(readJson(join(template,'package.json')).name === 'operator','Voyant 原锁运营模板缺失');
    const destination = join(workspace.stage,'operator-runtime');
    workspace.run(dependencies.node,[dependencies.pnpm,'run','build:tuyu'],template,{
      TUYU_VOYANT_OUTPUT_DIR:destination,npm_config_manage_package_manager_versions:'false',
    });
    for (const resource of ['server/index.mjs','migration/migrate.mjs','migrations/meta/_journal.json']) {
      ok(statIsNonempty(join(destination,resource)),'Voyant 运行件缺失：' + resource);
    }
    mkdirSync(dirname(output),{recursive:true});
    cpSync(destination,output,{recursive:true});
    cpSync(realpathSync(dependencies.node),join(output,'node'));
  });
}

function prepareDependencies(dependencies, site) {
  const {id,lock} = dependencies;
  if (lock.apps.frappe) {
    withFrappeSources(dependencies,workspace=>{
      prepareFrappePython(workspace,dependencies,site && id === 'tuyufood');
      if (id === 'tuyufood' || site) {
        buildFrappeFrontend(workspace,dependencies);
        if (site) verifyFrappeSite(workspace,dependencies);
        return;
      }
      prepareFrappeYarn(workspace,dependencies);
    });
    return;
  }
  withOfflineSources(dependencies,workspace=>{
    if (lock.apps.voyant) {
      prepareVoyant(workspace,dependencies);
      return;
    }
    const directory = join(workspace.stage,'hi-events');
    workspace.extract('hi-events',directory);
    prepareYarn(workspace,dependencies,[join(directory,'frontend')]);
  });
}

export function onappCommand([action,platform,id,input,extra]) {
  const modules = readJson(sourcesLock).modules;
  ok(extra === undefined && platform === 'macos' && Object.hasOwn(modules,id)
      && (['check','prepare'].includes(action) || action === 'site' && ['tuyufood','tuyuhotel'].includes(id)
        || action === 'test' && id === 'tuyufood'),
    '用法：node scripts/onapp.mjs <check|prepare> macos <途遇模块> [离线依赖目录]。餐饮和酒店支持 site，餐饮另支持 test。');
  const plan = product.platforms[platform];
  ok(process.platform === plan.host && process.arch === plan.arch,'途遇依赖准备必须使用目标平台');
  if (action === 'test') {
    if (input === 'structure') {
      execFileSync(process.execPath,['--test',
        '--test-name-pattern=整包只交付有业务配方|独立模块需要业务特性和配方|途遇餐饮使用仓内上游|链上应用整包、独立模块',
        'onstate/src/tests/structure.mjs'],{cwd:root,stdio:'inherit'});
      return;
    }
    if (input === 'frontend') {
      execFileSync(process.execPath,['node_modules/vitest/vitest.mjs','run','--config','tests/vitest.ts',
        'tests/login.tsx','-t','在自己的登录页'],{cwd:join(root,'node/frontend'),stdio:'inherit'});
      return;
    }
    ok(input === undefined || input === 'scope','未知餐饮测试范围');
    const tests = input === 'scope'
      ? ['merchant_hosts_keep_wallet_challenges_and_sessions_in_scope','--','--ignored']
      : ['merchant'];
    execFileSync(process.env.CARGO || 'cargo',
      ['--config','config.toml','test','--locked','--offline','-p','onapp','--features','tuyufood','--bin','onapp',...tests],
      {cwd:root,stdio:'inherit',env:{...process.env,CARGO_NET_OFFLINE:'true',SKIP_WASM_BUILD:'1'}});
    return;
  }
  const candidate = action === 'check' ? process.env.CITIZENCHAIN_ONAPP_SOURCE_LOCK : undefined;
  const npmLock = action === 'check' && id === 'tuyufood' ? process.env.CITIZENCHAIN_ONAPP_URY_LOCK : undefined;
  if (candidate !== undefined || npmLock !== undefined) {
    ok(candidate && isAbsolute(candidate) && (id !== 'tuyufood' || npmLock && isAbsolute(npmLock)),
      '候选复查必须使用绝对来源锁路径；餐饮同时指定候选 npm 锁');
    const official = readJson(sourcesLock).airDatepicker;
    const air = readJson(candidate).airDatepicker;
    ok(air?.repository===official.repository && air.commit===official.commit,
      '候选复查的 air-datepicker 必须使用原锁来源和提交');
  }
  const dependencies = checkDependencies(id,{input,sourceLock:candidate,npmLock,
    archiveUpstream:!candidate && ['tuyuticket','tuyutour','tuyufactory'].includes(id)});
  const {lock,npmPackages,missing,runtimeMissing} = dependencies;
  console.log(JSON.stringify({id,apps:Object.keys(lock.apps),npmPackages,missing:[...missing,...runtimeMissing]},null,2));
  if (missing.length || runtimeMissing.length) process.exitCode = 1;
  if (missing.length || action === 'check') return;
  prepareDependencies(dependencies,action === 'site');
  console.log(`${id} 离线依赖准备完成${runtimeMissing.length ? '，仍缺上述运行依赖' : ''}`);
}

if (import.meta.main) {
  const { qrNoticePlugin, qrWasmDefinition } = await import('../../../node/frontend/vite.config.ts');
  const owner = process.env.CITIZENCHAIN_ONAPP_MODULE === 'personal' ? 'personal' : 'private';
  const sharedDirectory = join(root, 'onapp', owner, 'frontend');
  const sharedManifest = join(sharedDirectory, 'package.json');
  const shared = createRequire(sharedManifest);
  const { build } = await import(pathToFileURL(shared.resolve('vite')).href);
  const dependencies = ['react', 'react-dom', 'antd', 'dayjs', '@ant-design/icons', '@noble/hashes', '@citizenchain/protocol'].map(name => {
    const path = join(sharedDirectory, 'node_modules', name);
    return { find: name, replacement: path };
  });

  const work = process.env.CITIZENCHAIN_WORK_DIR;
  if (!work || !resolve(work).startsWith(join(root, 'target') + sep)) throw Error('链上应用前端输出目录无效');
  await build({
    configFile: false,
    root: import.meta.dirname,
    base: '/onapp-assets/',
    publicDir: false,
    plugins: [qrNoticePlugin()],
    resolve: { alias: dependencies, dedupe: ['react', 'react-dom', 'antd'] },
    oxc: { jsx: { runtime: 'automatic' } },
    define: {
      // 所有链上应用入口与桌面节点使用同一语言目录真源。
      __LANGUAGE_CATALOG__: JSON.stringify(readBuildNodeCatalog()),
      __CITIZEN_QR_WASM__: qrWasmDefinition(),
      __ONAPP_PRIVATE__: JSON.stringify(!process.env.CITIZENCHAIN_ONAPP_MODULE || process.env.CITIZENCHAIN_ONAPP_MODULE === 'private'),
      __ONAPP_PERSONAL__: JSON.stringify(!process.env.CITIZENCHAIN_ONAPP_MODULE || process.env.CITIZENCHAIN_ONAPP_MODULE === 'personal'),
    },
    build: { rolldownOptions: { output: browserOutput() }, outDir: join(work, 'resources', 'onapp-bin', 'frontend'), emptyOutDir: true },
  });
}
