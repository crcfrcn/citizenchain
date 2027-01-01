// 个人与私权入口使用应用自己的锁定依赖。整包及商业登录使用同一套私权前端工具。
import {ok} from 'node:assert/strict';
import {execFileSync, spawnSync} from 'node:child_process';
import {createHash} from 'node:crypto';
import {cpSync, existsSync, lstatSync, mkdirSync, mkdtempSync, readFileSync, readdirSync, realpathSync, rmSync, symlinkSync, writeFileSync} from 'node:fs';
import {homedir} from 'node:os';
import {browserOutput, moduleIds, moduleRelease, product} from '../../../scripts/config.mjs';
import { readBuildNodeCatalog } from '../../../crates/language/src/prepare.mjs';
import { createRequire } from 'node:module';
import {basename, delimiter, dirname, isAbsolute, join, resolve, sep} from 'node:path';
import { pathToFileURL } from 'node:url';
const root = resolve(import.meta.dirname, '../../..');
const moduleRoot = pathToFileURL(root + sep);
const foodNpmLock = join(root,'onapp/tuyufood/ury.lock.json');
const readJson = path => JSON.parse(readFileSync(path,'utf8'));

export function deliversModule(id, base = moduleRoot) {
  const {group} = moduleRelease(id);
  if (group !== 'onapp' || id === group) return true;
  const manifest = readFileSync(new URL('onapp/src/Cargo.toml',base),'utf8');
  const features = manifest.split(/^\[/mu).find(section => section.startsWith('features]'));
  const bundled = /^all[ \t]*=[ \t]*(\[[^\r\n]*\])[ \t]*\r?$/mu.exec(features ?? '')?.[1];
  ok(bundled,'链上应用整包特性声明无效');
  return JSON.parse(bundled).includes(id)
    && lstatSync(new URL('onapp/' + id + '/build.mjs',base),{throwIfNoEntry:false})?.isFile() === true;
}

export function requireModuleDelivery(id) {
  ok(deliversModule(id),'模块缺少可交付的后端或构建配方：' + id);
}

function applicationModules() {
  return moduleIds.filter(id => moduleRelease(id).group === 'onapp' && id !== 'onapp' && deliversModule(id));
}

export function frontendLocks(id) {
  if (id === 'onapp') return [];
  const owner = ['personal','offbank'].includes(id) ? id : 'private';
  return ['crates/protocol/web/package-lock.json',`onapp/${owner}/frontend/package-lock.json`];
}

export function requireDesktopApplications(platform,catalog) {
  const allowed = applicationModules();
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

export function checkFoodDependencies({tools = join(homedir(),'tataku'),input = join(tools,'sources/tuyufood')} = {}) {
  ok(isAbsolute(tools) && isAbsolute(input),'餐饮工具与依赖输入路径必须为绝对路径');
  const lock = readJson(join(root,'onapp/src/sources.lock.json'));
  const node = join(tools,'bin/node'), python = join(tools,'bin/python3'), yarn = join(tools,'yarn/lib/cli.js');
  const postgres = join(tools,'libraries','postgresql-' + product.tools.postgres,'bin/postgres');
  const npm = existsSync(node) ? join(dirname(realpathSync(node)),'../lib/node_modules/npm/bin/npm-cli.js') : null;
  const cache = {npm:join(input,'npm'),yarn:join(input,'yarn'),wheels:join(input,'wheels')}, missing = [];
  for (const [name,path,args,version] of [
    ['Node',node,['--version'],'v' + product.tools.node],
    ['Python',python,['-I','-B','--version'],'Python ' + lock.python],
    ['Yarn',node,[yarn,'--version'],lock.yarn],
    ['PostgreSQL',postgres,['--version'],'postgres (PostgreSQL) ' + product.tools.postgres],
  ]) {
    const result = existsSync(path) && spawnSync(path,args,{encoding:'utf8',timeout:3000});
    if (result?.status !== 0 || result.stdout.trim() !== version) missing.push({name,version,path:name === 'Yarn' ? yarn : path});
  }
  if (!npm || !existsSync(npm)) missing.push({name:'npm',path:npm});
  if (!existsSync(sandbox)) missing.push({name:'macOS 离线执行沙箱',path:sandbox});

  const sources = Object.fromEntries(Object.entries({
    ...lock.apps,'frappe-ui':lock.frappeUi,...lock.pythonSources,
  }).map(([name,pin]) => {
    const path = join(input,name + '.git');
    const args = ['-C',path];
    const origin = existsSync(path) && spawnSync(git,[...args,'config','--get','remote.origin.url'],
      {encoding:'utf8',env:offlineGit});
    const commit = origin?.status === 0 && origin.stdout.trim() === pin.repository
      && spawnSync(git,[...args,'cat-file','-t',pin.commit],{encoding:'utf8',env:offlineGit});
    if (commit?.status !== 0 || commit.stdout.trim() !== 'commit') missing.push({name,...pin,path});
    return [name,{path,...pin}];
  }));
  const yarnCache = join(cache.yarn,'v6');
  const air = `https://codeload.github.com/frappe/air-datepicker/tar.gz/${lock.airDatepicker.commit}`;
  const airCached = existsSync(yarnCache) && readdirSync(yarnCache).some(name => {
    if (!name.startsWith('npm-air-datepicker-')) return false;
    const path = join(yarnCache,name,'node_modules/air-datepicker/.yarn-metadata.json');
    if (!existsSync(path)) return false;
    const {remote,manifest} = readJson(path);
    return [remote?.reference,manifest?._remote?.reference].includes(air);
  });
  if (!airCached) missing.push({name:'air-datepicker',...lock.airDatepicker,path:yarnCache});
  const wheelFiles = existsSync(cache.wheels) ? readdirSync(cache.wheels) : [];
  for (const [name,version] of Object.entries(lock.pythonWheels)) {
    const stem = name.replaceAll('-','_') + '-' + version + '-';
    if (!wheelFiles.some(file => file.startsWith(stem) && file.endsWith('-none-any.whl'))) {
      missing.push({name,version,path:cache.wheels});
    }
  }
  const packages = Object.entries(readJson(foodNpmLock).packages).filter(([,entry]) =>
    entry.integrity && supportsTarget(entry.os,'darwin') && supportsTarget(entry.cpu,'arm64'));
  for (const [name,entry] of packages) {
    if (!npmCached(cache.npm,entry.integrity)) missing.push({name,version:entry.version,source:entry.resolved,path:cache.npm});
  }
  return {lock,sources,node,python,npm,yarn,sandbox,cache,missing,npmPackages:packages.length};
}

export function withFoodSources({lock,sources,sandbox,node}, consume) {
  let work = root;
  for (const name of ['target','build','tuyufood-deps']) {
    work = join(work,name);
    if (!existsSync(work)) mkdirSync(work);
    ok(lstatSync(work).isDirectory() && realpathSync(work) === work,'餐饮依赖现场必须为真实目录');
  }
  const stage = mkdtempSync(join(work,'prepare-'));
  try {
    const policy = `(version 1)(allow default)(deny network*)(deny file-write*)(allow file-write* (subpath ${JSON.stringify(stage)})(literal "/dev/null"))`;
    const run = (cmd,args,cwd = stage,extra = {}) => execFileSync(sandbox,['-p',policy,cmd,...args],{
      cwd,encoding:'utf8',maxBuffer:16 * 1024 * 1024,stdio:['ignore','pipe','inherit'],
      env:{...process.env,...extra,PATH:[dirname(node),process.env.PATH ?? ''].join(delimiter),
        TMPDIR:stage,PIP_NO_INDEX:'1',COREPACK_ENABLE_NETWORK:'0',npm_config_offline:'true'},
    });
    const extract = (name,destination) => {
      const pin = sources[name], archive = join(stage,name + '.tar');
      mkdirSync(destination,{recursive:true});
      run(git,['-C',pin.path,'archive','--format=tar','--output=' + archive,pin.commit],stage,offlineGit);
      run('/usr/bin/tar',['-xf',archive,'-C',destination]);
      rmSync(archive);
    };
    const bench = join(stage,'bench'), apps = Object.keys(lock.apps);
    for (const name of apps) extract(name,join(bench,'apps',name));
    const hrms = sources.hrms;
    const gitlink = run(git,['-C',hrms.path,'ls-tree',hrms.commit,'--','frappe-ui'],stage,offlineGit).trim();
    ok(gitlink === `160000 commit ${lock.frappeUi.commit}\tfrappe-ui`,'HRMS 的 Frappe UI 提交与锁不一致');
    extract('frappe-ui',join(bench,'apps/hrms/frappe-ui'));
    const yarnLock = readFileSync(join(bench,'apps/frappe/yarn.lock'),'utf8');
    ok(yarnLock.includes(`https://codeload.github.com/frappe/air-datepicker/tar.gz/${lock.airDatepicker.commit}`),
      'Frappe 的 air-datepicker 提交与锁不一致');
    for (const name of Object.keys(lock.pythonSources)) extract(name,join(stage,name));
    return consume({bench,stage,apps,run});
  } finally {
    rmSync(stage,{recursive:true,force:true});
  }
}

export function prepareFoodPython({bench,stage,apps,run},{cache,lock,python}) {
  const appPaths = apps.map(app => join(bench,'apps',app)), packages = join(stage,'site-packages');
  const requirements = JSON.parse(run(python,['-I','-B','-c',
    'import json, pathlib, sys, tomllib; print(json.dumps([d for a in sys.argv[1:] for d in tomllib.loads((pathlib.Path(a)/"pyproject.toml").read_text())["project"].get("dependencies", [])]))',
    ...appPaths]));
  const pythonPaths = [packages,...appPaths], wheels = [];
  for (const requirement of new Set(requirements)) {
    if (requirement.startsWith('mysqlclient==')) continue; // 餐饮运行件使用 PostgreSQL。
    const source = /^(pypika|gunicorn) @ (git\+https:\/\/[^ ]+)$/iu.exec(requirement);
    if (!source) {
      ok(!/@|:\/\//u.test(requirement),'餐饮依赖含未锁定的直接来源');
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
  run(python,['-B','-S','-c','import frappe.app, erpnext, hrms, ury, psycopg2, pypika, gunicorn'],
    join(bench,'sites'),{PYTHONPATH:pythonPaths.join(delimiter),TUYU_POSTGRES_ONLY:'1',PYTHONNOUSERSITE:'1'});
}

export async function stageApplications({root, node, run, env, local, selected, platform}, source) {
  const allowed = applicationModules();
  const directory = join(root, 'onapp'), catalog = [];
  for (const folder of readdirSync(directory, {withFileTypes:true}).filter(item => item.isDirectory()).map(item => item.name).sort()) {
    if (!allowed.includes(folder) || (selected && selected !== folder)) continue;
    const moduleDir = join(directory,folder), manifest = join(moduleDir,'module.toml'), recipe = join(moduleDir,'build.mjs');
    if (!existsSync(manifest)) continue;
    const module = await import(pathToFileURL(recipe));
    if (!module.enabled(env,local)) continue;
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
    ok(!catalog.some(item => new URL(item.url).origin === url.origin), '应用地址重复');
    run(node,[recipe]);
    mkdirSync(join(source,'icons'),{recursive:true});
    cpSync(join(moduleDir,module.iconSource),join(source,'icons',info.icon));
    catalog.push(info);
  }
  if (selected) ok(catalog.length === 1 && catalog[0].id === selected, '选定模块运行件未产出');
  else requireDesktopApplications(platform,catalog);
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

export function buildFoodFrontend({bench,stage,apps,run},{node,npm,yarn,cache}) {
  const assets=join(bench,'sites/assets'), app=name=>join(bench,'apps',name);
  const config=join(bench,'sites/common_site_config.json'), yarnCache=join(stage,'yarn'), npmCache=join(stage,'npm');
  mkdirSync(assets,{recursive:true});
  writeFileSync(join(bench,'sites/apps.txt'),apps.join('\n')+'\n');
  writeFileSync(config,'{"webserver_port":8000}\n');
  mkdirSync(yarnCache);
  run('/bin/cp',['-cR',join(cache.yarn,'v6'),join(yarnCache,'v6')]);
  for (const directory of [app('frappe'),app('erpnext'),app('erpnext/banking'),app('hrms'),
    app('hrms/frappe-ui'),app('hrms/frontend'),app('hrms/roster')]) {
    ok(existsSync(join(directory,'yarn.lock')), '缺少上游 Yarn 锁：' + directory);
    run(node,[yarn,'install','--offline','--frozen-lockfile','--ignore-scripts','--non-interactive','--cache-folder',yarnCache],directory);
  }
  for (const id of ['frappe','erpnext','hrms']) symlinkSync(join(app(id),'node_modules'),join(app(id),id,'public/node_modules'),'dir');
  run(node,['esbuild','--apps','frappe,erpnext,hrms','--production'],app('frappe'),{FRAPPE_BENCH_ROOT:bench,FRAPPE_DOCKER_BUILD:'1'});
  for (const id of ['erpnext','hrms']) run(node,[yarn,'run','build'],app(id));

  const ury=join(stage,'ury-build'), pages=new Map([['pos','pos'],['frontend','ury'],['self-order','order']]);
  cpSync(app('ury'),ury,{recursive:true});
  mkdirSync(npmCache);
  run('/bin/cp',['-cR',join(cache.npm,'_cacache'),join(npmCache,'_cacache')]);
  const locked=JSON.parse(readFileSync(foodNpmLock,'utf8'));
  for (const workspace of pages.keys()) {
    const manifest=JSON.parse(readFileSync(join(ury,workspace,'package.json'),'utf8'));
    for (const group of ['dependencies','devDependencies','optionalDependencies','peerDependencies']) {
      for (const [name,spec] of Object.entries(manifest[group]??{})) {
        ok(locked.packages[workspace]?.[group]?.[name]===spec,`URY 历史锁与声明不符：${workspace}/${name}`);
      }
    }
  }
  cpSync(foodNpmLock,join(ury,'package-lock.json'));
  run(node,[npm,'ci','--offline','--ignore-scripts','--no-audit','--no-fund','--cache',npmCache],ury);
  for (const [workspace,page] of pages) {
    run(node,[npm,'run','build','--workspace',workspace,'--offline','--cache',npmCache],ury);
    const frontend=join(ury,'ury/public',page);
    ok(lstatSync(join(frontend,'index.html')).size>0,'缺少 URY 前端入口：'+page);
    cpSync(frontend,join(app('ury'),'ury/public',page),{recursive:true});
    const web=join(app('ury'),'ury/www');
    mkdirSync(web,{recursive:true});
    cpSync(join(frontend,'index.html'),join(web,page+'.html'));
  }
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
  rmSync(config);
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
