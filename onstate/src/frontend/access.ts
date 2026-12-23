import { useMemo } from 'react';
import type { AdminAuth } from '../../../node/frontend/on/auth';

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

export function useScope(auth: AdminAuth | null): VisibleScope {
  return useMemo<VisibleScope>(() => {
    if (!auth) return noAuthScope();
    if (isTier1Registry(auth.institutionCode)) {
      return auth.roleCodes.includes('FEDERAL_REGISTRY_COMMISSIONER') ? nationalScope() : noAuthScope();
    }
    if (isSubordinateRegistry(auth.institutionCode)) {
      return auth.roleCodes.includes('CITY_REGISTRY_COMMISSIONER') ? cityScope(auth) : noAuthScope();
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
    auth?.roleCodes,
    auth?.adminLevel,
    auth?.scopeProvinceNames,
    auth?.scopeProvinceName,
    auth?.scopeCityName,
    auth?.scopeTownName,
  ]);
}
