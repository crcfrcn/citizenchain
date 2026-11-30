// 缓存省市元数据、确定性机构目录和详情快照。 / Cache provincial and city metadata, determinative institutional catalogs and detailed snapshots.

import type { AdminAuth } from '../authentication/types';
import type { InstitutionDetail, InstitutionListRow } from '../institutions/api';
import { getCidMeta, listCidCities, type CidCityItem, type CidMetaResult } from './api';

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
  writeCache(key, INSTITUTION_DETAIL_CACHE_ID, detail);
}
