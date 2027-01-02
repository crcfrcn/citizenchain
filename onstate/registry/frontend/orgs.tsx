import { DirectOperationDialogs, OperationModal } from '@citizenchain/onstate-platform/controls/modalStack';
// 注册局机构工作台，负责登记、详情、治理和机构资料。
import React from 'react';
import type { AdminAuth } from '@citizenchain/onstate-platform/authentication/types';
import { adminHeaders, adminRequest, ApiError } from '@citizenchain/onstate-platform/http';
import { passkeySubmitHeaders } from '@citizenchain/onstate-platform/authentication/security';
import { submitChainSign, useChainSign } from '@citizenchain/onstate-platform/qr/useChainSign';
import { claimRegistrationSeat, registrationNamePrefix, RegistrationSignerFields, RegistrationSignButton, SearchSuffix, WalletAddressInput } from '@citizenchain/onstate-platform/qr/ScanAccountModal';
import { CitizenSignatureModal } from '@citizenchain/onstate-platform/qr/CitizenSignatureModal';
import { IdentityCidInput } from '@citizenchain/onstate-platform/controls/IdentityCidInput';
import { IdentityCidText } from '@citizenchain/onstate-platform/codes/identityCid';
import { useEffect, useRef, useState, useMemo, useCallback, type ReactNode } from 'react';
import { Alert, Button, Descriptions, Form, Input, Select, Space, Spin, Typography, AutoComplete, Col, Row, Card, Tag, Table, Upload } from 'antd';
import { notice, normalizeNoticeText } from '@citizenchain/onstate-platform/controls/notice';
import { AccountList } from '@citizenchain/onstate-platform/accounts/AccountList';
import { InstitutionAccounts, InstitutionCitizenPay, InstitutionFundsPanel } from '@citizenchain/onstate-platform/accounts/AccountManageSection';
import { SearchOutlined, UploadOutlined, DownloadOutlined, DeleteOutlined } from '@ant-design/icons';
import type { EducationType, PartnershipKind, PrivateType, InstitutionDetail, InstitutionListRow, LegalRepresentativePhoto, PageResult, InstitutionCategory, Institution } from '@citizenchain/onstate-platform/institutions/api';
import { PRIVATE_TYPE_LABEL, PARTNERSHIP_KIND_LABEL, EDUCATION_TYPE_LABEL } from '@citizenchain/onstate-platform/institutions/labels';
import { RolesView } from '@citizenchain/onstate-platform/institutions/RolesView';
import { RepresentativeInformation } from '@citizenchain/onstate-platform/institutions/RepresentativeView';
import { InstitutionDetailNavLayout } from '@citizenchain/onstate-platform/workspace/DetailLayout';
import type { ColumnsType } from 'antd/es/table';
import { useInstitutionCodeLabels } from '@citizenchain/onstate-platform/institutions/institutionLabels';
import { DirectoryCard, DirectoryPager, DirectorySearch, directoryListStyle, useDirectoryCursor, useDirectorySize } from '@citizenchain/onstate-platform/controls/cardStyles';
import type { InstitutionCodeLabelMap } from '@citizenchain/onstate-platform/institutions/institutionLabels';
import { tryEncodeCc58 } from '@citizenchain/onstate-platform/codes/cc58';
import { CID_MODAL_Z_INDEX } from '@citizenchain/onstate-platform/controls/modalStack';
import { dateFromDay, GovernanceStatus, InstitutionGovernancePolicyContext, useGovernanceState, type InstitutionGovernancePolicy } from '@citizenchain/onstate-platform/institutions/governance';
import { onstateGovernancePolicy } from '@citizenchain/onstate-platform/institutions/onstatePolicy';
import type { UploadFile } from 'antd/es/upload/interface';
import { hasRegistryCommissionerRole, getCidMeta, finalizedDirectoryBlock, listCidCities, listCidTowns, loadCachedCidCities, registrationOffices, saveRegistrationDetails, setFinalizedDirectoryBlock, useScope, readRegistryCache, writeRegistryCache, type CidCityItem, type CidProvinceItem, type CidTownItem, type CidMetaResult } from './regions';
import { useAssignmentPage } from '@citizenchain/onstate-platform';
import { RegistryAppointments } from './appointments';
import type { PaginationProps } from 'antd';
import leftArrow from '../../../assets/icons/left.svg?url';
import rightArrow from '../../../assets/icons/right.svg?url';

const backArrow = <img src={leftArrow} width={12} height={12} alt="" aria-hidden="true" />;
// 双向翻页和跳页复用原按钮，只换方向图标。
const renderPage: PaginationProps['itemRender'] = (_page, type, button) => {
  if (!React.isValidElement(button)) return button;
  if (type === 'prev' || type === 'jump-prev') return React.cloneElement(button, undefined, backArrow);
  if (type === 'next' || type === 'jump-next') return React.cloneElement(button, undefined, <img src={rightArrow} width={16} height={16} alt="" aria-hidden="true" />);
  return button;
};


// ─── 请求 DTO ───────────────────────────────────────────────── / ─── Request DTO ────────────────────────────────────────

export interface CreateInstitutionInput {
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
   * 不接受所属法人。规则单一源:后端 onstate/registry/src/orgs.rs。 / The affiliated legal person is not accepted. Rule single source: back-end onstate/registry/src/orgs.rs.
   */
  parentCidNumber?: string;
  privateType?: PrivateType;
  partnershipKind?: PartnershipKind;
  initialSystemAdministrators?: string[];
  initialAccountAdministrators?: string[];
  representativeWallet?: string;
  administratorWallets?: string[];
  approvalExpiresAt?: number;
  approvalResponses?: string[];
  representativeApprovalResponse?: string;
  tradeName?: string;
  tradeArea?: string;
  tradeMode?: string;
  tradeProofId?: string;
}

export interface InstitutionCreatePayload {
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
  representativeWallet?: string;
  administratorWallets?: string[];
  approvalExpiresAt?: number;
  approvalResponses?: string[];
  representativeApprovalResponse?: string;
  tradeName?: string;
  tradeArea?: string;
  tradeMode?: string;
  tradeProofId?: string;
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
    representativeWallet: input.representativeWallet,
    administratorWallets: input.administratorWallets,
    approvalExpiresAt: input.approvalExpiresAt,
    approvalResponses: input.approvalResponses,
    representativeApprovalResponse: input.representativeApprovalResponse,
    tradeName: input.tradeName,
    tradeArea: input.tradeArea,
    tradeMode: input.tradeMode,
    tradeProofId: input.tradeProofId,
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

/** 所属法人搜索参数。预过滤规则与后端 onstate/registry/src/orgs.rs 同源(三处同源缺一有绕过口)。 / The search parameters of the legal person to which it belongs. The pre-filtering rules are the same source as the back-end onstate/registry/src/orgs.rs (one of the three sources is missing and has a bypass). */
export interface SearchParentsOptions {
  /** 非法人的机构代码:JY=教育分校,GT/GP=私权独立非法人,其它 F 由后端判定是否需挂靠 / Incorporated person's institutional code: JY = education branch, GT/GP = private independent unincorporated person, other F is determined by the back-end whether it needs to be relied on */
  fInstitution: string;
  /** 非法人落位省/市,用于地域预过滤(市级同市/省级同省/国家级不限) / Unincorporated people are located in provinces/cities, which are used for geographical pre-filtration (city-level and city/provincial-level and province/national-level unlimited) */
  provinceName: string;
  cityName: string;
  /** 限定父级属性:S=私权入口 / G=公权入口;不传=两者(详情页改挂) / Limited parent attributes: S = private rights entrance / G = public rights entrance; non-passing = both (details page change) */
  parentProperty?: 'S' | 'G';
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

// 机构代码中文映射已删除:改由后端 /api/node/cid/labels 单源下发(genesis/cid/code.rs)。 / The Chinese mapping of the institution code has been deleted: it is sent by the back-end /api/node/cid/labels single source (genesis/cid/code.rs).
// 消费方改用 `useInstitutionCodeLabels()`(见 node/frontend/on/orgs.tsx)。 / The consumer side uses `useInstitutionCodeLabels()` (see node/frontend/on/orgs.tsx).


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

// 教育机构码由主体属性、办学类型和教育级别派生。分校仍归为 UNIN。
export const EDUCATION_UNIVERSITY_TYPE: EducationType = 'UNIVERSITY';
type SchoolOperator = 'private' | 'church';

export function computeEducationInstitutionCode(
  subjectProperty: string,
  educationType: EducationType | undefined,
  schoolOperator: SchoolOperator = 'private',
): string {
  if (subjectProperty === 'F') return 'UNIN';
  const university = educationType === EDUCATION_UNIVERSITY_TYPE;
  if (subjectProperty !== 'S') return university ? 'GUN' : 'GSCH';
  if (schoolOperator === 'church') return university ? 'JUN' : 'JSCH';
  return university ? 'SUN' : 'SFSC';
}

// ── P1 盈利属性选项(单一来源,锁死场景取单项) ── / ── P1 Profit Attribute Option (Single Source, Locked Scene Single Item) ──
const P1_PROFIT: ChoiceItem = { value: '1', label: '盈利' };
const P1_NON_PROFIT: ChoiceItem = { value: '0', label: '非盈利' };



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
      // S 包含私立和教会学校，F 对应依附学校本部的分校。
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

export type NameField = 'fullName' | 'fullNameZh' | 'fullNameEn';

export function checkFullName(
  auth: AdminAuth,
  fullName: string,
  subjectProperty?: string,
  cityName?: string,
  field: NameField = 'fullName',
  signal?: AbortSignal,
  provinceName?: string,
  institution?: string,
): Promise<{ exists: boolean }> {
  const params = new URLSearchParams({ fullName, field });
  if (subjectProperty) params.set('subjectProperty', subjectProperty);
  if (cityName) params.set('cityName', cityName);
  if (provinceName) params.set('provinceName', provinceName);
  if (institution) params.set('institution', institution);
  return adminRequest(`/api/onstate/registry/institutions/check-cid-full-name?${params}`, auth, { signal });
}

export type RegistrationPerson = {
  cidNumber: string;
  familyName: string | null;
  givenName: string | null;
  payment?: { registryCid: string; recipient: string; principal: number; fee: number };
};

export function lookupRegistrationPerson(
  auth: AdminAuth,
  person: { wallet: string; administrator?: boolean; institution: string; provinceName: string; cityName: string; townName?: string; parentCidNumber?: string },
  signal: AbortSignal,
): Promise<RegistrationPerson> {
  const params = new URLSearchParams();
  for (const [key, value] of Object.entries(person)) {
    if (typeof value === "string" && value.trim()) params.set(key, value.trim());
    else if (value === true) params.set(key, "true");
  }
  return adminRequest(`/api/onstate/registry/institutions/registration/person?${params}`, auth, { signal });
}

// 详情页头的操作按钮沿用本机构资金权限和付款记录。
export function InstitutionOperations({ auth, cidNumber, canWrite }: {
  auth: AdminAuth; cidNumber: string; canWrite: boolean;
}) {
  const [modal, setModal] = useState<'unopened' | 'open' | 'closed'>('unopened');
  const open = modal === 'open';
  const own = auth.institutionCidNumber === cidNumber;
  if (!canWrite && !(own && auth.roleCodes.includes('ACCOUNT_ADMINISTRATOR'))) return null;
  return <DirectOperationDialogs.Provider value>
    <Button autoInsertSpace={false} onClick={() => setModal('open')}>操作</Button>
    {modal !== 'unopened' && <OperationModal open={open} title="操作" cancelText="关闭" width={1000} onCancel={() => setModal('closed')}>
      <InstitutionFundsPanel auth={auth} cidNumber={cidNumber} canWrite={canWrite} layout="governance" active={open}
        workbenchActions={own && <InstitutionCitizenPay auth={auth} transfer />} />
    </OperationModal>}
  </DirectOperationDialogs.Provider>;
}

// 提供机构登记共用表单，处理名称、属主及法定代表人输入。 / Provide the shared form for institutional registration, and process the input of the name, owner and legal representative.


// 机构新增弹窗共享表单(私权/公权/教育三入口共用)。 / Institutions add pop-up window sharing forms (private rights/public rights/education three entrances shared).
// 主体属性统一联动(与后端号码生成器/subjects/unincorporated_org 同源): / Unified linkage of main attributes (same source as the back-end number generator/subjects/unincorporated_org):
//   G → 盈利属性锁死非盈利;公权入口建公权机构(ZF/LF/SF/JC)、教育入口建公立学校(JY),全称必填 / G → Profit attributes lock non-profit; public power entrance to build public power institutions (ZF/LF/SF/JC), education entrance to build public schools (JY), full name required
//   S → 私权类型规则锁定 T2/P1;教育私立学校全称必填 / S → Private rights type rules pinned T2/P1; Education private school full name required
//   F → 个体经营/无限合伙是独立非法人;分校等从属非法人必须选择所属法人, / F → Self-employed/unlimited partnership is an independent and unincorporated person; subordinate illegal persons such as branches must choose the legal person to which they belong,
//       搜索范围由后端按地域规则预过滤(分校→本市学校本部;公权→本市市级/本省省级/国家级) / The search scope is pre-filtered by the back-end according to geographical rules (branch school → school headquarters in the city; public power → municipal level/provincial provincial level/national level)


interface FormValues {
  subjectProperty: string;
  p1: string;
  provinceName: string;
  cityName: string;
  townName?: string;
  institution: string;
  educationType?: EducationType;
  schoolOperator?: SchoolOperator;
  privateType?: PrivateType;
  partnershipKind?: PartnershipKind;
  /** 私权/教育机构/手动公权机构创建时必填全称。 / The full name is required when creating private rights/educational institutions/manual public rights institutions. */
  fullName?: string;
  /** 私权/教育机构/手动公权机构创建时必填简称。 / The abbreviation required when creating private rights/educational institutions/manual public rights institutions. */
  shortName?: string;
  fullNameZh?: string;
  shortNameZh?: string;
  fullNameEn?: string;
  shortNameEn?: string;
  /** 需挂靠的非法人必填;个体经营/无限合伙不接受所属法人。 / Non-legal persons who need to be relied on are required to fill in; self-employment/unlimited partnership do not accept affiliated legal persons. */
  parentCidNumber?: string;

}

type RegistrationRole = '法定代表人' | '系统管理员' | '账户管理员';
type RegistrationCard = { id: number; role: RegistrationRole; wallet: string; person?: RegistrationPerson; manualName?: string };
const registrationRoles = [
  { role: '法定代表人', minimum: 1, maximum: 1 },
  { role: '系统管理员', minimum: 2, maximum: 20 },
  { role: '账户管理员', minimum: 3, maximum: 99 },
] as const;

function initialRegistrationCards(): RegistrationCard[] {
  return registrationRoles.flatMap(({ role, minimum }) => Array.from({ length: minimum }, () => role))
    .map((role, id) => ({ id, role, wallet: '' }));
}

function RegistrationWalletCard({ card, lookupKey, disabled, read, onChange, actions, scopeReady, privateRegistration }: {
  card: RegistrationCard;
  lookupKey: string;
  disabled: boolean;
  read(wallet: string, administrator: boolean, signal: AbortSignal): Promise<RegistrationPerson>;
  onChange(card: RegistrationCard): boolean;
  actions?: ReactNode;
  scopeReady: boolean;
  privateRegistration: boolean;
}) {
  const revision = useRef(0);
  const scan = useRef<AbortController | undefined>(undefined);
  const verifiedScan = useRef<{ address: string; scope: string } | undefined>(undefined);
  const updateWallet = (wallet: string) => {
    ++revision.current;
    scan.current?.abort();
    verifiedScan.current = undefined;
    setError('');
    onChange({ id: card.id, role: card.role, wallet });
  };
  const [error, setError] = useState('');
  const current = useRef({ card, read, onChange });
  current.current = { card, read, onChange };
  const representative = card.role === '法定代表人';
  useEffect(() => () => { ++revision.current; scan.current?.abort(); }, [lookupKey, disabled]);
  async function scanWallet(address: string) {
    if (!scopeReady) {
      setError('登记辖区或所属法人资料缺失');
      return;
    }
    const version = ++revision.current;
    scan.current?.abort();
    const controller = new AbortController();
    scan.current = controller;
    setError('');
    try {
      const person = await current.current.read(address, !representative, controller.signal);
      if (version !== revision.current || controller.signal.aborted) return;
      if (!current.current.onChange({ id: card.id, role: card.role, wallet: address, person })) {
        setError('该人员已占用本岗位的其他席位');
        return;
      }
      verifiedScan.current = { address, scope: lookupKey };
    } catch (error) {
      if (version === revision.current && !controller.signal.aborted) setError(normalizeNoticeText(error, '人员身份查询失败'));
    }
  }
  useEffect(() => {
    const address = card.wallet.trim();
    if (!address || !scopeReady || (verifiedScan.current?.address === address && verifiedScan.current.scope === lookupKey)) return;
    setError('');
    const controller = new AbortController();
    const timer = setTimeout(() => {
      void current.current.read(address, !representative, controller.signal).then(person => {
        if (!controller.signal.aborted && current.current.card.wallet.trim() === address) {
          if (!current.current.onChange({ ...current.current.card, person })) {
            current.current.onChange({ id: card.id, role: card.role, wallet: '' });
            setError('该人员已占用本岗位的其他席位');
          }
        }
      }).catch(error => {
        if (!controller.signal.aborted) setError(normalizeNoticeText(error, '人员身份查询失败'));
      });
    }, 250);
    return () => { clearTimeout(timer); controller.abort(); };
  }, [card.wallet, lookupKey, representative, scopeReady]);

  const { familyName, givenName } = card.person ?? {};
  const chainName = privateRegistration && (!familyName || !givenName) ? '' : [familyName, givenName].join('');
  const readOnlyName = privateRegistration || representative || !card.person || !!chainName;
  return <Card size="small" style={{ marginBottom: 12 }}>
    <RegistrationSignerFields role={card.role} actions={actions}
      wallet={<div>签名钱包<WalletAddressInput label={card.role + '签名钱包'} value={card.wallet}
        disabled={disabled} onChange={updateWallet} onScan={address => void scanWallet(address)} /></div>}
      cid={<label>身份CID号<Input aria-label={card.role + '身份CID号'} readOnly value={card.person?.cidNumber ?? ''} /></label>}
      name={<label>姓名<Input aria-label={card.role + '姓名'} disabled={disabled}
        readOnly={readOnlyName} value={privateRegistration ? chainName : chainName || card.manualName || ''}
        onChange={readOnlyName ? undefined : event => onChange({ ...card, manualName: event.target.value })} /></label>} />
    {error && <Alert type="error" message={error} />}
  </Card>;
}

type NameCheck = { name: string; status: 'checking' | 'available' | 'duplicate' | 'error'; message?: string };
const FULL_NAME_FIELDS: NameField[] = ['fullName', 'fullNameZh', 'fullNameEn'];


type CreateInstitution = (
  auth: AdminAuth,
  input: CreateInstitutionInput,
) => Promise<CreateInstitutionOutput>;

type SearchParentInstitutions = (
  auth: AdminAuth,
  q: string,
  opts: SearchParentsOptions,
) => Promise<ParentInstitutionRow[]>;

export interface CreateInstitutionFormProps {
  auth: AdminAuth;
  category: CreateFormCategory;
  privateType?: PrivateType;
  open: boolean;
  lockedProvinceName: string | null;
  lockedCityName: string | null;
  checkFullName: typeof checkFullName;
  createInstitution: CreateInstitution;
  searchParentInstitutions: SearchParentInstitutions;
  onCancel: () => void;
  onCreated: (result: CreateInstitutionOutput) => void;
}

export const CreateInstitutionForm: React.FC<CreateInstitutionFormProps> = ({
  auth,
  category,
  privateType,
  open,
  lockedProvinceName,
  lockedCityName,
  checkFullName,
  createInstitution,
  searchParentInstitutions,
  onCancel,
  onCreated,
}) => {
  const locks = locksForCategory(category);
  const scope = useScope(auth);
  const [nationalProvinces, setNationalProvinces] = useState<string[]>([]);
  useEffect(() => {
    if (!open || !scope.nationwide || !scope.canWrite) return;
    let active = true;
    getCidMeta(auth)
      .then(meta => {
        if (active) setNationalProvinces((meta.allProvinces ?? meta.provinces).map(p => p.provinceName));
      })
      .catch(err => { if (active) notice.error(err, '行政区加载失败'); });
    return () => { active = false; };
  }, [open, auth, scope.nationwide, scope.canWrite]);
  const allowedProvinces = scope.canWrite ? (scope.nationwide ? nationalProvinces : scope.provinces) : [];
  const fixedProvinceName = lockedProvinceName && allowedProvinces.includes(lockedProvinceName)
    ? lockedProvinceName : allowedProvinces.length === 1 ? allowedProvinces[0] : null;
  const fixedCityName = fixedProvinceName ? scope.lockedCityName ?? lockedCityName : null;
  const [form] = Form.useForm<FormValues>();
  const { signChain, chainSignModal } = useChainSign('机构创建链交易签名');
  const [cities, setCities] = useState<CidCityItem[]>([]);
  const [towns, setTowns] = useState<CidTownItem[]>([]);
  const [citiesLoading, setCitiesLoading] = useState(false);
  const [townsLoading, setTownsLoading] = useState(false);
  const [submitting, setSubmitting] = useState(false);
  const [nameChecks, setNameChecks] = useState<Partial<Record<NameField, NameCheck>>>({});
  const [registrationCards, setRegistrationCards] = useState(initialRegistrationCards);
  const occupiedSeats = useRef(new Map<string, { role: string; cid: string }>());
  const nextRegistrationCard = useRef(6);
  const approvalRevision = useRef(0);
  const [tradeName, setTradeName] = useState('');
  const [tradeArea, setTradeArea] = useState('provinceCity');
  const [tradeMode, setTradeMode] = useState('unregistered');
  const [tradeProof, setTradeProof] = useState<{ id: string; fileName: string }>();
  const [tradeCheck, setTradeCheck] = useState<'checking' | 'protected' | 'available' | 'error'>();
  const [protectedTradeRoot, setProtectedTradeRoot] = useState<string>();
  const [uploadingTradeProof, setUploadingTradeProof] = useState(false);
  const tradeCheckRequest = useRef<AbortController | undefined>(undefined);
  const tradeUploadAttempt = useRef(0);
  const tradeFile = useRef<HTMLInputElement>(null);
  const [approvalExpiresAt, setApprovalExpiresAt] = useState<number>();
  const [approvalResponses, setApprovalResponses] = useState<Record<number, string>>({});
  const [approvalRequest, setApprovalRequest] = useState<{ id: number; role: RegistrationRole; index?: number; wire: string }>();
  const [generatingApproval, setGeneratingApproval] = useState(false);
  const nameRequests = useRef<Partial<Record<NameField, AbortController>>>({});

  const [currentSubjectProperty, setCurrentSubjectProperty] = useState<string>(
    locks.subjectPropertyChoices[0]?.value ?? '',
  );
  // 非法人(F)所属法人选择器状态:必须从搜索结果中选定真实父级 / Legal person (F) belongs to the legal person selector status: the real parent level must be selected from the search results
  const [selectedParent, setSelectedParent] = useState<ParentInstitutionRow | null>(null);
  const [parentOptions, setParentOptions] = useState<ParentInstitutionRow[]>([]);
  const [parentSearching, setParentSearching] = useState(false);

  const isPrivate = category === 'PRIVATE_INSTITUTION';
  const isGov = category === 'GOV_INSTITUTION';
  const isEducation = category === 'EDUCATION_FORM';
  const watchedPartnershipKind = Form.useWatch('partnershipKind', form) as PartnershipKind | undefined;
  const watchedEducationType = Form.useWatch('educationType', form) as EducationType | undefined;
  const watchedSchoolOperator = Form.useWatch('schoolOperator', form);
  const watchedInstitution = Form.useWatch('institution', form) as string | undefined;
  const watchedProvinceName = Form.useWatch('provinceName', form) as string | undefined;
  const watchedCityName = Form.useWatch('cityName', form) as string | undefined;
  const watchedTownName = Form.useWatch('townName', form) as string | undefined;
  const selectedProvinceName = fixedProvinceName
    ?? (watchedProvinceName && allowedProvinces.includes(watchedProvinceName) ? watchedProvinceName : undefined);
  const privateRule = isPrivate && privateType
    ? privateRuleFor(privateType, watchedPartnershipKind)
    : null;
  const isF = currentSubjectProperty === 'F';
  const requiresParent = isF && !isPrivate;
  const isPublic = !isPrivate && (currentSubjectProperty === 'G' || (isF && selectedParent?.subjectProperty === 'G'));
  const showEducationType = isEducation && !isF;
  const requiresTown = isGov && currentSubjectProperty === 'G' && (watchedInstitution ?? '').startsWith('T');

  // 机构创建阶段直接写入全称和简称,字段只允许 full_name/short_name。 / The full name and abbreviation are directly written in the institution creation stage, and only full_name/short_name is allowed in the field.
  const collectNameInModal = isPrivate || isEducation || isGov;
  const nameLabel = isEducation ? '学校全称' : '机构全称';
  const shortNameLabel = isEducation ? '学校简称' : '机构简称';
  const nameFields = [
    { full: 'fullName', short: 'shortName', fullLabel: nameLabel, shortLabel: shortNameLabel, max: 30 },
    { full: 'fullNameZh', short: 'shortNameZh', fullLabel: '中文全称', shortLabel: '中文简称', max: 128 },
    { full: 'fullNameEn', short: 'shortNameEn', fullLabel: '英文全称', shortLabel: '英文简称', max: 128 },
  ] as const;

  const subjectPropertyChoices = privateRule
    ? [{
        value: privateRule.subjectProperty,
        label: SUBJECT_PROPERTY_LABEL[privateRule.subjectProperty] ?? privateRule.subjectProperty,
      }]
    : locks.subjectPropertyChoices;
  const instChoices = useMemo(() => {
    if (privateRule && privateType !== 'ASSOCIATION') {
      return [{ value: privateRule.institution, label: PRIVATE_TYPE_LABEL[privateRule.privateType] }];
    }
    // 展示、钱包查询和提交共用主体属性、办学类型及教育级别派生的机构码。
    if (isEducation) {
      const code = computeEducationInstitutionCode(currentSubjectProperty, watchedEducationType, watchedSchoolOperator);
      return [{ value: code, label: EDUCATION_INSTITUTION_CODE_LABEL[code] ?? code }];
    }
    return institutionChoicesFor(category, currentSubjectProperty);
  }, [category, currentSubjectProperty, privateRule, isEducation, watchedEducationType, watchedSchoolOperator]);
  const visibleInstChoices = useMemo(() => {
    if (isGov && currentSubjectProperty === 'G' && lockedCityName === null) {
      const hasCityRegistry = instChoices.some((item) => item.value === 'CREG');
      return hasCityRegistry
        ? instChoices
        : [...instChoices, { value: 'CREG', label: '市注册局' }];
    }
    return instChoices.filter((item) => item.value !== 'CREG');
  }, [currentSubjectProperty, instChoices, isGov, lockedCityName]);
  const p1Locks = useMemo(() => {
    if (privateType === 'ASSOCIATION') {
      return {
        choices: [
          { value: '1', label: '盈利' },
          { value: '0', label: '非盈利' },
        ],
        value: undefined,
        locked: false,
      };
    }
    if (privateRule) {
      return {
        choices: [
          privateRule.p1 === '1'
            ? { value: '1', label: '盈利' }
            : { value: '0', label: '非盈利' },
        ],
        value: privateRule.p1,
        locked: true,
      };
    }
    return p1LocksForSubject(currentSubjectProperty, selectedParent);
  }, [currentSubjectProperty, selectedParent, privateRule, privateType]);

  const resetParentState = () => {
    setSelectedParent(null);
    setParentOptions([]);
  };

  useEffect(() => {
    if (!open) return;
    resetPersonChecks();
    const defaultPartnershipKind: PartnershipKind | undefined =
      privateType === 'PARTNERSHIP' ? 'GENERAL' : undefined;
    const defaultRule = privateType ? privateRuleFor(privateType, defaultPartnershipKind) : null;
    const defaultSubjectProperty = defaultRule?.subjectProperty ?? locks.subjectPropertyChoices[0]?.value ?? '';
    setCurrentSubjectProperty(defaultSubjectProperty);
    resetNameChecks();
    resetParentState();
    const defaultInstitution = defaultRule?.institution ?? institutionChoicesFor(category, defaultSubjectProperty)[0]?.value;
    const defaultEducationType = category === 'EDUCATION_FORM' && defaultSubjectProperty !== 'F'
      ? SCHOOL_EDUCATION_TYPE_OPTIONS[0]?.value as EducationType
      : undefined;
    const defaultCollectName = isPrivate || isEducation || isGov;
    form.setFieldsValue({
      subjectProperty: defaultSubjectProperty,
      p1: privateType === 'ASSOCIATION'
        ? undefined
        : defaultRule
          ? defaultRule.p1
          : p1LocksForSubject(defaultSubjectProperty, null).value,
      provinceName: fixedProvinceName ?? undefined,
      cityName: fixedCityName ?? undefined,
      townName: undefined,
      institution: defaultInstitution,
      educationType: defaultEducationType,
      schoolOperator: isEducation && defaultSubjectProperty === 'S' ? 'private' : undefined,
      privateType: privateType,
      partnershipKind: defaultPartnershipKind,
      fullName: defaultCollectName ? '' : undefined,
      shortName: defaultCollectName ? '' : undefined,
      fullNameZh: defaultCollectName ? '' : undefined,
      shortNameZh: defaultCollectName ? '' : undefined,
      fullNameEn: defaultCollectName ? '' : undefined,
      shortNameEn: defaultCollectName ? '' : undefined,

      parentCidNumber: undefined,
    });
    return () => {
      Object.values(nameRequests.current).forEach((request) => request.abort());
    };
  }, [open, category, privateType, fixedProvinceName, fixedCityName]);

  useEffect(() => {
    setCities([]);
    if (!open || !selectedProvinceName) {
      setCitiesLoading(false);
      return;
    }
    let cancelled = false;
    setCitiesLoading(true);
    loadCachedCidCities(auth, selectedProvinceName)
      .then((rows) => {
        if (!cancelled) setCities(rows.filter((c) => c.cityCode !== '000'));
      })
      .catch((err) => {
        if (!cancelled) {
          setCities([]);
          notice.error(err, '');
        }
      })
      .finally(() => {
        if (!cancelled) setCitiesLoading(false);
      });
    return () => {
      cancelled = true;
    };
  }, [open, selectedProvinceName, auth.accessToken]);

  useEffect(() => {
    if (!open || !requiresTown) {
      setTowns([]);
      form.setFieldsValue({ townName: undefined });
      return;
    }
    const provinceName = (watchedProvinceName ?? '').trim();
    const cityName = (watchedCityName ?? '').trim();
    const cityCode = cities.find((c) => c.cityName === cityName)?.cityCode;
    if (!provinceName || !cityCode) {
      setTowns([]);
      form.setFieldsValue({ townName: undefined });
      return;
    }
    let cancelled = false;
    setTownsLoading(true);
    listCidTowns(auth, provinceName, cityCode)
      .then((rows) => {
        if (!cancelled) setTowns(rows);
      })
      .catch((err) => {
        if (!cancelled) {
          setTowns([]);
          notice.error(err, '');
        }
      })
      .finally(() => {
        if (!cancelled) setTownsLoading(false);
      });
    return () => {
      cancelled = true;
    };
  }, [open, requiresTown, watchedProvinceName, watchedCityName, cities, auth.accessToken]);

  const onCityChange = () => {
    form.setFieldValue('townName', undefined);
    if (currentSubjectProperty === 'G') resetNameChecks();
    resetPersonChecks();
    if (isF && (selectedParent || parentOptions.length > 0)) {
      resetParentState();
      form.setFieldsValue({ parentCidNumber: undefined, p1: undefined });
    }
  };

  const onProvinceChange = () => {
    form.setFieldValue('cityName', undefined);
    setCities([]);
    onCityChange();
  };

  const onSubjectPropertyChange = (subjectProperty: string) => {
    setCurrentSubjectProperty(subjectProperty);
    resetPersonChecks();
    resetNameChecks();
    // 切主体属性必须重置所属法人与 p1(F 的 p1 是父级继承值,残留会提交旧值)。 / The main attribute must reset the legal person and p1 (P1 of F is the parent inheritance value, and the residue will submit the old value).
    resetParentState();
    const nextEducationType = isEducation && subjectProperty !== 'F'
      ? (form.getFieldValue('educationType') ?? SCHOOL_EDUCATION_TYPE_OPTIONS[0]?.value)
      : undefined;
    const schoolOperator = isEducation && subjectProperty === 'S' ? 'private' : undefined;
    const nextInstitution = isEducation
      ? computeEducationInstitutionCode(subjectProperty, nextEducationType, schoolOperator)
      : institutionChoicesFor(category, subjectProperty)[0]?.value;
    const collectName =
      isEducation || (isGov && subjectProperty === 'G');
    form.setFieldsValue({
      institution: nextInstitution,
      educationType: nextEducationType,
      schoolOperator,
      p1: p1LocksForSubject(subjectProperty, null).value,
      parentCidNumber: undefined,
      townName: undefined,
      fullName: collectName ? (form.getFieldValue('fullName') ?? '') : undefined,
    });
  };

  const updateEducationCode = (educationType: EducationType | undefined, schoolOperator: SchoolOperator | undefined) => {
    resetPersonChecks();
    resetNameChecks();
    form.setFieldValue('institution', computeEducationInstitutionCode(currentSubjectProperty, educationType, schoolOperator));
  };

  const onPartnershipKindChange = (kind: PartnershipKind) => {
    if (!privateType) return;
    const rule = privateRuleFor(privateType, kind);
    setCurrentSubjectProperty(rule.subjectProperty);
    resetNameChecks();
    resetPersonChecks();
    form.setFieldsValue({
      subjectProperty: rule.subjectProperty,
      p1: rule.p1,
      institution: rule.institution,
      partnershipKind: kind,
      parentCidNumber: undefined,
    });
    resetParentState();
  };

  // ── 所属法人搜索/选定(仅 F)──────────────────────────────── / ── Affiliated legal person search/selection (only F)──────────────────────────────

  const parentSearchOptions = (): SearchParentsOptions | null => {
    const provinceName = (form.getFieldValue('provinceName') ?? '').trim();
    const cityName = (form.getFieldValue('cityName') ?? '').trim();
    if (!provinceName || !cityName) {
      notice.warning('请先选择市,所属法人按落位省市过滤');
      return null;
    }
    return {
      fInstitution: (form.getFieldValue('institution') ?? '').trim(),
      provinceName:  provinceName,
      cityName:  cityName,
      // 公权入口只挂公法人;教育入口(分校)由后端按学校本部过滤。 / The entrance of public power is only a public legal person; the entrance of education (branch school) is filtered by the back end according to the school headquarters.
      parentProperty: isGov ? 'G' : undefined,
    };
  };

  const triggerParentSearch = async () => {
    const q = (form.getFieldValue('parentCidNumber') ?? '').trim();
    if (!q) {
      notice.warning('请先输入所属法人全称、简称或身份CID号关键字');
      return;
    }
    const opts = parentSearchOptions();
    if (!opts) return;
    setParentSearching(true);
    try {
      const rows = await searchParentInstitutions(auth, q, opts);
      setParentOptions(rows);
      if (rows.length === 0) {
        notice.info(isEducation ? '本市未找到可选的学校本部' : '未找到可选的所属法人');
      }
    } catch (err) {
      notice.error(err, '');
      setParentOptions([]);
    } finally {
      setParentSearching(false);
    }
  };

  const onParentSelect = (value: string) => {
    const row = parentOptions.find((r) => r.cidNumber === value);
    if (!row) return;
    setSelectedParent(row);
    resetPersonChecks();
    // 盈利属性附属于所属法人:选定父级即重算 p1(后端 unincorporated_org 同规则复核) / The profit attribute is attached to the legal person to which it belongs: select the parent level and recalculate p1 (back-end unincorporated_org and review with the same rules)
    form.setFieldsValue({ p1: inheritedP1(row.subjectProperty, row.p1) });
  };

  const onParentInputChange = (value: string) => {
    if (selectedParent && value !== selectedParent.cidNumber) {
      resetPersonChecks();
      setSelectedParent(null);
      form.setFieldsValue({ p1: undefined });
    }
  };

  const resetNameChecks = () => {
    Object.values(nameRequests.current).forEach((request) => request.abort());
    setNameChecks({});
  };

  const clearNameCheck = (field: NameField) => {
    nameRequests.current[field]?.abort();
    setNameChecks((checks) => ({ ...checks, [field]: undefined }));
  };

  const invalidateApprovals = () => {
    ++approvalRevision.current;
    setApprovalExpiresAt(undefined);
    setApprovalResponses({});
    setApprovalRequest(undefined);
  };

  useEffect(() => {
    if (!approvalExpiresAt || submitting) return;
    const timer = setTimeout(invalidateApprovals, Math.max(0, approvalExpiresAt * 1000 - Date.now()));
    return () => clearTimeout(timer);
  }, [approvalExpiresAt, submitting]);

  const resetPersonChecks = () => {
    invalidateApprovals();
    occupiedSeats.current.clear();
    setRegistrationCards(initialRegistrationCards());
  };

  const changeRegistrationCard = (card: RegistrationCard) => {
    if (!claimRegistrationSeat(occupiedSeats.current, String(card.id), card.role, card.person?.cidNumber)) return false;
    invalidateApprovals();
    setRegistrationCards(cards => cards.map(row => row.id === card.id ? card : row));
    return true;
  };

  const onCheckFullName = async (field: NameField) => {
    const name = (form.getFieldValue(field) ?? '').trim();
    const label = nameFields.find((item) => item.full === field)?.fullLabel ?? '机构名称';
    const city = currentSubjectProperty === 'G' ? (form.getFieldValue('cityName') ?? '').trim() : undefined;
    if (!name || city === '') {
      notice.warning(!name ? `请先输入${label}` : '请先选择所在市');
      return;
    }
    clearNameCheck(field);
    const request = new AbortController();
    nameRequests.current[field] = request;
    setNameChecks((checks) => ({ ...checks, [field]: { name, status: 'checking' } }));
    try {
      const { exists } = await checkFullName(auth, name, currentSubjectProperty, city, field, request.signal, form.getFieldValue('provinceName'), watchedInstitution);
      if (!request.signal.aborted) {
        setNameChecks((checks) => ({ ...checks, [field]: { name, status: exists ? 'duplicate' : 'available' } }));
      }
    } catch (error) {
      if (!request.signal.aborted) {
        setNameChecks((checks) => ({ ...checks, [field]: {
          name, status: 'error', message: error instanceof Error ? error.message : '名称查询失败',
        } }));
      }
    }
  };

  const usesTradeName = isPrivate || (isEducation && currentSubjectProperty === 'S')
    || (currentSubjectProperty === 'F' && selectedParent?.subjectProperty === 'S');
  const tradeAreaLabel = registrationNamePrefix(tradeArea, selectedProvinceName, watchedCityName);
  const tradeCode = isEducation ? computeEducationInstitutionCode(currentSubjectProperty, watchedEducationType, watchedSchoolOperator) : watchedInstitution;
  const tradeLabels = useInstitutionCodeLabels();
  const tradeKind = tradeCode ? (tradeLabels[tradeCode] ?? EDUCATION_INSTITUTION_CODE_LABEL[tradeCode] ?? tradeCode) : '';
  const fullTradeName = tradeName.trim() && selectedProvinceName && watchedCityName && tradeKind
    ? tradeAreaLabel + tradeName.trim() + tradeKind : '';

  useEffect(() => {
    if (open) return;
    tradeCheckRequest.current?.abort();
    ++tradeUploadAttempt.current;
    setTradeName('');
    setTradeArea('provinceCity');
    setTradeMode('unregistered');
    setTradeProof(undefined);
    setTradeCheck(undefined);
  }, [open]);

  const [tradeCheckError, setTradeCheckError] = useState('');
  async function checkTradeName() {
    tradeCheckRequest.current?.abort();
    const controller = new AbortController();
    tradeCheckRequest.current = controller;
    setTradeCheck('checking');
    setTradeCheckError('');
    try {
      const params = new URLSearchParams({ fullName: tradeName.trim(), checkTradeName: 'true' });
      const result = await adminRequest<{ exists: boolean; root?: string }>(
        '/api/onstate/registry/institutions/check-cid-full-name?' + params, auth, { signal: controller.signal },
      );
      if (!controller.signal.aborted) {
        setTradeCheck(result.exists ? 'protected' : 'available');
        setProtectedTradeRoot(result.root);
      }
    } catch (error) {
      if (!controller.signal.aborted) {
        const message = normalizeNoticeText(error, '商号查询失败，请稍后重试');
        setTradeCheckError(message === '当前链上版本尚不支持商号查询' ? message : '商号查询失败，请稍后重试');
        setTradeCheck('error');
      }
    }
  }

  async function submitTradeProof(data: FormData) {
    const attempt = ++tradeUploadAttempt.current;
    setUploadingTradeProof(true);
    setTradeProof(undefined);
    invalidateApprovals();
    try {
      const record = await adminRequest<{ id: string; fileName: string }>(
        '/api/onstate/registry/institutions/registration/trade-name-proof', auth,
        { method: 'POST', headers: await passkeySubmitHeaders(auth), body: data },
      );
      if (attempt === tradeUploadAttempt.current) setTradeProof(record);
    } catch (error) {
      if (attempt === tradeUploadAttempt.current) notice.error(error, '上传商标证书失败');
    } finally { setUploadingTradeProof(false); }
  }

  const registrationQuote = registrationCards.find(card => card.role === '法定代表人')?.person?.payment;
  const [occupiedPublicSlot, setOccupiedPublicSlot] = useState('');
  useEffect(() => {
    setOccupiedPublicSlot('');
    if (!open || currentSubjectProperty !== 'G' || isEducation ||
        !selectedProvinceName || !watchedCityName || !watchedInstitution ||
        (requiresTown && !watchedTownName)) return;
    const controller = new AbortController();
    const params = new URLSearchParams({
      checkSlot: 'true', fullName: '', provinceName: selectedProvinceName,
      cityName: watchedCityName, institution: watchedInstitution,
    });
    if (watchedTownName) params.set('townName', watchedTownName);
    void adminRequest<{ exists: boolean }>(
      `/api/onstate/registry/institutions/check-cid-full-name?${params}`, auth, { signal: controller.signal },
    ).then(result => {
      if (!controller.signal.aborted && result.exists) setOccupiedPublicSlot('本辖区已有该类型公权机构，请按非法人分支登记并选择上级法人');
    }).catch(() => {
      // 预查失败由钱包核验及提交时的服务端复核给出具体错误。
    });
    return () => controller.abort();
  }, [open, currentSubjectProperty, isEducation, selectedProvinceName, watchedCityName, watchedInstitution, watchedTownName, requiresTown, auth.accessToken]);

  const lookupKey = JSON.stringify([selectedProvinceName, watchedCityName, watchedTownName, watchedInstitution, watchedEducationType, selectedParent?.cidNumber]);
  function uploadTradeProof(file: File) {
    const data = new FormData();
    data.set('file', file);
    data.set('tradeName', tradeName.trim());
    return submitTradeProof(data);
  }

  const registrationScopeReady = Boolean(selectedProvinceName && watchedCityName && watchedInstitution
    && (!requiresTown || watchedTownName) && (!requiresParent || selectedParent));
  const readRegistrationWallet = async (wallet: string, administrator: boolean, signal: AbortSignal) => {
    const values = form.getFieldsValue();
    if (!values.provinceName || !values.cityName || !values.institution
      || (requiresTown && !values.townName) || (requiresParent && !selectedParent)) {
      throw new Error('登记辖区或所属法人资料缺失');
    }
    const institution = isEducation
      ? computeEducationInstitutionCode(values.subjectProperty.trim(), values.educationType, values.schoolOperator)
      : values.institution.trim();
    return lookupRegistrationPerson(auth, {
      wallet, administrator, institution, provinceName: values.provinceName, cityName: values.cityName,
      townName: requiresTown ? values.townName : undefined, parentCidNumber: selectedParent?.cidNumber,
    }, signal);
  };

  // ── 提交 ───────────────────────────────────────────────── / ── Submit ──────────────────────────────────────────

  const registrationDraft = (values: FormValues): CreateInstitutionInput | undefined => {
    if (occupiedPublicSlot) {
      notice.warning(occupiedPublicSlot);
      return;
    }
    if (!usesTradeName && collectNameInModal && FULL_NAME_FIELDS.some((field) =>
      nameChecks[field]?.status !== 'available' || nameChecks[field]?.name !== (values[field] ?? '').trim()
    )) {
      notice.warning('请完成机构全称、中文全称和英文全称查重');
      return;
    }
    if (usesTradeName && (!fullTradeName || (tradeMode === 'registered' ? !tradeProof
      : tradeCheck !== 'available'))) {
      notice.warning(tradeMode === 'registered' ? '请填写商号并上传商标证书' : '请先查询并确认非注册商号可用');
      return;
    }
    if (registrationCards.some(row => !row.person || !row.wallet.trim())) {
      notice.warning('请先核验全部任职人员的钱包');
      return;
    }
    if (requiresParent) {
      // 非法人必须从搜索结果中选定所属法人,手填未选定的不放行 / The legal person must select the legal person to which he belongs from the search results, and fill in the unselected ones by hand and will not be released.
      if (!selectedParent || selectedParent.cidNumber !== (values.parentCidNumber ?? '').trim()) {
        notice.warning('请从搜索结果中选择所属法人');
        return;
      }
    }
    const institutionCode = isEducation
      ? computeEducationInstitutionCode(values.subjectProperty.trim(), values.educationType, values.schoolOperator)
      : values.institution.trim();
    if (requiresTown && !(values.townName ?? '').trim()) {
      notice.warning('请选择镇');
      return;
    }
    const representative = registrationCards.find(row => row.role === '法定代表人')!;
    const system = registrationCards.filter(row => row.role === '系统管理员');
    const accounts = registrationCards.filter(row => row.role === '账户管理员');
    const admins = [...system, ...accounts];
    return {
        representativePersonCid: representative.person!.cidNumber,
        representativeWallet: representative.wallet.trim(),
        initialSystemAdministrators: system.map(row => row.person!.cidNumber),
        initialAccountAdministrators: accounts.map(row => row.person!.cidNumber),
        administratorWallets: admins.map(row => row.wallet.trim()),
        approvalExpiresAt,
        approvalResponses: admins.map(row => approvalResponses[row.id] ?? ''),
        representativeApprovalResponse: approvalResponses[representative.id],
        ...(usesTradeName ? { tradeName: tradeName.trim(), tradeArea, tradeMode, tradeProofId: tradeProof?.id } : {}),
        subjectProperty: values.subjectProperty.trim(),
        p1: values.p1?.trim(),
        provinceName: values.provinceName.trim(),
        cityName: values.cityName.trim(),
        townName: requiresTown ? (values.townName ?? '').trim() : undefined,
        institution: institutionCode,
        educationType: showEducationType ? values.educationType : undefined,
        fullName: collectNameInModal
          ? (values.fullName ?? '').trim()
          : undefined,
        shortName: collectNameInModal
          ? (values.shortName ?? '').trim()
          : undefined,
        fullNameZh: collectNameInModal ? (values.fullNameZh ?? '').trim() : undefined,
        shortNameZh: collectNameInModal ? (values.shortNameZh ?? '').trim() : undefined,
        fullNameEn: collectNameInModal ? (values.fullNameEn ?? '').trim() : undefined,
        shortNameEn: collectNameInModal ? (values.shortNameEn ?? '').trim() : undefined,
        parentCidNumber: requiresParent ? (values.parentCidNumber ?? '').trim() : undefined,
        privateType: isPrivate ? privateType : undefined,
        partnershipKind: isPrivate && privateType === 'PARTNERSHIP'
          ? values.partnershipKind
          : undefined,
    };
  };

  const registrationPath = isPrivate && privateType
    ? '/api/onstate/registry/private/' + privateType.toLowerCase()
    : '/api/onstate/registry/institutions/create';

  const beginApproval = async (card: RegistrationCard) => {
    if (generatingApproval || submitting) return;
    if (approvalExpiresAt && approvalExpiresAt * 1000 <= Date.now()) {
      invalidateApprovals();
      notice.warning('旧签名已过期，请重新生成签名请求');
      return;
    }
    const revision = approvalRevision.current;
    setGeneratingApproval(true);
    try {
      const values = await form.validateFields();
      const draft = registrationDraft(values);
      if (!draft || approvalRevision.current !== revision) return;
      const adminIds = registrationRoles.slice(1)
        .flatMap(({ role }) => registrationCards.filter(row => row.role === role).map(row => row.id));
      const index = card.role === '法定代表人' ? undefined : adminIds.indexOf(card.id);
      const reply = await adminRequest<{ signRequest: string; expiresAt: number }>(
        registrationPath, auth, {
          method: 'POST', headers: { 'content-type': 'application/json' },
          body: JSON.stringify({ ...buildInstitutionCreatePayload(draft), approvalIndex: index, approveRepresentative: index === undefined }),
        });
      if (approvalRevision.current !== revision) return;
      setApprovalExpiresAt(reply.expiresAt);
      setApprovalRequest({ id: card.id, index, role: card.role, wire: reply.signRequest });
    } catch (error) {
      if (error instanceof Error && approvalRevision.current === revision) notice.error(error, '生成签名请求失败');
    } finally {
      setGeneratingApproval(false);
    }
  };

  const acceptApproval = async (response: string) => {
    if (!approvalRequest || generatingApproval) return;
    const request = approvalRequest;
    const revision = approvalRevision.current;
    const draft = registrationDraft(form.getFieldsValue());
    if (!draft) return;
    setGeneratingApproval(true);
    try {
      await adminRequest<{ state: 'signed' }>(registrationPath, auth, {
        method: 'POST', headers: { 'content-type': 'application/json' },
        body: JSON.stringify({ ...buildInstitutionCreatePayload(draft), approvalIndex: request.index, approveRepresentative: request.index === undefined, approvalResponse: response }),
      });
      if (approvalRevision.current !== revision) return;
      setApprovalResponses(replies => ({ ...replies, [request.id]: response }));
      setApprovalRequest(undefined);
    } catch (error) {
      if (approvalRevision.current === revision) notice.error(error, request.role + '签名核验失败');
    } finally {
      setGeneratingApproval(false);
    }
  };

  const onSubmit = async (values: FormValues) => {
    const draft = registrationDraft(values);
    if (!draft) return;
    if (!draft.approvalExpiresAt || draft.approvalExpiresAt * 1000 <= Date.now() || draft.approvalResponses?.some(value => !value)) {
      notice.warning('请先完成所有系统管理员和账户管理员签名');
      if (draft.approvalExpiresAt && draft.approvalExpiresAt * 1000 <= Date.now()) invalidateApprovals();
      return;
    }
    if (!draft.representativeApprovalResponse) {
      notice.warning('请先完成法定代表人本人扫码签名');
      return;
    }
    setSubmitting(true);
    try {
      const result = await createInstitution(auth, draft);
      const signed = await signChain(result.requestId, result.institutionCreateSignRequest);
      await submitChainSign(
        auth,
        result.requestId,
        signed.accountId,
        signed.signature,
      );
      if (isPrivate && privateType) {
        notice.success(`${PRIVATE_TYPE_LABEL[privateType]}已提交链上交易:${result.cidNumber}`);
      } else if (isEducation) {
        notice.success(`学校机构已提交链上交易:${result.cidNumber}`);
      } else if (collectNameInModal) {
        notice.success(`公权机构已提交链上交易:${result.cidNumber}`);
      } else {
        notice.success(`身份CID号 已提交链上交易:${result.cidNumber}`);
      }
      onCreated(result);
    } catch (err) {
      const raw = err instanceof Error ? err.message : '';
      const duplicate = raw === '机构全称已被使用' ? 'fullName'
        : raw === '中文全称已被使用' ? 'fullNameZh'
          : raw === '英文全称已被使用' ? 'fullNameEn' : undefined;
      if (duplicate) {
        setNameChecks((checks) => ({ ...checks, [duplicate]: { name: (values[duplicate] ?? '').trim(), status: 'duplicate' } }));
      }
      notice.error(err, '创建机构失败');
    } finally {
      setSubmitting(false);
    }
  };

  const subjectPropertyDisabled = isPrivate || subjectPropertyChoices.length === 1;
  const instDisabled = visibleInstChoices.length === 1;
  return (
    <>
    <OperationModal directCancel
      title={
        <div style={{ textAlign: 'center', width: '100%' }}>
          {isPrivate && privateType ? `新增${PRIVATE_TYPE_LABEL[privateType]}` : locks.modalTitle}
        </div>
      }
      open={open}
      onCancel={onCancel}
      action={<Button
          key="submit"
          type="primary"
          loading={submitting}
          onClick={() => form.submit()}
        >
          确认登记
        </Button>}
        busy={submitting}
      width={960}
      destroyOnHidden
    >
      <Form form={form} layout="vertical" onFinish={onSubmit} onValuesChange={invalidateApprovals}>
        <Row gutter={16}>
          <Col xs={24} sm={8}>
            <Form.Item label="主体属性" name="subjectProperty" rules={[{ required: true }]}>
              <Select aria-label="主体属性" options={subjectPropertyChoices} disabled={subjectPropertyDisabled} onChange={onSubjectPropertyChange} />
            </Form.Item>
          </Col>
          <Col xs={24} sm={8}>
            <Form.Item
              label="盈利属性"
              name="p1"
              rules={[
                {
                  required: true,
                  message: isF ? '盈利属性继承所属法人,请先选择所属法人' : '请选择盈利属性',
                },
              ]}
            >
              <Select
                options={p1Locks.choices}
                disabled={p1Locks.locked}
                placeholder={isF ? '由所属法人决定' : undefined}
              />
            </Form.Item>
          </Col>
          <Col xs={24} sm={8}>
            <Form.Item label="机构" name="institution" rules={[{ required: true }]}>
              <Select
                options={visibleInstChoices}
                disabled={instDisabled}
                onChange={() => {
                  form.setFieldsValue({ townName: undefined });
                  resetPersonChecks();
                }}
              />
            </Form.Item>
          </Col>
          <Col xs={24} sm={8}>
            <Form.Item label="所在省" name="provinceName" rules={[{
              required: true,
              validator: async (_, provinceName) => {
                if (!allowedProvinces.includes(provinceName)) throw new Error('请选择所在省');
              },
            }]}>
              {fixedProvinceName ? <Input disabled /> : <Select
                disabled={allowedProvinces.length === 0}
                options={allowedProvinces.map(province => ({ label: province, value: province }))}
                placeholder="请选择省"
                onChange={onProvinceChange}
              />}
            </Form.Item>
          </Col>
          <Col xs={24} sm={8}>
            <Form.Item label="所在市" name="cityName" rules={[{ required: true, message: '请选择所在市' }]}>
              <Select
                loading={citiesLoading}
                disabled={!!fixedCityName || !selectedProvinceName || citiesLoading}
                options={cities.map((c) => ({ label: c.cityName, value: c.cityName }))}
                placeholder="请选择市"
                onChange={onCityChange}
              />
            </Form.Item>
          </Col>
          {usesTradeName && (
            <Col xs={24} sm={8}><Form.Item label="机构名称抬头">
              <Select value={tradeArea} options={[
                { value: 'provinceCity', label: '省＋市' }, { value: 'none', label: '无行政区' }, { value: 'province', label: '省' }, { value: 'city', label: '市' },
              ]} onChange={value => { setTradeArea(value); invalidateApprovals(); }} />
            </Form.Item></Col>
          )}
          {requiresTown && (
            <Col xs={24} sm={8}>
              <Form.Item label="镇" name="townName" rules={[{ required: true, message: '请选择镇' }]}>
                <Select
                  loading={townsLoading}
                  options={towns.map((t) => ({ label: t.townName, value: t.townName }))}
                  placeholder="请选择镇"
                  onChange={resetPersonChecks}
                />
              </Form.Item>
            </Col>
          )}
          {isPrivate && privateType === 'PARTNERSHIP' && (
            <Col xs={24} sm={8}>
              <Form.Item label="合伙类型" name="partnershipKind" rules={[{ required: true }]}>
                <Select
                  options={[
                    { value: 'GENERAL', label: '无限合伙' },
                    { value: 'LIMITED', label: '有限合伙' },
                  ]}
                  onChange={onPartnershipKindChange}
                />
              </Form.Item>
            </Col>
          )}
          {isEducation && currentSubjectProperty === 'S' && (
            <Col xs={24} sm={8}>
              <Form.Item label="办学类型" name="schoolOperator" rules={[{ required: true }]}>
                <Select
                  aria-label="办学类型"
                  options={[{ value: 'private', label: '私立' }, { value: 'church', label: '教会' }]}
                  onChange={value => updateEducationCode(form.getFieldValue('educationType'), value)}
                />
              </Form.Item>
            </Col>
          )}
          {showEducationType && (
            <Col xs={24} sm={8}>
              <Form.Item
                label="教育机构类型"
                name="educationType"
                rules={[{ required: true, message: '请选择教育机构类型' }]}
              >
                <Select
                  aria-label="教育机构类型"
                  options={SCHOOL_EDUCATION_TYPE_OPTIONS}
                  onChange={value => updateEducationCode(value, form.getFieldValue('schoolOperator'))}
                />
              </Form.Item>
            </Col>
          )}
        </Row>
        {requiresParent && (
          <Row gutter={16}>
            <Col xs={24} sm={8}>
              <Form.Item
                label={isEducation ? '所属法人(学校本部)' : '所属法人'}
                name="parentCidNumber"
                rules={[{ required: true, message: '请选择所属法人' }]}
              >
                <AutoComplete
                  filterOption={false}
                  options={parentOptions.map((row) => ({
                    value: row.cidNumber,
                    label: `${row.fullName}(${SUBJECT_PROPERTY_LABEL[row.subjectProperty] ?? row.subjectProperty}) ${row.provinceName}/${row.cityName}`,
                  }))}
                  onSelect={onParentSelect}
                  onChange={onParentInputChange}
                >
                  <IdentityCidInput
                    placeholder="输入所属法人全称、简称或身份CID号后点击搜索"
                    suffix={<SearchSuffix label="搜索所属法人" loading={parentSearching} onSearch={triggerParentSearch} />}
                  />
                </AutoComplete>
              </Form.Item>
            </Col>
            <Col xs={12} sm={8}>
              <Form.Item label="所属法人名称"><Input readOnly value={selectedParent?.fullName ?? ''} /></Form.Item>
            </Col>
            <Col xs={12} sm={8}>
              <Form.Item label="所属法人所在地">
                <Input readOnly value={selectedParent ? [selectedParent.provinceName, selectedParent.cityName].filter(Boolean).join(' / ') : ''} />
              </Form.Item>
            </Col>
          </Row>
        )}
        {!usesTradeName && collectNameInModal && nameFields.map(({ full, short, fullLabel, shortLabel, max }) => {
          const check = nameChecks[full];
          const message = check?.status === 'available' ? `${fullLabel}可用`
            : check?.status === 'duplicate' ? `${fullLabel}已被使用` : check?.message;
          const validation = { validator: async (_: unknown, value: string) => {
            if (new TextEncoder().encode(value?.trim() ?? '').length > 128) throw new Error('最多128字节');
          } };
          return (
            <Row gutter={16} key={full}>
              <Col xs={24} sm={12}>
                <Form.Item label={fullLabel} name={full}
                  rules={[{ required: true, whitespace: true, message: `请输入${fullLabel}` }, validation]}
                  validateStatus={check?.status === 'available' ? 'success'
                    : check?.status === 'duplicate' || check?.status === 'error' ? 'error' : undefined}
                  extra={message && <span aria-live="polite">{message}</span>}>
                  <Input maxLength={max} onChange={() => clearNameCheck(full)}
                    suffix={<SearchSuffix label={`检查${fullLabel}是否重名`}
                      loading={check?.status === 'checking'} onSearch={() => onCheckFullName(full)} />} />
                </Form.Item>
              </Col>
              <Col xs={24} sm={12}>
                <Form.Item label={shortLabel} name={short}
                  rules={[{ required: true, whitespace: true, message: `请输入${shortLabel}` }, validation]}>
                  <Input maxLength={max} />
                </Form.Item>
              </Col>
            </Row>
          );
        })}
        {usesTradeName && <Row gutter={16}>
          <Col xs={24} sm={{ flex: '136px' }}><Form.Item label="商号模式">
            <Select aria-label="商号模式" style={{ width: 120, maxWidth: '100%' }} value={tradeMode} options={[{ value: 'unregistered', label: '非注册商号' }, { value: 'registered', label: '注册商号' }]}
              onChange={value => {
                ++tradeUploadAttempt.current;
                setTradeMode(value);
                setTradeProof(undefined);
                invalidateApprovals();
              }} />
          </Form.Item></Col>
          <Col xs={24} sm={{ flex: '1 1 0' }} style={{ minWidth: 0 }}>
            <Form.Item label={<Space><span>商号</span><Typography.Text aria-live="polite"
              type={tradeCheck === 'error' || tradeCheck === 'protected' ? 'danger' : 'success'}>
              {tradeCheck === 'protected' && tradeMode === 'unregistered'
                ? `该商号受注册商号保护${protectedTradeRoot ? `（${protectedTradeRoot}）` : ''}，请按注册商号办理`
                : tradeCheck === 'error' ? tradeCheckError : tradeCheck === 'available' ? '商号可用' : ''}
            </Typography.Text></Space>}>
              <Space.Compact block>
                <Input aria-label="商号" value={tradeName} maxLength={96} onChange={event => {
                  tradeCheckRequest.current?.abort();
                  ++tradeUploadAttempt.current;
                  setTradeName(event.target.value);
                  setTradeCheck(undefined);
                  setTradeProof(undefined);
                  invalidateApprovals();
                }} suffix={<SearchSuffix label="查询商号" loading={tradeCheck === 'checking'} onSearch={() => void checkTradeName()} />} />
                {tradeMode === 'registered' && <Button loading={uploadingTradeProof} disabled={!tradeName.trim()}
                  style={{ paddingInline: 16 }} onClick={() => tradeFile.current?.click()}>上传商标证书</Button>}
              </Space.Compact>
              {tradeMode === 'registered' && <input ref={tradeFile} type="file" hidden accept="application/pdf,image/png,image/jpeg"
                onChange={event => {
                  const file = event.currentTarget.files?.[0];
                  event.currentTarget.value = '';
                  if (file) void uploadTradeProof(file);
                }} />}
              {tradeProof && <span role="status">已上传 {tradeProof.fileName}</span>}
            </Form.Item>
          </Col>
          <Col xs={24} sm={12}>
            <Form.Item label="机构全称"><Input readOnly value={fullTradeName} /></Form.Item>
          </Col>
        </Row>}
        {occupiedPublicSlot && <Alert type="warning" message={occupiedPublicSlot} />}
        {registrationQuote && <Typography.Paragraph>
          收款注册局：{registrationQuote.registryCid} · 公民付账户：{registrationQuote.recipient}<br />
          注册费 {(registrationQuote.principal / 100).toFixed(2)} 元，手续费 {(registrationQuote.fee / 100).toFixed(2)} 元，
          法定代表人钱包合计支付 {((registrationQuote.principal + registrationQuote.fee) / 100).toFixed(2)} 元
        </Typography.Paragraph>}
        {registrationRoles.map(({ role, minimum, maximum }) => {
          const cards = registrationCards.filter(card => card.role === role);
          return <section key={role} aria-label={role} style={{ marginTop: 16 }}>
            {minimum > 1 && <Typography.Title level={5}>{role}（{minimum}–{maximum} 名）</Typography.Title>}
            {cards.map(card => <RegistrationWalletCard key={card.id} card={card}
              privateRegistration={usesTradeName}
              lookupKey={lookupKey} disabled={submitting} read={readRegistrationWallet}
              onChange={changeRegistrationCard} scopeReady={registrationScopeReady} actions={<>
                <RegistrationSignButton disabled={!card.person || !registrationScopeReady || generatingApproval || submitting || Boolean(approvalResponses[card.id])}
                  onClick={() => void beginApproval(card)} />
                {approvalResponses[card.id] && <Tag color="green">已回签</Tag>}
                {cards.length > minimum && <Button danger disabled={submitting} onClick={() => {
                  invalidateApprovals();
                  occupiedSeats.current.delete(String(card.id));
                  setRegistrationCards(rows => rows.filter(row => row.id !== card.id));
                }}>删除</Button>}
              </>}/>)}
            {minimum > 1 && <Button disabled={submitting || cards.length >= maximum} onClick={() => {
              invalidateApprovals();
              setRegistrationCards(rows => [...rows, { id: nextRegistrationCard.current++, role, wallet: '' }]);
            }}>添加{role}</Button>}
          </section>;
        })}
      </Form>
    </OperationModal>
    {approvalRequest && <CitizenSignatureModal open title={approvalRequest.role + '登记确认'} qrValue={approvalRequest.wire}
      onCancel={() => setApprovalRequest(undefined)} scannerLoading={generatingApproval} onDetected={acceptApproval} />}
    {chainSignModal}
    </>
  );
};

// 调用公权目录、机构登记及法定代表人资料接口。 / Call the public authority directory, institutional registration and legal representative information interface.


// 公权机构前端 API。市公安局已折叠为普通公权机构,与自动公权目录同走 gov 模块。 / Front-end API of public authorities. The Municipal Public Security Bureau has been folded into an ordinary public authority and goes to the gov module with the automatic public authority catalog.
// 手动新增两能力:公权机构(G,ZF/LF/SF/JC,排除储备体系自动目录代码)+ 公权下属非法人(F,挂公法人); / Manually add two capabilities: public authority (G, ZF/LF/SF/JC, excluding the automatic catalog code of the reserve system) + non-legal persons under public authority (F, hanging public legal person);
// JY 教育机构归 education 模块。 / JY educational institutions belong to the education module.


export interface ListOfficialInstitutionQuery {
  provinceName?: string;
  cityName?: string;
  q?: string;
  /** 机构码精确过滤(单源,如市注册局=CREG);省略=不过滤。 / Accurate filtering of institutional code (single source, such as municipal registry = CREG); omission = no filtering. */
  institutionCode?: string;
  cursor?: string | null;
  pageSize?: number;
}

export async function listOfficialInstitutions(
  auth: AdminAuth,
  query?: ListOfficialInstitutionQuery,
): Promise<PageResult<InstitutionListRow>> {
  const params = new URLSearchParams();
  if (query?.provinceName) params.set('provinceName', query.provinceName);
  if (query?.cityName) params.set('cityName', query.cityName);
  if (query?.q && query.q.trim()) params.set('q', query.q.trim());
  if (query?.institutionCode && query.institutionCode.trim())
    params.set('institutionCode', query.institutionCode.trim());
  if (query?.cursor) params.set('cursor', query.cursor);
  if (query?.pageSize) params.set('pageSize', String(query.pageSize));
  const qs = params.toString();
  return adminRequest<PageResult<InstitutionListRow>>(
    qs ? `/api/onstate/registry/institutions/gov?${qs}` : '/api/onstate/registry/institutions/gov',
    auth,
  );
}


// 创建公权机构只返回最终链交易签名请求；管理员使用签名钱包签名由表单统一处理一次。 / The creation of a public authority agency only returns the final chain transaction signature request; the administrator uses the signature wallet to sign and is processed once by the form.
export async function createInstitution(
  auth: AdminAuth,
  input: CreateInstitutionInput,
): Promise<CreateInstitutionOutput> {
  const payload = buildInstitutionCreatePayload(input);
  return adminRequest<CreateInstitutionOutput>('/api/onstate/registry/institutions/create', auth, {
    method: 'POST',
    headers: await passkeySubmitHeaders(auth, { 'content-type': 'application/json' }),
    body: JSON.stringify(payload),
  });
}

export async function uploadLegalRepresentativePhoto(
  auth: AdminAuth,
  file: File,
): Promise<LegalRepresentativePhoto> {
  const form = new FormData();
  form.append('file', file);
  return adminRequest<LegalRepresentativePhoto>(
    '/api/onstate/registry/institutions/legal-representative/photo',
    auth,
    {
      method: 'POST', headers: await passkeySubmitHeaders(auth),
      body: form,
    },
  );
}

// 所属法人搜索(公权入口 parentProperty=G → 本市市级/本省省级/国家级公法人)。 / Search for affiliated legal persons (public authority entrance parentProperty=G → municipal/provincial/national public legal person).
// 后端按 onstate/registry/src/orgs.rs 规则预过滤,前端不再兜底过滤。 / The backend prefilters according to onstate/registry/src/orgs.rs; the frontend no longer applies fallback filtering.
export async function searchParentInstitutions(
  auth: AdminAuth,
  q: string,
  opts: SearchParentsOptions,
): Promise<ParentInstitutionRow[]> {
  const params = new URLSearchParams({ q });
  params.set('fInstitution', opts.fInstitution);
  params.set('provinceName', opts.provinceName);
  params.set('cityName', opts.cityName);
  if (opts.parentProperty) params.set('parentProperty', opts.parentProperty);
  return adminRequest<ParentInstitutionRow[]>(
    `/api/onstate/registry/institutions/search-parents?${params.toString()}`,
    auth,
  );
}

type ChainInstitutionRole = {
  roleCode: string;
  roleName: string;
  termRequired: boolean;
  seats: number;
  active: boolean;
  assignments: {
    personCid: string;
    termStart: number;
    termEnd: number;
    active: boolean;
    effective: boolean;
    sourceLabel: string;
  }[];
};

type ChainInstitutionDetail = {
  blockHash: string;
  blockNumber: number;
  representative: { familyName: string; givenName: string; personCid: string } | null;
  roles: ChainInstitutionRole[];
  accounts: InstitutionDetail['accounts'];
};

type RegistryInstitutionDetail = InstitutionDetail | {
  publicInstitution: InstitutionListRow;
  chainDetail?: ChainInstitutionDetail;
  chainRegistration?: { provinceCode: string; cityCode: string; structuredTradeName: boolean };
};

export async function getInstitution(
  auth: AdminAuth,
  cidNumber: string,
): Promise<RegistryInstitutionDetail> {
  return adminRequest<RegistryInstitutionDetail>(
    `/api/onstate/registry/institutions/list?detailCid=${encodeURIComponent(cidNumber)}`,
    auth,
  );
}

/**
 * 联邦注册局机构详情(只读,绕过 scope)。 / Institutional details of the Federal Registry (read-only, bypass scope).
 * 联邦注册局是全国唯一机构(位于中枢省),其它联邦注册局管理员被普通 getInstitution 的 scope 拦截, / The Federal Registry is the only institution in the country (located in the central province). Other Federal Registry administrators are intercepted by the scope of ordinary getInstitution.
 * 故走专用只读接口。返回结构与 getInstitution 完全一致。 / Therefore, the dedicated read-only interface is used. The return structure is exactly the same as getInstitution.
 */
export async function getFederalRegistry(
  auth: AdminAuth,
): Promise<InstitutionDetail> {
  return adminRequest<InstitutionDetail>(
    '/api/onstate/registry/institutions/federal-registry',
    auth,
  );
}

// 提供公法人及公权下属非法人机构的登记表单。 / Provide the registration form of public legal persons and non-incorporated institutions under public rights.


interface Props {
  auth: AdminAuth;
  open: boolean;
  lockedProvinceName: string | null;
  lockedCityName: string | null;
  onCancel: () => void;
  onCreated: (result: CreateInstitutionOutput) => void;
}

export const GovCreateModal: React.FC<Props> = (props) => (
  <CreateInstitutionForm
    {...props}
    category="GOV_INSTITUTION"
    checkFullName={checkFullName}
    createInstitution={createInstitution}
    searchParentInstitutions={searchParentInstitutions}
  />
);

// 调用私权机构查名、登记、列表及法定代表人照片接口。 / Call the interface of private authority to check the name, register, list and photo of the legal representative.


// 私权机构分类共用的登记、名称核对、法定代表人照片和详情接口。


export type {
  Institution,
  InstitutionCategory,
  InstitutionDetail,
  InstitutionListRow,
  LegalRepresentativePhoto,
  PageResult,
} from '@citizenchain/onstate-platform/institutions/api';


// 创建私权机构只返回最终链交易签名请求；管理员使用签名钱包签名由表单统一处理一次。 / The creation of a private authority only returns the final chain transaction signature request; the administrator uses the signature wallet to sign and be processed by the form once.
export async function createPrivateInstitution(
  auth: AdminAuth,
  routeSegment: string,
  input: CreateInstitutionInput,
): Promise<CreateInstitutionOutput> {
  const payload = buildInstitutionCreatePayload(input);
  return adminRequest<CreateInstitutionOutput>(`/api/onstate/registry/private/${routeSegment}`, auth, {
    method: 'POST',
    headers: await passkeySubmitHeaders(auth, { 'content-type': 'application/json' }),
    body: JSON.stringify(payload),
  });
}

export async function uploadPrivateLegalRepresentativePhoto(
  auth: AdminAuth,
  file: File,
): Promise<LegalRepresentativePhoto> {
  const form = new FormData();
  form.append('file', file);
  return adminRequest<LegalRepresentativePhoto>(
    '/api/onstate/registry/institutions/legal-representative/photo',
    auth,
    {
      method: 'POST', headers: await passkeySubmitHeaders(auth),
      body: form,
    },
  );
}

export async function listPrivateInstitutions(
  auth: AdminAuth,
  routeSegment: string,
  query?: Omit<ListInstitutionsQuery, 'category'>,
): Promise<PageResult<InstitutionListRow>> {
  const params = new URLSearchParams();
  setFinalizedDirectoryBlock(auth, params);
  if (query?.privateType) params.set('privateType', query.privateType);
  if (query?.provinceName) params.set('provinceName', query.provinceName);
  if (query?.cityName) params.set('cityName', query.cityName);
  if (query?.q && query.q.trim()) params.set('q', query.q.trim());
  if (query?.cursor) params.set('cursor', query.cursor);
  if (query?.pageSize) params.set('pageSize', String(query.pageSize));
  return adminRequest<PageResult<InstitutionListRow>>(
    `/api/onstate/registry/private/${routeSegment}?${params.toString()}`,
    auth,
  );
}

// 所属法人搜索。后端按 onstate/registry/src/orgs.rs 规则预过滤 / Search for affiliated legal persons. Back-end pre-filter according to the onstate/registry/src/orgs.rs rules
// (分校→本市学校本部;其它 F→私法人全国 ∪ 公法人按层级地域),前端不再兜底过滤。 / (branch campuses use school headquarters in the same city; other F subjects use private legal entities nationwide or public legal entities within the scope of their administrative level). The frontend no longer applies fallback filtering.
export async function searchPrivateParentInstitutions(
  auth: AdminAuth,
  q: string,
  opts: SearchParentsOptions,
): Promise<ParentInstitutionRow[]> {
  const params = new URLSearchParams({ q });
  params.set('fInstitution', opts.fInstitution);
  params.set('provinceName', opts.provinceName);
  params.set('cityName', opts.cityName);
  if (opts.parentProperty) params.set('parentProperty', opts.parentProperty);
  return adminRequest<ParentInstitutionRow[]>(
    `/api/onstate/registry/institutions/search-parents?${params.toString()}`,
    auth,
  );
}

// 本地机构资料保存只消费一次Passkey，不创建冷签grant。 / Local institution data storage only consumes Passkey once, and does not create a cold signature grant.
export async function updateInstitution(
  auth: AdminAuth,
  cidNumber: string,
  input: UpdateInstitutionInput,
): Promise<Institution> {
  const headers = await passkeySubmitHeaders(auth, {
    'content-type': 'application/json',
  });
  return adminRequest<Institution>(
    `/api/onstate/registry/institutions/${encodeURIComponent(cidNumber)}`,
    auth,
    {
      method: 'PATCH',
      headers,
      body: JSON.stringify(input),
    },
  );
}

// 查询并展示机构操作审计记录及结构化详情。 / Query and display the audit records and structured details of the agency's operation.


// 机构操作记录共享组件。公权、注册局、教育和私权机构详情页统一复用。 / Institutional operation record sharing component. The details pages of public rights, registration bureaus, education and private rights institutions are reused uniformly.


type AuditLogEntry = {
  seq: number;
  action: string;
  actorAccountId: string;
  targetCid?: string | null;
  /** 结构化事实字段(后端 append_audit_log 只存事实);旧文本行/异常值回退 string / Structured fact field (back-end append_audit_log only saves facts); old text line/abnormal value backstring */
  detail: Record<string, unknown> | string;
  createdAt: string;
};

// 审计日志操作类型中文映射(代码不上前端)。 / Audit log operation type Chinese mapping (the code is not on the front-end).
// 单一来源 = 后端 append_audit_log 各调用点的 action 字面量; / Single source = back-end append_audit_log action literal of each call point;
// 后端新增 action 必须同步补这里,未知值回退显示原标识兜底。 / Add every new backend action here at the same time; unknown values fall back to displaying the original identifier.
const AUDIT_ACTION_LABEL: Record<string, string> = {
  CITIZEN_CREATE: '注册局录入公民',
  CITIZEN_BIND: '历史公民绑定',
  PUBLIC_IDENTITY_SEARCH: '公开身份查询',
  APP_VOTERS_COUNT: 'App 选民人数查询',
  APP_VOTE_CREDENTIAL: 'App 投票凭证签发',
  INSTITUTION_CREATE: '创建机构',
  INSTITUTION_UPDATE: '编辑机构详情',
  INSTITUTION_ACCOUNT_CREATE: '新建账户',
  INSTITUTION_ACCOUNT_DELETE: '删除账户',
  INSTITUTION_DOCUMENT_UPLOAD: '上传资料',
  INSTITUTION_DOCUMENT_DOWNLOAD: '下载资料',
  INSTITUTION_DOCUMENT_DELETE: '删除资料',
};

const CATEGORY_LABEL: Record<string, string> = {
  GOV_INSTITUTION: '公权机构',
  PRIVATE_INSTITUTION: '私权机构',
  EDUCATION_FORM: '教育机构',
};

// 审计详情"事实字段"的人话翻译(代码不上前端)。 / Human translation of the "fact field" of the audit details (the code is not on the front-end).
// 后端 detail 只存结构化事实(键小写蛇形,值为系统原值),展示翻译全在这里。 / The back-end detail only stores structured facts (the key is lowercase and the value is the original value of the system), and the display translation is all here.
const AUDIT_DETAIL_KEY_LABEL: Record<string, string> = {
  city: '市',
  institution: '机构',
  fullName: '机构全称',
  oldFullName: '原机构全称',
  newFullName: '新机构全称',
  subjectProperty: '主体属性',
  category: '机构分类',
  privateType: '私权类型',
  partnershipKind: '合伙类型',
  parentCidNumber: '所属法人',
  oldParentCidNumber: '原所属法人',
  familyName: '姓',
  givenName: '名',
  representativeCid: '法定代表人身份CID号',
  accountName: '账户名称',
  docId: '资料ID',
  fileName: '文件名',
  docType: '资料类型',
  fileSize: '文件大小',
  found: '查询命中',
  requestId: '请求ID',
  actorIp: '来源IP',
  eligibleTotal: '选民总数',
  mode: '绑定方式',
  cidNumber: '身份CID号',
  proposalId: '提案ID',
  eligible: '有选举权',
  year: '年度',
  batch: '批次',
  result: '结果',
  message: '说明',
  status: '状态',
  reason: '原因',
  updates: '更新条数',
  releases: '解除绑定数',
  unmatchedBindings: '未匹配绑定数',
  unmatchedReleases: '未匹配解除数',
};

// 枚举值翻译:按键名选择值映射。机构代码(institution)改由后端单源标签在运行期解析(见 formatAuditDetailValue)。 / Enumeration value translation: key name selection value mapping. The institution code is resolved by the back-end single-source label during the runtime (see formatAuditDetailValue).
const AUDIT_DETAIL_VALUE_LABEL: Record<string, Record<string, string>> = {
  subjectProperty: SUBJECT_PROPERTY_LABEL,
  category: CATEGORY_LABEL,
  privateType: PRIVATE_TYPE_LABEL as Record<string, string>,
  partnershipKind: PARTNERSHIP_KIND_LABEL as Record<string, string>,
  status: {
    PENDING: '待安装',
    USED: '已使用',
    ACTIVE: '已启用',
    DISABLED: '已禁用',
    REVOKED: '已吊销',
  },
  mode: { create: '新增绑定', replace: '更换绑定' },
  result: { SUCCESS: '成功', FAILED: '失败' },
};

function formatAuditDetailValue(
  key: string,
  value: unknown,
  institutionLabels: InstitutionCodeLabelMap,
): string | null {
  if (value === null || value === undefined || value === '') return null;
  if (typeof value === 'boolean') return value ? '是' : '否';
  const text = String(value);
  if (key === 'institution') return institutionLabels[text] ?? text;
  return AUDIT_DETAIL_VALUE_LABEL[key]?.[text] ?? text;
}

/** 结构化事实 → 人话(「市：锦程市；机构：政府」);旧文本行原样兜底。 / Convert structured facts into readable text, such as City: Jincheng City; Institution: Government; fall back to legacy text lines unchanged. */
function formatAuditDetail(
  detail: AuditLogEntry['detail'],
  institutionLabels: InstitutionCodeLabelMap,
): string {
  if (typeof detail === 'string') return detail;
  if (!detail || typeof detail !== 'object') return '';
  const parts: string[] = [];
  for (const [key, value] of Object.entries(detail)) {
    const text = formatAuditDetailValue(key, value, institutionLabels);
    if (text === null) continue;
    parts.push(`${AUDIT_DETAIL_KEY_LABEL[key] ?? key}：${text}`);
  }
  return parts.join('；');
}

interface OperationRecordsProps {
  auth: AdminAuth;
  cidNumber: string;
}

export const OperationRecords: React.FC<OperationRecordsProps> = ({ auth, cidNumber }) => {
  const [rows, setRows] = useState<AuditLogEntry[]>([]);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [retry, setRetry] = useState(0);
  const institutionLabels = useInstitutionCodeLabels();

  useEffect(() => {
    let cancelled = false;
    setLoading(true);
    setError(null);
    setRows([]);
    const params = new URLSearchParams({ targetCid: cidNumber, limit: '1000' });
    adminRequest<AuditLogEntry[]>(
      `/api/onstate/registry/audit-logs?${params.toString()}`,
      auth,
    )
      .then((next) => {
        if (!cancelled) setRows(next);
      })
      .catch((error) => {
        if (!cancelled) setError(normalizeNoticeText(error, '操作记录加载失败，请重试'));
      })
      .finally(() => {
        if (!cancelled) setLoading(false);
      });
    return () => {
      cancelled = true;
    };
  }, [auth.accessToken, cidNumber, retry]);

  return (
    <DirectoryCard title={loading || error ? '操作记录' : `操作记录(${rows.length})`}>
      {error ? <Alert type="error" showIcon message={error}
        action={<Button onClick={() => setRetry(value => value + 1)}>重试</Button>} /> : <Table<AuditLogEntry>
        className="onstate-list-surface" rowKey="seq"
        loading={loading}
        dataSource={rows}
        pagination={rows.length > 10 ? { pageSize: 10, itemRender: renderPage } : false}
        columns={[
          {
            title: '操作',
            dataIndex: 'action',
            width: 160,
            render: (v: string) => AUDIT_ACTION_LABEL[v] || v,
          },
          {
            title: '操作者账户',
            dataIndex: 'actorAccountId',
            width: 240,
            // 账户给人看时优先转 CC58;完整显示不截断,允许换行。 / When the account is shown to people, the priority is transferred to CC58; the complete display is not truncated, and line breaks are allowed.
            render: (v: string) => (
              <Typography.Text style={{ fontSize: 12, fontFamily: 'monospace', wordBreak: 'break-all' }}>
                {tryEncodeCc58(v) || v}
              </Typography.Text>
            ),
          },
          {
            title: '详情',
            dataIndex: 'detail',
            ellipsis: true,
            render: (v: AuditLogEntry['detail']) => <IdentityCidText value={formatAuditDetail(v, institutionLabels)} systemText />,
          },
          {
            title: '时间',
            dataIndex: 'createdAt',
            width: 170,
            render: (v: string) => new Date(v).toLocaleString('zh-CN'),
          },
        ]}
      />}
    </DirectoryCard>
  );
};

// 展示私权机构详情布局并提供基本资料编辑。 / Display the detailed layout of private institutions and provide basic information editing.


// 私权机构详情页布局 — 共享详情壳承载标题、左侧 tab 和右侧业务内容。 / Private organization details page layout - the shared detail shell carries the title, the left tab and the right business content.
//
// 机构信息共用三列线框表；只在需挂靠时编辑所属法人，法代资料显示在机构信息下方。
// 创建者角色中文映射(与列表页保持一致)。 / Chinese mapping of the creator role (consistent with the list page).
const CREATOR_INSTITUTION_LABEL: Record<string, string> = {
  FEDERAL_REGISTRY: '联邦注册局管理员',
  CITY_REGISTRY: '市注册局管理员',
};

interface PrivateDetailLayoutProps {
  auth: AdminAuth;
  chainDetail?: ChainInstitutionDetail;
  detail: InstitutionDetail;
  canWrite: boolean;
  loading: boolean;
  onReload: () => void;
  onBack?: () => void;
  backLabel?: string;
}

interface InfoFormValues {
  parentCidNumber?: string;
  provinceCode?: string;
  cityCode?: string;
  registrar?: 'FRG' | 'CREG';
  signer?: string;
  names?: string[];
  tradeName?: string;
}

function informationValue(value?: string | null, cid = false) {
  const text = value?.trim() || '-';
  return <span title={text} style={{ display: 'block', height: 20, lineHeight: '20px', whiteSpace: 'nowrap', overflow: 'hidden', textOverflow: 'ellipsis' }}>
    {cid ? <IdentityCidText value={text} /> : text}
  </span>;
}

// 所有机构先使用同一通用字段顺序，再追加实际适用的类型字段。
export function InstitutionInfoTable({ detail, parentName, showParent = false }: {
  detail: Omit<InstitutionDetail, 'institution' | 'accounts'> & { institution: InstitutionListRow }; parentName?: string; showParent?: boolean;
}) {
  const inst = detail.institution;
  const institutionLabels = useInstitutionCodeLabels();
  const creatorName = `${detail.creatorFamilyName ?? ''}${detail.creatorGivenName ?? ''}`;
  const creatorRole = detail.creatorInstitutionCode
    ? CREATOR_INSTITUTION_LABEL[detail.creatorInstitutionCode] ?? detail.creatorInstitutionCode : '';
  const creator = creatorName && creatorRole ? `${creatorName}（${creatorRole}）` : creatorName || creatorRole;
  const status = inst.status === 'ACTIVE' ? '正常' : inst.status === 'REVOKED' ? '已注销' : '-';
  const fields: [string, React.ReactNode][] = [
    ['机构全称', informationValue(inst.fullName)],
    ['机构简称', informationValue(inst.shortName)],
    ['机构码', informationValue([institutionLabels[inst.institutionCode], inst.institutionCode].filter(Boolean).join(' · '))],
    ['中文全称', informationValue(inst.fullNameZh)],
    ['中文简称', informationValue(inst.shortNameZh)],
    ['机构类别', informationValue(inst.category === 'GOV_INSTITUTION' ? '公权机构' : inst.category === 'PRIVATE_INSTITUTION' ? '私权机构' : undefined)],
    ['英文全称', informationValue(inst.fullNameEn)],
    ['英文简称', informationValue(inst.shortNameEn)],
    ['主体状态', <Tag color={inst.status === 'ACTIVE' ? 'green' : 'red'}>{status}</Tag>],
    ['身份CID号', informationValue(inst.cidNumber, true)],
    ['盈利属性', informationValue(inst.p1 === '0' ? '非盈利' : inst.p1 === '1' ? '盈利' : undefined)],
    ['辖区', informationValue([inst.provinceName, inst.cityName, inst.townName].filter(Boolean).join(' / '))],
    ['创建时间', informationValue(inst.createdAt ? new Date(inst.createdAt).toLocaleString('zh-CN') : undefined)],
    ['创建用户', informationValue(creator)],
  ];
  if (inst.educationType) fields.push(['教育分类', informationValue(EDUCATION_TYPE_LABEL[inst.educationType] || inst.educationType)]);
  if (inst.privateType) fields.push(['私权类型', informationValue(PRIVATE_TYPE_LABEL[inst.privateType] || inst.privateType)]);
  if (inst.hasLegalPersonality != null) fields.push(['法人资格', informationValue(inst.hasLegalPersonality ? '有法人资格' : '无法人资格')]);
  if (inst.partnershipKind) fields.push(['合伙类型', informationValue(PARTNERSHIP_KIND_LABEL[inst.partnershipKind] || inst.partnershipKind)]);
  if (showParent) fields.push(['所属法人名称', informationValue(parentName)], ['所属法人CID', informationValue(inst.parentCidNumber, true)]);
  return <Descriptions className="institution-information" bordered column={3} layout="horizontal" styles={{ content: { overflowWrap: 'anywhere' } }}>
    {fields.map(([label, value]) => <Descriptions.Item key={label} label={label}>{value}</Descriptions.Item>)}
  </Descriptions>;
}

const registrationNames = [
  ['fullName', '全称'], ['shortName', '简称'], ['fullNameZh', '中文全称'], ['shortNameZh', '中文简称'],
  ['fullNameEn', '英文全称'], ['shortNameEn', '英文简称'],
] as const;

function InstitutionNamesEditor({ auth, institution, structuredTradeName, onReload }: { auth: AdminAuth; institution: Institution; structuredTradeName?: boolean; onReload: () => void }) {
  const [names, setNames] = useState<string[]>();
  const [busy, setBusy] = useState(false);
  const { signChain, chainSignModal } = useChainSign('机构名称链交易签名');
  const submit = async () => {
    if (!names || names.some(name => !name.trim())) return;
    setBusy(true);
    try {
      const headers = await passkeySubmitHeaders(auth, { 'content-type': 'application/json' });
      const prepared = await adminRequest<{ requestId: string; signRequest: string }>(
        `/api/onstate/registry/institutions/${encodeURIComponent(institution.cidNumber)}/names/prepare`, auth,
        { method: 'POST', headers, body: JSON.stringify({ names: names.map(name => name.trim()) }) },
      );
      const signed = await signChain(prepared.requestId, prepared.signRequest);
      await submitChainSign(auth, prepared.requestId, signed.accountId, signed.signature);
      notice.success('机构名称修改已确认');
      setNames(undefined);
      onReload();
    } catch (error) {
      notice.error(error, '机构名称修改失败');
    } finally { setBusy(false); }
  };
  return <>
    <Button onClick={() => setNames(registrationNames.map(([field]) => institution[field] ?? ''))}>修改名称</Button>
    <OperationModal directCancel title="修改机构名称" open={!!names} onCancel={() => setNames(undefined)} onOk={() => void submit()}
      confirmLoading={busy}
      okText="签名提交" okButtonProps={{ disabled: !names || names.some(name => !name.trim()) }}>
      <Space direction="vertical" style={{ width: '100%' }}>
        {registrationNames.map(([field, label], index) => <label key={field}>{label}
          <Input value={names?.[index] ?? ''} aria-label={label} disabled={busy} readOnly={structuredTradeName && index % 2 === 0}
            onChange={event => setNames(old => old?.map((name, item) => item === index ? event.target.value : name))}/>
        </label>)}
      </Space>
    </OperationModal>
    {chainSignModal}
  </>;
}

export const PrivateDetailLayout: React.FC<PrivateDetailLayoutProps> = ({
  auth,
  chainDetail,
  detail,
  canWrite,
  loading,
  onReload,
  onBack,
  backLabel,
}) => {
  const inst = detail.institution;
  const accounts = detail.accounts;
  // ── 右板块:编辑/只读切换 ── / ── Right plate: edit/read-only switch ──
  const [editing, setEditing] = useState(false);
  const [form] = Form.useForm<InfoFormValues>();
  const [savingInfo, setSavingInfo] = useState(false);
  const { signChain, chainSignModal } = useChainSign('注册局链交易签名');
  const [provinces, setProvinces] = useState<CidProvinceItem[]>([]);
  const [cities, setCities] = useState<CidCityItem[]>([]);
  const provinceCode = Form.useWatch('provinceCode', form);
  const provinceName = provinces.find(item => item.provinceCode === provinceCode)?.provinceName;
  const editableRegistration = canWrite && detail.canUpdateNames;
  const currentRegistrar = auth.institutionCode === 'FRG' ? 'FRG' : 'CREG';

  useEffect(() => {
    if (!editing || !editableRegistration) return;
    let active = true;
    void getCidMeta(auth).then(meta => {
      if (active) setProvinces(meta.allProvinces.length ? meta.allProvinces : meta.provinces);
    }).catch(error => { if (active) notice.error(error, '行政区加载失败'); });
    return () => { active = false; };
  }, [auth, editing, editableRegistration]);

  useEffect(() => {
    setCities([]);
    if (!editing || !provinceName) return;
    const controller = new AbortController();
    void listCidCities(auth, provinceName, controller.signal).then(setCities).catch(error => {
      if (!controller.signal.aborted) notice.error(error, '注册市加载失败');
    });
    return () => controller.abort();
  }, [auth, editing, provinceName]);

  // 与后端requires_parent一致：仅UNIN挂靠，个体经营和无限合伙不显示所属法人。
  const requiresParent = !chainDetail && inst.institutionCode === 'UNIN';
  const needsCompletion = requiresParent && !inst.parentCidNumber;

  // ── 需挂靠非法人所属法人搜索 ── / ── Need to rely on the search of the legal person to which the unincorporated person belongs ──
  const [parentSearchOpts, setParentSearchOpts] = useState<ParentInstitutionRow[]>([]);
  const [parentSearching, setParentSearching] = useState(false);
  // 当前选中的法人(用于展示已选项全称;首次进入若 inst.parent_cid_number 有值,也要一次性拿到显示名) / The currently selected legal person (used to display the selected full name; if inst.parent_cid_number is valuable for the first time, you also need to get the display name at once)
  const [selectedParent, setSelectedParent] = useState<ParentInstitutionRow | null>(null);

  // detail 变更 → 需挂靠的非法人若有 parent_cid_number,则拉一次展示全称。 / Detail change → If the non-legal person to be dependent has parent_cid_number, pull it once to display the full name.
  useEffect(() => {
    if (!requiresParent || !inst.parentCidNumber) {
      setSelectedParent(null);
      return;
    }
    // 用 cid_number 自身作为查询词反查 full/short(传机构自身落位省市,既有挂靠必然满足地域规则) / Use cid_number itself as a query word to reverse full/short (the transmission institution itself is located in the province and city, and the existing dependency must meet the geographical rules)
    let cancelled = false;
    searchPrivateParentInstitutions(auth, inst.parentCidNumber, {
      fInstitution: inst.institutionCode,
      provinceName: inst.provinceName,
      cityName: inst.cityName,
    })
      .then((rows) => {
        if (cancelled) return;
        const hit = rows.find((r) => r.cidNumber === inst.parentCidNumber);
        setSelectedParent(hit ?? null);
      })
      .catch(() => {
        if (!cancelled) setSelectedParent(null);
      });
    return () => {
      cancelled = true;
    };
  }, [requiresParent, inst.parentCidNumber, auth.accessToken]);

  // 搜索(仅在用户点击搜索图标时触发,不自动 onSearch) / Search (only triggered when the user clicks on the search icon, not automatically onSearch)
  const onParentSearch = async (value: string) => {
    const q = value.trim();
    if (!q) {
      notice.warning('请先输入身份CID号、机构全称或机构简称');
      setParentSearchOpts([]);
      return;
    }
    setParentSearching(true);
    try {
      // 改挂与创建同源:后端按 onstate/registry/src/orgs.rs 地域规则预过滤候选父级 / Change and create the same source: back-end pre-filter candidate parent according to onstate/registry/src/orgs.rs geographical rules
      const rows = await searchPrivateParentInstitutions(auth, q, {
        fInstitution: inst.institutionCode,
        provinceName: inst.provinceName,
        cityName: inst.cityName,
      });
      setParentSearchOpts(rows);
      if (rows.length === 0) {
        notice.info('未找到匹配的法人机构');
      }
    } catch (err) {
      notice.error(err, '');
      setParentSearchOpts([]);
    } finally {
      setParentSearching(false);
    }
  };

  const triggerParentSearch = () => {
    if (parentSearching) return;
    const q = (form.getFieldValue('parentCidNumber') ?? '') as string;
    onParentSearch(q);
  };

  // 重读、编辑及取消只重置本页可编辑的所属法人，不携带法代和照片草稿。
  useEffect(() => {
    setEditing(false);
    form.setFieldsValue({ parentCidNumber: inst.parentCidNumber ?? undefined });
  }, [inst.cidNumber, inst.parentCidNumber]);

  const onClickEdit = () => {
    form.setFieldsValue({
      parentCidNumber: inst.parentCidNumber ?? undefined,
      provinceCode: inst.provinceCode || undefined,
      cityCode: inst.cityCode || undefined,
      registrar: currentRegistrar,
      signer: inst.legalRepresentative?.account_id ?? undefined,
      names: registrationNames.map(([key]) => inst[key] ?? ''),
      tradeName: undefined,
    });
    setEditing(true);
  };
  const onClickCancel = () => {
    setEditing(false);
    form.setFieldsValue({ parentCidNumber: inst.parentCidNumber ?? undefined });
  };

  const onSaveInfo = async (values: InfoFormValues) => {
    if (!canWrite) return;
    const parentCidNumber = values.parentCidNumber?.trim();
    const parentChanged = requiresParent && parentCidNumber !== (inst.parentCidNumber || undefined);
    const names = values.names?.map(name => name.trim());
    const registrationChanged = editableRegistration && (
      values.provinceCode !== (inst.provinceCode || undefined) || values.cityCode !== (inst.cityCode || undefined)
      || values.registrar !== currentRegistrar || !!values.tradeName?.trim()
      || names?.some((name, index) => name !== (inst[registrationNames[index][0]] ?? ''))
    );
    setSavingInfo(true);
    try {
      if (registrationChanged) {
        // 登记字段同笔上链；所属法人使用原独立档案操作。
        if (parentChanged) throw new Error('请分别保存所属法人和链上登记资料');
        if (!values.signer || !values.provinceCode || !values.cityCode) throw new Error('请选择注册地和签名钱包');
        const endpoint = `/api/onstate/registry/institutions/${encodeURIComponent(inst.cidNumber)}/names/prepare`;
        const registrarCidNumber = await saveRegistrationDetails(auth, endpoint, endpoint, {
          signer: values.signer, area: values.provinceCode + values.cityCode,
          federal: values.registrar === 'FRG', names, tradeName: values.tradeName?.trim() || undefined,
        }, signChain);
        // 原注册局在最终块后已无跨局详情权限，回到原列表触发重新查询。
        if (registrarCidNumber !== auth.institutionCidNumber) {
          notice.success('机构信息已保存');
          setEditing(false);
          onBack?.();
          return;
        }
      } else if (requiresParent && parentCidNumber) {
        await updateInstitution(auth, inst.cidNumber, { parentCidNumber });
      } else {
        setEditing(false);
        return;
      }
      notice.success('机构信息已保存');
      setEditing(false);
      onReload();
    } catch (err) {
      notice.error(err, '保存失败');
    } finally {
      setSavingInfo(false);
    }
  };

  const [clearingParent, setClearingParent] = useState(false);
  const titleText = inst.fullName || '(未设置全称)';
  const rightExtra = (editableRegistration || (canWrite && requiresParent)) ? (
    !editing ? (
      <Button type="primary" onClick={onClickEdit}>
        编辑
      </Button>
    ) : (
      <Space>
        <Button disabled={savingInfo} onClick={onClickCancel}>取消</Button>
        <Button
          type="primary"
          loading={savingInfo}
          onClick={() => form.submit()}
          style={{ backgroundColor: '#52c41a', borderColor: '#52c41a' }}
        >
          保存
        </Button>
      </Space>
    )
  ) : null;

  const governanceWritable = canWrite && registryGovernanceWritable(auth);
  const institutionInfoSection = (
    <DirectoryCard title="机构管理" actions={<Space>{rightExtra}
      {canWrite && !chainDetail && !requiresParent && inst.parentCidNumber && <Button onClick={() => setClearingParent(true)}>清除所属法人</Button>}
    </Space>}>
      <OperationModal directCancel open={clearingParent} title="清除所属法人" dismissible confirmLoading={savingInfo}
        onCancel={() => setClearingParent(false)} okButtonProps={{ danger: true }}
        onOk={async () => {
          setSavingInfo(true);
          try {
            await updateInstitution(auth, inst.cidNumber, { clearParent: true });
            setClearingParent(false);
            onReload();
          } catch (error) { notice.error(error, '清除所属法人失败'); }
          finally { setSavingInfo(false); }
        }}>
        <p>{titleText}</p>
      </OperationModal>
      <InstitutionInfoTable detail={detail} parentName={selectedParent?.fullName} showParent={requiresParent} />
      {needsCompletion && canWrite && !editing && <Alert type="warning" showIcon message="请完善所属法人" style={{ marginTop: 12 }} />}
      {editing && <Form<InfoFormValues> form={form} layout="vertical" onFinish={onSaveInfo}
        disabled={savingInfo} initialValues={{ parentCidNumber: inst.parentCidNumber ?? undefined }} style={{ marginTop: 16 }}>
        {editableRegistration && <>
          <Row gutter={16}>
            <Col span={8}><Form.Item label="注册省" name="provinceCode" rules={[{ required: true }]}>
              <Select options={provinces.map(item => ({ value: item.provinceCode, label: item.provinceName }))}
                onChange={() => form.setFieldValue('cityCode', undefined)} />
            </Form.Item></Col>
            <Col span={8}><Form.Item label="注册市" name="cityCode" rules={[{ required: true }]}>
              <Select disabled={!provinceName} options={cities.map(item => ({ value: item.cityCode, label: item.cityName }))} />
            </Form.Item></Col>
            <Col span={8}><Form.Item label="所属注册局" name="registrar" rules={[{ required: true }]}>
              <Select options={registrationOffices} />
            </Form.Item></Col>
          </Row>
          <Row gutter={16}>
            {registrationNames.map(([key, label], index) => (
              <Col key={key} span={8}><Form.Item label={label} name={['names', index]} rules={[{ required: true }]}>
                <Input aria-label={label} readOnly={detail.structuredTradeName && index % 2 === 0} />
              </Form.Item></Col>
            ))}
          </Row>
          {detail.structuredTradeName && <Form.Item label="新商号" name="tradeName"><Input /></Form.Item>}
          <Form.Item label="签名钱包" name="signer" rules={[{ required: true }]}>
            <Input placeholder="在任法定代表人或系统管理员的绑定钱包地址" />
          </Form.Item>
        </>}
                    {requiresParent && <Form.Item
                      label="所属法人"
                      name="parentCidNumber"
                      rules={[{ required: true, message: '请选择所属法人机构' }]}
	                      extra="输入身份CID号、机构全称或机构简称后点击右侧搜索图标,从下拉结果中选择;必须是私法人(S)或公法人(G)"
                    >
                      <AutoComplete
                        // 不提供 onSearch → 用户输入时不自动请求,仅点搜索图标触发 / No onSearch → No automatic request when the user enters, only click the search icon to trigger
                        filterOption={false}
                        notFoundContent={null}
                        options={parentSearchOpts.map((r) => ({
                          value: r.cidNumber,
                          label: (
                            <div>
                              <div style={{ fontWeight: 500 }}>{r.fullName}</div>
                              <div style={{ fontSize: 11, color: '#888' }}>
                                <IdentityCidText value={r.cidNumber} /> · {r.subjectProperty} · {r.provinceName}/{r.cityName}
                              </div>
                            </div>
                          ),
                        }))}
                      >
                        <IdentityCidInput
	                          placeholder="输入身份CID号、机构全称或机构简称后点击右侧搜索图标"
                          suffix={
                            <span
                              style={{
                                cursor: parentSearching ? 'default' : 'pointer',
                                color: parentSearching ? '#999' : '#1890ff',
                              }}
                              onClick={triggerParentSearch}
                              title="搜索法人机构"
                            >
                              {parentSearching ? <Spin size="small" /> : <SearchOutlined />}
                            </span>
                          }
                        />
                      </AutoComplete>
                    </Form.Item>}
      </Form>}
      {chainSignModal}
      {chainDetail
        ? <RepresentativeSection auth={auth} current={chainDetail.representative} />
        : <InstitutionRepresentative key={inst.cidNumber} auth={auth} institution={inst} />}
    </DirectoryCard>
  );

  if (chainDetail) return <RegistryPublicInstitution auth={auth} institution={inst}
    chainDetail={chainDetail} onBack={onBack} info={institutionInfoSection} />;

  return (
    <>
      <InstitutionDetailNavLayout
        backAction={onBack ? { label: backLabel ?? '返回列表', onClick: onBack } : undefined}
        title={titleText}
        subtitle={<IdentityCidText value={`身份CID号：${inst.cidNumber}`} />}
        headerExtra={<InstitutionOperations key={inst.cidNumber} auth={auth} cidNumber={inst.cidNumber} canWrite={governanceWritable} />}
        status={
          <Tag color={inst.status === 'ACTIVE' ? 'green' : 'red'}>
            {inst.status === 'ACTIVE' ? '正常' : '已注销'}
          </Tag>
        }
        items={[
          { key: 'info', label: '机构管理', content: institutionInfoSection },
          {key:'roles',label:'岗位管理',content:<DirectOperationDialogs.Provider value><RegistryGovernance><RolesView auth={auth} cidNumber={inst.cidNumber} canWrite={governanceWritable}/></RegistryGovernance></DirectOperationDialogs.Provider>},
          { key: 'assignments', label: '任职管理', content: <RegistryAppointments auth={auth} cidNumber={inst.cidNumber} shortName={inst.shortName} /> },
          { key: 'accounts', label: '账户管理', badge: accounts.length, content: <InstitutionAccounts auth={auth}
            cidNumber={inst.cidNumber} fullName={inst.fullName ?? ''} accounts={accounts} loading={loading} onReload={onReload} /> },
          { key: 'citizenpay', label: '公民付', content: <InstitutionCitizenPay auth={auth} cidNumber={inst.cidNumber} accounts={accounts} /> },
          {
            key: 'documents',
            label: '资料库',
            content: (
              <DocsLibrary
                auth={auth}
                cidNumber={inst.cidNumber}
                canWrite={canWrite}
              />
            ),
          },
          ...(hasRegistryCommissionerRole(auth) ? [{ key: 'operations', label: '操作记录', content: <OperationRecords auth={auth} cidNumber={inst.cidNumber} /> }] : []),
        ]}
      />
    </>
  );
};

// 展示公权机构详情及其账户和资料入口。 / Display the details of public authorities and their accounts and information entrances.


// 机构详情页(调度器)。各类机构统一使用左侧导航详情布局; / Agency details page (scheduler). All kinds of institutions uniformly use the detailed layout of the left navigation;
// 私权机构仍由 PrivateDetailLayout 承接本模块独有编辑逻辑。 / Private rights institutions are still undertaken by PrivateDetailLayout's unique editing logic of this module.

interface GovDetailPageProps {
  auth: AdminAuth;
  cidNumber: string;
  canWrite: boolean;
  canWriteGovernance?: boolean;
  /** 不传则隐藏返回按钮(注册局机构直接进详情、或联邦注册局无上一级时)。 / If it is not transmitted, the return button is hidden (when the registry directly enters the details, or when the Federal Registry has no upper level). */
  onBack?: () => void;
  /** 返回按钮文案,默认「返回列表」。 / Return button copy, default "back to list". */
  backLabel?: string;
  /**
   * 详情数据加载覆盖。不传则走默认 getInstitution(auth, cidNumber)(带 scope 校验)。 / Detailed data loading overlay. If you don't pass, go to the default getInstitution(auth, cidNumber) (with scope verification).
   * 联邦注册局走 scope-bypass 的 getFederalRegistry,通过此 prop 注入。 / The Federal Registry goes to the scope-bypass getFederalRegistry and injects through this prop.
   */
  loadDetail?: () => Promise<InstitutionDetail>;
  /** 初始机构详情分区。 / The initial institutional details subdivision. */
  initialActiveKey?: string;
  chainOnly?: boolean;
}

// 机构详情使用本地快照，办理资格在打开后重新取回。
const INSTITUTION_DETAIL_CACHE_ID = 'institution-detail';

function institutionDetailCacheKey(auth: AdminAuth, cidNumber: string): string {
  return [
    'cid:institution-detail',
    INSTITUTION_DETAIL_CACHE_ID,
    auth.accountId,
    auth.institutionCode,
    auth.institutionCidNumber,
    cidNumber,
  ].join(':');
}

function readCachedInstitutionDetail(key: string): InstitutionDetail | null {
  return readRegistryCache<InstitutionDetail>(key, INSTITUTION_DETAIL_CACHE_ID);
}

function writeCachedInstitutionDetail(key: string, detail: InstitutionDetail) {
  // 每次打开详情重新取得登记归属和经办资格。 / Obtain registrar authority again when opening an institution.
  writeRegistryCache(key, INSTITUTION_DETAIL_CACHE_ID, { ...detail, canUpdateNames: false });
}

function useRegistryInstitutionDetail(auth: AdminAuth, cid: string, chainOnly: boolean, loadDetail?: () => Promise<InstitutionDetail>) {
  const cacheKey = institutionDetailCacheKey(auth, cid);
  const key = chainOnly ? cacheKey + ':public' : cacheKey;
  const [state, setState] = useState<{
    key: string;
    result: RegistryInstitutionDetail | null;
    loading: boolean;
    error: string | null;
  }>(() => ({ key, result: chainOnly ? null : readCachedInstitutionDetail(cacheKey), loading: true, error: null }));
  const [revision, setRevision] = useState(0);
  const onReload = useCallback(() => setRevision(value => value + 1), []);

  useEffect(() => {
    let active = true;
    const cached = chainOnly ? null : readCachedInstitutionDetail(cacheKey);
    setState({ key, result: cached, loading: true, error: null });
    const pending = loadDetail ? loadDetail() : getInstitution(auth, cid);
    pending.then(result => {
      if (!active) return;
      if ('institution' in result) writeCachedInstitutionDetail(cacheKey, result);
      setState({ key, result, loading: false, error: null });
    }).catch(error => {
      if (!active) return;
      setState({ key, result: null, loading: false, error: normalizeNoticeText(error, '机构详情读取失败') });
    });
    return () => { active = false; };
  }, [auth.accessToken, cacheKey, chainOnly, cid, key, loadDetail, revision]);

  const current = state.key === key ? state : { result: null, loading: true, error: null };
  return { ...current, onReload };
}

function RegistryDetailError({ error, onBack, onReload }: {
  error: string; onBack?: () => void; onReload: () => void;
}) {
  return <Alert type="error" showIcon message={error} action={<Space>
    <Button onClick={onReload}>重试</Button>
    {onBack && <Button icon={backArrow} onClick={onBack}>返回列表</Button>}
  </Space>} />;
}

function RepresentativeSection({ auth, current, photo, children }: {
  auth: AdminAuth; current?: ChainInstitutionDetail['representative']; photo?: Institution | null; children?: ReactNode;
}) {
  return <section aria-label="法定代表人" style={{ marginTop: 24 }}>
    <h2 style={{ margin: '0 0 16px', fontSize: 16 }}>法定代表人</h2>
    {children ?? <RepresentativeInformation auth={auth} current={current} photo={photo} />}
  </section>;
}

function InstitutionRepresentative({ auth, institution }: { auth: AdminAuth; institution: Institution }) {
  const cidNumber = institution.cidNumber;
  const { state, error, loading, reload } = useGovernanceState({ auth, cidNumber });
  if (!state) {
    return <RepresentativeSection auth={auth}>
      <GovernanceStatus loading={loading} error={error} reload={reload} />
    </RepresentativeSection>;
  }
  // 照片须对应同一机构当前链上法定代表人。
  const current = state.representative;
  const photo = state.cidNumber === cidNumber && current && institution.legalRepresentative?.cid_number === current.personCid
    ? institution : null;
  return <RepresentativeSection auth={auth} current={current} photo={photo} />;
}

function AssignmentsTable({ roles }: { roles: ChainInstitutionRole[] }) {
  const assignments = roles.flatMap(role => role.assignments.map(assignment => ({
    ...assignment, roleCode: role.roleCode, roleName: role.roleName, termRequired: role.termRequired,
  })));
  const { start, end, pagination } = useAssignmentPage(assignments.length);
  return <>
  <Table pagination={false} size="small" dataSource={assignments.slice(start, end)} rowKey={row => row.roleCode + ':' + row.personCid}
    locale={{ emptyText: '链上暂无任职记录' }} columns={[
      { title: '岗位', dataIndex: 'roleName' },
      { title: '人员身份CID号', render: (_, row) => <IdentityCidText value={row.personCid} /> },
      { title: '任期开始', render: (_, row) => row.termRequired ? dateFromDay(row.termStart) || '—' : '无任期' },
      { title: '任期结束', render: (_, row) => row.termRequired ? dateFromDay(row.termEnd) || '—' : '无任期' },
      { title: '来源', dataIndex: 'sourceLabel' },
      { title: '状态', render: (_, row) => row.effective ? '有效' : row.active ? '未生效或已到期' : '已结束' },
    ]} />
  <DirectoryPager {...pagination} />
  </>;
}

function RegistryPublicInstitution({ auth, institution, chainDetail, onBack, info }: {
  auth: AdminAuth; institution: InstitutionListRow; chainDetail?: ChainInstitutionDetail; onBack?: () => void;
  info?: ReactNode;
}) {
  return <InstitutionDetailNavLayout
    backAction={onBack ? { label: '返回列表', onClick: onBack } : undefined}
    title={institution.fullName ?? institution.shortName ?? institution.cidNumber}
    subtitle={<IdentityCidText value={institution.cidNumber} />}
    items={[
      { key: 'info', label: '机构管理', content: info ?? <DirectoryCard title="机构管理">
        <InstitutionInfoTable detail={{ institution }} />
        {institution.registrarName && <Typography.Text>注册局：{institution.registrarName}</Typography.Text>}
        <RepresentativeSection auth={auth} current={chainDetail?.representative} />
      </DirectoryCard> },
      ...(chainDetail ? [
        { key: 'roles', label: '岗位管理', content: <Card title="岗位管理">
          <Table size="small" dataSource={chainDetail.roles} rowKey="roleCode"
            locale={{ emptyText: '链上暂无岗位' }} pagination={{ itemRender: renderPage }} columns={[
              { title: '岗位名称', align: 'center', dataIndex: 'roleName' },
              { title: '岗位代码', align: 'center', dataIndex: 'roleCode' },
              { title: '席位', align: 'center', dataIndex: 'seats', render: (value, row) => 'seatPending' in row && row.seatPending ? '待核对人口' : value },
              { title: '状态', align: 'center', render: (_, role) => role.active ? '启用' : '停用' },
            ]} />
        </Card> },
        { key: 'assignments', label: '任职管理', content: <DirectoryCard title="任职管理">
          <AssignmentsTable roles={chainDetail.roles} />
        </DirectoryCard> },
        { key: 'accounts', label: '账户管理', content: <AccountList title="账户管理" accounts={chainDetail.accounts}
          loading={false} canDelete={false} /> },
      ] : []),
    ]}
  />;
}

function RegistryChainDetail({ auth, result, canWrite, onReload, onBack }: {
  auth: AdminAuth;
  result: Extract<RegistryInstitutionDetail, { publicInstitution: InstitutionListRow }>;
  canWrite: boolean; onReload: () => void; onBack?: () => void;
}) {
  const { publicInstitution, chainDetail, chainRegistration } = result;
  if (chainDetail && chainRegistration) {
    const { provinceCode, cityCode, structuredTradeName } = chainRegistration;
    const institution = { ...publicInstitution, category: 'PRIVATE_INSTITUTION' as const,
      provinceCode, cityCode, createdAt: publicInstitution.createdAt ?? '' };
    return <PrivateDetailLayout auth={auth} detail={{
      institution, accounts: chainDetail.accounts, canUpdateNames: canWrite, structuredTradeName,
    }} chainDetail={chainDetail} canWrite={canWrite} loading={false} onReload={onReload} onBack={onBack} />;
  }
  return <RegistryPublicInstitution auth={auth} institution={publicInstitution} chainDetail={chainDetail} onBack={onBack} />;
}

const SUBJECT_STATUS_LABEL: Record<string, string> = { ACTIVE: '正常', REVOKED: '已注销' };

function registryGovernanceWritable(auth: AdminAuth): boolean {
  return (auth.institutionCode !== 'FRG' && auth.institutionCode !== 'CREG') || hasRegistryCommissionerRole(auth);
}

export const GovDetailPage: React.FC<GovDetailPageProps> = ({ auth, cidNumber, canWrite, canWriteGovernance = canWrite && registryGovernanceWritable(auth), onBack, backLabel, loadDetail, initialActiveKey, chainOnly = false }) => {
  const { result, loading, error, onReload: load } = useRegistryInstitutionDetail(auth, cidNumber, chainOnly, loadDetail);
  if (error) return <RegistryDetailError error={error} onBack={onBack} onReload={load} />;
  if (result && 'publicInstitution' in result) {
    return <RegistryChainDetail auth={auth} result={result} canWrite={canWrite} onReload={load} onBack={onBack} />;
  }
  const detail = result;
  const inst = detail?.institution;
  const accounts = detail?.accounts || [];
  const renderOfficialDetail = () => {
    if (!inst || !detail || inst.category === 'PRIVATE_INSTITUTION') return null;

    const governanceWritable = canWriteGovernance
      && !(auth.institutionCode === 'FRG' && inst.institutionCode === 'CREG');

    const institutionInfoSection = (
      <DirectoryCard title="机构管理"
        actions={(canWrite || canWriteGovernance) && detail.canUpdateNames && <InstitutionNamesEditor auth={auth} institution={inst} structuredTradeName={detail.structuredTradeName} onReload={load}/>}
      >
        <InstitutionInfoTable detail={detail} />
        <InstitutionRepresentative key={inst.cidNumber} auth={auth} institution={inst} />
      </DirectoryCard>
    );

    return (
      <>
        <InstitutionDetailNavLayout
          backAction={onBack ? { label: backLabel ?? '返回列表', onClick: onBack } : undefined}
          title={inst.fullName ?? inst.shortName ?? '(未设置全称)'}
          subtitle={<IdentityCidText value={`身份CID号：${inst.cidNumber}`} />}
          headerExtra={<InstitutionOperations key={inst.cidNumber} auth={auth} cidNumber={inst.cidNumber} canWrite={governanceWritable} />}
          status={
            <Tag color={inst.status === 'ACTIVE' ? 'green' : 'red'}>
              {SUBJECT_STATUS_LABEL[inst.status] || inst.status}
            </Tag>
          }
          items={[
            { key: 'info', label: '机构管理', content: institutionInfoSection },
            {key:'roles',label:'岗位管理',content:<DirectOperationDialogs.Provider value><RegistryGovernance><RolesView auth={auth} cidNumber={inst.cidNumber} canWrite={governanceWritable}/></RegistryGovernance></DirectOperationDialogs.Provider>},
            { key: 'assignments', label: '任职管理', content: <RegistryAppointments auth={auth} cidNumber={inst.cidNumber} shortName={inst.shortName} /> },
            { key: 'accounts', label: '账户管理', badge: accounts.length, content: <InstitutionAccounts auth={auth}
              cidNumber={inst.cidNumber} fullName={inst.fullName ?? ''} accounts={accounts} loading={loading} onReload={load} /> },
            { key: 'citizenpay', label: '公民付', content: <InstitutionCitizenPay auth={auth} cidNumber={inst.cidNumber} accounts={accounts} /> },
            {
              key: 'documents',
              label: '资料库',
              content: (
                <DocsLibrary
                  auth={auth}
                  cidNumber={inst.cidNumber}
                  canWrite={canWrite}
                />
              ),
            },
            ...(hasRegistryCommissionerRole(auth) ? [{ key: 'operations', label: '操作记录', content: <OperationRecords auth={auth} cidNumber={inst.cidNumber} /> }] : []),
          ]}
          initialActiveKey={initialActiveKey}
        />
      </>
    );
  };

  return (
    <div style={{ display: 'flex', flexDirection: 'column', minHeight: 0 }}>
      {loading && !inst && <Typography.Text type="secondary">加载中...</Typography.Text>}

      {inst && detail && (
        <>
          {/* ── 私权机构:保留独立编辑逻辑,接入共享左侧导航布局。 ── / ── Private authority: retain independent editing logic and access the shared left navigation layout. ── */}
          {inst.category === 'PRIVATE_INSTITUTION' ? (
            <PrivateDetailLayout
              auth={auth}
              detail={detail}
              canWrite={canWrite}
              loading={loading}
              onReload={load}
              onBack={onBack}
              backLabel={backLabel}
            />
          ) : renderOfficialDetail()}
        </>
      )}
    </div>
  );
};

// 展示公权机构目录、行政范围及状态标签。 / Display the catalog, administrative scope and status labels of public authorities.


// 公权机构列表。确定性目录,进入页面直接显示。 / List of public authorities. Determinitive directory, directly displayed on the page.


const GovListTableSUBJECT_STATUS_LABEL: Record<string, string> = {
  ACTIVE: '正常',
  REVOKED: '已注销',
};

function areaText(row: InstitutionListRow) {
  return [row.provinceName, row.cityName, row.townName].filter(Boolean).join('/') || '-';
}

function nameText(row: InstitutionListRow) {
  return row.fullName || row.shortName || '';
}

function statusTag(status: string | null | undefined, labels: Record<string, string>) {
  if (!status) return <Tag>-</Tag>;
  const color = status === 'ACTIVE' ? 'green' : 'red';
  return <Tag color={color}>{labels[status] || status}</Tag>;
}

type RegistryListPage = PageResult<InstitutionListRow>;

export function useRegistryInstitutionList(
  queryKey: string,
  request: (() => Promise<RegistryListPage>) | null,
  refreshKey?: number,
  requireFinalized = false,
) {
  const [result, setResult] = useState<{ key: string; page?: RegistryListPage; error?: string }>();

  useEffect(() => {
    if (!request) return;
    let disposed = false;
    let timer: ReturnType<typeof setTimeout> | undefined;
    const read = async () => {
      let delay = 30_000;
      try {
        const page = await request();
        if (disposed) return;
        if (page.chain_unavailable && requireFinalized) {
          setResult({ key: queryKey, error: '链上机构目录暂不可读取' });
          timer = setTimeout(read, 2_000);
          return;
        }
        if (page.chain_unavailable) delay = 2_000;
        // 目录暂不可用时保留同一查询上一份完整结果；首次仍显示本局已有记录。
        setResult(previous => {
          const prior = previous?.key === queryKey ? previous.page : undefined;
          return { key: queryKey, page: page.chain_unavailable && prior && (!prior.chain_unavailable || !page.items.length) ? prior : page };
        });
      } catch (error) {
        if (disposed) return;
        if (error instanceof ApiError && (error.status === 401 || error.status === 403)) {
          setResult({ key: queryKey, error: normalizeNoticeText(error, '机构列表读取失败') });
          return;
        }
        if (error instanceof ApiError && error.status === 409 && error.code === 1005) {
          // 公权投影尚未初始化时，保留表头并在后台重查。
          delay = 2_000;
        } else {
          setResult(previous => ({ key: queryKey, page: previous?.key === queryKey ? previous.page : undefined,
            error: normalizeNoticeText(error, '机构列表读取失败') }));
        }
      }
      timer = setTimeout(read, delay);
    };
    void read();
    return () => { disposed = true; clearTimeout(timer); };
  }, [queryKey, request, refreshKey, requireFinalized]);

  const current = request && result?.key === queryKey ? result : undefined;
  const page = current?.page;
  return {
    rows: page?.items ?? [],
    nextCursor: page?.next_cursor ?? null,
    emptyText: page && !page.chain_unavailable && !current?.error ? undefined : null,
    error: current?.error,
  };
}

interface GovListTableProps {
  auth: AdminAuth;
  provinceName: string;
  cityName: string;
  onSelectInstitution?: (cidNumber: string, canManage: boolean, chainOnly: boolean) => void;
  refreshKey?: number;
  searchQuery?: string;
}

export const GovListTable: React.FC<GovListTableProps> = ({
  auth,
  provinceName,
  cityName,
  onSelectInstitution,
  refreshKey,
  searchQuery,
}) => {
  const { frame, size } = useDirectorySize();
  const directoryKey = JSON.stringify([auth.accessToken, auth.institutionCidNumber, provinceName, cityName, searchQuery, size]);
  const pager = useDirectoryCursor<string>(directoryKey);
  const { cursor, page } = pager;
  const institutionLabels = useInstitutionCodeLabels();
  const request = useCallback(() => listOfficialInstitutions(auth, {
    provinceName, cityName: cityName || undefined,
    q: searchQuery?.trim() ?? '', cursor, pageSize: size,
  }), [auth, provinceName, cityName, searchQuery, cursor, size]);
  const { rows, nextCursor, emptyText, error } = useRegistryInstitutionList(
    JSON.stringify([directoryKey, cursor]), request, refreshKey,
  );

  const columns = useMemo<ColumnsType<InstitutionListRow>>(() => {
    return [
      {
        title: '序号',
        width: 70,
        align: 'center',
        render: (_v, _row, index) =>
          (page - 1) * size + index + 1,
      },
      { title: '身份CID号', dataIndex: 'cidNumber', width: 260, align: 'center', render: (value: string) => <IdentityCidText value={value} /> },
      {
        title: '机构全称',
        width: 180,
        align: 'center',
        render: (_v, row) => nameText(row) || <span style={{ color: '#999' }}>(未设置全称)</span>,
      },
      { title: '行政区', width: 180, align: 'center', render: (_v, row) => areaText(row) },
      {
        title: '机构类型',
        dataIndex: 'institutionCode',
        width: 130,
        align: 'center',
        render: (v: string) => institutionLabels[v] || v,
      },
      {
        title: '状态',
        dataIndex: 'status',
        width: 100,
        align: 'center',
        render: (v: string) => statusTag(v, GovListTableSUBJECT_STATUS_LABEL),
      },
      { title: '注册局', dataIndex: 'registrarName', width: 170, align: 'center' },
      { title: '账户数', dataIndex: 'accountCount', width: 90, align: 'center' },
    ];
  }, [page, size, institutionLabels]);

  return (
    <div ref={frame} style={directoryListStyle}>
      {error && <Alert type="error" showIcon message={error} />}
      <Table<InstitutionListRow> className="onstate-directory-table" tableLayout="fixed"
        rowKey={(r) => r.cidNumber}
        locale={{ emptyText }}
        dataSource={rows}
        pagination={false}
        onRow={row => ({
          onClick: onSelectInstitution ? () => onSelectInstitution(row.cidNumber, row.canManageRegistration === true, row.hasLocalRecord === false) : undefined,
          onKeyDown: onSelectInstitution ? event => {
            if (event.target !== event.currentTarget || (event.key !== 'Enter' && event.key !== ' ')) return;
            event.preventDefault();
            onSelectInstitution(row.cidNumber, row.canManageRegistration === true, row.hasLocalRecord === false);
          } : undefined,
          tabIndex: onSelectInstitution ? 0 : undefined,
          style: onSelectInstitution ? { cursor: 'pointer' } : undefined,
        })}
        columns={columns}
      />
      <DirectoryPager page={page} first={pager.first} previous={pager.previous}
        next={nextCursor ? () => pager.next(nextCursor) : undefined} />
    </div>
  );
};

// 直接展示本局机构列表和全国公开机构搜索。 / Display the local list and nationwide institution search.


interface GovViewProps {
  auth: AdminAuth;
  cidMeta: CidMetaResult | null;
  resetToken?: number;
}

/** 可复用的 Card title 布局:左(可选返回) + 中间绝对居中标题 / Reusable Card title layout: left (optional return) + absolute center title in the middle */
export const GovView: React.FC<GovViewProps> = ({ auth, resetToken = 0 }) => {
  const scope = useScope(auth);
  const [selectedCidNumber, setSelectedCidNumber] = useState<string | null>(null);
  const [canManage, setCanManage] = useState(false);
  const [chainOnly, setChainOnly] = useState(false);
  const [createOpen, setCreateOpen] = useState(false);
  const [refreshKey, setRefreshKey] = useState(0);
  const [searchInput, setSearchInput] = useState('');
  const [committedSearch, setCommittedSearch] = useState('');

  useEffect(() => {
    // 顶层 tab 切换必须打断详情页状态,避免停留在旧详情。 / The top tab switch must interrupt the state of the details page to avoid staying in the old details.
    setSelectedCidNumber(null);
    setCreateOpen(false);
    setSearchInput('');
    setCommittedSearch('');
  }, [auth.accountId, resetToken]);

  const lockedProvinceName = scope.lockedProvinceName;
  const lockedCityName = scope.lockedCityName;

  // 机构详情页由公权详情页组件接管,列表页自身只维护返回状态。 / The institutional details page is taken over by the public power details page component, and the list page itself only maintains the return status.
  if (selectedCidNumber) {
    return (
      <GovDetailPage
        auth={auth}
        cidNumber={selectedCidNumber}
        canWrite={scope.canWrite && canManage}
        chainOnly={chainOnly}
        onBack={() => {
          setSelectedCidNumber(null);
          setRefreshKey((k) => k + 1);
        }}
      />
    );
  }

  const extra = (
    <DirectorySearch
      label="查询机构"
      placeholder="请输入机构名称或身份CID号查询"
      value={searchInput}
      onChange={setSearchInput}
      onSearch={setCommittedSearch}
      onCreate={scope.canWrite ? () => setCreateOpen(true) : undefined}
    />
  );

  return (
    <>
      <DirectoryCard title="公权机构列表" actions={extra}>
        <GovListTable
          auth={auth}
          provinceName={lockedProvinceName ?? ''}
          cityName={lockedCityName ?? ''}
          refreshKey={refreshKey}
          searchQuery={committedSearch}
          onSelectInstitution={(cid, manageable, publicOnly) => {
            setChainOnly(publicOnly);
            setCanManage(manageable);
            setSelectedCidNumber(cid);
          }}
        />
      </DirectoryCard>

      <GovCreateModal
        auth={auth}
        open={createOpen}
        lockedProvinceName={lockedProvinceName}
        lockedCityName={lockedCityName}
        onCancel={() => setCreateOpen(false)}
        onCreated={(result) => {
          setCreateOpen(false);
          setCanManage(true);
          setRefreshKey((k) => k + 1);
          // 创建成功跳详情:G 公权机构只读查看,F 非法人补名称/查看所属法人 / Create successful jump details: G Public authority institution read-only view, F Incorporated person supplement name/view affiliated legal person
          if (result?.cidNumber) {
            setChainOnly(false);
            setSelectedCidNumber(result.cidNumber);
          }
        }}
      />
    </>
  );
};

// 调用教育机构查名、登记、照片上传和所属法人搜索接口。 / Call the search interface of educational institutions to check names, register, upload photos and belong to legal persons.


// 教育机构前端 API。JY 教育机构统一从这里调用后端: / Front-end API of educational institutions. JY educational institutions call the back-end from here:
// 市详情确定性市公民教育委员会直接列表展示,学校和 F+JY 非法人教育机构按精确搜索返回。 / The city's details are determined by the direct list of the Municipal Civic Education Committee, and schools and F+JY unincorporated educational institutions are returned by precise search.



// 创建教育机构只返回最终链交易签名请求；管理员使用签名钱包签名由表单统一处理一次。 / The creation of educational institutions only returns the final chain transaction signature request; the administrator uses the signature wallet signature to be processed by the form once.
export async function createEducationInstitution(
  auth: AdminAuth,
  input: CreateInstitutionInput,
): Promise<CreateInstitutionOutput> {
  const payload = buildInstitutionCreatePayload(input);
  return adminRequest<CreateInstitutionOutput>('/api/onstate/registry/institutions/create', auth, {
    method: 'POST',
    headers: await passkeySubmitHeaders(auth, { 'content-type': 'application/json' }),
    body: JSON.stringify(payload),
  });
}

export async function uploadEducationLegalRepresentativePhoto(
  auth: AdminAuth,
  file: File,
): Promise<LegalRepresentativePhoto> {
  const form = new FormData();
  form.append('file', file);
  return adminRequest<LegalRepresentativePhoto>(
    '/api/onstate/registry/institutions/legal-representative/photo',
    auth,
    {
      method: 'POST', headers: await passkeySubmitHeaders(auth),
      body: form,
    },
  );
}

// 所属法人搜索(分校模式 f_institution=JY → 只返回本市学校本部)。 / Affiliated legal person search (branch model f_institution=JY → only return to the school headquarters of the city).
// 后端按 onstate/registry/src/orgs.rs 规则预过滤,前端不再兜底过滤。 / The backend prefilters according to onstate/registry/src/orgs.rs; the frontend no longer applies fallback filtering.
export async function searchEducationParentInstitutions(
  auth: AdminAuth,
  q: string,
  opts: SearchParentsOptions,
): Promise<ParentInstitutionRow[]> {
  const params = new URLSearchParams({ q });
  params.set('fInstitution', opts.fInstitution);
  params.set('provinceName', opts.provinceName);
  params.set('cityName', opts.cityName);
  if (opts.parentProperty) params.set('parentProperty', opts.parentProperty);
  return adminRequest<ParentInstitutionRow[]>(
    `/api/onstate/registry/institutions/search-parents?${params.toString()}`,
    auth,
  );
}

export async function listEducationInstitutions(
  auth: AdminAuth,
  query?: Omit<ListInstitutionsQuery, 'category'>,
): Promise<PageResult<InstitutionListRow>> {
  const params = new URLSearchParams();
  setFinalizedDirectoryBlock(auth, params);
  // EDUCATION_FORM 是列表过滤维度(后端 InstitutionListFilter),不是存储 category / EDUCATION_FORM is a list filtering dimension (back-end InstitutionListFilter), not a storage category
  params.set('category', 'EDUCATION_FORM');
  if (query?.provinceName) params.set('provinceName', query.provinceName);
  if (query?.cityName) params.set('cityName', query.cityName);
  if (query?.q && query.q.trim()) params.set('q', query.q.trim());
  if (query?.cursor) params.set('cursor', query.cursor);
  if (query?.pageSize) params.set('pageSize', String(query.pageSize));
  return adminRequest<PageResult<InstitutionListRow>>(
    `/api/onstate/registry/institutions/list?${params.toString()}`,
    auth,
  );
}

// 教育机构登记表单沿用公法人、私法人及分校的办理规则。


interface EducationCreateModalProps {
  auth: AdminAuth;
  open: boolean;
  lockedProvinceName: string | null;
  lockedCityName: string | null;
  onCancel: () => void;
  onCreated: (result: CreateInstitutionOutput) => void;
}

export const EducationCreateModal: React.FC<EducationCreateModalProps> = (props) => (
  <CreateInstitutionForm
    {...props}
    category="EDUCATION_FORM"
    checkFullName={checkFullName}
    createInstitution={createEducationInstitution}
    searchParentInstitutions={searchEducationParentInstitutions}
  />
);

// 展示教育机构列表并打开选中机构详情。 / Display the list of educational institutions and open the details of the selected institutions.


interface EducationListTableProps {
  auth: AdminAuth;
  provinceName: string;
  cityName: string;
  onSelectInstitution?: (cidNumber: string, canManage: boolean, chainOnly: boolean) => void;
  refreshKey?: number;
  searchQuery?: string;
}

export const EducationListTable: React.FC<EducationListTableProps> = ({
  auth,
  provinceName,
  cityName,
  onSelectInstitution,
  refreshKey,
  searchQuery,
}) => {
  const { frame, size } = useDirectorySize();
  const minBlock = finalizedDirectoryBlock(auth);
  const directoryKey = JSON.stringify([minBlock, auth.accessToken, auth.institutionCidNumber, provinceName, cityName, searchQuery, size]);
  const pager = useDirectoryCursor<string>(directoryKey);
  const { cursor, page } = pager;
  const request = useCallback(() => listEducationInstitutions(auth, {
    provinceName, cityName: cityName || undefined,
    q: searchQuery?.trim() ?? '', cursor, pageSize: size,
  }), [auth, provinceName, cityName, searchQuery, cursor, size]);
  const { rows, nextCursor, emptyText, error } = useRegistryInstitutionList(
    JSON.stringify([directoryKey, cursor]), request, refreshKey, minBlock !== undefined,
  );

  const columns = useMemo<ColumnsType<InstitutionListRow>>(
    () => [
      {
        title: '序号',
        width: 70,
        align: 'center',
        render: (_v, _row, index) => (page - 1) * size + index + 1,
      },
      { title: '身份CID号', dataIndex: 'cidNumber', width: 260, align: 'center', render: (value: string) => <IdentityCidText value={value} /> },
      {
        title: '机构全称',
        dataIndex: 'fullName',
        width: 180,
        align: 'center',
        render: (v: string | null) =>
          v ? v : <span style={{ color: '#999' }}>(未设置全称,待完善)</span>,
      },
      {
        title: '教育分类',
        key: 'education_type',
        width: 150,
        align: 'center',
        render: (_v, r) =>
          r.educationType
            ? EDUCATION_TYPE_LABEL[r.educationType] ?? r.educationType
            : '分校',
      },
      {
        title: '主体属性',
        key: 'subject_property',
        width: 140,
        align: 'center',
        render: (_v, r) => (
          <span>
            {SUBJECT_PROPERTY_LABEL[r.subjectProperty] ?? r.subjectProperty}
            <Typography.Text type="secondary" style={{ marginLeft: 6, fontSize: 12 }}>
              ({r.p1 === '1' ? '盈利' : '非盈利'})
            </Typography.Text>
          </span>
        ),
      },
      { title: '省/市', render: (_v, r) => `${r.provinceName}/${r.cityName}`, width: 160, align: 'center' },
      { title: '注册局', dataIndex: 'registrarName', width: 170, align: 'center' },
      { title: '账户数', dataIndex: 'accountCount', width: 90, align: 'center' },
    ],
    [page, size],
  );

  return (
    <div ref={frame} style={directoryListStyle}>
      {error && <Alert type="error" showIcon message={error} />}
      <Table<InstitutionListRow> className="onstate-directory-table" tableLayout="fixed"
        rowKey={(r) => r.cidNumber}
        locale={{ emptyText }}
        dataSource={rows}
        pagination={false}
        onRow={row => ({
          onClick: onSelectInstitution ? () => onSelectInstitution(row.cidNumber, row.canManageRegistration === true, row.hasLocalRecord === false) : undefined,
          onKeyDown: onSelectInstitution ? event => {
            if (event.target !== event.currentTarget || (event.key !== 'Enter' && event.key !== ' ')) return;
            event.preventDefault();
            onSelectInstitution(row.cidNumber, row.canManageRegistration === true, row.hasLocalRecord === false);
          } : undefined,
          tabIndex: onSelectInstitution ? 0 : undefined,
          style: onSelectInstitution ? { cursor: 'pointer' } : undefined,
        })}
        columns={columns}
      />
      <DirectoryPager page={page} first={pager.first} previous={pager.previous}
        next={nextCursor ? () => pager.next(nextCursor) : undefined} />
    </div>
  );
};

// 直接展示本局机构列表和全国公开机构搜索。 / Display the local list and nationwide institution search.


interface EducationViewProps {
  auth: AdminAuth;
  cidMeta: CidMetaResult | null;
}

/** 可复用的 Card title 布局:左(可选返回) + 中间绝对居中标题 / Reusable Card title layout: left (optional return) + absolute center title in the middle */
export const EducationView: React.FC<EducationViewProps> = ({ auth }) => {
  const scope = useScope(auth);
  const [selectedCidNumber, setSelectedCidNumber] = useState<string | null>(null);
  const [canManage, setCanManage] = useState(false);
  const [chainOnly, setChainOnly] = useState(false);
  const [createOpen, setCreateOpen] = useState(false);
  const [refreshKey, setRefreshKey] = useState(0);
  const [searchInput, setSearchInput] = useState('');
  const [committedSearch, setCommittedSearch] = useState('');

  const lockedProvinceName = scope.lockedProvinceName;
  const lockedCityName = scope.lockedCityName;

  // 机构详情页由公权详情页组件按存储 category 调度,列表页自身只维护返回状态。 / The details page of the institution is scheduled by the public power details page component according to the storage category, and the list page itself only maintains the return status.
  if (selectedCidNumber) {
    return (
      <GovDetailPage
        auth={auth}
        cidNumber={selectedCidNumber}
        canWrite={scope.canWrite && canManage}
        chainOnly={chainOnly}
        onBack={() => {
          setSelectedCidNumber(null);
          setRefreshKey((k) => k + 1);
        }}
      />
    );
  }

  const extra = (
    <DirectorySearch
      label="查询机构"
      placeholder="请输入机构名称或身份CID号查询"
      value={searchInput}
      onChange={setSearchInput}
      onSearch={setCommittedSearch}
      onCreate={scope.canWrite ? () => setCreateOpen(true) : undefined}
    />
  );

  return (
    <>
      <DirectoryCard title="教育机构列表" actions={extra}>
        <EducationListTable
          auth={auth}
          provinceName={lockedProvinceName ?? ''}
          cityName={lockedCityName ?? ''}
          refreshKey={refreshKey}
          searchQuery={committedSearch}
          onSelectInstitution={(cid, manageable, publicOnly) => {
            setChainOnly(publicOnly);
            setCanManage(manageable);
            setSelectedCidNumber(cid);
          }}
        />
      </DirectoryCard>

      <EducationCreateModal
        auth={auth}
        open={createOpen}
        lockedProvinceName={lockedProvinceName}
        lockedCityName={lockedCityName}
        onCancel={() => setCreateOpen(false)}
        onCreated={(result) => {
          setCreateOpen(false);
          setCanManage(true);
          setRefreshKey((k) => k + 1);
          // 创建成功直接跳详情页,继续维护账户和资料库。 / After successful creation, jump directly to the details page and continue to maintain the account and database.
          if (result?.cidNumber) {
            setChainOnly(false);
            setSelectedCidNumber(result.cidNumber);
          }
        }}
      />
    </>
  );
};

// 根据六类私权机构规则提供登记弹窗并复用共用表单。 / Provide registration pop-up windows and reuse shared forms according to the rules of six types of private rights institutions.


interface PrivateCreateModalProps {
  auth: AdminAuth;
  open: boolean;
  lockedProvinceName: string | null;
  lockedCityName: string | null;
  privateType: PrivateType;
  createInstitution: (auth: AdminAuth, input: CreateInstitutionInput) => Promise<CreateInstitutionOutput>;
  onCancel: () => void;
  onCreated: (result: CreateInstitutionOutput) => void;
}

export const PrivateCreateModal: React.FC<PrivateCreateModalProps> = (props) => (
  <CreateInstitutionForm
    {...props}
    category="PRIVATE_INSTITUTION"
    privateType={props.privateType}
    checkFullName={checkFullName}
    createInstitution={props.createInstitution}
    searchParentInstitutions={searchPrivateParentInstitutions}
  />
);

// 将私权机构详情参数交给所属详情布局。 / Give the detailed parameters of the private authority to the detailed layout to which it belongs.


interface PrivateDetailPageProps {
  auth: AdminAuth;
  cidNumber: string;
  canWrite: boolean;
  chainOnly?: boolean;
  onBack: () => void;
}


export const PrivateDetailPage: React.FC<PrivateDetailPageProps> = ({ auth, cidNumber, canWrite, onBack, chainOnly = false }) => {
  const { result, loading, error, onReload: load } = useRegistryInstitutionDetail(auth, cidNumber, chainOnly);
  if (error) return <RegistryDetailError error={error} onBack={onBack} onReload={load} />;
  if (result && 'publicInstitution' in result) {
    return <RegistryChainDetail auth={auth} result={result} canWrite={canWrite} onReload={load} onBack={onBack} />;
  }
  const detail = result;
  const inst = detail?.institution;

  return (
    <div style={{ display: 'flex', flexDirection: 'column', minHeight: 0 }}>
      {loading && !inst && <Typography.Text type="secondary">加载中...</Typography.Text>}

      {inst && detail && (
        <PrivateDetailLayout
          auth={auth}
          detail={detail}
          canWrite={canWrite}
          loading={loading}
          onReload={load}
          onBack={onBack}
        />
      )}

    </div>
  );
};

// 展示当前私权类型的机构列表及详情入口。 / Display the list of institutions of the current types of private rights and the detailed entrance.


interface PrivateListTableProps {
  auth: AdminAuth;
  provinceName: string;
  cityName: string;
  privateType: PrivateType;
  listInstitutions: (auth: AdminAuth, query: {
    provinceName: string;
    cityName?: string;
    privateType: PrivateType;
    q: string;
    cursor?: string | null;
    pageSize?: number;
  }) => Promise<PageResult<InstitutionListRow>>;
  onSelectInstitution?: (cidNumber: string, canManage: boolean, chainOnly: boolean) => void;
  refreshKey?: number;
  searchQuery?: string;
}

export const PrivateListTable: React.FC<PrivateListTableProps> = ({
  auth,
   provinceName,
   cityName,
  privateType,
  listInstitutions,
  onSelectInstitution,
  refreshKey,
  searchQuery,
}) => {
  const { frame, size } = useDirectorySize();
  const minBlock = finalizedDirectoryBlock(auth);
  const directoryKey = JSON.stringify([minBlock, auth.accessToken, auth.institutionCidNumber, provinceName, cityName, searchQuery, size, privateType]);
  const pager = useDirectoryCursor<string>(directoryKey);
  const { cursor, page } = pager;
  const request = useCallback(() => listInstitutions(auth, {
    provinceName, cityName: cityName || undefined,
    privateType,
    q: searchQuery?.trim() ?? '', cursor, pageSize: size,
  }), [auth, provinceName, cityName, searchQuery, cursor, size, privateType, listInstitutions]);
  const { rows, nextCursor, emptyText, error } = useRegistryInstitutionList(
    JSON.stringify([directoryKey, cursor]), request, refreshKey, minBlock !== undefined,
  );

  const columns = useMemo<ColumnsType<InstitutionListRow>>(
    () => [
      {
        title: '序号',
        width: 70,
        align: 'center',
        render: (_v, _row, index) => (page - 1) * size + index + 1,
      },
      { title: '身份CID号', dataIndex: 'cidNumber', width: 260, align: 'center', render: (value: string) => <IdentityCidText value={value} /> },
      {
        title: '机构全称',
        dataIndex: 'fullName',
        width: 180,
        align: 'center',
        render: (v: string | null) =>
          v ? v : <span style={{ color: '#999' }}>(未设置全称,待完善)</span>,
      },
      { title: '省/市', render: (_v, r) => `${r.provinceName}/${r.cityName}`, width: 160, align: 'center' },
      {
        title: '私权类型',
        key: 'private_type',
        width: 120,
        align: 'center',
        render: (_v, r) => r.privateType ? PRIVATE_TYPE_LABEL[r.privateType] : '',
      },
      {
        title: '法人资格',
        key: 'legal_personality',
        width: 110,
        align: 'center',
        render: (_v, r) => r.hasLegalPersonality == null ? null : (
          <Tag color={r.hasLegalPersonality ? 'green' : 'default'}>
            {r.hasLegalPersonality ? '有法人资格' : '无法人资格'}
          </Tag>
        ),
      },
      { title: '注册局', dataIndex: 'registrarName', width: 170, align: 'center' },
      { title: '账户数', dataIndex: 'accountCount', width: 90, align: 'center' },
    ],
    [page, size],
  );

  return (
    <div ref={frame} style={directoryListStyle}>
      {error && <Alert type="error" showIcon message={error} />}
      <Table<InstitutionListRow> className="onstate-directory-table" tableLayout="fixed"
        rowKey={(r) => r.cidNumber}
        locale={{ emptyText }}
        dataSource={rows}
        pagination={false}
        onRow={row => ({
          onClick: onSelectInstitution ? () => onSelectInstitution(row.cidNumber, row.canManageRegistration === true, row.hasLocalRecord === false) : undefined,
          onKeyDown: onSelectInstitution ? event => {
            if (event.target !== event.currentTarget || (event.key !== 'Enter' && event.key !== ' ')) return;
            event.preventDefault();
            onSelectInstitution(row.cidNumber, row.canManageRegistration === true, row.hasLocalRecord === false);
          } : undefined,
          tabIndex: onSelectInstitution ? 0 : undefined,
          style: onSelectInstitution ? { cursor: 'pointer' } : undefined,
        })}
        columns={columns}
      />
      <DirectoryPager page={page} first={pager.first} previous={pager.previous}
        next={nextCursor ? () => pager.next(nextCursor) : undefined} />
    </div>
  );
};

// 按具体私权机构类型组合列表、创建和详情界面。 / Combine the list, creation and detail interface according to the specific type of private rights institutions.


// 单一私权类型页面壳。六类业务页面只把自己的 API 和类型配置传进来, / Single private rights type page shell. Six types of business pages only pass in their own API and type configurations,
// 这里负责同一种页面结构:搜索、列表、新增、进入详情。 / It is responsible for the same page structure here: search, list, add, and enter details.


export interface PrivateTypePageProps {
  auth: AdminAuth;
  provinceName: string;
  cityName: string;
  canWrite: boolean;
  privateType: PrivateType;
  title: string;
  createInstitution: (
    auth: AdminAuth,
    input: CreateInstitutionInput,
  ) => Promise<CreateInstitutionOutput>;
  listInstitutions: (auth: AdminAuth, query: {
    provinceName: string;
    cityName?: string;
    privateType: PrivateType;
    q: string;
    cursor?: string | null;
    pageSize?: number;
  }) => Promise<PageResult<InstitutionListRow>>;
  onSelectInstitution: (cidNumber: string, canManage: boolean, chainOnly: boolean) => void;
}

export const PrivateTypePage: React.FC<PrivateTypePageProps> = ({
  auth,
   provinceName,
   cityName,
  canWrite,
  privateType,
  title,
  createInstitution,
  listInstitutions,
  onSelectInstitution,
}) => {
  const [createOpen, setCreateOpen] = useState(false);
  const [refreshKey, setRefreshKey] = useState(0);
  const [searchInput, setSearchInput] = useState('');
  const [committedSearch, setCommittedSearch] = useState('');

  return (
    <>
      <DirectoryCard title={`${title}机构列表`} actions={
        <DirectorySearch label="查询机构" placeholder="请输入机构名称或身份CID号查询"
          value={searchInput} onChange={setSearchInput} onSearch={setCommittedSearch}
          onCreate={canWrite ? () => setCreateOpen(true) : undefined}
        />
      }>
        <PrivateListTable
          auth={auth}
          provinceName={provinceName}
          cityName={cityName}
          privateType={privateType}
          listInstitutions={listInstitutions}
          refreshKey={refreshKey}
          searchQuery={committedSearch}
          onSelectInstitution={onSelectInstitution}
        />
      </DirectoryCard>

      <PrivateCreateModal
        auth={auth}
        open={createOpen}
        lockedProvinceName={provinceName || null}
        lockedCityName={cityName || null}
        privateType={privateType}
        createInstitution={createInstitution}
        onCancel={() => setCreateOpen(false)}
        onCreated={(result) => {
          setCreateOpen(false);
          setRefreshKey((k) => k + 1);
          if (result?.cidNumber) onSelectInstitution(result.cidNumber, true, false);
        }}
      />
    </>
  );
};

// 定义个体经营表单字段和页面，调用所属登记与列表接口。 / Define the fields and pages of the self-employed form, and call the affiliation registration and list interface.


// 个体经营页面。只承接个体经营列表、新增和进入详情。 / Self-employed page. Only undertake the list of self-employed businesses, new additions and entry details.


export type SolePageProps = Omit<
  PrivateTypePageProps,
  'privateType' | 'title' | 'createInstitution' | 'listInstitutions'
>;

export const SolePage: React.FC<SolePageProps> = (props) => (
  <PrivateTypePage
    {...props}
    privateType={SOLE_PRIVATE_TYPE}
    title={SOLE_TITLE}
    createInstitution={createSoleInstitution}
    listInstitutions={listSoleInstitutions}
  />
);

// 个体经营 API。调用 `/api/onstate/registry/private/sole`,不得回退到旧聚合接口。 / Self-employed API. Call `/api/onstate/registry/private/sole`, and do not go back to the old aggregation interface.


export function createSoleInstitution(
  auth: AdminAuth,
  input: CreateInstitutionInput,
): Promise<CreateInstitutionOutput> {
  return createPrivateInstitution(auth, SOLE_ROUTE_SEGMENT, input);
}

export function listSoleInstitutions(
  auth: AdminAuth,
  query: {
    provinceName: string;
    cityName?: string;
    privateType: PrivateType;
    q: string;
    cursor?: string | null;
    pageSize?: number;
  },
): Promise<PageResult<InstitutionListRow>> {
  return listPrivateInstitutions(auth, SOLE_ROUTE_SEGMENT, query);
}

// 个体经营前端类型边界。固定 `F + GT`,无法人资格。 / Self-employed front-end type boundary. Fixed `F + GT`, not qualified.


export const SOLE_PRIVATE_TYPE: PrivateType = 'SOLE';
export const SOLE_ROUTE_SEGMENT = 'sole';
export const SOLE_TITLE = '个体经营';

export interface SoleProfileFields {
  responsibleRole: 'RESPONSIBLE_PERSON';
  hasLegalPersonality: false;
  identityCode: 'GT';
}

// 定义合伙企业表单字段和页面，调用所属登记与列表接口。 / Define the fields and pages of the partnership form, and call the affiliation registration and list interface.


// 合伙企业页面。只承接合伙企业列表、新增和进入详情。 / Partnership page. Only undertake the list, addition and entry details of the partnership.


export type PartnershipPageProps = Omit<
  PrivateTypePageProps,
  'privateType' | 'title' | 'createInstitution' | 'listInstitutions'
>;

export const PartnershipPage: React.FC<PartnershipPageProps> = (props) => (
  <PrivateTypePage
    {...props}
    privateType={PARTNERSHIP_PRIVATE_TYPE}
    title={PARTNERSHIP_TITLE}
    createInstitution={createPartnershipInstitution}
    listInstitutions={listPartnershipInstitutions}
  />
);

// 合伙企业 API。调用 `/api/onstate/registry/private/partnership`,不得回退到旧聚合接口。 / Partnership API. Call `/api/onstate/registry/private/partnership`, and do not go back to the old aggregation interface.


export function createPartnershipInstitution(
  auth: AdminAuth,
  input: CreateInstitutionInput,
): Promise<CreateInstitutionOutput> {
  return createPrivateInstitution(auth, PARTNERSHIP_ROUTE_SEGMENT, input);
}

export function listPartnershipInstitutions(
  auth: AdminAuth,
  query: {
    provinceName: string;
    cityName?: string;
    privateType: PrivateType;
    q: string;
    cursor?: string | null;
    pageSize?: number;
  },
): Promise<PageResult<InstitutionListRow>> {
  return listPrivateInstitutions(auth, PARTNERSHIP_ROUTE_SEGMENT, query);
}

// 合伙企业前端类型边界。无限合伙=`F+GP`,有限合伙=`S+LP`。 / The front-end type boundary of the partnership. Unlimited partnership = `F+GP`, limited partnership = `S+LP`.


export const PARTNERSHIP_PRIVATE_TYPE: PrivateType = 'PARTNERSHIP';
export const PARTNERSHIP_ROUTE_SEGMENT = 'partnership';
export const PARTNERSHIP_TITLE = '合伙企业';

export const PARTNERSHIP_KIND_OPTIONS: Array<{ value: PartnershipKind; label: string }> = [
  { value: 'GENERAL', label: '无限合伙' },
  { value: 'LIMITED', label: '有限合伙' },
];

export interface PartnershipProfileFields {
  partnershipKind: PartnershipKind;
  identityCode: 'GP' | 'LP';
  partnerRoles: Array<'GENERAL_PARTNER' | 'LIMITED_PARTNER'>;
}

// 定义股权公司表单字段和页面，调用所属登记与列表接口。 / Define the form fields and pages of the equity company, and call the affiliation registration and list interface.


// 股权公司页面。只承接股权公司列表、新增和进入详情。 / Equity company page. Only undertake the list of equity companies, new additions and entry details.


export type CompanyPageProps = Omit<
  PrivateTypePageProps,
  'privateType' | 'title' | 'createInstitution' | 'listInstitutions'
>;

export const CompanyPage: React.FC<CompanyPageProps> = (props) => (
  <PrivateTypePage
    {...props}
    privateType={COMPANY_PRIVATE_TYPE}
    title={COMPANY_TITLE}
    createInstitution={createCompanyInstitution}
    listInstitutions={listCompanyInstitutions}
  />
);

// 股权公司 API。调用 `/api/onstate/registry/private/company`,不得回退到旧聚合接口。 / Equity company API. Call `/api/onstate/registry/private/company`, and do not go back to the old aggregation interface.


export function createCompanyInstitution(
  auth: AdminAuth,
  input: CreateInstitutionInput,
): Promise<CreateInstitutionOutput> {
  return createPrivateInstitution(auth, COMPANY_ROUTE_SEGMENT, input);
}

export function listCompanyInstitutions(
  auth: AdminAuth,
  query: {
    provinceName: string;
    cityName?: string;
    privateType: PrivateType;
    q: string;
    cursor?: string | null;
    pageSize?: number;
  },
): Promise<PageResult<InstitutionListRow>> {
  return listPrivateInstitutions(auth, COMPANY_ROUTE_SEGMENT, query);
}

// 股权公司前端类型边界。固定 `S + GQ`,管理股东和出资关系。 / The boundary of the front-end type of the equity company. Fix `S + GQ` to manage shareholder and capital contribution relationship.


export const COMPANY_PRIVATE_TYPE: PrivateType = 'COMPANY';
export const COMPANY_ROUTE_SEGMENT = 'company';
export const COMPANY_TITLE = '股权公司';

export interface CompanyProfileFields {
  identityCode: 'GQ';
  shareholderRole: 'EQUITY_SHAREHOLDER';
  hasLegalPersonality: true;
}

// 定义股份公司表单字段和页面，调用所属登记与列表接口。 / Define the form fields and pages of the joint stock company, and call the affiliation registration and list interface.


// 股份公司页面。只承接股份公司列表、新增和进入详情。 / The page of the joint stock company. Only undertake the list of joint stock companies, new additions and entry details.


export type CorporationPageProps = Omit<
  PrivateTypePageProps,
  'privateType' | 'title' | 'createInstitution' | 'listInstitutions'
>;

export const CorporationPage: React.FC<CorporationPageProps> = (props) => (
  <PrivateTypePage
    {...props}
    privateType={CORPORATION_PRIVATE_TYPE}
    title={CORPORATION_TITLE}
    createInstitution={createCorporationInstitution}
    listInstitutions={listCorporationInstitutions}
  />
);

// 股份公司 API。调用 `/api/onstate/registry/private/corporation`,不得回退到旧聚合接口。 / Joint stock company API. Call `/api/onstate/registry/private/corporation`, and do not go back to the old aggregation interface.


export function createCorporationInstitution(
  auth: AdminAuth,
  input: CreateInstitutionInput,
): Promise<CreateInstitutionOutput> {
  return createPrivateInstitution(auth, CORPORATION_ROUTE_SEGMENT, input);
}

export function listCorporationInstitutions(
  auth: AdminAuth,
  query: {
    provinceName: string;
    cityName?: string;
    privateType: PrivateType;
    q: string;
    cursor?: string | null;
    pageSize?: number;
  },
): Promise<PageResult<InstitutionListRow>> {
  return listPrivateInstitutions(auth, CORPORATION_ROUTE_SEGMENT, query);
}

// 股份公司前端类型边界。固定 `S + GF`,管理股份和股东关系。 / The front-end type boundary of the joint stock company. Fix `S + GF` to manage shares and shareholder relations.


export const CORPORATION_PRIVATE_TYPE: PrivateType = 'CORPORATION';
export const CORPORATION_ROUTE_SEGMENT = 'corporation';
export const CORPORATION_TITLE = '股份公司';

export interface CorporationProfileFields {
  identityCode: 'GF';
  equityUnitLabel: '股份';
  shareholderRole: 'SHAREHOLDER';
  hasLegalPersonality: true;
}

// 定义公益组织表单字段和页面，调用所属登记与列表接口。 / Define the form fields and pages of public welfare organizations, and call the affiliated registration and list interface.


// 公益组织页面。只承接公益组织列表、新增和进入详情。 / The page of the public welfare organization. Only undertake the list of public welfare organizations, new additions and entry details.


export type WelfarePageProps = Omit<
  PrivateTypePageProps,
  'privateType' | 'title' | 'createInstitution' | 'listInstitutions'
>;

export const WelfarePage: React.FC<WelfarePageProps> = (props) => (
  <PrivateTypePage
    {...props}
    privateType={WELFARE_PRIVATE_TYPE}
    title={WELFARE_TITLE}
    createInstitution={createWelfareInstitution}
    listInstitutions={listWelfareInstitutions}
  />
);

// 公益组织 API。调用 `/api/onstate/registry/private/welfare`,不得回退到旧聚合接口。 / Public welfare organization API. Call `/api/onstate/registry/private/welfare` and do not go back to the old aggregation interface.


export function createWelfareInstitution(
  auth: AdminAuth,
  input: CreateInstitutionInput,
): Promise<CreateInstitutionOutput> {
  return createPrivateInstitution(auth, WELFARE_ROUTE_SEGMENT, input);
}

export function listWelfareInstitutions(
  auth: AdminAuth,
  query: {
    provinceName: string;
    cityName?: string;
    privateType: PrivateType;
    q: string;
    cursor?: string | null;
    pageSize?: number;
  },
): Promise<PageResult<InstitutionListRow>> {
  return listPrivateInstitutions(auth, WELFARE_ROUTE_SEGMENT, query);
}

// 公益组织前端类型边界。固定 `S + GY`,非营利法人。 / Front-end type boundaries of public welfare organizations. Fixed `S + GY`, a non-profit legal person.


export const WELFARE_PRIVATE_TYPE: PrivateType = 'WELFARE';
export const WELFARE_ROUTE_SEGMENT = 'welfare';
export const WELFARE_TITLE = '公益组织';

export interface WelfareProfileFields {
  identityCode: 'GY';
  p1: '0';
  purposeLabel: '公益目的';
  hasLegalPersonality: true;
}

// 定义注册协会表单字段和页面，调用所属登记与列表接口。 / Define the form fields and pages of the registration association, and call the affiliation registration and list interface.


// 注册协会页面。只承接注册协会列表、新增和进入详情。 / Register the association page. Only undertake the list of registration associations, new additions and entry details.


export type AssociationPageProps = Omit<
  PrivateTypePageProps,
  'privateType' | 'title' | 'createInstitution' | 'listInstitutions'
>;

export const AssociationPage: React.FC<AssociationPageProps> = (props) => (
  <PrivateTypePage
    {...props}
    privateType={ASSOCIATION_PRIVATE_TYPE}
    title={ASSOCIATION_TITLE}
    createInstitution={createAssociationInstitution}
    listInstitutions={listAssociationInstitutions}
  />
);

// 注册协会 API。调用 `/api/onstate/registry/private/association`,不得回退到旧聚合接口。 / Registered Association API. Call `/api/onstate/registry/private/association` and do not go back to the old aggregation interface.


export function createAssociationInstitution(
  auth: AdminAuth,
  input: CreateInstitutionInput,
): Promise<CreateInstitutionOutput> {
  return createPrivateInstitution(auth, ASSOCIATION_ROUTE_SEGMENT, input);
}

export function listAssociationInstitutions(
  auth: AdminAuth,
  query: {
    provinceName: string;
    cityName?: string;
    privateType: PrivateType;
    q: string;
    cursor?: string | null;
    pageSize?: number;
  },
): Promise<PageResult<InstitutionListRow>> {
  return listPrivateInstitutions(auth, ASSOCIATION_ROUTE_SEGMENT, query);
}

// 注册协会前端类型边界。机构码固定为 SFAS，盈利属性由每个实例显式选择。 / The front-end type boundary of the registration association. The institutional code is fixed as SFAS, and the profit attribute is explicitly selected by each instance.


export const ASSOCIATION_PRIVATE_TYPE: PrivateType = 'ASSOCIATION';
export const ASSOCIATION_ROUTE_SEGMENT = 'association';
export const ASSOCIATION_TITLE = '注册协会';

export interface AssociationProfileFields {
  identityCode: 'AS';
  p1: '0' | '1';
  memberRole: 'MEMBER';
  hasLegalPersonality: true;
}

// 直接展示当前私权机构类型并打开详情。 / Display the current private institution type and open its details.


interface PrivateShellProps {
  auth: AdminAuth;
  cidMeta: CidMetaResult | null;
  privateType: PrivateType;
}

export const PrivateShell: React.FC<PrivateShellProps> = ({ auth, privateType }) => {
  const scope = useScope(auth);
  const [selectedCidNumber, setSelectedCidNumber] = useState<string | null>(null);

  const [canManage, setCanManage] = useState(false);
  const [chainOnly, setChainOnly] = useState(false);
  if (selectedCidNumber) {
    return (
      <PrivateDetailPage
        auth={auth}
        cidNumber={selectedCidNumber}
        canWrite={scope.canWrite && canManage}
        chainOnly={chainOnly}
        onBack={() => setSelectedCidNumber(null)}
      />
    );
  }

    const commonProps = {
      auth,
      provinceName: scope.lockedProvinceName ?? '',
      cityName: scope.lockedCityName ?? '',
      canWrite: scope.canWrite,
      onSelectInstitution: (cidNumber: string, manageable: boolean, publicOnly: boolean) => {
        setChainOnly(publicOnly);
        setCanManage(manageable);
        setSelectedCidNumber(cidNumber);
      },
    };
    const body =
      privateType === 'SOLE' ? (
        <SolePage {...commonProps} />
      ) : privateType === 'PARTNERSHIP' ? (
        <PartnershipPage {...commonProps} />
      ) : privateType === 'COMPANY' ? (
        <CompanyPage {...commonProps} />
      ) : privateType === 'CORPORATION' ? (
        <CorporationPage {...commonProps} />
      ) : privateType === 'WELFARE' ? (
        <WelfarePage {...commonProps} />
      ) : (
        <AssociationPage {...commonProps} />
      );

  return body;
};

// 注册局机构治理的岗位、任职与共签界面。
const federalCommissioner = 'FEDERAL_REGISTRY_COMMISSIONER';
const cityCommissioner = 'CITY_REGISTRY_COMMISSIONER';
const isCommissioner = (role: string) => role === federalCommissioner || role === cityCommissioner;

const registryGovernance: InstitutionGovernancePolicy = {
    externalConfiguration: onstateGovernancePolicy.externalConfiguration,
    canAppoint: (auth, state) =>
        (auth.institutionCode !== 'FRG' && auth.institutionCode !== 'CREG') ||
        auth.institutionCidNumber === state.cidNumber || !!state.registryAppointment,
    appointmentRoles(auth, state, change) {
        if (auth.institutionCidNumber === state.cidNumber || (auth.institutionCode !== 'FRG' && auth.institutionCode !== 'CREG')) {
            return onstateGovernancePolicy.appointmentRoles?.(auth, state, change);
        }
        return state.registryAppointment ? auth.roleCodes.filter(isCommissioner) : [];
    },
    hasApprovalQuorum(signers, proofs) {
        const commissioner = signers.find(signer => isCommissioner(signer.roleCode))?.roleCode;
        if (!commissioner) return onstateGovernancePolicy.hasApprovalQuorum?.(signers, proofs);
        const commissioners = proofs.filter(proof => proof.roleCode === commissioner).length;
        const administrators = proofs.filter(proof => proof.roleCode === 'SYSTEM_ADINISTRATOR').length;
        return new Set(proofs.map(proof => proof.personCid)).size === proofs.length &&
            ((proofs.length === 2 && commissioners === 1 && administrators === 1) ||
             (proofs.length === 3 && commissioners === 3));
    },
};

export function RegistryGovernance({ children }: { children: ReactNode }) {
    return <InstitutionGovernancePolicyContext.Provider value={registryGovernance}>{children}</InstitutionGovernancePolicyContext.Provider>;
}

// 调用机构资料列表及文件上传、下载和删除接口。 / Call the institutional information list and file upload, download and delete interface.


export type InstitutionDocument = {
  id: number;
  cidNumber: string;
  fileName: string;
  docType: string;
  fileSize: number;
  filePath: string;
  uploaderAccountId: string;
  uploadedAt: string;
};

export const DOC_TYPE_OPTIONS = [
  '公司章程',
  '营业许可证',
  '股东会决议',
  '法人授权书',
  '其他',
] as const;

export async function listDocuments(
  auth: AdminAuth,
  cidNumber: string,
): Promise<InstitutionDocument[]> {
  return adminRequest<InstitutionDocument[]>(
    `/api/onstate/registry/institutions/${encodeURIComponent(cidNumber)}/docs`,
    auth,
  );
}

// 上传资料属本地写(Passkey 档):只改 onstate 本地存储,不上链。 / Uploaded data is locally written (Passkey file): only change to local storage onstate, not on the chain.
// 提交只需当前管理员 passkey 断言,由后端 require_admin_security_grant 校验。 / Submission only needs the current administrator's passkey assertions, which is verified by the back-end require_admin_security_grant.
export async function uploadDocument(
  auth: AdminAuth,
  cidNumber: string,
  file: File,
  docType: string,
): Promise<InstitutionDocument> {
  const formData = new FormData();
  formData.append('file', file);
  formData.append('docType', docType);
  const headers = await passkeySubmitHeaders(auth);
  return adminRequest<InstitutionDocument>(
    `/api/onstate/registry/institutions/${encodeURIComponent(cidNumber)}/docs`,
    auth,
    {
      method: 'POST',
      headers,
      body: formData,
    },
  );
}

export async function downloadDocument(
  auth: AdminAuth,
  cidNumber: string,
  docId: number,
  fileName: string,
): Promise<void> {
  const resp = await fetch(
    `/api/onstate/registry/institutions/${encodeURIComponent(cidNumber)}/docs/${docId}/download`,
    { headers: adminHeaders(auth) },
  );
  if (!resp.ok) throw new Error(`下载失败 (${resp.status})`);
  const blob = await resp.blob();
  const url = URL.createObjectURL(blob);
  const a = document.createElement('a');
  a.href = url;
  a.download = fileName;
  a.click();
  URL.revokeObjectURL(url);
}

export async function deleteDocument(
  auth: AdminAuth,
  cidNumber: string,
  docId: number,
): Promise<void> {
  const headers = await passkeySubmitHeaders(auth);
  await adminRequest<string>(
    `/api/onstate/registry/institutions/${encodeURIComponent(cidNumber)}/docs/${docId}`,
    auth,
    { method: 'DELETE', headers },
  );
}

// 展示并管理机构资料库的加载、上传、下载和删除。 / Display and manage the loading, upload, download and deletion of the institutional database.


interface DocsLibraryProps {
  auth: AdminAuth;
  cidNumber: string;
  canWrite: boolean;
}

function formatFileSize(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
}

const DOC_TYPE_COLORS: Record<string, string> = {
  '公司章程': 'blue',
  '营业许可证': 'green',
  '股东会决议': 'orange',
  '法人授权书': 'purple',
  '其他': 'default',
};

export const DocsLibrary: React.FC<DocsLibraryProps> = ({
  auth,
  cidNumber,
  canWrite,
}) => {
  const [deleting, setDeleting] = useState<InstitutionDocument>();
  const [deletingBusy, setDeletingBusy] = useState(false);
  const [docs, setDocs] = useState<InstitutionDocument[]>([]);
  const [loading, setLoading] = useState(false);
  const [uploading, setUploading] = useState(false);
  const [selectedDocType, setSelectedDocType] = useState<string>('其他');

  const load = useCallback(() => {
    setLoading(true);
    listDocuments(auth, cidNumber)
      .then(setDocs)
      .catch((err) => notice.error(err, ''))
      .finally(() => setLoading(false));
  }, [auth.accessToken, cidNumber]);

  useEffect(() => {
    load();
  }, [load]);

  const onUpload = async (file: UploadFile) => {
    const rawFile = file as unknown as File;
    if (!rawFile || !rawFile.name) return false;
    setUploading(true);
    try {
      // 上传资料属本地写(Passkey 档):uploadDocument 内部只带 passkey 断言提交,不走冷签。 / Uploaded materials are locally written (Passkey file): uploadDocument is only submitted with passkey assertions internally, and there is no cold signature.
      await uploadDocument(auth, cidNumber, rawFile, selectedDocType);
      notice.success('文件上传成功');
      load();
    } catch (err) {
      notice.error(err, '');
    } finally {
      setUploading(false);
    }
    return false; // 阻止 antd 默认上传 / Prevent antd from uploading by default
  };

  const onDownload = async (doc: InstitutionDocument) => {
    try {
      await downloadDocument(auth, cidNumber, doc.id, doc.fileName);
    } catch (err) {
      notice.error(err, '');
    }
  };

  const onDelete = async (doc: InstitutionDocument) => {
    setDeletingBusy(true);
    try {
      // 删除资料属本地写(Passkey 档):deleteDocument 内部只带 passkey 断言提交,不走冷签。 / Deleting data is locally written (Passkey file): deleteDocument is only submitted with passkey assertions, and there is no cold signature.
      await deleteDocument(auth, cidNumber, doc.id);
      notice.success('文件已删除');
      setDeleting(undefined);
      load();
    } catch (err) {
      notice.error(err, '');
    } finally { setDeletingBusy(false); }
  };

  return (
    <DirectoryCard
      title={`资料库(${docs.length})`}
      actions={
        canWrite && (
          <div style={{ display: 'flex', gap: 8, alignItems: 'center' }}>
            <Select
              value={selectedDocType}
              onChange={setSelectedDocType}
              style={{ width: 130 }}
              options={DOC_TYPE_OPTIONS.map((t) => ({ value: t, label: t }))}
            />
            <Upload
              beforeUpload={onUpload}
              showUploadList={false}
              accept=".pdf,.doc,.docx,.jpg,.jpeg,.png,.xls,.xlsx"
            >
              <Button icon={<UploadOutlined />} loading={uploading} type="primary">
                上传文件
              </Button>
            </Upload>
          </div>
        )
      }
    >
      <Table<InstitutionDocument>
        className="onstate-list-surface"
        rowKey="id"
        loading={loading}
        dataSource={docs}
        pagination={docs.length > 10 ? { pageSize: 10, itemRender: renderPage } : false}
        columns={[
          { title: '文件名', dataIndex: 'fileName', ellipsis: true },
          {
            title: '类型',
            dataIndex: 'docType',
            width: 120,
            render: (v: string) => <Tag color={DOC_TYPE_COLORS[v] || 'default'}>{v}</Tag>,
          },
          {
            title: '大小',
            dataIndex: 'fileSize',
            width: 100,
            render: (v: number) => formatFileSize(v),
          },
          {
            title: '上传时间',
            dataIndex: 'uploadedAt',
            width: 170,
            render: (v: string) => new Date(v).toLocaleString('zh-CN'),
          },
          {
            title: '操作',
            width: 120,
            align: 'center',
            render: (_v, row) => (
              <div style={{ display: 'flex', gap: 4, justifyContent: 'center' }}>
                <Button
                  size="small"
                  type="link"
                  icon={<DownloadOutlined />}
                  onClick={() => onDownload(row)}
                />
                {canWrite && !row.filePath.startsWith('registry-db:trade-name:') && (
                  <Button size="small" danger type="link" aria-label="删除文件" icon={<DeleteOutlined />}
                    onClick={() => setDeleting(row)} />
                )}
              </div>
            ),
          },
        ]}
      />
      {deleting && <OperationModal directCancel open title="删除文件" dismissible confirmLoading={deletingBusy}
        onCancel={() => setDeleting(undefined)} onOk={() => void onDelete(deleting)}
        okText="删除" okButtonProps={{ danger: true }}><p>{deleting.fileName}</p></OperationModal>}
    </DirectoryCard>
  );
};
