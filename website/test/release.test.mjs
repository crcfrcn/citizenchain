// 验证官网正式资产、归档与发布准备的真实性及异常处理。 / Verify the authenticity of website release assets, archives, and publication preparation, including error handling.

import {test} from 'node:test';
import assert from 'node:assert/strict';
import {mkdtempSync,mkdirSync,writeFileSync,readFileSync,rmSync,symlinkSync,chmodSync} from 'node:fs';
import {execFileSync} from 'node:child_process';
import {dirname,join} from 'node:path';
import {fileURLToPath} from 'node:url';
import {constitutionFiles,constitutionTools} from '../scripts/config.mjs';
import {inspectPackage,releaseNames,preparePublication,publishPages,deployPages,verifyProduction} from '../scripts/publish.mjs';
import {createHash} from 'node:crypto';
import {Readable} from 'node:stream';
import {mkdir,mkdtemp,realpath,rm,writeFile} from 'node:fs/promises';
const repository='crcfrcn/citizenchain';

const root=fileURLToPath(new URL('../',import.meta.url));
test('正式外部附件统一准确产品、平台和版本',()=>{
 assert.deepEqual(releaseNames('1.0.12'),['citizenweb-web-v1.0.12.tgz','citizenweb-web-v1.0.12.json','citizenweb-web-v1.0.12.sha256']);assert.throws(()=>releaseNames('1.0.12\n'));
});
test('官方tar解包拒绝链接和父目录成员',t=>{
 const parent=join(root,'target/test');mkdirSync(parent,{recursive:true});const work=mkdtempSync(join(parent,'archive-'));t.after(()=>rmSync(work,{recursive:true,force:true}));
 writeFileSync(join(work,'input'),'synthetic');symlinkSync('input',join(work,'link'));
 for(const [name,args]of [['link',['link']],['parent',['-s',',input,../escape,','input']]]){
  const archive=join(work,name+'.tgz');execFileSync('/usr/bin/tar',['-czf',archive,'-C',work,...args]);assert.throws(()=>inspectPackage(readFileSync(archive),Buffer.from('{}'),Buffer.from(''),'1.0.12','a'.repeat(40)));
 }
});
test('损坏归档不会变成空的成功产物',()=>{assert.throws(()=>inspectPackage(Buffer.from('invalid archive'),Buffer.from('{}'),Buffer.from(''),'1.0.12','a'.repeat(40)));});

// 发布测试使用自有合成正式包，归档生成与模拟部署均不进入发布执行文件。 / Publication tests use owned synthetic release packages; archive generation and simulated deployment never enter the publication executable.
const workflow='.github/workflows/website.yml';
const previousId='00000000-0000-4000-8000-000000000001';
const priorVersion='1.0.19',priorSource='b'.repeat(40);
const productionMarker=(version,source)=>({product_id:'citizenweb',delivery_channel:'web',software_version:version,git_commit_sha:source});
const pagesDeployment=(version,source,id=previousId)=>({
 id,project_name:'citizenweb',environment:'production',latest_stage:{name:'deploy',status:'success'},
 created_on:new Date().toISOString(),deployment_trigger:{metadata:{branch:'main',commit_hash:source,commit_message:'公民官网·Web·v'+version}}
});
const pagesResult=(...result)=>Response.json({success:true,result});

const wranglerLock={version:'4.121.0',resolved:'https://registry.npmjs.org/wrangler/-/wrangler-4.121.0.tgz',integrity:'sha512-fixture'};
const digest=bytes=>createHash('sha256').update(bytes).digest('hex');
const stable=value=>Array.isArray(value)?`[${value.map(stable).join(',')}]`:value&&typeof value==='object'?`{${Object.keys(value).sort().map(key=>JSON.stringify(key)+':'+stable(value[key])).join(',')}}`:JSON.stringify(value);
 const names=releaseNames('1.0.0');
 function fixture({manifestFields={}}={}){
  const source='a'.repeat(40),version='1.0.0',tag='公民官网·Web·v1.0.0';
  const fileBytes=new Map([['package.json',Buffer.from(JSON.stringify({version,devDependencies:{wrangler:'4.121.0'}}))],
   ['package-lock.json',Buffer.from(JSON.stringify({version,packages:{'':{version},'node_modules/wrangler':wranglerLock}}))],
   ['dist/index.html',Buffer.from('<html>synthetic</html>')],['dist/app.js',Buffer.from('synthetic')],
   ['dist/assets/Whitepaper.js',Buffer.from('synthetic-whitepaper')]]);
  for(const name of constitutionFiles)fileBytes.set('dist/'+name,Buffer.from('synthetic'));
  const assets=[...fileBytes].filter(([path])=>path.startsWith('dist/')).map(([path,bytes])=>({path,sha256:digest(bytes)})).sort((a,b)=>a.path.localeCompare(b.path));
  const assets_sha256=digest(Buffer.from(stable(assets)));
  fileBytes.set('dist/citizenweb-release.json',Buffer.from(JSON.stringify({product_id:'citizenweb',delivery_channel:'web',software_version:version,git_commit_sha:source,assets_sha256})));
  const entries=[...fileBytes].map(([path,bytes])=>({path,sha256:digest(bytes)})).sort((a,b)=>a.path.localeCompare(b.path));
  const manifest=Buffer.from(JSON.stringify({product_id:'citizenweb',delivery_channel:'web',software_version:version,git_commit_sha:source,tools:{node:'25.2.1',npm:'11',vite:'8',wrangler:'4',...constitutionTools},assets_sha256,files:entries,...manifestFields}));
  fileBytes.set('release-manifest.json',manifest);
  const sums=Buffer.from([...entries,{path:'release-manifest.json',sha256:digest(manifest)}].sort((a,b)=>a.path.localeCompare(b.path)).map(row=>row.sha256+'  '+row.path).join('\n')+'\n');fileBytes.set('SHA256SUMS',sums);
  const base=fileURLToPath(new URL('../target/test/',import.meta.url));mkdirSync(base,{recursive:true});const work=mkdtempSync(join(base,'release-fixture-')),payload=join(work,'files');mkdirSync(payload);
  let archive;try{for(const [name,bytes]of fileBytes){const file=join(payload,name);mkdirSync(dirname(file),{recursive:true});writeFileSync(file,bytes);}
   const file=join(work,'package.tgz');execFileSync('/usr/bin/tar',['-czf',file,'--format','ustar','-C',payload,'dist','package.json','package-lock.json','release-manifest.json','SHA256SUMS']);archive=readFileSync(file);
  }finally{rmSync(work,{recursive:true,force:true});}
  const body=new Map([[names[0],archive],[names[1],manifest],[names[2],sums]]);
  const run={id:42,run_attempt:1,path:workflow,repository:{full_name:repository},head_branch:'main',event:'workflow_dispatch',status:'completed',conclusion:'success',head_sha:source};
  const release={id:7,tag_name:tag,body:'<!-- automation:'+JSON.stringify({version,run_id:42,run_attempt:1})+' -->',draft:false,prerelease:false,target_commitish:source,assets:names.map((name,index)=>({id:index+1,name,state:'uploaded',size:body.get(name).length,digest:'sha256:'+digest(body.get(name)),url:`https://api.github.com/repos/${repository}/releases/assets/${index+1}`}))};
  const request=async path=>path==='actions/runs/42'?run:path.startsWith('actions/workflows/website.yml/runs?')?{workflow_runs:[run]}:path.startsWith('releases?')?[release]:path.startsWith('git/ref/tags/')?{ref:'refs/tags/'+tag,object:{type:'commit',sha:source}}:{body:Readable.from([body.get(release.assets.find(asset=>asset.url===path)?.name)])};
  return {run,release,body,request};
 }
 test('默认公开读取复用gh认证并完整保留大JSON与二进制附件，读取失败不降级匿名',async t=>{
  const parent=join(root,'target/test');mkdirSync(parent,{recursive:true});
  const work=mkdtempSync(join(parent,'authenticated-release-'));t.after(()=>rmSync(work,{recursive:true,force:true}));
  const f=fixture();f.run.padding='x'.repeat(70_000);
  writeFileSync(join(work,'responses.json'),JSON.stringify({run:f.run,release:f.release,body:Object.fromEntries([...f.body].map(([name,bytes])=>[name,bytes.toString('base64')]))}));
  writeFileSync(join(work,'gh'),'#!'+process.execPath+'\n'+String.raw`
import {readFileSync,existsSync,appendFileSync} from 'node:fs';
import {dirname,join} from 'node:path';
import assert from 'node:assert/strict';
const root=dirname(process.argv[1]),args=process.argv.slice(2);
assert.deepEqual(args.slice(0,3),['api','--method','GET']);assert.equal(process.env.GH_HOST,'github.com');
assert.equal(process.env.GH_PROMPT_DISABLED,'1');assert.ok(!args.includes('synthetic-gh-credential'));
appendFileSync(join(root,'calls.jsonl'),JSON.stringify(args)+'\n');
if(existsSync(join(root,'mode'))){const mode=readFileSync(join(root,'mode'),'utf8');if(mode==='oversized')process.stdout.write('x'.repeat(8*1024**2+1));else{process.stderr.write('synthetic authentication failure');process.exitCode=7;}}
else{const data=JSON.parse(readFileSync(join(root,'responses.json'))),url=new URL(args[3]),path=url.pathname.replace('/repos/crcfrcn/citizenchain/','');
 assert.equal(url.origin,'https://api.github.com');
 const value=path==='actions/workflows/website.yml/runs'?{workflow_runs:[data.run]}:path==='releases'?[data.release]:path.startsWith('git/ref/tags/')?{ref:'refs/tags/'+data.release.tag_name,object:{type:'commit',sha:data.run.head_sha}}:undefined;
 if(value)process.stdout.write(JSON.stringify(value));else{assert.equal(args[5],'Accept: application/octet-stream');const asset=data.release.assets.find(a=>a.url===url.href);assert.ok(asset);process.stdout.write(Buffer.from(data.body[asset.name],'base64'));}}
`);chmodSync(join(work,'gh'),0o700);
  const previousPath=process.env.PATH,previousToken=process.env.GH_TOKEN;
  process.env.PATH=work+':'+previousPath;process.env.GH_TOKEN='synthetic-gh-credential';
  try{
   const proof=await preparePublication();assert.equal(proof.version,'1.0.0');assert.equal(proof.assets.length,3);assert.equal(proof.archive_files,11);
   assert.equal(readFileSync(join(work,'calls.jsonl'),'utf8').trim().split('\n').length,6);
   writeFileSync(join(work,'mode'),'failure');await assert.rejects(preparePublication(),/synthetic authentication failure/u);
   writeFileSync(join(work,'mode'),'oversized');await assert.rejects(preparePublication(),/读取超限/u);
  }finally{process.env.PATH=previousPath;if(previousToken===undefined)delete process.env.GH_TOKEN;else process.env.GH_TOKEN=previousToken;}
 });
 test('成功Web自动化的三件正式资产与全部归档成员独立验真',async()=>{
  const value=await preparePublication({request:fixture().request});assert.equal(value.archive_files,11);assert.equal(value.assets.length,3);assert.equal(value.version,'1.0.0');
  assert.equal(value.tag,'公民官网·Web·v1.0.0');assert.deepEqual(value.assets.map(asset=>asset.name),names);
 });
 test('归档缺失、来源错配与重复成功Run均拒绝',async()=>{
  assert.throws(()=>inspectPackage(Buffer.from('not-gzip'),Buffer.from('{}'),Buffer.from(''),'1.0.0','a'.repeat(40)),/解压失败/u);
  const wrongIdentity=fixture();wrongIdentity.run.head_sha='invalid';await assert.rejects(preparePublication({request:wrongIdentity.request}),/身份/u);
  const oldRepository=fixture();oldRepository.run.repository.full_name='crcfrcn/citizenweb';
  await assert.rejects(preparePublication({request:oldRepository.request}),/缺少成功自动化/u);
  const broken=fixture();broken.body.set(names[0],Buffer.from('damaged'));
  await assert.rejects(preparePublication({request:broken.request}),/回读/u);
  await assert.rejects(preparePublication({request:async path=>path.startsWith('actions/')?{workflow_runs:[{path:workflow,repository:{full_name:repository},head_branch:'main',event:'workflow_dispatch',status:'completed',conclusion:'success'},{path:workflow,repository:{full_name:repository},head_branch:'main',event:'workflow_dispatch',status:'completed',conclusion:'success'}]}:[]}),/唯一/u);
 });
 test('公开候选字段闭集拒绝越界输入',()=>{
  assert.equal(names.length,3);
  const invalid=fixture({manifestFields:{unknown:true}});
  assert.throws(()=>inspectPackage(invalid.body.get(names[0]),invalid.body.get(names[1]),invalid.body.get(names[2]),'1.0.0',invalid.run.head_sha),/清单身份无效/u);
 });
 test('仅成功的当前正式构建进入部署并验收生产版本',async()=>{
  const source=fixture(),proof=await preparePublication({request:source.request});
  let calls=0,verified=0,waits=0;
  const previous=pagesDeployment(priorVersion,priorSource);
  const failed={...pagesDeployment(proof.version,proof.source_sha,'00000000-0000-4000-8000-000000000002'),latest_stage:{name:'deploy',status:'failure'}};
  const credentials={account:'a'.repeat(32),token:'synthetic-deployment-credential'};
  const deploy=async request=>{
   calls++;
   assert.equal(request.release_tag,proof.tag);
   assert.equal(request.archive_sha256,proof.assets[0].sha256);
   assert.equal(request.previous_deployment_id,previous.id);
   return {product_id:'citizenweb',platform:'web',release_tag:proof.tag,source_sha:proof.source_sha,project:'citizenweb',deployed:true};
  };
  const options={build:{id:42,attempt:1,version:proof.version},runID:'123456789',credentials,
   request:source.request,deploy,pause:async()=>{waits++;source.run.status='completed';},
   cloudRequest:async url=>{
    assert.match(url,/deployments\?env=production&per_page=25&page=1$/u);
    return pagesResult(failed,previous);
   },
   productionRequest:async()=>Response.json(productionMarker(priorVersion,priorSource)),
   verify:async candidate=>{verified++;assert.equal(candidate.source_sha,proof.source_sha);}
  };
  source.run.status='in_progress';
  assert.equal((await publishPages(options)).deployed,true);
  assert.deepEqual([calls,verified,waits],[1,1,1]);

  await assert.rejects(publishPages({...options,build:{...options.build,attempt:2}}),/身份无效/u);
  await assert.rejects(publishPages({...options,build:{...options.build,version:'1.0.99'}}),/版本.*不一致/u);
  await assert.rejects(publishPages({...options,cloudRequest:async()=>new Response(null,{status:403})}),/HTTP 403/u);
  await assert.rejects(publishPages({...options,cloudRequest:async()=>pagesResult({...previous,environment:'preview'})}),/生产部署/u);
  await assert.rejects(publishPages({...options,productionRequest:async()=>Response.json(productionMarker('1.0.18',priorSource))}),/生产部署/u);
  const newer={...source.run,id:43,run_number:2};source.run.run_number=1;
  await assert.rejects(publishPages({...options,request:path=>path.startsWith('actions/workflows/')
   ?{workflow_runs:[newer,source.run]}:source.request(path)}),/更新的成功自动化/u);
  source.run.conclusion='failure';
  await assert.rejects(publishPages(options),/未成功/u);
  assert.deepEqual([calls,verified],[1,1]);
  source.run.conclusion='success';

  const repeated=pagesDeployment(proof.version,proof.source_sha);
  assert.equal((await publishPages({...options,cloudRequest:async()=>pagesResult(repeated),
   productionRequest:async()=>Response.json(productionMarker(proof.version,proof.source_sha))})).deployment_id,previous.id);
  assert.deepEqual([calls,verified],[1,2]);
  await assert.rejects(publishPages({...options,verify:async()=>{throw Error('线上标记仍是旧版');}}),
   error=>error.constructor.name==='ProductionReadbackError'&&/旧版/u.test(error.message));
 });

 test('公开生产标记须同时匹配正式版本和提交',async()=>{
  const proof={version:'1.0.20',source_sha:'a'.repeat(40)};
  const marker={product_id:'citizenweb',delivery_channel:'web',software_version:proof.version,git_commit_sha:proof.source_sha};
  let reads=0;
  await verifyProduction(proof,{pause:async()=>{},request:async url=>{
   assert.equal(url,'https://www.crcfrcn.com/citizenweb-release.json');
   return Response.json(++reads===1?{...marker,software_version:'1.0.19'}:marker);
  }});
  assert.equal(reads,2);
  await assert.rejects(verifyProduction(proof,{pause:async()=>{},request:async()=>Response.json({...marker,git_commit_sha:'b'.repeat(40)})}),/回读不一致/u);
 });
 // 本产品上传回归使用已存在的合成正式包；所有云读取与工具调用均由本用例模拟。 / Upload regression tests use an existing synthetic release package; this test mocks every cloud read and tool invocation.
 async function pagesExecutionFixture(t){
  const base=fileURLToPath(new URL('../target/publish/web/',import.meta.url));await mkdir(base,{recursive:true});
  const work=await realpath(await mkdtemp(join(base,'123456789-')));t.after(()=>rm(work,{recursive:true,force:true}));
  const source=fixture(),proof=await preparePublication({request:source.request});
  const archive=join(work,'fixture.tgz');await writeFile(archive,source.body.get(names[0]));
  execFileSync('/usr/bin/tar',['-xzf',archive,'-C',work,'--no-same-owner','--no-same-permissions']);await rm(archive);
  const toolsRoot=join(work,'existing-tools'),modules=join(toolsRoot,'node_modules');
  const wrangler=join(modules,'wrangler/bin/wrangler.js'),installed=join(modules,'.package-lock.json');
  await mkdir(dirname(wrangler),{recursive:true});await writeFile(wrangler,'synthetic');
  await writeFile(installed,JSON.stringify({packages:{'node_modules/wrangler':wranglerLock}}));
  const latest='00000000-0000-4000-8000-000000000002';
  const payload={schema:1,product_id:'citizenweb',platform:'web',run_id:'123456789',release_tag:proof.tag,source_sha:proof.source_sha,version:proof.version,
   archive_sha256:proof.assets[0].sha256,previous_deployment_id:previousId,work,node_path:await realpath(process.execPath)};
  const credentials={account:'1'.repeat(32),token:'synthetic-pages-credential'},calls=[];let reads=0,mode='success';
  const invoke=async(_node,args,_work,environment,_signal,options={})=>{
   calls.push(args);if(args[0]==='--version')return 'v25.2.1';if(args[1]==='--version')return '4.121.0';
   assert.equal(environment.CLOUDFLARE_API_TOKEN,credentials.token);assert.equal(args.includes(credentials.token),false);assert.deepEqual(options.protectedValues,[credentials.token]);
   if(mode==='tool-failure')throw Error('synthetic upload failure');return '';
  };
  const request=async url=>{
   assert.ok(url.startsWith('https://api.cloudflare.com/client/v4/accounts/'+credentials.account+'/pages/projects/citizenweb'));
   if(!url.includes('/deployments?'))return Response.json({success:true,result:{name:'citizenweb',production_branch:'main',domains:['www.crcfrcn.com']}});
   reads++;
   if(reads===1){
    const current=mode==='changed'?pagesDeployment('1.0.18','c'.repeat(40),latest):pagesDeployment(priorVersion,priorSource);
    const failed={...pagesDeployment(proof.version,proof.source_sha,latest),latest_stage:{name:'deploy',status:'failure'}};
    assert.match(url,/per_page=25&page=1$/u);
    return pagesResult(failed,current);
   }
   assert.match(url,/per_page=1$/u);
   const deployed=pagesDeployment(proof.version,mode==='wrong-source'?'d'.repeat(40):proof.source_sha,latest);
   if(mode==='pages-failure')deployed.latest_stage.status='failure';
   return pagesResult(deployed);
  };
  const productionRequest=async()=>Response.json(mode==='changed'?productionMarker('1.0.18','c'.repeat(40)):productionMarker(priorVersion,priorSource));
  return {payload,credentials,calls,invoke,request,productionRequest,toolsRoot,wrangler,installed,setMode:value=>{mode=value;reads=0;calls.length=0;}};
 }
 test('Pages上传及回读使用本产品入口，凭据不进入命令行',async t=>{
  const f=await pagesExecutionFixture(t),result=await deployPages(f.payload,f.credentials,f);
  assert.equal(result.deployed,true);assert.equal(f.calls.filter(args=>args[1]==='pages').length,1);
  const command=f.calls.find(args=>args[1]==='pages');assert.deepEqual(command.slice(0,4),[f.wrangler,'pages','deploy',join(f.payload.work,'dist')]);
 });
 test('Pages前态变化、工具失败、错误回读和取消均不返回成功',async t=>{
  const f=await pagesExecutionFixture(t);f.setMode('changed');await assert.rejects(deployPages(f.payload,f.credentials,f),/上次生产部署已变化/u);
  assert.equal(f.calls.some(args=>args[1]==='pages'),false);
  f.setMode('tool-failure');await assert.rejects(deployPages(f.payload,f.credentials,f),/synthetic upload failure/u);assert.equal(f.calls.filter(args=>args[1]==='pages').length,1);
  f.setMode('pages-failure');await assert.rejects(deployPages(f.payload,f.credentials,f),error=>error.constructor===Error&&/本轮部署失败/u.test(error.message));
  f.setMode('wrong-source');await assert.rejects(deployPages(f.payload,f.credentials,f),error=>error.constructor.name==='ProductionReadbackError'&&/回读失败/u.test(error.message));
  f.setMode('success');const abort=new AbortController();abort.abort(Error('synthetic cancellation'));
  await assert.rejects(deployPages(f.payload,f.credentials,{...f,signal:abort.signal}),/synthetic cancellation/u);assert.equal(f.calls.length,0);
  await writeFile(f.installed,JSON.stringify({packages:{'node_modules/wrangler':{...wranglerLock,integrity:'sha512-other'}}}));
  await assert.rejects(deployPages(f.payload,f.credentials,f),/本机依赖与正式包锁不一致/u);assert.equal(f.calls.length,0);
  await writeFile(join(f.payload.work,'dist/index.html'),'changed');await assert.rejects(deployPages(f.payload,f.credentials,f),/清单不一致/u);assert.equal(f.calls.length,0);
 });




// 官网发布准备只读成功包与当前生产状态，不调用编译、上传或改变生产轨道。 / Website publication preparation only reads successful packages and current production state, without building, uploading, or changing production state.
