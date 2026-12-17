import {deepEqual, ok} from 'node:assert/strict'; import {execFileSync} from 'node:child_process';
import {X509Certificate} from 'node:crypto'; import {cpSync, mkdirSync, readFileSync, writeFileSync} from 'node:fs';
import {request} from 'node:https'; import {homedir} from 'node:os'; import {join, resolve, sep} from 'node:path';
import {zstdDecompressSync} from 'node:zlib'; import {product,chainId} from './config.mjs';
const root = resolve(import.meta.dirname, '..'), name = product.id, {SKIP_WASM_BUILD: _skip, ...env} = process.env;
const genesis = '0x' + readFileSync(join(root, 'runtime/genesis/src/genesis.rs'), 'utf8').match(/GENESIS_HASH:[^=]+=\s*hex_literal::hex!\("([a-f0-9]{64})"\)/u)[1];
const hash = value => /^0x[0-9a-f]{64}$/u.test(value), version = value => Number.isInteger(value) && value >= 0 && value < 0xffffffff;
// 只验收声明和锁指定的正式版本，不在构建时另选版本或改锁。 / Verify the declared release without changing the source or lock during builds.
export async function prepareCc58({fetchImpl=fetch,read=readFileSync}={}) {
  const original=read(join(root,'Cargo.toml'),'utf8');
  const line=original.match(/^cc58\s*=\s*\{[^\n]+\}/mu)?.[0];
  if(!line) throw Error('Cargo.toml缺少cc58来源');
  const url=line.match(/git\s*=\s*"(https:\/\/github\.com\/[^"\s]+\.git)"/u)?.[1];
  const commit=line.match(/rev\s*=\s*"([a-f0-9]{40})"/u)?.[1];
  const entry=read(join(root,'Cargo.lock'),'utf8').split('[[package]]').find(block=>/^\s*name = "cc58"/u.test(block));
  const selected=entry?.match(/^version = "((?:0|[1-9]\d*)\.(?:0|[1-9]\d*)\.(?:0|[1-9]\d*))"/mu)?.[1];
  if(!url||!commit||!selected||!entry.includes(`source = "git+${url}?rev=${commit}#${commit}"`)) throw Error('CC58声明与锁文件不一致');
  const upstream=new URL(url).pathname.slice(1).replace(/\.git$/u,'');
  const get=async path=>{
    const response=await fetchImpl(`https://api.github.com/repos/${upstream}/${path}`,{headers:{Accept:'application/vnd.github+json',...(process.env.GH_TOKEN?{Authorization:`Bearer ${process.env.GH_TOKEN}`}:{})}});
    if(!response.ok) throw Error(`读取固定CC58正式版本失败：${response.status}`);
    return response.json();
  };
  const tag=`v${selected}`,release=await get('releases/tags/'+tag);
  if(release.tag_name!==tag||release.draft!==false||release.prerelease!==false||!release.published_at) throw Error('CC58不是指定的正式版本');
  let object=(await get('git/ref/tags/'+tag)).object;
  for(let i=0;object?.type==='tag'&&i<5;i++)object=(await get('git/tags/'+object.sha)).object;
  if(object?.type!=='commit'||object.sha!==commit) throw Error('CC58正式Tag与声明提交不一致');
  console.log(`CC58 Release: ${tag}`);return tag;
}
export async function rpcRequest(endpoint, method, params, {certificate} = {}) {
  const url = new URL(endpoint); ok(/^https:\/\/127\.0\.0\.1:\d+\/$/u.test(url.href) && certificate);
  return new Promise((resolve, reject) => {
    const req = request(url, {method: 'POST', ca: certificate, agent: false, signal: AbortSignal.timeout(15000), headers: {'content-type': 'application/json'}},
      async res => { try { let body = ''; for await (const chunk of res) { body += chunk; ok(body.length <= 65536); }
        const reply = JSON.parse(body); ok(res.statusCode === 200 && reply.jsonrpc === '2.0' && reply.id === 1 && !reply.error && Object.hasOwn(reply, 'result')); resolve(reply.result);
      } catch (error) { reject(error); } });
    req.on('error', reject).end(JSON.stringify({jsonrpc: '2.0', id: 1, method, params})); });
}
export async function fetchRuntimeBase(rpc, expected = genesis) {
  deepEqual(await rpc('chain_getBlockHash', [0]), expected); const blockHash = await rpc('chain_getFinalizedHead', []); ok(hash(blockHash));
  const {specName, specVersion, transactionVersion} = await rpc('state_getRuntimeVersion', [blockHash]);
  ok(specName === name && version(specVersion) && version(transactionVersion));
  return {genesisHash: expected, blockHash, specName, specVersion, transactionVersion};
}
// 与桌面正式数据目录保持一致，兼容四个平台。 / Match the desktop production data root on all four platforms.
export function runtimeDataDirectory(platform = process.platform, environment = process.env, home = homedir()) {
  const parent = platform === 'darwin' ? join(home, 'Library/Application Support')
    : platform === 'win32' ? environment.APPDATA || join(home, 'AppData/Roaming')
    : environment.XDG_DATA_HOME || join(home, '.local/share');
  const profile=environment.CITIZENCHAIN_DATA_PROFILE?.trim();
  if(profile&&!['prod','production','release','dev','development','debug'].includes(profile)) throw Error('invalid CITIZENCHAIN_DATA_PROFILE');
  return ['dev','development','debug'].includes(profile)?join(parent,'dev',chainId):join(parent,chainId);
}
export function readRuntimeCertificate(directory = runtimeDataDirectory()) {
  const hex = readFileSync(join(directory, 'rpc-certificate.hex'), 'utf8'); ok(/^(?:[a-f0-9]{2})+$/u.test(hex) && hex.length <= 65536); const der = Buffer.from(hex, 'hex'), cert = new X509Certificate(der); deepEqual(cert.raw, der); return cert.toString();
}
export async function automationInputs() {
  const certificate = readRuntimeCertificate(), base = await fetchRuntimeBase((m, p) => rpcRequest('https://127.0.0.1:9944', m, p, {certificate}));
  return {version: String(base.specVersion + 1), transaction_version: String(base.transactionVersion + 1), runtime_base: JSON.stringify(base)};
}
export function readRuntimeWasmVersion(bytes) {
  if (bytes.subarray(0, 8).toString('hex') === '52bc537646db8e05') bytes = zstdDecompressSync(bytes.subarray(8), {maxOutputLength: 50 * 1024 * 1024});
  const [section, extra] = WebAssembly.Module.customSections(new WebAssembly.Module(bytes), 'runtime_version'); ok(section && !extra);
  const data = Buffer.from(section), spec = data[0] >> 2, offset = 2 + spec + (data[1 + spec] >> 2);
  ok(data[0] % 4 === 0 && data[1 + spec] % 4 === 0 && data[offset + 12] === 0);
  return {specName: data.toString('utf8', 1, 1 + spec), specVersion: data.readUInt32LE(offset + 4), transactionVersion: data.readUInt32LE(offset + 13)};
}
if (import.meta.main) {
  const action = process.argv[2], fixture = action === 'fixture', work = resolve(env.CITIZENCHAIN_WORK_DIR), cargo = join(work, 'cargo-target');
  ok((fixture || action === 'build') && work.startsWith(join(root, 'target/build') + sep));
  const base = fixture ? null : JSON.parse(env.CITIZENCHAIN_RUNTIME_BASE), target = base && {specName: name, specVersion: base.specVersion + 1, transactionVersion: base.transactionVersion + 1};
  if (base) ok(base.genesisHash === genesis && hash(base.blockHash) && base.specName === name && version(base.specVersion) && version(base.transactionVersion) &&
    String(target.specVersion) === env.CITIZENCHAIN_RELEASE_VERSION && String(target.transactionVersion) === env.CITIZENCHAIN_RUNTIME_TRANSACTION_VERSION);
  const source = join(root, 'runtime/src/lib.rs'), original = base && readFileSync(source, 'utf8');
  if (original) writeFileSync(source, original.replace(/^(    spec_version: )\d+,/m, (_, prefix) => prefix + target.specVersion + ",").replace(/^(    transaction_version: )\d+,/m, (_, prefix) => prefix + target.transactionVersion + ","));
  const features = ['std'];
  if (fixture && env.CITIZENCHAIN_CROSSCHAIN_TEST_FIXTURE === '1') features.push('crosschain-test-fixtures');
  if (env.CITIZENCHAIN_RUNTIME_OPERATION === '1') features.push('operation');
  try { execFileSync('cargo', ['--config', 'config.toml', 'build', '--locked', '--release', '-p', 'runtime', '--no-default-features', '--features', features.join(',')],
    {cwd: root, stdio: 'inherit', env: {...env, CARGO_TARGET_DIR: cargo, CITIZENCHAIN_BUILD_RUNTIME_WASM: '1'}}); } finally { if (original) writeFileSync(source, original); }
  const output = join(work, fixture ? 'fixture' : 'artifact'); mkdirSync(output, {recursive: true}); for (const file of fixture ? ['runtime.wasm'] : product.platforms.wasm.files) {
    const source = join(cargo, 'release/wbuild/runtime', file); if (target) deepEqual(readRuntimeWasmVersion(readFileSync(source)), target); cpSync(source, join(output, file));
  }
}
