#!/usr/bin/env node
// 核验官网正式发布包，从成功的塔塔自动化部署到 Cloudflare Pages。 / Deploy the verified website release from a successful automation run to Cloudflare Pages.
// 回读部署结果及公开访问状态。 / Read back deployment results and public-access state.

import {createHash} from 'node:crypto';
import {spawn,execFileSync} from 'node:child_process';
import {mkdirSync,mkdtempSync,writeFileSync,readFileSync,rmSync,readdirSync,lstatSync} from 'node:fs';
import {mkdir,mkdtemp,rm,writeFile,realpath,lstat,readFile} from 'node:fs/promises';
import {dirname,join} from 'node:path';
import {fileURLToPath} from 'node:url';
import {setTimeout as delay} from 'node:timers/promises';
import {constitutionFiles,constitutionTools,repository,workflow as workflowFile,releaseName} from './config.mjs';

const workflow='.github/workflows/'+workflowFile;
const productRoot=fileURLToPath(new URL('../',import.meta.url));
// 正式附件是产品公开交付格式；发布独立读取，不导入编译入口或配置执行函数。 / Release attachments are the public delivery format; publication reads them independently without importing build or configuration-execution functions.
const artifactFilePrefix='citizenweb-web-v',artifactSuffixes=['tgz','json','sha256'];
// 只按声明读取同一正式版本的附件名称，不创建产物。 / Read attachment names only from the declared matching release without creating artifacts.
export function releaseNames(version){releaseName(version);return artifactSuffixes.map(suffix=>artifactFilePrefix+version+'.'+suffix);}
const sha=value=>typeof value==='string'&&/^[a-f0-9]{64}$/u.test(value);
const positive=value=>Number.isSafeInteger(value)&&value>0;
const digest=bytes=>createHash('sha256').update(bytes).digest('hex');
const fail=message=>{throw Error('CitizenWeb发布：'+message);};
const exact=(value,keys)=>value&&typeof value==='object'&&!Array.isArray(value)&&Object.keys(value).sort().join('\0')===[...keys].sort().join('\0');
const stable=value=>Array.isArray(value)?`[${value.map(stable).join(',')}]`:value&&typeof value==='object'?`{${Object.keys(value).sort().map(key=>JSON.stringify(key)+':'+stable(value[key])).join(',')}}`:JSON.stringify(value);

async function pages(path,field,request){
 const rows=[];
 for(let page=1;page<=10000;page++){
  const value=await request(path+'?per_page=100&page='+page),items=field?value?.[field]:value;
  if(!Array.isArray(items)||items.length>100)fail('公开分页无效');
  rows.push(...items);if(items.length<100)return rows;
 }
 fail('公开分页未结束');
}

// tar负责格式解析；产品只约束允许的普通成员、大小和目标目录。 / tar parses the format; the product constrains only allowed ordinary members, sizes, and destination directories.
function archiveFiles(bytes){
 const base=fileURLToPath(new URL('../target/publish/',import.meta.url));mkdirSync(base,{recursive:true});
 const work=mkdtempSync(join(base,'inspect-')),archive=join(work,'package.tgz'),output=join(work,'files');
 try{
  writeFileSync(archive,bytes,{mode:0o600});mkdirSync(output);
  // 官方tar读取或解包失败沿用原有错误类别，成员与路径检查继续单独拒绝。 / Official tar read/extraction failures retain existing error categories; member and path checks still reject separately.
  const invoke=args=>{
   try{return execFileSync('/usr/bin/tar',args,{encoding:'utf8',maxBuffer:8*1024**2,stdio:['ignore','pipe','pipe']});}
   catch(error){throw Error('正式归档解压失败：'+error.message,{cause:error});}
  };
  const names=invoke(['-tzf',archive]).trim().split('\n'),seen=new Set();
  if(!names.length||names.length>10000)fail('归档成员数量无效');
  for(const raw of names){const name=raw.replace(/\/$/u,'');
   if(!name||name.startsWith('/')||name.split('/').some(part=>!part||part==='.'||part==='..')||seen.has(name)||!/^(?:dist(?:\/[A-Za-z0-9._/-]+)?|package(?:-lock)?\.json|release-manifest\.json|SHA256SUMS)$/u.test(name))fail('归档成员越界或重复');seen.add(name);
  }
  let total=0;for(const line of invoke(['-tvzf',archive]).trim().split('\n')){
   if(!['-','d'].includes(line[0]))fail('归档禁止链接或特殊文件');
   const size=Number(line.trim().split(/\s+/u)[4]);if(!Number.isSafeInteger(size)||size<0||size>128*1024**2||(total+=size)>256*1024**2)fail('归档成员大小超限');
  }
  invoke(['-xzf',archive,'-C',output,'--no-same-owner','--no-same-permissions']);
  const files=new Map();function visit(directory,prefix=''){for(const name of readdirSync(directory)){const path=join(directory,name),info=lstatSync(path),entry=prefix+name;
   if(info.isDirectory())visit(path,entry+'/');else if(info.isFile()&&info.nlink===1&&info.size>0)files.set(entry,readFileSync(path));else fail('归档文件类型无效');
  }}visit(output);return files;
 }catch(error){fail(error.message.startsWith('正式归档解压失败：')?error.message:'正式归档校验失败：'+error.message);}finally{rmSync(work,{recursive:true,force:true});}
}

export function inspectPackage(bytes,manifestBytes,sumsBytes,version,sourceSHA){
 const files=archiveFiles(bytes);
 if(!files.get('release-manifest.json')?.equals(manifestBytes)||!files.get('SHA256SUMS')?.equals(sumsBytes))fail('正式资产与归档内清单不一致');
 let manifest,marker,source,lock;
 try{manifest=JSON.parse(manifestBytes);marker=JSON.parse(files.get('dist/citizenweb-release.json'));source=JSON.parse(files.get('package.json'));lock=JSON.parse(files.get('package-lock.json'));}catch{fail('正式包JSON无效');}
 if(!exact(manifest,['product_id','delivery_channel','software_version','git_commit_sha','tools','assets_sha256','files'])
   ||manifest.product_id!=='citizenweb'||manifest.delivery_channel!=='web'||manifest.software_version!==version||manifest.git_commit_sha!==sourceSHA
   ||!exact(manifest.tools,['node','npm','vite','wrangler','rust','bindgen'])||Object.values(manifest.tools).some(value=>typeof value!=='string'||!value)
   ||manifest.tools.rust!==constitutionTools.rust||manifest.tools.bindgen!==constitutionTools.bindgen
   ||!sha(manifest.assets_sha256)||!Array.isArray(manifest.files)||manifest.files.length<4)fail('正式清单身份无效');
 const required=['package.json','package-lock.json','dist/index.html','dist/citizenweb-release.json',...constitutionFiles.map(name=>'dist/'+name)],seen=new Set(),assets=[];
 for(const row of manifest.files){
  if(!exact(row,['path','sha256'])||typeof row.path!=='string'||!row.path.match(/^(?:package(?:-lock)?\.json|dist\/[A-Za-z0-9._/-]+)$/u)
   ||row.path.split('/').some(part=>!part||part==='.'||part==='..')||seen.has(row.path)||!sha(row.sha256)||digest(files.get(row.path)||Buffer.alloc(0))!==row.sha256)fail('正式包成员无效');
  seen.add(row.path);if(row.path.startsWith('dist/')&&row.path!=='dist/citizenweb-release.json')assets.push(row);
 }
 if(required.some(path=>!seen.has(path))||files.size!==seen.size+2||files.size!==new Set([...seen,'release-manifest.json','SHA256SUMS']).size
   ||manifest.files.map(row=>row.path).join('\0')!==[...seen].sort((a,b)=>a.localeCompare(b)).join('\0'))fail('正式包成员不完整');
 if(source.version!==version||lock.version!==version||lock.packages?.['']?.version!==version)fail('正式包版本不一致');
 if(digest(Buffer.from(stable(assets)))!==manifest.assets_sha256)fail('静态资源清单摘要不一致');
 if(!exact(marker,['product_id','delivery_channel','software_version','git_commit_sha','assets_sha256'])
  ||stable(marker)!==stable({product_id:'citizenweb',delivery_channel:'web',software_version:version,git_commit_sha:sourceSHA,assets_sha256:manifest.assets_sha256}))fail('公开版本标记不一致');
 const rows=[...manifest.files,{path:'release-manifest.json',sha256:digest(manifestBytes)}].sort((a,b)=>a.path.localeCompare(b.path));
 if(sumsBytes.toString('utf8')!==rows.map(row=>row.sha256+'  '+row.path).join('\n')+'\n')fail('正式摘要表无效');
 return {manifest,files:files.size};
}

async function inspectCandidate({run,release,readTag,readAsset,includeContents=false}){
 if(run?.path!==workflow||run.repository?.full_name!==repository||run.head_branch!=='main'||run.event!=='workflow_dispatch'
  ||run.status!=='completed'||run.conclusion!=='success'||!positive(run.id)||!positive(run.run_attempt)||!/^[a-f0-9]{40}$/u.test(run.head_sha||''))fail('成功自动化身份无效');
 const match=/^公民官网·Web·v(\d+\.\d+\.\d+)$/u.exec(release?.tag_name||'');
 const names=releaseNames(match?.[1]||'0.0.0');
 let automationProof;try{automationProof=JSON.parse(/^<!-- automation:(\{[^\n]*\}) -->$/m.exec(release?.body||'')?.[1]||'null');}catch{fail('正式版本证明无效');}
 if(!match||automationProof?.run_id!==run.id||automationProof?.run_attempt!==run.run_attempt||!positive(release.id)||release.draft||release.prerelease
   ||release.target_commitish!==run.head_sha||!Array.isArray(release.assets)||release.assets.length!==names.length)fail('正式Release身份无效');
 const tag=await readTag(release.tag_name);
 if(tag?.ref!=='refs/tags/'+release.tag_name||tag.object?.type!=='commit'||tag.object.sha!==run.head_sha)fail('正式Tag源码不一致');
 const bytes=new Map(),assetProof=[];
 for(const name of names){
  const rows=release.assets.filter(asset=>asset?.name===name);if(rows.length!==1)fail('正式资产缺失或重复');
  const asset=rows[0];
  if(!positive(asset.id)||!positive(asset.size)||asset.state!=='uploaded'||!sha(asset.digest?.slice(7))
    ||asset.digest!=='sha256:'+asset.digest.slice(7)||asset.size>(name.endsWith('.tgz')?256*1024**2:1024*1024)
    ||asset.url!==`https://api.github.com/repos/${repository}/releases/assets/${asset.id}`)fail('正式资产证明无效');
  const stream=await readAsset(asset),chunks=[];let total=0;
  if(!stream||typeof stream[Symbol.asyncIterator]!=='function')fail('正式资产读取通道无效');
  for await(const chunk of stream){if(!(chunk instanceof Uint8Array))fail('正式资产字节无效');total+=chunk.length;if(total>asset.size)fail('正式资产超限');chunks.push(Buffer.from(chunk));}
  const body=Buffer.concat(chunks);if(total!==asset.size||digest(body)!==asset.digest.slice(7))fail('正式资产回读不一致');
  bytes.set(name,body);assetProof.push({name,asset_id:asset.id,bytes:total,sha256:digest(body)});
 }
 const product=inspectPackage(bytes.get(names[0]),bytes.get(names[1]),bytes.get(names[2]),match[1],run.head_sha);
 const proof={schema:1,product_id:'citizenweb',delivery_channel:'web',version:match[1],source_sha:run.head_sha,
  run_id:run.id,run_attempt:run.run_attempt,release_id:release.id,tag:release.tag_name,archive_files:product.files,assets:assetProof};
 return includeContents?{proof,contents:archiveFiles(bytes.get(names[0]))}:proof;
}

async function selectedPublication(request,includeContents=false,build){
 const runs=await pages('actions/workflows/'+workflowFile+'/runs','workflow_runs',request),releases=await pages('releases',null,request);
 const success=runs.filter(run=>run?.path===workflow&&run.repository?.full_name===repository&&run.head_branch==='main'
  &&run.event==='workflow_dispatch'&&run.status==='completed'&&run.conclusion==='success');
 if(!success.length)fail('缺少成功自动化');
 success.sort((a,b)=>b.run_number-a.run_number||b.run_attempt-a.run_attempt||b.id-a.id);
 const run=success[0];
 if(build&&(run.id!==build.id||run.run_attempt!==build.attempt))fail('部署触发已被更新的成功自动化取代');
 const release=releases.filter(value=>{try{const proof=JSON.parse(/^<!-- automation:(\{[^\n]*\}) -->$/m.exec(value?.body||'')?.[1]||'null');return value?.tag_name===releaseName(proof?.version||'')&&proof?.run_id===run.id&&proof?.run_attempt===run.run_attempt;}catch{return false;}});
 if(release.length!==1)fail('成功自动化缺少唯一Release');
 if(build&&release[0].tag_name!==releaseName(build.version))fail('部署版本与成功自动化不一致');
 return inspectCandidate({run,release:release[0],readTag:tag=>request('git/ref/tags/'+encodeURIComponent(tag)),
  readAsset:async asset=>(await request(asset.url,{raw:true}))?.body,includeContents});
}
export async function preparePublication({request=publicRequest}={}){return selectedPublication(request);}

// 发布只接受同仓 main 的正式构建。部署事件可以先入队，须等源 Run 确认成功。
async function waitForBuild(build,request,signal,pause=delay){
 for(let count=0;count<30;count++){
  signal?.throwIfAborted();
  const run=await request('actions/runs/'+build.id);
  if(run?.id!==build.id||run.run_attempt!==build.attempt||run.path!==workflow
   ||run.repository?.full_name!==repository||run.head_branch!=='main'||run.event!=='workflow_dispatch')
   fail('部署触发的自动化身份无效');
  if(run.status==='completed'){
   if(run.conclusion!=='success')fail('部署触发的自动化未成功');
   return;
  }
  if(count<29)await pause(2000,undefined,{signal});
 }
 fail('等待官网自动化终态超时');
}

// 产品拥有工具执行、云请求及失败回执；凭据只驻留本轮内存，不写入命令行或日志。 / The product owns tool execution, cloud requests, and failure receipts; credentials reside only in current-run memory, never command lines or logs.
async function runTool(command,args,cwd,environment,signal,{input,protectedValues=[],timeout=300000,maximumBytes}={}){
 signal?.throwIfAborted();
 return new Promise((resolve,reject)=>{
  const child=spawn(command,args,{cwd,env:environment,detached:true,stdio:[input===undefined?'ignore':'pipe','pipe','pipe']});
  let output='',diagnostic='',failure,timer,forced,outputBytes=0;const chunks=[];
  const stop=()=>{try{if(child.pid)process.kill(-child.pid,'SIGTERM');}catch(error){if(error.code!=='ESRCH')failure??=error;}
   forced??=setTimeout(()=>{try{if(child.pid)process.kill(-child.pid,'SIGKILL');}catch{}},5000);forced.unref();};
  const abort=()=>{failure??=signal.reason??Error('发布已取消');stop();};
  child.stdout.on('data',chunk=>{if(protectedValues.length)return;
   if(maximumBytes!==undefined){outputBytes+=chunk.length;if(outputBytes>maximumBytes){failure??=Error('GitHub公开读取超限');stop();}else chunks.push(chunk);}
   else output=(output+chunk.toString('utf8')).slice(-65536);
  });
  child.stderr.on('data',chunk=>{if(!protectedValues.length)diagnostic=(diagnostic+chunk.toString('utf8')).slice(-4096);});
  child.once('error',error=>{failure??=error;});
  child.once('close',(code,termination)=>{
   clearTimeout(timer);clearTimeout(forced);signal?.removeEventListener('abort',abort);
   if(child.pid){try{process.kill(-child.pid,0);failure??=Error('发布工具后代未退出');process.kill(-child.pid,'SIGKILL');}catch(error){if(error.code!=='ESRCH')failure??=error;}}
   if(failure||code!==0||termination){
    const detail=protectedValues.length?'':diagnostic.replace(/[\x00-\x1f\x7f]/gu,' ').slice(-1024);
    const error=Error('发布工具失败：'+(failure?.code??code)+'，信号='+(termination||'无')+(failure?'；'+(failure.code||failure.message):'')+(detail?'；'+detail:''),{cause:failure});
    reject(error);
   }else resolve(maximumBytes===undefined?output:Buffer.concat(chunks));
  });
  signal?.addEventListener('abort',abort,{once:true});if(signal?.aborted)abort();
  timer=setTimeout(()=>{failure??=Error('发布工具超时');stop();},timeout);timer.unref();
  if(input!==undefined){child.stdin.on('error',error=>{failure??=error;stop();});child.stdin.end(input);}
 });
}
async function publicationFile(work,name,maximum=128*1024**2){
 const path=join(work,name),info=await lstat(path);
 if(!info.isFile()||info.isSymbolicLink()||await realpath(path)!==path||info.size<1||info.size>maximum)fail('发布现场成员无效：'+name);
 return readFile(path);
}
// 发布直接使用官网现有依赖，按正式包的锁核对安装记录。 / Publication uses existing website dependencies and checks installation records against the release-package lockfile.
async function installedWrangler(lock,toolsRoot){
 const name='node_modules/wrangler';
 let installed;
 try{installed=JSON.parse(await publicationFile(toolsRoot,'node_modules/.package-lock.json')).packages;}
 catch{fail('官网本机依赖安装记录不可用');}
 if(!installed?.[name]||Object.entries(installed).some(([path,entry])=>{
  const pinned=lock.packages[path];
  return !pinned?.integrity||pinned.version!==entry?.version||pinned.integrity!==entry?.integrity||pinned.resolved!==entry?.resolved;
 }))fail('官网本机依赖与正式包锁不一致');
 const entry=name+'/bin/wrangler.js';
 await publicationFile(toolsRoot,entry);
 return join(toolsRoot,entry);
}
function deploymentCredentials(credentials){
 if(!credentials||typeof credentials!=='object'||Array.isArray(credentials)
  ||Object.keys(credentials).sort().join('\0')!==['account','token'].join('\0')
  ||!/^[a-f0-9]{32}$/u.test(credentials.account||'')||typeof credentials.token!=='string'||credentials.token.length<20
  ||/[\s\x00-\x1f\x7f]/u.test(credentials.token))fail('本轮部署凭据无效');
 return credentials;
}
async function cloudflareJSON(account,token,path,{request=fetch,signal}={}){
 const response=await request('https://api.cloudflare.com/client/v4/accounts/'+account+'/'+path,
  {method:'GET',redirect:'error',credentials:'omit',headers:{Authorization:'Bearer '+token},
   signal:signal?AbortSignal.any([signal,AbortSignal.timeout(30000)]):AbortSignal.timeout(30000)});
 if(!response.ok)fail('Cloudflare公开回读失败（HTTP '+response.status+'）');
 const chunks=[];let size=0;for await(const chunk of response.body){size+=chunk.length;if(size>4*1024**2)fail('Cloudflare回读超限');chunks.push(chunk);}
 let value;try{value=JSON.parse(Buffer.concat(chunks));}catch{fail('Cloudflare回读JSON无效');}
 if(value?.success!==true)fail('Cloudflare回读未确认成功');return value.result;
}

// 以线上公开标记定位真正生效的成功部署，新的失败尝试不覆盖它。
async function readProductionMarker(request,signal){
 const response=await request('https://www.crcfrcn.com/citizenweb-release.json',{
  cache:'no-store',redirect:'error',signal:signal?AbortSignal.any([signal,AbortSignal.timeout(10000)]):AbortSignal.timeout(10000)
 });
 const marker=response.ok?await response.json():null;
 return marker?.product_id==='citizenweb'&&marker.delivery_channel==='web'
  &&typeof marker.software_version==='string'&&/^[a-f0-9]{40}$/u.test(marker.git_commit_sha||'')?marker:null;
}

async function activeProduction(read,request,signal){
 const marker=await readProductionMarker(request,signal);
 if(!marker)fail('官网当前公开版本未确认');
 const tag=releaseName(marker.software_version);
 for(let page=1;page<=10;page++){
  const deployments=await read('/deployments?env=production&per_page=25&page='+page);
  if(!Array.isArray(deployments))fail('Pages生产部署记录无效');
  const deployment=deployments.find(item=>{
   const metadata=item?.deployment_trigger?.metadata;
   return item?.project_name==='citizenweb'&&item.environment==='production'&&item.latest_stage?.status==='success'
    &&metadata?.branch==='main'&&metadata.commit_hash===marker.git_commit_sha&&metadata.commit_message===tag
    &&/^[a-f0-9]{8}(?:-[a-f0-9]{4}){3}-[a-f0-9]{12}$/iu.test(item.id||'');
  });
  if(deployment)return deployment;
  if(deployments.length<25)break;
 }
 fail('Pages当前生产部署未确认');
}

class ProductionReadbackError extends Error {}
async function productionReadback(read){
 try{return await read();}
 catch(error){throw new ProductionReadbackError(error.message,{cause:error});}
}

// 上传前复核生效版本，上传后分别确认 Pages 回执和公开版本标记。
export async function deployPages(payload,credentials,{signal,invoke=runTool,request=fetch,productionRequest=fetch,now=Date.now,toolsRoot=productRoot}={}){
 signal?.throwIfAborted();
 if(!exact(payload,['schema','product_id','platform','run_id','release_tag','source_sha','version','archive_sha256','previous_deployment_id','work','node_path'])
  ||payload.schema!==1||payload.product_id!=='citizenweb'||payload.platform!=='web'
  ||!/^[1-9][0-9]*$/u.test(payload.run_id||'')||!/^\d+\.\d+\.\d+$/u.test(payload.version||'')
  ||payload.release_tag!==releaseName(payload.version)
  ||!/^[a-f0-9]{40}$/u.test(payload.source_sha||'')||!sha(payload.archive_sha256)
  ||!/^[a-f0-9]{8}(?:-[a-f0-9]{4}){3}-[a-f0-9]{12}$/iu.test(payload.previous_deployment_id||''))fail('Pages执行身份无效');
 const {work,node_path:node}=payload,base=fileURLToPath(new URL('../target/publish/web/',import.meta.url));
 if(typeof work!=='string'||!work.startsWith(base+payload.run_id+'-')||await realpath(work)!==work
  ||typeof node!=='string'||!node.startsWith('/')||await realpath(node)!==node||!(await lstat(node)).isFile())fail('Pages执行现场无效');
 const {account,token}=deploymentCredentials(credentials),environment={PATH:dirname(node)+':/usr/bin:/bin',HOME:work,CI:'1',WRANGLER_SEND_METRICS:'false'};
 let manifest,marker,source,lock;
 try{manifest=JSON.parse(await publicationFile(work,'release-manifest.json',1024**2));marker=JSON.parse(await publicationFile(work,'dist/citizenweb-release.json',4096));
  source=JSON.parse(await publicationFile(work,'package.json'));lock=JSON.parse(await publicationFile(work,'package-lock.json'));}catch(error){throw Error('官网发布现场JSON无效',{cause:error});}
 if(manifest.product_id!=='citizenweb'||manifest.delivery_channel!=='web'||manifest.software_version!==payload.version||manifest.git_commit_sha!==payload.source_sha
  ||!sha(manifest.assets_sha256)||!Array.isArray(manifest.files)||manifest.files.length<4||manifest.files.length>10000
  ||stable(marker)!==stable({product_id:'citizenweb',delivery_channel:'web',software_version:payload.version,git_commit_sha:payload.source_sha,assets_sha256:manifest.assets_sha256})
  ||source.version!==payload.version||lock.version!==payload.version||lock.packages?.['']?.version!==payload.version
  ||source.devDependencies?.wrangler!=='4.121.0'||lock.packages?.['node_modules/wrangler']?.version!=='4.121.0')fail('Pages正式清单或产品锁不一致');
 const seen=new Set(),assets=[];let total=0;
 for(const row of manifest.files){
  if(!exact(row,['path','sha256'])||typeof row.path!=='string'||!row.path.match(/^(?:package(?:-lock)?\.json|dist\/[A-Za-z0-9._/-]+)$/u)
   ||row.path.split('/').some(part=>!part||part==='.'||part==='..')||seen.has(row.path)||!sha(row.sha256))fail('Pages正式成员无效');
  seen.add(row.path);const bytes=await publicationFile(work,row.path);total+=bytes.length;
  if(total>256*1024**2||digest(bytes)!==row.sha256)fail('Pages正式成员与清单不一致');
  if(row.path.startsWith('dist/')&&row.path!=='dist/citizenweb-release.json')assets.push(row);
 }
 if(!seen.has('dist/index.html')||!seen.has('dist/citizenweb-release.json')||!constitutionFiles.every(name=>seen.has('dist/'+name))||digest(Buffer.from(stable(assets)))!==manifest.assets_sha256)fail('Pages正式页面不完整');
 const wrangler=await installedWrangler(lock,toolsRoot);
 if((await invoke(node,['--version'],work,environment,signal)).trim()!=='v25.2.1'
  ||(await invoke(node,[wrangler,'--version'],work,environment,signal)).trim()!=='4.121.0')fail('Pages执行工具不符合产品锁');
 const read=path=>cloudflareJSON(account,token,'pages/projects/citizenweb'+path,{request,signal});
 const project=await read('');
 if(project?.name!=='citizenweb'||project.production_branch!=='main'||!project.domains?.includes('www.crcfrcn.com')
  ||['github','gitlab'].includes(project.source?.type)&&project.source.config?.production_deployments_enabled!==false)fail('Pages生产项目身份或自动部署设置无效');
 const previous=await activeProduction(read,productionRequest,signal);
 if(previous.id!==payload.previous_deployment_id)fail('Pages上次生产部署已变化');
 signal?.throwIfAborted();const started=now();
 await invoke(node,[wrangler,'pages','deploy',join(work,'dist'),'--project-name','citizenweb','--branch','main','--commit-hash',payload.source_sha,'--commit-message',payload.release_tag],
  work,{...environment,CLOUDFLARE_ACCOUNT_ID:account,CLOUDFLARE_API_TOKEN:token},signal,{protectedValues:[token]});
 const result=await productionReadback(async()=>{
  const latest=(await read('/deployments?env=production&per_page=1'))?.[0];
  if(!/^[a-f0-9]{8}(?:-[a-f0-9]{4}){3}-[a-f0-9]{12}$/iu.test(latest?.id||'')||latest.project_name!=='citizenweb'||latest.environment!=='production'
   ||latest.deployment_trigger?.metadata?.branch!=='main'||latest.deployment_trigger.metadata.commit_hash!==payload.source_sha
   ||!Number.isFinite(Date.parse(latest.created_on))||Date.parse(latest.created_on)<started-30000)fail('Pages部署后身份回读失败');
  return latest;
 });
 if(result.latest_stage?.status==='failure')fail('Pages报告本轮部署失败');
 if(result.latest_stage?.name!=='deploy'||result.latest_stage.status!=='success')
  throw new ProductionReadbackError('Pages部署成功回执未确认');
 return {product_id:'citizenweb',platform:'web',project:'citizenweb',release_tag:payload.release_tag,source_sha:payload.source_sha,deployment_id:result.id,deployed:true};
}

export async function verifyProduction(proof,{request=fetch,signal,pause=delay}={}){
 for(let count=0;count<12;count++){
  signal?.throwIfAborted();
  const marker=await readProductionMarker(request,signal);
  if(marker?.git_commit_sha===proof.source_sha&&marker.software_version===proof.version)return;
  if(count<11)await pause(5000,undefined,{signal});
 }
 fail('官网公开版本回读不一致');
}

export async function publishPages({build,runID,nodePath=process.execPath,credentials,signal,
 request=publicRequest,cloudRequest=fetch,productionRequest=fetch,pause=delay,
 deploy=payload=>deployPages(payload,credentials,{signal,request:cloudRequest,productionRequest}),
 verify=proof=>verifyProduction(proof,{signal,request:productionRequest})}={}){
 if(!build||!positive(build.id)||!positive(build.attempt)
  ||typeof runID!=='string'||!/^[1-9][0-9]*$/u.test(runID)||typeof nodePath!=='string'||!nodePath.startsWith('/'))
  fail('Pages发布任务身份无效');
 releaseName(build.version);
 const {account,token}=deploymentCredentials(credentials);
 await waitForBuild(build,request,signal,pause);
 const {proof,contents}=await selectedPublication(request,true,build);
 const read=path=>cloudflareJSON(account,token,'pages/projects/citizenweb'+path,{request:cloudRequest,signal});
 const previous=await activeProduction(read,productionRequest,signal);
 if(previous.deployment_trigger?.metadata?.commit_hash===proof.source_sha
  &&previous.deployment_trigger.metadata.commit_message===proof.tag){
  await productionReadback(()=>verify(proof));
  return {product_id:'citizenweb',platform:'web',project:'citizenweb',release_tag:proof.tag,
   source_sha:proof.source_sha,deployment_id:previous.id,deployed:true};
 }
 const base=fileURLToPath(new URL('../target/publish/web/',import.meta.url));
 await mkdir(base,{recursive:true,mode:0o700});
 const work=await mkdtemp(join(base,runID+'-'));
 try{
  for(const [name,bytes] of contents){
   const path=join(work,name);await mkdir(dirname(path),{recursive:true,mode:0o700});
   await writeFile(path,bytes,{flag:'wx',mode:0o600});
  }
  signal?.throwIfAborted();
  const payload={schema:1,product_id:'citizenweb',platform:'web',run_id:runID,
   release_tag:proof.tag,source_sha:proof.source_sha,version:proof.version,
   archive_sha256:proof.assets[0]?.sha256,previous_deployment_id:previous.id,work,node_path:nodePath};
  const result=await deploy(payload);
  if(result?.product_id!=='citizenweb'||result?.platform!=='web'||result?.release_tag!==proof.tag
   ||result?.source_sha!==proof.source_sha||result?.project!=='citizenweb'||result?.deployed!==true)fail('Pages部署回执无效');
  await productionReadback(()=>verify(proof));
  return result;
 }finally{await rm(work,{recursive:true,force:true});}
}

async function publicRequest(path,{raw=false}={}){
 const url=path.startsWith('https:')?new URL(path):new URL(`https://api.github.com/repos/${repository}/${path}`);
 if(url.origin!=='https://api.github.com'||!url.pathname.startsWith(`/repos/${repository}/`)||url.username||url.password||url.hash)fail('GitHub公开来源无效');
 // 复用gh现有认证，避免匿名60次/小时限额；令牌不读取、不进入命令参数或输出。 / Reuse existing gh authentication to avoid anonymous limits of 60 requests/hour; never read the token or include it in command arguments or output.
 const environment={HOME:process.env.HOME,PATH:[process.env.PATH,'/opt/homebrew/bin'].filter(Boolean).join(':'),
  GH_TOKEN:process.env.GH_TOKEN,GH_HOST:'github.com',GH_PROMPT_DISABLED:'1',GH_NO_UPDATE_NOTIFIER:'1'};
 const bytes=await runTool('gh',['api','--method','GET',url.href,'--header','Accept: '+(raw?'application/octet-stream':'application/vnd.github+json')],
  fileURLToPath(new URL('../',import.meta.url)),environment,undefined,{maximumBytes:raw?256*1024**2:8*1024**2});
 if(raw)return new Response(bytes);
 try{return JSON.parse(bytes);}catch{fail('GitHub公开JSON无效');}
}


if(import.meta.main&&!process.env.NODE_TEST_CONTEXT){
 const controller=new AbortController();
 for(const name of ['SIGTERM','SIGINT'])process.once(name,()=>controller.abort(Error('发布已取消')));
 try{
  if(process.argv.length!==2)fail('官网部署入口参数无效');
  const {BUILD_RUN,BUILD_ATTEMPT,BUILD_VERSION,GITHUB_RUN_ID,CLOUDFLARE_ACCOUNT,PAGES_DEPLOY}=process.env;
  if(!/^[1-9][0-9]*$/u.test(BUILD_RUN||'')||!/^[1-9][0-9]*$/u.test(BUILD_ATTEMPT||''))fail('官网构建编号无效');
  const result=await publishPages({build:{id:Number(BUILD_RUN),attempt:Number(BUILD_ATTEMPT),version:BUILD_VERSION},
   runID:GITHUB_RUN_ID,credentials:{account:CLOUDFLARE_ACCOUNT,token:PAGES_DEPLOY},signal:controller.signal});
  process.stdout.write(JSON.stringify(result)+'\n');
 }catch(error){console.error(error.message);process.exitCode=error instanceof ProductionReadbackError?2:1;}
}
