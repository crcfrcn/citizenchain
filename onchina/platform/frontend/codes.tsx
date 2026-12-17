import { adminHeaders, request } from './http';
import type { AdminAuth } from './auth';
import type { InstitutionDetail, InstitutionListRow } from './orgs';
import { blake2b } from '@noble/hashes/blake2.js';
import { Fragment, useEffect, useCallback, useState, forwardRef } from 'react';
import { Input } from 'antd';
import type { InputProps, InputRef } from 'antd';

// 读取机构码、省市镇和CID元数据选项。 / Read the organization code, province, town and CID metadata options.


export type CidInstitutionCodeItem = {
  institutionCode: string;
  institutionCodeLabel: string;
};

export type CidProvinceItem = {
  provinceName: string;
  provinceCode: string;
};

export type CidCityItem = {
  cityName: string;
  cityCode: string;
};

export type CidTownItem = {
  townName: string;
  townCode: string;
};

export type CidMetaResult = {
  institutionOptions: CidInstitutionCodeItem[];
  provinces: CidProvinceItem[];
  allProvinces: CidProvinceItem[];
  scopedProvinceName?: string | null;
};

export async function getCidMeta(auth: AdminAuth): Promise<CidMetaResult> {
  return request<CidMetaResult>('/api/admin/cid/meta', {
    method: 'GET',
    headers: adminHeaders(auth),
  });
}

export async function listCidCities(auth: AdminAuth, provinceName: string): Promise<CidCityItem[]> {
  const params = new URLSearchParams({ provinceName });
  return request<CidCityItem[]>(`/api/admin/cid/china/cities?${params.toString()}`, {
    method: 'GET',
    headers: adminHeaders(auth),
  });
}

export async function listCidTowns(
  auth: AdminAuth,
  provinceName: string,
  cityCode: string,
): Promise<CidTownItem[]> {
  const params = new URLSearchParams({ provinceName, cityCode });
  return request<CidTownItem[]>(`/api/admin/cid/china/towns?${params.toString()}`, {
    method: 'GET',
    headers: adminHeaders(auth),
  });
}

// 缓存省市元数据、确定性机构目录和详情快照。 / Cache provincial and city metadata, determinative institutional catalogs and detailed snapshots.


const CID_META_CACHE_ID = 'cid-meta';
const CID_CITY_CACHE_ID = 'cid-cities';
// 缓存 ID 与载荷形状同时校验；不匹配时直接清理并回源。 / The cache ID is checked with the load shape at the same time; if it does not match, it will be cleaned up directly and returned to the source.
const OFFICIAL_INSTITUTION_CACHE_ID = 'official-institutions';
const EDUCATION_COMMITTEE_CACHE_ID = 'education-committees';
const INSTITUTION_DETAIL_CACHE_ID = 'institution-detail';
const GOV_MANIFEST_VERSION_KEY = 'cid:gov-manifest-version';

interface CachedPayload<T> {
  cacheId: string;
  data: T;
}

interface InstitutionRowsCachePayload {
  cacheId: string;
  accountId: string;
  institutionCode: string;
  provinceName: string;
  cityName: string;
  manifestVersion?: string | null;
  rows: InstitutionListRow[];
}

function readCache<T>(key: string, cacheId: string): T | null {
  try {
    const raw = localStorage.getItem(key);
    if (!raw) return null;
    const parsed = JSON.parse(raw) as CachedPayload<T>;
    if (parsed.cacheId !== cacheId || typeof parsed.data === 'undefined') {
      localStorage.removeItem(key);
      return null;
    }
    return parsed.data;
  } catch {
    localStorage.removeItem(key);
    return null;
  }
}

function writeCache<T>(key: string, cacheId: string, data: T) {
  try {
    localStorage.setItem(key, JSON.stringify({ cacheId: cacheId, data } satisfies CachedPayload<T>));
  } catch {
    // 确定性元数据缓存写入失败不能阻断页面展示。 / Determinitive metadata cache writing failure cannot block the page display.
  }
}

function cidMetaCacheKey(auth: AdminAuth): string {
  return ['cid:meta', CID_META_CACHE_ID, auth.accountId, auth.institutionCode].join(':');
}

function cidCitiesCacheKey(provinceName: string): string {
  return ['cid:cities', CID_CITY_CACHE_ID, provinceName].join(':');
}

export async function loadCachedCidMeta(auth: AdminAuth): Promise<CidMetaResult> {
  const key = cidMetaCacheKey(auth);
  const cacheId = CID_META_CACHE_ID;
  const cached = readCache<CidMetaResult>(key, cacheId);
  if (cached) return cached;
  const next = await getCidMeta(auth);
  writeCache(key, cacheId, next);
  return next;
}

// 防御字段漂移——缓存里只要存在 city_name/city_code 缺失的项就判脏,弃缓存回源。 / Defense field drift - as long as there is a missing item of city_name/city_code in the cache, it will be judged dirty and the cache will be returned to the source.
// 背景:后端 cities 字段曾从 name/code 改为 city_name/city_code 而缓存版本未 bump, / Background: The back-end cities field has been changed from name/code to city_name/city_code, and the cache version has not been bumped,
// 旧结构缓存静默残留会导致市卡片与注册局列表 join 失败。形状校验让缓存对结构漂移自愈。 / The old structure cache silent residue will cause the city card to fail to join the registry list. The shape check allows the cache to drift to the structure by itself.
function citiesCacheUsable(rows: CidCityItem[] | null): rows is CidCityItem[] {
  return (
    Array.isArray(rows)
    && rows.every((c) =>
      typeof c.cityName === 'string'
      && c.cityName.length > 0
      && typeof c.cityCode === 'string'
      && c.cityCode.length > 0)
  );
}

export async function loadCachedCidCities(
  auth: AdminAuth,
  provinceName: string,
): Promise<CidCityItem[]> {
  const key = cidCitiesCacheKey(provinceName);
  const cacheId = CID_CITY_CACHE_ID;
  const cached = readCache<CidCityItem[]>(key, cacheId);
  if (citiesCacheUsable(cached)) return cached;
  if (cached) localStorage.removeItem(key);
  const rows = await listCidCities(auth, provinceName);
  writeCache(key, cacheId, rows);
  return rows;
}

export function readCachedCidCities(provinceName: string): CidCityItem[] | null {
  const cached = readCache<CidCityItem[]>(cidCitiesCacheKey(provinceName), CID_CITY_CACHE_ID);
  return citiesCacheUsable(cached) ? cached : null;
}

export function officialInstitutionCacheKey(auth: AdminAuth, provinceName: string, cityName: string): string {
  const scopeCity = auth.scopeCityName || cityName || 'ALL';
  const scopeProvince = auth.scopeProvinceName || provinceName;
  return [
    'cid:official-institutions',
    OFFICIAL_INSTITUTION_CACHE_ID,
    auth.accountId,
    auth.institutionCode,
    scopeProvince,
    scopeCity,
  ].join(':');
}

export function readCachedOfficialInstitutionRows(key: string): InstitutionListRow[] | null {
  try {
    const raw = localStorage.getItem(key);
    if (!raw) return null;
    const parsed = JSON.parse(raw) as InstitutionRowsCachePayload;
    if (parsed.cacheId !== OFFICIAL_INSTITUTION_CACHE_ID || !Array.isArray(parsed.rows)) {
      localStorage.removeItem(key);
      return null;
    }
    if (parsed.rows.length === 0) {
      localStorage.removeItem(key);
      return null;
    }
    const latestManifestVersion = localStorage.getItem(GOV_MANIFEST_VERSION_KEY);
    if (
      latestManifestVersion
      && parsed.manifestVersion
      && parsed.manifestVersion !== latestManifestVersion
    ) {
      localStorage.removeItem(key);
      return null;
    }
    return parsed.rows;
  } catch {
    localStorage.removeItem(key);
    return null;
  }
}

export function writeCachedOfficialInstitutionRows(
  key: string,
  auth: AdminAuth,
  provinceName: string,
  cityName: string,
  rows: InstitutionListRow[],
  manifestVersion?: string | null,
) {
  if (rows.length === 0) return;
  try {
    if (manifestVersion) localStorage.setItem(GOV_MANIFEST_VERSION_KEY, manifestVersion);
    localStorage.setItem(
      key,
      JSON.stringify({
        cacheId: OFFICIAL_INSTITUTION_CACHE_ID,
        accountId: auth.accountId,
        institutionCode: auth.institutionCode,
        provinceName: auth.scopeProvinceName ||  provinceName,
        cityName: auth.scopeCityName || cityName || 'ALL',
        manifestVersion: manifestVersion ?? null,
        rows,
      } satisfies InstitutionRowsCachePayload),
    );
  } catch {
    // 公权机构确定性列表缓存只是展示加速,写失败不影响后端权威结果。 / The cache of the certainty list of public authorities only shows the acceleration, and the failure of writing does not affect the results of back-end authority.
  }
}

export function educationCommitteeCacheKey(auth: AdminAuth, provinceName: string, cityName: string): string {
  const scopeCity = auth.scopeCityName || cityName;
  const scopeProvince = auth.scopeProvinceName || provinceName;
  return [
    'cid:education-committees',
    EDUCATION_COMMITTEE_CACHE_ID,
    auth.accountId,
    auth.institutionCode,
    scopeProvince,
    scopeCity,
  ].join(':');
}

export function readCachedEducationCommitteeRows(key: string): InstitutionListRow[] | null {
  try {
    const raw = localStorage.getItem(key);
    if (!raw) return null;
    const parsed = JSON.parse(raw) as InstitutionRowsCachePayload;
    if (parsed.cacheId !== EDUCATION_COMMITTEE_CACHE_ID || !Array.isArray(parsed.rows)) {
      localStorage.removeItem(key);
      return null;
    }
    if (parsed.rows.length === 0) {
      localStorage.removeItem(key);
      return null;
    }
    return parsed.rows;
  } catch {
    localStorage.removeItem(key);
    return null;
  }
}

export function writeCachedEducationCommitteeRows(
  key: string,
  auth: AdminAuth,
  provinceName: string,
  cityName: string,
  rows: InstitutionListRow[],
) {
  try {
    if (rows.length === 0) {
      localStorage.removeItem(key);
      return;
    }
    localStorage.setItem(
      key,
      JSON.stringify({
        cacheId: EDUCATION_COMMITTEE_CACHE_ID,
        accountId: auth.accountId,
        institutionCode: auth.institutionCode,
        provinceName: auth.scopeProvinceName ||  provinceName,
        cityName: auth.scopeCityName ||  cityName,
        manifestVersion: null,
        rows,
      } satisfies InstitutionRowsCachePayload),
    );
  } catch {
    // 教育机构确定性市教委会缓存只是首屏展示加速,写失败不影响后端权威结果。 / The cache of the certainty of the Municipal Education Committee of educational institutions is only the first-screen display acceleration, and the failure of writing does not affect the back-end authoritative results.
  }
}

export function institutionDetailCacheKey(auth: AdminAuth, cidNumber: string): string {
  return [
    'cid:institution-detail',
    INSTITUTION_DETAIL_CACHE_ID,
    auth.accountId,
    auth.institutionCode,
    cidNumber,
  ].join(':');
}

export function readCachedInstitutionDetail(key: string): InstitutionDetail | null {
  return readCache<InstitutionDetail>(key, INSTITUTION_DETAIL_CACHE_ID);
}

export function writeCachedInstitutionDetail(key: string, detail: InstitutionDetail) {
  // 每次打开详情重新取得登记归属和经办资格。 / Obtain registrar authority again when opening an institution.
  writeCache(key, INSTITUTION_DETAIL_CACHE_ID, { ...detail, canUpdateNames: false });
}

// 编解码公民链CC58展示地址及固定前缀。 / Coding and decoding CitizenChain CC58 display address and fixed prefix.


export const CITIZENCHAIN_CC58_PREFIX = 2027;

const BASE58_ALPHABET = '123456789ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnopqrstuvwxyz';
const BASE58_INDEX = new Map<string, number>(
  [...BASE58_ALPHABET].map((ch, idx) => [ch, idx]),
);
const CC58PRE = new Uint8Array([0x53, 0x53, 0x35, 0x38, 0x50, 0x52, 0x45]);

function encodeBase58(bytes: Uint8Array): string {
  let zeros = 0;
  while (zeros < bytes.length && bytes[zeros] === 0) zeros++;

  // 转大整数 → base58 数字 / Convert large integers → base58 numbers
  const digits: number[] = [0];
  for (let i = zeros; i < bytes.length; i++) {
    let carry = bytes[i];
    for (let j = 0; j < digits.length; j++) {
      const v = digits[j] * 256 + carry;
      digits[j] = v % 58;
      carry = (v / 58) | 0;
    }
    while (carry > 0) {
      digits.push(carry % 58);
      carry = (carry / 58) | 0;
    }
  }

  let out = '';
  for (let i = 0; i < zeros; i++) out += BASE58_ALPHABET[0];
  for (let i = digits.length - 1; i >= 0; i--) out += BASE58_ALPHABET[digits[i]];
  return out;
}

function decodeBase58(input: string): Uint8Array {
  if (!input) throw new Error('地址为空');
  let zeros = 0;
  while (zeros < input.length && input[zeros] === BASE58_ALPHABET[0]) zeros++;

  const bytes: number[] = [0];
  for (const ch of input) {
    const v = BASE58_INDEX.get(ch);
    if (v === undefined) throw new Error('地址含非法字符');
    let carry = v;
    for (let i = 0; i < bytes.length; i++) {
      const x = bytes[i] * 58 + carry;
      bytes[i] = x & 0xff;
      carry = x >> 8;
    }
    while (carry > 0) {
      bytes.push(carry & 0xff);
      carry >>= 8;
    }
  }

  const out = new Uint8Array(zeros + bytes.length);
  for (let i = 0; i < bytes.length; i++) out[out.length - 1 - i] = bytes[i];
  return out;
}

/// 把 CC58 prefix 编码成 1 或 2 个字节，对照 substrate Cc58Codec： / Encode CC58 prefix into 1 or 2 bytes, and compare it with substrate Cc58Codec:
///   prefix ≤ 63       → 单字节 prefix / Prefix ≤ 63 → single-byte prefix
///   64 ≤ prefix ≤ 16383 → 双字节： / 64 ≤ prefix ≤ 16383 → Double byte:
///       first  = ((prefix & 0xfc) >> 2) | 0x40
///       second = (prefix >> 8) | ((prefix & 0x03) << 6)
function encodePrefix(prefix: number): Uint8Array {
  if (prefix < 0 || prefix > 16383) {
    throw new Error(`CC58 prefix 超出范围：${prefix}`);
  }
  if (prefix <= 63) {
    return new Uint8Array([prefix]);
  }
  const f = ((prefix & 0xfc) >> 2) | 0x40;
  const s = (prefix >> 8) | ((prefix & 0x03) << 6);
  return new Uint8Array([f, s]);
}

function decodePrefix(buf: Uint8Array): { prefix: number; len: number } {
  if (buf.length === 0) throw new Error('地址数据为空');
  const b0 = buf[0];
  if (b0 <= 63) {
    return { prefix: b0, len: 1 };
  }
  if (b0 <= 127) {
    if (buf.length < 2) throw new Error('CC58 prefix 截断');
    const b1 = buf[1];
    const prefix = ((b0 & 0x3f) << 2) | (b1 >> 6) | ((b1 & 0x3f) << 8);
    return { prefix, len: 2 };
  }
  throw new Error('CC58 prefix 编码无效');
}

function cc58Checksum(payload: Uint8Array): Uint8Array {
  const buf = new Uint8Array(CC58PRE.length + payload.length);
  buf.set(CC58PRE);
  buf.set(payload, CC58PRE.length);
  return blake2b(buf, { dkLen: 64 });
}

/// 把规范 account_id 编码成 CC58 展示地址。 / Encode the standard account_id into CC58 display address.
export function encodeCc58(accountId: string, prefix: number = CITIZENCHAIN_CC58_PREFIX): string {
  accountId = accountId.trim();
  if (!/^0x[0-9a-f]{64}$/.test(accountId)) {
    throw new Error('账户 ID 必须是小写 0x 加 64 位十六进制');
  }
  const cleaned = accountId.slice(2);
  const pubkey = new Uint8Array(32);
  for (let i = 0; i < 32; i++) {
    pubkey[i] = parseInt(cleaned.substr(i * 2, 2), 16);
  }
  const prefixBytes = encodePrefix(prefix);
  const payload = new Uint8Array(prefixBytes.length + pubkey.length);
  payload.set(prefixBytes);
  payload.set(pubkey, prefixBytes.length);
  const hash = cc58Checksum(payload);
  const checksum = hash.slice(0, 2);
  const full = new Uint8Array(payload.length + 2);
  full.set(payload);
  full.set(checksum, payload.length);
  return encodeBase58(full);
}

/// 把 CC58 地址解码回规范 account_id。 / Decode the CC58 address back to the specification account_id.
/// 同时校验 prefix 与校验和；任何不通过即抛错。 / Check the prefix and checksum at the same time; if you don't pass, you will throw an error.
export function decodeCc58(address: string, expectedPrefix: number = CITIZENCHAIN_CC58_PREFIX): string {
  const data = decodeBase58(address.trim());
  if (data.length < 3) throw new Error('地址长度无效');
  const { prefix, len: prefixLen } = decodePrefix(data);
  if (prefix !== expectedPrefix) {
    throw new Error(`地址 prefix 不匹配（应为 ${expectedPrefix}，实际 ${prefix}）`);
  }
  const payloadLen = data.length - prefixLen - 2;
  if (payloadLen !== 32) {
    throw new Error('地址账户长度不是 32 字节');
  }
  const payload = data.slice(0, prefixLen + payloadLen);
  const expectedChecksum = data.slice(prefixLen + payloadLen);
  const hash = cc58Checksum(payload);
  if (expectedChecksum[0] !== hash[0] || expectedChecksum[1] !== hash[1]) {
    throw new Error('地址校验和无效');
  }
  const pubkey = data.slice(prefixLen, prefixLen + payloadLen);
  let hex = '';
  for (let i = 0; i < pubkey.length; i++) {
    hex += pubkey[i].toString(16).padStart(2, '0');
  }
  return `0x${hex}`;
}

/// 安全版本：失败时返回原始值（用于无法保证输入正确性的展示场景）。 / Secure version: return the original value in case of failure (used for display scenarios where input correctness cannot be guaranteed).
export function tryEncodeCc58(accountId: string | null | undefined): string {
  if (!accountId) return '-';
  try {
    return encodeCc58(accountId);
  } catch {
    return accountId;
  }
}

// 缩写展示CID，保留完整业务值并支持复制原始标识。 / Abbreviated to display CID, retain the complete business value and support copying the original identification.


export const IDENTITY_CID_LABEL = '身份CID号';
const cidPattern = () => /(?<![A-Za-z0-9-])([A-Z0-9]{5}-[A-Z0-9]{5}-[0-9]{9})-[0-9]{4,10}(?![A-Za-z0-9-])/g;

/** 只省略已提供号码的年份段，不生成、补全或校验 CID。 / Only the year segment of the number that has been provided is omitted, and CID is not generated, complete or verified. */
export function formatIdentityCidText(value: string): string {
  return value.replace(cidPattern(), '$1');
}

/** 仅供系统提示文案；不得用于昵称、聊天正文或其他用户内容。 / Only for system prompt copy; not used for nicknames, chat body or other user content. */
export function identityCidUiText(value: string): string {
  return formatIdentityCidText(value).replace(
    /机构身份CID号|身份\s*ID|(?:公民|居民|机构|身份)\s*CID(?:\s*(?:编号|号码|号))?|公民号|(?:身份\s*)?CID\s*(?:编号|号码|号)|\bCID(?![A-Za-z0-9_])/g,
    IDENTITY_CID_LABEL,
  );
}

// 浏览器选择复制仍使用完整原号。只还原选择范围中完整选中的 CID， / The browser chooses to copy and still uses the full original number. Only restore the completely selected CID in the selection range,
// 不改写用户选择的其他文字，也不拦截输入框或已有的显式复制处理。 / It does not rewrite other text selected by the user, nor does it intercept the input box or the existing explicit copying processing.
let readers = 0;
function copyFullCid(event: ClipboardEvent) {
  if (event.defaultPrevented || !event.clipboardData) return;
  const target = event.target;
  if (target instanceof Element && target.closest('input,textarea,[contenteditable="true"]')) return;
  const selection = document.getSelection();
  if (!selection || selection.isCollapsed || selection.rangeCount !== 1) return;
  const range = selection.getRangeAt(0);
  const fragment = range.cloneContents();
  const tokens = [...document.querySelectorAll<HTMLElement>('[data-identity-cid]')]
    .filter(node => {
      const text = node.firstChild;
      return text?.nodeType === Node.TEXT_NODE && range.intersectsNode(node)
        && range.comparePoint(text, 0) === 0
        && range.comparePoint(text, text.textContent!.length) === 0;
    });
  if (!tokens.length) return;
  let text = selection.toString();
  let offset = 0;
  for (const token of tokens) {
    const visible = token.textContent!;
    const index = text.indexOf(visible, offset);
    if (index < 0) continue;
    const full = token.dataset.identityCid!;
    text = text.slice(0, index) + full + text.slice(index + visible.length);
    offset = index + full.length;
  }
  for (const node of fragment.querySelectorAll<HTMLElement>('[data-identity-cid]')) {
    if (node.textContent === formatIdentityCidText(node.dataset.identityCid!)) node.textContent = node.dataset.identityCid!;
    node.removeAttribute('data-identity-cid');
  }
  event.clipboardData.setData('text/plain', text);
  const html = document.createElement('div');
  html.append(fragment);
  event.clipboardData.setData('text/html', html.innerHTML);
  event.preventDefault();
}

/** 展示文本与完整原值分离；悬停、读屏显示短号，选择复制保留原号。 / The display text is separated from the complete original value; hover and read the screen to display the short sign, and choose to copy and keep the original number. */
export function IdentityCidText({ value, systemText = false }: { value: string | number | null | undefined; systemText?: boolean }) {
  useEffect(() => {
    if (readers++ === 0) document.addEventListener('copy', copyFullCid);
    return () => { if (--readers === 0) document.removeEventListener('copy', copyFullCid); };
  }, []);
  const original = value == null ? '' : String(value);
  const raw = systemText ? original.replace(
    /机构身份CID号|身份\s*ID|(?:公民|居民|机构|身份)\s*CID(?:\s*(?:编号|号码|号))?|公民号|(?:身份\s*)?CID\s*(?:编号|号码|号)|\bCID(?![A-Za-z0-9_])/g,
    IDENTITY_CID_LABEL,
  ) : original;
  const parts = [];
  let start = 0;
  for (const match of raw.matchAll(cidPattern())) {
    const index = match.index!;
    parts.push(<Fragment key={`text-${index}`}>{raw.slice(start, index)}</Fragment>);
    parts.push(<span key={`cid-${index}`} data-identity-cid={match[0]}>{match[1]}</span>);
    start = index + match[0].length;
  }
  parts.push(<Fragment key="tail">{raw.slice(start)}</Fragment>);
  return <>{parts}</>;
}

// 统一加载并向页面提供CID类型、机构和行政区元信息。 / Uniformly load and provide CID type, institution and administrative region meta information to the page.


export interface UseCidMetaResult {
  meta: CidMetaResult | null;
  loading: boolean;
  error: string | null;
  reload: () => Promise<void>;
}

export function useCidMeta(auth: AdminAuth | null): UseCidMetaResult {
  const [meta, setMeta] = useState<CidMetaResult | null>(null);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const reload = useCallback(async () => {
    if (!auth) {
      setMeta(null);
      setError(null);
      return;
    }
    setLoading(true);
    setError(null);
    try {
      const next = await loadCachedCidMeta(auth);
      setMeta(next);
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    } finally {
      setLoading(false);
    }
  }, [auth]);

  useEffect(() => {
    let cancelled = false;
    if (!auth) {
      setMeta(null);
      setError(null);
      return () => {
        cancelled = true;
      };
    }
    setLoading(true);
    setError(null);
    loadCachedCidMeta(auth)
      .then((next) => {
        if (!cancelled) setMeta(next);
      })
      .catch((err: unknown) => {
        if (!cancelled) {
          setError(err instanceof Error ? err.message : String(err));
        }
      })
      .finally(() => {
        if (!cancelled) setLoading(false);
      });
    return () => {
      cancelled = true;
    };
  }, [auth]);

  return { meta, loading, error, reload };
}

// 编辑和展示CID输入，协调缩写选区与原始完整标识。 / Edit and display CID input, and coordinate the abbreviation selection with the original complete logo.


/** 原输入控件继续接收/提交/复制完整值；非编辑时用短号覆盖显示。 / The original input control continues to receive/submit/copy the complete value; when not editing, it is overwritten with a short sign. */
export const IdentityCidInput = forwardRef<InputRef, InputProps>(function IdentityCidInput(props, ref) {
  const [editing, setEditing] = useState(false);
  const raw = props.value == null ? '' : String(props.value);
  const display = formatIdentityCidText(raw);
  const masked = (!editing || props.readOnly || props.disabled) && display !== raw;
  return <span style={{ display: 'inline-grid', position: 'relative', width: '100%' }}
    onFocusCapture={() => setEditing(true)} onBlurCapture={() => setEditing(false)}>
    <Input {...props} ref={ref} style={{ ...props.style, ...(masked ? { color: 'transparent', WebkitTextFillColor: 'transparent' } : {}) }} />
    {masked && <span aria-hidden="true" style={{ position: 'absolute', inset: '0 44px 0 12px', display: 'flex', alignItems: 'center', pointerEvents: 'none', overflow: 'hidden', whiteSpace: 'nowrap', fontSize: 14 }}>{display}</span>}
  </span>;
});
