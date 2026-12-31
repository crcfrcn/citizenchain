// 回归宪法正文解析与Worker缓存、平台下载以及网站构建装配。 / Run regression checks for constitution-text parsing, Worker caching, platform downloads, and website build assembly.

import {test} from 'node:test';
import assert from 'node:assert/strict';
import {createHash} from 'node:crypto';
import {stripTypeScriptTypes} from 'node:module';
import {mkdtempSync,mkdirSync,cpSync,readFileSync,rmSync,existsSync,readdirSync,writeFileSync,chmodSync} from 'node:fs';
import {join,dirname} from 'node:path';
import {root,whitepaperRoot,displayName,run,platforms,constitutionFiles,constitutionTools,initialVersion,repository,workflow as workflowName} from '../build.mjs';

const workflowPath=process.env.WEBSITE_WORKFLOW||join(root,'../.github/workflows',workflowName);
const platform=Object.keys(platforms)[0];
// 官网宪法使用自己的历史界面；节点 HTML 只提供正文，不执行其脚本或样式。 / The website constitution uses its own original UI; node HTML provides text only, without executing its scripts or styles.
async function constitutionReader(){
 const source=readFileSync(join(root,'frontend/pages/Constitution.tsx'),'utf8');
 const plain=source.slice(source.indexOf('interface ConstitutionClause'),source.indexOf('const chapterAnchor'));
 return import('data:text/javascript;base64,'+Buffer.from(stripTypeScriptTypes(plain+'\nexport {assembleChapters,decodeDocument};')).toString('base64'));
}
test('官网三页及白皮书使用统一的四模块投票术语',()=>{
 const pages=['Home','Technology','Governance'].map(name=>readFileSync(join(root,'frontend/pages',`${name}.tsx`),'utf8'));
 const whitepaper=readFileSync(join(whitepaperRoot,'CitizenChainWhitepaper.md'),'utf8');
 for(const page of pages)assert.match(page,/公民投票/u);
 const [home,technology,governance]=pages;
 assert.match(home,/内部投票、联合投票、立法投票、公民投票统一由链上投票引擎管理/u);
 assert.match(technology,/name: '公民投票',\s*module: 'citizenvote'/u);
 assert.match(technology,/投票引擎包括内部投票、联合投票、立法投票和公民投票四个模块/u);
 assert.match(governance,/tier: '公民投票',\s*name: '公民投票'/u);
 assert.match(whitepaper,/投票引擎由内部投票、联合投票、立法投票和公民投票四个模块组成/u);
 const citizenVote=whitepaper.split('### 5.2.5.公民投票')[1].split('## 5.3.')[0];
 for(const text of [technology,governance,citizenVote]) assert.doesNotMatch(text,/普选|互选|election-vote/u);
});

test('官网宪法章节、节、条与中英正文、不可修改标记完整保留',async()=>{
 const {assembleChapters}=await constitutionReader();
 const article={number:1,title_cn:'第一条',title_en:'Article 1',body_cn:'正文 <原文> & 符号',body_en:'Body <text> & symbols',
  immutable:true,clauses:[{text_cn:'第一款\n第二行',text_en:'Clause one\nsecond line'},{text_cn:'第二款',text_en:null}]};
 const chapters=assembleChapters([
  {kind:'chapter',value:{number:1,title_cn:'第一章 总则',title_en:'Chapter I'}},
  {kind:'section',chapter:1,value:{number:1,title_cn:'第一节',title_en:'Section 1'}},
  {kind:'article',value:article},
  {kind:'section',chapter:1,value:{number:2,title_cn:'第二节',title_en:null}},
  {kind:'article',value:{...article,number:2,immutable:false,clauses:[]}},
  {kind:'chapter',value:{number:2,title_cn:'第二章',title_en:null}},
  {kind:'section',chapter:2,value:{number:1,title_cn:'第一节',title_en:null}},
  {kind:'article',value:{...article,number:3}},
 ]);
 assert.equal(chapters.length,2);assert.equal(chapters[0].sections.length,2);
 assert.deepEqual(chapters[0].sections[0].articles,[article]);
 assert.equal(chapters[0].sections[1].articles[0].immutable,false);
 assert.equal(chapters[1].sections[0].articles[0].number,3);
 assert.equal(chapters[1].sections[0].articles[0].clauses.length,2);
});
test('官网宪法拒绝缺章缺节、重复编号和异常接口，避免静默漏条',async()=>{
 const {assembleChapters,decodeDocument}=await constitutionReader();
 const chapter={kind:'chapter',value:{number:1,title_cn:'章',title_en:null}};
 const section={kind:'section',chapter:1,value:{number:1,title_cn:'节',title_en:null}};
 const article={kind:'article',value:{number:1,title_cn:'条',title_en:null,body_cn:'正文',body_en:null,immutable:false,clauses:[]}};
 for(const blocks of [[],[section],[chapter,article],[chapter,chapter],[chapter,{...section,chapter:2}],
  [chapter,section,article,article],[{...chapter,value:{...chapter.value,number:0}}]]){
  assert.throws(()=>assembleChapters(blocks),/宪法/u);
 }
 for(const value of [null,{}, {html:'',blake2_256:'0x'+'1'.repeat(64),source:'legislation-raw'},
  {html:'<html/>',blake2_256:'broken',source:'legislation-raw'},
  {html:'<html/>',blake2_256:'0x'+'1'.repeat(64),source:'other'}])assert.throws(()=>decodeDocument(value),/宪法/u);
});
test('官网宪法恢复原目录及返回顶部，样式限定官网且正文仍由现有接口提供',()=>{
 const source=readFileSync(join(root,'frontend/pages/Constitution.tsx'),'utf8');
 assert.match(source,/fetch\('\/constitution\/data'/u);
 assert.match(source,/new DOMParser\(\)\.parseFromString/u);
 assert.match(source,/aria-label="公民宪法目录"/u);
 assert.match(source,/aria-expanded=\{chapterOpen\}/u);assert.match(source,/aria-expanded=\{sectionOpen\}/u);
 assert.match(source,/setOpenKeys\(new Set\(\[`c\$\{document\.chapters\[0\]\.number\}`\]\)\)/u);
 assert.match(source,/href=\{`#\$\{articleAnchor\(article\.number\)\}`\}/u);
 assert.match(source,/window\.scrollTo\(\{ top: 0, behavior: 'smooth' \}\)/u);
 assert.match(source,/不可修改条款 · Immutable/u);assert.match(source,/versionLabel\?\.cn/u);
 assert.doesNotMatch(source,/<iframe|srcDoc=|dangerouslySetInnerHTML/u);
 const stylesheet=readFileSync(join(root,'frontend/index.css'),'utf8').replace(/\/\*[\s\S]*?\*\//gu,'');
 const versionRule=stylesheet.search(/\.constitution-version\s*\{/u);
 assert.ok(versionRule>=0);
 const css=stylesheet.slice(stylesheet.lastIndexOf('}',versionRule)+1);
 const selectors=[...css.matchAll(/(?:^|\})\s*([^{}]+)\{/gu)].map(match=>match[1].trim());
 assert.ok(selectors.length>=8);
 for(const selector of selectors)for(const item of selector.split(','))assert.ok(item.trim().startsWith('.constitution-page '),item);
 assert.match(css,/font-size: clamp\(22px, 3vw, 32px\)/u);
 assert.match(css,/font-size: clamp\(18px, 2\.2vw, 24px\)/u);
});
test('公民链下载按所选平台取最新正式包',async()=>{
 const source=readFileSync(join(root,'frontend/components/DownloadButton.tsx'),'utf8');
 // 只装载组件中的下载逻辑，Node 回归无需启动 React 或下载安装包。 / Load only component download logic; Node regression tests require neither React startup nor package downloads.
 const resolver=source.slice(source.indexOf('export type CitizenChainPlatform'),source.indexOf('interface DownloadButtonProps'));
 const script=stripTypeScriptTypes(resolver+'\nexport {resolveCitizenChainDownload};');
 const {resolveCitizenChainDownload}=await import('data:text/javascript;base64,'+Buffer.from(script).toString('base64'));
 function release(stem,extension,version,published_at){
  const tag_name=`公民链·${stem}·v${version}`,name=`citizenchain-${stem}-v${version}.${extension}`;
  return {tag_name,published_at,draft:false,prerelease:false,assets:[{name,state:'uploaded',
   browser_download_url:`https://github.com/crcfrcn/citizenchain/releases/download/${encodeURIComponent(tag_name)}/${name}`}]};
 }
 const targets=[['macos','macOS','zip'],['windows','Windows','exe'],['linux-arm','LinuxARM','deb'],['linux-amd','LinuxAMD','deb']];
 const latest=targets.map(([,stem,extension])=>release(stem,extension,'1.0.2','2026-11-01'));
 const older=release('macOS','zip','1.0.1','2026-10-01');
 const preview={...release('macOS','zip','1.0.3','2026-11-02'),prerelease:true};
 const draft={...release('macOS','zip','1.0.4','2026-11-03'),draft:true};
 const list=[preview,draft,older,...latest];
 for(const [index,[target]] of targets.entries()){
  let calls=0;
  const url=await resolveCitizenChainDownload(target,async endpoint=>{
   calls++;
   assert.equal(endpoint,'https://api.github.com/repos/crcfrcn/citizenchain/releases?per_page=100&page=1');
   return Response.json(list);
  });
  assert.equal(calls,1);
  assert.equal(url,latest[index].assets[0].browser_download_url);
 }
 await assert.rejects(resolveCitizenChainDownload('macos',async()=>Response.json([
  older,{...latest[0],assets:[]},
 ])),/最新正式版的安装包不可用/u);
 await assert.rejects(resolveCitizenChainDownload('macos',async()=>Response.json([
  release('macOS','dmg','1.0.2','2026-11-01'),
 ])),/最新正式版的安装包不可用/u);
});
if(process.env.CONSTITUTION_OUTPUT)test('宪法 Worker 使用实际 Wasm 为多台电脑共享正文',async t=>{
 const dist=process.env.CONSTITUTION_OUTPUT;
 assert.deepEqual(JSON.parse(readFileSync(join(dist,'_routes.json'))),{version:1,include:['/constitution/data'],exclude:[]});
 const wasm=readFileSync(join(dist,'_worker.js/index_bg.wasm')).toString('base64');
 const entry=readFileSync(join(dist,'_worker.js/index.js'),'utf8').replace(
  'import constitutionWasm from "./index_bg.wasm";',
  `const constitutionWasm=new WebAssembly.Module(Uint8Array.from(atob('${wasm}'),char=>char.charCodeAt(0)));`);
 const {default:worker}=await import('data:text/javascript;base64,'+Buffer.from(entry).toString('base64'));
 const records=new Map(),calls={get:0,put:0,origin:0};
 let now=2_000_000,upstreamStatus=200;
 t.mock.method(Date,'now',()=>now);
 const scheduler=Object.getOwnPropertyDescriptor(globalThis,'scheduler');
 Object.defineProperty(globalThis,'scheduler',{configurable:true,value:{async wait(delay){now+=delay;}}});
 t.after(()=>{if(scheduler)Object.defineProperty(globalThis,'scheduler',scheduler);else delete globalThis.scheduler;});
 const digest='0x'+'1'.repeat(64),body={html:'<h1>宪法</h1>',blake2_256:digest,source:'legislation-raw'};
 t.mock.method(globalThis,'fetch',async request=>{
  calls.origin++;
  assert.equal(request.url,'https://chain.crcfrcn.com/');
  assert.equal(request.method,'POST');
  assert.equal(request.redirect,'manual');
  assert.equal(request.headers.get('cf-access-client-id'),'fixture-client');
  assert.equal(request.headers.get('cf-access-client-secret'),'fixture-token');
  assert.deepEqual(await request.json(),[
   {jsonrpc:'2.0',id:1,method:'chain_getBlockHash',params:[0]},
   {jsonrpc:'2.0',id:2,method:'constitution_getDocument',params:[]}]);
  if(upstreamStatus!==200)return new Response(null,{status:upstreamStatus,headers:{location:'https://example.test/'}});
  return Response.json([{jsonrpc:'2.0',id:2,result:body},{jsonrpc:'2.0',id:1,result:digest}]);
 });
 const env={CHAIN_GENESISHASH:digest,CFACCESS_CLIENTID:'fixture-client',CHAIN_SECRET:'fixture-token',
  ASSETS:{async fetch(){return new Response('asset');}},
  CACHE:{
   async get(key){
    calls.get++;assert.equal(key,'constitution');
    const current=records.get(key);
    return current?{etag:current.etag,size:current.bytes.length,uploaded:current.uploaded,body:new Response(current.bytes).body}:null;
   },
   async put(key,bytes,{onlyIf}){
    calls.put++;assert.equal(key,'constitution');
    const current=records.get(key);
    if(onlyIf.etagDoesNotMatch==='*'?current:onlyIf.etagMatches!==current?.etag)return null;
    if(current&&now-current.uploaded.getTime()<1000)throw Error('R2 429');
    const row={etag:createHash('sha256').update(bytes).digest('hex'),bytes:Uint8Array.from(bytes),uploaded:new Date(now)};
    records.set(key,row);
    return {etag:row.etag};
   },
  }};
 const url='https://www.crcfrcn.com/constitution/data';
 const fetch=(ip,options={})=>worker.fetch(new Request(options.url??url,{
  method:options.method??'GET',headers:ip?{'cf-connecting-ip':ip}:undefined}),env);
 assert.equal(await (await fetch(undefined,{url:'https://www.crcfrcn.com/about'})).text(),'asset');
 assert.equal((await fetch('192.0.2.1',{method:'POST'})).status,405);
 assert.equal((await fetch('192.0.2.1',{url:url+'?x=1'})).status,404);
 assert.deepEqual(calls,{get:0,put:0,origin:0});
 const [one,two]=await Promise.all([fetch('192.0.2.1'),fetch('192.0.2.1')]);
 assert.ok(one.ok||two.ok);
 for(const reply of [one,two]){
  if(reply.ok){
   assert.equal(reply.headers.get('cache-control'),'private, max-age=86400');
   assert.deepEqual(await reply.json(),{cached_at:now,...body});
  }else{
   assert.equal(reply.status,503);
   assert.equal(reply.headers.get('retry-after'),'2');
  }
 }
 assert.equal(calls.origin,1);
 assert.equal(records.size,1);
 const firstEtag=records.get('constitution').etag;
 const before={...calls};
 now+=1000;
 for(const ip of ['192.0.2.1','192.0.2.2']){
  const cached=await fetch(ip);
  assert.equal(cached.status,200);
  assert.equal(cached.headers.get('cache-control'),'private, max-age=86399');
  assert.deepEqual(await cached.json(),{cached_at:now-1000,...body});
 }
 assert.deepEqual(calls,{...before,get:before.get+2});
 now+=86_398_999;
 assert.equal((await fetch('192.0.2.1')).headers.get('cache-control'),'private, max-age=0');
 now++;
 assert.equal((await fetch('192.0.2.2')).status,200);
 assert.equal(calls.origin,2);
 assert.notEqual(records.get('constitution').etag,firstEtag);
 now+=86_400_000;
 upstreamStatus=502;
 assert.equal((await fetch('192.0.2.2')).status,503);
 upstreamStatus=200;
 const duringFailure={...calls};
 assert.equal((await fetch('192.0.2.1')).status,503);
 now+=29_999;
 assert.equal((await fetch('192.0.2.2')).status,503);
 assert.deepEqual(calls,{...duringFailure,get:duringFailure.get+2});
 now++;
 assert.equal((await fetch('192.0.2.2')).status,200);
 assert.equal(calls.origin,4);
 now+=86_400_000;
 upstreamStatus=302;
 assert.equal((await fetch('192.0.2.1')).status,503);
 assert.equal(calls.origin,5);
});
if(process.env.PAGES_BUNDLE)test('宪法 Worker 在 Wrangler 装配的 Pages 包中运行',async t=>{
 const dist=process.env.CONSTITUTION_OUTPUT;
 const bytes=readFileSync(process.env.PAGES_BUNDLE);
 const boundary=bytes.toString('ascii',2,bytes.indexOf('\r\n'));
 const parts=await new Response(bytes,{headers:{'content-type':'multipart/form-data; boundary='+boundary}}).formData();
 const {main_module:entry}=JSON.parse(parts.get('metadata'));
 const wasm=[...parts.keys()].find(name=>name.endsWith('.wasm'));
 const contents=Buffer.from(await parts.get(wasm).arrayBuffer());
 assert.deepEqual(contents,readFileSync(join(dist,'_worker.js/index_bg.wasm')));
 // 运行上传包内原样的 JS 和 Wasm，R2 与静态资产在本轮现场隔离。 / Execute unmodified JS and Wasm from the uploaded package, isolating R2 and static assets in this run's workspace.
 const {Miniflare}=await import('miniflare');
 const index=readFileSync(join(dist,'index.html'),'utf8');
 const digest='0x'+'1'.repeat(64),body={html:'<h1>宪法</h1>',blake2_256:digest,source:'legislation-raw'};
 let origin=0;
 const runtime=new Miniflare({host:'127.0.0.1',port:0,cf:false,telemetry:{enabled:false},workers:[{
  config:{
   type:'worker',name:'pages',compatibilityDate:'2026-08-04',
   manifest:{mainModule:entry,modulesRoot:dist,modules:{
    [entry]:{type:'esm',contents:await parts.get(entry).text()},
    [wasm]:{type:'wasm',contents},
   }},
   env:{
    CACHE:{type:'r2',name:'constitution-test'},
    ASSETS:{type:'fetcher',handler:()=>new Response(index)},
    CHAIN_GENESISHASH:{type:'text',value:digest},
    CFACCESS_CLIENTID:{type:'text',value:'fixture-client'},
    CHAIN_SECRET:{type:'text',value:'fixture-token'},
   },
  },
  // 从 HTTP 入口触发真实 R2 的冷缓存和命中，回源只由本轮夹具响应。 / Trigger actual R2 cold-cache and cache-hit paths through HTTP; only current-run fixtures answer origin fetches.
  dev:{outboundService:{type:'fetcher',handler:async request=>{
   origin++;
   assert.equal(request.url,'https://chain.crcfrcn.com/');
   assert.equal(request.method,'POST');
   assert.equal(request.headers.get('cf-access-client-id'),'fixture-client');
   assert.equal(request.headers.get('cf-access-client-secret'),'fixture-token');
   return Response.json([{jsonrpc:'2.0',id:1,result:digest},{jsonrpc:'2.0',id:2,result:body}]);
  }}},
 }]});
 t.after(()=>runtime.dispose());
 const url='https://www.crcfrcn.com/constitution/data';
 const request=(target,method='GET')=>runtime.dispatchFetch(target,{method,signal:AbortSignal.timeout(10_000)});
 const response=await request(url);
 assert.equal(response.status,200);
 assert.match(response.headers.get('content-type'),/^application\/json/u);
 const {cached_at,...document}=await response.json();
 assert.ok(Number.isSafeInteger(cached_at));
 assert.deepEqual(document,body);
 assert.deepEqual(await (await request(url)).json(),{cached_at,...body});
 assert.equal(origin,1);
 assert.equal((await request(url,'POST')).status,405);
 assert.equal(await (await request('https://www.crcfrcn.com/constitution')).text(),index);
});
test('官网部署凭据只由生产环境交付',async()=>{
 const {describeAction}=await import('../scripts/config.mjs');
 const source=readFileSync(join(root,'scripts/config.mjs'),'utf8');
 assert.doesNotMatch(source,/COLDSIGN_PUBLICKEY|CLOUDFLARE_ACCOUNT|PAGES_DEPLOY/u);
 assert.throws(()=>describeAction({flow:'publish',platform:'web'}),/未声明/u);
 const workflow=readFileSync(workflowPath,'utf8');
 const [, deployAndRelease]=workflow.split('\n  deploy:\n');
 const [deploy,releaseAndCleanup]=deployAndRelease.split('\n  release:\n');
 const [release,cleanup]=releaseAndCleanup.split('\n  cleanup:\n');
 assert.doesNotMatch(workflow,/repository_dispatch|website-deploy|\/dispatches/u);
 assert.match(deploy,/needs: \[version, compile\]/u);
 assert.match(deploy,/environment: production/u);
 assert.match(deploy,/PAGES_DEPLOY: .*secrets\.PAGES_DEPLOY/u);
 assert.match(deploy,/actions\/download-artifact[\s\S]+path: .*env\.PRODUCT_WORK/u);
 assert.match(deploy,/steps\.publish\.outcome == 'failure' && '部署失败' \|\| '部署准备失败'/u);
 assert.match(release,/needs: \[version, deploy\]/u);
 assert.match(release,/actions\/download-artifact[\s\S]+创建正式Tag和Release并逐件回读/u);
 assert.match(cleanup,/needs: \[version, compile, deploy, release\]/u);
 assert.match(cleanup,/needs\.deploy\.result == 'success' && needs\.release\.result == 'success'/u);
 assert.match(cleanup,/event=\$GITHUB_EVENT_NAME/u);
});
test('准确名称和版本边界',()=>{
 assert.match(displayName(platform,'1.2.3'),/·v1\.2\.3$/u);
 for(const version of ['1.2','01.2.3','1.2.3\n','1.2.3-beta',null])assert.throws(()=>displayName(platform,version));
 assert.throws(()=>displayName('other','1.2.3'));
});

test('真实子进程非零退出和取消均失败',async()=>{
 await assert.rejects(run(process.execPath,['-e','process.exit(7)']),/执行失败/u);
 const controller=new AbortController(),pending=run(process.execPath,['-e','setInterval(()=>{},1000)'],{signal:controller.signal});setTimeout(()=>controller.abort(),50);await assert.rejects(pending);
});
// 钱包装配和官网内容回归均使用所属产品临时现场，不访问真实凭据或GitHub。 / Wallet assembly and website-content regression checks use the owning product's temporary workspace without actual credentials or GitHub access.
if(platform!=='web'){
 const {materializeInputs}=await import('../build.mjs'),{generatePlatformIcons}=await import('../icons/generate.mjs');
 test('普通平台工程、原锁及官方图标完整交付',t=>{
  const parent=join(root,'target/test');mkdirSync(parent,{recursive:true});const work=mkdtempSync(join(parent,'layout-')),project=join(work,'source-view');mkdirSync(project);t.after(()=>rmSync(work,{recursive:true,force:true}));
  for(const name of ['ios','android','icons','Podfile.lock'])cpSync(join(root,name),join(project,name),{recursive:true});materializeInputs(root,project);
  for(const name of ['ios/Runner.xcodeproj/project.pbxproj','ios/Runner/HardwareSecretvaultPlugin.swift','ios/signer/citizenwallet_signer.podspec','android/app/src/test/kotlin/com/crcfrcn/citizenwallet/HardwareSecretvaultPluginTest.kt'])assert.ok(existsSync(join(project,name)),name);
  assert.ok(readFileSync(join(project,'ios/Podfile.lock')).equals(readFileSync(join(root,'Podfile.lock'))));
  const android=generatePlatformIcons(project,'android'),ios=generatePlatformIcons(project,'ios');assert.equal(readdirSync(android).length,5);assert.ok(existsSync(join(ios,'AppIcon.appiconset/Contents.json')));
  assert.throws(()=>generatePlatformIcons(root,'ios'),/target/u);
 });
}else{
 const {whitepaperContent,httpsOptions}=await import('../build.mjs');
 test('白皮书正文和内嵌图片交付保持',()=>{
  const names=[],result=JSON.parse(whitepaperContent('# 原文\n![图](./assets/icons/one.png)',name=>{names.push(name);return Buffer.from('synthetic');}));assert.deepEqual(names,['one.png']);assert.equal(result.markdown,'# 原文\n![图](data:image/png;base64,c3ludGhldGlj)');
  assert.equal(JSON.parse(whitepaperContent('纯正文',()=>{throw Error('不应读取图片');})).markdown,'纯正文');
 });
 test('官网只消费公民链根白皮书，CI与本机使用同一正文和配图',()=>{
  assert.ok(existsSync(join(whitepaperRoot,'CitizenChainWhitepaper.md')));
  assert.equal(existsSync(join(root,'frontend/whitepaper.md')),false);
  const component=readFileSync(join(root,'frontend/pages/Whitepaper.tsx'),'utf8');
  assert.match(component,/@citizenchain\/CitizenChainWhitepaper\.md\?raw/u);
  assert.match(component,/@citizenchain\/assets\/icons\/whitepaper-\*\.svg/u);
  const workflow=readFileSync(workflowPath,'utf8');
  assert.match(workflow,/github\.repository == 'crcfrcn\/citizenchain'/u);
  assert.doesNotMatch(workflow,/sparse-checkout|whitepaper-source/u);
  for(const name of ['whitepaper-node-diagram.svg','whitepaper-reserve-architecture.svg']){
   assert.ok(existsSync(join(whitepaperRoot,'assets/icons',name)));
   assert.equal(existsSync(join(root,'frontend/assets',name)),false);
  }
 });
 test('清算行模块和节点章节统一使用 offbank',()=>{
  const markdown=readFileSync(join(whitepaperRoot,'CitizenChainWhitepaper.md'),'utf8');
  for(const title of ['5.7.2. offbank','6.5. Offbank']){
   assert.equal(markdown.split('<span class="whitepaper-heading-en">'+title+'</span>').length,2);
  }
 });
 test('实际白皮书目录覆盖公民协议、链上应用、链上中国和公民产品',async()=>{
  const markdown=readFileSync(join(whitepaperRoot,'CitizenChainWhitepaper.md'),'utf8');
  const source=readFileSync(join(root,'frontend/pages/Whitepaper.tsx'),'utf8');
  const functions=source.slice(source.indexOf('function cleanMarkdownText'),source.indexOf('function buildTocTree'));
  const script=stripTypeScriptTypes('const headingSubtitlePattern=/<span class="(whitepaper-title-en|whitepaper-heading-en)">([^<]+)<\\/span>/;\n'+functions+'\nexport {extractHeadings,removeSourceTableOfContents};');
  const {extractHeadings,removeSourceTableOfContents}=await import('data:text/javascript;base64,'+Buffer.from(script).toString('base64'));
  const headings=extractHeadings(removeSourceTableOfContents(markdown));
  assert.equal(new Set(headings.map(row=>row.id)).size,headings.length);
  for(const row of headings){
   const number=/^\d+(?:\.\d+)*/u.exec(row.title)?.[0];
   if(number)assert.equal(/^\d+(?:\.\d+)*/u.exec(row.subtitle)?.[0],number,row.title);
  }
  assert.deepEqual(headings.filter(row=>/^(?:7|8|9)\.\d/u.test(row.title)).map(row=>[row.title,row.subtitle]),[
   ['7.1.简介','7.1. Overview'],['7.2.框架','7.2. Framework'],
   ['7.3.清算银行','7.3. Clearing Bank'],
   ['7.4.个人应用','7.4. Personal App'],['7.5.私权机构','7.5. Private Institutions'],
   ['7.6.途遇餐饮','7.6. Tuyu Food'],['7.7.途遇酒店','7.7. Tuyu Hotel'],
   ['7.8.途遇旅行','7.8. Tuyu Activities'],['7.9.途遇票务','7.9. Tuyu Ticketing'],
   ['7.10.途遇厂家','7.10. Tuyu Factory'],
   ['8.1.简介','8.1. Overview'],['8.2.框架','8.2. Framework'],
   ['8.3.注册局','8.3. registry'],['8.4.立法院','8.4. legislation'],
   ['8.5.司法院','8.5. judicial'],['8.6.公民付','8.6. citizenpay'],
   ['9.1.公民','9.1. CitizenApp'],['9.2.公民钱包','9.2. CitizenWallet'],
   ['9.3.公民服务端','9.3. CitizenServe'],['9.4.公民软件包','9.4. CitizenSDK'],
   ['9.5.途遇','9.5. TuyuLove'],['9.6.途遇工作端','9.6. TuyuWork'],
   ['9.7.途遇司机端','9.7. TuyuDriver'],['9.8.途遇服务端','9.8. Tuyu Serve'],
  ]);
  for(const [number,title] of [['4.4','链上应用'],['4.5','链上中国'],['4.6','以太坊兼容'],
   ['5.2','投票模组'],['5.2.1','投票引擎']]){
   assert.ok(headings.some(row=>row.title===`${number}.${title}`),title);
  }
  // 模块按Cargo包名、分组按目录名核对；发行边界单列政策说明。 / Match modules to Cargo names and groups to directories; list the currency issuance policy separately.
  // 覆盖第5章全部标题，不能只锁定发行模块而漏掉旧实体/投票别名。 / Cover every chapter-5 heading, rather than fixing only issuance modules while missing old entity/voting aliases.
  const chapter5Names={
   '5':'Runtime','5.1':'Genesis','5.2':'vote',
   '5.2.1':'voteengine','5.2.2':'internalvote','5.2.3':'jointvote','5.2.4':'legislatevote','5.2.5':'citizenvote',
   '5.3':'govern','5.3.1':'upgrade','5.3.2':'destroy','5.3.3':'Manage',
   '5.4':'public','5.4.1':'legislation','5.4.2':'election',
   '5.5':'entity','5.5.1':'entitybase','5.5.2':'privateentity','5.5.3':'publicentity',
   '5.6':'issuance','5.6.1':'prbbankissue','5.6.2':'fullnodeissue','5.6.3':'citizenissue',
   '5.6.4':'resolutionissue','5.6.5':'Scope of National Currency Issuance',
   '5.7':'trade','5.7.1':'onchain','5.7.2':'offbank','5.7.3':'multisig',
   '5.7.4':'crosschain','5.7.5':'Citizen Pay',
   '5.8':'other','5.8.1':'identity','5.8.2':'difficulty','5.8.3':'personal',
  };
  assert.deepEqual(headings.filter(row=>/^5\./u.test(row.title)).map(row=>row.subtitle),
   Object.entries(chapter5Names).map(([number,name])=>`${number}. ${name}`));
  assert.equal(headings.find(row=>row.subtitle==='5.3.3. Manage')?.title,'5.3.3.管理模块');
  // 原始正文目录采用无标点锚点，官网另行生成带连字符的标题 ID。
  for(const [chapter,title] of [[4,'技术架构'],[5,'公民协议'],[7,'链上应用'],[8,'链上中国'],[9,'生态应用']]){
   const toc=markdown.split(`  <summary>${chapter}. ${title}</summary>`)[1].split('  </details>')[0];
   const links=[...toc.matchAll(/\]\(#([^)]+)\)/gu)].map(match=>match[1]);
   const content=headings.filter(row=>row.title.startsWith(`${chapter}.`) && /^\d+\.\d/u.test(row.title));
   assert.deepEqual(links,content.map(row=>row.title.replaceAll('.','')));
   for(const link of links.filter(link=>/^(?:4[456]|52(?:投票模组|1投票引擎)|[789]\d)/u.test(link))){
    assert.equal(markdown.split(`<a id="${link}"></a>`).length,2,link);
   }
  }
  assert.doesNotMatch(markdown,/Citizen Protocol|Node Software|Off-Chain Clearing Banks|节点设置页|runtime\/primitives\/cid\/|runtime_upgrade\.rs|non-unanimous|非全票或超期/u);
  for(const title of ['4.2. Runtime','5. Runtime','4.3. Node','6. Node','6.5. Offbank'])assert.ok(headings.some(row=>row.subtitle===title),title);
 });
 test('白皮书旧模块别名不回流，链上中国模块引用与机构名称分别保留',()=>{
  const markdown=readFileSync(join(whitepaperRoot,'CitizenChainWhitepaper.md'),'utf8');
  const stale=['internal-vote','joint-vote','legislation-vote','election-vote','grandpakey-change',
   'private-admins','public-admins','legislation-yuan','personal-manage','private-manage','public-manage',
   'onchain-issuance','pow-difficulty','legislative-vote','legislative-voting module',
   'runtime-upgrade','personal-admins','citizen-identity',
   'admins','personaladmin','privateadmin','publicadmin','personalentity'];
  for(const name of stale)assert.ok(!markdown.includes(name),`旧模块名称残留：${name}`);
  assert.doesNotMatch(markdown,/公民\s*SDK|Citizen\s+SDK/iu);
  assert.match(markdown,/^## 8\.3\.注册局<br><span class="whitepaper-heading-en">8\.3\. registry<\/span>$/mu);
  for(const name of ['legislation','judicial','private-institution']){
   assert.ok(markdown.includes(`The ${name} module`),`正文模块引用缺失：${name}`);
  }
  const onstate=markdown.split('## 4.5.链上中国')[1].split('## 4.6.')[0];
  assert.ok(onstate.includes('registry, legislation, judicial, and Citizen Pay modules'));
  const citizenpay=markdown.split('## 8.6.公民付')[1].split('# 9. 生态应用')[0];
  assert.match(citizenpay,/固定账户收款码/);
  assert.match(citizenpay,/普通转账只改变余额/);
  assert.doesNotMatch(markdown,/PaymentIntent|切换清算行|绑定清算行|清算行绑定|clearing-bank binding|清算手续费进入.*公民付账户/u);
  assert.match(markdown,/under section 5\.7\.5\./u);
  assert.doesNotMatch(citizenpay,/收款项目/);
  assert.match(citizenpay,/账户管理员逐笔发起和签署/);
  assert.match(citizenpay,/由 Runtime 结算/);
  for(const name of ['internalvote','jointvote','legislatevote','citizenvote'])assert.ok(markdown.includes(`| ${name} |`));
  // 国家司法院与联邦/市注册局是机构名称，不得被全局替换成软件模块ID。 / National Judicial Yuan and federal/municipal registries are institution names and must not be globally replaced with software-module IDs.
  for(const name of ['National Judicial Yuan','Federal Registry Bureau','City Registries'])assert.ok(markdown.includes(name),name);
 });
 test('全文机构、基金、币种和CID采用统一名称，不回流旧译名',()=>{
  const markdown=readFileSync(join(whitepaperRoot,'CitizenChainWhitepaper.md'),'utf8');
  assert.doesNotMatch(markdown,/\bCitizen\s+Coins?\b|identity\s+identification\s+code|Federal\s+Citizen\s+Safety\s+Fund|\bFederal\s+Registry\b(?!\s+(?:Bureau|Commissioner)\b)/iu);
  assert.ok(markdown.includes('Federal Citizen Security Fund'));
  assert.ok(markdown.includes('Federal Registry Bureau'));
  const rows=markdown.split('\n').filter(line=>line.startsWith('|')).map(line=>line.split('|').map(cell=>cell.trim()));
  assert.equal(rows.find(row=>row[1]==='公民币')?.[2],'GMB');
  assert.equal(rows.find(row=>row[1]==='身份识别码')?.[2],'CID');
  assert.doesNotMatch(markdown,/GMBs\b|GMB are freely exchangeable/u);
 });
 test('基础库及业务模块明确实现边界，正文与目录同步',()=>{
  const markdown=readFileSync(join(whitepaperRoot,'CitizenChainWhitepaper.md'),'utf8');
  for(const [number,title] of [['5.1','创世模块'],['5.2.4','立法投票'],['5.3.3','管理模块'],['5.4.2','公民选举'],['5.5.1','实体基础库'],['5.7.4','跨链交易'],['5.7.5','公民付'],['5.8.3','个人多签'],['8.6','公民付']]){
   assert.ok(markdown.includes(`[${number}. ${title}](#${number.replaceAll('.','')}${title})`));
  }
  const election=markdown.split('### 5.4.2.公民选举')[1].split('## 5.5.')[0];
  assert.match(election,/尚未提供独立业务调用、业务存储或事件/u);
  assert.match(election,/citizenvote/u);
  assert.match(markdown,/地址目录由注册局平台按辖区维护/u);
  assert.doesNotMatch(markdown,/^###+\s+5\.\d+\.\d+\.(?:地址变更|广场与订阅)/mu);
  assert.doesNotMatch(markdown,/^(?:#{2,3} 5\.[^\n]*|\s*\[5\.[^\n]*)协议基础库/mu);
  assert.doesNotMatch(markdown,/^(?:### 5\.\d+\.\d+\.\s*|\s*\[5\.\d+\.\d+\.\s*)(?:量子签名|链上兑换)/mu);
  const crosschain=markdown.split('### 5.7.4.跨链交易')[1].split('### 5.7.5.公民付')[0];
  assert.match(crosschain,/AssetConversion（29号）/u);
  const genesis=markdown.split('## 5.1.创世模块')[1].split('## 5.2.投票模组')[0];
  assert.match(genesis,/`Genesis` 是 Runtime 的 18 号 pallet/u);
  assert.match(genesis,/`runtime\/genesis` 提供全链共用的协议类型和常量/u);
  const entity=markdown.split('## 5.5.实体模组')[1].split('## 5.6.发行模组')[0];
  assert.doesNotMatch(entity,/personal/u);
  assert.match(entity,/不独立保存链上业务状态，也不提供独立交易入口/u);
  const personal=markdown.split('### 5.8.3.个人多签')[1].split('# 6.节点程序')[0];
  assert.match(personal,/不以取得公民 CID 为创建或参与条件/u);
  assert.match(personal,/neither creation nor participation requires a citizen CID/u);
  const issuance=markdown.split('### 5.6.5.国家货币发行边界')[1].split('## 5.7.')[0];
  assert.match(issuance,/链级原生发行业务只发行本国原生货币/u);
  assert.match(issuance,/跨链外来国家货币映射、资金池LP份额及同钱包兑换保留/u);
  assert.match(issuance,/合约发币限制另行设计，现有合约执行能力保持/u);
 });
 test('机构按真实岗位称呼，个人多签统一使用成员',()=>{
  const markdown=readFileSync(join(whitepaperRoot,'CitizenChainWhitepaper.md'),'utf8');
  assert.doesNotMatch(markdown,/省专员|PROVINCE_COMMISSIONER_/u);
  for(const role of ['国家储委会委员','省储委会委员','省储行董事','联邦注册局专员','市注册局专员','系统管理员','账户管理员','首席大法官','次席大法官','护宪大法官'])assert.ok(markdown.includes(role),role);
  const personal=markdown.split('### 5.8.3.个人多签')[1].split('# 6.节点程序')[0];
  assert.match(personal,/个人多签成员|初始成员全签/u);
  assert.doesNotMatch(personal,/管理员|\badministrators?\b/iu);
 });
 test('白皮书四个国家储委会账户与公开协议账户夹具一致',()=>{
  const markdown=readFileSync(join(whitepaperRoot,'CitizenChainWhitepaper.md'),'utf8');
  // 固定公开账户夹具对应 runtime/genesis/country/country_cb.rs；不读取或生成私钥。 / Fixed public-account fixtures correspond to runtime/genesis/country/country_cb.rs; neither read nor generate private keys.
  const accounts=[
   ['国家储委会主账户','7c0c099ee4df10c5bd3f618ddf132b6d15390fa27d2c1369f70aeb6b5f3907e5'],
   ['国家储委会公民付账户','fabe3c11d600221ab4156ebaae3c00c8efae939442f4cd1a764cfdf62461a387'],
   ['安全基金账户','4ac779852c175087c445c35efecfef3ce6e0232702152ea2283f0b5ec3952e53'],
   ['两和基金账户','da5544a52e806f6e5daeba3e2f0be134b218a9c348f2804b7e933deb9ed84e86'],
  ];
  const alphabet='123456789ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnopqrstuvwxyz';
  for(const [label,account] of accounts){
   const address=new RegExp('^'+label+'：(\\w+)$','mu').exec(markdown)?.[1];assert.ok(address,label);
   let value=0n;for(const character of address){const digit=alphabet.indexOf(character);assert.ok(digit>=0);value=value*58n+BigInt(digit);}
   const hex=value.toString(16),bytes=Buffer.from(hex.padStart(hex.length+hex.length%2,'0'),'hex');
   assert.equal(bytes.length,36,label);
   assert.equal(((bytes[0]&63)<<2)|(bytes[1]>>6)|((bytes[1]&63)<<8),2027,label);
   assert.equal(bytes.subarray(2,34).toString('hex'),account,label);
   const checksum=createHash('blake2b512').update(Buffer.concat([Buffer.from([0x53,0x53,0x35,0x38,0x50,0x52,0x45]),bytes.subarray(0,34)])).digest().subarray(0,2);
   assert.ok(checksum.equals(bytes.subarray(34)),label);
  }
 });
 test('发行与销毁英文标题使用实际模块名，重复字段一致',()=>{
  const markdown=readFileSync(join(whitepaperRoot,'CitizenChainWhitepaper.md'),'utf8');
  const groups=[['genesis','3.1'],['Genesis','5.1'],['prbbankissue','3.2','5.6.1'],
   ['fullnodeissue','3.3','5.6.2'],['citizenissue','3.4','5.6.3'],
   ['resolutionissue','3.6','5.6.4'],['destroy','3.7','5.3.2']];
  for(const [name,...numbers] of groups)for(const number of numbers){
   assert.ok(markdown.includes(`class="whitepaper-heading-en">${number}. ${name}</span>`),`${number}: ${name}`);
  }
  assert.doesNotMatch(markdown,/class="whitepaper-heading-en">\d+(?:\.\d+)*\. (?:provincialbank-interest|fullnode-issuance|citizen-issuance|resolution-issuance|resolution-destroy)<\/span>/u);
  // 两和基金由创世配置写入，没有独立发行模块，保留基金名称，不虚构模块标识。 / The Reconciliation Fund is populated by genesis configuration and has no separate issuance module; retain the fund name without inventing a module identifier.
  assert.ok(markdown.includes('class="whitepaper-heading-en">3.5. Reconciliation Fund Issuance</span>'));
 });
 test('实际架构图以双语SVG完整内嵌交付',()=>{
  const markdown=readFileSync(join(whitepaperRoot,'CitizenChainWhitepaper.md'),'utf8'),names=[];
  const delivered=JSON.parse(whitepaperContent(markdown,name=>{names.push(name);return readFileSync(join(whitepaperRoot,'assets','icons',name));})).markdown;
  assert.deepEqual(names,['whitepaper-node-diagram.svg','whitepaper-reserve-architecture.svg']);
  assert.doesNotMatch(delivered,/\.\/assets\/icons\//u);
  for(const match of delivered.matchAll(/data:image\/svg\+xml;base64,([A-Za-z0-9+/=]+)/gu)){
   const svg=Buffer.from(match[1],'base64').toString('utf8');
   assert.match(svg,/<svg[^>]+viewBox=/u);assert.match(svg,/<title[^>]*>.+<\/title>/u);
   assert.match(svg,/国家储委会/u);assert.match(svg,/National Reserve Committee/u);
   assert.doesNotMatch(svg,/公民币区块链|国储会|省储会|<script|<image|href=/u);
  }
 });
 test('HTTPS缺件明确失败，配置不含生成插件',()=>{assert.throws(()=>httpsOptions({}),/HTTPS/u);const source=readFileSync(join(root,'config/vite.config.ts'),'utf8');assert.doesNotMatch(source,/generateBundle|writeFile|whitepaperContent|readFileSync/u);});
}

// 删除中断不能丢失原正式版本的归属；重试继续同一批终态，不重跑业务。 / Interrupted deletion must retain ownership of the original release; retries continue the same terminal-state batch without rerunning business operations.

// 代码职责边界：编译不调用发布入口，发布执行文件不生成归档或测试夹具。 / Code-responsibility boundaries: compilation never calls publication, and publication executables generate neither archives nor test fixtures.
test('构建与发布执行职责分离',()=>{
 const build=readFileSync(join(root,'build.mjs'),'utf8'),publish=readFileSync(join(root,'scripts/publish.mjs'),'utf8');
 assert.doesNotMatch(build,/publish\.mjs/u);
 assert.doesNotMatch(publish,/node:test|function\s+(?:fixture|buildProduct|packageProduct)\b|['"]-czf['"]/u);
 assert.doesNotMatch(publish,/from\s*['"]\.\/build\.mjs['"]/u);
});

// 用Node内置Mock仅模拟本用例的ps查询拒绝，不修改进程权限。 / Use Node built-in Mock only to simulate this test's rejected ps query, without changing process permissions.
test('EPERM保留工具原失败与现场，工具退出零也不能冒充收尾成功',async t=>{
 const childProcess=(await import('node:child_process')).default,spawnSync=childProcess.spawnSync;
 t.mock.method(childProcess,'spawnSync',(command,...args)=>command==='/bin/ps'?{error:Object.assign(Error('synthetic ps permission'),{code:'EPERM'}),status:null,stdout:''}:spawnSync(command,...args));
 for(const code of [7,0])await assert.rejects(run(process.execPath,['-e',`process.stderr.write("synthetic-tool-result");process.exit(${code});`]),error=>{
  assert.equal(error.keepWork,true);assert.equal(error.processId>0,true);assert.equal(error.groupId,error.processId);assert.match(error.message,/EPERM/u);
  if(code){assert.match(error.message,/退出码=7/u);assert.match(error.message,/synthetic-tool-result/u);assert.match(error.cause.message,/退出码=7/u);}
  return true;
 });
});

// 无效快照不得成功；真实后代仍在时必须等它完成，才允许消费结果。 / Invalid snapshots must not succeed; while actual descendants remain, await their completion before consuming results.
test('ps空表和缺少调用进程的结果均保留现场',async t=>{
 const childProcess=(await import('node:child_process')).default;
 for(const stdout of ['', 'invalid', '1 1\n']){
  const mock=t.mock.method(childProcess,'spawnSync',()=>({status:0,stdout}));
  try{await assert.rejects(run(process.execPath,['-e','process.exit(0)']),error=>{assert.equal(error.keepWork,true);assert.match(error.message,/查询结果无效/u);return true;});}finally{mock.mock.restore();}
 }
});
test('真实同组后代完成后才返回工具成功',async t=>{
 const base=join(root,'target/test');mkdirSync(base,{recursive:true});const work=mkdtempSync(join(base,'descendant-')),marker=join(work,'done');t.after(()=>rmSync(work,{recursive:true,force:true}));
 const nested=`setTimeout(()=>{require('node:fs').writeFileSync(${JSON.stringify(marker)},'done');},700);`;
 const source=`require('node:child_process').spawn(process.execPath,['-e',${JSON.stringify(nested)}],{stdio:'ignore'}).unref();`;
 await run(process.execPath,['-e',source]);assert.equal(readFileSync(marker,'utf8'),'done');
});

// 客户端只派发，工作流自己执行GitHub删除，不向控制台索取清理权限。 / The client only dispatches; workflows perform GitHub deletion themselves without requesting console cleanup permissions.

test('官网工作流独立派发和观察',async()=>{
 const {describeAction}=await import('../scripts/config.mjs');
 for(const platform of Object.keys(platforms)){
  assert.deepEqual(describeAction({flow:'release',platform,runID:42}),{repository,workflow:workflowName,ref:'main',inputs:{}});
 }
});

test('官网工作流命名与清理入口保持独立',()=>{
 const source=readFileSync(workflowPath,'utf8');
 assert.match(source,/gh run delete/u);
 assert.match(source,/^run-name: 公民官网·Web·v.*inputs\.version/mu);
});

test('部署的失败回执标明本轮版本、Run 与阶段',async t=>{
 const source=readFileSync(workflowPath,'utf8');
 const script=name=>{
  const after=source.split('      - name: '+name+'\n')[1].split('        run: |\n')[1];
  return after.split(/\n(?= {0,6}\S)/u)[0].trimEnd().split('\n').map(line=>line.slice(10)).join('\n');
 };
 const base=join(root,'target/test');
 mkdirSync(base,{recursive:true});const work=mkdtempSync(join(base,'deploy-summary-'));
 t.after(()=>rmSync(work,{recursive:true,force:true}));
 const summary=join(work,'summary');
 const env={GITHUB_STEP_SUMMARY:summary,
  PRODUCT_VERSION:'1.0.21',GITHUB_RUN_ID:'42',GITHUB_RUN_ATTEMPT:'1',GITHUB_REPOSITORY:repository};
 const check=(command,extra={})=>run('/bin/bash',['-c',command],{env:{...env,...extra}});
 const deploy=source.split('      - name: 部署官网\n')[1].match(/^        run: (.+)$/mu)[1];
 assert.equal(deploy,'node scripts/publish.mjs');
 await check('node(){ return 0; }\n'+deploy);
 await assert.rejects(check('node(){ return 1; }\n'+deploy),/执行失败/u);
 for(const stage of ['部署失败','部署准备失败']){
  await check(script('记录部署失败回执'),{DEPLOY_STAGE:stage});
  assert.ok(readFileSync(summary,'utf8').includes('## 官网'+stage));
 }
 assert.match(readFileSync(summary,'utf8'),/官网部署准备失败\n\n- 版本：1\.0\.21\n- Run：42/u);
});

test('Web 完整流程保留最近成功与失败',async t=>{
 const source=readFileSync(workflowPath,'utf8');
 const step=source.split('      - name: 保留本平台成功失败记录\n')[1];
 const script=step.split('        run: |\n')[1].trimEnd().split('\n').map(line=>line.slice(10)).join('\n');
 const parent=join(root,'target/test');
 mkdirSync(parent,{recursive:true});
 const work=mkdtempSync(join(parent,'records-'));
 t.after(()=>rmSync(work,{recursive:true,force:true}));
 const shell=String.raw`
gh() {
 if [[ "$1" == api ]]; then
  [[ "$4" == "repos/crcfrcn/citizenchain/actions/workflows/website.yml/runs?branch=main&event=$GITHUB_EVENT_NAME&per_page=100" ]] || return 1
  printf '%s\n' "$RUNS"
 else
  [[ "$1 $2" == 'run delete' ]] || return 1
  printf '%s\n' "$3"
 fi
}
`;
 const rows=[
  {id:1,run_number:1,status:'completed',conclusion:'success'},
  {id:2,run_number:2,status:'completed',conclusion:'failure'},
  {id:3,run_number:3,status:'completed',conclusion:'success'},
  {id:4,run_number:4,status:'completed',conclusion:'failure'},
  {id:5,run_number:5,status:'in_progress',conclusion:null},
  {id:6,run_number:6,status:'queued',conclusion:null}
 ];
 const verify=async(result,removed)=>{
  const output=await run('/bin/bash',['-c',shell+script],{capture:true,env:{
   GITHUB_EVENT_NAME:'workflow_dispatch',GITHUB_REPOSITORY:repository,GITHUB_WORKFLOW_REF:repository+'/.github/workflows/'+workflowName+'@refs/heads/main',
   GITHUB_RUN_ID:'5',RUNNER_TEMP:work,RESULT:result,RUNS:JSON.stringify([{workflow_runs:rows}])
  }});
  assert.deepEqual(output.split('\n'),removed);
 };
 await verify('success',['2','1','3']);
 await verify('failure',['2','4','1']);
});

test('派发和版本作业共用成功产物版本并精确递增补丁号',async()=>{
 const {nextVersion}=await import('../scripts/config.mjs');
 const workflow=readFileSync(workflowPath,'utf8');
 const job=workflow.split('jobs:\n  version:\n')[1].split('\n  compile:')[0];
 assert.match(job,/nextVersion\(/u);
 assert.match(job,/version!==process\.env\.DISPATCH_VERSION/u);
 const request=(id,names)=>async input=>{
  const url=new URL(input);
  assert.equal(url.origin,'https://api.github.com');
  if(url.pathname==='/repos/'+repository+'/actions/workflows/'+workflowName+'/runs'){
   assert.equal(url.searchParams.get('status'),'success');
   return Response.json({workflow_runs:id?[{id}]:[]});
  }
  assert.equal(url.pathname,'/repos/'+repository+'/actions/runs/'+id+'/artifacts');
  return Response.json({artifacts:names.map(name=>({name}))});
 };
 const version=(id,names)=>nextVersion({request:request(id,names)});
 assert.equal(await version(null,[]),initialVersion);
 assert.equal(initialVersion,'1.0.21');
 assert.equal(await version(42,['other','公民官网·Web·v1.2.999']),'1.2.1000');
 assert.equal(await version(42,['公民官网·Web·v1.2.9007199254740999']),'1.2.9007199254741000');
 await assert.rejects(version(42,['other']),/缺失或不唯一/u);
 await assert.rejects(version(42,['公民官网·Web·v1.2.3','公民官网·Web·v1.2.4']),/缺失或不唯一/u);
 await assert.rejects(nextVersion({request:async()=>new Response(null,{status:403})}),/查询失败/u);
});

// 执行工作流原脚本，以命令桩区分缓存命中、缺件和下载失败。 / Execute the original workflow script with command stubs distinguishing cache hits, missing components, and download failure.
test('宪法自动化复用锁定工具并补齐冷缓存',async t=>{
 const workflow=readFileSync(workflowPath,'utf8');
 const script=workflow.split('      - name: 准备锁定的宪法工具\n')[1].split('        run: |\n')[1]
  .split('      - name: 真实代码回归与严格分析\n')[0].split('\n').map(line=>line.slice(10)).join('\n');
 const parent=join(root,'target/test');mkdirSync(parent,{recursive:true});
 const work=mkdtempSync(join(parent,'constitution-tools-'));t.after(()=>rmSync(work,{recursive:true,force:true}));
 const trace=join(work,'trace'),output=join(work,'env'),{rust,bindgen}=constitutionTools;
 const mock=[
  'rustup() { case "$1 $2" in "run "*) [ "$MODE" = warm ];; "target list") echo wasm32-unknown-unknown;; *) echo "$*" >> "$TRACE";; esac; }',
  'wasm-bindgen() { if [ "$MODE" = warm ]; then echo "wasm-bindgen $BINDGEN_VERSION"; else echo "wasm-bindgen 0.0.0"; fi; }',
  'cargo() { echo "$*" >> "$TRACE"; [ "$3" = --locked ] && { [ "$4" != --offline ] || [ "$MODE" = warm ]; }; }',
  'curl() { echo "$*" >> "$TRACE"; [ "$MODE" != failed ]; }',
  'tar() { cat >/dev/null; echo "extract" >> "$TRACE"; }'
 ].join('\n');
 const fetch=`+${rust} fetch --locked`,manifest='--manifest-path constitution/Cargo.toml';
 for(const mode of ['warm','cold','failed']){
  writeFileSync(trace,'');writeFileSync(output,'');
  const prepare=run('/bin/bash',['-c',mock+'\n'+script],{cwd:work,env:{
   MODE:mode,TRACE:trace,GITHUB_WORKSPACE:work,GITHUB_ENV:output,RUST_VERSION:rust,BINDGEN_VERSION:bindgen
  }});
  if(mode==='failed')await assert.rejects(prepare);else await prepare;
  const calls=readFileSync(trace,'utf8').trim().split('\n');
  if(mode==='warm'){
   assert.deepEqual(calls,[`${fetch} --offline ${manifest}`]);
   assert.equal(readFileSync(output,'utf8'),'WASM_BINDGEN=wasm-bindgen\n');
  }else{
   assert.equal(calls[0],`toolchain install ${rust} --profile minimal --target wasm32-unknown-unknown`);
   assert.ok(calls[1].endsWith(`/${bindgen}/wasm-bindgen-${bindgen}-aarch64-apple-darwin.tar.gz`));
   assert.deepEqual(calls.slice(2),mode==='cold'?['extract',`${fetch} --offline ${manifest}`,`${fetch} ${manifest}`]:['extract']);
   assert.equal(readFileSync(output,'utf8'),mode==='cold'?`WASM_BINDGEN=${work}/website/target/cache/worker/bin/wasm-bindgen\n`:'');
  }
 }
});

// 执行工作流原脚本与真实归档入口；gh只模拟本轮远端回执，所有文件归产品target现场。 / Execute the original workflow script and actual archive entry point; gh mocks only current-run remote receipts, and all files belong to the product target workspace.
test('ASCII正式附件与中文标签逐件回读，附件损坏和SHA错配均失败并撤回本轮候选',async t=>{
 const workflow=readFileSync(workflowPath,'utf8');
 const block=workflow.split('      - name: 创建正式Tag和Release并逐件回读\n')[1].split('      - name: 清理本轮现场\n')[0];
 const script=block.slice(block.indexOf('        run: |\n')+'        run: |\n'.length).split('\n').map(line=>line.startsWith('          ')?line.slice(10):line).join('\n');
 for(const mode of ['success','missing','corrupt','target','tag']){
  const parent=join(root,'target/test');mkdirSync(parent,{recursive:true});const work=mkdtempSync(join(parent,'release-readback-'));t.after(()=>rmSync(work,{recursive:true,force:true}));
  mkdirSync(join(work,'source-view'));mkdirSync(join(work,'dist'));
  writeFileSync(join(work,'source-view/package.json'),JSON.stringify({version:'0.0.0',devDependencies:{vite:'8',wrangler:'4'}}));
  writeFileSync(join(work,'source-view/package-lock.json'),JSON.stringify({version:'0.0.0',packages:{'':{version:'0.0.0'}}}));
  writeFileSync(join(work,'dist/index.html'),'<html>synthetic</html>');
  for(const member of constitutionFiles){
   const file=join(work,'dist',member);mkdirSync(dirname(file),{recursive:true});writeFileSync(file,'synthetic');
  }
  const env={PRODUCT_WORK:work,PRODUCT_VERSION:'1.0.12',GITHUB_REPOSITORY:repository,GITHUB_SHA:'a'.repeat(40),GITHUB_RUN_ID:'42',GITHUB_RUN_ATTEMPT:'1',MOCK_MODE:mode};
  // 子进程走真实CLI；Node测试上下文不应阻止该合成归档入口执行。 / Child processes use the actual CLI; Node test context must not prevent this synthetic archive entry point from executing.
  await run(process.execPath,[join(root,'build.mjs'),'package','web'],{env:{...env,NODE_TEST_CONTEXT:''},capture:true});
  assert.deepEqual(readdirSync(join(work,'artifact')).sort(),['citizenweb-web-v1.0.12.json','citizenweb-web-v1.0.12.sha256','citizenweb-web-v1.0.12.tgz']);
  const state=join(work,'state.json');writeFileSync(state,JSON.stringify({tag:false,deleted:false}));
  writeFileSync(join(work,'gh'),'#!'+process.execPath+'\n'+String.raw`
import {readFileSync,writeFileSync,copyFileSync,readdirSync} from 'node:fs';
import {join,basename} from 'node:path';
import assert from 'node:assert/strict';
import {createHash} from 'node:crypto';
const args=process.argv.slice(2),env=process.env,file=join(env.PRODUCT_WORK,'state.json'),state=JSON.parse(readFileSync(file));
const option=name=>args[args.indexOf(name)+1],reply=value=>process.stdout.write(JSON.stringify(value));
if(args[0]==='api'){
 if(option('--method')==='POST'){assert.equal(option('-f'),'ref=refs/tags/公民官网·Web·v1.0.12');assert.ok(args.includes('sha='+env.GITHUB_SHA));state.tag=true;reply({});}
 else if(option('--method')==='DELETE'){state.tag=false;reply({});}
 else if(args[1].includes('/releases/tags/'))reply(state.release);
 else if(args[1].includes('/git/ref/tags/'))reply({object:{type:'commit',sha:env.MOCK_MODE==='tag'?'b'.repeat(40):env.GITHUB_SHA}});
 else throw Error('unexpected API');
}else if(args[0]==='release'){
 if(args[1]==='create'){
  assert.equal(args[2],'公民官网·Web·v1.0.12');
  const files=args.slice(3,args.indexOf('--repo'));assert.equal(files.length,3);
  for(const spec of files){const [path,label]=spec.split('#');assert.match(basename(path),/^citizenweb-web-v1\.0\.12\.(?:tgz|json|sha256)$/u);assert.equal(label,args[2]+'.'+path.split('.').at(-1));}
  state.release={name:args[2],tag_name:args[2],target_commitish:env.MOCK_MODE==='target'?'main':option('--target'),draft:true,prerelease:false,assets:files.map(spec=>({name:basename(spec.split('#')[0]),label:spec.split('#')[1]})),body:readFileSync(option('--notes-file'),'utf8')};
 }else if(args[1]==='download'){
  const names=readdirSync(join(env.PRODUCT_WORK,'artifact'));
  for(const name of names){if(env.MOCK_MODE==='missing'&&name.endsWith('.json'))continue;const path=join(option('--dir'),name);copyFileSync(join(env.PRODUCT_WORK,'artifact',name),path);if(env.MOCK_MODE==='corrupt'&&name.endsWith('.tgz'))writeFileSync(path,'synthetic damage');}
 }else if(args[1]==='edit'){state.release.draft=false;}
 else if(args[1]==='view')reply({body:state.release.body});
 else if(args[1]==='delete'){state.deleted=true;state.tag=false;}
 else throw Error('unexpected release command');
}else throw Error('unexpected gh command');
writeFileSync(file,JSON.stringify(state));
`);chmodSync(join(work,'gh'),0o700);
  const execute=()=>run('/bin/bash',['-c',script],{env:{...env,PATH:work+':'+process.env.PATH},capture:true});
  if(mode==='success')await execute();else await assert.rejects(execute());
  const result=JSON.parse(readFileSync(state));assert.equal(result.deleted,mode!=='success');assert.equal(result.tag,mode==='success');
  if(mode==='success'){assert.equal(result.release.target_commitish,env.GITHUB_SHA);assert.equal(result.release.draft,false);}
 }
});
