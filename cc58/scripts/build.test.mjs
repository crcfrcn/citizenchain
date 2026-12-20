import { test } from 'node:test';
import assert from 'node:assert/strict';
import { validate, releaseManifest } from './build.mjs';
import fs from 'node:fs';
import { execFileSync } from 'node:child_process';
import { createRequire } from 'node:module';
const source = JSON.parse(fs.readFileSync(new URL('../cc58.json', import.meta.url)));
test('shared registration fields must retain their canonical hierarchy and order', () => {
  const changed=structuredClone(source), row=changed.registry[0];
  const country=row.properties.countryCode;delete row.properties.countryCode;row.properties.countryCode=country;
  assert.throws(()=>validate(changed),/Invalid CC58 fields/);
  const flat=structuredClone(source);flat.registry[0].countryCode=flat.registry[0].properties.countryCode;
  assert.throws(()=>validate(flat),/Invalid CC58 fields/);
});
test('registry rejects the removed specification field and other unknown root fields', () => {
  assert.equal(Object.hasOwn(source, 'specification'), false);
  assert.doesNotThrow(() => validate(source));
  for (const key of ['specification', 'unknown']) {
    const changed = structuredClone(source);
    changed[key] = 'https://invalid.example/';
    assert.throws(() => validate(changed), /Invalid CC58 fields/);
  }
});
test('every registered country has exactly six complete name fields', () => {
  const fields = ['full_name', 'short_name', 'full_name_zh', 'short_name_zh', 'full_name_en', 'short_name_en'];
  for (const row of source.registry) {
    assert.deepEqual(Object.keys(row.properties.countryName).sort(), [...fields].sort());
    for (const field of fields) {
      assert.ok(row.properties.countryName[field].trim(), `${row.properties.countryCode}.${field}`);
    }
  }
  for (const field of fields) {
    for (const invalid of [null, '', ' ', ' invalid', 'invalid\nname', '\u200fname', 'name\u202e', '\u061cname', 'name\u2069']) {
      const changed = structuredClone(source);
      changed.registry[0].properties.countryName[field] = invalid;
      assert.throws(() => validate(changed));
    }
  }
});
const china = source.registry.find(row => row.properties.cc58Format === 2027);
test('public RPC follows website, is required, and remains null until deployed', () => {
  for (const entry of [source.schema, ...source.registry]) {
    const fields = Object.keys(entry.properties);
    assert.equal(fields.indexOf('rpcUrl'), fields.indexOf('website') + 1);
  }
  assert.equal(china.properties.rpcUrl, 'https://nrcrpc.crcfrcn.com/');
  for (const value of [null, 'https://rpc.example/']) {
    const changed = structuredClone(source); changed.registry[0].properties.rpcUrl = value;
    assert.doesNotThrow(() => validate(changed));
  }
  for (const value of ['', 'https://', 'http://rpc.example/', 'https://rpc. example/', 123]) {
    const changed = structuredClone(source); changed.registry[0].properties.rpcUrl = value;
    assert.throws(() => validate(changed), /Invalid CC58 public RPC/);
  }
  const missing = structuredClone(source); delete missing.registry[0].properties.rpcUrl;
  assert.throws(() => validate(missing), /Invalid CC58 fields/);
});
const codes = Array.from({length: 26 * 26}, (_, i) => String.fromCharCode(65 + Math.floor(i / 26), 65 + i % 26)).filter(code => code !== 'CN');
const row = number => ({ ...china,
  name: `CitizenChain${number===2027?'CN':codes[number-1]}`,
  id: `citizenchain-${number===2027?'cn':codes[number-1].toLowerCase()}`,
  protocolId: `citizenchain-${number===2027?'cn':codes[number-1].toLowerCase()}`,
  properties: { ...china.properties, countryCode: number === 2027 ? 'CN' : codes[number - 1], genesisHash: '0x' + number.toString(16).padStart(64, '0'), cc58Format: number, tokenSymbol: number === 2027 ? china.properties.tokenSymbol : `T${number}` }
});
const data = (prefixes = [], retiredPrefixes = []) => ({ ...source, allocationStart: 1, allocationEnd: 2027, reservedPrefixes: [0], retiredPrefixes, registry: [...prefixes, 2027].map(row) });
test('consecutive allocation and permanent China exception', () => {
  assert.equal(validate(data()), 1);
  assert.equal(validate(data([1, 2])), 3);
  assert.equal(validate(data([1, 3], [2])), 4);
  assert.equal(validate(data(Array.from({ length: 47 }, (_, i) => i + 1))), 48);
  assert.equal(validate(data([], Array.from({ length: 2026 }, (_, i) => i + 1))), null);
});
test('reject zero, gaps, duplicates, overflow and invalid retirement', () => {
  for (const prefixes of [[0], [2], [1, 3], [1, 1], [2028], [2027]]) assert.throws(() => validate(data(prefixes)));
  for (const retired of [[0], [2], [2027], [1, 1]]) assert.throws(() => validate(data([], retired)));
  assert.throws(() => validate(data([1], [1])));
  const moved = data(); moved.registry[0].properties.cc58Format = 1; assert.throws(() => validate(moved));
});

test('native spelling joiners remain valid while directional marks are rejected', () => {
  const changed = structuredClone(source);
  changed.registry[0].properties.countryName.short_name = 'name\u200dpart';
  assert.doesNotThrow(() => validate(changed));
  const libya = source.registry.find(row => row.properties.countryCode === 'LY');
  const bahrain = source.registry.find(row => row.properties.countryCode === 'BH');
  assert.ok(!libya.properties.countryName.short_name.includes('\u200f'));
  assert.ok(!bahrain.properties.countryName.short_name.includes('\u200f'));
});

test('release identity and actual registry assets form one complete delivery', () => {
  const input = {version: '1.2.3', sourceSha: 'a'.repeat(40), runId: 42, runAttempt: 1,
    assets: [{name: 'cc58-1.2.3.crate', bytes: Buffer.from('synthetic crate')},
      {name: 'cc58.json', bytes: Buffer.from(JSON.stringify(source))},
      {name: 'crcfrcn-cc58-1.2.3.tgz', bytes: Buffer.from('synthetic npm')} ]};
  const manifest = releaseManifest(input);
  assert.equal(manifest.tag, 'v1.2.3');
  assert.equal(manifest.source_sha, input.sourceSha);
  assert.equal(manifest.verification.head_sha, input.sourceSha);
  assert.equal(manifest.verification.run_id, 42);
  assert.equal(manifest.registry.country_count, 195);
  assert.ok(manifest.assets.every(asset => asset.size > 0 && /^[a-f0-9]{64}$/u.test(asset.sha256)));
  for (const change of [{version: '1.2.3-rc1'}, {sourceSha: 'main'}, {runId: 0}, {runAttempt: 0},
    {assets: input.assets.slice(1)}, {assets: [...input.assets.slice(0, 2), input.assets[0]]},
    {assets: input.assets.map(asset => ({...asset, bytes: Buffer.alloc(0)}))},
    {assets: input.assets.map(asset => asset.name === 'cc58.json' ? {...asset, bytes: Buffer.from('{}')} : asset)}]) {
    assert.throws(() => releaseManifest({...input, ...change}));
  }
});

// 直接检查交付入口，防止构建时丢字段或继续使用旧层级。 / Check actual package entry points for dropped fields or obsolete nesting.
test('generated ESM, CommonJS and declarations deliver the full source registry', async () => {
  execFileSync(process.execPath, ['scripts/build.mjs'], {cwd: new URL('../', import.meta.url)});
  const esm = (await import('../npm_dist/esm/index.js')).default;
  const cjs = createRequire(import.meta.url)('../npm_dist/cjs/index.js');
  assert.equal(source.registry.length, 195);
  assert.deepEqual(esm, source.registry);
  assert.deepEqual(cjs, source.registry);
  for (const rows of [esm, cjs]) for (const row of rows) {
    assert.deepEqual(Object.keys(row), Object.keys(source.schema));
    assert.deepEqual(Object.keys(row.properties), Object.keys(source.schema.properties));
    assert.deepEqual(Object.keys(row.properties.countryName), Object.keys(source.schema.properties.countryName));
  }
  const pkg = JSON.parse(fs.readFileSync(new URL('../npm_dist/package.json', import.meta.url)));
  assert.equal(pkg.exports['.'].types, './index.d.ts');
  assert.equal(fs.readFileSync(new URL('../npm_dist/index.d.ts', import.meta.url), 'utf8'),
    fs.readFileSync(new URL('../src/types.d.ts', import.meta.url), 'utf8') + '\ndeclare const registry: Registry;\nexport default registry;\n');
  assert.equal(fs.readFileSync(new URL('../npm_dist/README.md', import.meta.url), 'utf8'),
    fs.readFileSync(new URL('../README.md', import.meta.url), 'utf8'));
});

test('duplicate countries and incomplete or malformed schema are rejected', () => {
  const duplicate = structuredClone(source);
  duplicate.registry[2].properties.countryCode = duplicate.registry[1].properties.countryCode;
  for(const key of ['name','id','protocolId'])duplicate.registry[2][key]=duplicate.registry[1][key];
  assert.throws(() => validate(duplicate), /Duplicate CC58 identity/);
  for (const change of [
    data => { data.schema = null; },
    data => { data.schema = {}; },
    data => { data.schema.properties.countryCode = null; },
    data => { data.schema.properties.countryCode = 'not bilingual'; },
    data => { delete data.schema.properties.countryName.full_name; },
    data => { data.schema.properties.website = ''; },
    data => { data.schema.unknown = '未知 / Unknown'; },
  ]) {
    const changed = structuredClone(source); change(changed);
    assert.throws(() => validate(changed));
  }
});

test('every registry and schema object rejects reordered fields', () => {
  for (const path of [[], ['schema'], ['schema', 'properties'], ['schema', 'properties', 'countryName'],
    ['schema', 'properties', 'signatureAlgorithms'], ['registry', 0], ['registry', 0, 'properties'],
    ['registry', 0, 'properties', 'countryName'], ['registry', 0, 'properties', 'signatureAlgorithms']]) {
    const changed = structuredClone(source);
    const object = path.reduce((value, key) => value[key], changed);
    const key = Object.keys(object)[0], value = object[key]; delete object[key]; object[key] = value;
    assert.throws(() => validate(changed), /Invalid CC58 fields/, JSON.stringify(path));
  }
});


test('every country uses canonical chain names and one id for P2P',()=>{
  assert.doesNotThrow(()=>validate(source));
  const index=source.registry.findIndex(row=>row.properties.countryCode==='US');
  for(const [key,value] of [['name','CitizenChain US'],['name','CitizenChainCN'],['id','citizenchain'],['id','citizenchain-cn'],['protocolId','citizenchain-cn']]) {
    const changed=structuredClone(source);changed.registry[index][key]=value;
    assert.throws(()=>validate(changed),/must match countryCode/);
  }
});
