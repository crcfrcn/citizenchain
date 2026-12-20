import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { createHash } from 'node:crypto';
import { execFileSync } from 'node:child_process';

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const keys = (value, expected) => {
  if (!value || typeof value !== 'object' || Array.isArray(value) || JSON.stringify(Object.keys(value)) !== JSON.stringify(expected)) throw Error('Invalid CC58 fields');
};
const text = value => typeof value === 'string' && value.length > 0 && !/\s/u.test(value);
const identifier = value => typeof value === 'string' && /^[a-z][a-z0-9]*(?:-[a-z0-9]+)*$/u.test(value);
const description = value => typeof value === 'string' && value.split(' / ').length === 2 && value.split(' / ').every(part => part.trim().length > 0);
const entryFields = row => {
  keys(row, ['description', 'name', 'id', 'chainType', 'protocolId', 'properties']);
  keys(row.properties, ['countryCode', 'countryName', 'cc58Format', 'tokenSymbol', 'tokenDecimals', 'genesisHash', 'signatureAlgorithms', 'website', 'rpcUrl']);
  keys(row.properties.countryName, ['full_name', 'short_name', 'full_name_zh', 'short_name_zh', 'full_name_en', 'short_name_en']);
  keys(row.properties.signatureAlgorithms, ['transaction', 'finality']);
};
// schema 与登记共用层级和顺序，每个叶项必须是中英说明。 / Schema and entries share field structure and order; every schema leaf is bilingual text.
const schemaText = value => value && typeof value === 'object' && !Array.isArray(value)
  ? Object.values(value).every(schemaText) : description(value);
export function validate(data) {
  keys(data, ['schema', 'registry', 'reservedPrefixes', 'allocationStart', 'allocationEnd', 'retiredPrefixes']);
  entryFields(data.schema);
  if (!schemaText(data.schema)) throw Error('Invalid CC58 schema');
  const rows = data.registry;
  if (data.allocationStart !== 1 || data.allocationEnd !== 2027 || JSON.stringify(data.reservedPrefixes) !== '[0]') throw Error('CC58 range must be 1–2027; 0 is forbidden');
  if (!Array.isArray(rows) || !Array.isArray(data.retiredPrefixes)) throw Error('Invalid CC58 registry');
  for (const row of rows) {
    entryFields(row);
    if (Object.values(row.properties.countryName).some(value => typeof value !== 'string' || !value.trim() || value.trim() !== value || /[\p{Cc}\u061c\u200e\u200f\u202a-\u202e\u2066-\u2069]/u.test(value))) throw Error('Invalid complete country names');
    if (!description(row.description)) throw Error('Invalid bilingual description');
    const p = row.properties;
    if (p.rpcUrl !== null && (!text(p.rpcUrl) || !p.rpcUrl.startsWith('https://') || p.rpcUrl.length <= 8)) throw Error('Invalid CC58 public RPC URL');
    // 公共登记统一国别命名；既有id去重同时保证protocolId唯一。 / Registry naming is national; existing id uniqueness also guarantees protocolId uniqueness.
    if (row.name !== `CitizenChain${p.countryCode}` || row.id !== `citizenchain-${String(p.countryCode).toLowerCase()}` || row.protocolId !== row.id) throw Error('CC58 name, id and protocolId must match countryCode');
    if (!text(row.name) || !identifier(row.id) || !identifier(row.protocolId) || !['Live', 'Development', 'Local'].includes(row.chainType) || (typeof row.properties.countryCode !== 'string' || !/^[A-Z]{2}$/u.test(row.properties.countryCode)) || (row.properties.genesisHash !== null && (typeof row.properties.genesisHash !== 'string' || !/^0x[0-9a-f]{64}$/u.test(row.properties.genesisHash))) || !text(row.properties.website) || !row.properties.website.startsWith('https://')) throw Error('Invalid CC58 chain identity');
    if (!Number.isInteger(p.cc58Format) || p.cc58Format < 1 || p.cc58Format > 2027 || (p.tokenSymbol !== null && !text(p.tokenSymbol)) || (p.tokenDecimals !== null && (!Number.isInteger(p.tokenDecimals) || p.tokenDecimals < 0 || p.tokenDecimals > 255))) throw Error('Invalid CC58 properties');
    for (const algorithms of Object.values(row.properties.signatureAlgorithms)) if (!Array.isArray(algorithms) || !algorithms.length || algorithms.some(value => !identifier(value)) || new Set(algorithms).size !== algorithms.length) throw Error('Invalid CC58 signature algorithms');
    if ((p.cc58Format === 2027) !== (row.id === 'citizenchain-cn') || (row.id === 'citizenchain-cn' && (row.properties.genesisHash === null || row.name !== 'CitizenChainCN' || row.properties.countryCode !== 'CN' || row.protocolId !== row.id || p.tokenSymbol !== 'GMB' || p.tokenDecimals !== 2))) throw Error('CitizenChainCN must retain its registered identity and 2027');
  }
  if (rows.filter(row => row.id === 'citizenchain-cn').length !== 1) throw Error('CitizenChainCN is required');
  for (const values of [rows.map(row => row.id), rows.map(row => row.properties.cc58Format), rows.map(row => row.properties.countryCode)]) if (new Set(values).size !== rows.length) throw Error('Duplicate CC58 identity');
  const symbols = rows.map(row => row.properties.tokenSymbol).filter(symbol => symbol !== null);
  if (new Set(symbols).size !== symbols.length) throw Error('Duplicate tokenSymbol');
  const hashes = rows.map(row => row.properties.genesisHash).filter(hash => hash !== null);
  if (new Set(hashes).size !== hashes.length) throw Error('Duplicate genesisHash');
  const issued = [...rows.filter(row => row.properties.cc58Format !== 2027).map(row => row.properties.cc58Format), ...data.retiredPrefixes].sort((a, b) => a - b);
  if (issued.some((p, i) => !Number.isInteger(p) || p !== i + 1 || p >= 2027)) throw Error('CC58 formats must be consecutive from 1; retired formats stay occupied');
  return issued.length < 2026 ? issued.length + 1 : null;
}

// 发布清单记录同一次自动化验证的源码与真实附件，不从其它版本补件。 / Record one verified source and its actual release assets.
export function releaseManifest({version, sourceSha, runId, runAttempt, assets}) {
  if (!/^(0|[1-9]\d*)\.(0|[1-9]\d*)\.(0|[1-9]\d*)$/u.test(version) ||
      !/^[a-f0-9]{40}$/u.test(sourceSha) || !Number.isSafeInteger(runId) || runId < 1 ||
      !Number.isSafeInteger(runAttempt) || runAttempt < 1) throw Error('Invalid release identity');
  const expected = [`cc58-${version}.crate`, 'cc58.json', `crcfrcn-cc58-${version}.tgz`];
  if (!Array.isArray(assets) || assets.length !== expected.length ||
      new Set(assets.map(asset => asset.name)).size !== expected.length ||
      assets.some(asset => !expected.includes(asset.name) || !Buffer.isBuffer(asset.bytes) || !asset.bytes.length)) throw Error('Incomplete release assets');
  const registry = JSON.parse(assets.find(asset => asset.name === 'cc58.json').bytes);
  validate(registry);
  return {
    schema: 1, repository: 'crcfrcn/cc58', version, tag: `v${version}`, source_sha: sourceSha,
    verification: {workflow: '.github/workflows/ci.yml', run_id: runId, run_attempt: runAttempt,
      url: `https://github.com/crcfrcn/cc58/actions/runs/${runId}`, head_sha: sourceSha, conclusion: 'success'},
    packaging: {origin: 'github-actions', source_sha: sourceSha},
    registry: {country_count: registry.registry.length, china_format: 2027},
    assets: assets.map(({name, bytes}) => ({name, size: bytes.length, sha256: createHash('sha256').update(bytes).digest('hex')}))
  };
}

if (process.argv[1] && path.resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  const data = JSON.parse(fs.readFileSync(path.join(root, 'cc58.json')));
  const next = validate(data);
  if (process.argv.includes('--next')) {
    if (next === null) throw Error('CC58 prefix space exhausted');
    console.log(next);
  } else if (!process.argv.includes('--check')) {
    const pkg = JSON.parse(fs.readFileSync(path.join(root, 'package.json')));
    const out = path.join(root, 'npm_dist');
    const registry = data.registry;
    for (const dir of ['cjs', 'esm']) fs.mkdirSync(path.join(out, dir), { recursive: true });
    for (const [dir, type, code] of [['cjs', 'commonjs', 'module.exports = '], ['esm', 'module', 'export default ']]) {
      fs.writeFileSync(path.join(out, dir, 'package.json'), JSON.stringify({ type }));
      fs.writeFileSync(path.join(out, dir, 'index.js'), code + JSON.stringify(registry) + ';\n');
    }
    delete pkg.scripts;
    Object.assign(pkg, { type: 'module', main: './cjs/index.js', module: './esm/index.js', types: './index.d.ts', exports: { '.': { types: './index.d.ts', require: './cjs/index.js', import: './esm/index.js' }, './package.json': './package.json' } });
    fs.writeFileSync(path.join(out, 'package.json'), JSON.stringify(pkg, null, 2));
    fs.writeFileSync(path.join(out, 'index.d.ts'), fs.readFileSync(path.join(root, 'src/types.d.ts'), 'utf8') + '\ndeclare const registry: Registry;\nexport default registry;\n');
    for (const file of ['README.md', 'LICENSE']) fs.copyFileSync(path.join(root, file), path.join(out, file));
    if (process.argv.includes('--release')) {
      const {GITHUB_SHA: sourceSha, GITHUB_RUN_ID, GITHUB_RUN_ATTEMPT, GITHUB_ACTIONS} = process.env;
      const runId = Number(GITHUB_RUN_ID), runAttempt = Number(GITHUB_RUN_ATTEMPT);
      if (GITHUB_ACTIONS !== 'true' || execFileSync('git', ['rev-parse', 'HEAD'], {cwd: root, encoding: 'utf8'}).trim() !== sourceSha) throw Error('Release requires the current GitHub Actions source');
      const version = pkg.version;
      const cargoVersion = /^version = "([^"]+)"/mu.exec(fs.readFileSync(path.join(root, 'Cargo.toml'), 'utf8'))?.[1];
      const lock = JSON.parse(fs.readFileSync(path.join(root, 'package-lock.json')));
      if (cargoVersion !== version || lock.version !== version || lock.packages[''].version !== version) throw Error('Release versions differ');
      const destination = path.join(root, 'target/release');
      fs.mkdirSync(path.dirname(destination), {recursive: true});
      fs.mkdirSync(destination);
      execFileSync('cargo', ['--config', 'config.toml', 'package', '--locked', '--offline'], {cwd: root, stdio: 'inherit'});
      const crateName = `cc58-${version}.crate`;
      const crate = path.resolve(root, process.env.CARGO_TARGET_DIR || 'target', 'package', crateName);
      fs.copyFileSync(crate, path.join(destination, crateName));
      if (!execFileSync('tar', ['-xOf', crate, `cc58-${version}/cc58.json`]).equals(fs.readFileSync(path.join(root, 'cc58.json')))) throw Error('Packaged registry differs');
      const packed = JSON.parse(execFileSync('npm', ['pack', './npm_dist', '--offline', '--ignore-scripts', '--json', '--pack-destination', destination], {cwd: root, encoding: 'utf8'}));
      const tgz = `crcfrcn-cc58-${version}.tgz`;
      if (packed.length !== 1 || packed[0].filename !== tgz) throw Error('Unexpected npm release archive');
      fs.copyFileSync(path.join(root, 'cc58.json'), path.join(destination, 'cc58.json'));
      const assets = [crateName, 'cc58.json', tgz].map(name => ({name, bytes: fs.readFileSync(path.join(destination, name))}));
      const manifest = releaseManifest({version, sourceSha, runId, runAttempt, assets});
      const manifestBytes = Buffer.from(JSON.stringify(manifest, null, 2) + '\n');
      fs.writeFileSync(path.join(destination, 'release-manifest.json'), manifestBytes);
      const sums = [...assets, {name: 'release-manifest.json', bytes: manifestBytes}]
        .map(({name, bytes}) => createHash('sha256').update(bytes).digest('hex') + '  ' + name).join('\n') + '\n';
      fs.writeFileSync(path.join(destination, 'SHA256SUMS'), sums);
      console.log(JSON.stringify({version, tag: manifest.tag, sourceSha, output: destination}));
    }
  }
}
