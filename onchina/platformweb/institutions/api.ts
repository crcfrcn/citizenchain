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
  accountKind: 'main' | 'fee' | 'stake' | 'safety_fund' | 'he' | 'clearing' | 'federal_citizen_security_fund' | 'named';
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
  governanceMembers?: string[];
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
   * 不接受所属法人。规则单一源:后端 onchina/platform/institutions/subjects_unincorporated_org.rs。 / The affiliated legal person is not accepted. Rule single source: back-end onchina/platform/institutions/subjects_unincorporated_org.rs.
   */
  parentCidNumber?: string;
  privateType?: PrivateType;
  partnershipKind?: PartnershipKind;
}

export interface InstitutionCreatePayload {
  representativeFamilyName?: string;
  representativeGivenName?: string;
  representativePersonCid?: string;
  governanceMembers?: string[];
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
    governanceMembers: input.governanceMembers?.map((cid) => cid.trim()),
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
  fullName?: string | null;
  shortName?: string | null;
  fullNameZh?: string | null;
  shortNameZh?: string | null;
  fullNameEn?: string | null;
  shortNameEn?: string | null;
  /** 所属法人 cid_number(仅 F;传空串后端会拒) / Affiliated legal person cid_number (only F; the back-end of the empty string will be rejected) */
  parentCidNumber?: string;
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

/** 所属法人搜索参数。预过滤规则与后端 onchina/platform/institutions/subjects_unincorporated_org.rs 同源(三处同源缺一有绕过口)。 / The search parameters of the legal person to which it belongs. The pre-filtering rules are the same source as the back-end onchina/platform/institutions/subjects_unincorporated_org.rs (one of the three sources is missing and has a bypass). */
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
