// 验证链上中国源码职责布局、模块声明及已替代引用清理。 / Verify the layout of Chinese source code responsibilities, module declaration and replacement reference cleaning on the chain.

import {test} from 'node:test';
import assert from 'node:assert/strict';
import {readFileSync,readdirSync,existsSync,statSync,realpathSync,mkdirSync,mkdtempSync,rmSync,writeFileSync} from 'node:fs';
import {tmpdir} from 'node:os';
import {resolve,dirname,join,relative,isAbsolute,sep} from 'node:path';
import {execFileSync,spawnSync} from 'node:child_process';
import {createRequire} from 'node:module';
import {pathToFileURL} from 'node:url';
import {validateModuleArtifact} from '../../../scripts/build.mjs';
import {buildApplications,checkFoodDependencies,deliversModule,frontendLocks,requireDesktopApplications,requireModuleDelivery,validateResources} from '../../../scripts/onapp.mjs';
import {moduleBuildVersion,describeAction,moduleIds,moduleRelease,moduleVersionCommand,moduleVersionParts,moduleVersionStore,
 cleanWasmRelease,moduleVersionTransition,publishWasmRelease,runtimeUpgrade,verifyModuleReleaseReceipt} from '../../../scripts/config.mjs';

const root=resolve(import.meta.dirname,'../../..');

test('模块版本只随源码和原锁变化，重复构建和恢复相同源码取同号',()=>{
 const checkout=mkdtempSync(join(tmpdir(),'citizenchain-module-version-'));
 const git=(...args)=>execFileSync('git',args,{cwd:checkout,stdio:'pipe'});
 const commit=()=>{git('add','-A');git('-c','user.name=fixture','-c','user.email=fixture@example.org','commit','-qm','fixture');};
 try {
  git('init','-q');
  mkdirSync(join(checkout,'onstate/registry'),{recursive:true});
  const source=join(checkout,'onstate/registry/source.rs');
  writeFileSync(source,'first');writeFileSync(join(checkout,'Cargo.lock'),'locked');commit();
  const version=()=>moduleBuildVersion('registry',{root:checkout,verify:true});
  const first=version();assert.equal(version(),first);
  writeFileSync(join(checkout,'README.md'),'unrelated');commit();assert.equal(version(),first);
  writeFileSync(source,'changed');
  const next=version();assert.notEqual(next,first);assert.equal(version(),next);
  commit();assert.equal(version(),next);
  writeFileSync(source,'first');assert.equal(version(),first);
  const added=join(checkout,'onstate/registry/new source.rs');
  writeFileSync(added,'new');assert.notEqual(version(),first);
  rmSync(added);assert.equal(version(),first);
  rmSync(source);assert.notEqual(version(),first);
  writeFileSync(source,'first');assert.equal(version(),first);
  const applicationVersion=()=>moduleBuildVersion('onapp',{root:checkout,verify:true});
  const applicationFirst=applicationVersion();
  mkdirSync(join(checkout,'onapp/src/frontend'),{recursive:true});
  writeFileSync(join(checkout,'onapp/src/frontend/build.mjs'),'application build');
  assert.notEqual(applicationVersion(),applicationFirst);
  assert.equal(version(),first);
  writeFileSync(join(checkout,'Cargo.lock'),'different');assert.notEqual(version(),first);
  assert.throws(()=>moduleVersionParts('1.0.100'));
 } finally {rmSync(checkout,{recursive:true,force:true});}
});

test('模块发布重试沿用源码版本，失败和并发不分配新号',()=>{
 const id='registry', source='a'.repeat(40), a='cloud-1-1', b='cloud-2-1', version='1.1.0';
 const advance=(state,owner,operation,more={})=>moduleVersionTransition(state,{id,owner,operation,source,version,...more});
 const first=advance(undefined,a,'reserve');
 assert.equal(first.record.version,version);
 assert.throws(()=>advance(first.state,b,'reserve'),/已有候选/);
 const handoff=advance(first.state,a,'handoff');
 assert.throws(()=>advance(handoff.state,a,'release'),/须先核对/);
 const failure=advance(handoff.state,a,'release',{provenFailure:true});
 const retry=advance(failure.state,b,'reserve');
 assert.equal(retry.record.version,version);
 const success=advance(advance(retry.state,b,'handoff').state,b,'confirm');
 assert.equal(success.committed,true);
 assert.equal(success.state.confirmed.length,1);
 assert.equal(advance(success.state,b,'confirm').state,success.state);
});

test('模块发布只交付后继提交和未正式发布的源码版本',()=>{
 const workflow=readFileSync(join(root,'.github/workflows/modules.yml'),'utf8');
 const block=/node --input-type=module <<'JS'\n([\s\S]*?)\n +JS\n/u.exec(workflow)?.[1];
 assert.ok(block);
 const check=block.replace("'./scripts/config.mjs'",JSON.stringify(import.meta.resolve('../../../scripts/config.mjs')));
 const checkout=mkdtempSync(join(tmpdir(),'citizenchain-module-publish-'));
 const git=(...args)=>execFileSync('git',args,{cwd:checkout,encoding:'utf8',stdio:'pipe'}).trim();
 const commit=()=>{
  git('-c','user.name=fixture','-c','user.email=fixture@example.org','commit','-qm','fixture','--allow-empty');
  return git('rev-parse','HEAD');
 };
 try {
  git('init','-q');
  const base=commit(), previous=commit(), next=commit();
  git('checkout','--detach',base);
  writeFileSync(join(checkout,'fork.txt'),'fork');git('add','fork.txt');
  const fork=commit();
  const apply=(source,version='1.0.0')=>{
   const tree='b'.repeat(40), ledger='c'.repeat(40), id='registry';
   const state={id,confirmed:[{source:previous,version:'2.0.0'}],pending:{owner:'cloud-1234-1',source,version,phase:'reserved'}};
   const replies={
    ['/repos/crcfrcn/citizenchain/git/ref/heads/module-versions/'+id]:{object:{sha:ledger}},
    ['/repos/crcfrcn/citizenchain/git/commits/'+ledger]:{tree:{sha:tree},message:'CitizenChain module versions v1\n'+JSON.stringify(state)},
   };
   const sourceCheck='const replies='+JSON.stringify(replies)+'; globalThis.fetch=async url=> { const response=replies[new URL(url).pathname]; if(!response) throw Error("Unexpected GitHub request"); return Response.json(response); };\n'+check;
   return spawnSync(process.execPath,['--input-type=module','-e',sourceCheck],{cwd:checkout,encoding:'utf8',env:{...process.env,
    GITHUB_REPOSITORY:'crcfrcn/citizenchain',GH_TOKEN:'fixture',MODULE_ID:id,MODULE_VERSION:version,GITHUB_SHA:source,GITHUB_RUN_ID:'1234',GITHUB_RUN_ATTEMPT:'1'}});
  };
  const accepted=apply(next);assert.equal(accepted.status,0,accepted.stderr);
  for(const invalid of [base,previous,fork]){
   const rejected=apply(invalid);assert.notEqual(rejected.status,0);assert.match(rejected.stderr,/更新的主线源码提交/u);
  }
  const duplicate=apply(next,'2.0.0');assert.notEqual(duplicate.status,0);assert.match(duplicate.stderr,/已有正式发布/u);
 } finally {rmSync(checkout,{recursive:true,force:true});}
});

test('模块版本远程记录只能快进，同模块争用不影响其他模块',async()=>{
 const main='a'.repeat(40), tree='b'.repeat(40);
 const commits=new Map([[main,{tree:{sha:tree}}]]), heads=new Map([['heads/main',main]]);
 let serial=1, nonFastForward=0;
 const reply=(status,value={})=>({status,value});
 const api=async(path, method='GET',body)=>{
  if (path.startsWith('/git/ref/')) {
   const sha=heads.get(path.slice('/git/ref/'.length));
   return sha?reply(200,{object:{sha}}):reply(404);
  }
  if (path.startsWith('/git/commits/')) {
   const commit=commits.get(path.split('/').at(-1));
   return commit?reply(200,commit):reply(404);
  }
  if (path==='/git/commits' && method==='POST') {
   const sha=(serial++).toString(16).padStart(40,'0');
   commits.set(sha,{...body,tree:{sha:body.tree}});
   return reply(201,{sha});
  }
  if (path==='/git/refs' && method==='POST') {
   const key=body.ref.slice('refs/'.length);
   if(heads.has(key)){nonFastForward++;return reply(422);}
   heads.set(key,body.sha);return reply(201);
  }
  if (path.startsWith('/git/refs/') && method==='PATCH') {
   assert.equal(body.force,false);
   const key=path.slice('/git/refs/'.length);
   if(commits.get(body.sha).parents[0]!==heads.get(key)){nonFastForward++;return reply(422);}
   heads.set(key,body.sha);return reply(200);
  }
  assert.fail('unexpected operation '+path);
 };
 const first=moduleVersionStore(api), second=moduleVersionStore(api);
 const other='cloud-1233-1', cloud='cloud-1234-1';
 const reserve=(id,owner)=>({id,owner,source:main,operation:'reserve',version:'1.0.1'});
 const raced=await Promise.allSettled([first.apply(reserve('registry',other)),second.apply(reserve('registry',cloud)),
   second.apply(reserve('private',cloud))]);
 assert.equal(raced.slice(0,2).filter(result=>result.status==='fulfilled').length,1);
 assert.equal(raced[2].status,'fulfilled');
 assert.ok(nonFastForward>0);
 const winner=(await first.read('registry')).state.pending;
 await first.apply({...reserve('registry',winner.owner),operation:'handoff'});
 const confirm={...reserve('registry',winner.owner),operation:'confirm'};
 await Promise.all([first.apply(confirm),second.apply(confirm)]);
 assert.equal((await first.read('registry')).state.confirmed.length,1);
});

test('模块正式发布补记须由原任务的四平台附件共同证实',async()=>{
 const source='a'.repeat(40), version='1.0.1', id='registry';
 const pending={owner:'cloud-1234-2',version,source,phase:'handoff'};
 const tag='注册局·全平台·v'+version;
 const assets=['macos','windows','linux-arm','linux-amd'].map(target=>({
  target,name:id+'-'+target+'-v'+version+'.tar.gz',size:123,sha256:'a'.repeat(64),
 }));
 const proof={schema:2,interface:2,repository:'crcfrcn/citizenchain',workflow:'.github/workflows/modules.yml',
  module_id:id,tag,version,source_sha:source,run_id:1234,run_attempt:2,assets};
 const release={tag_name:tag,target_commitish:source,draft:false,prerelease:false,
  body:'<!-- automation:'+JSON.stringify(proof)+' -->',
  assets:assets.map(({name,size,sha256})=>({name,size,digest:'sha256:'+sha256}))};
 assert.equal(verifyModuleReleaseReceipt(release,id,pending,source),true);
 assert.equal(verifyModuleReleaseReceipt({...release,draft:true},id,pending,source),false);
 assert.equal(verifyModuleReleaseReceipt({...release,assets:release.assets.slice(1)},id,pending,source),false);
 assert.equal(verifyModuleReleaseReceipt(release,id,{...pending,owner:'cloud-1234-1'},source),false);
 assert.equal(verifyModuleReleaseReceipt(release,id,pending,'c'.repeat(40)),false);
 // 模拟发布完成后回执丢失。下一次结算只补记现有正式版，重复结算无需再写。
 const prefix='CitizenChain module versions v1\n', tree='c'.repeat(40), before='b'.repeat(40), after='d'.repeat(40);
 let head=before, ledger={id,confirmed:[],pending:{...pending,phase:'handoff'}}, pushes=0;
 const fetcher=async(url,{method,body})=>{
  const path=new URL(url).pathname.replace('/repos/crcfrcn/citizenchain','');
  const request=body && JSON.parse(body);
  const reply=(status,value)=>Response.json(value,{status});
  if(path.startsWith('/git/ref/heads/')) return reply(200,{object:{sha:head}});
  if(path==='/git/commits/'+head) return reply(200,{tree:{sha:tree},message:prefix+JSON.stringify(ledger)});
  if(path.startsWith('/releases/tags/')) return reply(200,release);
  if(path.startsWith('/git/ref/tags/')) return reply(200,{object:{type:'commit',sha:source}});
  if(path==='/git/commits' && method==='POST') {
   assert.deepEqual(request.parents,[before]);
   ledger=JSON.parse(request.message.slice(prefix.length));
   return reply(201,{sha:after});
  }
  if(path.startsWith('/git/refs/heads/') && method==='PATCH') {
   pushes++;head=request.sha;return reply(200,{object:{sha:head}});
  }
  assert.fail('actual publication must not be invoked during receipt recovery: '+path);
 };
 const request={id,owner:pending.owner,operation:'settle-cloud',publishDraft:false};
 assert.equal((await moduleVersionCommand(request,'fixture',fetcher)).committed,true);
 assert.equal((await moduleVersionCommand(request,'fixture',fetcher)).committed,true);
 assert.equal(pushes,1);
 assert.equal(ledger.confirmed[0].version,version);
 const rerun=await moduleVersionCommand({id,owner:'cloud-1234-3',operation:'reserve',source},'fixture',fetcher);
 assert.equal(rerun.committed,true);
 assert.equal(rerun.record.version,version);
 assert.equal(pushes,1);
 for(const file of ['macos','windows','linuxarm','linuxamd']){
  const workflow=readFileSync(join(root,'.github/workflows',file+'.yml'),'utf8');
  assert.match(workflow,/MODULE_VERSION: \$\{\{ inputs.version \}\}/u);
  assert.match(workflow,/moduleBuildVersion\(process.env.MODULE_ID, \{verify:true\}\)/u);
 }
});

const wasmTag='公民链·WASM·v18';
const wasmSha='a'.repeat(40);
const wasmProof={
 schema:1,repository:'crcfrcn/citizenchain',product_id:'citizenchain',platform:'wasm',
 workflow:'.github/workflows/wasm.yml',version:'18',tag:wasmTag,source_sha:wasmSha,run_id:42,run_attempt:1,
 runtime:{source_sha:wasmSha,spec_name:'citizenchain',genesis_hash:'0x'+'2'.repeat(64),base_spec_version:17,
  base_transaction_version:17,spec_version:18,transaction_version:18},
 assets:runtimeUpgrade.files.map(name=>({name,size:8,sha256:'c'.repeat(64)})),
};
const wasmRef=sha=>({object:{type:'commit',sha}});
const wasmRelease=(id,tag_name,proof,draft=false)=>({
 id,tag_name,target_commitish:proof.source_sha,draft,prerelease:false,
 body:'<!-- automation:'+JSON.stringify(proof)+' -->',
 assets:proof.assets.map(({name,size,sha256},index)=>({id:id*10+index,name,size,digest:'sha256:'+sha256})),
});

test('WASM 构建前删除同版本旧 Release、附件、草稿和 Tag',async()=>{
 const previous='b'.repeat(40);
 const proof={...wasmProof,source_sha:previous};
 const older={...proof,tag:'公民链·WASM·v17'};
 const rows=[
  wasmRelease(31,wasmTag,proof),
  wasmRelease(32,wasmTag+'-draft-24-1',proof,true),
  wasmRelease(33,wasmTag+'-superseded-draft-33',proof,true),
  wasmRelease(34,older.tag,older),
  wasmRelease(35,older.tag+'-draft-23-1',older,true),
  wasmRelease(36,wasmTag+'-draft-25-1',older,true),
  wasmRelease(37,wasmTag+'-draft-26-1',proof),
 ];
 const releases=new Map(rows.map(row=>[row.id,row]));
 const assets=new Set(rows.flatMap(row=>row.assets.map(asset=>asset.id)));
 const refs=new Map([[wasmTag,wasmRef(previous)],[older.tag,wasmRef(previous)]]);
 const writes=[];
 const checkedAssets=new Set();
 const api={
  listReleases:async()=>[...releases.values()],
  releaseById:async id=>releases.get(id),
  assetById:async id=>{checkedAssets.add(id);return assets.has(id)?{id}:null;},
  readTag:async tag=>refs.get(tag),
  deleteRelease:async id=>{
   writes.push(['release',id]);
   for(const asset of releases.get(id).assets) assets.delete(asset.id);
   releases.delete(id);
  },
  deleteTag:async tag=>{
   assert.deepEqual([...checkedAssets],rows.slice(0,3).flatMap(row=>row.assets.map(asset=>asset.id)));
   writes.push(['tag',tag]);
   refs.delete(tag);
  },
 };
 await cleanWasmRelease(wasmTag,api);
 assert.deepEqual(writes,[['release',31],['release',32],['release',33],['tag',wasmTag]]);
 assert.deepEqual([...releases.values()],rows.slice(3));
 assert.deepEqual([...assets],rows.slice(3).flatMap(row=>row.assets.map(asset=>asset.id)));
 assert.deepEqual([...refs],[[older.tag,wasmRef(previous)]]);
 await cleanWasmRelease(wasmTag,api);
 assert.equal(writes.length,4);
});

test('WASM 旧 Release 删除失败或归属发生变化时阻止构建',async()=>{
 const old=wasmRelease(31,wasmTag,wasmProof);
 const permission=Object.assign(Error('拒绝删除'),{status:403});
 let deleteReleaseCalled=false;
 const api={
  listReleases:async()=>[old],
  releaseById:async()=>old,
  deleteRelease:async()=>{deleteReleaseCalled=true;throw permission;},
  readTag:async()=>{assert.fail('Release 未清理时不得清理 Tag');},
 };
 await assert.rejects(cleanWasmRelease(wasmTag,api),permission);
 assert.equal(deleteReleaseCalled,true);
 deleteReleaseCalled=false;
 await assert.rejects(cleanWasmRelease(wasmTag,{
  ...api,releaseById:async()=>({...old,tag_name:wasmTag+'1'}),
 }),/归属已变化/u);
 assert.equal(deleteReleaseCalled,false);
});

test('WASM 构建前等待附件和同名旧 Tag 的删除回读',async()=>{
 const old=wasmRelease(31,wasmTag,wasmProof);
 let assetReads=0,tagReads=0,deleted=false,tagDeleted=false;
 const staleAsset=old.assets[0].id;
 const api={
  listReleases:async()=>deleted?[]:[old],
  releaseById:async()=>deleted?null:old,
  assetById:async id=>id===staleAsset&&assetReads++===0?{id}:null,
  readTag:async()=>!tagDeleted||tagReads++===0?wasmRef(wasmSha):null,
  deleteRelease:async()=>{deleted=true;},
  deleteTag:async()=>{
   assert.equal(assetReads,2);
   tagDeleted=true;
  },
 };
 await cleanWasmRelease(wasmTag,api);
 assert.equal(tagReads,2);
});

test('WASM 新版发布核验本轮草稿、正式 Tag 和三个附件',async()=>{
 for(const scenario of ['first','occupied','draft-assets','publish-denied','lost-receipt','official-assets','wrong-tag']){
  const candidate=wasmRelease(41,wasmTag+'-draft-42-1',wasmProof,true);
  const writes=[];
  let release=candidate,ref=null;
  if(scenario==='draft-assets')release={...candidate,assets:candidate.assets.slice(1)};
  if(scenario==='occupied')ref=wasmRef('b'.repeat(40));
  const api={
   releaseById:async()=>release,
   releaseByTag:async()=>release.draft?null:release,
   readTag:async()=>ref,
   createTag:async(name,sha)=>{
    assert.equal(name,wasmTag);
    writes.push(['tag',name]);
    ref=wasmRef(scenario==='wrong-tag'?'b'.repeat(40):sha);
   },
   updateRelease:async(id,fields)=>{
    assert.equal(id,candidate.id);
    writes.push(['publish',id]);
    if(scenario==='publish-denied')throw Error('发布拒绝');
    release={...release,...fields};
    if(scenario==='official-assets')release.assets=release.assets.slice(1);
    if(scenario==='lost-receipt')throw Error('发布回执丢失');
   },
  };
  const request={proof:wasmProof,draft:candidate,api};
  const failures={
   occupied:/目标已占用/u,'draft-assets':/草稿或附件回读不符/u,'publish-denied':/发布拒绝/u,
   'official-assets':/正式 WASM Release、Tag 或附件回读不符/u,'wrong-tag':/正式 WASM Release、Tag 或附件回读不符/u,
  };
  if(failures[scenario])await assert.rejects(publishWasmRelease(request),failures[scenario]);
  else{
   await publishWasmRelease(request);
   assert.equal(release.draft,false);
   assert.equal(release.tag_name,wasmTag);
   assert.deepEqual(release.assets,candidate.assets);
   assert.equal(ref.object.sha,wasmSha);
  }
  assert.deepEqual(writes,['occupied','draft-assets'].includes(scenario)?[]:[['tag',wasmTag],['publish',candidate.id]]);
 }
});

test('WASM 工作流先清理再构建，发布作业只消费已验收附件',()=>{
 const workflow=readFileSync(join(root,'.github/workflows/wasm.yml'),'utf8');
 const [prepare,build,release]=['prepare','build','release'].map(job=>
  workflow.match(new RegExp('\\n  '+job+':\\n([\\s\\S]+?)\\n  (?:# |[a-z]+:)','u'))[1]);
 assert.match(prepare,/核对源码与目标版本[\s\S]+await cleanWasmRelease\(tag,/u);
 assert.match(prepare,/getReleaseAsset[\s\S]+deleteRelease[\s\S]+deleteRef/u);
 assert.match(build,/needs: prepare/u);
 assert.match(release,/needs: build/u);
 assert.match(release,/ref: "\$\{\{ github.sha \}\}"/u);
 assert.match(release,/source_sha:context\.sha/u);
 assert.match(release,/throw Error\('产物下载校验失败/u);
 assert.match(release,/throw Error\('上传附件校验失败/u);
 assert.match(release,/await publishWasmRelease\(\{proof,draft:release,api\}\)/u);
 assert.doesNotMatch(release,/deleteRelease|deleteRef|updateRef|previous-|probe-/u);
});

test('整包只交付有业务配方的链上应用', ()=>{
 const catalog=['offbank','personal','private'].map(id=>({id}));
 const pending=['tuyufood','tuyuhotel','tuyuticket','tuyutour','tuyufactory'];
 for(const platform of ['macos','windows','linux-amd','linux-arm']){
  assert.doesNotThrow(()=>requireDesktopApplications(platform,catalog));
  for(const {id} of catalog){
   assert.throws(()=>requireDesktopApplications(platform,catalog.filter(item=>item.id!==id)),
    {message:`${platform} 整包缺少链上应用模块：${id}`});
  }
  for(const id of pending){
   assert.throws(()=>requireDesktopApplications(platform,[...catalog,{id}]),/整包包含未交付模块/u);
  }
 }
 const localMac=[...catalog,{id:'tuyufood'}];
 assert.doesNotThrow(()=>requireDesktopApplications('macos',localMac,{local:true}));
 assert.throws(()=>requireDesktopApplications('macos',catalog,{local:true}),
  {message:'macos 整包缺少链上应用模块：tuyufood'});
 assert.throws(()=>requireDesktopApplications('macos',localMac),/整包包含未交付模块/u);
 assert.throws(()=>requireDesktopApplications('windows',localMac,{local:true}),/整包包含未交付模块/u);
 for(const id of ['tuyufood','tuyuhotel','tuyufactory']){
  assert.doesNotThrow(()=>requireModuleDelivery(id));
 }
 for(const id of ['tuyuticket','tuyutour']){
  assert.equal(moduleRelease(id).id,id);
  const fail={message:'模块缺少可交付的后端或构建配方：'+id};
  assert.throws(()=>requireModuleDelivery(id),fail);
  assert.throws(()=>validateModuleArtifact('/unused',id,'macos','1.0.1'),fail);
 }
});
test('独立模块需要业务特性和配方，整包还须明确启用',()=>{
 const staging=mkdtempSync(join(tmpdir(),'citizenchain-app-delivery-'));
 try{
  const host=join(staging,'onapp/src');
  const app=join(staging,'onapp/tuyufood');
  mkdirSync(host,{recursive:true});
  mkdirSync(app,{recursive:true});
  const root=pathToFileURL(staging+sep);
  const manifest=join(host,'Cargo.toml');
  const recipe=join(app,'build.mjs');
  writeFileSync(manifest,'[features]\nall = ["platform"]\ntuyufood = []\n');
  writeFileSync(recipe,'export const enabled = () => true;');
  assert.equal(deliversModule('tuyufood',root),false);
  assert.doesNotThrow(()=>requireModuleDelivery('tuyufood',root));
  writeFileSync(manifest,'[features]\nall = ["platform"]\nall-macos-local = ["all", "tuyufood"]\ntuyufood = []\n');
  assert.equal(deliversModule('tuyufood',root),false);
  assert.equal(deliversModule('tuyufood',root,'all-macos-local'),true);
  rmSync(recipe);
  assert.equal(deliversModule('tuyufood',root,'all-macos-local'),false);
  assert.throws(()=>requireModuleDelivery('tuyufood',root));
  mkdirSync(recipe);
  assert.equal(deliversModule('tuyufood',root),false);
 }finally{rmSync(staging,{recursive:true,force:true});}
});
test('途遇餐饮使用仓内上游并按原锁报告离线缺件',()=>{
 const stage=mkdtempSync(join(tmpdir(),'citizenchain-food-input-'));
 try{
  const tools=join(stage,'tools'), input=join(stage,'input');
  const result=checkFoodDependencies({tools,input});
  assert.deepEqual(Object.keys(result.lock.apps),['frappe','erpnext','hrms','ury']);
  for(const [name,path] of Object.entries({
   frappe:'onapp/tuyufactory/frappe',erpnext:'onapp/tuyufactory/erpnext',ury:'onapp/tuyufood/ury',
  })){
   assert.equal(result.sources[name].path,join(root,path));
   assert.equal(result.sources[name].available,true);
  }
  assert.deepEqual(result.missing.filter(item=>item.path?.endsWith('.git')).map(item=>item.name),
   ['hrms','frappe-ui','pypika','gunicorn']);
  assert.equal(result.missing.filter(item=>item.path===join(input,'npm')).length,result.npmPackages);
  assert.equal(existsSync(tools),false);
  assert.equal(existsSync(input),false);
  assert.equal(deliversModule('tuyufood'),false);
  const resources=join(stage,'resources');
  mkdirSync(join(resources,'frontend'),{recursive:true});
  writeFileSync(join(resources,'modules.json'),JSON.stringify([{id:'tuyufood'}]));
  writeFileSync(join(resources,'frontend/index.html'),'<div id="root"></div>');
  assert.throws(()=>validateResources(resources,{id:'tuyufood'},'macos',2),{message:'tuyufood 运行件缺少包内资源：runtime.py'});
 }finally{rmSync(stage,{recursive:true,force:true});}
});
test('链上应用整包、独立模块和公共宿主沿用各自的编译与装配路径',async()=>{
 const checkout=mkdtempSync(join(tmpdir(),'citizenchain-app-build-'));
 const modules=['offbank','personal','private'];
 const tuyu=['tuyufood','tuyuhotel','tuyuticket','tuyutour','tuyufactory'].sort();
 try{
  mkdirSync(join(checkout,'assets/icons'),{recursive:true});
  mkdirSync(join(checkout,'onapp/src'),{recursive:true});
  writeFileSync(join(checkout,'onapp/src/Cargo.toml'),
   '[features]\nall = ["offbank", "personal", "private"]\nall-macos-local = ["all", "tuyufood"]\nprivate = []\ntuyufood = []\n');
  for(const id of [...modules,...tuyu]){
   const module=join(checkout,'onapp',id);
   mkdirSync(module,{recursive:true});
   writeFileSync(join(module,'module.toml'),`id = "${id}"\nname = "${id}"\nicon = "${id==='offbank'?'bank.svg':id+'.png'}"\nurl = "https://${id}.example.invalid"\nversion = "1.0.0"\n`);
   if(tuyu.includes(id)){
    writeFileSync(join(checkout,'assets/icons',id+'.png'),readFileSync(join(root,'assets/icons',id+'.png')));
    if(id!=='tuyufood') continue;
   }
   writeFileSync(join(module,'build.mjs'),"export const enabled = () => true; export const iconSource = 'icon';");
   writeFileSync(join(module,'icon'),id==='tuyufood'?readFileSync(join(root,'assets/icons',id+'.png')):'fixture');
  }
  const target=join(checkout,'target');
  mkdirSync(join(target,'release'),{recursive:true});
  writeFileSync(join(target,'release','onapp'),'fixture');
  const env={CITIZENCHAIN_ONAPP_MODULE:'old'};
  const calls=[];
  const compile=selected=>buildApplications({
   root:checkout,resources:join(checkout,selected??'bundle'),target,node:'node',
   env,local:true,platform:'macos',selected,run:(program,args)=>calls.push({program,args}),
  });
  const bundle=await compile();
  assert.equal(bundle.source,join(checkout,'bundle/onapp-bin'));
  assert.equal(readFileSync(join(bundle.source,'onapp'),'utf8'),'fixture');
  const localModules=[...modules,'tuyufood'];
  assert.deepEqual(JSON.parse(readFileSync(join(bundle.source,'modules.json'),'utf8')).map(({id})=>id),localModules);
  assert.deepEqual(JSON.parse(readFileSync(join(bundle.source,'entries.json'),'utf8')).map(({id})=>id),
   [...modules,...tuyu]);
  for(const id of tuyu){
   assert.deepEqual(readFileSync(join(bundle.source,'icons',id+'.png')),readFileSync(join(root,'assets/icons',id+'.png')));
  }
  assert.deepEqual(calls.filter(({args})=>args[0]==='supports-module').map(({args})=>args[1]),localModules);
  assert.deepEqual(calls.find(({program})=>program==='cargo').args.slice(-7),
   ['--no-default-features','--features','all-macos-local','-p','onapp','--bin','onapp']);
  assert.equal(env.CITIZENCHAIN_ONAPP_MODULE,undefined);

  calls.length=0;
  const candidate=await compile('private');
  assert.equal(candidate.source,join(checkout,'private/onapp-bin'));
  assert.equal(existsSync(join(candidate.source,'onapp')),false);
  assert.equal(existsSync(join(candidate.source,'entries.json')),false);
  assert.deepEqual(JSON.parse(readFileSync(join(candidate.source,'modules.json'),'utf8')).map(({id})=>id),['private']);
  assert.equal(env.CITIZENCHAIN_ONAPP_MODULE,'private');
  assert.deepEqual(calls.find(({program})=>program==='cargo').args.slice(-7),
   ['--no-default-features','--features','private','-p','onapp','--bin','onapp']);
  assert.deepEqual(frontendLocks('private'),['crates/protocol/web/package-lock.json','onapp/private/frontend/package-lock.json']);

  calls.length=0;
  const food=await compile('tuyufood');
  assert.deepEqual(JSON.parse(readFileSync(join(food.source,'modules.json'),'utf8')).map(({id})=>id),['tuyufood']);
  assert.deepEqual(calls.find(({program})=>program==='cargo').args.slice(-7),
   ['--no-default-features','--features','tuyufood','-p','onapp','--bin','onapp']);

  calls.length=0;
  const host=await compile('onapp');
  assert.equal(host.source,join(checkout,'onapp/module'));
  assert.deepEqual(frontendLocks('onapp'),[]);
  assert.deepEqual(calls.map(({program})=>program),['cargo']);
  assert.deepEqual(calls[0].args.slice(-6),['--features','platform','-p','onapp','--bin','onapp']);
 }finally{rmSync(checkout,{recursive:true,force:true});}
});
test('同一版本的单模块候选按目标通过验包，错平台或混入其他模块拒绝',async()=>{
 const root=mkdtempSync(join(tmpdir(),'citizenchain-module-artifact-'));
 const id='private', version='1.0.1';
 try{
  assert.deepEqual(await describeAction({flow:'release',platform:'desktop',inputs:{module:id}}),
    {repository:'crcfrcn/citizenchain',workflow:'modules.yml',ref:'main',inputs:{module:id}});
  for(const platform of ['macos','windows','linux-arm','linux-amd']){
   const directory=join(root,platform,platform==='macos'?id+'.app':id);
   const executable=join(directory,'Contents',platform==='macos'?'MacOS':'bin','onapp'+(platform==='windows'?'.exe':''));
   const resources=join(directory,'Contents/Resources');
   mkdirSync(dirname(executable),{recursive:true});mkdirSync(join(resources,'frontend'),{recursive:true});
   writeFileSync(executable,'fixture');writeFileSync(join(resources,'frontend/index.html'),'fixture');
   writeFileSync(join(resources,'module.json'),JSON.stringify({id,version,target:platform,interface:2}));
   const catalog=join(resources,'modules.json');
   writeFileSync(catalog,JSON.stringify([{id}]));
   validateModuleArtifact(directory,id,platform,version);
   assert.throws(()=>validateModuleArtifact(directory,id,platform,'9.9.9'),/平台或版本/);
   writeFileSync(catalog,JSON.stringify([{id},{id:'tuyutour'}]));
   assert.throws(()=>validateModuleArtifact(directory,id,platform,version),/只包含指定模块/);
  }
 }finally{rmSync(root,{recursive:true,force:true});}
});
test('三个治理模块的安装包和自动化按所选模块独立识别', async()=>{
 const staging=mkdtempSync(join(tmpdir(),'onstate-reserve-artifact-'));
 const workflow=readFileSync(join(root,'.github/workflows/modules.yml'),'utf8');
 try{
  for(const [id,title] of [['nrc','国家储委会'],['prc','省储委会'],['prb','省储行']]){
   const release={...moduleRelease(id),version:'1.0.1'};
   assert.equal(release.group,'onstate');assert.equal(release.title,title);
   assert.ok(workflow.match(/options: \[([^\]]+)\]/u)?.[1].split(',').map(value=>value.trim()).includes(id),id);
   assert.deepEqual(await describeAction({flow:'release',platform:'desktop',inputs:{module:id}}),
    {repository:'crcfrcn/citizenchain',workflow:'modules.yml',ref:'main',inputs:{module:id}});
   for(const platform of ['macos','windows','linux-arm','linux-amd']){
    const directory=join(staging,platform,platform==='macos'?id+'.app':id);
    const binary=join(directory,'Contents',platform==='macos'?'MacOS':'bin','onstate-'+id+(platform==='windows'?'.exe':''));
    const resources=join(directory,'Contents/Resources');
    mkdirSync(dirname(binary),{recursive:true});mkdirSync(join(resources,'frontend'),{recursive:true});
    writeFileSync(binary,'fixture');
    const header='/*onstate:'+JSON.stringify({id,version:release.version,interface_version:3})+'*/\n';
    writeFileSync(join(resources,'frontend/module.js'),header);
    writeFileSync(join(resources,'frontend/module.css'),header);
    writeFileSync(join(resources,'module.json'),JSON.stringify({id,version:release.version,target:platform,interface:2}));
    assert.doesNotThrow(()=>validateModuleArtifact(directory,id,platform,release.version));
    writeFileSync(join(resources,'frontend/module.css'),header.replace('"id":"'+id+'"','"id":"courtyard"'));
    assert.throws(()=>validateModuleArtifact(directory,id,platform,release.version),/前端版本与安装清单/u);
   }
  }
 }finally{rmSync(staging,{recursive:true,force:true});}
});

// 仅构造临时候选并读取派发声明，不调用安装器或 GitHub。
test('清算银行独立自动化与四平台产物使用相同模块合同',async()=>{
 const staging=mkdtempSync(join(tmpdir(),'offbank-artifact-'));
 const id='offbank', version='1.0.1', {title,group}=moduleRelease(id);
 try{
  assert.equal(group,'onapp');
  assert.equal(title,'清算银行');
  assert.deepEqual(await describeAction({flow:'release',platform:'desktop',inputs:{module:id}}),
    {repository:'crcfrcn/citizenchain',workflow:'modules.yml',ref:'main',inputs:{module:id}});
  const workflow=readFileSync(join(root,'.github/workflows/modules.yml'),'utf8');
  assert.match(workflow,/options: \[[^\]]*\boffbank\b[^\]]*\]/u);
  for(const target of ['macos','windows','linux-arm','linux-amd']){
   const directory=join(staging,target,target==='macos'?'offbank.app':id);
   const binary=join(directory,'Contents',target==='macos'?'MacOS':'bin',target==='windows'?'onapp.exe':'onapp');
   const resources=join(directory,'Contents/Resources');
   const write=(file,data)=>{mkdirSync(dirname(file),{recursive:true});writeFileSync(file,data);};
   const put=(name,data)=>write(join(resources,name),JSON.stringify(data));
   const entry={id,name:title,url:'https://offbank.crcfrcn.com',icon:'bank.svg'};
   const contract={id,host:2,routing:'subject',platform:target,database:'a'.repeat(64)};
   const manifest={id,version,target,interface:2};
   const html=join(resources,'modules/offbank/frontend/index.html');
   const script=join(dirname(html),'assets/workspace.js');
   const icon=join(resources,'icons/bank.svg');
   const valid=()=>validateModuleArtifact(directory,id,target,version);
   write(binary,'fixture');
   put('module.json',manifest);put('modules.json',[entry]);put('offbank.json',contract);
   write(join(resources,'frontend/index.html'),'公共登录页不能替代经营工作台');
   mkdirSync(dirname(script),{recursive:true});
   assert.throws(valid,/index[.]html/u);
   write(html,'<script src="/onapp-assets/assets/workspace.js"></script>');
   assert.throws(valid,/workspace[.]js/u);
   write(script,'export {};');
   write(icon,'invalid');assert.throws(valid,/图标格式/u);
   const svg=readFileSync(join(root,'assets/icons/bank.svg'));
   write(icon,svg.subarray(0,8));assert.throws(valid,/图标格式/u);
   write(icon,'<svg onload="alert(1)"/>');assert.throws(valid,/图标格式/u);
   write(icon,svg);assert.doesNotThrow(valid);
   const markup=readFileSync(html);
   write(html,'<script src="/wrong.js"></script>');assert.throws(valid,/独立脚本/u);
   write(html,markup);
   for(const file of [html,script,icon]){
    const data=readFileSync(file);write(file,'');assert.throws(valid);write(file,data);
   }
   for(const change of [{url:'https://offbanks.crcfrcn.com'},{name:'私权机构'},{icon:'private.png'},{id:'private'}]){
    put('modules.json',[{...entry,...change}]);assert.throws(valid);
   }
   put('modules.json',[entry,{id:'private'}]);assert.throws(valid);
   put('modules.json',[entry]);
   for(const change of [{version:'0.0.0'},{target:'other'},{id:'private'},{interface:1}]){
    put('module.json',{...manifest,...change});assert.throws(valid);
   }
   put('module.json',manifest);
   // 缺失路由或仍使用公共库的包均不得通过主体分库校验。
   for(const change of [{platform:'other'},{routing:undefined},{routing:'shared'}]){
    put('offbank.json',{...contract,...change});assert.throws(valid,/宿主合同/u);
   }
   put('offbank.json',contract);assert.doesNotThrow(valid);
  }
 }finally{rmSync(staging,{recursive:true,force:true});}
});
const onstate=join(root,'onstate');
const layout=JSON.parse(readFileSync(join(import.meta.dirname,'layout.json'),'utf8'));
const expected=JSON.parse(readFileSync(join(import.meta.dirname,'routes.json'),'utf8'));
for(const owner of ['registry','legislation','citizenpay','courtyard','nrc','prc','prb']){
 const routes=JSON.parse(readFileSync(join(onstate,owner,'tests/routes.json'),'utf8'));
 expected.routes.push(...routes.map(({body_limit,...route})=>route));
}
let metadata;
function cargoMetadata(){return metadata??=JSON.parse(execFileSync(process.env.CARGO||'cargo',['metadata','--no-deps','--format-version','1','--locked','--offline'],{cwd:root,encoding:'utf8',maxBuffer:8*1024*1024,env:{...process.env,CARGO_NET_OFFLINE:'true'}}));}
const source=path=>readFileSync(join(onstate,path),'utf8');
const ignored=new Set(['.git','.DS_Store','target','node_modules','dist','tasks']);
function files(at){return readdirSync(at,{withFileTypes:true}).filter(entry=>!ignored.has(entry.name)&&!entry.isSymbolicLink()).flatMap(entry=>entry.isDirectory()?files(join(at,entry.name)):[join(at,entry.name)]);}
function retiredReferences(text,onstateContext=false){return [...layout.retiredPatterns,...(onstateContext?layout.onstateOnlyPatterns:[])].filter(pattern=>new RegExp(pattern,'u').test(text));}
// 读取真实ModuleRoute声明；不执行Rust或生成路由。 / Read the real ModuleRoute declaration; do not execute Rust or generate routing.
const registryWriteRoutes=new Map([...source('registry/Cargo.toml').matchAll(/^(\w+) = "(\/api\/[^"]+)"$/gmu)].map(([,key,path])=>[key,path]));
function routeRecords(text,owner){
 const result=[];
 for(const match of text.matchAll(/ModuleRoute::new\(\s*"([^"\n]+)"\s*,\s*(?:"([^"\n]+)"|&onstate::access::registry_write_routes\(\)\.([a-z_]+))\s*,\s*&\[([^\]]+)\]\s*,/gu)){
  let index=match.index+match[0].length,start=index,depth=1;
  for(;index<text.length;index++){if(text[index]==='(')depth++;if(text[index]===')'&&--depth===0)break;}
  const handlers=[...text.slice(start,index).matchAll(/\b(get|post|patch|put|delete|head|options)\(\s*([\w:]+)/gu)];
  const routePath=match[2]??registryWriteRoutes.get(match[3]);
  assert.ok(routePath, owner+': unresolved path '+match[3]);
  const methods=[...match[4].matchAll(/"([A-Z]+)"/gu)].map(value=>value[1].toLowerCase());
  assert.deepEqual(handlers.map(value=>value[1]),methods,owner+': '+routePath);
  result.push({group:match[1],path:routePath,methods,handlers:handlers.map(value=>value[2].replace(/^crate::/u,'')),owner});
 }
 return result;
}
const routeSource=owner=>{
 if(owner==='platform')return 'src/http.rs';
 if(owner==='courtyard')return 'courtyard/src/appointments.rs';
 return layout.moduleTargets[owner];
};
const ordered=routes=>routes.toSorted((a,b)=>(a.group+' '+a.path).localeCompare(b.group+' '+b.path) || a.methods.join(',').localeCompare(b.methods.join(',')));
function definitionOwners(kind,name){
 const pattern=new RegExp('\\b'+kind+'\\s+'+name+'\\b','u');
 // 夹具使用统一斜线；源码读取仍保留原生平台路径。 / Fixtures uses a unified slash; the source code reading still retains the native platform path.
 return [...files(onstate),...["auth", "onauth", "query", "qr", "tx", "security", "orgs", "access", "workspace", "modules", "lib", "http", "roles", "permission", "cid", "audit"].map(name=>join(root,'node/on/src/'+name+'.rs')),join(root,'crates/onpsql/src/institution.rs')].filter(file=>file.endsWith('.rs')&&pattern.test(readFileSync(file,'utf8'))).map(file=>relative(onstate,file).split(sep).join('/'));
}

test('Cargo包、测试根和真实入口与结构夹具一致',()=>{
 assert.deepEqual(readdirSync(onstate,{withFileTypes:true}).filter(entry=>entry.isDirectory()).map(entry=>entry.name).sort(),layout.parts);
 assert.deepEqual(readdirSync(onstate,{withFileTypes:true}).filter(entry=>entry.isFile()&&!ignored.has(entry.name)).map(entry=>entry.name).sort(),layout.rootFiles);
 for(const [part,expectedFunctions]of Object.entries(layout.functions)){
  assert.deepEqual(readdirSync(join(onstate,part),{withFileTypes:true}).filter(entry=>entry.isDirectory()&&!ignored.has(entry.name)).map(entry=>entry.name).sort(),expectedFunctions);
 }
 for(const [owner,declared]of Object.entries(layout.frontendPackages)){
  const frontend=join(onstate,declared.path),pkg=JSON.parse(readFileSync(join(frontend,'package.json'),'utf8'));
  const lock=JSON.parse(readFileSync(join(frontend,'package-lock.json'),'utf8'));
  assert.equal(pkg.name,declared.name);assert.equal(lock.name,pkg.name);assert.equal(lock.packages[''].name,pkg.name);
  assert.ok(pkg.exports&&pkg.scripts.build&&pkg.scripts.test&&pkg.scripts.typecheck);
  const subdirectories=readdirSync(frontend,{withFileTypes:true}).filter(entry=>entry.isDirectory()&&!ignored.has(entry.name));
  assert.equal(declared.path.includes('/'),subdirectories.length===0,owner);
 }
 for(const path of layout.requiredFiles)assert.ok(existsSync(join(onstate,path)),path);
 for(const path of layout.absentFiles)assert.equal(existsSync(join(onstate,path)),false,path);
 for(const file of files(onstate)){
  const parts=relative(root,file).split(sep);
  assert.ok(parts[2]!=='src'||Object.hasOwn(layout.moduleTargets,parts[1]),file);
  assert.ok(!parts.slice(3,-1).includes('src'),file);
  assert.equal(parts.slice(1,-1).includes('backend'),false,file);
  assert.ok(parts.length<=4,file);
 }
});

test('宿主入口及产品公共库由四个平台分别验收',()=>{
 for(const product of ['onapp','onstate']){
  const base=join(root,product,'src');
  assert.equal(existsSync(join(root,product,'platform')),false);
  assert.equal(existsSync(join(base,'src')),false);
  for(const entry of ['frontend','tests','main.rs'])assert.ok(existsSync(join(base,entry)),product+'/'+entry);
  const pkg=cargoMetadata().packages.find(p=>p.name===product);
  assert.equal(pkg.targets.find(target=>target.kind.includes('bin')&&target.name===product).src_path,join(base,'main.rs'));
 }
 const app=join(root,'onapp','src');
 assert.deepEqual(readdirSync(app,{withFileTypes:true}).filter(e=>e.isFile()&&!ignored.has(e.name)).map(e=>e.name).sort(),layout.appHostFiles);
 assert.equal(cargoMetadata().packages.find(p=>p.name==='onapp').manifest_path,join(app,'Cargo.toml'));
 const host=source('src/Cargo.toml');
 assert.equal([...host.matchAll(/^\[\[bin\]\]$/gmu)].length,1);
 assert.match(host,/^path = "main\.rs"$/mu);
 assert.match(host,/^\[lib\]\npath = "http\.rs"$/mu);
 assert.doesNotMatch(host,/^test = false$/mu);
 for(const os of ['linuxamd','linuxarm','macos','windows']){
  const workflow=readFileSync(join(root,'.github/workflows',os+'.yml'),'utf8');
  assert.match(workflow,/-p nodeon --lib/u,os);
  assert.match(workflow,/-p onstate --bin onstate/u,os);
  assert.match(workflow,/-p onstate .* --lib/u,os);
 }
});

test('通用会话、提交和注册局办理函数只在所属功能中定义',()=>{
 for(const [name,owner]of Object.entries(layout.functionOwners))assert.deepEqual(definitionOwners('fn',name),[owner],name);
 for(const [name,owner]of Object.entries(layout.structOwners))assert.deepEqual(definitionOwners('struct',name),[owner],name);
 for(const [name,owner]of Object.entries(layout.constantOwners)){
  assert.deepEqual(definitionOwners('const',name),[owner],name);
  const declaration=source(owner).match(new RegExp('\\bconst\\s+'+name+'\\s*:[^=]+=[ \\t]*([^;]+);','u'));
  assert.equal(declaration?.[1].trim(),layout.constantValues[name],name);
 }
 assert.match(source('../node/on/src/lib.rs'),/mod transactions;/u);
 assert.match(source(layout.moduleTargets.platform),/fn main\(\)\s*\{\s*onstate::serve_modules\(None, onstate::product_routes\);\s*\}/u);
 for(const owner of Object.keys(layout.moduleTargets).filter(owner=>owner!=='platform')){
  assert.doesNotMatch(source(layout.moduleTargets[owner]),/include!/u,owner);
  assert.match(source(layout.moduleTargets[owner]),/onstate::serve_modules\(.+, Vec::new\);/u,owner);
  assert.match(source(owner+'/Cargo.toml'),/^onstate = \{ path = "\.\.\/src" \}$/mu,owner);
  assert.match(source(owner+'/Cargo.toml'),/^nodeon = \{ path = "\.\.\/\.\.\/node\/on" \}$/mu,owner);
  assert.doesNotMatch(source('src/Cargo.toml'),new RegExp('onstate-'+owner,'u'));
 }

});

test('显式Rust模块、include及前端相对导入都指向实际文件',()=>{
 const ts=createRequire(new URL('../frontend/package.json',import.meta.url))('typescript');
 const imports=(name,text)=>{
  const specifiers=[];
  function visit(node){
   let specifier;
   if(ts.isImportDeclaration(node)||ts.isExportDeclaration(node))specifier=node.moduleSpecifier;
   if(ts.isExternalModuleReference(node))specifier=node.expression;
   if(ts.isImportTypeNode(node)&&ts.isLiteralTypeNode(node.argument))specifier=node.argument.literal;
   if(ts.isCallExpression(node)&&node.expression.kind===ts.SyntaxKind.ImportKeyword)specifier=node.arguments[0];
   if(specifier&&ts.isStringLiteralLike(specifier)&&/^\.\.?\//u.test(specifier.text))specifiers.push(specifier.text);
   ts.forEachChild(node,visit);
  }
  visit(ts.createSourceFile(name,text,ts.ScriptTarget.Latest));
  return specifiers;
 };
 assert.deepEqual(imports('fixture.ts',`
  expect(source).toContain('export * from "./not-a-module"');
  // import './not-a-module';
  import type { Value } from './types';
  export * from './view';
  const chunk = import('./chunk');
  type Props = import('./props').Props;
 `),['./types','./view','./chunk','./props']);
 const candidates=value=>[value,...['.ts','.tsx','.js','.jsx','.json','.css'].map(ext=>value+ext),...['.ts','.tsx','.js'].map(ext=>join(value,'index'+ext))];
 for(const file of files(onstate)){
  const text=/\.(?:rs|ts|tsx)$/u.test(file)?readFileSync(file,'utf8'):'';
  if(file.endsWith('.rs')){
   for(const match of text.matchAll(/#\[path\s*=\s*"([^"]+)"\]/gu))assert.ok(existsSync(resolve(dirname(file),match[1])),file+': '+match[1]);
   for(const match of text.matchAll(/include!\("([^"]+)"\)/gu))assert.ok(existsSync(resolve(dirname(file),match[1])),file+': '+match[1]);
  }
  if(/\.(?:ts|tsx)$/u.test(file))for(const specifier of imports(file,text)){
   const value=resolve(dirname(file),specifier.split('?')[0]);assert.ok(candidates(value).some(path=>existsSync(path)&&statSync(path).isFile()),file+': '+specifier);
  }
 }
 assert.match(source('src/frontend/index.html'),/src="\/main\.tsx"/u);
 // 包根只保留工程必需文件；两个小前端仍原位且不创建子目录。 / The package root only retains the necessary files for the project; the two small front-ends are still in place and do not create subdirectories.
 for(const [owner,expectedFiles]of Object.entries(layout.packageRoots)){
  const directory=join(onstate,owner);
  const actual=readdirSync(directory,{withFileTypes:true}).filter(entry=>entry.isFile()&&!ignored.has(entry.name)).map(entry=>entry.name).sort();
  assert.deepEqual(actual,expectedFiles,owner);
 }
 assert.equal(existsSync(join(onstate,'tsconfig.json')),false);

});

test('前端类型配置继承同一份平台公开入口映射',()=>{
 const shared=join(onstate,'src/frontend');
 const manifest=JSON.parse(readFileSync(join(shared,'package.json'),'utf8'));
 const baseFile=join(shared,'tsconfig.base.json');
 const base=JSON.parse(readFileSync(baseFile,'utf8'));
 // 平台公开入口变更时，编辑器和正式检查都必须解析到同一份源码。
 const publicPaths=Object.fromEntries(Object.entries(manifest.exports).map(([name,entry])=>[
  manifest.name+name.slice(1),[typeof entry==='string'?entry:entry.types],
 ]));
 const platformPaths=Object.fromEntries(Object.entries(base.compilerOptions.paths).filter(([name])=>
  name===manifest.name||name.startsWith(manifest.name+'/')
 ));
 assert.deepEqual(platformPaths,publicPaths);
 for(const [name,[entry]] of Object.entries(publicPaths)){
  assert.ok(existsSync(resolve(shared,entry)),name);
 }
 for(const owner of layout.parts){
  const configRoot=join(onstate,owner);
  const config=JSON.parse(readFileSync(join(configRoot,'tsconfig.json'),'utf8'));
  assert.equal(resolve(configRoot,config.extends),baseFile,owner);
  assert.equal(config.compilerOptions?.paths,undefined,owner);
  assert.equal(existsSync(join(configRoot,'frontend/tsconfig.json')),false);
  assert.deepEqual(config.include,['frontend/**/*.ts','frontend/**/*.tsx','tests/*.ts','tests/*.tsx']);
 }
});

test('各模块各自装配机构管理并复用机构读取和法代展示',()=>{
 const candidates=[...files(onstate),...files(join(root,'node/frontend/on'))].filter(file=>/\.(?:ts|tsx)$/u.test(file)&&/export function OwnInstitutionInfoPanel\b/u.test(readFileSync(file,'utf8')));
 assert.deepEqual(candidates.map(file=>relative(onstate,file).split(sep).join('/')),[layout.commonPanel]);
 for(const file of layout.commonPanelConsumers){
  const text=source(file);assert.match(text,/import[^;]*OwnInstitutionInfoPanel[^;]*(?:institutions\/InfoPanel|\.\/orgs|node\/frontend\/on\/orgs)['"]/u,file);
  assert.doesNotMatch(text,/import[^;]*OwnInstitutionInfoPanel[^;]*judicial_JudicialDisplay/u,file);
 }
 for(const file of layout.institutionManagementLayouts){
  const text=source(file);
  assert.match(text,/displayTitle="机构管理"/u,file);
  assert.match(text,/getOwnInstitution\(auth\)/u,file);
  assert.match(text,/<Descriptions bordered column=\{3\} layout="horizontal"/u,file);
  assert.match(text,/<RepresentativeInformation\s+auth=\{auth\}/u,file);
  assert.doesNotMatch(text,/<OwnInstitutionInfoPanel\b|from\s+['"][^'"\r\n]*courtyard\//u,file);
 }
 const privatePanel=source(layout.privatePanelConsumer);
 assert.match(privatePanel,/import[^;]*RepresentativeInformation[^;]*getOwnInstitution[^;]*node\/frontend\/on\/orgs['"]/u);
 assert.match(privatePanel,/getOwnInstitution\(auth\)/u);
 assert.match(privatePanel,/<RepresentativeInformation\s+auth=\{auth\}/u);
 assert.doesNotMatch(privatePanel,/OwnInstitutionInfoPanel|\bRepresentativeView\b|title:\s*['"]机构治理/u);
});

test('生产源码、注释和根技术文档不含退役目录或错误协议真源',()=>{
 for(const file of files(onstate).filter(file=>/\.(?:rs|ts|tsx)$/u.test(file))){
  assert.deepEqual(retiredReferences(readFileSync(file,'utf8'),true),[],relative(root,file));
 }
 for(const file of layout.consumerDocuments)assert.deepEqual(retiredReferences(readFileSync(join(root,file),'utf8'),file==='CitizenChainOnState.md'),[],file);
});

test('旧路径负例确实被断言识别，当前功能路径不会被误报',()=>{
 for(const example of layout.retiredExamples)assert.ok(retiredReferences(example,true).length>0,example);
 for(const example of ['onstate/src/main.rs','onapp/src/main.rs','node/on/src/tx.rs','onstate/registry/admins/catalog.rs','node/src/main.rs','onapp/private/frontend/workspace.tsx'])assert.deepEqual(retiredReferences(example,true),[],example);
});

test('原HTTP方法路径、路由分区和迁移后的handler归属逐项一致',()=>{
 const text=source('../node/on/src/http.rs');
 const actual=Object.keys(layout.moduleTargets).flatMap(owner=>routeRecords(source(routeSource(owner)),owner));
 const governance=source('../node/on/src/governance.rs');
 assert.doesNotMatch(governance,/ModuleRoute::new|pub fn routes\(/u);
 for(const owner of ['nrc','prc','prb']){
  const module=source(routeSource(owner));
  assert.match(module,/description\.signing = Some\(GOVERNANCE\.signing_declaration\(\)\)/u);
  assert.match(module,/GOVERNANCE\.recheck\(state, ctx, session\)/u);
  const prepare = module.slice(module.indexOf('"/api/onstate/'+owner+'/governance/prepare"')).split('ModuleRoute::new(',1)[0];
  assert.match(prepare,/post\(governance::prepare\)/u);
  assert.match(prepare,/\.layer\(nodeon::upload_body_limit\(\)\)/u);
  assert.match(prepare,/\.body_limit\(nodeon::MAX_REQUEST_BYTES\)/u);
  const moduleRoutes=actual.filter(route=>route.owner===owner);
  assert.equal(moduleRoutes.filter(route=>route.group==='institution').length,6);
  assert.deepEqual(moduleRoutes.filter(route=>route.group==='public').map(route=>route.path),['/api/onstate/'+owner+'/governance/public','/api/onstate/'+owner+'/governance/activation']);
  assert.deepEqual(moduleRoutes.find(route=>route.path.endsWith('/activation'))?.methods,['post']);
 }

 const passkey=readFileSync(join(root,'node/on/src/auth.rs'),'utf8');
 actual.push(...routeRecords(passkey,'node-passkey'), ...routeRecords(text,'platform'));
 assert.match(text,/routes\.extend\(authentication::passkey::routes\(\)\)/u);
 assert.match(source('../onapp/private/src/workspace.rs'),/\.merge\(nodeon::authentication::passkey::router\(\)\)/u);
 assert.doesNotMatch(text,/authentication::passkey::(?:register_begin|register_finish|assert_begin|assert_finish|passkey_status)/u);
 assert.match(readFileSync(join(root,'node/on/src/on.rs'),'utf8'),/crate::authentication::passkey::node_router\(/u);
 const onauth=readFileSync(join(root,'node/on/src/onauth.rs'),'utf8');
 const paths=[...onauth.matchAll(/const (SIGN_REQUEST|COMPLETE|RESULT): &str = "([^"]+)";/gu)].map(match=>match[2]);
 const handlers=/login_routes\(\s*post\((\w+)\),\s*post\((\w+)\),\s*get\((\w+)\),?\s*\)/u.exec(onauth)?.slice(1);
 assert.equal(paths.length,3);
 assert.equal(handlers?.length,3);
 actual.push(...paths.map((path,index)=>({
  group:'auth',path,methods:[index===2?'get':'post'],handlers:[handlers[index]],owner:'onauth',
 })));
 assert.match(text,/routes\.extend\(crate::onauth::platform_routes\(\)\)/u);
 const merchant=readFileSync(join(root,'onapp/src/web.rs'),'utf8');
 assert.match(merchant,/\.merge\(MerchantLogin::new\(&state\.auth, state\.module\.clone\(\)\)\.routes\(\)\)/u);
 assert.doesNotMatch(merchant,/\/api\/onapp\/(?:challenge|login)"/u);
 assert.deepEqual(ordered(actual),ordered(expected.routes));
 const layers=[...text.matchAll(/(institution|recipient) = \1\.route_layer\(\s*middleware::from_fn_with_state\(\s*state\.clone\(\),\s*([\w:]+)/gu)];
 const institution=layers.filter(value=>value[1]==='institution').map(value=>value[2]);
 const recipient=layers.filter(value=>value[1]==='recipient').map(value=>value[2]);
 const [publicHost, applicationHost]=text.split('pub fn application_routes(');
 const application=[...applicationHost.matchAll(/\.layer\(\s*middleware::from_fn_with_state\(\s*state\.clone\(\),\s*([\w:]+)/gu)].map(value=>value[1]);
 const personal=readFileSync(join(root,'onapp/personal/src/workspace.rs'),'utf8');
 const personalRoutes=[...personal.matchAll(/\.route\("([^"]+)",/gu)].map(value=>value[1]);
 assert.deepEqual(personalRoutes,expected.personalRoutes);
 assert.deepEqual(application,expected.applicationMiddleware);
 const global=[...publicHost.matchAll(/\.layer\(\s*middleware::from_fn_with_state\(\s*state\.clone\(\),\s*([\w:]+)/gu)].map(value=>value[1]);
 global.push(...[...publicHost.matchAll(/\.layer\((build_cors_layer)\(\)\)/gu)].map(value=>value[1]));
 assert.deepEqual(institution,expected.institutionMiddleware);
 assert.deepEqual(recipient,expected.recipientMiddleware);
 assert.deepEqual(global,expected.globalMiddleware);
});

// 跨目录消费者必须纳入扫描；负例夹具只在其所有者测试中解释。 / Cross-directory consumers must be included in the scan; negative fixtures are only explained in their owner test.
test('节点共用后端和前端各有独立目录，两产品不引用对方的实现',()=>{
 for(const [folder,names] of Object.entries(layout.shared)) {
  const actual=readdirSync(join(root,folder),{withFileTypes:true}).filter(e=>e.isFile()&&!ignored.has(e.name)).map(e=>e.name).sort();
  assert.deepEqual(actual,names,folder);
  for(const file of names){
   const original=folder==='node/frontend/on'?'node/frontend/desktop':folder==='node/on/tests'?'node/src/tests':'node/src';
   if(original==='node/src'&&file==='lib.rs')continue;
   // 桌面扫码签名有独立的组件入口。
   if(original==='node/frontend/desktop'&&file==='signing.tsx')continue;
   assert.equal(existsSync(join(root,original,file)),false,original+'/'+file);
  }
 }
 for(const owner of ['onapp/src','onapp/private','onstate/src']){
  const manifest=readFileSync(join(root,owner,'Cargo.toml'),'utf8');
  assert.match(manifest,/^nodeon = \{ path = "\.\.\/\.\.\/node\/on" \}$/mu,owner);
  assert.doesNotMatch(manifest,/^node = /mu,owner);
 }
 const shared=readFileSync(join(root,'node/on/Cargo.toml'),'utf8');
 assert.match(shared,/^name = "nodeon"$/mu);
 assert.doesNotMatch(shared,/^(?:node|onapp|onstate|tauri-build) = /mu);
 for(const dependency of ['tauri','tauri-plugin-opener','nodecontrol','nodedesktop','hickory-proto']){
  const declaration=shared.split('\n').find(line=>line.startsWith(dependency+' = '));
  assert.match(declaration ?? '',/optional = true/u,dependency);
  assert.ok(shared.split('\n').find(line=>line.startsWith('desktop-host = '))?.includes('"dep:'+dependency+'"'),dependency);
 }
 assert.match(shared,/^desktop-host = \[.*"node-passkey"/mu);
 const on=source('../node/on/src/lib.rs');
 for(const module of ['on','onapp','onstate']){
  assert.match(on,new RegExp('#\\[cfg\\(feature = "desktop-host"\\)\\]\\s*pub mod '+module+';','u'));
 }
 const desktop=source('../node/src/lib.rs');
 assert.match(desktop,/tauri::generate_context!\("tauri\.conf\.json"\)/u);
 assert.match(desktop,/nodeon::on::listen_for_platform_installs/u);
 assert.match(desktop,/nodeon::onapp::OffbankHost/u);
 for(const file of ['on.rs','onapp.rs','onstate.rs']){
  assert.doesNotMatch(source('../node/on/src/'+file),/tauri::Builder|tauri::generate_context|nodeoffbank::/u,file);
 }
 for (const owner of ['onapp','onstate']) {
  for(const file of files(join(root,owner)).filter(file=>/\.(?:rs|tsx?|mjs)$/u.test(file)&&!file.includes(sep+'tests'+sep)&&!file.includes('.test.'))){
   const text=readFileSync(file,'utf8');
   assert.doesNotMatch(text,owner==='onapp'?/(?:\bonstate::|(?:from|import)\s*['"][^'"]*\/onstate\/|@citizenchain\/onstate-platform)/u:/(?:\bonapp::|(?:from|import)\s*['"][^'"]*\/onapp\/)/u,file);
  }
 }
});

test('共用装载器由节点提供，各产品选择清单，各模块消费产品入口',()=>{
 const owner=layout.frontendLoading;
 const text=file=>readFileSync(join(root,file),'utf8');
 assert.match(text(owner.shared),/export async function loadModuleView\b/u);
 assert.doesNotMatch(text(owner.shared),/['"]\/api\/(?:health['"]|onapp\/)|loadApplicationCitizenPayPanel/u);
 const stateLoader=text(owner.state);
 assert.match(stateLoader,/initializeModules as loadManifest[^\n]*from ['"]\.\.\/\.\.\/\.\.\/node\/frontend\/on\/http['"]/u);
 assert.match(stateLoader,/const endpoint = '\/api\/onstate\/host\/health';/u);
 assert.match(stateLoader,/return loadManifest\(endpoint, selected, retry\)/u);
 assert.match(stateLoader,/return loadModuleView<Props>\(endpoint, id, name, retry\)/u);
 assert.match(text(owner.application),/loadModuleView<CitizenPayProps>\('\/api\/onapp\/host\/citizenpay-manifest', 'citizenpay', 'CitizenPayPanel', retry\)/u);
 for(const [index,consumer] of owner.applicationConsumers.entries()){
  const entry=['PersonalApplication','PrivateApplication'][index];
  assert.match(text(owner.application),new RegExp('<'+entry+' loadCitizenPay=\\{loadCitizenPay\\}','u'));
  assert.match(text(consumer),/import type \{ CitizenPayLoader \} from '\.\.\/\.\.\/src\/frontend\/main'/u,consumer);
  assert.doesNotMatch(text(consumer),/\/api\/onapp\/citizenpay-manifest|loadApplicationCitizenPayPanel|loadModuleView/u,consumer);
 }
});

test('链上应用消费工作台接口，私权自行装配业务路由',()=>{
 for(const path of ['onapp/src/Cargo.toml','onapp/private/Cargo.toml',
                    'onapp/personal/frontend/package.json','onapp/private/frontend/package.json']){
  assert.doesNotMatch(readFileSync(join(root,path),'utf8'),/onstate\/src|@citizenchain\/onstate-platform/u,path);
 }
 const privateRoutes=readFileSync(join(root,'onapp/private/src/orgs.rs'),'utf8');
 const actual=[...privateRoutes.matchAll(/\("(\/api\/[^"]+)", (\w+)\)/gu)]
  .map(([,path,handler])=>({path,handler}));
 assert.deepEqual(actual,expected.privateRoutes);
 assert.doesNotMatch(readFileSync(join(root,'onapp/private/src/workspace.rs'),'utf8'),/platform_routes|application_services/u);
 assert.match(source('src/http.rs'),/validate_update\(&module\.description, &candidate\.description\)/u);
 const host=source('../node/on/src/http.rs');
 assert.match(host,/let frontend = catalog\.frontend\(&module\);/u);
 assert.match(host,/"\/module\.js" => &frontend\.script_hash/u);
 assert.match(host,/"\/module\.css" => &frontend\.stylesheet_hash/u);
 assert.match(host,/strip_prefix\("v="\)\) != Some\(revision\.as_str\(\)\)/u);
 assert.match(host,/ServeDir::new\(frontend\.directory\)/u);
});

test('业务层的 PostgreSQL 执行由 onpsql 提供',()=>{
 const scan = [...files(onstate), join(root,'node/on/src/auth.rs'), join(root,'node/on/src/onauth.rs')];
 for (const file of scan.filter(path=>path.endsWith('.rs')&&!path.includes(sep+'tests'+sep)&&!path.includes(sep+'address'+sep))) {
  const text=readFileSync(file,'utf8');
  assert.doesNotMatch(text,/\b(?:conn|tx)\s*\.(?:query|query_opt|query_one|execute|batch_execute|transaction)\(/u,file);
 }
 for (const entry of ['authentication','passkey','wallet_index','government_projection','roles','appointment']) {
  assert.match(readFileSync(join(root,'crates/onpsql/src/institution.rs'),'utf8'),new RegExp('pub mod '+entry+' \\{','u'));
 }
 const courtyard=source(routeSource('courtyard'));
 assert.doesNotMatch(courtyard,/\b(?:SELECT|INSERT INTO|UPDATE|DELETE FROM)\s/u);
 for(const operation of ['find','save','list','matches_submission','record_failure','complete']){
  assert.match(courtyard,new RegExp('appointment::'+operation+'\\b','u'));
 }
});
test('注册局注销的事件、事务及文件清理入口归属对应模块',()=>{
 const owner=layout.registryCleanup;
 assert.match(source(owner.events),/pub fn collect_entity_projection_cids/u);
 const projection=source(owner.projection);
 assert.match(projection,/async fn directory_changes\([\s\S]*?let changes = collect_entity_projection_cids\(&events\)\?;/u);
 assert.match(projection,/async fn project_entities_once\([\s\S]*?let changes = onstate::client::indexer::event_parser::collect_entity_projection_cids\(&events\)\?;/u);
 assert.match(source(owner.projection),/registry_projection::deregister\(&mut tx/u);
 assert.doesNotMatch(source(owner.projection),/remove_file\(|fn remove_deregistered/u);
 assert.match(source(owner.files),/registry_projection::claim\(conn\)/u);
 assert.match(source(owner.files),/registry_projection::finish\(conn, &file\)/u);
 assert.match(source(owner.database),/pub mod registry_projection/u);
 assert.match(source(owner.schema),/DELETE FROM audit WHERE target_cid=\$1 AND province_code=ANY/u);
 assert.match(source(owner.schema),/CREATE TABLE filecleanup/u);
});
test('仓库消费者不再引用退役输入，Runtime继续使用既有冻结行政区产物',()=>{
 const paths=layout.consumerRoots.flatMap(path=>files(join(root,path))).filter(path=>/\.(?:rs|ts|tsx|py|mjs|json|toml|ya?ml|md)$/u.test(path));
 for(const file of paths){
  const text=readFileSync(file,'utf8');
  for(const pattern of layout.consumerPatterns)assert.doesNotMatch(text,new RegExp(pattern,'u'),relative(root,file));
 }
 const area=readFileSync(join(root,'runtime/genesis/country/area.rs'),'utf8');
 assert.match(area,/include_bytes!\("area_data\.bin"\)/u);
 assert.ok(statSync(join(root,'runtime/genesis/country/area_data.bin')).size>0);
 // 只断言退役工具不存在，不重建或改写冻结产物。 / Only assertions decommissioned tools do not exist, and do not rebuild or rewrite frozen artifacts.
 for(const name of ['gen_area_data.py','rederive_accounts.py'])assert.equal(existsSync(join(root,'runtime/genesis',name)),false);
});

test('十二项修复保留统一分配、上传约束与真实路由语法',()=>{
 for(const name of layout.retiredDefinitions)assert.deepEqual(definitionOwners('fn',name),[],name);
 const routes=source('src/http.rs');
 assert.doesNotMatch(routes,/\.route\(\s*"[^"\n]*\/:\w+/u);
 const uploadOwners=new Set(expected.routes.filter(route=>layout.uploadRoutes.includes(route.path)).map(route=>route.owner));
 const declarations=[...uploadOwners].map(owner=>source(routeSource(owner))).join('\n');
 assert.equal([...declarations.matchAll(/\.layer\(nodeon::upload_body_limit\(\)\)/gu)].length,layout.uploadRoutes.length);
 for(const path of layout.uploadRoutes)assert.ok(expected.routes.some(route=>route.path===path&&route.methods.includes('post')),path);
 assert.match(source('../node/on/src/tx.rs'),/crate::chain_url::rpc_http_client\(\)/u);
 assert.match(source('registry/src/projection.rs'),/projection::commit_projection_batch/u);
});
test('宿主生产装配和公开前端不再静态编译其他业务模块',()=>{
 const shared=source('src/main.rs');
 assert.doesNotMatch(shared,/#\[path = "\.\.\/\.\.\/(?:registry|legislation|private|judicial)\//u);
 for(const file of files(join(onstate,'src/frontend')).filter(file=>/\.(?:ts|tsx)$/u.test(file)&&!/\.test\.tsx?$/u.test(file))){
  const text=readFileSync(file,'utf8');
  assert.doesNotMatch(text,/from\s*['"]\.\.\/\.\.\/(?:registry|legislation|private|judicial)\/frontend\//u,file);
 }
 assert.match(source('src/http.rs'),/verify_frontend\(&directory, &description\)/u);
 assert.match(source('../node/on/src/modules.rs'),/drop\(child\.stdin\.take\(\)\)/u);
});

test('宿主发现清单覆盖链上中国发布目录，旧整包可以独立升级宿主',()=>{
 const host=source('src/http.rs');
 const idsFor=name=>[...(new RegExp('const '+name+'[^=]+= &\\[([^\\]]+)\\];','u').exec(host)?.[1]??'')
  .matchAll(/"([^"]+)"/gu)].map(([,id])=>id);
 const required=idsFor('REQUIRED_BUNDLED_MODULES');
 const optional=idsFor('OPTIONAL_BUNDLED_MODULES');
 const expected=moduleIds.filter(id=>id!=='onstate'&&moduleRelease(id).group==='onstate').sort();
 assert.deepEqual([...required,...optional].sort(),expected);
 assert.deepEqual(optional,['nrc','prc','prb']);
 assert.match(host,/REQUIRED_BUNDLED_MODULES\.iter\(\)\.any\(\|id\| !versions\.contains_key\(\*id\)\)/u);
 assert.match(host,/REQUIRED_BUNDLED_MODULES\.contains\(&id\) \|\| OPTIONAL_BUNDLED_MODULES\.contains\(&id\)/u);
});


function assertBundledModuleVersion(catalog, module, description, headers) {
 const entries=catalog.filter(entry=>entry.id===module.id && entry.group==='onstate');
 assert.equal(entries.length,1,'整包必须唯一声明 '+module.id+' 的版本');
 const [{version}]=entries;
 assert.equal(version,module.version,'整包和独立交付须使用同一源码版本');
 assert.equal(description.id,module.id);
 assert.equal(description.version,version,'后端声明必须与整包清单一致');
 for(const header of headers) assert.deepEqual(header,{id:module.id,version,interface_version:description.interface_version});
}

test('整包内置版本与程序和前端交付完全一致',()=>{
 const module={id:'registry',version:'1.0.1'};
 const catalog=[{id:module.id,group:'onstate',version:'1.0.1'}];
 const description={id:module.id,version:'1.0.1',interface_version:3};
 assert.doesNotThrow(()=>assertBundledModuleVersion(catalog,module,description,[description,description]));
 assert.throws(()=>assertBundledModuleVersion(catalog,module,{...description,version:'1.0.0'},[description]));
 assert.throws(()=>assertBundledModuleVersion(catalog,module,description,[{...description,version:'1.0.0'}]));
 assert.throws(()=>assertBundledModuleVersion([...catalog,...catalog],module,description,[description]));
});

// 编译阶段显式登记此项；普通测试没有产物输入时跳过，不隐式构建或启动业务服务。 / This item is explicitly registered in the compilation stage; the general test does not skip when there are artifacts input, and the business service is not implicitly built or started.
test('实际模块产物的程序声明与JS/CSS首行逐项一致', {skip: !process.env.ONSTATE_TEST_MODULE_ROOT}, async()=>{
 const directory=process.env.ONSTATE_TEST_MODULE_ROOT;
 assert.ok(isAbsolute(directory));assert.equal(realpathSync(directory),directory);
 const {bundleId,modules:catalog}=JSON.parse(readFileSync(join(dirname(directory),'resources/modules.json'),'utf8'));
 assert.match(bundleId,/^[a-f0-9]{32}$/u);
 assert.ok(Array.isArray(catalog),'整包模块版本清单');
 // Cargo及模块自己的--describe是产物真源，不重建已删除编译脚本的帮助函数。 / Cargo and the module's own--describe is the true source of artifacts, which does not rebuild the help function of the deleted compiled script.
 const cargo=cargoMetadata();assert.equal(cargo.version,1);
 assert.ok(Array.isArray(cargo.workspace_members));
 const packages=cargo.packages;
 const ids=JSON.parse(process.env.ONSTATE_TEST_MODULE_IDS||'null');
 assert.ok(Array.isArray(ids)&&ids.length>0&&new Set(ids).size===ids.length,'必须交付所选实际模块ID');
 for(const id of ids){
  assert.ok(typeof id==='string'&&Object.hasOwn(layout.moduleTargets,id)&&id!=='platform','实际Cargo模块目标');
  const manifest=join(onstate,id,'Cargo.toml');
  const pkg=packages.find(value=>resolve(value.manifest_path)===manifest);assert.ok(pkg,id);
  assert.ok(cargo.workspace_members.includes(pkg.id));
  const binaries=pkg.targets.filter(value=>value.kind.includes('bin'));assert.equal(binaries.length,1,id);
  const target=binaries[0];assert.equal(target.name,'onstate-'+id);
  assert.ok(isAbsolute(target.src_path)&&existsSync(target.src_path));
  assert.equal(realpathSync(target.src_path),target.src_path);
  assert.ok(relative(dirname(manifest),target.src_path).split(sep).every(part=>part&&part!=='..'));
  const frontend=resolve(dirname(manifest),pkg.metadata.onstate.frontend);
  assert.equal(realpathSync(frontend),frontend);
  assert.ok(relative(onstate,frontend).split(sep).every(part=>part&&part!=='..'));
  const frontendPackage=JSON.parse(readFileSync(join(frontend,'package.json'),'utf8'));
  assert.equal(frontendPackage.version,pkg.version);assert.ok(frontendPackage.exports);
  const base=join(directory,id),executable=join(base,target.name+(process.platform==='win32'?'.exe':''));
  assert.equal(realpathSync(base),base);assert.equal(realpathSync(executable),executable);
  const description=JSON.parse(execFileSync(executable,['--describe'],{encoding:'utf8',timeout:10000,maxBuffer:1024*1024}));
  assert.equal(description.id,id);
  assert.match(description.version,/^\d+\.\d+\.\d+$/u);
  assert.ok(Number.isSafeInteger(description.interface_version));
  const version=/pub(?:\(crate\))? const MODULE_INTERFACE_VERSION: u32 = (\d+);/u.exec(source('../node/on/src/modules.rs'));
  assert.ok(version,'公共接口版本真源');assert.equal(description.interface_version,Number(version[1]));
  assert.ok(typeof description.frontend_source==='string'&&description.frontend_source.startsWith('frontend/'));
  assert.ok(description.frontend_source.split(/[\\/]/u).every(part=>part&&part!=='.'&&part!=='..'));
  assert.ok(Array.isArray(description.frontend_exports)&&description.frontend_exports.length>0);
  assert.equal(new Set(description.frontend_exports).size,description.frontend_exports.length);
  assert.ok(description.frontend_exports.every(value=>typeof value==='string'&&/^[A-Za-z0-9_]+$/u.test(value)));
  const headers=['module.js','module.css'].map(name=>{
   const path=join(base,'frontend',name);assert.equal(realpathSync(path),path);
   const header=readFileSync(path,'utf8').split(/\r?\n/u)[0];
   assert.ok(header.startsWith('/*onstate:')&&header.endsWith('*/'),name);
   return JSON.parse(header.slice(10,-2));
  });
  assertBundledModuleVersion(catalog,{id,version:moduleBuildVersion(id)},description,headers);
 }
});

test('默认节点保留基准命令开关、完整元数据依赖及生产防护',()=>{
 const manifest=readFileSync(join(root,'node/Cargo.toml'),'utf8');
 assert.match(manifest,/^default = \["std"\]$/mu);
 assert.match(manifest,/^custom-protocol = \["tauri\/custom-protocol"\]$/mu);
 assert.match(manifest,/^frame-benchmarking-cli = \{ workspace = true, default-features = true \}$/mu);
 assert.match(manifest,/^nodeon = \{ path = "on", features = \["desktop-host"\] \}$/mu);
 assert.doesNotMatch(manifest,/^onstate\s*=/mu);
 assert.match(manifest,/"pallet-staking\/try-runtime"/u);
 assert.match(manifest,/"frame-benchmarking-cli\/runtime-benchmarks"/u);
 assert.match(readFileSync(join(root,'node/src/lib.rs'),'utf8'),/#\[cfg\(feature = "runtime-benchmarks"\)\]\s*pub mod benchmarks;/u);
 assert.match(readFileSync(join(root,'node/src/cli.rs'),'utf8'),/#\[cfg\(feature = "runtime-benchmarks"\)\]\s*#\[command\(subcommand\)\]\s*Benchmark\(/u);
 assert.match(readFileSync(join(root,'node/src/command.rs'),'utf8'),/#\[cfg\(feature = "runtime-benchmarks"\)\]\s*Some\(crate::cli::Subcommand::Benchmark/u);
 assert.match(readFileSync(join(root,'node/guard/Cargo.toml'),'utf8'),/^frame-benchmarking = /mu);
 assert.match(readFileSync(join(root,'node/guard/src/policy.rs'),'utf8'),/dyn frame_benchmarking::Benchmark<runtime::Block>/u);
});

test('机构实现集中在单一文件，保留原公共入口',()=>{
 const entry=source('../node/on/src/orgs.rs');
 assert.match(entry,/pub(?:\(crate\))? use /u);
 for(const name of ['create_account','derive_account_bytes','get_institution','ensure_institution_visible_to_admin'])
  assert.deepEqual(definitionOwners('fn',name),['../node/on/src/orgs.rs']);
 assert.deepEqual(definitionOwners('const','PARTITIONED_TABLES'),[]);
 assert.match(readFileSync(join(root,'crates/onpsql/src/db.rs'),'utf8'), /const PARTITIONED_TABLES:/u);
 assert.deepEqual(readdirSync(join(root,'crates/onpsql/src')).sort(),['db.rs','institution.rs','lib.rs']);
 assert.equal(existsSync(join(onstate,'src/institutions')),false);
 assert.match(source('../node/on/src/lib.rs'),/#\[path = "orgs\.rs"\]\s*pub mod institutions;/u);
});

test('五套自动化的主缓存键和恢复键读取迁移后的两个锁文件',()=>{
 for(const platform of ['macos','windows','linuxamd','linuxarm','wasm']){
  const file=join(root,'.github','workflows',platform+'.yml');
  const workflow=readFileSync(file,'utf8');
  const keys=workflow.split('\n').filter(line=>line.includes('hashFiles(')&&/\b(?:key|restore-keys):/u.test(line));
  assert.equal(keys.length,2,file);
  for(const key of keys)for(const app of ['private','personal']){
   const lock='onapp/'+app+'/frontend/package-lock.json';
   assert.ok(existsSync(join(root,lock)),lock);
   assert.ok(key.includes(lock),file);
   assert.ok(!key.includes('onstate/'+app+'/frontend/package-lock.json'),file);
  }
 }
});

test('清算行浏览器工作台、公共层和应用宿主均不解析桌面依赖',()=>{
 const forbidden=/^(?:tauri(?:-\S+)?|nodeoffbank|nodeinstitution|nodeclient|nodedesktop) /mu;
 for(const [pkg,...flags] of [['nodeon'],['onapp-offbank'],['onapp'],['onapp','--no-default-features','--features','offbank']]){
  const packages=execFileSync(process.env.CARGO||'cargo',
   ['--config','config.toml','tree','--offline','--locked','-p',pkg,'--edges','normal,build,dev',
    '--target','all','--prefix','none','--format','{p}',...flags],
   {cwd:root,encoding:'utf8',maxBuffer:16*1024*1024});
  assert.equal(packages.match(forbidden)?.[0],undefined,pkg);
 }
 for(const path of ['frontend/package.json','frontend/package-lock.json','build.mjs']){
  assert.doesNotMatch(readFileSync(join(root,'onapp/offbank',path),'utf8'),/@tauri-apps\/|\btauri\b/i);
 }
 for(const dir of ['node/frontend/on','onapp/offbank/frontend']){
  for(const file of readdirSync(join(root,dir)).filter(name=>/\.tsx?$/.test(name))){
   assert.doesNotMatch(readFileSync(join(root,dir,file),'utf8'),/@tauri-apps\/|__TAURI__/);
  }
 }
 assert.doesNotMatch(readFileSync(join(root,'node/on/src/on.rs'),'utf8'),/\boffbank_(?:funds|payment)\b/);
});

// 用真实生产入口和分包执行启动，不从Vitest注入构建常量。
test('实际生产宿主启动包含语言资源且渲染登录页', {skip: !process.env.ONSTATE_TEST_HOST_ROOT}, async () => {
 const {createRequire}=await import('node:module');
 const {SourceTextModule}=await import('node:vm');
 const require=createRequire(join(root,'node/frontend/package.json'));
 const {JSDOM}=require('jsdom');
 const work=resolve(process.env.ONSTATE_TEST_HOST_ROOT);
 assert.ok(work.startsWith(join(root,'target/test')+sep));
 for(const kind of ['onstate','private','personal']){
  const dist=kind==='onstate'?join(work,kind,'onstate-frontend/dist'):join(work,kind,'resources/onapp-bin/frontend');
  const html=readFileSync(join(dist,'index.html'),'utf8');
  const entry=html.match(/<script[^>]*src="([^"]+)"/u)?.[1]; assert.ok(entry);
  const dom=new JSDOM(html,{url:kind==='onstate'?'https://onstate.example/?module=registry':'https://'+kind+'.example/',runScripts:'outside-only',pretendToBeVisual:true});
  const context=dom.getInternalVMContext();
  const errors=[];
  Object.assign(context,{TextEncoder,TextDecoder,AbortController,AbortSignal,Request,Response,Headers,IS_REACT_ACT_ENVIRONMENT:false});
  context.console={...console,error:(...args)=>errors.push(args.map(String).join(' '))};
  context.matchMedia=()=>({matches:false,addListener(){},removeListener(){},addEventListener(){},removeEventListener(){}});
  context.fetch=async path=>new Response(JSON.stringify(String(path).includes('/api/onapp/host/boot')
   ?{moduleId:kind,name:kind==='private'?'私权机构':'个人应用',signed:false,links:[],workbench:'/'}
   :{code:0,data:{modules:[]}}),{headers:{'content-type':'application/json'}});
  const modules=new Map();
  const moduleFor=file=>{
   if(modules.has(file))return modules.get(file);
   assert.ok(file.startsWith(dist+sep));
   const source=readFileSync(file,'utf8');
   assert.ok(!source.includes('__LANGUAGE_CATALOG__'),'生产分包遗留未注入语言常量 '+file);
   const module=new SourceTextModule(source,{context,identifier:file,initializeImportMeta:meta=>{meta.url='file://'+file;},importModuleDynamically:async(specifier,from)=>{
    const child=moduleFor(resolve(dirname(from.identifier),specifier));
    if(child.status==='unlinked')await child.link(linker);
    if(child.status==='linked')await child.evaluate();
    return child;
   }});modules.set(file,module);return module;
  };
  const linker=(specifier,from)=>moduleFor(resolve(dirname(from.identifier),specifier));
  try{
   const module=moduleFor(join(dist,entry.replace(/^\/onapp-assets\//u,'').replace(/^\//u,'')));
   await module.link(linker);await module.evaluate();
   const end=Date.now()+5000;
   while(!dom.window.document.querySelector('.citizen-login-page')&&Date.now()<end)await new Promise(resolve=>setTimeout(resolve,20));
   assert.ok(dom.window.document.querySelector('.citizen-login-page'),kind+' 未渲染登录页 '+errors.join('\n'));
   assert.ok(!errors.some(text=>text.includes('ReferenceError')||text.includes('__LANGUAGE_CATALOG__')),errors.join('\n'));
  }finally{dom.window.close();}
 }
});

test('桌面治理只保留公开提案读取与任职入口，写入仍通过链上工作台',()=>{
 const entry=source('../node/src/lib.rs');
 const desktop=source('../node/frontend/proposal/api.ts');
 for(const command of [
  'build_vote_request','build_joint_vote_request','submit_vote',
  'build_multisig_transfer_request','submit_multisig_transfer',
  'build_multisig_confirmation','submit_multisig_confirmation',
  'build_multisig_safety_fund_request','submit_multisig_safety_fund',
  'build_grandpa_key_change_request','build_grandpa_key_approval','accept_grandpa_key_approval',
  'prepare_grandpa_key_submission','submit_grandpa_key_change','get_grandpa_key_change_status',
  'get_pow_difficulty_params','build_propose_upgrade_request','submit_propose_upgrade',
 ]){
  assert.ok(!entry.includes(command),command);
  assert.ok(!desktop.includes(command),command);
 }
 for(const command of ['get_institution_proposal_page','get_proposal_detail','get_proposal_display']){
  assert.ok(entry.includes(command) && desktop.includes(command),command);
 }
 assert.match(entry,/nodeinstitution::commands::get_institution_roles/u);
 const detail=source('../node/frontend/proposal/detail.tsx');
 assert.doesNotMatch(detail,/VoteSigningFlow|readPendingFrozenVote|setVotingTicket|roleSigners/u);
 for(const dir of ['multisig','upgrade','grandpa']){
  assert.ok(!existsSync(join(root,'node/frontend',dir)),dir);
 }
 const styles=source('../node/frontend/desktop/styles.css');
 assert.doesNotMatch(styles,/\.vote-signing-modal|\.vote-success/u);
 assert.match(styles,/\.transfer-signing-modal\.signature-flow-modal/u);
 // 专用页面跟随独立工作台，Node 层仅保留业务执行和两个产品共用的浏览器能力。
 assert.ok(!existsSync(join(root,'node/frontend/on/governance.tsx')));
 assert.doesNotMatch(source('src/frontend/index.ts'),/node\/frontend\/on\/governance|ReserveGovernance/u);
 for(const [owner, entry] of Object.entries(layout.reserveWorkspaces)){
  const folder=owner+'/frontend/';
  const view=source(folder+'workspace.tsx');
  const workbench=source(folder+'workbench.tsx');
  const roster=source(folder+'assignments.tsx');
  const directory=source(folder+'directory.tsx');
  const styles=source(folder+'assignments.css');
  assert.match(view,/function ReserveTabs/u);
  assert.match(view,/import \{ ReserveAssignments \} from '\.\/assignments'/u);
  assert.ok(workbench.includes(entry.proposalCardClass));
  assert.ok(roster.includes(entry.roster.roleCode));
  assert.match(roster,/length: roster.seats/u);
  assert.match(styles,/grid-template-columns: repeat\(3, minmax\(0, 1fr\)\)/u);
  assert.doesNotMatch(view+workbench+directory+roster,/查看及签署付款|下一页付款|>刷新<|PublicGovernanceWorkbench|node\/frontend\/institution/u);
  if(entry.provincePicker){
   const province=source(folder+'province.tsx');
   assert.match(province,/export function ProvincePicker/u);
   assert.match(province,/position: fixed; top: 64px; bottom: 24px;/u);
  }
  const publicExport = owner[0].toUpperCase()+owner.slice(1)+'PublicWorkspace';
  assert.ok(view.includes('export function '+publicExport));
  assert.ok(source(routeSource(owner)).includes('"'+publicExport+'"'));
  assert.doesNotMatch(view,/HistoricalBallotWorkspace/u);
 }
 const workspace=source('src/frontend/workspace.tsx');
 assert.doesNotMatch(workspace,/使用历史票据表决|历史票据登录|原冻结岗位代码|查看及签署付款|PublicGovernanceWorkbench/u);
 assert.match(workspace,/publicGovernanceView/u);
 const handlers=source('../node/on/src/governance.rs');
 assert.match(handlers,/nodemultisig::signing::governance_transfer/u);
 assert.match(handlers,/request::governance_begin/u);
 assert.match(handlers,/nodeupgrade::call::governance_upgrade/u);
 const issuancePackage=cargoMetadata().packages.find(item=>item.name==='nodeissuance');
 assert.equal(issuancePackage?.manifest_path,join(root,'node/issuance/Cargo.toml'));
 assert.ok(!existsSync(join(root,'node','resolutionissue')));
 assert.match(handlers,/nodeissuance::proposal::prepare/u);
});
