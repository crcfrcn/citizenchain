// 注册局可见辖区、登记选项缓存与省市选择组件。
import React from 'react';
import { useEffect, useMemo, useState } from 'react';
import type { AdminAuth } from '@citizenchain/onstate-platform/authentication/types';
import { adminRequest, adminHeaders, request } from '@citizenchain/onstate-platform/http';

import { passkeySubmitHeaders } from '@citizenchain/onstate-platform/authentication/security';
import { submitChainSign, useChainSign } from '@citizenchain/onstate-platform/qr/useChainSign';

export type RegistrationDraft = {
  signer: string;
  area: string;
  town?: string;
  federal: boolean;
  names?: string[];
  tradeName?: string;
};

// 迁出局第一次回读不得早于经办人收到回执的最终块。
const registryBlocks = new WeakMap<AdminAuth, number>();

export function finalizedDirectoryBlock(auth: AdminAuth): number | undefined {
  return registryBlocks.get(auth);
}

export function setFinalizedDirectoryBlock(auth: AdminAuth, params: URLSearchParams): void {
  const block = finalizedDirectoryBlock(auth);
  if (block !== undefined) params.set('minFinalizedBlock', String(block));
}

export async function saveRegistrationDetails(
  auth: AdminAuth,
  prepareUrl: string,
  completeUrl: string,
  draft: RegistrationDraft,
  signChain: ReturnType<typeof useChainSign>['signChain'],
): Promise<string> {
  type SigningRequest = {
    requestId: string;
    signRequest: string;
    accountId: string;
    expiresAt: number;
    registrarCidNumber: string;
  };
  const headers = await passkeySubmitHeaders(auth, { 'content-type': 'application/json' });
  const draftQr = await adminRequest<SigningRequest>(prepareUrl, auth, {
    method: 'POST', headers, body: JSON.stringify(draft),
  });
  // 主体只扫一次。回扫统一面板后，注册局经办人按原冷签流程提交。
  const subject = await signChain(draftQr.requestId, draftQr.signRequest, {
    captureResponse: true, expectedAccountId: draftQr.accountId, expiresAt: draftQr.expiresAt,
    title: '资料变更签名', qrHint: '请使用本次选定的绑定钱包扫码签名',
  });
  if (!subject.response) throw new Error('未收到钱包签名');
  const transaction = await adminRequest<SigningRequest>(completeUrl, auth, {
    method: 'POST', headers: { 'content-type': 'application/json' },
    body: JSON.stringify({ signResponse: subject.response }),
  });
  const officer = await signChain(transaction.requestId, transaction.signRequest, {
    expectedAccountId: transaction.accountId, expiresAt: transaction.expiresAt,
  });
  const receipt = await submitChainSign(auth, transaction.requestId, officer.accountId, officer.signature);
  if (transaction.registrarCidNumber !== auth.institutionCidNumber && typeof receipt.blockNumber === 'number') {
    registryBlocks.set(auth, Math.max(registryBlocks.get(auth) ?? 0, receipt.blockNumber));
  }
  return transaction.registrarCidNumber;
}

export const registrationOffices = [
  { value: 'FRG', label: '联邦注册局' },
  { value: 'CREG', label: '属地市注册局' },
];

// 按后端规则识别联邦和下级注册局。 / Identify federal and subordinate registrars according to back-end rules.

export const TIER1_REGISTRY_CODE = 'FRG';

/** Tier2 下级注册局机构码(本期 = 市注册局),由 Tier1 供给。 / Tier2 subordinate registry code (current period = municipal registry), provided by Tier1. */
export const TIER2_REGISTRY_CODE = 'CREG';

/** 是否为 Tier1 创世注册局(本期 = 联邦注册局)。 / Whether it is Tier1 Genesis Registry (current issue = Federal Registry). */
export function isTier1Registry(institutionCode: string | null | undefined): boolean {
  return institutionCode === TIER1_REGISTRY_CODE;
}

/** 是否为 Tier2 下级注册局(本期 = 市注册局)。 / Whether it is a Tier2 subordinate registry (current period = municipal registry). */
export function isSubordinateRegistry(institutionCode: string | null | undefined): boolean {
  return institutionCode === TIER2_REGISTRY_CODE;
}

// 按登录机构行政层级派生前端可见范围及规范省名。 / Derive the visible scope of the front-end and the standardized provincial name according to the administrative level of the registered institution.


export interface VisibleScope {
  /** 全国可见(NATIONAL 档);为 true 时写权限不再按 lockedProvinceName 收紧。 / NATIONAL file; when it is true, the write permission is no longer tightened by lockedProvinceName. */
  nationwide: boolean;
  /** 可见省份列表。空数组 = "无可见省 / 全国"。 / You can see the list of provinces. Empty array = "No visible province / national". */
  provinces: string[];
  /** 可见市列表。空数组 = "不限市"(全国/省级)。 / The list of cities can be seen. Empty array = "unlimited city" (national/provincial). */
  cities: string[];
  /** 可见镇列表。空数组 = "不限镇"(全国/省级/市级)。 / You can see the list of towns. Empty array = "unlimited town" (national/provincial/municipal). */
  towns: string[];
  /** 是否可以增删改(本辖区内才有写权限)。 / Can I add, delete or modify (only within this jurisdiction has the right to write). */
  canWrite: boolean;
  /** 进 tab 时跳过省列表直接进入省详情(省级及以下)。 / When entering the tab, skip the provincial list and directly enter the provincial details (provincial and below). */
  skipProvinceList: boolean;
  /** 进 tab 时跳过市列表直接进入市详情(市级及以下)。 / When entering the tab, skip the city list and go directly to the city details (city level and below). */
  skipCityList: boolean;
  /** 进 tab 时跳过镇列表直接进入镇详情(仅镇级)。 / When entering tab, skip the town list and go directly to the town details (town level only). */
  skipTownList: boolean;
  /** 锁定的省名称(省级及以下必填)。 / The name of the province of pinned (required at the provincial level and below). */
  lockedProvinceName: string | null;
  /** 锁定的市名称(市级及以下必填)。 / The name of the city pinned (required at the municipal level and below). */
  lockedCityName: string | null;
  /** 锁定的镇名称(仅镇级必填)。 / The town name of pinned (only the town level is required). */
  lockedTownName: string | null;

  /** 判断某省是否在可见范围内。 / Judge whether a province is within the visible range. */
  includesProvince(provinceName: string): boolean;
  /** 判断某市是否在可见范围内。 / Judge whether a city is within the visible range. */
  includesCity(cityName: string): boolean;
  /** 判断某镇是否在可见范围内。 / Judge whether a town is within the visible range. */
  includesTown(townName: string): boolean;
  /** 判断某省是否允许写操作(跨辖区一律置灰)。 / Judge whether a province allows writing operations (all cross-jurisdictions are grayed up). */
  canWriteProvince(provinceName: string): boolean;
  /** 判断某市是否允许写操作(跨市置灰;省级本省内任意市可写)。 / Judge whether a city allows writing operations (cross-city ash; any city in the provincial province can write). */
  canWriteCity(provinceName: string, cityName: string): boolean;
  /** 判断某镇是否允许写操作(跨镇置灰;市级及以上本辖区内任意镇可写)。 / Judge whether a town is allowed to write operations (cross-town placement; any town within the jurisdiction of the city level and above can be written). */
  canWriteTown(provinceName: string, cityName: string, townName: string): boolean;
}

type ScopeBase = Omit<
  VisibleScope,
  | 'includesProvince'
  | 'includesCity'
  | 'includesTown'
  | 'canWriteProvince'
  | 'canWriteCity'
  | 'canWriteTown'
>;

function makeScope(base: ScopeBase): VisibleScope {
  return {
    ...base,
    // 前端 Dashboard 全局视图:任意行政区都"可见",只是写权限按 locked* 收紧。 / Front-end Dashboard global view: Any administrative district is "visible", but the write permission is tightened by pressing locked*.
    includesProvince(_province: string) {
      return true;
    },
    includesCity(_city: string) {
      return true;
    },
    includesTown(_town: string) {
      return true;
    },
    canWriteProvince(provinceName: string) {
      if (!base.canWrite) return false;
      if (base.nationwide) return true;
      if (!base.lockedProvinceName) return false;
      return provinceName === base.lockedProvinceName;
    },
    canWriteCity(provinceName: string, cityName: string) {
      if (!base.canWrite) return false;
      if (base.nationwide) return true;
      if (!base.lockedProvinceName || provinceName !== base.lockedProvinceName) return false;
      // 省级本省内任意市;市级及以下必须等于自己 lockedCityName。 / Any city in the provincial province; the municipal level and below must be equal to its own lockedCityName.
      if (base.lockedCityName && cityName !== base.lockedCityName) return false;
      return true;
    },
    canWriteTown(provinceName: string, cityName: string, townName: string) {
      if (!this.canWriteCity(provinceName, cityName)) return false;
      // 市级及以上本市内任意镇;镇级必须等于自己 lockedTownName。 / Municipal level and above any town in the city; the town level must be equal to your own lockedTownName.
      if (base.lockedTownName && townName !== base.lockedTownName) return false;
      return true;
    },
  };
}

export function normalizeScopeProvinceName(value: string | null | undefined): string | null {
  const province = value?.trim();
  if (!province || province === '全国') return null;
  return province;
}

function noAuthScope(): VisibleScope {
  return makeScope({
    nationwide: false,
    provinces: ['__NO_AUTH__'],
    cities: ['__NO_AUTH__'],
    towns: ['__NO_AUTH__'],
    canWrite: false,
    skipProvinceList: false,
    skipCityList: false,
    skipTownList: false,
    lockedProvinceName: null,
    lockedCityName: null,
    lockedTownName: null,
  });
}

function nationalScope(): VisibleScope {
  return makeScope({
    nationwide: true,
    provinces: [],
    cities: [],
    towns: [],
    canWrite: true,
    skipProvinceList: false,
    skipCityList: false,
    skipTownList: false,
    lockedProvinceName: null,
    lockedCityName: null,
    lockedTownName: null,
  });
}

function provinceScope(auth: AdminAuth): VisibleScope {
  const provinces = auth.scopeProvinceNames.map(normalizeScopeProvinceName).filter((name): name is string => !!name);
  const provinceName = provinces.length === 1 ? provinces[0] : null;
  return makeScope({
    nationwide: false,
    provinces,
    cities: [],
    towns: [],
    // 缺省域是后端投影错误,前端进入只读错误态,不造伪省名。 / The missing province is a back-end projection error, and the front-end enters the read-only error state, and the pseudo-provincial name is not made.
    canWrite: provinces.length > 0,
    skipProvinceList: !!provinceName,
    skipCityList: false,
    skipTownList: false,
    lockedProvinceName: provinceName,
    lockedCityName: null,
    lockedTownName: null,
  });
}

function cityScope(auth: AdminAuth): VisibleScope {
  const provinceName = normalizeScopeProvinceName(auth.scopeProvinceName);
  const cityName = auth.scopeCityName?.trim() || null;
  return makeScope({
    nationwide: false,
    provinces: provinceName ? [provinceName] : [],
    cities: cityName ? [cityName] : [],
    towns: [],
    canWrite: !!provinceName && !!cityName,
    skipProvinceList: true,
    skipCityList: true,
    skipTownList: false,
    lockedProvinceName: provinceName,
    lockedCityName: cityName,
    lockedTownName: null,
  });
}

function townScope(auth: AdminAuth): VisibleScope {
  const provinceName = normalizeScopeProvinceName(auth.scopeProvinceName);
  const cityName = auth.scopeCityName?.trim() || null;
  const townName = auth.scopeTownName?.trim() || null;
  return makeScope({
    nationwide: false,
    provinces: provinceName ? [provinceName] : [],
    cities: cityName ? [cityName] : [],
    towns: townName ? [townName] : [],
    canWrite: !!provinceName && !!cityName && !!townName,
    skipProvinceList: true,
    skipCityList: true,
    skipTownList: true,
    lockedProvinceName: provinceName,
    lockedCityName: cityName,
    lockedTownName: townName,
  });
}

export function hasRegistryCommissionerRole(auth: AdminAuth): boolean {
  return (isTier1Registry(auth.institutionCode) && auth.roleCodes.includes('FEDERAL_REGISTRY_COMMISSIONER'))
    || (isSubordinateRegistry(auth.institutionCode) && auth.roleCodes.includes('CITY_REGISTRY_COMMISSIONER'));
}

export function useScope(auth: AdminAuth | null): VisibleScope {
  return useMemo<VisibleScope>(() => {
    if (!auth) return noAuthScope();
    if (isTier1Registry(auth.institutionCode)) {
      return auth.occupyRoles?.length ? nationalScope() : noAuthScope();
    }
    if (isSubordinateRegistry(auth.institutionCode)) {
      return auth.occupyRoles?.length ? cityScope(auth) : noAuthScope();
    }
    switch (auth.adminLevel) {
      case 'NATIONAL':
        return nationalScope();
      case 'PROVINCE':
        return provinceScope(auth);
      case 'CITY':
        return cityScope(auth);
      case 'TOWN':
        return townScope(auth);
      default:
        // 私权法人/非法人(无 admin_level):暂沿用本市范围(与后端决策一致)。 / Private legal person/unincorporated person (no admin_level): temporarily follow the scope of the city (consistent with the back-end decision-making).
        return cityScope(auth);
    }
  }, [
    auth?.institutionCode,
    auth?.occupyRoles,
    auth?.adminLevel,
    auth?.scopeProvinceNames,
    auth?.scopeProvinceName,
    auth?.scopeCityName,
    auth?.scopeTownName,
  ]);
}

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
  return request<CidMetaResult>('/api/onstate/registry/cid/meta', {
    method: 'GET',
    headers: adminHeaders(auth),
  });
}

const cityQueries = new Map<string, {
  controller: AbortController;
  result: Promise<CidCityItem[]>;
  readers: number;
}>();

export async function listCidCities(auth: AdminAuth, provinceName: string, signal?: AbortSignal): Promise<CidCityItem[]> {
  signal?.throwIfAborted();
  const key = JSON.stringify([auth.accessToken, provinceName]);
  let query = cityQueries.get(key);
  if (!query) {
    const params = new URLSearchParams({ provinceName });
    const controller = new AbortController();
    const result = request<CidCityItem[]>(`/api/onstate/registry/cid/china/cities?${params.toString()}`, {
      headers: adminHeaders(auth), signal: controller.signal, reportTimeout: true,
    }).finally(() => {
      if (cityQueries.get(key)?.controller === controller) cityQueries.delete(key);
    });
    query = { controller, result, readers: 0 };
    cityQueries.set(key, query);
  }
  const pending = query;
  pending.readers++;
  return new Promise((resolve, reject) => {
    let active = true;
    const finish = (settle: () => void) => {
      if (!active) return;
      active = false;
      signal?.removeEventListener('abort', cancel);
      if (--pending.readers === 0 && cityQueries.get(key) === pending) {
        cityQueries.delete(key);
        pending.controller.abort();
      }
      settle();
    };
    const cancel = () => finish(() => reject(signal?.reason));
    signal?.addEventListener('abort', cancel, { once: true });
    pending.result.then(rows => finish(() => resolve(rows)), error => finish(() => reject(error)));
  });
}

export async function listCidTowns(
  auth: AdminAuth,
  provinceName: string,
  cityCode: string,
): Promise<CidTownItem[]> {
  const params = new URLSearchParams({ provinceName, cityCode });
  return request<CidTownItem[]>(`/api/onstate/registry/cid/china/towns?${params.toString()}`, {
    method: 'GET',
    headers: adminHeaders(auth),
  });
}

// 缓存省市元数据、确定性机构目录和详情快照。 / Cache provincial and city metadata, determinative institutional catalogs and detailed snapshots.


const CID_META_CACHE_ID = 'cid-meta';
const CID_CITY_CACHE_ID = 'cid-cities';
// 缓存 ID 与载荷形状同时校验；不匹配时直接清理并回源。 / The cache ID is checked with the load shape at the same time; if it does not match, it will be cleaned up directly and returned to the source.
const GOV_MANIFEST_VERSION_KEY = 'cid:gov-manifest-version';

interface CachedPayload<T> {
  cacheId: string;
  data: T;
}

export function readRegistryCache<T>(key: string, cacheId: string): T | null {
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

export function writeRegistryCache<T>(key: string, cacheId: string, data: T) {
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
  const cached = readRegistryCache<CidMetaResult>(key, cacheId);
  if (cached) return cached;
  const next = await getCidMeta(auth);
  writeRegistryCache(key, cacheId, next);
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
  const cached = readRegistryCache<CidCityItem[]>(key, cacheId);
  if (citiesCacheUsable(cached)) return cached;
  if (cached) localStorage.removeItem(key);
  const rows = await listCidCities(auth, provinceName);
  writeRegistryCache(key, cacheId, rows);
  return rows;
}

export function readCachedCidCities(provinceName: string): CidCityItem[] | null {
  const cached = readRegistryCache<CidCityItem[]>(cidCitiesCacheKey(provinceName), CID_CITY_CACHE_ID);
  return citiesCacheUsable(cached) ? cached : null;
}

// 展示所选省的城市卡片，缓存城市清单并排除统一占位项。 / Display the city card of the selected province, cache the city list and exclude the unified place-occupier items.


interface Props {
  auth: AdminAuth;
  provinceName: string;
  onPick: (cityName: string) => void;
}

const CARD_STYLE: React.CSSProperties = {
  padding: 14,
  borderRadius: 10,
  border: '1px solid rgba(15,23,42,0.22)',
  background: 'rgba(226,232,240,0.55)',
  boxShadow: '0 2px 8px rgba(0,0,0,0.08)',
  cursor: 'pointer',
  transition: 'all 0.2s ease',
  textAlign: 'center' as const,
};

export const CityGrid: React.FC<Props> = ({ auth, provinceName, onPick }) => {
  const cachedCities = readCachedCidCities(provinceName);
  const [cities, setCities] = useState<CidCityItem[]>(
    () => cachedCities?.filter((c) => c.cityCode !== '000') ?? [],
  );
  const [loading, setLoading] = useState(!cachedCities);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    let cancelled = false;
    const cachedRows = readCachedCidCities(provinceName);
    if (cachedRows) {
      setCities(cachedRows.filter((c) => c.cityCode !== '000'));
      setLoading(false);
    } else {
      setCities([]);
      setLoading(true);
    }
    setError(null);
    loadCachedCidCities(auth, provinceName)
      .then((rows) => {
        if (cancelled) return;
        setCities(rows.filter((c) => c.cityCode !== '000'));
      })
      .catch((err) => {
        if (cancelled) return;
        setError(err instanceof Error ? err.message : '加载城市列表失败');
      })
      .finally(() => {
        if (!cancelled) setLoading(false);
      });
    return () => {
      cancelled = true;
    };
  }, [auth.accessToken, provinceName]);

  return (
    <div>
      {loading && <div style={{ color: 'rgba(15,23,42,0.6)' }}>加载中...</div>}
      {error && <div style={{ color: '#b00020' }}>{error}</div>}
      {!loading && !error && cities.length === 0 && (
        <div style={{ color: 'rgba(15,23,42,0.6)' }}>该省暂无城市数据</div>
      )}
      <div
        style={{
          display: 'grid',
          gridTemplateColumns: 'repeat(auto-fill, minmax(140px, 1fr))',
          gap: 10,
        }}
      >
        {cities.map((c) => (
          <div
            key={c.cityCode}
            onClick={() => onPick(c.cityName)}
            style={CARD_STYLE}
            onMouseEnter={(e) => {
              (e.currentTarget as HTMLDivElement).style.background = 'rgba(13,148,136,0.22)';
              (e.currentTarget as HTMLDivElement).style.borderColor = 'rgba(13,148,136,0.55)';
            }}
            onMouseLeave={(e) => {
              (e.currentTarget as HTMLDivElement).style.background = 'rgba(226,232,240,0.55)';
              (e.currentTarget as HTMLDivElement).style.borderColor = 'rgba(15,23,42,0.22)';
            }}
          >
            {/* 市名为空(字典/缓存未同步)时回退 city_code,绝不渲染空白细卡 / When the city name is empty (dictionary/cache is not synchronized), go back to city_code, and never render blank fine cards. */}
            <div style={{ fontSize: 15, fontWeight: 600, color: '#0f172a' }}>
              {c.cityName || c.cityCode}
            </div>
          </div>
        ))}
      </div>
    </div>
  );
};

// 展示43省的选择卡片网格。 / Display the selection card grid of 43 provinces.


interface ProvinceGridProps {
  provinces: CidProvinceItem[];
  onPick: (provinceName: string) => void;
}

const ProvinceGridCARD_STYLE: React.CSSProperties = {
  padding: 18,
  borderRadius: 12,
  border: '1px solid rgba(15,23,42,0.22)',
  background: 'rgba(226,232,240,0.55)',
  boxShadow: '0 2px 8px rgba(0,0,0,0.08)',
  cursor: 'pointer',
  transition: 'all 0.2s ease',
  textAlign: 'center' as const,
};

export const ProvinceGrid: React.FC<ProvinceGridProps> = ({ provinces, onPick }) => {
  return (
    <div
      style={{
        display: 'grid',
        gridTemplateColumns: 'repeat(auto-fill, minmax(160px, 1fr))',
        gap: 12,
      }}
    >
      {provinces.map((p) => (
        <div
          key={p.provinceCode}
          onClick={() => onPick(p.provinceName)}
          style={ProvinceGridCARD_STYLE}
          onMouseEnter={(e) => {
            (e.currentTarget as HTMLDivElement).style.background = 'rgba(13,148,136,0.22)';
            (e.currentTarget as HTMLDivElement).style.borderColor = 'rgba(13,148,136,0.55)';
          }}
          onMouseLeave={(e) => {
            (e.currentTarget as HTMLDivElement).style.background = 'rgba(226,232,240,0.55)';
            (e.currentTarget as HTMLDivElement).style.borderColor = 'rgba(15,23,42,0.22)';
          }}
        >
          <div style={{ fontSize: 16, fontWeight: 600, color: '#0f172a' }}>{p.provinceName}</div>
        </div>
      ))}
    </div>
  );
};
