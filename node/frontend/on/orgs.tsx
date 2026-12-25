import { useEffect, useState, useCallback, useRef, useLayoutEffect } from 'react';
import { LocalRolesPanel } from './localRoles';
import { request, adminHeaders, adminRequest, adminBlobRequest } from './http';
import type { AdminAuth } from './auth';
import { passkeySubmitHeaders, usePasskeyRegistration } from './auth';
import { Button, Image, Modal, Card, Descriptions, Spin, Tag, Alert, Select, Space, Typography, Checkbox, Form, Input, InputNumber, Steps, Table } from 'antd';
import { IdentityCidText, tryEncodeCc58, IdentityCidInput } from './codes';
import { notice, CID_MODAL_Z_INDEX, DirectoryCard } from './controls';
import { submitChainSign, useChainSign } from './exchange';
import type { CSSProperties } from 'react';

// 定义共用机构数据和登记载荷构造，规范空白可选字段。 / Define the data and register load structure of the common institution, and standardize the blank optional fields.

export type InstitutionCategory = 'GOV_INSTITUTION' | 'PRIVATE_INSTITUTION';

export const InstitutionCategoryLabel: Record<InstitutionCategory, string> = {
  GOV_INSTITUTION: '公权机构',
  PRIVATE_INSTITUTION: '私权机构',
};

export type MultisigChainStatus =
  | 'NOT_ON_CHAIN'
  | 'PENDING_ON_CHAIN'
  | 'ACTIVE_ON_CHAIN'
  | 'REVOKED_ON_CHAIN';

export type PrivateType =
  | 'SOLE'
  | 'PARTNERSHIP'
  | 'COMPANY'
  | 'CORPORATION'
  | 'WELFARE'
  | 'ASSOCIATION';

export type PartnershipKind = 'GENERAL' | 'LIMITED';

export type EducationType =
  | 'NATIONAL_CITIZEN_EDU_COMMITTEE'
  | 'CITY_CITIZEN_EDU_COMMITTEE'
  | 'EARLY_SCHOOL'
  | 'PRIMARY_SCHOOL'
  | 'SECONDARY_SCHOOL'
  | 'UNIVERSITY';

export interface Institution {
  cidNumber: string;
  /** 详情页展示全称;列表不得与简称同时展示。 / The full name is displayed on the details page; the list shall not be displayed at the same time as the abbreviation. */
  fullName?: string | null;
  /** 详情页展示简称;机构简称只来自 short_name。 / The details page shows the abbreviation; the abbreviation of the institution only comes from short_name. */
  shortName?: string | null;
  fullNameZh?: string | null;
  shortNameZh?: string | null;
  fullNameEn?: string | null;
  shortNameEn?: string | null;
  /** 主体业务状态,只允许 ACTIVE / REVOKED。 / The main business status is only ALLOWED ACTIVE / REVOKED. */
  status: 'ACTIVE' | 'REVOKED';
  category: InstitutionCategory;
  subjectProperty: string;
  p1: string;
  provinceName: string;
  cityName: string;
  townName?: string;
  provinceCode: string;
  /** 省内唯一的 3 位数字市编号，保留前导零；与原省代码一起确定地域。 / The only 3-digit city number in the province, keeping the leading zero; determine the region together with the original provincial code. */
  cityCode?: string;
  townCode?: string;
  institutionCode: string;
  /** 教育机构业务分类,只用于教育 tab 分类,不参与身份 ID 生成。 / The business classification of educational institutions is only used for educational tab classification, and does not participate in the generation of identity ID. */
  educationType?: EducationType | null;
  /** 私权机构类型。仅私权目标类型机构有值。 / Types of private rights institutions. Only the private rights target type institutions are valuable. */
  privateType?: PrivateType | null;
  /** 合伙企业形态。仅 private_type=PARTNERSHIP 时有值。 / The form of partnership. Only private_type=PARTNERSHIP has a value. */
  partnershipKind?: PartnershipKind | null;
  /** 是否具有法人资格。仅私权目标类型机构有值。 / Whether you have legal personality. Only the private rights target type institutions are valuable. */
  hasLegalPersonality?: boolean | null;
  /** 从属关系引用:需挂靠的 F 指向所属法人。 / Subordinate relationship reference: The F that needs to be relied on points to the legal person to which it belongs. */
  parentCidNumber?: string | null;
  /** 法定代表人公开身份。初始化目录机构可为空；姓名只使用姓、名。 / The legal representative discloses his identity. The initialization directory mechanism can be empty; only the surname and first name are used. */
  legalRepresentative?: {
    family_name: string;
    given_name: string;
    cid_number: string;
    account_id: string | null;
  } | null;
  photoPath?: string | null;
  photoName?: string | null;
  photoMime?: string | null;
  photoSize?: number | null;
  /** 机构链投影状态。 / The projection state of the mechanism chain. */
  chainStatus?: string | null;
  /** 机构上链交易哈希。 / Institutional on-chain trading hash. */
  chainTxHash?: string | null;
  /** 机构上链区块号。 / The on-chain block number of the institution. */
  chainBlockNumber?: number | null;
  /** 签发机构身份ID(溯源)。 / Issuing agency identity ID (traceability). */
  issuerCidNumber?: string | null;
  /** 机构来源类型(溯源)。 / Institution source type (traceability). */
  institutionSourceType?: string | null;
  /** 关联注册提案ID(溯源)。 / Associated registration proposal ID (traceability). */
  registerProposalId?: string | null;
  creatorAccountId?: string | null;
  /** 最近更新人的账户 ID。 / Recently updated person's account ID. */
  updaterAccountId?: string | null;
  createdAt: string;
}

export interface InstitutionAccount {
  cidNumber: string;
  accountName: string;
  accountId: string | null;
  /** 链上已最终确认的 free 余额（分）；未读取到时不以零代替。 / The free balance (points) that has been finally confirmed on the chain; it is not replaced by zero when it is not read. */
  balanceFen?: string | null;
  accountKind: 'main' | 'pay' | 'stake' | 'safety_fund' | 'he' | 'clearing' | 'federal_citizen_security_fund' | 'named';
  canClose: boolean;
  canDelete: boolean;
  chainStatus: MultisigChainStatus;
  chainSyncedAt?: string | null;
  chainTxHash: string | null;
  chainBlockNumber: number | null;
  // 账户读侧已切链上真源:链上无创建人/创建时间字段,一律为空。 / The account reading side has cut the true source on the chain: there is no creator/creation time field on the chain, and it is all empty.
  creatorAccountId?: string | null;
  createdAt: string | null;
}

export interface InstitutionListRow {
  cidNumber: string;
  fullName?: string | null;
  shortName?: string | null;
  fullNameZh?: string | null;
  shortNameZh?: string | null;
  fullNameEn?: string | null;
  shortNameEn?: string | null;
  status: 'ACTIVE' | 'REVOKED';
  category: InstitutionCategory;
  subjectProperty: string;
  p1: string;
  provinceName: string;
  cityName: string;
  townName?: string;
  institutionCode: string;
  educationType?: EducationType | null;
  privateType?: PrivateType | null;
  partnershipKind?: PartnershipKind | null;
  hasLegalPersonality?: boolean | null;
  parentCidNumber?: string | null;
  registrarCidNumber?: string | null;
  registrarName?: string | null;
  hasLocalRecord?: boolean;
  canManageRegistration?: boolean;
  accountCount?: number;
  createdAt?: string;
  /** 创建该机构的登录管理员姓；未命中时为空。 / Create the login administrator's surname of the institution; empty when not hit. */
  creatorFamilyName?: string | null;
  /** 创建该机构的登录管理员名；未命中时为空。 / Create the login administrator name of the institution; empty when it is not hit. */
  creatorGivenName?: string | null;
  /** 创建者角色:FEDERAL_REGISTRY / CITY_REGISTRY;未命中 null / Creator role: FEDERAL_REGISTRY / CITY_REGISTRY; failed null */
  creatorInstitutionCode?: string | null;
}

export interface PageResult<T> {
  items: T[];
  page_size: number;
  next_cursor?: string | null;
  has_more: boolean;
  chain_unavailable?: boolean;
  /** 确定性目录版本。普通分页接口没有该字段。 / Determinity directory version. The ordinary paging interface does not have this field. */
  manifest_version?: string | null;
  /** 确定性目录状态。普通分页接口没有该字段。 / Determinity directory status. The ordinary paging interface does not have this field. */
  catalog_status?: string | null;
}

export interface InstitutionDetail {
  institution: Institution;
  canUpdateNames?: boolean;
  accounts: InstitutionAccount[];
  /** 创建该机构的登录管理员姓、名；页面只在展示时合并。 / Create the surname and first name of the login administrator of the institution; the page is only merged when displayed. */
  creatorFamilyName?: string | null;
  creatorGivenName?: string | null;
  /** 创建者角色:FEDERAL_REGISTRY / CITY_REGISTRY / Creator role: FEDERAL_REGISTRY / CITY_REGISTRY */
  creatorInstitutionCode?: string | null;
}

/** 机构资料库文档 / Institutional database documents */
export interface InstitutionDocument {
  id: number;
  cidNumber: string;
  fileName: string;
  docType: string;
  fileSize: number;
  uploaderAccountId: string;
  uploadedAt: string;
}

export interface LegalRepresentativePhoto {
  // 与 CitizenApp 共用的照片响应保持既有 snake_case 合同。 / The photo response shared with CitizenApp maintains the existing snake_case contract.
  file_path: string;
  file_name: string;
  mime_type: string;
  file_size: number;
}

// ─── 请求 DTO ───────────────────────────────────────────────── / ─── Request DTO ────────────────────────────────────────

export interface CreateInstitutionInput {
  representativeFamilyName?: string;
  representativeGivenName?: string;
  representativePersonCid?: string;
  subjectProperty: string;
  p1?: string;
  provinceName?: string;
  cityName: string;
  /** 镇级公权机构创建时必填;非镇级不传。 / It is required to fill in when creating a town-level public authority; non-town-level will not be passed on. */
  townName?: string;
  institution: string;
  /** 教育机构业务分类。仅 G/S 学校创建时提交;F+JY 分校不使用。 / Business classification of educational institutions. Only submit when G/S school is created; F+JY branch school does not use it. */
  educationType?: EducationType;
  /**
   * 机构全称。 / The full name of the institution.
   * - 私权机构创建时必填,由对应私权类型 tab 锁定身份编码 / - Required when creating a private rights institution, it is pinned by the corresponding private rights type tab pinned identity code
   * - 法人教育机构(G/S+JY)和手动公权机构(G):**必传**,同步做查重 / - Legal educational institutions (G/S+JY) and manual public power institutions (G): **must be transmitted**, check the weight synchronously
   * - 自动公权机构:不走手动创建接口 / - Automatic public authority: do not go through manual creation interface
  */
  fullName?: string;
  /** 机构简称,展示简称和链上简称都只使用 short_name。 / Only short_name is used for institutional abbreviations, display abbreviations and on-chain abbreviations. */
  shortName?: string;
  fullNameZh?: string | null;
  shortNameZh?: string | null;
  fullNameEn?: string | null;
  shortNameEn?: string | null;
  /**
   * 所属法人 cid_number。仅需挂靠的非法人创建必传;个体经营/无限合伙是独立非法人, / Affiliated legal person cid_number. The creation of an unincorporated person that only needs to be relied on must be passed on; self-employed/unlimited partnership is an independent unincorporated person,
   * 不接受所属法人。规则单一源:后端 node/on/src/orgs.rs。 / The affiliated legal person is not accepted. Rule single source: back-end node/on/src/orgs.rs.
   */
  parentCidNumber?: string;
  privateType?: PrivateType;
  partnershipKind?: PartnershipKind;
  initialSystemAdministrators?: string[];
  initialAccountAdministrators?: string[];
  initialRoles?: InstitutionGovernanceRoleMutationInput[];
}

export interface InstitutionCreatePayload {
  representativeFamilyName?: string;
  representativeGivenName?: string;
  representativePersonCid?: string;
  subjectProperty: string;
  p1: string | null;
  provinceName: string | null;
  cityName: string;
  townName: string | null;
  institution: string;
  educationType: EducationType | null;
  fullName: string | null;
  shortName: string | null;
  fullNameZh?: string | null;
  shortNameZh?: string | null;
  fullNameEn?: string | null;
  shortNameEn?: string | null;
  parentCidNumber: string | null;
  privateType: PrivateType | null;
  partnershipKind: PartnershipKind | null;
  initialSystemAdministrators?: string[];
  initialAccountAdministrators?: string[];
  initialRoles?: InstitutionGovernanceRoleMutationInput[];
}

function nullableTrim(value?: string | null): string | null {
  const trimmed = (value ?? '').trim();
  return trimmed ? trimmed : null;
}

/**
 * 创建机构第 1 步 payload 的唯一前端构造点。 / The sole frontend builder for the payload in step 1 of institution creation.
 *
 * 扫码授权和正式提交必须共用这一份 JSON；可空字段统一显式写入 null， / Scanning authorization and formal submission must share this JSON; empty fields can be explicitly written to null,
 * 避免 prepare 阶段与 create 阶段因为 undefined 被 JSON.stringify 省略而哈希不一致。 / Avoid the hash inconsistency between the prepare stage and the create stage because undefined is omitted by JSON.stringify.
 */
export function buildInstitutionCreatePayload(input: CreateInstitutionInput): InstitutionCreatePayload {
  return {
    representativeFamilyName: input.representativeFamilyName?.trim(),
    representativeGivenName: input.representativeGivenName?.trim(),
    representativePersonCid: input.representativePersonCid?.trim(),
    subjectProperty: input.subjectProperty.trim(),
    p1: nullableTrim(input.p1),
    provinceName: nullableTrim(input.provinceName),
    cityName: input.cityName.trim(),
    townName: nullableTrim(input.townName),
    institution: input.institution.trim(),
    educationType: nullableTrim(input.educationType) as EducationType | null,
    fullName: nullableTrim(input.fullName),
    shortName: nullableTrim(input.shortName),
    fullNameZh: nullableTrim(input.fullNameZh),
    shortNameZh: nullableTrim(input.shortNameZh),
    fullNameEn: nullableTrim(input.fullNameEn),
    shortNameEn: nullableTrim(input.shortNameEn),

    parentCidNumber: nullableTrim(input.parentCidNumber),
    privateType: nullableTrim(input.privateType) as PrivateType | null,
    partnershipKind: nullableTrim(input.partnershipKind) as PartnershipKind | null,
    initialSystemAdministrators: input.initialSystemAdministrators,
    initialAccountAdministrators: input.initialAccountAdministrators,
    initialRoles: input.initialRoles,
  };
}

export interface CreateInstitutionOutput {
  /** 链签会话 ID，提交钱包签名响应时原样回传。 / The chain signature session ID is sent back as it is when submitting the wallet signature response. */
  requestId: string;
  cidNumber: string;
  /** 创建成功后的机构全称。 / The full name of the institution after successful creation. */
  fullName: string | null;
  category: InstitutionCategory;
  /** 机构上链创建专用 QR_V1/k=1。 / QR_V1/k=1 dedicated to institutional on-chain creation. */
  institutionCreateSignRequest: string;
}

/** 机构详情页可编辑字段。私权类型创建后不可改。 / The fields on the institutional details page can be edited. The type of private rights cannot be changed after it is created. */
export interface UpdateInstitutionInput {
  parentCidNumber?: string;
  clearParent?: boolean;
}

/** 法人机构搜索结果项(非法人新增弹窗 + F 详情页"所属法人"选择器用) / Legal person search results item (unincorporated new pop-up window + F for "legal person" selector on the detail page) */
export interface ParentInstitutionRow {
  cidNumber: string;
  fullName: string;
  subjectProperty: string;
  /** 私权机构类型。仅用于展示父级机构事实。 / Types of private rights institutions. It is only used to show the facts of the parent institution. */
  privateType?: PrivateType | null;
  partnershipKind?: PartnershipKind | null;
  category: InstitutionCategory;
  /** 盈利属性。F 创建时按"盈利属性附属于所属法人"推导:公法人父恒 0,私法人父继承该值 / Profitable attributes. F At the time of creation, it is derived according to the "profit attribute attached to the affiliated legal person": the public legal person's father is always 0, and the private legal person's father inherits this value. */
  p1: string;
  provinceName: string;
  cityName: string;
}

/** 所属法人搜索参数。预过滤规则与后端 node/on/src/orgs.rs 同源(三处同源缺一有绕过口)。 / The search parameters of the legal person to which it belongs. The pre-filtering rules are the same source as the back-end node/on/src/orgs.rs (one of the three sources is missing and has a bypass). */
export interface SearchParentsOptions {
  /** 非法人的机构代码:JY=教育分校,GT/GP=私权独立非法人,其它 F 由后端判定是否需挂靠 / Incorporated person's institutional code: JY = education branch, GT/GP = private independent unincorporated person, other F is determined by the back-end whether it needs to be relied on */
  fInstitution: string;
  /** 非法人落位省/市,用于地域预过滤(市级同市/省级同省/国家级不限) / Unincorporated people are located in provinces/cities, which are used for geographical pre-filtration (city-level and city/provincial-level and province/national-level unlimited) */
  provinceName: string;
  cityName: string;
  /** 限定父级属性:S=私权入口 / G=公权入口;不传=两者(详情页改挂) / Limited parent attributes: S = private rights entrance / G = public rights entrance; non-passing = both (details page change) */
  parentProperty?: 'S' | 'G';
}

export interface CreateAccountOutput {
  cidNumber: string;
  accountName: string;
  chainStatus: MultisigChainStatus;
  chainSyncedAt: string | null;
  chainTxHash: string | null;
  chainBlockNumber: number | null;
  accountId: string | null;
}

export interface ListInstitutionsQuery {
  category?: InstitutionCategory;
  provinceName?: string;
  cityName?: string;
  /** 精确搜索关键字:匹配 cid_number / full_name / short_name;空=返回空页 / Accurate search keywords: match cid_number / full_name / short_name; empty = return to empty page */
  q?: string;
  privateType?: PrivateType;
  cursor?: string | null;
  pageSize?: number;
}

// 封装公民端机构链信息的公开查询。 / Encapsulate the public inquiry of the institutional chain information of citizens.

type ApiEnvelope<T> = {
  code: number;
  message: string;
  data: T;
};

export interface InstitutionInfoDetail {
  cidNumber: string;
  fullName?: string | null;
  shortName?: string | null;
  category: string;
  subjectProperty: string;
  p1: string;
  provinceName: string;
  cityName: string;
  provinceCode: string;
  cityCode: string;
  institutionCode: string;
  privateType?: string | null;
  partnershipKind?: string | null;
  hasLegalPersonality?: boolean | null;
  parentCidNumber?: string | null;
  legalRepresentative?: {
    familyName: string;
    givenName: string;
    cidNumber: string;
    accountId: string;
  } | null;
}

async function publicAppRequest<T>(path: string): Promise<T> {
  let resp: Response;
  try {
    resp = await fetch(path);
  } catch (error) {
    const msg = error instanceof Error ? error.message : String(error);
    throw new Error(`无法连接服务器：${msg}`);
  }

  const text = await resp.text();
  let body: ApiEnvelope<T> | null = null;
  try {
    body = text ? (JSON.parse(text) as ApiEnvelope<T>) : null;
  } catch {
    const snippet = text.slice(0, 120);
    throw new Error(`服务响应格式错误(${resp.status})：${snippet || 'empty body'}`);
  }
  if (!resp.ok || !body || body.code !== 0) {
    throw new Error(body?.message ?? `request failed (${resp.status})`);
  }
  return body.data;
}

export async function getInstitutionInfo(cidNumber: string): Promise<InstitutionInfoDetail> {
  const encoded = encodeURIComponent(cidNumber);
  return publicAppRequest<InstitutionInfoDetail>(`/api/app/institutions/${encoded}`);
}

// 读取后端机构码中文标签并合并并发请求和模块缓存。 / Read the Chinese label of the back-end institution code and merge the concurrent request and module cache.


export type InstitutionCodeLabelMap = Record<string, string>;

type CidLabelsResponse = {
  institutionLabels: { institutionCode: string; institutionCodeLabel: string }[];
};

let cache: InstitutionCodeLabelMap | null = null;
let inflight: Promise<InstitutionCodeLabelMap> | null = null;

function loadInstitutionCodeLabels(): Promise<InstitutionCodeLabelMap> {
  if (cache) return Promise.resolve(cache);
  if (!inflight) {
    inflight = request<CidLabelsResponse>('/api/public/cid/labels', { method: 'GET' })
      .then((data) => {
        const map: InstitutionCodeLabelMap = {};
        for (const item of data.institutionLabels) {
          map[item.institutionCode] = item.institutionCodeLabel;
        }
        cache = map;
        return map;
      })
      .catch((err) => {
        inflight = null; // 失败不缓存,允许下次重试 / Failure will not be cached, and retry is allowed next time.
        throw err;
      });
  }
  return inflight;
}

/**
 * 返回机构码→中文标签映射。数据到达前为空对象,消费方按 `map[code] || code` 兜底显示裸码; / Return the institution-code-to-Chinese-label mapping. Until data arrives, return an empty object; consumers use map[code] || code to display the raw code as a fallback;
 * 拉取完成后模块级缓存,后续组件挂载即同步命中。拉取失败时保持空映射(全兜底裸码),不阻断页面。 / Cache the fetched mapping at module scope so later component mounts hit it synchronously. On fetch failure, retain an empty mapping, fall back to raw codes everywhere, and do not block the page.
 */
export function useInstitutionCodeLabels(): InstitutionCodeLabelMap {
  const [labels, setLabels] = useState<InstitutionCodeLabelMap>(cache ?? {});
  useEffect(() => {
    if (cache) {
      setLabels(cache);
      return;
    }
    let alive = true;
    loadInstitutionCodeLabels()
      .then((map) => {
        if (alive) setLabels(map);
      })
      .catch(() => {
        /* 兜底裸码,已在渲染处处理 / Fall back to the raw code; the rendering code already handles this. */
      });
    return () => {
      alive = false;
    };
  }, []);
  return labels;
}

// 按登记类型确定表单默认值、锁定字段及机构选项。 / Determine the default value of the form, pinned field and institutional options according to the registration type.


export type ChoiceItem = { value: string; label: string };

/** 手动新增表单的入口类型(查询/存储 category 见 node/frontend/on/orgs.tsx 的 InstitutionCategory)。 / Manually add the entry type of the form (see InstitutionCategory of node/frontend/on/orgs.tsx for query/store category). */
export type CreateFormCategory =
  | 'PRIVATE_INSTITUTION'
  | 'GOV_INSTITUTION'
  | 'EDUCATION_FORM';

export interface InstitutionFieldLocks {
  /** subject_property 的候选列表;长度=1 时锁死第一项 / Candidate list of subject_property; lock the first item when length = 1 */
  subjectPropertyChoices: ChoiceItem[];
  /** institution 代码的初始候选列表(随主体属性变化见 institutionChoicesFor) / The initial list of candidates for the institution code (see institutionChoicesFor according to the change of the main attribute) */
  institutionChoices: ChoiceItem[];
  /** 弹窗标题 / Pop-up window title */
  modalTitle: string;
}

// ── SubjectProperty 中文映射 ── / ── SubjectProperty Chinese Mapping ──
export const SUBJECT_PROPERTY_LABEL: Record<string, string> = {
  G: '公法人',
  S: '私法人',
  F: '非法人',
  M: '公民',
  Z: '自然人',
  N: '智能人',
};

// 机构代码中文映射已删除:改由后端 /api/public/cid/labels 单源下发(genesis/cid/code.rs)。 / The Chinese mapping of the institution code has been deleted: it is sent by the back-end /api/public/cid/labels single source (genesis/cid/code.rs).
// 消费方改用 `useInstitutionCodeLabels()`(见 node/frontend/on/orgs.tsx)。 / The consumer side uses `useInstitutionCodeLabels()` (see node/frontend/on/orgs.tsx).

export const EDUCATION_TYPE_LABEL: Record<EducationType, string> = {
  NATIONAL_CITIZEN_EDU_COMMITTEE: '国家公民教育委员会',
  CITY_CITIZEN_EDU_COMMITTEE: '市公民教育委员会',
  EARLY_SCHOOL: '初学',
  PRIMARY_SCHOOL: '小学',
  SECONDARY_SCHOOL: '中学',
  UNIVERSITY: '大学',
};

export const SCHOOL_EDUCATION_TYPE_OPTIONS: ChoiceItem[] = [
  { value: 'EARLY_SCHOOL', label: EDUCATION_TYPE_LABEL.EARLY_SCHOOL },
  { value: 'PRIMARY_SCHOOL', label: EDUCATION_TYPE_LABEL.PRIMARY_SCHOOL },
  { value: 'SECONDARY_SCHOOL', label: EDUCATION_TYPE_LABEL.SECONDARY_SCHOOL },
  { value: 'UNIVERSITY', label: EDUCATION_TYPE_LABEL.UNIVERSITY },
];

export const SCHOOL_EDUCATION_TYPES: EducationType[] = [
  'EARLY_SCHOOL',
  'PRIMARY_SCHOOL',
  'SECONDARY_SCHOOL',
  'UNIVERSITY',
];

// ── 运行期公权机构可选代码。 / ── The optional code of the public authority in the operating period.
// 创世只写国家/省/市当前骨架;镇级公权机构以后由注册局选择 town_code 注册上链。 / Genesis only writes the current skeleton of the country/provincial/city; the town-level public authority will choose town_code to register on the chain in the future.
// CEDU 归教育 tab,储备体系/固定治理码不在本表单创建。 / CEDU belongs to the education tab, and the reserve system/fixed governance code is not created in this form.
const GOV_MANUAL_INSTITUTIONS: ChoiceItem[] = [
  { value: 'CGOV', label: '政府' },
  { value: 'CLEG', label: '立法院' },
  { value: 'CJUD', label: '司法院' },
  { value: 'CSUP', label: '监察院' },
  { value: 'TGOV', label: '镇政府' },
  { value: 'TCWF', label: '镇民生科' },
  { value: 'THUD', label: '镇住建科' },
  { value: 'TAGR', label: '镇农业科' },
  { value: 'TFIN', label: '镇财税科' },
  { value: 'TDEF', label: '镇国防科' },
  { value: 'THSC', label: '镇国安科' },
  { value: 'TCOM', label: '镇商贸科' },
  { value: 'TENR', label: '镇能源科' },
  { value: 'TTRN', label: '镇交通科' },
  { value: 'TPOL', label: '镇公安科' },
  { value: 'TSLF', label: '镇自治会' },
  { value: 'TSUP', label: '镇监察院' },
  { value: 'TJUD', label: '镇司法院' },
];

// ── 公权下属非法人锁死非法人组织(UNIN) ── / ── Unincorporated people under public power lock up unincorporated organizations (UNIN) ──
const GOV_UNINORG_INSTITUTION_ONLY: ChoiceItem[] = [
  { value: 'UNIN', label: '非法人组织' },
];

// ── 教育机构码计算:institution_code 不是静态下拉,按 subject_property×education_type 派生 ── / ── Educational institution code calculation: institution_code is not a static drop-down, derived according to subject_property×education_type ──
//   G + UNIVERSITY → GUN(公立大学)        S + UNIVERSITY → SUN(私立大学) / G + UNIVERSITY → GUN (public university) S + UNIVERSITY → SUN (private university)
//   G + 中小初学   → GSCH(公立学校)        S + 中小初学   → SFSC(私立学校) / G + Primary and Secondary School → GSCH (Public School) S + Primary and Secondary School → SFSC (Private School)
//   F(分校)       → UNIN(非法人组织):后端模型里分校是挂学校本部(GUN/SUN/GSCH/SFSC)的 / F (branch) → UNIN (unincorporated organization): The branch in the back-end model is the branch of the school headquarters (GUN/SUN/GSCH/SFSC)
//                   非法人组织,只有 UNIN 触发 requires_parent;分校本身不带教育级别。 / Unincorporated organizations, only UNIN triggers requires_parent; the branch school itself does not have an education level.
export const EDUCATION_UNIVERSITY_TYPE: EducationType = 'UNIVERSITY';

/**
 * 教育入口提交前派生 institution_code（与 runtime/genesis/cid/code.rs 及 node/on/src/orgs.rs 同源）。 / Derive institution_code before submitting an education form, aligned with runtime/genesis/cid/code.rs and node/on/src/orgs.rs.
 * @param subjectProperty UI 导航属性 G(公立)/S(私立)/F(分校) / @Param subjectProperty UI Navigation Attribute G(Public)/S(Private)/F(Branch School)
 * @param educationType   本部教育级别(大学走 GUN/SUN,中小初学走 GSCH/SFSC);分校忽略 / @Param educationType Education level of this department (university goes GUN/SUN, primary and secondary school goes GSCH/SFSC); branch ignores
 */
export function computeEducationInstitutionCode(
  subjectProperty: string,
  educationType: EducationType | undefined,
): string {
  // 分校 = 非法人组织(UNIN)挂学校本部;UNIN 不带教育级别、由后端按父级判定地域。 / Branch school = unincorporated organization (UNIN) hangs the school headquarters; UNIN does not have an education level, and the back-end determines the region according to the parent level.
  if (subjectProperty === 'F') {
    return 'UNIN';
  }
  const isPrivate = subjectProperty === 'S';
  if (educationType === EDUCATION_UNIVERSITY_TYPE) {
    return isPrivate ? 'SUN' : 'GUN';
  }
  // 初学/小学/中学 / Elementary/Primary School/Middle School
  return isPrivate ? 'SFSC' : 'GSCH';
}

// ── P1 盈利属性选项(单一来源,锁死场景取单项) ── / ── P1 Profit Attribute Option (Single Source, Locked Scene Single Item) ──
const P1_PROFIT: ChoiceItem = { value: '1', label: '盈利' };
const P1_NON_PROFIT: ChoiceItem = { value: '0', label: '非盈利' };

export const PRIVATE_TYPE_LABEL: Record<PrivateType, string> = {
  SOLE: '个体经营',
  PARTNERSHIP: '合伙企业',
  COMPANY: '股权公司',
  CORPORATION: '股份公司',
  WELFARE: '公益组织',
  ASSOCIATION: '注册协会',
};

export const PARTNERSHIP_KIND_LABEL: Record<PartnershipKind, string> = {
  GENERAL: '无限合伙',
  LIMITED: '有限合伙',
};

export interface PrivateTypeRule {
  privateType: PrivateType;
  partnershipKind?: PartnershipKind;
  subjectProperty: 'S' | 'F';
  institution: string;
  p1: '0' | '1';
  hasLegalPersonality: boolean;
}

export const PRIVATE_TYPE_RULES: Record<PrivateType, PrivateTypeRule> = {
  SOLE: {
    privateType: 'SOLE',
    subjectProperty: 'F',
    institution: 'SFGT',
    p1: '1',
    hasLegalPersonality: false,
  },
  PARTNERSHIP: {
    privateType: 'PARTNERSHIP',
    partnershipKind: 'GENERAL',
    subjectProperty: 'F',
    institution: 'SFGP',
    p1: '1',
    hasLegalPersonality: false,
  },
  COMPANY: {
    privateType: 'COMPANY',
    subjectProperty: 'S',
    institution: 'SFGQ',
    p1: '1',
    hasLegalPersonality: true,
  },
  CORPORATION: {
    privateType: 'CORPORATION',
    subjectProperty: 'S',
    institution: 'SFGF',
    p1: '1',
    hasLegalPersonality: true,
  },
  WELFARE: {
    privateType: 'WELFARE',
    subjectProperty: 'S',
    institution: 'SFGY',
    p1: '0',
    hasLegalPersonality: true,
  },
  ASSOCIATION: {
    privateType: 'ASSOCIATION',
    subjectProperty: 'S',
    institution: 'SFAS',
    p1: '0',
    hasLegalPersonality: true,
  },
};

export function privateRuleFor(
  privateType: PrivateType,
  partnershipKind?: PartnershipKind,
): PrivateTypeRule {
  if (privateType === 'PARTNERSHIP') {
    if (partnershipKind === 'LIMITED') {
      return {
        privateType,
        partnershipKind,
        subjectProperty: 'S',
        institution: 'SFLP',
        p1: '1',
        hasLegalPersonality: true,
      };
    }
    return { ...PRIVATE_TYPE_RULES.PARTNERSHIP, partnershipKind: 'GENERAL' };
  }
  return PRIVATE_TYPE_RULES[privateType];
}

/** 基础 locks(不依赖 subject_property 动态值的部分) / Basic locks (part that does not depend on the dynamic value of subject_property) */
export function locksForCategory(category: CreateFormCategory): InstitutionFieldLocks {
  switch (category) {
    case 'GOV_INSTITUTION':
      // G=新公权机构(名称必填同市查重) / F=公权下属非法人(挂公法人) / G = new public authority institution (the name must be filled in and checked in the same city) / F = an unincorporated person under the public authority (hanging public legal person)
      return {
        subjectPropertyChoices: [
          { value: 'G', label: '公法人' },
          { value: 'F', label: '非法人' },
        ],
        institutionChoices: GOV_MANUAL_INSTITUTIONS,
        modalTitle: '新增公权机构',
      };
    case 'EDUCATION_FORM':
      // G=公立学校 / S=私立学校 / F=分校(挂本部);institution_code 由 / G=public school / S=private school / F=branch school (hanging headquarters); institution_code by
      // computeEducationInstitutionCode 按 subject_property×education_type 派生,非静态下拉。 / computeEducationInstitutionCode is derived from subject_property×education_type, non-static drop-down.
      return {
        subjectPropertyChoices: [
          { value: 'G', label: '公法人' },
          { value: 'S', label: '私法人' },
          { value: 'F', label: '非法人' },
        ],
        institutionChoices: institutionChoicesFor('EDUCATION_FORM', 'G'),
        modalTitle: '新增教育机构',
      };
    case 'PRIVATE_INSTITUTION':
      return {
        subjectPropertyChoices: [{ value: 'F', label: '非法人' }],
        institutionChoices: [{ value: 'SFGT', label: '个体经营' }],
        modalTitle: '新增机构',
      };
  }
}

/** 教育机构码中文标签(下拉占位/展示用)。 / Educational institution code Chinese label (for drop-down position/display). */
export const EDUCATION_INSTITUTION_CODE_LABEL: Record<string, string> = {
  GUN: '公立大学',
  SUN: '私立大学',
  JUN: '教会大学',
  GSCH: '公立学校',
  SFSC: '私立学校',
  JSCH: '教会学校',
  UNIN: '非法人组织',
};

/**
 * 机构代码选项随入口 + 主体属性联动: / The institutional code option is linked with the entrance + the main attribute:
 *   GOV 入口 G 建市级公权机构、F 建下属非法人锁 UNIN; / GOV entrance G to build municipal public authority institutions, F to build subordinate illegal people lock UNIN;
 *   EDUCATION 入口的机构码由 computeEducationInstitutionCode 派生(此处仅给出按 / The institution code of the EDUCATION entrance is derived from computeEducationInstitutionCode (only the press is given here
 *   subject_property 的学校默认码占位,提交时按 education_type 复算并覆盖)。 / The school default code of subject_property is occupied, and it is reproduced and overwritten according to education_type when submitting).
 */
export function institutionChoicesFor(
  category: CreateFormCategory,
  subjectProperty: string,
): ChoiceItem[] {
  if (category === 'EDUCATION_FORM') {
    // 占位默认走中小学码(GSCH/SFSC);真实值在提交时按 education_type/分校本部复算。 / The default primary and secondary school code (GSCH/SFSC); the real value is recalculated according to education_type/branch department at the time of submission.
    const code = computeEducationInstitutionCode(subjectProperty, undefined);
    return [{ value: code, label: EDUCATION_INSTITUTION_CODE_LABEL[code] ?? code }];
  }
  if (category === 'GOV_INSTITUTION') {
    return subjectProperty === 'G' ? GOV_MANUAL_INSTITUTIONS : GOV_UNINORG_INSTITUTION_ONLY;
  }
  return [{ value: 'SFGT', label: '个体经营' }];
}

/** 非法人盈利属性附属于所属法人:公法人父恒 0,私法人父继承其 p1(与后端 unincorporated_org 同源)。 / The profit attribute of the unincorporated person is attached to the legal person to which he belongs: the father of the public legal person Heng 0, and the father of the private legal person inherits its p1 (same origin as the back-end unincorporated_org). */
export function inheritedP1(parentSubjectProperty: string, parentP1: string): string {
  return parentSubjectProperty === 'G' ? '0' : parentP1;
}

/**
 * P1 盈利属性统一按主体属性联动(三入口共用,与号码生成器/unincorporated_org 同源): / P1 Profit attributes are unified according to the main attribute linkage (shared by three entrances, the same source as the number generator/unincorporated_org):
 *   G → 锁死 0(非盈利);S → 可选 0/1 默认 1; / G → Lock 0 (non-profit); S → Optional 0/1 Default 1;
 *   F → 锁死,继承所属法人;未选父级前 value=undefined(表单必填挡提交)。 / F → Locked, inherit the legal person to which you belong; value=undefined before the parent level is not selected (the form is required to block submission).
 */
export function p1LocksForSubject(
  subjectProperty: string,
  parent: { subjectProperty: string; p1: string } | null,
): { choices: ChoiceItem[]; value: string | undefined; locked: boolean } {
  if (subjectProperty === 'S') {
    return { choices: [P1_PROFIT, P1_NON_PROFIT], value: '1', locked: false };
  }
  if (subjectProperty === 'F') {
    if (!parent) return { choices: [], value: undefined, locked: true };
    const v = inheritedP1(parent.subjectProperty, parent.p1);
    return { choices: [v === '1' ? P1_PROFIT : P1_NON_PROFIT], value: v, locked: true };
  }
  // G:公法人恒非盈利 / G: Public legal person is always non-profit
  return { choices: [P1_NON_PROFIT], value: '0', locked: true };
}

// 机构岗位与人员CID任职合同；钱包只属于当前identity绑定，不属于机构名单。 / CID employment contract for institutional positions and personnel; the wallet only belongs to the current identity binding, not to the institutional list.


export type InstitutionRolePermissionInput = { moduleTag: string; actionCode: number; operation: 'PROPOSE' | 'VOTE' };
export type InstitutionGovernanceAssignmentTargetInput = { personCid: string; termStart: number; termEnd: number };
export type InstitutionGovernanceAssignmentChangeInput = { roleCode: string; assignments: InstitutionGovernanceAssignmentTargetInput[] };
export type InstitutionGovernanceRoleMutationInput = { mutation: 'CREATE' | 'RENAME' | 'DELETE' | 'CONFIGURE'; roleCode?: string; roleName?: string; active?: boolean; termRequired?: boolean; seats?: number; permissions?: InstitutionRolePermissionInput[]; assignments?: InstitutionGovernanceAssignmentTargetInput[] };
export type InstitutionPolicyInput = { permissionChanges: { roleCode: string; permissions: GovernancePermission[] }[]; threshold?: number };
export type PrepareInstitutionGovernanceInput = { cidNumber: string; proposerRoleCode: string; roleMutations?: InstitutionGovernanceRoleMutationInput[]; assignmentChanges?: InstitutionGovernanceAssignmentChangeInput[]; representativeCid?: string | null; clearLegalRepresentative?: boolean; representativeFamilyName?: string; representativeGivenName?: string; policy?: InstitutionPolicyInput };
export type PrepareInstitutionChainOutput = { requestId: string; cidNumber: string; chainAction: number; callDataHex: string; signRequest: string; expiresAt: number };
export type GovernancePermission = InstitutionRolePermissionInput;
export type GovernanceAssignment = InstitutionGovernanceAssignmentTargetInput & { active: boolean; effective: boolean; sourceLabel: string; sourceRef: string };
export type GovernanceRole = { roleCode: string; roleName: string; termRequired: boolean; seats: number; active: boolean; fixed: boolean; assignmentLocked: boolean; catalogOnly?: boolean; minAssignments: number; maxAssignments: number; permissions: GovernancePermission[]; assignments: GovernanceAssignment[] };
export type RoleChoice = { roleCode: string; roleName: string };
type ConfigurationSigner = { roleCode: string; personCid: string };
type ConfigurationState = { stateHash: string; signers: ConfigurationSigner[] };
type GovernmentOffice = {
    roleCode: string; procedure: 'direct' | 'nomination' | 'legislature';
    regularRejections: number; majorRejections: number; voteId: string | null;
    pending: { previous?: string | null; member?: InstitutionGovernanceAssignmentTargetInput | null } | null;
    approved: boolean;
};
export type GovernanceState = { governmentOffices?: GovernmentOffice[]; registryAppointment?: boolean; configurationReview?: ConfigurationState | null; presidentialReview?: ConfigurationState | null; cidNumber: string; blockHash: string; blockNumber: number; currentDay: number; moduleTag: string; legalRoleCode: string; maxSeats: number; minimumAdministrators: number; roles: GovernanceRole[]; representative: { familyName: string; givenName: string; personCid: string } | null; registrationStateHash: string; governanceThreshold: number | null; proposerRoles: RoleChoice[] };
export type GovernanceChanges = Omit<PrepareInstitutionGovernanceInput, 'cidNumber' | 'proposerRoleCode'>;
export async function getOwnInstitution(auth: AdminAuth): Promise<InstitutionDetail> { return request('/api/admin/own-institution', { method: 'GET', headers: adminHeaders(auth) }); }
const requests = new Map<string, Promise<GovernanceState>>();
export function getGovernanceState(auth: AdminAuth, cidNumber: string): Promise<GovernanceState> {
  const key = JSON.stringify([auth.accessToken, auth.personCid, auth.walletEpoch, auth.institutionCidNumber, auth.roleCodes.join(), cidNumber]);
  let pending = requests.get(key);
  if (!pending) { pending = adminRequest<GovernanceState>(`/api/institutions/${encodeURIComponent(cidNumber)}/governance`, auth).finally(() => requests.delete(key)); requests.set(key, pending); }
  return pending;
}
export async function prepareInstitutionGovernance(auth: AdminAuth, input: PrepareInstitutionGovernanceInput, signal?: AbortSignal): Promise<PrepareInstitutionChainOutput> {
  const fields = ['cidNumber', 'proposerRoleCode', 'roleMutations', 'assignmentChanges', 'representativeCid', 'clearLegalRepresentative', 'representativeFamilyName', 'representativeGivenName', 'policy'];
  if (Object.keys(input).some(key => !fields.includes(key))) throw new Error('管理员钱包和名单动作已停用');
  const rows=[...(input.assignmentChanges??[]).flatMap(c=>c.assignments),...(input.roleMutations??[]).flatMap(m=>m.assignments??[])];
  if(rows.some(a=>!a.personCid||Object.keys(a).some(key=>!['personCid','termStart','termEnd'].includes(key)))) throw new Error('任职只接受人员CID和任期');
  if (input.cidNumber !== auth.institutionCidNumber || (input.proposerRoleCode && !auth.roleCodes.includes(input.proposerRoleCode))) throw new Error('必须使用本次所选机构和岗位');
  const headers = await passkeySubmitHeaders(auth, { 'content-type': 'application/json' }); signal?.throwIfAborted();
  return adminRequest('/api/admin/institution/governance/prepare', auth, { method: 'POST', headers, signal, body: JSON.stringify(input) });
}
export function governanceProposers(auth: AdminAuth, state: GovernanceState): RoleChoice[] { return auth.institutionCidNumber === state.cidNumber ? state.proposerRoles.filter(r => auth.roleCodes.includes(r.roleCode)).sort((a, b) => a.roleCode.localeCompare(b.roleCode)) : []; }
export function dayFromDate(value: string): number {
  if (!/^\d{4}-\d{2}-\d{2}$/.test(value)) throw new Error('日期格式无效');
  const time = Date.parse(value + 'T00:00:00Z'); if (!Number.isFinite(time) || new Date(time).toISOString().slice(0, 10) !== value) throw new Error('日期不存在'); return Math.floor(time / 86400000);
}
export function dateFromDay(day: number): string { return day ? new Date(day * 86400000).toISOString().slice(0, 10) : ''; }
export function assignmentSummary(_state: GovernanceState, term: boolean, rows: InstitutionGovernanceAssignmentTargetInput[]): string { return rows.map(a => `${a.personCid}：${term ? `${dateFromDay(a.termStart)} 至 ${dateFromDay(a.termEnd)}` : '无任期'}`).join('；') || '空缺'; }
export function validateAssignments(state: GovernanceState, role: Pick<GovernanceRole, 'termRequired' | 'minAssignments' | 'maxAssignments'>, rows: InstitutionGovernanceAssignmentTargetInput[]): void {
  if (rows.length < role.minAssignments || rows.length > role.maxAssignments) throw new Error('任职人数不符合岗位席位规则');
  const seen = new Set<string>();
  for (const a of rows) {
    // 前端只提示规范格式；登记状态和当前绑定必须由后端同块读取identity验证。 / The front-end only prompts the standard format; the registration status and current binding must be verified by the back-end reading identity from the same block.
    const parts = /^([A-Z0-9]{5})-(CTZN|NATP)[A-Z0-9]-[0-9]{9}-([0-9]{4,10})$/.exec(a.personCid);
    const year = parts ? Number(parts[3]) : NaN;
    if (!parts || year > 0xffff_ffff || String(year).padStart(4, '0') !== parts[3] || state.moduleTag === 'pub-mgmt' && parts[2] !== 'CTZN') throw new Error('人员CID类别或格式无效');
    if (seen.has(a.personCid)) throw new Error('同岗位人员CID不能重复'); seen.add(a.personCid);
    if (role.termRequired ? !Number.isInteger(a.termStart) || !Number.isInteger(a.termEnd) || a.termStart <= 0 || a.termEnd < a.termStart : a.termStart !== 0 || a.termEnd !== 0) throw new Error('任期与岗位规则不一致');
  }
}
export function buildGovernance(state: GovernanceState, changes: GovernanceChanges, proposerRoleCode: string): PrepareInstitutionGovernanceInput {
  const fields = ['roleMutations', 'assignmentChanges', 'representativeCid', 'clearLegalRepresentative', 'representativeFamilyName', 'representativeGivenName', 'policy'];
  if (Object.keys(changes).some(key => !fields.includes(key))) throw new Error('此页面不接收管理员钱包或名单');
  if (!proposerRoleCode) throw new Error('请选择发起岗位');
  const checkPermissions = (values: GovernancePermission[]) => {
    if (!values.length) throw new Error('链上岗位权限不能为空');
    const keys = new Set<string>();
    for (const p of values) {
      const key = `${p.moduleTag}:${p.actionCode}:${p.operation}`;
      if (!p.moduleTag || new TextEncoder().encode(p.moduleTag).length > 32 || !Number.isInteger(p.actionCode) || p.actionCode < 0 || p.actionCode > 0xffffffff || !['PROPOSE', 'VOTE'].includes(p.operation) || keys.has(key)) throw new Error('权限无效或重复');
      keys.add(key);
    }
  };
  if (changes.policy) {
    const p = changes.policy;
    if (!state.configurationReview || changes.representativeCid || changes.clearLegalRepresentative) throw new Error('当前配置不可用或含有受保护任免');
    if (p.threshold !== undefined && (!Number.isInteger(p.threshold) || p.threshold < 2 || p.threshold > 0xffffffff)) throw new Error('共同阈值无效');
    if (!p.permissionChanges.length && p.threshold === undefined) throw new Error('没有政策变更');
    const codes = new Set<string>();
    for (const c of p.permissionChanges) {
      if (!state.roles.some(r => r.roleCode === c.roleCode && !r.fixed && r.roleCode.startsWith('R_')) || codes.has(c.roleCode)) throw new Error('政策岗位无效或重复');
      codes.add(c.roleCode); checkPermissions(c.permissions);
    }
  }
  const used = new Set<string>();
  for (const m of changes.roleMutations ?? []) {
    if (m.mutation === 'CREATE') {
      if (m.active !== undefined || m.roleCode || !m.roleName?.trim() || !m.permissions?.length || !Number.isInteger(m.seats) || m.seats! < 1 || m.seats! > state.maxSeats) throw new Error('新岗位须填写名称、正整数席位及权限，岗位码由链生成');
      validateAssignments(state, { termRequired: !!m.termRequired, minAssignments: 0, maxAssignments: m.seats! }, m.assignments ?? []);
      checkPermissions(m.permissions);
    } else {
      const role = state.roles.find(r => r.roleCode === m.roleCode && (r.active || m.mutation === 'CONFIGURE'));
      if (!role || role.fixed || used.has(role.roleCode)) throw new Error('固定、重复或无效岗位不可改写');
      used.add(role.roleCode);
      if (m.mutation === 'CONFIGURE') {
        if (!state.configurationReview || !role.roleCode.startsWith('R_') || typeof m.active !== 'boolean' || typeof m.termRequired !== 'boolean' || !Number.isInteger(m.seats) || m.seats! < 1 || m.seats! > state.maxSeats || m.roleName !== undefined || m.permissions !== undefined || m.assignments !== undefined) throw new Error('岗位属性配置无效');
        const rows = changes.assignmentChanges?.find(c => c.roleCode === role.roleCode)?.assignments ?? role.assignments;
        if (!m.active && rows.length) throw new Error('停用岗位必须同案清空任职');
        validateAssignments(state, { termRequired: m.termRequired, minAssignments: 0, maxAssignments: m.seats! }, rows);
      } else {
        if (m.active !== undefined || m.permissions || m.assignments || m.seats !== undefined || m.termRequired !== undefined) throw new Error('既有岗位只允许改名或删除');
        if (m.mutation === 'RENAME' && !m.roleName?.trim()) throw new Error('岗位名称不能为空');
      }
    }
  }
  const changed = new Set<string>();
  for (const c of changes.assignmentChanges ?? []) {
    const role = state.roles.find(r => r.roleCode === c.roleCode);
    const config = changes.roleMutations?.find(m => m.mutation === 'CONFIGURE' && m.roleCode === c.roleCode);
    if (!role || (!role.active && !config) || changed.has(c.roleCode) || changes.roleMutations?.some(m => m.mutation === 'DELETE' && m.roleCode === c.roleCode)) throw new Error('任职岗位无效或重复');
    changed.add(c.roleCode);
    if (c.roleCode === 'ACCOUNT_ADMINISTRATOR' && (!state.configurationReview || c.assignments.length < 3)) throw new Error('账户管理员由本机构联署任免，任职名单至少三人');
    if (role.assignmentLocked && !(c.roleCode === state.legalRoleCode && (changes.representativeCid || changes.clearLegalRepresentative))) throw new Error('专属任职须使用所属业务入口');
    validateAssignments(state, config ? { termRequired: !!config.termRequired, minAssignments: 0, maxAssignments: config.seats! } : role, c.assignments);
  }
  if (!changes.roleMutations?.length && !changes.assignmentChanges?.length && !changes.representativeCid && !changes.clearLegalRepresentative && !changes.policy) throw new Error('没有治理变更');
  return { cidNumber: state.cidNumber, proposerRoleCode, ...changes };
}
export function representativeChanges(state: GovernanceState, personCid: string | null, familyName = '', givenName = ''): GovernanceChanges {
  const role = state.roles.find(r => r.roleCode === state.legalRoleCode && r.active); if (!role || role.seats !== 1) throw new Error('未配置合法的唯一法代岗位');
  const rows = personCid ? [{ personCid, termStart: 0, termEnd: 0 }] : []; validateAssignments(state, role, rows);
  if (!personCid) return { clearLegalRepresentative: true, assignmentChanges: [{ roleCode: role.roleCode, assignments: [] }] };
  if (!familyName.trim() || !givenName.trim()) throw new Error('法代姓和名不能为空');
  return { representativeCid: personCid, representativeFamilyName: familyName.trim(), representativeGivenName: givenName.trim(), assignmentChanges: [{ roleCode: role.roleCode, assignments: rows }] };
}
const registrationActions: [string, string, number][] = [['机构登记', 'ins-reg', 0], ['公民投票资格', 'cit-id', 0], ['公民参选资格', 'cit-id', 1], ['更新投票资格', 'cit-id', 2], ['更新参选资格', 'cit-id', 3], ['撤销资格', 'cit-id', 4], ['公民CID占号', 'cit-id', 6], ['换绑钱包', 'cit-id', 7], ['吊销CID', 'cit-id', 8]];
export function permissionLabel(p: GovernancePermission): string { const funds: Record<number, string> = { 0: '转账', 1: '安全基金转账' }; const name = p.moduleTag === 'citizenpay' && p.actionCode === 4 ? '机构公民付出款' : p.moduleTag === 'multisig' ? funds[p.actionCode] ?? `multisig / ${p.actionCode}` : p.actionCode === 3 && ['pub-mgmt', 'pri-mgmt'].includes(p.moduleTag) ? '机构治理' : registrationActions.find(([, tag, action]) => tag === p.moduleTag && action === p.actionCode)?.[0] ?? `${p.moduleTag} / ${p.actionCode}`; return `${name} · ${p.operation === 'PROPOSE' ? '发起' : '表决'}`; }
// 复用受权限保护的照片读取，在法代详情中显示证件照并支持放大。


type PhotoProps = {
  auth: AdminAuth;
  path?: string | null;
  name?: string | null;
};

export function LegalRepresentativePhoto(props: PhotoProps) {
  return <PhotoContent key={`${props.auth.accessToken}|${props.auth.institutionCidNumber}|${props.auth.roleCodes.join()}|${props.path ?? ''}`} {...props}/>;
}

function PhotoContent({ auth, path, name }: PhotoProps) {
  const [src, setSrc] = useState('');
  const [loading, setLoading] = useState(false);
  const [failed, setFailed] = useState(false);
  const [open, setOpen] = useState(false);
  const pending = useRef<AbortController | null>(null);
  // 原照片接口固定同源路径；不向任意服务端地址发送会话凭证。
  const valid = !!path && /^\/api\/institutions\/legal-representative\/photo\/[0-9a-f]{8}(?:-[0-9a-f]{4}){3}-[0-9a-f]{12}$/.test(path);
  const read = useCallback(async () => {
    if (!valid || !path) return;
    const controller = new AbortController();
    pending.current?.abort();
    pending.current = controller;
    setLoading(true);
    setFailed(false);
    try {
      const blob = await adminBlobRequest(path, auth, controller.signal);
      if (!controller.signal.aborted) {
        setSrc(URL.createObjectURL(blob));
      }
    } catch {
      if (!controller.signal.aborted) {
        setFailed(true);
      }
    } finally {
      if (!controller.signal.aborted) setLoading(false);
    }
  }, [path, valid, auth.accessToken]);
  useEffect(() => {
    void read();
    return () => { pending.current?.abort(); };
  }, [read]);
  useEffect(() => () => { if (src) URL.revokeObjectURL(src); }, [src]);

  return <>
    <Button className="representative-portrait" title={name || '法定代表人证件照'} loading={loading} disabled={!valid || loading}
      aria-label={src ? '查看法定代表人证件照' : failed ? '重新读取法定代表人证件照' : '法定代表人证件照'}
      onClick={() => src ? setOpen(true) : void read()}
      style={{ width: 120, height: 160, padding: 0, borderRadius: 8, overflow: 'hidden', flexShrink: 0, whiteSpace: 'normal' }}>
      {src ? <img src={src} alt="法定代表人证件照" onError={() => { setFailed(true); setSrc(''); }} style={{ display: 'block', width: '100%', height: '100%', objectFit: 'contain' }}/>
        : <span style={{ padding: 8 }}>{loading ? '加载中' : failed ? '读取失败，点击重试' : path && !valid ? '照片需重新上传' : '暂无照片'}</span>}
    </Button>
    <Modal title="法定代表人证件照" open={open && !!src} footer={null} onCancel={() => setOpen(false)}>
      {src && <Image src={src} alt="法定代表人证件照" preview={false} style={{ maxWidth: '100%' }}/>}
    </Modal>
  </>;
}

// 展示本机构资料、行政范围及主要账户。 / Display the information, administrative scope and main accounts of the institution.


// 平台通用本机构信息面板。保留原有链读取、字段、样式、hooks 与交互。 / The platform is the general information panel of this institution. Retain the original chain reading, field, style, hooks and interaction.


export type OwnInstitutionInfoProps = {
  auth: AdminAuth;
  frame?: typeof DirectoryCard;
  children?: React.ReactNode;
};

const STATUS_LABEL: Record<string, string> = {
  ACTIVE: '正常',
  REVOKED: '已注销',
};

const ADMIN_LEVEL_LABEL: Record<string, string> = {
  NATIONAL: '国家级',
  PROVINCE: '省级',
  CITY: '市级',
  TOWN: '镇级',
};

const CHAIN_STATUS_LABEL: Record<string, string> = {
  NOT_ON_CHAIN: '未上链',
  PENDING_ON_CHAIN: '待上链',
  ACTIVE_ON_CHAIN: '已上链',
  REVOKED_ON_CHAIN: '已注销',
};

const P1_LABEL: Record<string, string> = {
  '0': '非盈利',
  '1': '盈利',
};

function displayValue(value: string | number | null | undefined): string {
  if (value === null || value === undefined) return '-';
  const text = String(value).trim();
  return text || '-';
}

function formatScope(auth: AdminAuth, inst?: Institution): string {
  const values = inst
    ? [inst.provinceName, inst.cityName, inst.townName]
    : [auth.scopeProvinceName, auth.scopeCityName, auth.scopeTownName];
  return values.filter(Boolean).join(' / ') || '全国';
}

function primaryAccount(accounts: InstitutionAccount[]): InstitutionAccount | null {
  return (
    accounts.find((item) => ['main', '主账户'].includes(item.accountName.trim().toLowerCase())) ??
    accounts[0] ??
    null
  );
}

function accountText(accountId?: string | null): string {
  if (!accountId) return '-';
  return tryEncodeCc58(accountId);
}

export function OwnInstitutionInfoPanel({ auth, frame: Frame, children }: OwnInstitutionInfoProps) {
  const [detail, setDetail] = useState<InstitutionDetail | null>(null);
  const [loading, setLoading] = useState(false);
  const institutionLabels = useInstitutionCodeLabels();

  useEffect(() => {
    let cancelled = false;
    setLoading(true);
    getOwnInstitution(auth)
      .then((result) => {
        if (!cancelled) setDetail(result);
      })
      .catch((err) => {
        if (!cancelled) notice.error(err, '加载本机构信息失败');
      })
      .finally(() => {
        if (!cancelled) setLoading(false);
      });
    return () => {
      cancelled = true;
    };
  }, [auth.accessToken]);

  const inst = detail?.institution;
  const account = primaryAccount(detail?.accounts ?? []);
  const status = inst?.status ? STATUS_LABEL[inst.status] || inst.status : '-';
  const chainStatus = account?.chainStatus ? CHAIN_STATUS_LABEL[account.chainStatus] || account.chainStatus : '-';
  const institutionCode = inst?.institutionCode ?? auth.institutionCode;
  const institutionCodeTitle = institutionLabels[institutionCode] || institutionCode;

  const scopeText = [auth.scopeProvinceName, auth.scopeCityName, auth.scopeTownName]
    .filter(Boolean)
    .join(' / ') || '全国';

  // 机构详情来自当前 active binding,不接受前端传入 cid_number,因此这里仅负责展示。 / The details of the institution come from the current active binding, and the front-end input cid_number is not accepted, so it is only responsible for display here.
  const content = <Spin spinning={loading}>
        <Descriptions column={{ xs: 1, sm: 2, lg: 3 }} size="small">
          <Descriptions.Item label="机构全称">
            {displayValue(inst?.fullName ?? auth.shortName)}
          </Descriptions.Item>
          <Descriptions.Item label="机构简称">
            {displayValue(inst?.shortName ?? auth.shortName)}
          </Descriptions.Item>
          <Descriptions.Item label="中文全称">{displayValue(inst?.fullNameZh)}</Descriptions.Item>
          <Descriptions.Item label="中文简称">{displayValue(inst?.shortNameZh)}</Descriptions.Item>
          <Descriptions.Item label="英文全称">{displayValue(inst?.fullNameEn)}</Descriptions.Item>
          <Descriptions.Item label="英文简称">{displayValue(inst?.shortNameEn)}</Descriptions.Item>
          <Descriptions.Item label="身份CID号"><IdentityCidText value={displayValue(inst?.cidNumber)} /></Descriptions.Item>
          <Descriptions.Item label="机构码">
            {institutionCodeTitle === institutionCode ? institutionCode : `${institutionCodeTitle}(${institutionCode})`}
          </Descriptions.Item>
          <Descriptions.Item label="机构类别">
            {inst?.category ? InstitutionCategoryLabel[inst.category] || inst.category : '-'}
          </Descriptions.Item>
          <Descriptions.Item label="主体状态">
            {inst?.status ? <Tag color={inst.status === 'ACTIVE' ? 'green' : 'red'}>{status}</Tag> : '-'}
          </Descriptions.Item>
          <Descriptions.Item label="行政层级">
            {auth.adminLevel ? ADMIN_LEVEL_LABEL[auth.adminLevel] || auth.adminLevel : '-'}
          </Descriptions.Item>
          <Descriptions.Item label="辖区">{inst ? formatScope(auth, inst) : scopeText}</Descriptions.Item>
          <Descriptions.Item label="盈利属性">{inst?.p1 ? P1_LABEL[inst.p1] || inst.p1 : '-'}</Descriptions.Item>
          {inst?.educationType ? (
            <Descriptions.Item label="教育分类">
              {EDUCATION_TYPE_LABEL[inst.educationType] || inst.educationType}
            </Descriptions.Item>
          ) : null}
          {inst?.privateType ? (
            <Descriptions.Item label="私权类型">
              {PRIVATE_TYPE_LABEL[inst.privateType] || inst.privateType}
            </Descriptions.Item>
          ) : null}
          {inst?.partnershipKind ? (
            <Descriptions.Item label="合伙类型">
              {PARTNERSHIP_KIND_LABEL[inst.partnershipKind] || inst.partnershipKind}
            </Descriptions.Item>
          ) : null}
          {inst?.hasLegalPersonality !== undefined && inst?.hasLegalPersonality !== null ? (
            <Descriptions.Item label="法人资格">
              {inst.hasLegalPersonality ? '具有法人资格' : '不具有法人资格'}
            </Descriptions.Item>
          ) : null}
          {inst?.parentCidNumber ? (
            <Descriptions.Item label="所属法人身份CID号"><IdentityCidText value={inst.parentCidNumber} /></Descriptions.Item>
          ) : null}
          <Descriptions.Item label="主账户">{displayValue(account?.accountName)}</Descriptions.Item>
          <Descriptions.Item label="主账户地址">{accountText(account?.accountId)}</Descriptions.Item>
          <Descriptions.Item label="主账户状态">{chainStatus}</Descriptions.Item>
          <Descriptions.Item label="账户数量">{detail?.accounts.length ?? '-'}</Descriptions.Item>
          {inst?.legalRepresentative ? (
            <Descriptions.Item label="法定代表人">
              {`${inst.legalRepresentative.family_name}${inst.legalRepresentative.given_name}`}
            </Descriptions.Item>
          ) : null}
          {inst?.legalRepresentative?.cid_number ? (
            <Descriptions.Item label="法定代表人身份CID号">
              <IdentityCidText value={inst.legalRepresentative.cid_number} />
            </Descriptions.Item>
          ) : null}
          {detail?.creatorFamilyName || detail?.creatorGivenName ? (
            <Descriptions.Item label="登记管理员">
              {`${detail.creatorFamilyName ?? ''}${detail.creatorGivenName ?? ''}`}
            </Descriptions.Item>
          ) : null}
          {detail?.creatorInstitutionCode ? (
            <Descriptions.Item label="登记机构码">{detail.creatorInstitutionCode}</Descriptions.Item>
          ) : null}
          <Descriptions.Item label="创建时间">{displayValue(inst?.createdAt)}</Descriptions.Item>
        </Descriptions>
      </Spin>;
  return Frame
    ? <Frame title="本机构信息">{content}{children}</Frame>
    : <Card title="本机构信息" bordered={false} style={{ background: '#ffffff', borderRadius: 8 }}>{content}</Card>;
}

// 汇总机构治理草稿、当前链状态和提交审阅。 / Summarize the draft of institutional governance, the current chain status and submit for review.


export type GovernanceViewProps = {
    auth: AdminAuth;
    cidNumber: string;
    canWrite?: boolean;
    officesOnly?: boolean;
};
type AppointmentChange =
    | { kind: 'representative'; personCid?: string; familyName?: string; givenName?: string }
    | { kind: 'administrator'; previous?: string; person?: string }
    | { kind: 'accountAdministrators'; people: string[] }
    | { kind: 'registryCommissioners'; members: { personCid: string; termStart: number; termEnd: number }[] }
    | { kind: 'governmentOffice'; roleCode: string; previous?: string; member?: InstitutionGovernanceAssignmentTargetInput; action: 'nominate' | 'apply' }
    | { kind: 'governmentResidence'; person: string; province?: string; completedYears: number };

const systemAdministrator = 'SYSTEM_ADINISTRATOR';
const federalCommissioner = 'FEDERAL_REGISTRY_COMMISSIONER';
const cityRegistryCommissioner = 'CITY_REGISTRY_COMMISSIONER';

function presidentialRoles(auth: AdminAuth): string[] {
    return /-PRS[A-Z0-9]-/.test(auth.institutionCidNumber)
        ? auth.roleCodes.filter(role => role === 'LR' || role === 'PRESIDENT') : [];
}

function appointmentRoles(auth: AdminAuth, target: GovernanceState): string[] {
    const own = target.cidNumber === auth.institutionCidNumber;
    if (own) {
        return auth.roleCodes.filter(role => role === 'LR' || role === systemAdministrator);
    }
    const presidential = presidentialRoles(auth);
    if (presidential.length && target.presidentialReview) return presidential;
    if (!target.registryAppointment) return [];
    return auth.roleCodes.filter(role => role === 'CITY_REGISTRY_COMMISSIONER' || role === 'FEDERAL_REGISTRY_COMMISSIONER');
}

function governmentAppointmentRoles(auth: AdminAuth): string[] {
    return [...presidentialRoles(auth), ...auth.roleCodes.filter(role =>
        ['SECRETARY', 'GOVERNOR', 'DEPARTMENT_SECRETARY', 'CHIEF_OF_GENERAL_STAFF', 'COMMANDER', 'REPRESENTATIVE'].includes(role))];
}

function GovernanceTarget({ props, render }: {
    props: GovernanceViewProps; render: (cid: string) => React.ReactNode;
}) {
    const [draft, setDraft] = useState('');
    const [cid, setCid] = useState(props.cidNumber);
    const crossGovernment = props.cidNumber === props.auth.institutionCidNumber &&
        (governmentAppointmentRoles(props.auth).length > 0 || props.auth.roleCodes.includes('SENATOR') || props.auth.institutionCode === 'FRG');
    return <>
        {crossGovernment && <Space.Compact>
            <IdentityCidInput aria-label="目标机构CID" placeholder="目标机构 CID" value={draft} onChange={event => setDraft(event.target.value)}/>
            <Button onClick={() => setCid(draft.trim() || props.cidNumber)}>查询</Button>
        </Space.Compact>}
        {render(crossGovernment ? cid : props.cidNumber)}
    </>;
}

type AppointmentReviewState = ConfigurationState & { actorRoleCode: string; mode?: 0 | 1 };
const appointmentPath = '/api/admin/institution/appointment/prepare';
const presidentialConfigurationPath = '/api/admin/institution/presidential-configuration/prepare';

export type GovernanceDraft = {
    title: string;
    changes: GovernanceChanges;
    appointment?: AppointmentChange;
    rows: {
        label: string;
        before: string;
        after: string;
    }[];
};
export function useGovernanceState({ auth, cidNumber }: GovernanceViewProps) {
    const [state, setState] = useState<GovernanceState | null>(null);
    const [error, setError] = useState<string | null>(null);
    const [loading, setLoading] = useState(true);
    const [revision, setRevision] = useState(0);
    const reload = useCallback(() => setRevision(value => value + 1), []);
    useEffect(() => {
        let cancelled = false;
        setLoading(true);
        setError(null);
        setState(null);
        getGovernanceState(auth, cidNumber).then(value => {
            if (!cancelled)
                setState(value);
        }).catch(error => {
            if (!cancelled)
                setError(error instanceof Error ? error.message : String(error));
        }).finally(() => {
            if (!cancelled)
                setLoading(false);
        });
        return () => { cancelled = true; };
    }, [auth.walletEpoch, auth.personCid, auth.roleCodes.join(), auth.institutionCidNumber, auth.accessToken, auth.accountId, cidNumber, revision]);
    return { state, error, loading, reload };
}
export function GovernanceStatus({ loading, error, reload }: {
    loading: boolean;
    error: string | null;
    reload: () => void;
}) {
    if (loading)
        return <Spin tip="读取治理数据"><div style={{ minHeight: 80 }}/></Spin>;
    if (error)
        return <Alert type="error" showIcon message="治理数据读取失败" description={error} action={<Button onClick={reload}>重试</Button>}/>;
    return null;
}
type ConfigurationProof = ConfigurationSigner & { accountId: string; signature: string };

export function configurationCanSubmit(
    signers: readonly ConfigurationSigner[],
    approvals: readonly ConfigurationSigner[],
    submitter: ConfigurationSigner | undefined,
    minimumAdministrators: number,
    mode?: 0 | 1,
): boolean {
    const key = (signer: ConfigurationSigner) => JSON.stringify([signer.roleCode, signer.personCid]);
    const eligible = new Set(signers.map(key));
    const signed = new Set(approvals.map(key));
    const administrators = signers.filter(signer => signer.roleCode === systemAdministrator);
    const representatives = signers.filter(signer => signer.roleCode === 'LR');
    return eligible.size === signers.length && administrators.length >= minimumAdministrators && representatives.length <= 1
        && administrators.length + representatives.length === signers.length
        && !!submitter && signed.has(key(submitter)) && signed.size === approvals.length
        && approvals.every(signer => eligible.has(key(signer)))
        && ((mode !== 0 && administrators.every(signer => signed.has(key(signer)))
                && (mode !== 1 || approvals.every(signer => signer.roleCode === systemAdministrator)))
            || mode !== 1 && signed.size * 2 > eligible.size && representatives.some(signer => signed.has(key(signer))));
}

function configurationDraft(state: GovernanceState, changes: GovernanceChanges): boolean {
    return !!(changes.roleMutations?.length || changes.policy ||
        changes.assignmentChanges?.some(change => state.roles.some(role => role.roleCode === change.roleCode && !role.fixed)));
}

function ConfigurationReview({ auth, state, draft, onClose, onSubmitted, appointment }: {
    auth: AdminAuth;
    state: GovernanceState;
    draft: GovernanceDraft;
    onClose: () => void;
    onSubmitted: () => void;
    appointment?: AppointmentReviewState;
}) {
    const [target, setTarget] = useState<number>();
    const [account, setAccount] = useState('');
    const [proofs, setProofs] = useState<ConfigurationProof[]>([]);
    const [busy, setBusy] = useState(false);
    const [expiresAt, setExpiresAt] = useState(0);
    const [submitRole, setSubmitRole] = useState<string>();
    const pending = useRef<{ requestId: string; accountId: string; signature: string } | null>(null);
    const finalized = useRef<{ blockNumber: number } | null>(null);
    const operation = useRef<AbortController | null>(null);
    const { signChain, chainSignModal } = useChainSign('机构配置签名');
    const presidential = !appointment && !!state.presidentialReview;
    const review = appointment ?? state.presidentialReview ?? state.configurationReview;
    const signers = review?.signers ?? [];
    const ownRoles = signers.filter(signer => signer.personCid === auth.personCid && auth.roleCodes.includes(signer.roleCode));
    const selectedRole = appointment?.actorRoleCode ?? submitRole;
    const commissionerRole = appointment && signers.find(
        signer => signer.roleCode === federalCommissioner || signer.roleCode === cityRegistryCommissioner,
    )?.roleCode;
    const commissioners = proofs.filter(proof => proof.roleCode === commissionerRole).length;
    const administrators = proofs.filter(proof => proof.roleCode === systemAdministrator).length;
    const registryReady = new Set(proofs.map(proof => proof.personCid)).size === proofs.length &&
        ((proofs.length === 2 && commissioners === 1 && administrators === 1) ||
         (proofs.length === 3 && commissioners === 3));
    const ready = appointment && signers.length === 0 ? true
        : commissionerRole ? registryReady
        : presidential || (appointment && signers.some(signer => signer.roleCode === 'PRESIDENT'))
            ? proofs.length === 2 && ['LR', 'PRESIDENT'].every(role => proofs.some(proof => proof.roleCode === role))
            : configurationCanSubmit(signers, proofs, ownRoles.find(signer => signer.roleCode === selectedRole), state.minimumAdministrators, appointment?.mode);
    const canSubmit = ready && (signers.length === 0 ||
        proofs.some(proof => proof.roleCode === selectedRole && proof.accountId === auth.accountId));
    useEffect(() => () => { operation.current?.abort(); }, []);

    type Signing = ({ phase: 'approval'; accountId?: string } & ConfigurationSigner) |
        ({ phase: 'verify'; accountId: string; signature: string } & ConfigurationSigner) |
        { phase: 'transaction'; roleCode: string; approvals: { roleCode: string; accountId: string; signature: string }[] };
    async function requestSignature(signing: Signing, expires: number, signal: AbortSignal) {
        if (appointment && draft.appointment) {
            const headers = signing.phase === 'transaction'
                ? await passkeySubmitHeaders(auth, { 'content-type': 'application/json' })
                : { 'content-type': 'application/json' };
            return adminRequest<PrepareInstitutionChainOutput & { verified?: boolean }>(appointmentPath, auth, {
                method: 'POST', headers, signal,
                body: JSON.stringify({ cidNumber: state.cidNumber, change: draft.appointment,
                    actorRoleCode: appointment.actorRoleCode, mode: appointment.mode, expectedStateHash: appointment.stateHash, expiresAt: expires, signing }),
            });
        }
        if (!review) throw new Error('当前链尚未开放配置签署');
        const fresh = await getGovernanceState(auth, state.cidNumber);
        signal.throwIfAborted();
        const freshReview = presidential ? fresh.presidentialReview : fresh.configurationReview;
        if (freshReview?.stateHash !== review.stateHash) {
            throw new Error('配置或任职已变化，请关闭后重新审阅');
        }
        if (!presidential) buildGovernance(fresh, draft.changes, ownRoles[0]?.roleCode ?? '');
        const changes = draft.changes;
        const policy = changes.policy && { permissionChanges: changes.policy.permissionChanges, threshold: changes.policy.threshold };
        const headers = signing.phase === 'transaction'
            ? await passkeySubmitHeaders(auth, { 'content-type': 'application/json' })
            : { 'content-type': 'application/json' };
        signal.throwIfAborted();
        return adminRequest<PrepareInstitutionChainOutput & { verified?: boolean }>(
            presidential ? presidentialConfigurationPath : '/api/admin/institution/configuration/prepare', auth, {
            method: 'POST', headers, signal,
            body: JSON.stringify({ cidNumber: state.cidNumber, expectedStateHash: review.stateHash, expiresAt: expires,
                roleMutations: changes.roleMutations, assignmentChanges: changes.assignmentChanges,
                policy, signing }),
        });
    }
    async function run(task: (signal: AbortSignal) => Promise<void>) {
        if (operation.current) return;
        const controller = new AbortController();
        operation.current = controller;
        setBusy(true);
        try {
            await task(controller.signal);
        } catch (error) {
            if (!controller.signal.aborted) notice.error(error, '机构配置签署失败');
        } finally {
            if (operation.current === controller) operation.current = null;
            if (!controller.signal.aborted) setBusy(false);
        }
    }
    const collect = () => run(async signal => {
        const signer = target === undefined ? undefined : signers[target];
        if (!signer) return;
        const expires = expiresAt || Math.floor(Date.now() / 1000) + 600;
        setExpiresAt(expires);
        const accountId = account.trim() || (signer.personCid === auth.personCid ? auth.accountId : undefined);
        const prepared = await requestSignature({ phase: 'approval', ...signer, accountId }, expires, signal);
        const signed = await signChain(prepared.requestId, prepared.signRequest, { signal, expiresAt: prepared.expiresAt });
        signal.throwIfAborted();
        const proof = { ...signer, accountId: signed.accountId, signature: signed.signature };
        const result = await requestSignature({ phase: 'verify', ...proof }, expires, signal);
        signal.throwIfAborted();
        if (!result.verified) throw new Error('未取得有效签名回执');
        setProofs(previous => [...previous.filter(item => item.roleCode !== signer.roleCode || item.personCid !== signer.personCid), proof]);
        if (signed.accountId === auth.accountId && signer.personCid === auth.personCid) setSubmitRole(signer.roleCode);
        setTarget(undefined);
        setAccount('');
    });
    const submit = () => run(async signal => {
        if (!canSubmit || !selectedRole) return;
        if (!pending.current) {
            const prepared = await requestSignature({
                phase: 'transaction', roleCode: selectedRole,
                approvals: proofs.map(({ roleCode, accountId, signature }) => ({ roleCode, accountId, signature })),
            }, expiresAt || Math.floor(Date.now() / 1000) + 600, signal);
            const signed = await signChain(prepared.requestId, prepared.signRequest, {
                signal, expiresAt: prepared.expiresAt, expectedAccountId: auth.accountId,
            });
            signal.throwIfAborted();
            pending.current = { requestId: prepared.requestId, ...signed };
        }
        const tx = pending.current;
        if (!finalized.current) {
            const receipt = await submitChainSign(auth, tx.requestId, tx.accountId, tx.signature);
            signal.throwIfAborted();
            if (receipt.blockNumber == null || !receipt.txHash) throw new Error('尚未取得最终确认');
            finalized.current = { blockNumber: receipt.blockNumber };
        }
        const applied = await getGovernanceState(auth, state.cidNumber);
        const appliedReview = presidential ? applied.presidentialReview : applied.configurationReview;
        if (applied.blockNumber < finalized.current.blockNumber || (!appointment && (!appliedReview ||
            appliedReview.stateHash === review?.stateHash))) {
            throw new Error('交易已最终确认，链上配置读取尚未更新');
        }
        signal.throwIfAborted();
        notice.success(appointment ? '机构任免已最终确认' : '机构配置已最终确认并生效');
        onClose();
        onSubmitted();
    });
    return <>
      <Modal open title={draft.title} closable={!busy} maskClosable={!busy}
        onCancel={() => { if (!busy) onClose(); }} zIndex={CID_MODAL_Z_INDEX.business}
        footer={<Space><Button disabled={busy} onClick={onClose}>关闭</Button><Button type="primary"
          loading={busy} disabled={!canSubmit} onClick={() => void submit()}>{appointment ? '签名提交任免' : '签名提交配置'}</Button></Space>}>
        <Typography.Paragraph>机构 CID <IdentityCidText value={state.cidNumber} /></Typography.Paragraph>
        <Descriptions column={1} bordered size="small">{draft.rows.map((row, index) =>
          <Descriptions.Item key={index} label={row.label}><div>变更前 <IdentityCidText value={row.before || '无'} /></div>
            <div>变更后 <IdentityCidText value={row.after || '无'} /></div></Descriptions.Item>)}</Descriptions>
        {review && ownRoles.length > 0 ? <Space direction="vertical" style={{ width: '100%', marginTop: 16 }}>
          <Typography.Text role="status">已签 {proofs.length}/{signers.length}</Typography.Text>
          <Select aria-label="选择签署岗位和人员" placeholder="选择签署岗位和人员" style={{ width: '100%' }}
            value={target} onChange={setTarget} disabled={busy} options={signers.map((signer, index) => ({
              value: index, label: `${signer.roleCode} · ${signer.personCid}`,
            }))} optionRender={({ value, label }) => {
              const signer = signers[Number(value)];
              const signed = signer && proofs.some(proof =>
                proof.roleCode === signer.roleCode && proof.personCid === signer.personCid);
              return <>{label}{signed && ' · 已签'}</>;
            }}/>
          <Input aria-label="签署钱包" placeholder="签署钱包（可选）" disabled={busy || !!pending.current} value={account} onChange={event => setAccount(event.target.value)}/>
          <Button disabled={busy || !!pending.current || target === undefined} onClick={() => void collect()}>扫码签署所选岗位</Button>
          {!appointment && ownRoles.length > 1 && <Select aria-label="提交岗位" placeholder="提交岗位" value={submitRole}
            disabled={busy} onChange={setSubmitRole} options={ownRoles.map(signer => ({ value: signer.roleCode, label: signer.roleCode }))}/>}
        </Space> : !appointment && <Alert type="info" message="当前身份没有可用的配置签署岗位"/>}
      </Modal>
      {chainSignModal}
    </>;
}

function ProtectedAppointmentReview({ auth, state, draft, onClose, onSubmitted }: {
    auth: AdminAuth; state: GovernanceState; draft: GovernanceDraft;
    onClose: () => void; onSubmitted: () => void;
}) {
    const ownSystem = auth.institutionCidNumber === state.cidNumber &&
        ['representative', 'administrator', 'accountAdministrators', 'registryCommissioners'].includes(draft.appointment?.kind ?? '');
    const [mode, setMode] = useState<0 | 1>(() => state.configurationReview?.signers.some(signer => signer.roleCode === 'LR') ? 0 : 1);
    const appointmentRoleCodes = draft.appointment?.kind === 'governmentOffice' ? governmentAppointmentRoles(auth)
        : draft.appointment?.kind === 'governmentResidence' ? auth.roleCodes.filter(role => role === federalCommissioner)
        : appointmentRoles(auth, state);
    const roles = ownSystem && mode === 1 ? appointmentRoleCodes.filter(role => role === systemAdministrator) : appointmentRoleCodes;
    const [selectedRole, setRole] = useState(roles[0]);
    const role = roles.includes(selectedRole) ? selectedRole : roles[0];
    const [busy, setBusy] = useState(false);
    const [review, setReview] = useState<AppointmentReviewState>();
    const controller = useRef<AbortController | null>(null);
    useEffect(() => () => controller.current?.abort(), []);
    const prepare = async () => {
        if (!role || !draft.appointment || busy) return;
        const check = new AbortController();
        controller.current = check;
        setBusy(true);
        try {
            const stateAt = await adminRequest<{ expectedStateHash: string; signers: ConfigurationSigner[] }>(appointmentPath, auth, {
                method: 'POST', headers: {'content-type': 'application/json'}, signal: check.signal,
                body: JSON.stringify({ cidNumber: state.cidNumber, actorRoleCode: role, change: draft.appointment, mode: ownSystem ? mode : undefined }),
            });
            if (!check.signal.aborted) setReview({ stateHash: stateAt.expectedStateHash, signers: stateAt.signers, actorRoleCode: role, mode: ownSystem ? mode : undefined });
        } catch (error) {
            if (!check.signal.aborted) notice.error(error, '任免审阅失败');
        } finally {
            if (!check.signal.aborted) setBusy(false);
        }
    };
    if (review) return <ConfigurationReview auth={auth} state={state} draft={draft} appointment={review} onClose={onClose} onSubmitted={onSubmitted}/>;
    return <Modal open title={draft.title} onCancel={onClose} onOk={() => void prepare()} confirmLoading={busy}
        okText="审阅任免" cancelText="取消" okButtonProps={{disabled: !role}} zIndex={CID_MODAL_Z_INDEX.business}>
        <Descriptions column={1} bordered size="small">{draft.rows.map((row, index) =>
            <Descriptions.Item key={index} label={row.label}><div>变更前 <IdentityCidText value={row.before || '无'}/></div>
                <div>变更后 <IdentityCidText value={row.after || '无'}/></div></Descriptions.Item>)}</Descriptions>
        {ownSystem && <Select aria-label="系统联署方式" value={mode} onChange={setMode} disabled={busy}
            options={[{value: 0, label: '法代参与的严格多数'}, {value: 1, label: '全体系统管理员签署'}]}/>}
        <Select aria-label="任免发起岗位" value={role} onChange={setRole} disabled={busy}
            options={roles.map(code => ({value: code, label: code}))}/>
    </Modal>;
}

export function GovernanceReview({ auth, state, draft, onClose, onSubmitted }: {
    auth: AdminAuth;
    state: GovernanceState;
    draft: GovernanceDraft | null;
    onClose: () => void;
    onSubmitted: () => void;
}) {
    const [roleCode, setRoleCode] = useState<string>();
    const [busy, setBusy] = useState(false);
    const operation = useRef<AbortController | null>(null);
    useEffect(() => () => { operation.current?.abort(); }, [auth.walletEpoch, auth.personCid, auth.roleCodes.join(), auth.institutionCidNumber, auth.accessToken, auth.accountId, state.cidNumber]);
    const { signChain, chainSignModal } = useChainSign('机构治理提案签名');
    const roles = governanceProposers(auth, state);
    useEffect(() => { setRoleCode(undefined); }, [draft]);
    const submit = async () => {
        if (!draft || !roleCode)
            return;
        setBusy(true);
        const controller = new AbortController();
        operation.current = controller;
        try {
            const fresh = await getGovernanceState(auth, state.cidNumber);
            controller.signal.throwIfAborted();
            const fingerprint = (s: GovernanceState) => JSON.stringify([s.registrationStateHash, s.governanceThreshold, s.configurationReview, s.roles, s.representative]);
            if (fingerprint(fresh) !== fingerprint(state))
                throw new Error('链上治理数据已变化，请刷新后重新核对');
            if (!governanceProposers(auth, fresh).some(role => role.roleCode === roleCode))
                throw new Error('所选发起岗位已不可用');
            const input = buildGovernance(fresh, draft.changes, roleCode);
            const prepared = await prepareInstitutionGovernance(auth, input, controller.signal);
            controller.signal.throwIfAborted();
            const signed = await signChain(prepared.requestId, prepared.signRequest);
            controller.signal.throwIfAborted();
            await submitChainSign(auth, prepared.requestId, signed.accountId, signed.signature);
            notice.success('治理提案已提交，等待投票通过并执行');
            onClose();
            onSubmitted();
        }
        catch (error) {
            if (!controller.signal.aborted)
                notice.error(error, '治理提案提交失败');
        }
        finally {
            if (operation.current === controller && !controller.signal.aborted)
                setBusy(false);
        }
    };
    if (draft?.appointment) {
        return <ProtectedAppointmentReview auth={auth} state={state} draft={draft} onClose={onClose} onSubmitted={onSubmitted}/>;
    }
    if (draft && configurationDraft(state, draft.changes)) {
        return <ConfigurationReview auth={auth} state={state} draft={draft} onClose={onClose} onSubmitted={onSubmitted}/>;
    }
    return <>
    <Modal open={!!draft} title={draft?.title} onCancel={() => {
            if (!busy)
                onClose();
        }} closable={!busy} maskClosable={!busy} zIndex={CID_MODAL_Z_INDEX.business} footer={<Space><Button disabled={busy} onClick={onClose}>取消</Button><Button type="primary" loading={busy} disabled={!roleCode || !roles.length} onClick={() => void submit()}>验证并签名提交提案</Button></Space>}>
      <Typography.Paragraph>目标机构身份CID号：<IdentityCidText value={state.cidNumber} /></Typography.Paragraph>
      <Descriptions column={1} bordered size="small">{draft?.rows.map((row, index) => <Descriptions.Item key={index} label={row.label}><div>变更前：<IdentityCidText value={row.before || '无'} /></div><div>变更后：<IdentityCidText value={row.after || '无'} /></div></Descriptions.Item>)}</Descriptions>
      <Typography.Paragraph style={{ marginTop: 16 }}>发起岗位</Typography.Paragraph>
      <Select aria-label="发起岗位" style={{ width: '100%' }} placeholder="请选择当前有效且具有发起权限的岗位" value={roleCode} onChange={setRoleCode} options={roles.map(role => ({ value: role.roleCode, label: role.roleName }))}/>
      {!roles.length && <Alert style={{ marginTop: 12 }} type="info" message="当前身份没有可用的本机构治理发起岗位"/>}
      <Alert style={{ marginTop: 16 }} type="info" message="提交的是治理提案，投票通过并执行后才生效。"/>
    </Modal>
    {chainSignModal}
  </>;
}

// 展示和编辑机构任职，生成对应治理请求。 / Display and edit the position of the agency, and generate the corresponding governance request.


export type AssignmentRow = {
    personCid: string;
    start: string;
    end: string;
};
export function assignmentRows(state: GovernanceState, role: Pick<GovernanceRole, 'termRequired' | 'minAssignments' | 'maxAssignments'>, rows: AssignmentRow[]): InstitutionGovernanceAssignmentTargetInput[] {
    const result = rows.map(row => ({ personCid: row.personCid, termStart: role.termRequired ? dayFromDate(row.start) : 0, termEnd: role.termRequired ? dayFromDate(row.end) : 0 }));
    validateAssignments(state, role, result);
    return result;
}
/** 新建岗位的可选初始任职也使用同一人员/日期编辑器，不维护第二套文本解析。 / The optional initial position of the new position also uses the same person/date editor, and does not maintain the second set of text parsing. */
export function AssignmentEditor({ state, termRequired, rows, onChange }: {
    state: GovernanceState;
    termRequired: boolean;
    rows: AssignmentRow[];
    onChange: (rows: AssignmentRow[]) => void;
}) {
    const update = (index: number, patch: Partial<AssignmentRow>) => onChange(rows.map((row, i) => i === index ? { ...row, ...patch } : row));
    return <Space direction="vertical" style={{ width: '100%' }}>
    {rows.map((row, index) => <Space key={index} wrap>
      <IdentityCidInput aria-label={`任职人员${index + 1}`} style={{ minWidth: 320 }} value={row.personCid} placeholder="完整人员CID" onChange={e => update(index, { personCid: e.target.value })}/>

      {termRequired && <><Input aria-label={`任期开始${index + 1}`} type="date" value={row.start} onChange={e => update(index, { start: e.target.value })}/><Input aria-label={`任期结束${index + 1}`} type="date" value={row.end} onChange={e => update(index, { end: e.target.value })}/></>}
      <Button danger onClick={() => onChange(rows.filter((_, i) => i !== index))}>移除此任职</Button>
    </Space>)}
    <Button onClick={() => onChange([...rows, { personCid: '', start: '', end: '' }])}>添加任职人员</Button>
  </Space>;
}
export function AssignmentsView(props: GovernanceViewProps) {
    // 身份或目标切换时销毁草稿和认证流程，防止旧机构变更沿用到新页面。 / Destroy the draft and authentication process when the identity or target is switched to prevent the old agency from changing to the new page.
    return <GovernanceTarget props={props} render={cid => <AssignmentsPanel key={`${props.auth.accessToken}|${props.auth.personCid}|${props.auth.walletEpoch}|${props.auth.accountId}|${props.auth.institutionCidNumber}|${props.auth.roleCodes.join()}|${cid}`} {...props} cidNumber={cid}/>} />;
}
function AssignmentPasskeyButton() {
    const { registered, busy, register } = usePasskeyRegistration();
    if (registered === null) return null;
    return <Button size="small" loading={busy} onClick={() => void register()}>
      {registered ? '更新' : '未设置'}
    </Button>;
}

function AssignmentsPanel(props: GovernanceViewProps) {
    const { state, error, loading, reload } = useGovernanceState(props);
    const [roleCode, setRoleCode] = useState<string>();
    const [edit, setEdit] = useState(false);
    const [rows, setRows] = useState<AssignmentRow[]>([]);
    const [draft, setDraft] = useState<GovernanceDraft | null>(null);
    if (!state)
        return <GovernanceStatus loading={loading} error={error} reload={reload}/>;
    const positions = props.officesOnly
        ? state.roles.filter(item => state.governmentOffices?.some(office => office.roleCode === item.roleCode))
        : state.roles;
    const role = positions.find(item => item.roleCode === roleCode) ?? positions[0];
    const writable = props.canWrite !== false && (governanceProposers(props.auth, state).length > 0 ||
        (props.auth.institutionCidNumber === state.cidNumber && !!state.configurationReview?.signers.some(
            signer => signer.personCid === props.auth.personCid && props.auth.roleCodes.includes(signer.roleCode))));
    const own = props.auth.institutionCidNumber === state.cidNumber;
    const actingRegistry = props.auth.institutionCode === 'FRG' || props.auth.institutionCode === 'CREG';
    const registrarEligible = !actingRegistry || own || !!state.registryAppointment;
    const commissionerRole = role?.roleCode === cityRegistryCommissioner || role?.roleCode === federalCommissioner;
    const protectedWritable = props.canWrite !== false && registrarEligible &&
        (role?.roleCode === systemAdministrator || (role?.roleCode === 'ACCOUNT_ADMINISTRATOR' && (own || state.registryAppointment))
            || (own && commissionerRole)) && appointmentRoles(props.auth, state).length > 0;
    const governmentOffice = state.governmentOffices?.find(office => office.roleCode === role?.roleCode);
    const canCertifyResidence = props.canWrite !== false
        && props.auth.institutionCidNumber === state.cidNumber
        && props.auth.institutionCode === 'FRG' && props.auth.roleCodes.includes('FEDERAL_REGISTRY_COMMISSIONER');
    const confirm = () => {
        if (!role)
            return;
        try {
            const assignments = assignmentRows(state, protectedWritable &&
                role.roleCode === systemAdministrator ? { ...role, minAssignments: 0 } : role, rows);
            let appointment: AppointmentChange | undefined;
            if (protectedWritable && role.roleCode === systemAdministrator) {
                const before = role.assignments.map(a => a.personCid);
                const after = assignments.map(a => a.personCid);
                const removed = before.filter(person => !after.includes(person));
                const added = after.filter(person => !before.includes(person));
                if (removed.length > 1 || added.length > 1 || removed.length + added.length === 0)
                    throw new Error('每次增加、移除或替换一名系统管理员');
                appointment = {kind: 'administrator', previous: removed[0], person: added[0]};
            }
            if (protectedWritable && role.roleCode === 'ACCOUNT_ADMINISTRATOR') {
                appointment = { kind: 'accountAdministrators', people: assignments.map(row => row.personCid) };
            }
            if (protectedWritable && commissionerRole) {
                appointment = { kind: 'registryCommissioners', members: assignments.map(({personCid, termStart, termEnd}) => ({personCid, termStart, termEnd})) };
            }
            setDraft({ title: '确认岗位任职变更', appointment,
                changes: { assignmentChanges: [{ roleCode: role.roleCode, assignments }] },
                rows: [{ label: role.roleName, before: assignmentSummary(state, role.termRequired, role.assignments), after: assignmentSummary(state, role.termRequired, assignments) }] });
            setEdit(false);
        }
        catch (e) {
            notice.error(e, '任职校验失败');
        }
    };
    return <DirectoryCard title={props.officesOnly ? "专用任免" : "任职管理"} actions={<Space><Button onClick={reload}>刷新</Button>{!props.officesOnly && <Button type="primary" disabled={!role?.active || !!governmentOffice || !(protectedWritable || (writable && !role.assignmentLocked))} onClick={() => { setRows(role.assignments.map(a => ({ personCid: a.personCid, start: dateFromDay(a.termStart), end: dateFromDay(a.termEnd) }))); setEdit(true); }}>发起任职变更</Button>}</Space>}>
    <Space style={{ marginBottom: 16 }}><Typography.Text>岗位</Typography.Text><Select aria-label="所选岗位" style={{ minWidth: 240 }} value={role?.roleCode} onChange={setRoleCode} options={positions.map(r => ({ value: r.roleCode, label: r.roleName }))}/></Space>
    {role && governmentOffice && <GovernmentOfficePanel key={role.roleCode} office={governmentOffice}
        role={role} auth={props.auth} canWrite={props.canWrite !== false} onDraft={setDraft}/>}
    {canCertifyResidence && <GovernmentResidencePanel onDraft={setDraft}/>}
    {role?.assignmentLocked && !governmentOffice && !protectedWritable && <Alert style={{ marginTop: 16 }} type="info" message="该岗位涉及专属治理或专属人员任免，本页只读"/>}
    <Table className="onstate-list-surface" rowKey="personCid" pagination={false} dataSource={role?.assignments ?? []} columns={[
            { title: '任职人员', render: (_, a) => a.personCid },
            { title: '任期开始', render: (_, a) => role?.termRequired ? dateFromDay(a.termStart) || '-' : '无任期' },
            { title: '任期结束', render: (_, a) => role?.termRequired ? dateFromDay(a.termEnd) || '-' : '无任期' },
            { title: '状态', render: (_, a) => a.effective ? '有效' : a.active ? '未生效或已到期' : '已结束' },
            { title: '任职来源', dataIndex: 'sourceLabel' },
            { title: '操作', render: (_, a) => state.cidNumber === props.auth.institutionCidNumber
                    && !!role && props.auth.roleCodes.includes(role.roleCode)
                    && a.personCid === props.auth.personCid ? <AssignmentPasskeyButton/> : null },
        ]}/>
    <Modal cancelText="取消" title={`调整${role?.roleName ?? ''}任职`} open={edit} onCancel={() => setEdit(false)} onOk={confirm} okText="核对变更" width={800} zIndex={CID_MODAL_Z_INDEX.business}>
      <Alert type="info" message="提交完整目标任职集合；任职人员必须具有有效identity绑定。日期按UTC日序提交。"/>
      {role && <AssignmentEditor state={state} termRequired={role.termRequired} rows={rows} onChange={setRows}/>}
    </Modal>
    <GovernanceReview auth={props.auth} state={state} draft={draft} onClose={() => setDraft(null)} onSubmitted={reload}/>
  </DirectoryCard>;
}

function GovernmentOfficePanel({ office, role, auth, canWrite, onDraft }: {
    office: GovernmentOffice; role: GovernanceRole; auth: AdminAuth; canWrite: boolean;
    onDraft: (draft: GovernanceDraft) => void;
}) {
    const [open, setOpen] = useState(false);
    const [previous, setPrevious] = useState<string>();
    const [person, setPerson] = useState('');
    const [start, setStart] = useState('');
    const [end, setEnd] = useState('');
    const ready = !!office.pending && !office.voteId && office.procedure === 'nomination';
    const direct = office.procedure === 'direct' || office.majorRejections === 3;
    const action = ready || direct ? 'apply' : 'nominate';
    const title = action === 'apply' ? '审阅职务任免' : '审阅职务提名';
    const review = (outgoing?: string, member?: InstitutionGovernanceAssignmentTargetInput) => {
        if (!outgoing && !member) return;
        onDraft({
            title, changes: {},
            appointment: { kind: 'governmentOffice', roleCode: office.roleCode, previous: outgoing, member, action },
            rows: [
                { label: '目标职务', before: role.roleName, after: role.roleName },
                { label: '任免人员', before: outgoing || '空缺', after: member?.personCid || '解除任职' },
                ...(member?.termStart ? [{ label: '任期', before: '—', after: `${dateFromDay(member.termStart)} 至 ${dateFromDay(member.termEnd)}` }] : []),
            ],
        });
        setOpen(false);
    };
    const confirm = () => {
        try {
            if (!previous && !person.trim()) throw new Error('请选择离任人员或填写拟任人员 CID');
            const member = person.trim() ? {
                personCid: person.trim(),
                termStart: office.procedure === 'legislature' ? dayFromDate(start) : 0,
                termEnd: office.procedure === 'legislature' ? dayFromDate(end) : 0,
            } : undefined;
            review(previous, member);
        } catch (error) { notice.error(error, '任免资料无效'); }
    };
    return <Space direction="vertical" style={{ marginTop: 16 }}>
        {office.voteId && <Alert type="info" message={`表决提案 ${office.voteId}`}
            description={office.approved ? '表决已通过，等待链上执行。' : '参议员或众议员可在立法模块按提案编号表决。'}/>}
        {office.procedure === 'legislature' && <Typography.Text>
            常规案驳回 {office.regularRejections}/3，重要案未通过 {office.majorRejections}/3
        </Typography.Text>}
        {office.pending && <Typography.Text>
            {office.approved ? '表决已通过' : '当前任免事项'} · {office.pending.member?.personCid || office.pending.previous}
        </Typography.Text>}
        {canWrite && !office.voteId && governmentAppointmentRoles(auth).length > 0 &&
            <Button onClick={() => {
                if (ready && office.pending) {
                    review(office.pending.previous ?? undefined, office.pending.member ?? undefined);
                } else {
                    setPrevious(undefined); setPerson(''); setStart(''); setEnd(''); setOpen(true);
                }
            }}>{title}</Button>}
        <Modal title={title} open={open} onCancel={() => setOpen(false)} onOk={confirm}
            okText="核对变更" cancelText="取消" zIndex={CID_MODAL_Z_INDEX.business}>
            <Space direction="vertical" style={{ width: '100%' }}>
                <Select aria-label="离任人员" placeholder="离任人员" allowClear value={previous} onChange={setPrevious}
                    style={{ width: '100%' }} options={role.assignments.filter(row => row.active)
                        .map(row => ({ value: row.personCid, label: row.personCid }))}/>
                <IdentityCidInput aria-label="拟任人员CID" placeholder="拟任人员 CID" value={person} onChange={e => setPerson(e.target.value)}/>
                {office.procedure === 'legislature' && person.trim() && <Space>
                    <Input aria-label="任期开始" type="date" value={start} onChange={e => setStart(e.target.value)}/>
                    <Input aria-label="任期结束" type="date" value={end} onChange={e => setEnd(e.target.value)}/>
                </Space>}
            </Space>
        </Modal>
    </Space>;
}

function GovernmentResidencePanel({ onDraft }: { onDraft: (draft: GovernanceDraft) => void }) {
    const [open, setOpen] = useState(false);
    const [person, setPerson] = useState('');
    const [province, setProvince] = useState('');
    const [years, setYears] = useState<number | null>(null);
    const confirm = () => {
        const area = province.trim().toUpperCase();
        if (!person.trim() || years == null || !Number.isInteger(years) || years < 0 || years > 125
            || (area && !/^[A-Z]{2}$/.test(area))) {
            notice.error(new Error('请填写人员 CID、居住年限及适用省份'), '核验资料无效');
            return;
        }
        onDraft({
            title: '核验任职所需居住年限', changes: {},
            appointment: { kind: 'governmentResidence', person: person.trim(), province: area || undefined, completedYears: years },
            rows: [{ label: '核验人员', before: person.trim(), after: years ? `${area || '境内'} · ${years} 年` : '撤回核验' }],
        });
        setOpen(false);
    };
    return <>
        <Button onClick={() => setOpen(true)}>核验居住年限</Button>
        <Modal title="核验任职所需居住年限" open={open} onCancel={() => setOpen(false)} onOk={confirm}
            okText="核对核验" cancelText="取消" zIndex={CID_MODAL_Z_INDEX.business}>
            <Space direction="vertical" style={{ width: '100%' }}>
                <IdentityCidInput aria-label="核验人员CID" value={person} onChange={e => setPerson(e.target.value)}/>
                <Input aria-label="居住省份代码" placeholder="省份代码，境内累计年限留空" value={province} onChange={e => setProvince(e.target.value)} maxLength={2}/>
                <InputNumber aria-label="已完成居住年限" placeholder="已完成年数，0 为撤回" min={0} max={125} precision={0} value={years} onChange={setYears}/>
            </Space>
        </Modal>
    </>;
}

// 展示机构岗位并提供创建、改名和删除治理入口。 / Display institutional positions and provide entrances to create, change names and delete governance.


function PermissionSummary({ role, onMore }: { role: GovernanceRole; onMore: () => void }) {
    const container = useRef<HTMLDivElement>(null);
    const text = useRef<HTMLSpanElement>(null);
    const [overflow, setOverflow] = useState(false);
    const summary = role.permissions.map(permissionLabel).join('；') || '无业务权限';
    useLayoutEffect(() => {
        let active = true;
        const measure = () => {
            if (active && container.current && text.current)
                setOverflow(text.current.scrollWidth > container.current.clientWidth);
        };
        measure();
        const observer = typeof ResizeObserver === 'undefined' ? null : new ResizeObserver(measure);
        if (container.current) observer?.observe(container.current);
        window.addEventListener('resize', measure);
        void document.fonts?.ready.then(measure);
        return () => { active = false; observer?.disconnect(); window.removeEventListener('resize', measure); };
    }, [summary]);
    return <div ref={container} className="permission-summary" style={{ display: 'flex', alignItems: 'center', gap: 8, width: '100%', minWidth: 0 }}>
      <span ref={text} className="permission-summary-text" style={{ flex: 1, minWidth: 0, whiteSpace: 'nowrap', overflow: 'hidden', textOverflow: 'ellipsis', lineHeight: '20px' }}>{summary}</span>
      {overflow && <Button type="link" aria-label={`查看${role.roleName}全部权限`} onClick={onMore}
        style={{ color: '#1677ff', padding: 0, height: 20, lineHeight: '20px', flexShrink: 0 }}>更多</Button>}
    </div>;
}

type RolesViewProps = GovernanceViewProps & { frame?: typeof DirectoryCard };

export function RolesView(props: RolesViewProps) {
    // 身份或目标切换时销毁草稿和认证流程，防止旧机构变更沿用到新页面。 / Destroy the draft and authentication process when the identity or target is switched to prevent the old agency from changing to the new page.
    return <GovernanceTarget props={props} render={cid => <RolesPanel key={`${props.auth.accessToken}|${props.auth.personCid}|${props.auth.walletEpoch}|${props.auth.accountId}|${props.auth.institutionCidNumber}|${props.auth.roleCodes.join()}|${cid}`} {...props} cidNumber={cid}/>} />;
}
function RolesPanel(props: RolesViewProps) {
    const Frame = props.frame ?? DirectoryCard;
    const { state, error, loading, reload } = useGovernanceState(props);
    const [query, setQuery] = useState('');
    const [creating, setCreating] = useState(false);
    const [choosingKind, setChoosingKind] = useState(false);
    const [roleSource, setRoleSource] = useState<'chain' | 'local'>('chain');
    const [localCreate, setLocalCreate] = useState(false);
    const [step, setStep] = useState(0);
    const [name, setName] = useState('');
    const [term, setTerm] = useState(false);
    const [seats, setSeats] = useState<number>();
    const [permissions, setPermissions] = useState<GovernancePermission[]>([]);
    const [assignments, setAssignments] = useState<AssignmentRow[]>([]);
    const [selected, setSelected] = useState<GovernanceRole | null>(null);
    const [mode, setMode] = useState<'view' | 'rename'>('view');
    const [editing, setEditing] = useState<{ role: GovernanceRole; kind: 'attributes' | 'permissions' } | null>(null);
    const [enabled, setEnabled] = useState(true);
    const [thresholdEditing, setThresholdEditing] = useState(false);
    const [threshold, setThreshold] = useState<number>();
    const [draft, setDraft] = useState<GovernanceDraft | null>(null);
    const [permissionDetails, setPermissionDetails] = useState<GovernanceRole | null>(null);
    if (!state) {
        const status = <GovernanceStatus loading={loading} error={error} reload={reload}/>;
        return props.frame ? <Frame title="岗位管理">{status}</Frame> : status;
    }
    const own = props.auth.institutionCidNumber === state.cidNumber;
    const presidential = !own && !!state.presidentialReview;
    const writeReview = own ? state.configurationReview : state.presidentialReview;
    const writable = props.canWrite !== false &&
        !!writeReview?.signers.some(signer => signer.personCid === props.auth.personCid && props.auth.roleCodes.includes(signer.roleCode));
    const createDraft = () => {
        try {
            if (!name.trim() || !permissions.length || !Number.isInteger(seats) || seats! < 1 || seats! > state.maxSeats)
                throw new Error('请填写岗位名称并添加权限');
            const targets = presidential ? [] : assignmentRows(state, { termRequired: term, minAssignments: 0, maxAssignments: seats ?? 0 }, assignments);
            setDraft({ title: '确认岗位创建', changes: { roleMutations: [{ mutation: 'CREATE', roleName: name.trim(), termRequired: term, seats, permissions, assignments: targets }] }, rows: [{ label: '席位容量', before: '未创建', after: String(seats) }, { label: '岗位名称', before: '未创建', after: name.trim() }, { label: '岗位权限', before: '无', after: permissions.map(permissionLabel).join('；') }, { label: '任期规则', before: '无', after: term ? '要求任期' : '无任期' }, ...(presidential ? [] : [{ label: '初始任职', before: '无', after: assignmentSummary(state, term, targets) }])] });
            setCreating(false);
        }
        catch (e) {
            notice.error(e, '岗位校验失败');
        }
    };
    const remove = (role: GovernanceRole) => setDraft({ title: '确认岗位删除', changes: { roleMutations: [{ mutation: 'DELETE', roleCode: role.roleCode }] }, rows: [{ label: '岗位名称', before: role.roleName, after: '删除（以链端制度约束为准）' }, { label: '岗位权限', before: role.permissions.map(permissionLabel).join('；'), after: '删除' }, { label: '岗位任职', before: assignmentSummary(state, role.termRequired, role.assignments), after: '清空' }] });
    const openEdit = (role: GovernanceRole, kind: 'attributes' | 'permissions') => {
        setTerm(role.termRequired); setSeats(role.seats); setEnabled(role.active);
        setPermissions(role.permissions.map(p => ({ ...p })));
        setAssignments(role.assignments.map(a => ({ personCid: a.personCid, start: dateFromDay(a.termStart), end: dateFromDay(a.termEnd) })));
        setEditing({ role, kind });
    };
    const finishEdit = () => {
        if (!editing) return;
        try {
            const role = editing.role;
            if (editing.kind === 'permissions') {
                if (!permissions.length) throw new Error('链上岗位权限不能为空');
                setDraft({ title: '确认岗位原生权限政策',
                    changes: { policy: { permissionChanges: [{ roleCode: role.roleCode, permissions }] } }, rows: [{ label: role.roleName, before: role.permissions.map(permissionLabel).join('；'), after: permissions.map(permissionLabel).join('；') }] });
            } else {
                if (!Number.isInteger(seats) || seats! < 1 || seats! > state.maxSeats) throw new Error('岗位席位无效');
                const targets = presidential ? role.assignments : assignmentRows(state, { termRequired: term, minAssignments: 0, maxAssignments: seats! }, assignments);
                if (!enabled && targets.length) throw new Error(presidential ? '该岗位仍有任职，请先由目标机构处理' : '停用岗位必须同案清空任职');
                setDraft({ title: presidential ? '确认岗位属性变更' : '确认岗位属性及任职变更', changes: { roleMutations: [{ mutation: 'CONFIGURE', roleCode: role.roleCode, seats, termRequired: term, active: enabled }], assignmentChanges: presidential ? undefined : [{ roleCode: role.roleCode, assignments: targets }] }, rows: [
                    { label: '席位', before: String(role.seats), after: String(seats) },
                    { label: '任期', before: role.termRequired ? '要求任期' : '无任期', after: term ? '要求任期' : '无任期' },
                    { label: '状态', before: role.active ? '启用' : '停用', after: enabled ? '启用' : '停用' },
                    ...(presidential ? [] : [{ label: '任职', before: assignmentSummary(state, role.termRequired, role.assignments), after: assignmentSummary(state, term, targets) }]),
                ] });
            }
            setEditing(null);
        } catch (error) { notice.error(error, '岗位校验失败'); }
    };
    if (roleSource === 'local' && props.auth.institutionCidNumber === props.cidNumber) {
        const back = <Button onClick={() => { setRoleSource('chain'); setLocalCreate(false); }}>查看链上岗位</Button>;
        if (props.frame) return <LocalRolesPanel auth={props.auth} createOnOpen={localCreate} frame={Frame} actions={back}/>;
        return <Space direction="vertical" style={{width:'100%'}}>
            {back}<LocalRolesPanel auth={props.auth} createOnOpen={localCreate}/>
        </Space>;
    }
    return <Frame title="链上岗位" actions={<Space wrap>
      {props.auth.institutionCidNumber === props.cidNumber && <Button onClick={() => setRoleSource('local')}>查看链下岗位</Button>}
      <Input.Search aria-label="搜索岗位名称" placeholder="搜索岗位名称" value={query} onChange={e => setQuery(e.target.value)} style={{ maxWidth: 360 }}/>
      <Button onClick={() => { setPermissionDetails(null); reload(); }}>刷新</Button>

      {own && state.configurationReview && <Button disabled={!writable} onClick={() => { setThreshold(state.governanceThreshold ?? undefined); setThresholdEditing(true); }}>治理阈值</Button>}
      <Button type="primary" disabled={!writable} onClick={() => {
          if (presidential) {
              setName(''); setTerm(false); setSeats(undefined); setPermissions([]); setAssignments([]); setStep(0); setCreating(true);
          } else setChoosingKind(true);
      }}>新增岗位</Button>
    </Space>}>
    <Table className="onstate-list-surface" rowKey="roleCode" pagination={false} tableLayout="fixed" scroll={{ x: 960 }} dataSource={state.roles.filter(r => r.roleName.includes(query))} columns={[
            { title: '岗位名称', dataIndex: 'roleName', width: 160 }, { title: '席位容量', dataIndex: 'seats', width: 88 }, { title: '岗位类型', width: 100, render: (_, r) => r.fixed ? '固定岗位' : '自定义' },
            { title: '权限摘要', render: (_, r) => <PermissionSummary role={r} onMore={() => setPermissionDetails(r)}/> },
            { title: '有效任职', width: 88, render: (_, r) => `${r.assignments.filter(a => a.effective).length} 人` },
            { title: '任期规则', width: 100, render: (_, r) => r.termRequired ? '有任期' : '无任期' },
            { title: '操作', width: 200, render: (_, r) => <Space><Button type="link" onClick={() => { setSelected(r); setMode('view'); }}>查看</Button>{(writable && writeReview) && !r.fixed && r.roleCode.startsWith('R_') && <><Button type="link" onClick={() => openEdit(r, 'attributes')}>配置</Button></>}{(writable && writeReview) && !r.fixed && r.roleCode.startsWith('R_') && <Button type="link" onClick={() => openEdit(r, 'permissions')}>权限</Button>}{writable && (r.active || presidential) && !r.fixed && <><Button type="link" onClick={() => { setSelected(r); setMode('rename'); setName(r.roleName); }}>改名</Button><Button type="link" danger onClick={() => remove(r)}>删除</Button></>}</Space> },
        ]}/>
    <Modal title="全部权限" open={!!permissionDetails} onCancel={() => setPermissionDetails(null)} zIndex={CID_MODAL_Z_INDEX.business}
      footer={<Button onClick={() => setPermissionDetails(null)}>关闭</Button>}>
      <Typography.Text strong>{permissionDetails?.roleName}</Typography.Text>
      {permissionDetails?.permissions.length ? <ol style={{ marginTop: 16, paddingLeft: 24 }}>
        {permissionDetails.permissions.map((permission, index) => <li key={index} style={{ padding: '4px 0', overflowWrap: 'anywhere' }}>{permissionLabel(permission)}</li>)}
      </ol> : <p>无业务权限</p>}
    </Modal>
    <Modal title="选择岗位类型" open={choosingKind} onCancel={() => setChoosingKind(false)} footer={null}>
      <Space>
        <Button onClick={() => {
            setChoosingKind(false); setName(''); setTerm(false); setSeats(undefined);
            setPermissions([]); setAssignments([]); setStep(0); setCreating(true);
        }}>链上岗位</Button>
        {writable && <Button onClick={() => {
            setChoosingKind(false); setLocalCreate(true); setRoleSource('local');
        }}>链下岗位</Button>}
      </Space>
    </Modal>
    <Modal cancelText="取消" title="创建岗位" open={creating} onCancel={() => setCreating(false)} width={820} zIndex={CID_MODAL_Z_INDEX.business} footer={<Space><Button onClick={() => setCreating(false)}>取消</Button><Button disabled={step === 0} onClick={() => setStep(step - 1)}>上一步</Button>{step < (presidential ? 1 : 2) ? <Button onClick={() => {
                    if (step === 0 && !name.trim()) {
                        notice.error(new Error('请填写岗位名称'));
                        return;
                    }
                    setStep(step + 1);
                }}>下一步</Button> : <Button type="primary" onClick={createDraft}>核对变更</Button>}</Space>}>
      <Steps size="small" current={step} items={[{ title: '基本信息' }, { title: '权限与任期' }, ...(presidential ? [] : [{ title: '可选初始任职' }])]}/>
      {step === 0 && <Form layout="vertical"><Form.Item label="岗位名称"><Input aria-label="新岗位名称" maxLength={128} value={name} onChange={e => setName(e.target.value)}/></Form.Item><Form.Item label="席位数量"><InputNumber aria-label="新岗位席位数量" min={1} max={state.maxSeats} precision={0} value={seats} onChange={v => setSeats(v ?? undefined)}/></Form.Item><Typography.Text type="secondary">岗位码由链端生成。</Typography.Text></Form>}
      {step === 1 && <Space direction="vertical" style={{ width: '100%', marginTop: 16 }}><Checkbox checked={term} onChange={e => setTerm(e.target.checked)}>要求任期</Checkbox>
        <PermissionEditor permissions={permissions} onChange={setPermissions} moduleTag={state.moduleTag}/>
      </Space>}
      {step === 2 && <AssignmentEditor state={state} termRequired={term} rows={assignments} onChange={setAssignments}/>}
    </Modal>
    <Modal cancelText="取消" open={!!selected} title={mode === 'view' ? '岗位详情' : '岗位改名'} onCancel={() => setSelected(null)} zIndex={CID_MODAL_Z_INDEX.business} onOk={() => {
            if (!selected)
                return;
            if (mode === 'view') {
                setSelected(null);
                return;
            }
            if (!name.trim()) {
                notice.error(new Error('请填写岗位名称'));
                return;
            }
            setDraft({ title: '确认岗位改名', changes: { roleMutations: [{ mutation: 'RENAME', roleCode: selected.roleCode, roleName: name.trim() }] }, rows: [{ label: '岗位名称', before: selected.roleName, after: name.trim() }] });
            setSelected(null);
        }} okText={mode === 'view' ? '关闭' : '核对变更'}>
      {mode === 'view' ? <><p>岗位码：{selected?.roleCode}</p><p>岗位名称：{selected?.roleName}</p><p>权限：{selected?.permissions.map(permissionLabel).join('；') || '无'}</p></> : <Input aria-label="新岗位名称" value={name} onChange={e => setName(e.target.value)} maxLength={128}/>}
    </Modal>
    <Modal cancelText="取消" open={!!editing} title={editing?.kind === 'permissions' ? '原生权限政策' : presidential ? '岗位属性' : '岗位属性及任职'} onCancel={() => setEditing(null)} onOk={finishEdit} okText="核对变更" width={820} zIndex={CID_MODAL_Z_INDEX.business}>
      {editing?.kind === 'permissions' ? <PermissionEditor permissions={permissions} onChange={setPermissions} moduleTag={state.moduleTag}/> : <Space direction="vertical" style={{ width: '100%' }}>
        <Form.Item label="目标席位"><InputNumber aria-label="目标席位" min={1} max={state.maxSeats} precision={0} value={seats} onChange={value => setSeats(value ?? undefined)}/></Form.Item>
        <Checkbox checked={term} onChange={event => setTerm(event.target.checked)}>要求任期</Checkbox>
        <Checkbox checked={enabled} onChange={event => setEnabled(event.target.checked)}>启用岗位</Checkbox>
        {!presidential && <>
          <AssignmentEditor state={state} termRequired={term} rows={assignments} onChange={setAssignments}/>
          <Button danger onClick={() => setAssignments([])}>清空本次目标任职</Button>
        </>}
      </Space>}
    </Modal>
    <Modal cancelText="取消" title="共同治理阈值" open={thresholdEditing} onCancel={() => setThresholdEditing(false)} zIndex={CID_MODAL_Z_INDEX.business} onOk={() => {
        if (!Number.isInteger(threshold) || threshold! < 2) { notice.error(new Error('共同阈值必须至少为2')); return; }
        setDraft({ title: '确认共同阈值政策', changes: { policy: { permissionChanges: [], threshold } }, rows: [{ label: '共同阈值', before: String(state.governanceThreshold), after: String(threshold) }] });
        setThresholdEditing(false);
    }} okText="核对变更"><InputNumber aria-label="共同阈值" min={2} precision={0} value={threshold} onChange={value => setThreshold(value ?? undefined)}/></Modal>

    <GovernanceReview auth={props.auth} state={state} draft={draft} onClose={() => setDraft(null)} onSubmitted={reload}/>
  </Frame>;
}

/** 创建与政策替换共用权限编辑器，链上权限由原生规则最终校验。 / Create a shared permission editor with policy replacement, and the on-chain permissions are finally verified by native rules. */
function PermissionEditor({ permissions, onChange, moduleTag }: { permissions: GovernancePermission[]; onChange: (values: GovernancePermission[]) => void; moduleTag: string }) {
    return <Space direction="vertical" style={{ width: '100%' }}>{permissions.map((p, index) => <Space key={index} wrap>
        <Input aria-label={`权限模块${index + 1}`} placeholder="业务模块标签" value={p.moduleTag} onChange={e => onChange(permissions.map((v, i) => i === index ? { ...v, moduleTag: e.target.value } : v))}/>
        <InputNumber aria-label={`业务动作${index + 1}`} min={0} precision={0} value={p.actionCode} onChange={value => onChange(permissions.map((v, i) => i === index ? { ...v, actionCode: value ?? 0 } : v))}/>
        <Select aria-label={`权限操作${index + 1}`} value={p.operation} onChange={value => onChange(permissions.map((v, i) => i === index ? { ...v, operation: value } : v))} options={[{ value: 'PROPOSE', label: '发起' }, { value: 'VOTE', label: '表决' }]}/>
        <Button danger onClick={() => onChange(permissions.filter((_, i) => i !== index))}>移除</Button>
    </Space>)}<Button onClick={() => onChange([...permissions, { moduleTag, actionCode: 3, operation: 'PROPOSE' }])}>添加岗位权限</Button></Space>;
}

// 法代始终对应唯一LR岗位，以人员CID任免，不编辑独立机构钱包。 / The legal representative always corresponds to the only LR position, appoints and dismisses according to personnel CID, and does not edit the wallet of independent institutions.


type RepresentativeProps = GovernanceViewProps & { institution?: Institution };

const detailCell: CSSProperties = {
  height: 40, boxSizing: 'border-box', padding: '8px 16px', fontSize: 14,
  lineHeight: '20px', verticalAlign: 'middle',
};

function RepresentativeValue({ value, cid = false }: { value: string; cid?: boolean }) {
  return <span title={value} style={{ display: 'block', height: 20, lineHeight: '20px', whiteSpace: 'nowrap', overflow: 'hidden', textOverflow: 'ellipsis' }}>
    {cid ? <IdentityCidText value={value} /> : value}
  </span>;
}

export function RepresentativeView(props: RepresentativeProps) { return <GovernanceTarget props={props} render={cid => <RepresentativePanel key={`${props.auth.accessToken}|${props.auth.personCid}|${props.auth.walletEpoch}|${props.auth.accountId}|${props.auth.institutionCidNumber}|${props.auth.roleCodes.join()}|${cid}`} {...props} cidNumber={cid}/>} />; }
function RepresentativePanel(props: RepresentativeProps) {
  const { state, error, loading, reload } = useGovernanceState(props);
  const [open, setOpen] = useState(false), [personCid, setPersonCid] = useState(''), [familyName, setFamilyName] = useState(''), [givenName, setGivenName] = useState('');
  const [draft, setDraft] = useState<GovernanceDraft | null>(null);
  const [photoInstitution, setPhotoInstitution] = useState<Institution | null>(null);
  const [photoError, setPhotoError] = useState(false);
  const [photoRevision, setPhotoRevision] = useState(0);
  const representativeCid = state?.representative?.personCid;
  useEffect(() => {
    setPhotoInstitution(null);
    setPhotoError(false);
    if (!representativeCid || props.institution) return;
    const controller = new AbortController();
    // 机构详情调用方复用已加载资料；独立工作台沿用原同源机构详情读取接口。
    adminRequest<InstitutionDetail>(`/api/institutions/${encodeURIComponent(props.cidNumber)}`, props.auth, { signal: controller.signal })
      .then(detail => { if (!controller.signal.aborted && detail.institution.cidNumber === props.cidNumber) setPhotoInstitution(detail.institution); })
      .catch(() => { if (!controller.signal.aborted) setPhotoError(true); });
    return () => controller.abort();
  }, [representativeCid, state?.blockHash, props.institution, props.cidNumber, props.auth.accessToken, photoRevision]);
  if (!state) return <GovernanceStatus loading={loading} error={error} reload={reload}/>;
  const role = state.roles.find(r => r.roleCode === state.legalRoleCode && r.active);
  const writable = role?.seats === 1 &&
      ((props.auth.institutionCode !== 'FRG' && props.auth.institutionCode !== 'CREG')
          || props.auth.institutionCidNumber === state.cidNumber || !!state.registryAppointment) &&
      appointmentRoles(props.auth, state).length > 0;
  const current = state.representative;
  const institution = props.institution ?? photoInstitution;
  const photo = current && institution?.cidNumber === props.cidNumber && institution.legalRepresentative?.cid_number === current.personCid
    ? institution : null;
  const propose = () => {
    try {
      // 更换只接受明确的目标人员，空输入不得走原解除载荷。
      const person = personCid.trim();
      if (!person) throw new Error('请输入新法定代表人身份CID号');
      const changes = representativeChanges(state, person, familyName, givenName);
      setDraft({ title: '确认更换法定代表人', changes, appointment: {kind:'representative', personCid:person, familyName:familyName.trim(), givenName:givenName.trim()}, rows: [
        { label: '法定代表人', before: current ? `${current.familyName}${current.givenName} · ${current.personCid}` : '空缺', after: `${familyName.trim()}${givenName.trim()} · ${person}` },
        { label: '唯一LR任职', before: role?.assignments.map(a => a.personCid).join('；') || '空缺', after: person },
      ] }); setOpen(false);
    } catch (failure) { notice.error(failure, '法定代表人变更校验失败'); }
  };
  return <Card title="法定代表人"
    extra={<Space><Button onClick={reload}>刷新</Button>{current && writable && <Button danger onClick={() => setDraft({
        title: '确认解除法定代表人任职', changes: {}, appointment: {kind:'representative'},
        rows:[{label:'法定代表人',before:current.personCid,after:'空缺'}]
    })}>解除任职</Button>}<Button type="primary" disabled={!writable} onClick={() => { setPersonCid(''); setFamilyName(''); setGivenName(''); setOpen(true); }}>{current ? '更换' : '设置'}</Button></Space>}>
    <style>{`.representative-details.ant-descriptions-bordered > .ant-descriptions-view > table { table-layout: fixed; } .representative-details .ant-descriptions-row { height: 40px; }`}</style>
    <div style={{ display: 'flex', flexWrap: 'wrap', gap: 24, alignItems: 'flex-start' }}>
      <div style={{ flexShrink: 0 }}>
        <LegalRepresentativePhoto auth={props.auth} path={photo?.photoPath} name={photo?.photoName}/>
        {photoError && <div style={{ maxWidth: 120, marginTop: 8, fontSize: 12 }}>照片资料读取失败<Button type="link" size="small" onClick={() => setPhotoRevision(value => value + 1)}>重试</Button></div>}
      </div>
      <Descriptions className="representative-details" column={1} size="small" bordered
        style={{ flex: '1 1 320px', minWidth: 0 }} styles={{ label: { ...detailCell, width: 120, minWidth: 120, maxWidth: 120 }, content: { ...detailCell, overflow: 'hidden' } }}>
        <Descriptions.Item label="姓名"><RepresentativeValue value={current ? `${current.familyName}${current.givenName}` : '暂无法定代表人'}/></Descriptions.Item>
        <Descriptions.Item label="身份CID号"><RepresentativeValue value={current?.personCid || '-'} cid/></Descriptions.Item>
      </Descriptions>
    </div>
    <Modal title="选择新的法定代表人" cancelText="取消" open={open} onCancel={() => setOpen(false)} onOk={propose} okText="核对变更" zIndex={CID_MODAL_Z_INDEX.business}>
      <IdentityCidInput aria-label="新法定代表人身份CID号" placeholder="完整人员CID" value={personCid} onChange={e => setPersonCid(e.target.value)}/>
      <Input aria-label="法定代表人姓" placeholder="姓" value={familyName} onChange={e => setFamilyName(e.target.value)} style={{ marginTop: 12 }}/>
      <Input aria-label="法定代表人名" placeholder="名" value={givenName} onChange={e => setGivenName(e.target.value)} style={{ marginTop: 12 }}/>
    </Modal>
    <GovernanceReview auth={props.auth} state={state} draft={draft} onClose={() => setDraft(null)} onSubmitted={reload}/>
  </Card>;
}
