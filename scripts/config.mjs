// 声明公民链节点的平台、配置需求和控制台动作。 / Declare the platform, configuration requirements and console actions of the CitizenChain node.

import {readFileSync} from 'node:fs';

// 目录身份读取既有冻结链规，不另建国家名称表。 / Read directory identity from the existing frozen specification without another country table.
export const chainId=JSON.parse(readFileSync(new URL('../chains/citizenchain-cn.json',import.meta.url),'utf8')).id;

// 浏览器宿主按依赖拆分，保留单文件业务模块的原交付格式及全局对象。
export function browserOutput() {
  return {
    strictExecutionOrder: true,
    codeSplitting: {
      groups: [
        {name: 'react', test: /[\\/]node_modules[\\/](?:react|react-dom|scheduler)[\\/]/, priority: 3},
        {name: 'icons', test: /[\\/]node_modules[\\/]@ant-design[\\/]icons/, priority: 2, maxSize: 360000},
        {name: 'vendor', test: /[\\/]node_modules[\\/]/, maxSize: 360000},
      ],
    },
  };
}

export const manifest=Object.freeze({
  "schema": 1,
  "product_id": "citizenchain",
  // 运行期声明与编译配置分开：缺少办证授权不得阻塞节点编译、安装或其它功能。 / The runtime statement is separated from the compilation configuration: the lack of certification authorization shall not block the node compilation, installation or other functions.
  "runtime": { "certificate": { "command": "onstate authorize-tls", "input": "hidden-terminal", "storage": "private-files" } },
  "configuration": {
    "id": "citizenchain",
    "kind": "chain",
    "title": "公民链配置",
    "items": [
      {
        "name": "NRC_PUBLICKEY",
        "description": "国储会管理员冷签公钥",
        "accessLevel": "protected",
        "kind": "authorization",
        "format": "hex32"
      },
      {
        "name": "CHAIN_GENESISHASH",
        "description": "公民链创世块哈希",
        "accessLevel": "public",
        "kind": "不适用",
        "format": "不适用"
      },
      {
        "name": "APPLE_PASSWORD",
        "description": "苹果公证专用密码",
        "accessLevel": "protected",
        "kind": "不适用",
        "format": "不适用"
      }
    ]
  }
});
// 配置入口只交付既定三字段；运行期证书声明由manifest保留，不混入配置闭集。 / The configuration entrance only delivers the established three fields; the execution period certificate declaration is retained by manifest and is not mixed into the configuration closed set.
export function describeConfiguration(){
  return JSON.parse(JSON.stringify({schema:manifest.schema,product_id:manifest.product_id,configuration:manifest.configuration}));
}

// 平台、工具及产物模板只声明数据；编译和GitHub任务由各自入口实现。 / Platforms, tools and artifacts templates only declare data; compilation and GitHub tasks are implemented by their respective entrances.
export const product=Object.freeze({id:'citizenchain',title:'公民链',repository:'crcfrcn/citizenchain',entry:'scripts/build.mjs',
  platforms:Object.freeze({
    macos:{name:'macOS',workflow:'macos.yml',host:'darwin',arch:'arm64',target:'aarch64-apple-darwin',bundle:'app',extension:'.app',output:'公民链.app',releaseOutput:'公民链.zip',artifact:'citizenchain-macOS-v{version}.zip',releaseExtension:'.zip'},
    windows:{name:'Windows',workflow:'windows.yml',host:'win32',arch:'x64',target:'x86_64-pc-windows-msvc',bundle:'nsis',extension:'.exe',output:'公民链.exe',artifact:'citizenchain-Windows-v{version}.exe'},
    'linux-arm':{name:'LinuxARM',workflow:'linuxarm.yml',host:'linux',arch:'arm64',target:'aarch64-unknown-linux-gnu',bundle:'deb',extension:'.deb',output:'公民链.deb',artifact:'citizenchain-LinuxARM-v{version}.deb'},
    'linux-amd':{name:'LinuxAMD',workflow:'linuxamd.yml',host:'linux',arch:'x64',target:'x86_64-unknown-linux-gnu',bundle:'deb',extension:'.deb',output:'公民链.deb',artifact:'citizenchain-LinuxAMD-v{version}.deb'},
    wasm:{name:'WASM',entry:'scripts/runtime.mjs',workflow:'wasm.yml',host:'linux',arch:'x64',target:'wasm32v1-none',files:['runtime.wasm','runtime.compact.wasm','runtime.compact.compressed.wasm']},
  }),
  tools:Object.freeze({node:'25.2.1',rust:'1.97.1',protoc:'35.0',postgres:'19.0',xcode:'27.0',solc:'0.8.30',resolc:'1.0.0'}),
  locks:Object.freeze(['onapp/src/frappe/sources.lock.json','onapp/tuyufood/sources.lock.json','onapp/tuyufood/ury.lock.json','onapp/tuyuhotel/sources.lock.json','onapp/tuyuticket/sources.lock.json','onapp/tuyutour/sources.lock.json','onapp/tuyufactory/sources.lock.json','Cargo.lock','crates/protocol/Cargo.lock','crates/protocol/web/package-lock.json','node/frontend/package-lock.json','onstate/src/frontend/package-lock.json', 'onstate/registry/frontend/package-lock.json', 'onstate/courtyard/frontend/package-lock.json', 'onstate/legislation/frontend/package-lock.json', 'onapp/private/frontend/package-lock.json', 'onapp/offbank/frontend/package-lock.json', 'onstate/judicial/frontend/package-lock.json','onapp/personal/frontend/package-lock.json','onstate/citizenpay/frontend/package-lock.json']),
});

// 模块版本由所属声明决定，同一正式版本交付全部桌面平台。
export const moduleIds = Object.freeze([
  'onstate', 'onapp', 'citizenpay', 'courtyard', 'registry', 'legislation', 'judicial',
  'personal', 'private', 'offbank', 'tuyufood', 'tuyuhotel', 'tuyuticket', 'tuyutour', 'tuyufactory',
]);

export function moduleRelease(id) {
  if (!moduleIds.includes(id)) throw Error('未知节点模块');
  const group = ['registry', 'legislation', 'judicial', 'citizenpay', 'courtyard', 'onstate'].includes(id) ? 'onstate' : 'onapp';
  const hosts = id === group;
  const manifest = hosts ? `${group}/src/Cargo.toml`
    : group === 'onstate' ? `onstate/${id}/Cargo.toml` : `onapp/${id}/module.toml`;
  const text = readFileSync(new URL('../' + manifest, import.meta.url), 'utf8');
  const version = /^version = "((?:0|[1-9]\d*)(?:\.(?:0|[1-9]\d*)){2})"$/mu.exec(text)?.[1];
  if (!version) throw Error('模块版本无效：' + manifest);
  const title = /^name = "([^"]+)"$/mu.exec(text)?.[1];
  const stateNames = {onstate:'链上中国基础宿主', onapp:'链上应用基础宿主', citizenpay:'公民付',
    registry:'注册局', courtyard:'总统府', legislation:'立法院', judicial:'司法院'};
  return {id, group, version, title: stateNames[id] ?? title, manifest};
}

// 四个平台共用同一标识规则。 / One application-identity rule for all four platforms.
export function applicationIdentifier(platform) {
  const name=product.platforms[platform]?.name;
  if(!name || platform==='wasm') throw Error('无效桌面平台');
  return `${name}.${product.id}`;
}

// Debian技术包名须为ASCII；Linux的软件显示名由现有desktop模板提供，仍为“公民链”。 / Debian requires an ASCII package identifier; the existing desktop template retains the Chinese display name.
export function bundleName(platform) {
  const value=product.platforms[platform];
  if(!value || platform==='wasm')throw Error('无效桌面平台');
  return value.host==='linux'?product.id:product.title;
}

// 节点及 Runtime 发布的公开合同；连接地址和所有机密只由本轮授权输入交付。 / Public contracts issued by nodes and Runtime; the connection address and all secrets are only delivered by this round of authorization input.
export const runtimeUpgrade=Object.freeze({platform:'wasm',files:product.platforms.wasm.files,compressed:'runtime.compact.compressed.wasm',
  secretRefs:[{name:'NRC_PUBLICKEY'},{name:'NODE_WSS'}]});
export const deployment=Object.freeze({platform:'linux-arm',repository:product.repository,product:product.id,workflow:'linuxarm.yml',
  work:'/var/lib/citizenchain-deploy',service:'citizenchain-node.service',package:'citizenchain',executable:'/usr/bin/citizenchain',
  helper:'/usr/local/sbin/citizenchain-deploy',unit:'citizenchain-deploy',data:`/opt/${chainId}`,
  serviceFile:'/etc/systemd/system/citizenchain-node.service',architecture:'arm64',sshUser:'ubuntu',ready:'deploy-ready:arm64:release'});

// 只交付产品声明和所需输入；Runtime读取基线归自身入口，派发观察仍归通用调用方。 / Only deliver the product statement and the required input; the Runtime reading baseline belongs to its own entrance, and the distribution observation still belongs to the general caller.
export async function describeAction({flow,platform,inputs={}}){
 if (flow === 'release' && typeof inputs.module === 'string') {
  const selected = moduleRelease(inputs.module);
  return {repository: product.repository, workflow: 'modules.yml', ref: 'main',
    inputs: {module: selected.id}};
 }
 const workflow=product.platforms[platform]?.workflow;
 if(flow==='release'&&workflow){
  if(platform==='wasm'&&Object.keys(inputs).length===0){
   const {automationInputs}=await import('./runtime.mjs');
   inputs=await automationInputs();
  }
  return {repository:product.repository,workflow,ref:'main',inputs};
 }
 throw Error('本产品未声明该流程：'+flow+'·'+platform);
}
