// 声明公民链节点的平台、配置需求和控制台动作。 / Declare the platform, configuration requirements and console actions of the CitizenChain node.

import {readFileSync} from 'node:fs';
import {execFileSync, spawnSync} from 'node:child_process';
import {isDeepStrictEqual} from 'node:util';
import {describeAction as describeWebsite} from '../website/scripts/config.mjs';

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
// 控制台读取公民链配置，运行期证书由运行期声明交付。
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
  locks:Object.freeze(['onapp/src/frappe/sources.lock.json','onapp/tuyufood/sources.lock.json','onapp/tuyufood/ury.lock.json','onapp/tuyuhotel/sources.lock.json','onapp/tuyuticket/sources.lock.json','onapp/tuyutour/sources.lock.json','onapp/tuyufactory/sources.lock.json','Cargo.lock','crates/protocol/Cargo.lock','crates/protocol/web/package-lock.json','node/frontend/package-lock.json','onstate/src/frontend/package-lock.json', 'onstate/registry/frontend/package-lock.json', 'onstate/courtyard/frontend/package-lock.json', 'onstate/nrc/frontend/package-lock.json', 'onstate/prc/frontend/package-lock.json', 'onstate/prb/frontend/package-lock.json', 'onstate/legislation/frontend/package-lock.json', 'onapp/private/frontend/package-lock.json', 'onapp/offbank/frontend/package-lock.json', 'onstate/judicial/frontend/package-lock.json','onapp/personal/frontend/package-lock.json','onstate/citizenpay/frontend/package-lock.json']),
});

// 模块交付共用主线源码和原锁；同一模块版本交付全部桌面平台。
export const moduleIds = Object.freeze([
  'onstate', 'onapp', 'citizenpay', 'courtyard', 'nrc', 'prc', 'prb', 'registry', 'legislation', 'judicial',
  'personal', 'private', 'offbank', 'tuyufood', 'tuyuhotel', 'tuyuticket', 'tuyutour', 'tuyufactory',
]);

export function moduleRelease(id) {
  if (!moduleIds.includes(id)) throw Error('未知节点模块');
  const group = ['registry', 'legislation', 'judicial', 'citizenpay', 'courtyard', 'nrc', 'prc', 'prb', 'onstate'].includes(id) ? 'onstate' : 'onapp';
  const hosts = id === group;
  const manifest = hosts ? `${group}/src/Cargo.toml`
    : group === 'onstate' ? `onstate/${id}/Cargo.toml` : `onapp/${id}/module.toml`;
  const text = readFileSync(new URL('../' + manifest, import.meta.url), 'utf8');
  const title = /^name = "([^"]+)"$/mu.exec(text)?.[1];
  const stateNames = {onstate:'链上中国基础宿主', onapp:'链上应用基础宿主', citizenpay:'公民付',
    registry:'注册局', courtyard:'总统府', nrc:'国家储委会', prc:'省储委会', prb:'省储行', legislation:'立法院', judicial:'司法院'};
  return {id, group, title: stateNames[id] ?? title, manifest};
}

// 共用构建输入和模块自己的目录使用原 Git 历史，避免由安装和发布各自取号。
const moduleRoot = new URL('../', import.meta.url);
const moduleInputs = {
  shared: ['Cargo.toml', 'Cargo.lock', 'config.toml', 'rust-toolchain.toml', 'crates', 'runtime', 'chains',
    'node/on', 'scripts/build.mjs', 'scripts/config.mjs'],
  onstate: ['scripts/onstate.mjs', 'onstate/src'],
  onapp: ['onapp/src'],
};
const inputExclusions = [':(glob,exclude)**/*.md', ':(glob,exclude)**/tests/**'];

export function moduleBuildVersion(id, {verify = false, root = moduleRoot} = {}) {
  const {group} = moduleRelease(id);
  const paths = [...moduleInputs.shared, ...moduleInputs[group],
    ...(id === group ? [] : [group + '/' + id]), ...inputExclusions];
  const git = (...args) => execFileSync('git', args, {cwd: root, encoding: 'utf8'}).trim();
  const same = (...revisions) => {
    const {status, error} = spawnSync('git', ['diff', '--quiet', '--no-ext-diff', ...revisions, '--', ...paths], {cwd: root});
    if (error || ![0, 1].includes(status)) throw Error('无法核对模块源码：' + id, {cause:error});
    return status === 0;
  };
  if (git('rev-parse', '--is-shallow-repository') !== 'false') throw Error('模块取号需要完整 Git 历史');
  const head = git('rev-parse', 'HEAD');
  if (verify && (!same(head) || git('ls-files', '--others', '--exclude-standard', '--', ...paths))) {
    throw Error('模块构建输入尚未提交：' + id);
  }
  const history = git('log', '--first-parent', '--full-history', '--format=%H', head, '--', ...paths);
  const first = history.split('\n').reverse().find(source => source && same(source, head)) ?? head;
  const number = BigInt(git('rev-list', '--first-parent', '--count', first));
  return [1n + number / 10000n, number / 100n % 100n, number % 100n].join('.');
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
export async function describeAction({flow,platform,inputs={},runID}){
 if(platform==='web')return describeWebsite({flow,platform,inputs,runID});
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

// One remote, fast-forward-only Git ref per module. Commit messages carry the
// ledger, and the original source tree is reused without changing any files.
export function moduleVersionParts(version) {
  if (typeof version !== 'string' || !/^(0|[1-9][0-9]*)\.(0|[1-9][0-9]?)\.(0|[1-9][0-9]?)$/u.test(version)) {
    throw Error('模块版本必须使用三段百进制数字');
  }
  return version.split('.').map(BigInt);
}

export function compareModuleVersions(left, right) {
  const a = moduleVersionParts(left), b = moduleVersionParts(right);
  for (let i = 0; i < 3; i++) {
    if (a[i] !== b[i]) return a[i] > b[i] ? 1 : -1;
  }
  return 0;
}

const moduleLedgerPrefix = 'CitizenChain module versions v1\n';
const sourcePattern = /^[a-f0-9]{40}$/u;
const cloudRunPattern = /^cloud-([1-9][0-9]*)-([1-9][0-9]*)$/u;

function checkVersionOwner(owner) {
  if (!cloudRunPattern.test(owner)) throw Error('模块版本任务标识无效');
}

export function moduleVersionTransition(state, request) {
  const {id, operation, owner, source} = request;
  moduleRelease(id);
  checkVersionOwner(owner);
  if (source != null && !sourcePattern.test(source)) throw Error('模块构建源码标识无效');
  state ??= {id, confirmed: [], pending: null};
  if (state.id !== id) throw Error('模块版本记录归属错误');

  const run = operation === 'reserve' && cloudRunPattern.exec(owner)?.[1];
  const done = state.confirmed.find(record => record.owner === owner
    || (run && cloudRunPattern.exec(record.owner)?.[1] === run));
  if (done) return {state, record: done, committed: true};
  let pending = state.pending;
  if (operation === 'reserve') {
    if (pending?.owner === owner) return {state, record: pending};
    if (pending) throw Error('同一模块已有候选版本，须先核对原任务');
    if (!sourcePattern.test(source ?? '')) throw Error('缺少模块发布源码提交');
    moduleVersionParts(request.version);
    if ((request.baselines ?? []).some(version => compareModuleVersions(request.version, version) <= 0)) {
      throw Error('模块源码版本已有正式发布或低于当前正式版本');
    }
    pending = {owner, version: request.version, source, phase: 'reserved'};
    return {state: {...state, pending}, record: pending};
  }
  if (pending?.owner !== owner) {
    if (operation === 'release') return {state};
    throw Error('模块候选已失效或属于其他任务');
  }
  if (operation === 'handoff') {
    if (pending.phase === 'handoff') return {state, record: pending};
    pending = {...pending, phase: 'handoff'};
    return {state: {...state, pending}, record: pending};
  }
  if (operation === 'release') {
    if (pending.phase === 'handoff' && request.provenFailure !== true) {
      throw Error('模块已交付，须先核对安装或发布结果');
    }
    return {state: {...state, pending: null}};
  }
  if (operation === 'confirm' && pending.phase === 'handoff') {
    const record = {owner, version: pending.version, source: source === pending.source ? pending.source : null};
    return {state: {...state, confirmed: [...state.confirmed, record], pending: null}, record, committed: true};
  }
  throw Error('模块版本记账操作与当前阶段不符');
}

export function moduleVersionGitHub(token, fetcher = fetch) {
  const repository = 'https://api.github.com/repos/' + product.repository;
  const headers = {
    accept: 'application/vnd.github+json',
    ...(token ? {authorization: 'Bearer ' + token} : {}),
    'x-github-api-version': '2022-11-28',
  };
  return async (path, method = 'GET', body) => {
    const response = await fetcher(repository + path, {
      method, headers: body ? {...headers, 'content-type': 'application/json'} : headers,
      body: body && JSON.stringify(body), redirect: 'error', signal: AbortSignal.timeout(12000),
    });
    if (!response.ok && response.status !== 404 && response.status !== 409 && response.status !== 422) {
      throw Error('GitHub 模块版本记录操作失败（HTTP ' + response.status + '）');
    }
    return {status: response.status, value: response.status === 204 ? null : await response.json()};
  };
}

export function moduleVersionStore(api) {
  const ref = id => 'heads/module-versions/' + moduleRelease(id).id;
  async function read(id) {
    const result = await api('/git/ref/' + ref(id));
    if (result.status === 404) return {};
    if (result.status !== 200) throw Error('模块版本引用不可读');
    const sha = result.value.object?.sha;
    if (!sourcePattern.test(sha)) throw Error('模块版本引用无效');
    const {status, value} = await api('/git/commits/' + sha);
    if (status !== 200 || !value.message.startsWith(moduleLedgerPrefix) || !sourcePattern.test(value.tree?.sha)) {
      throw Error('模块版本记录无效');
    }
    const state = JSON.parse(value.message.slice(moduleLedgerPrefix.length));
    if (state.id !== id || !Array.isArray(state.confirmed)) throw Error('模块版本记录归属错误');
    return {sha, tree: value.tree.sha, state};
  }
  async function write(id, old, state) {
    let tree = old.tree;
    let parent = old.sha;
    if (!tree) {
      // Initialization uses a remote object even when the local source commit has not been pushed.
      const head = await api('/git/ref/heads/main');
      if (head.status !== 200 || !sourcePattern.test(head.value.object?.sha)) throw Error('缺少公民链 main 源码提交');
      parent = head.value.object.sha;
      const {status, value} = await api('/git/commits/' + parent);
      if (status !== 200 || !sourcePattern.test(value.tree?.sha)) throw Error('缺少模块版本记录的初始源码树');
      tree = value.tree.sha;
    }
    const commit = await api('/git/commits', 'POST', {
      message: moduleLedgerPrefix + JSON.stringify(state), tree, parents: [parent],
      author: {name: 'CitizenChain module versions', email: 'actions@users.noreply.github.com'},
    });
    if (commit.status !== 201 || !sourcePattern.test(commit.value.sha)) throw Error('无法建立模块版本事务');
    const next = commit.value.sha;
    // No force. Two different commits with the same parent cannot both advance the ref.
    const update = old.sha
      ? await api('/git/refs/' + ref(id), 'PATCH', {sha: next, force: false})
      : await api('/git/refs', 'POST', {ref: 'refs/' + ref(id), sha: next});
    if (update.status === 200 || update.status === 201) return true;
    if (update.status === 409 || update.status === 422) {
      if ((await read(id)).sha !== old.sha) return false;
    }
    throw Error('模块版本引用无法推进（HTTP ' + update.status + '）');
  }
  async function apply(request) {
    for (let attempt = 0; attempt < 5; attempt++) {
      const old = await read(request.id);
      const outcome = moduleVersionTransition(old.state, request);
      if (outcome.state === old.state || (!old.state && !outcome.state.pending && !outcome.state.confirmed.length)) {
        return outcome;
      }
      if (await write(request.id, old, outcome.state)) return outcome;
    }
    throw Error('模块版本记录已被其他任务修改，请重试');
  }
  return {read, apply};
}

export function moduleReleaseProof(release) {
  const lines = release.body?.split('\n').filter(line => line.startsWith('<!-- automation:') && line.endsWith(' -->')) ?? [];
  if (lines.length !== 1) return null;
  try { return JSON.parse(lines[0].slice('<!-- automation:'.length, -4)); } catch { return null; }
}

async function officialModuleVersions(api, id) {
  const versions = [];
  for (let page = 1; ; page++) {
    const {status, value} = await api('/releases?per_page=100&page=' + page);
    if (status !== 200 || !Array.isArray(value)) throw Error('无法核对已有模块正式版本');
    for (const release of value) {
      const proof = moduleReleaseProof(release);
      if (!release.draft && !release.prerelease && proof?.module_id === id && proof.workflow === '.github/workflows/modules.yml'
          && proof.repository === product.repository && proof.tag === release.tag_name
          && release.tag_name === moduleRelease(id).title + '·全平台·v' + proof.version) {
        moduleVersionParts(proof.version);
        versions.push(proof.version);
      }
    }
    if (value.length < 100) return versions;
  }
}

// 核对 GitHub 发布记录、Tag 与本轮构建证明。
export function wasmReleaseDecision(release, reference, expected) {
  if (!release && !reference) return 'create';
  const proof = release && moduleReleaseProof(release);
  const identity = ['schema','repository','product_id','platform','workflow','version','tag'];
  const runtime = ['spec_name','genesis_hash','base_spec_version','base_transaction_version','spec_version','transaction_version'];
  const sha = value => typeof value === 'string' && /^[a-f0-9]{40}$/u.test(value);
  if (!proof || release.draft !== false || release.prerelease !== false
      || !Number.isSafeInteger(release.id) || release.id < 1
      || !sha(proof.source_sha) || !sha(expected.source_sha)
      || release.tag_name !== expected.tag || release.target_commitish !== proof.source_sha
      || reference?.object?.type !== 'commit' || reference.object.sha !== proof.source_sha
      || !identity.every(field => proof[field] === expected[field])
      || proof.runtime?.source_sha !== proof.source_sha || expected.runtime?.source_sha !== expected.source_sha
      || !runtime.every(field => proof.runtime?.[field] === expected.runtime?.[field])
      || proof.assets?.length !== expected.assets.length || release.assets?.length !== expected.assets.length
      || !expected.assets.every(asset => {
        const recorded = proof.assets.find(item => item.name === asset.name);
        const uploaded = release.assets.find(item => item.name === asset.name);
        return Number.isSafeInteger(recorded?.size) && recorded.size > 0 && /^[a-f0-9]{64}$/u.test(recorded.sha256)
          && uploaded?.size === recorded.size && uploaded.digest === 'sha256:' + recorded.sha256;
      })) {
    throw Error('同版本 WASM 的发布身份、Runtime 基线或附件无法核验，保留现有发布');
  }
  if (proof.source_sha !== expected.source_sha) {
    if (release.immutable === true) throw Error('旧 WASM 发布已锁定，保留现有发布');
    return 'replace';
  }
  if (!expected.assets.every(asset => proof.assets.some(recorded =>
    recorded.name === asset.name && recorded.size === asset.size && recorded.sha256 === asset.sha256))) {
    throw Error('同一提交的 WASM 附件不同，保留现有发布');
  }
  return 'reuse';
}

export function wasmReplacementIdentity(release, reference, expected) {
  if (wasmReleaseDecision(release, reference, expected) !== 'replace') {
    throw Error('当前 WASM 发布不需要替换');
  }
  const proof = moduleReleaseProof(release);
  return {
    releaseId: release.id,
    source: reference.object.sha,
    tag: release.tag_name,
    artifacts: proof.assets.map(({name, size, sha256}) => ({name, size, sha256}))
      .sort((a, b) => a.name.localeCompare(b.name)),
  };
}

// Release 只处理本轮已验收草稿。旧包保留自己的提交、Release 和原附件。
export async function publishWasmRelease({proof, draft, old, api}) {
  const tag = proof.tag;
  const suffix = proof.run_id + '-' + proof.run_attempt;
  const previousTag = tag + '-previous-' + suffix;
  const probeTag = tag + '-probe-' + suffix;
  const matchesTag = (ref, sha) => ref?.object?.type === 'commit' && ref.object.sha === sha;
  const verifiedPublication = (release, ref) => {
    if (release?.id !== draft.id || release.draft !== false) return false;
    try { return wasmReleaseDecision(release, ref, proof) === 'reuse'; }
    catch { return false; }
  };
  const assertDraft = async () => {
    const release = await api.releaseById(draft.id);
    if (release?.id !== draft.id || release.draft !== true || release.tag_name !== draft.tag_name
        || release.target_commitish !== proof.source_sha
        || !isDeepStrictEqual(moduleReleaseProof(release), proof)
        || release.assets?.length !== proof.assets.length
        || !proof.assets.every(asset => release.assets.some(uploaded =>
          uploaded.name === asset.name && uploaded.size === asset.size && uploaded.digest === 'sha256:' + asset.sha256))) {
      throw Error('WASM 草稿与本轮验收附件不符');
    }
  };
  const readCurrent = async () => wasmReplacementIdentity(
    await api.releaseByTag(tag), await api.readTag(tag), proof,
  );
  const assertOriginal = async () => {
    if (!isDeepStrictEqual(await readCurrent(), old)) throw Error('旧 WASM 发布已变化，停止替换');
  };
  const verifiedTag = async (name, sha) => {
    if (!matchesTag(await api.readTag(name), sha)) throw Error('WASM Tag 回读不符：' + name);
  };

  await assertDraft();
  if (old) {
    const comparison = await api.compare(old.source, proof.source_sha);
    if (comparison.status !== 'ahead' || comparison.merge_base_commit?.sha !== old.source) {
      throw Error('本轮提交必须是原 WASM 发布提交的后继');
    }
    await assertOriginal();
    await api.createTag(probeTag, proof.source_sha);
    await verifiedTag(probeTag, proof.source_sha);
    await api.deleteTag(probeTag);
    const previousRef = await api.readTag(previousTag);
    if (!previousRef) await api.createTag(previousTag, old.source);
    await verifiedTag(previousTag, old.source);
  }
  await assertDraft();
  if (old) {
    await assertOriginal();
  } else if (await api.releaseByTag(tag) || await api.readTag(tag)) {
    throw Error('WASM 发布期间目标已占用');
  }

  try {
    if (old) {
      await api.updateTag(tag, proof.source_sha, false);
      await verifiedTag(tag, proof.source_sha);
      await api.updateRelease(old.releaseId, {tag_name:previousTag,target_commitish:old.source,prerelease:true});
      const archived = await api.releaseById(old.releaseId);
      if (archived?.id !== old.releaseId || archived.tag_name !== previousTag || archived.prerelease !== true || archived.draft !== false
          || !isDeepStrictEqual(wasmReplacementIdentity({...archived,tag_name:tag,prerelease:false},
            await api.readTag(previousTag),proof),old)) throw Error('旧 WASM 归档回读不符');
    } else {
      await api.createTag(tag, proof.source_sha);
    }
    await verifiedTag(tag, proof.source_sha);
    await api.updateRelease(draft.id, {tag_name:tag,target_commitish:proof.source_sha,draft:false});
    if (!verifiedPublication(await api.releaseByTag(tag), await api.readTag(tag))) {
      throw Error('本轮正式 WASM Release、Tag 或附件回读不符');
    }
  } catch (error) {
    const [current, ref, candidate] = await Promise.all([api.releaseByTag(tag),api.readTag(tag),api.releaseById(draft.id)]);
    // 请求回执丢失时以正式发布回读为准。
    if (verifiedPublication(current,ref)) return;
    const ownsCandidate = candidate?.id === draft.id && candidate.target_commitish === proof.source_sha
      && isDeepStrictEqual(moduleReleaseProof(candidate),proof);
    const stillDraft = candidate?.draft === true && candidate.tag_name === draft.tag_name && current?.id !== candidate.id;
    const promoted = candidate?.draft === false && candidate.tag_name === tag && current?.id === candidate.id;
    if (ownsCandidate && (stillDraft || promoted) && matchesTag(ref,proof.source_sha)) {
      if (promoted) await api.updateRelease(draft.id,{tag_name:draft.tag_name,target_commitish:proof.source_sha,draft:true});
      if (old) {
        const previous = await api.releaseById(old.releaseId);
        const archive = previous?.tag_name === previousTag && previous?.prerelease === true;
        if (previous?.draft === false && (archive || previous.tag_name === tag && previous.prerelease === false)
            && isDeepStrictEqual(wasmReplacementIdentity({...previous,tag_name:tag,prerelease:false},
              await api.readTag(previousTag),proof),old)) {
          await api.updateTag(tag,old.source,true);
          await verifiedTag(tag,old.source);
          if (archive) await api.updateRelease(old.releaseId,{tag_name:tag,target_commitish:old.source,prerelease:false});
          if (!isDeepStrictEqual(await readCurrent(),old)) throw Error('旧 WASM 恢复回读不符，原附件仍在归档中');
        }
      } else if (!current || promoted) {
        await api.deleteTag(tag);
      }
    }
    throw error;
  }
}

export function verifyModuleReleaseReceipt(release, id, pending, sha) {
  const match = cloudRunPattern.exec(pending.owner);
  const proof = moduleReleaseProof(release);
  if (!match || !proof || proof.schema !== 2 || proof.interface !== 2 || proof.repository !== product.repository
      || proof.workflow !== '.github/workflows/modules.yml' || proof.module_id !== id || proof.tag !== release.tag_name
      || String(proof.run_id) !== match[1] || String(proof.run_attempt) !== match[2] || proof.version !== pending.version
      || proof.source_sha !== pending.source || release.target_commitish !== pending.source) return false;
  if (release.draft || release.prerelease || sha !== pending.source) return false;
  const targets = ['macos', 'windows', 'linux-arm', 'linux-amd'];
  if (proof.assets?.length !== targets.length || release.assets?.length !== targets.length) return false;
  return targets.every(target => {
    const entry = proof.assets.find(asset => asset.target === target);
    const name = id + '-' + target + '-v' + pending.version + '.tar.gz';
    const actual = release.assets.find(asset => asset.name === name);
    return entry?.name === name && actual?.size === entry.size && entry.size > 0
      && /^[a-f0-9]{64}$/u.test(entry.sha256) && actual.digest === 'sha256:' + entry.sha256;
  });
}

async function reconcileModuleRelease(api, store, id, pending, publishDraft) {
  if (pending.phase === 'reserved' && !publishDraft) {
    return store.apply({id, operation: 'release', owner: pending.owner});
  }
  const tag = moduleRelease(id).title + '·全平台·v' + pending.version;
  const encoded = encodeURIComponent(tag);
  let {status, value} = await api('/releases/tags/' + encoded);
  // The tag endpoint can omit drafts. Locate them by exact tag before releasing a reservation.
  if (status === 404) {
    for (let page = 1; ; page++) {
      const list = await api('/releases?per_page=100&page=' + page);
      if (list.status !== 200 || !Array.isArray(list.value)) throw Error('无法核对模块发布回执');
      value = list.value.find(release => release.tag_name === tag);
      if (value) { status = 200; break; }
      if (list.value.length < 100) break;
    }
  }
  if (status === 200 && !value.draft) {
    const ref = await api('/git/ref/tags/' + encoded);
    if (ref.status !== 200 || ref.value.object?.type !== 'commit'
        || !verifyModuleReleaseReceipt(value, id, pending, ref.value.object.sha)) {
      throw Error('正式版回执尚不能核验，保留候选号');
    }
    return store.apply({id, operation: 'confirm', owner: pending.owner, source: pending.source});
  }
  if (status !== 200 && (publishDraft || status !== 404)) throw Error('模块发布结果尚未确认，保留候选号');
  if (status === 200) {
    const proof = moduleReleaseProof(value), match = cloudRunPattern.exec(pending.owner);
    if (proof?.repository !== product.repository || proof.workflow !== '.github/workflows/modules.yml'
        || proof.tag !== tag || proof.module_id !== id || proof.source_sha !== pending.source
        || proof.version !== pending.version || String(proof.run_id) !== match[1] || String(proof.run_attempt) !== match[2]) {
      throw Error('候选草稿归属不明，保留候选号');
    }
    if (publishDraft) {
      if (!verifyModuleReleaseReceipt({...value, draft: false}, id, pending, pending.source)) {
        throw Error('模块发布草稿的四平台附件未通过核验');
      }
      const finalized = await api('/releases/' + value.id, 'PATCH', {draft: false, make_latest: 'false'});
      if (finalized.status !== 200) throw Error('模块正式发布待核对，保留候选号');
      const formal = await api('/releases/' + value.id);
      const tagRef = await api('/git/ref/tags/' + encoded);
      if (formal.status !== 200 || tagRef.status !== 200 || tagRef.value.object?.type !== 'commit'
          || !verifyModuleReleaseReceipt(formal.value, id, pending, tagRef.value.object.sha)) {
        throw Error('模块正式发布回执待核对，保留候选号');
      }
      return store.apply({id, operation: 'confirm', owner: pending.owner, source: pending.source});
    }
    const tagRef = await api('/git/ref/tags/' + encoded);
    if (tagRef.status !== 404) {
      if (tagRef.status !== 200 || tagRef.value.object?.type !== 'commit' || tagRef.value.object.sha !== pending.source
          || (await api('/git/refs/tags/' + encoded, 'DELETE')).status !== 204) {
        throw Error('模块失败草稿的标签清理未确认');
      }
    }
    if ((await api('/releases/' + value.id, 'DELETE')).status !== 204) throw Error('模块失败草稿清理未确认');
  }
  // A create-release attempt can leave a tag even when its draft is missing.
  // Only release the number if there is no remaining tag to collide with a retry.
  if ((await api('/git/ref/tags/' + encoded)).status !== 404) throw Error('模块候选标签仍存在，保留候选号');
  return store.apply({id, operation: 'release', owner: pending.owner, provenFailure: true});
}

export async function moduleVersionCommand(request, token, fetcher = fetch) {
  if (!token) throw Error('缺少公民链模块版本记录授权');
  const {id, operation, owner} = request;
  moduleRelease(id);
  const api = moduleVersionGitHub(token, fetcher), store = moduleVersionStore(api);
  checkVersionOwner(owner);
  if (operation === 'settle-cloud') {
    const state = (await store.read(id)).state;
    if (state?.pending?.owner === owner && cloudRunPattern.test(owner)) {
      return reconcileModuleRelease(api, store, id, state.pending, request.publishDraft);
    }
    const record = state?.confirmed.find(record => record.owner === owner);
    if (request.publishDraft && !record) throw Error('模块发布候选记录不一致');
    return {record, committed: Boolean(record)};
  }
  if (operation === 'reserve') {
    const run = cloudRunPattern.exec(owner)?.[1];
    const previousSuccess = state => run && state?.confirmed
      .find(record => cloudRunPattern.exec(record.owner)?.[1] === run);
    const previous = (await store.read(id)).state;
    let already = previousSuccess(previous);
    if (already) return {record: already, committed: true};
    const pending = previous?.pending;
    const match = pending && cloudRunPattern.exec(pending.owner);
    if (match && pending.owner !== owner) {
      const prior = await api('/actions/runs/' + match[1] + '/attempts/' + match[2]);
      if (prior.status === 200 && prior.value.status === 'completed' && prior.value.path === '.github/workflows/modules.yml'
          && prior.value.head_sha === pending.source && prior.value.display_title === '公民链模块·' + id) {
        const reconciled = await reconcileModuleRelease(api, store, id, pending, false);
        already = previousSuccess(reconciled.state ?? (await store.read(id)).state);
        if (already) return {record: already, committed: true};
      }
    }
    request.version = moduleBuildVersion(id, {verify:true});
    request.baselines = await officialModuleVersions(api, id);
  }
  const {record, committed} = await store.apply(request);
  return {record, committed};
}

if (import.meta.main && process.argv[2] === 'module-version') {
  const request = JSON.parse(readFileSync(0, 'utf8'));
  const token = process.env.GH_TOKEN;
  try {
    const result = await moduleVersionCommand(request, token);
    console.log(JSON.stringify(result));
  } catch (error) {
    console.error('Error: ' + error.message);
    process.exitCode = 1;
  }
}
