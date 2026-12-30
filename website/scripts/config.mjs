// 声明公民官网的配置、锁定工具及 Web 工作流的公开接口。

import {readFileSync} from 'node:fs';
import {fileURLToPath} from 'node:url';

export const repository='crcfrcn/citizenchain';
export const workflow='website.yml';
export const title='公民官网·Web';
const pkg=JSON.parse(readFileSync(new URL('../package.json',import.meta.url),'utf8'));
export const initialVersion=pkg.version;
export const constitutionTools=Object.freeze({rust:'1.97.1',bindgen:'0.2.127'});
export const constitutionFiles=Object.freeze(['_routes.json','_worker.js/index.js','_worker.js/index_bg.wasm']);

const versionPattern=/^(0|[1-9]\d*)\.(0|[1-9]\d*)\.(0|[1-9]\d*)$/u;

export function releaseName(version){
 if(typeof version!=='string'||version.length>64||!versionPattern.test(version))throw Error('官网版本无效');
 return title+'·v'+version;
}

// 派发和版本作业共用官网版本计算，只读取本仓 Web 工作流的成功产物。
export async function nextVersion({request=fetch,token}={}){
 const read=async path=>{
  const response=await request('https://api.github.com/repos/'+repository+'/'+path,{
   headers:{Accept:'application/vnd.github+json',...(token?{Authorization:'Bearer '+token}:{})},
   redirect:'error',signal:AbortSignal.timeout(15000)
  });
  if(!response.ok)throw Error('官网版本查询失败（HTTP '+response.status+'）');
  return response.json();
 };
 const {workflow_runs:runs}=await read('actions/workflows/'+workflow+'/runs?branch=main&event=workflow_dispatch&status=success&per_page=1');
 if(!Array.isArray(runs)||runs.length>1)throw Error('官网成功记录无效');
 if(!runs.length){releaseName(initialVersion);return initialVersion;}
 const [{id}]=runs;
 if(!Number.isSafeInteger(id)||id<1)throw Error('官网成功记录编号无效');
 const {artifacts}=await read('actions/runs/'+id+'/artifacts?per_page=100');
 if(!Array.isArray(artifacts))throw Error('官网成功产物无效');
 const prefix=title+'·v',versions=artifacts.map(value=>value?.name).filter(name=>typeof name==='string'&&name.startsWith(prefix))
  .map(name=>name.slice(prefix.length)).filter(version=>versionPattern.test(version));
 if(versions.length!==1)throw Error('官网成功产物版本缺失或不唯一');
 const previous=versions[0];releaseName(previous);
 const [major,minor,patch]=previous.split('.');
 const candidate=major+'.'+minor+'.'+(BigInt(patch)+1n);
 releaseName(candidate);
 return candidate;
}

export function describeAction({flow,platform,inputs={},runID}){
 if(platform!=='web')throw Error('官网平台无效');
 if(flow==='release'){
  const target={repository,workflow,ref:'main',inputs:{}};
  // 观察与取消只按原 Run 坐标执行，不重新请求候选版本。
  return runID===undefined ? nextVersion().then(version=>({...target,inputs:{version}})) : target;
 }
 if(['test','build','dev'].includes(flow))return {
  command:process.execPath,args:[fileURLToPath(new URL('build.mjs',import.meta.url)),flow,platform],
  cwd:fileURLToPath(new URL('../',import.meta.url)),env:{...process.env,...inputs.environment}
 };
 throw Error('官网未声明该流程：'+flow);
}
