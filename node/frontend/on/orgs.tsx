import { createContext, useContext, useEffect, useState, useCallback, useRef, useLayoutEffect } from 'react';
import { ApiError, request, adminHeaders, adminRequest, adminBlobRequest } from './http';
import type { AdminAuth } from './auth';
import { passkeySubmitHeaders, usePasskeyRegistration } from './auth';
import { Button, Image, Card, Descriptions, Spin, Tag, Alert, Select, Space, Typography, Checkbox, Form, Input, InputNumber, Steps, Table } from 'antd';
import { ScanOutlined } from '@ant-design/icons';
import { IdentityCidText } from '../client/cid';
import { tryEncodeCc58, IdentityCidInput } from './codes';
import { BackArrow, DirectoryPager, notice, CID_MODAL_Z_INDEX, OperationModal, RoleSelect, roleOption, useAssignmentPage, useWorkbenchLayout, type PanelFrame } from './controls';
import { ScanAccountModal, submitChainSign, useChainSign } from './signing';
import type { CSSProperties, ReactNode } from 'react';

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
  structuredTradeName?: boolean;
  accounts: InstitutionAccount[];
  /** 创建该机构的登录管理员姓、名；页面只在展示时合并。 / Create the surname and first name of the login administrator of the institution; the page is only merged when displayed. */
  creatorFamilyName?: string | null;
  creatorGivenName?: string | null;
  /** 创建者角色:FEDERAL_REGISTRY / CITY_REGISTRY / Creator role: FEDERAL_REGISTRY / CITY_REGISTRY */
  creatorInstitutionCode?: string | null;
}

export interface LegalRepresentativePhoto {
  // 与 CitizenApp 共用的照片响应保持既有 snake_case 合同。 / The photo response shared with CitizenApp maintains the existing snake_case contract.
  file_path: string;
  file_name: string;
  mime_type: string;
  file_size: number;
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
    inflight = request<CidLabelsResponse>('/api/node/cid/labels', { method: 'GET' })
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

export const EDUCATION_TYPE_LABEL: Record<EducationType, string> = {
  NATIONAL_CITIZEN_EDU_COMMITTEE: '国家公民教育委员会',
  CITY_CITIZEN_EDU_COMMITTEE: '市公民教育委员会',
  EARLY_SCHOOL: '初学',
  PRIMARY_SCHOOL: '小学',
  SECONDARY_SCHOOL: '中学',
  UNIVERSITY: '大学',
};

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
export type GovernanceRole = { roleCode: string; roleName: string; termRequired: boolean; seats: number; seatPending?: boolean; active: boolean; fixed: boolean; assignmentLocked: boolean; catalogOnly?: boolean; minAssignments: number; maxAssignments: number; permissions: GovernancePermission[]; assignments: GovernanceAssignment[] };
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
export async function getOwnInstitution(auth: AdminAuth): Promise<InstitutionDetail> { return request('/api/node/institutions/own', { method: 'GET', headers: adminHeaders(auth) }); }
const requests = new Map<string, Promise<GovernanceState>>();
export function getGovernanceState(auth: AdminAuth, cidNumber: string): Promise<GovernanceState> {
  const key = JSON.stringify([auth.accessToken, auth.personCid, auth.walletEpoch, auth.institutionCidNumber, auth.roleCodes.join(), cidNumber]);
  let pending = requests.get(key);
  if (!pending) { pending = adminRequest<GovernanceState>(`/api/node/institutions/${encodeURIComponent(cidNumber)}/governance`, auth).finally(() => requests.delete(key)); requests.set(key, pending); }
  return pending;
}
export async function prepareInstitutionGovernance(auth: AdminAuth, input: PrepareInstitutionGovernanceInput, signal?: AbortSignal): Promise<PrepareInstitutionChainOutput> {
  const fields = ['cidNumber', 'proposerRoleCode', 'roleMutations', 'assignmentChanges', 'representativeCid', 'clearLegalRepresentative', 'representativeFamilyName', 'representativeGivenName', 'policy'];
  if (Object.keys(input).some(key => !fields.includes(key))) throw new Error('管理员钱包和名单动作已停用');
  const rows=[...(input.assignmentChanges??[]).flatMap(c=>c.assignments),...(input.roleMutations??[]).flatMap(m=>m.assignments??[])];
  if(rows.some(a=>!a.personCid||Object.keys(a).some(key=>!['personCid','termStart','termEnd'].includes(key)))) throw new Error('任职只接受人员CID和任期');
  if (input.cidNumber !== auth.institutionCidNumber || (input.proposerRoleCode && !auth.roleCodes.includes(input.proposerRoleCode))) throw new Error('必须使用本次所选机构和岗位');
  const headers = await passkeySubmitHeaders(auth, { 'content-type': 'application/json' }); signal?.throwIfAborted();
  return adminRequest('/api/node/institutions/governance/prepare', auth, { method: 'POST', headers, signal, body: JSON.stringify(input) });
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
  auth?: AdminAuth;
  path?: string | null;
  name?: string | null;
};

export function LegalRepresentativePhoto(props: PhotoProps) {
  return <PhotoContent key={`${props.auth?.accessToken}|${props.auth?.institutionCidNumber}|${props.auth?.roleCodes.join()}|${props.path ?? ''}`} {...props}/>;
}

function PhotoContent({ auth, path, name }: PhotoProps) {
  const [src, setSrc] = useState('');
  const [loading, setLoading] = useState(false);
  const [failed, setFailed] = useState(false);
  const [open, setOpen] = useState(false);
  const pending = useRef<AbortController | null>(null);
  // 原照片接口固定同源路径；不向任意服务端地址发送会话凭证。
  const valid = !!path && /^\/api\/node\/institutions\/legal-representative\/photo\/[0-9a-f]{8}(?:-[0-9a-f]{4}){3}-[0-9a-f]{12}$/.test(path);
  const read = useCallback(async () => {
    if (!valid || !path || !auth) return;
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
  }, [path, valid, auth?.accessToken]);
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
    <OperationModal title="法定代表人证件照" open={open && !!src} dismissible cancelText="关闭" onCancel={() => setOpen(false)}>
      {src && <Image src={src} alt="法定代表人证件照" preview={false} style={{ maxWidth: '100%' }}/>}
    </OperationModal>
  </>;
}

// 展示本机构资料、行政范围及主要账户。 / Display the information, administrative scope and main accounts of the institution.


// 平台通用本机构信息面板。保留原有链读取、字段、样式、hooks 与交互。 / The platform is the general information panel of this institution. Retain the original chain reading, field, style, hooks and interaction.


export type OwnInstitutionInfoProps = {
  auth: AdminAuth;
  frame?: PanelFrame;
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
        <Descriptions bordered column={3} layout="horizontal" styles={{ content: { overflowWrap: 'anywhere' } }}>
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
  const representative = inst?.legalRepresentative;
  const legalRepresentative = children ?? <section aria-label="法定代表人" style={{ marginTop: 24 }}>
    <h2 style={{ margin: '0 0 16px', fontSize: 16 }}>法定代表人</h2>
    <RepresentativeInformation auth={auth} current={representative ? {
      familyName: representative.family_name, givenName: representative.given_name, personCid: representative.cid_number,
    } : null} photo={representative ? inst : null}/>
  </section>;
  return Frame
    ? <Frame title="本机构信息">{content}{legalRepresentative}</Frame>
    : <Card title="本机构信息" bordered={false} style={{ background: '#ffffff', borderRadius: 8 }}>{content}{legalRepresentative}</Card>;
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
type LocalRolePanelProps = {
    auth: AdminAuth;
    editable?: boolean;
    createOnOpen?: boolean;
    frame?: PanelFrame;
    actions?: React.ReactNode;
};

export type InstitutionGovernancePolicy = {
    externalConfiguration?: {
        path: string;
        review: (state: GovernanceState) => ConfigurationState | null | undefined;
        hasQuorum: (proofs: readonly ConfigurationSigner[]) => boolean;
    };
    officeAppointmentRoles?: (auth: AdminAuth) => string[];
    canChooseTarget?: (auth: AdminAuth) => boolean;
    canAppoint?: (auth: AdminAuth, target: GovernanceState) => boolean;
    appointmentRoles?: (auth: AdminAuth, target: GovernanceState, change?: AppointmentChange) => string[] | undefined;
    hasApprovalQuorum?: (signers: readonly ConfigurationSigner[], proofs: readonly ConfigurationSigner[]) => boolean | undefined;
};

export const InstitutionGovernancePolicyContext = createContext<InstitutionGovernancePolicy>({});

function appointmentRoles(auth: AdminAuth, target: GovernanceState, policy: InstitutionGovernancePolicy): string[] {
    const own = target.cidNumber === auth.institutionCidNumber;
    if (own) {
        return auth.roleCodes.filter(role => role === 'LR' || role === systemAdministrator);
    }
    return policy.appointmentRoles?.(auth, target) ?? [];
}

function GovernanceTarget({ props, render }: {
    props: GovernanceViewProps; render: (cid: string) => React.ReactNode;
}) {
    const [draft, setDraft] = useState('');
    const [cid, setCid] = useState(props.cidNumber);
    const policy = useContext(InstitutionGovernancePolicyContext);
    const crossGovernment = props.cidNumber === props.auth.institutionCidNumber &&
        ((policy.officeAppointmentRoles?.(props.auth).length ?? 0) > 0 || policy.canChooseTarget?.(props.auth));
    return <>
        {crossGovernment && <Space.Compact>
            <IdentityCidInput aria-label="目标机构CID" placeholder="目标机构 CID" value={draft} onChange={event => setDraft(event.target.value)}/>
            <Button onClick={() => setCid(draft.trim() || props.cidNumber)}>查询</Button>
        </Space.Compact>}
        {render(crossGovernment ? cid : props.cidNumber)}
    </>;
}

type AppointmentReviewState = ConfigurationState & { actorRoleCode: string; mode?: 0 | 1 };
const appointmentPath = '/api/node/institutions/appointment/prepare';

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

class ReviewChanged extends Error {
    constructor() { super('链上状态已变化，请重新审阅'); }
}

function reviewChanged(error: unknown): boolean {
    return error instanceof ReviewChanged || (error instanceof ApiError && error.status === 409 && error.code === 1001);
}

function checkReviewState(before: GovernanceState, current: GovernanceState) {
    const fingerprint = (state: GovernanceState) => JSON.stringify([state.registrationStateHash, state.governanceThreshold,
        state.configurationReview, state.presidentialReview, state.roles, state.representative, state.governmentOffices]);
    if (fingerprint(before) !== fingerprint(current)) throw new ReviewChanged();
}

function ConfigurationReview({ auth, state, draft, onClose, onSubmitted, onStateChanged, appointment }: {
    auth: AdminAuth;
    state: GovernanceState;
    draft: GovernanceDraft;
    onClose: () => void;
    onSubmitted: () => void;
    onStateChanged?: () => void;
    appointment?: AppointmentReviewState;
}) {
    const [selectedTarget, setTarget] = useState<number>();
    const [account, setAccount] = useState('');
    const [proofs, setProofs] = useState<ConfigurationProof[]>([]);
    const [busy, setBusy] = useState(false);
    const [expiresAt, setExpiresAt] = useState(0);
    const [submitRole, setSubmitRole] = useState<string>();
    const pending = useRef<{ requestId: string; accountId: string; signature: string } | null>(null);
    const finalized = useRef<{ blockNumber: number } | null>(null);
    const operation = useRef<AbortController | null>(null);
    const { signChain, chainSignModal } = useChainSign('机构配置签名');
    const policy = useContext(InstitutionGovernancePolicyContext);
    const external = policy.externalConfiguration;
    const externalReview = !appointment ? external?.review(state) : undefined;
    const review = appointment ?? externalReview ?? state.configurationReview;
    const signers = review?.signers ?? [];
    const target = signers.length === 1 ? 0 : selectedTarget;
    const ownRoles = signers.filter(signer => signer.personCid === auth.personCid && auth.roleCodes.includes(signer.roleCode));
    const selectedRole = appointment?.actorRoleCode ?? submitRole;
    const specializedQuorum = appointment
        ? policy.hasApprovalQuorum?.(signers, proofs)
        : externalReview ? external?.hasQuorum(proofs) : undefined;
    const ready = appointment && signers.length === 0 ? true
        : specializedQuorum !== undefined ? specializedQuorum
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
        const freshReview = externalReview ? external?.review(fresh) : fresh.configurationReview;
        if (freshReview?.stateHash !== review.stateHash) {
            throw new ReviewChanged();
        }
        if (!externalReview) buildGovernance(fresh, draft.changes, ownRoles[0]?.roleCode ?? '');
        const changes = draft.changes;
        const policy = changes.policy && { permissionChanges: changes.policy.permissionChanges, threshold: changes.policy.threshold };
        const headers = signing.phase === 'transaction'
            ? await passkeySubmitHeaders(auth, { 'content-type': 'application/json' })
            : { 'content-type': 'application/json' };
        signal.throwIfAborted();
        return adminRequest<PrepareInstitutionChainOutput & { verified?: boolean }>(
            externalReview && external ? external.path : '/api/node/institutions/configuration/prepare', auth, {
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
            if (!controller.signal.aborted) {
                // 已签的原请求仍供提交恢复，只有签名前的过期审阅需要重新发起。
                if (!pending.current && reviewChanged(error)) onStateChanged?.();
                notice.error(error, '机构配置签署失败');
            }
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
        const appliedReview = externalReview ? external?.review(applied) : applied.configurationReview;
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
      <OperationModal open title={draft.title} onCancel={onClose} zIndex={CID_MODAL_Z_INDEX.business}
        onOk={() => void submit()} confirmLoading={busy} okButtonProps={{disabled: !canSubmit}}
        okText={appointment ? '签名提交任免' : '签名提交配置'}>
        <Typography.Paragraph>机构 CID <IdentityCidText value={state.cidNumber} /></Typography.Paragraph>
        <Descriptions column={1} bordered size="small">{draft.rows.map((row, index) =>
          <Descriptions.Item key={index} label={row.label}><div>变更前 <IdentityCidText value={row.before || '无'} /></div>
            <div>变更后 <IdentityCidText value={row.after || '无'} /></div></Descriptions.Item>)}</Descriptions>
        {review && ownRoles.length > 0 ? <Space direction="vertical" style={{ width: '100%', marginTop: 16 }}>
          <Typography.Text role="status">已签 {proofs.length}/{signers.length}</Typography.Text>
          {signers.length === 1 ? <Typography.Text>{roleOption(signers[0].roleCode,
            state.roles.find(role => role.roleCode === signers[0].roleCode)?.roleName).label} · {signers[0].personCid}</Typography.Text>
            : <Select aria-label="选择签署岗位和人员" placeholder="选择签署岗位和人员" style={{ width: '100%' }}
              value={target} onChange={setTarget} disabled={busy} options={signers.map((signer, index) => ({
                value: index,
                label: `${roleOption(signer.roleCode, state.roles.find(role => role.roleCode === signer.roleCode)?.roleName).label} · ${signer.personCid}`,
              }))} optionRender={({ value, label }) => {
                const signer = signers[Number(value)];
                const signed = signer && proofs.some(proof =>
                  proof.roleCode === signer.roleCode && proof.personCid === signer.personCid);
                return <>{label}{signed && ' · 已签'}</>;
              }}/>}
          <Input aria-label="签署钱包" placeholder="签署钱包（可选）" disabled={busy || !!pending.current} value={account} onChange={event => setAccount(event.target.value)}/>
          <Button disabled={busy || !!pending.current || target === undefined} onClick={() => void collect()}>扫码签署所选岗位</Button>
          {!appointment && ownRoles.length > 1 && <Select aria-label="提交岗位" placeholder="提交岗位" value={submitRole}
            disabled={busy} onChange={setSubmitRole} options={ownRoles.map(signer => ({ value: signer.roleCode, label: roleOption(signer.roleCode, state.roles.find(role => role.roleCode === signer.roleCode)?.roleName).label }))}/>}
        </Space> : !appointment && <Alert type="info" message="当前身份没有可用的配置签署岗位"/>}
      </OperationModal>
      {chainSignModal}
    </>;
}

function ProtectedAppointmentReview({ auth, state, draft, onClose, onSubmitted, onStateChanged }: {
    auth: AdminAuth; state: GovernanceState; draft: GovernanceDraft;
    onClose: () => void; onSubmitted: () => void; onStateChanged?: () => void;
}) {
    const ownSystem = auth.institutionCidNumber === state.cidNumber &&
        ['representative', 'administrator', 'accountAdministrators', 'registryCommissioners'].includes(draft.appointment?.kind ?? '');
    const [mode, setMode] = useState<0 | 1>(() => state.configurationReview?.signers.some(signer => signer.roleCode === 'LR') ? 0 : 1);
    const policy = useContext(InstitutionGovernancePolicyContext);
    const appointmentRoleCodes = draft.appointment?.kind === 'governmentOffice' ? (policy.officeAppointmentRoles?.(auth) ?? [])
        : policy.appointmentRoles?.(auth, state, draft.appointment) ?? appointmentRoles(auth, state, policy);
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
            if (onStateChanged) {
                const fresh = await getGovernanceState(auth, state.cidNumber);
                check.signal.throwIfAborted();
                checkReviewState(state, fresh);
            }
            const stateAt = await adminRequest<{ expectedStateHash: string; signers: ConfigurationSigner[]; blockNumber: number }>(appointmentPath, auth, {
                method: 'POST', headers: {'content-type': 'application/json'}, signal: check.signal,
                body: JSON.stringify({ cidNumber: state.cidNumber, actorRoleCode: role, change: draft.appointment, mode: ownSystem ? mode : undefined }),
            });
            check.signal.throwIfAborted();
            if (onStateChanged && stateAt.blockNumber !== state.blockNumber) {
                const fresh = await getGovernanceState(auth, state.cidNumber);
                check.signal.throwIfAborted();
                checkReviewState(state, fresh);
            }
            if (!check.signal.aborted) setReview({ stateHash: stateAt.expectedStateHash, signers: stateAt.signers, actorRoleCode: role, mode: ownSystem ? mode : undefined });
        } catch (error) {
            if (!check.signal.aborted) {
                if (reviewChanged(error)) onStateChanged?.();
                notice.error(error, '任免审阅失败');
            }
        } finally {
            if (!check.signal.aborted) setBusy(false);
        }
    };
    if (review) return <ConfigurationReview auth={auth} state={state} draft={draft} appointment={review}
        onClose={onClose} onSubmitted={onSubmitted} onStateChanged={onStateChanged}/>;
    return <OperationModal open title={draft.title} onCancel={onClose} onOk={() => void prepare()} confirmLoading={busy}
        okText="审阅任免" cancelText="取消" okButtonProps={{disabled: !role}} zIndex={CID_MODAL_Z_INDEX.business}>
        <Descriptions column={1} bordered size="small">{draft.rows.map((row, index) =>
            <Descriptions.Item key={index} label={row.label}><div>变更前 <IdentityCidText value={row.before || '无'}/></div>
                <div>变更后 <IdentityCidText value={row.after || '无'}/></div></Descriptions.Item>)}</Descriptions>
        {ownSystem && <Select aria-label="系统联署方式" value={mode} onChange={setMode} disabled={busy}
            options={[{value: 0, label: '法代参与的严格多数'}, {value: 1, label: '全体系统管理员签署'}]}/>}
        <RoleSelect label="任免发起岗位" value={role} onChange={setRole} disabled={busy}
            options={roles.map(code => roleOption(code, state.roles.find(item => item.roleCode === code)?.roleName))}/>
    </OperationModal>;
}

export function GovernanceReview({ auth, state, draft, onClose, onSubmitted, onStateChanged }: {
    auth: AdminAuth;
    state: GovernanceState;
    draft: GovernanceDraft | null;
    onClose: () => void;
    onSubmitted: () => void;
    onStateChanged?: () => void;
}) {
    const [selectedRole, setRoleCode] = useState<string>();
    const [busy, setBusy] = useState(false);
    const operation = useRef<AbortController | null>(null);
    useEffect(() => () => { operation.current?.abort(); }, [auth.walletEpoch, auth.personCid, auth.roleCodes.join(), auth.institutionCidNumber, auth.accessToken, auth.accountId, state.cidNumber]);
    const { signChain, chainSignModal } = useChainSign('机构治理提案签名');
    const roles = governanceProposers(auth, state);
    const roleCode = roles.length === 1 ? roles[0].roleCode : roles.find(role => role.roleCode === selectedRole)?.roleCode;
    useEffect(() => { setRoleCode(undefined); }, [draft]);
    const submit = async () => {
        if (!draft || !roleCode)
            return;
        setBusy(true);
        const controller = new AbortController();
        operation.current = controller;
        let signatureStarted = false;
        try {
            const fresh = await getGovernanceState(auth, state.cidNumber);
            controller.signal.throwIfAborted();
            checkReviewState(state, fresh);
            if (!governanceProposers(auth, fresh).some(role => role.roleCode === roleCode))
                throw new Error('所选发起岗位已不可用');
            const input = buildGovernance(fresh, draft.changes, roleCode);
            const prepared = await prepareInstitutionGovernance(auth, input, controller.signal);
            controller.signal.throwIfAborted();
            signatureStarted = true;
            const signed = await signChain(prepared.requestId, prepared.signRequest);
            controller.signal.throwIfAborted();
            await submitChainSign(auth, prepared.requestId, signed.accountId, signed.signature);
            notice.success('治理提案已提交，等待投票通过并执行');
            onClose();
            onSubmitted();
        }
        catch (error) {
            if (!controller.signal.aborted) {
                if (!signatureStarted && reviewChanged(error)) onStateChanged?.();
                notice.error(error, '治理提案提交失败');
            }
        }
        finally {
            if (operation.current === controller && !controller.signal.aborted)
                setBusy(false);
        }
    };
    if (draft?.appointment) {
        return <ProtectedAppointmentReview auth={auth} state={state} draft={draft}
            onClose={onClose} onSubmitted={onSubmitted} onStateChanged={onStateChanged}/>;
    }
    if (draft && configurationDraft(state, draft.changes)) {
        return <ConfigurationReview auth={auth} state={state} draft={draft}
            onClose={onClose} onSubmitted={onSubmitted} onStateChanged={onStateChanged}/>;
    }
    return <>
    <OperationModal open={!!draft} title={draft?.title} onCancel={onClose} onOk={() => void submit()}
      confirmLoading={busy} okText="验证并签名提交提案" okButtonProps={{ disabled: !roleCode || !roles.length }}
      zIndex={CID_MODAL_Z_INDEX.business}>
      <Typography.Paragraph>目标机构身份CID号：<IdentityCidText value={state.cidNumber} /></Typography.Paragraph>
      <Descriptions column={1} bordered size="small">{draft?.rows.map((row, index) => <Descriptions.Item key={index} label={row.label}><div>变更前：<IdentityCidText value={row.before || '无'} /></div><div>变更后：<IdentityCidText value={row.after || '无'} /></div></Descriptions.Item>)}</Descriptions>
      <RoleSelect label="发起岗位" value={roleCode} onChange={setRoleCode} disabled={busy}
        options={roles.map(role => roleOption(role.roleCode, role.roleName))}/>
      {!roles.length && <Alert style={{ marginTop: 12 }} type="info" message="当前身份没有可用的本机构治理发起岗位"/>}
      <Alert style={{ marginTop: 16 }} type="info" message="提交的是治理提案，投票通过并执行后才生效。"/>
    </OperationModal>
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
export type AppointmentPerson = { personCid: string; familyName: string; givenName: string };
type AppointmentSlot = number | 'add';

/** 各任免弹窗共用人员区。扫码、名单和审批由各自的表单持有。 */
export function AppointmentPeople({ people, onPick, onRemove, max, disabled, details }: {
    people: { personCid: string; name: string }[];
    onPick(slot: AppointmentSlot): void;
    onRemove(index: number): void;
    max: number;
    disabled?: boolean;
    details?(index: number): ReactNode;
}) {
    return <>
      <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', gap: 8, marginBottom: 8 }}>
        <span>任职人员</span>
        <Button size="small" icon={<ScanOutlined />} style={{ height: 28, paddingInline: 8, gap: 4 }}
          disabled={disabled || people.length >= max} onClick={() => onPick('add')}>添加人员</Button>
      </div>
      <div role="group" aria-label="任职人员" style={{ display: 'grid', gap: 8 }}>
        {people.map(({ personCid, name }, index) =>
          <div key={personCid} style={{ border: '1px solid #d9d9d9', borderRadius: 6, padding: '4px 8px' }}>
            <div style={{ display: 'grid', gridTemplateColumns: 'fit-content(32%) minmax(0, 1fr) max-content', alignItems: 'center', gap: 4 }}>
              <div style={{ display: 'flex', alignItems: 'center', minWidth: 0 }}>
                <button type="button" aria-label={'移除 ' + personCid} disabled={disabled}
                  style={{ display: 'grid', placeItems: 'center', width: 24, height: 24, flexShrink: 0,
                    padding: 0, border: 0, background: 'transparent', color: '#dc2626', cursor: disabled ? 'default' : 'pointer' }}
                  onClick={() => onRemove(index)}>
                  <svg aria-hidden="true" width="13" height="13" viewBox="0 0 13 13" fill="none" stroke="currentColor" strokeWidth="1">
                    <circle cx="6.5" cy="6.5" r="6" />
                    <path d="M3 6.5h7" transform="rotate(45 6.5 6.5)" />
                    <path d="M3 6.5h7" transform="rotate(-45 6.5 6.5)" />
                  </svg>
                </button>
                <span style={{ minWidth: 0, overflowWrap: 'anywhere' }}>{name}</span>
                <span aria-hidden="true" style={{ flexShrink: 0 }}>｜</span>
              </div>
              <div style={{ minWidth: 0, textAlign: 'center', overflowWrap: 'anywhere' }}><IdentityCidText value={personCid} /></div>
              <div style={{ display: 'flex', alignItems: 'center', justifySelf: 'end' }}>
                <span aria-hidden="true">｜</span>
                <Button type="text" size="small" icon={<ScanOutlined />} disabled={disabled}
                  aria-label={'替换任职人员 ' + personCid} onClick={() => onPick(index)} />
              </div>
            </div>
            {details?.(index)}
          </div>)}
      </div>
    </>;
}

type AppointmentLookup =
    | { purpose: 'assignment' | 'configuration'; roleCode?: string }
    | { purpose: 'office'; roleCode: string; action: 'nominate' | 'apply' };

/** 新建岗位的初始任职也使用同一人员与日期编辑器。 */
export function AssignmentEditor({ auth, cidNumber, lookup, termRequired, max, rows, onChange, onIdentified, onIdentifying }: {
    auth: AdminAuth;
    cidNumber: string;
    lookup: AppointmentLookup;
    termRequired: boolean;
    max: number;
    rows: AssignmentRow[];
    onChange: (rows: AssignmentRow[]) => void;
    onIdentified?: (person: AppointmentPerson) => void;
    onIdentifying?: (identifying: boolean) => void;
}) {
    const [slot, setSlot] = useState<AppointmentSlot>();
    const [names, setNames] = useState<Record<string, AppointmentPerson | null>>({});
    const [error, setError] = useState('');
    const pending = useRef<AbortController | null>(null);
    const latest = useRef(rows);
    latest.current = rows;
    const { purpose, roleCode } = lookup;
    const action = lookup.purpose === 'office' ? lookup.action : undefined;
    const read = useCallback((input: { wallet: string } | { personCid: string }, signal: AbortSignal) => {
        const query = new URLSearchParams({ purpose, ...input });
        if (roleCode) query.set('roleCode', roleCode);
        if (action) query.set('action', action);
        return adminRequest<AppointmentPerson>(`/api/node/institutions/${encodeURIComponent(cidNumber)}/appointment/person?${query}`, auth, { signal });
    }, [auth, cidNumber, purpose, roleCode, action]);
    const people = rows.map(row => row.personCid).join('|');
    useEffect(() => () => pending.current?.abort(), [read]);
    useEffect(() => {
        if (!people) return;
        const controller = new AbortController();
        const cids = [...new Set(people.split('|'))];
        let next = 0;
        const worker = async () => {
            while (!controller.signal.aborted && next < cids.length) {
                const cid = cids[next++];
                try {
                    const person = await read({ personCid: cid }, controller.signal);
                    if (!controller.signal.aborted) setNames(current => ({ ...current, [cid]: person }));
                } catch {
                    if (!controller.signal.aborted) setNames(current => current[cid] ? current : { ...current, [cid]: null });
                }
            }
        };
        for (let index = 0; index < Math.min(cids.length, 6); index++) void worker();
        return () => controller.abort();
    }, [people, read]);
    const identify = async (target: AppointmentSlot, input: { wallet: string } | { personCid: string }) => {
        pending.current?.abort();
        const controller = new AbortController();
        pending.current = controller;
        setError('');
        try {
            const person = await read(input, controller.signal);
            if (controller.signal.aborted) return;
            const current = latest.current;
            if (current.some((row, index) => row.personCid === person.personCid && index !== target)) {
                throw new Error('同岗位人员CID不能重复');
            }
            setNames(names => ({ ...names, [person.personCid]: person }));
            onChange(target === 'add' ? [...current, { personCid: person.personCid, start: '', end: '' }]
                : current.map((row, index) => index === target ? { ...row, personCid: person.personCid } : row));
            onIdentified?.(person);
        } catch (failure) {
            if (!controller.signal.aborted) setError(failure instanceof Error ? failure.message : '人员识别失败');
        } finally {
            if (pending.current === controller && !controller.signal.aborted) {
                pending.current = null;
                setSlot(undefined);
                onIdentifying?.(false);
            }
        }
    };
    const update = (index: number, patch: Partial<AssignmentRow>) => onChange(rows.map((row, i) => i === index ? { ...row, ...patch } : row));
    return <div style={{ width: '100%' }}>
      {error && <Alert type="error" message={error} />}
      <AppointmentPeople people={rows.map(row => {
        const person = names[row.personCid];
        const name = person === undefined ? '读取姓名中' : person === null ? '姓名读取失败' : (person.familyName + person.givenName).trim() || '无姓名';
        return { personCid: row.personCid, name };
      })} max={max} onPick={target => { pending.current?.abort(); setSlot(target); onIdentifying?.(true); }}
        onRemove={index => {
            pending.current?.abort();
            setSlot(undefined);
            setError('');
            onIdentifying?.(false);
            onChange(rows.filter((_, i) => i !== index));
        }}
        details={index => termRequired && <Space wrap>
          <Input aria-label={`任期开始${index + 1}`} type="date" value={rows[index].start} onChange={e => update(index, { start: e.target.value })}/>
          <Input aria-label={`任期结束${index + 1}`} type="date" value={rows[index].end} onChange={e => update(index, { end: e.target.value })}/>
        </Space>}/>
      {slot !== undefined && <ScanAccountModal open onClose={() => { pending.current?.abort(); setSlot(undefined); onIdentifying?.(false); }}
        onResolved={wallet => void identify(slot, { wallet })}
        manual={{ label: '人员CID', placeholder: '完整人员CID', onResolved: personCid => void identify(slot, { personCid }) }}/>}
    </div>;
}
type AssignmentsViewProps = GovernanceViewProps & { frame?: PanelFrame };

export function AssignmentsView(props: AssignmentsViewProps) {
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

function AssignmentsPanel(props: AssignmentsViewProps) {
    const policy = useContext(InstitutionGovernancePolicyContext);
    const { state, error, loading, reload } = useGovernanceState(props);
    const [roleCode, setRoleCode] = useState<string>();
    const [edit, setEdit] = useState(false);
    const [rows, setRows] = useState<AssignmentRow[]>([]);
    const [representative, setRepresentative] = useState<AppointmentPerson>();
    const [name, setName] = useState({ familyName: '', givenName: '' });
    const [identifyingRepresentative, setIdentifyingRepresentative] = useState(false);
    const [vacate, setVacate] = useState(false);
    const [draft, setDraft] = useState<GovernanceDraft | null>(null);
    const { Frame: hostFrame, surfaceClass } = useWorkbenchLayout();
    const Frame = props.frame ?? hostFrame;
    const positions = (state?.roles ?? []).filter(item => !props.officesOnly
        || state?.governmentOffices?.some(office => office.roleCode === item.roleCode));
    const offices = new Map(state?.governmentOffices?.map(office => [office.roleCode, office] as const));
    const assignments = positions.flatMap(role => (role.assignments.length ? role.assignments : [undefined])
        .map(assignment => ({ role, assignment, key: `${role.roleCode}:${assignment?.personCid ?? ''}` })));
    const { start, end, pagination } = useAssignmentPage(assignments.length);
    const title = props.officesOnly ? '专用任免' : '任职管理';
    if (!state) {
        const status = <GovernanceStatus loading={loading} error={error} reload={reload}/>;
        return props.frame ? <Frame title={title}>{status}</Frame> : status;
    }
    const writable = props.canWrite !== false && (governanceProposers(props.auth, state).length > 0 ||
        (props.auth.institutionCidNumber === state.cidNumber && !!state.configurationReview?.signers.some(
            signer => signer.personCid === props.auth.personCid && props.auth.roleCodes.includes(signer.roleCode))));
    const own = props.auth.institutionCidNumber === state.cidNumber;
    const canAppoint = props.canWrite !== false && (policy.canAppoint?.(props.auth, state) ?? true)
        && appointmentRoles(props.auth, state, policy).length > 0;
    const protectedWritable = (role: GovernanceRole) => canAppoint && (role.roleCode === systemAdministrator
        || (role.roleCode === 'ACCOUNT_ADMINISTRATOR' && (own || !!policy.appointmentRoles?.(props.auth, state)?.length)));
    const canAppointOffice = props.canWrite !== false && (policy.officeAppointmentRoles?.(props.auth).length ?? 0) > 0;
    const editable = positions.filter(role => {
        if (offices.has(role.roleCode)) return canAppointOffice;
        if (props.officesOnly || !role.active) return false;
        if (role.roleCode === state.legalRoleCode) return canAppoint && role.seats === 1;
        return protectedWritable(role) || (writable && !role.assignmentLocked);
    });
    const role = editable.find(item => item.roleCode === roleCode);
    const governmentOffice = role && offices.get(role.roleCode);
    const chooseRole = (code?: string) => {
        setRoleCode(code);
        setRows(editable.find(item => item.roleCode === code)?.assignments
            .map(a => ({ personCid: a.personCid, start: dateFromDay(a.termStart), end: dateFromDay(a.termEnd) })) ?? []);
        setRepresentative(undefined);
        setName({ familyName: '', givenName: '' });
        setIdentifyingRepresentative(false);
        setVacate(false);
    };
    const review = (next: GovernanceDraft) => { setDraft(next); setEdit(false); };
    const confirm = () => {
        if (!role || governmentOffice || identifyingRepresentative) return;
        try {
            if (role.roleCode === state.legalRoleCode) {
                const current = state.representative;
                if (vacate && current) {
                    review({ title: '确认解除法定代表人任职', changes: {}, appointment: { kind: 'representative' },
                        rows: [{ label: '法定代表人', before: current.personCid, after: '空缺' }] });
                    return;
                }
                if (!representative) throw new Error('请选择拟任法定代表人');
                const { personCid } = representative;
                const familyName = representative.familyName || name.familyName.trim();
                const givenName = representative.givenName || name.givenName.trim();
                const changes = representativeChanges(state, personCid, familyName, givenName);
                review({ title: '确认法定代表人任职变更', changes,
                    appointment: { kind: 'representative', personCid, familyName, givenName },
                    rows: [
                        { label: '法定代表人', before: current ? `${current.familyName}${current.givenName} · ${current.personCid}` : '空缺', after: `${familyName}${givenName} · ${personCid}` },
                        { label: '唯一LR任职', before: role.assignments.map(a => a.personCid).join('；') || '空缺', after: personCid },
                    ] });
                return;
            }
            const protectedRole = protectedWritable(role);
            const assignments = assignmentRows(state, protectedRole &&
                role.roleCode === systemAdministrator ? { ...role, minAssignments: 0 } : role, rows);
            let appointment: AppointmentChange | undefined;
            if (protectedRole && role.roleCode === systemAdministrator) {
                const before = role.assignments.map(a => a.personCid);
                const after = assignments.map(a => a.personCid);
                const removed = before.filter(person => !after.includes(person));
                const added = after.filter(person => !before.includes(person));
                if (removed.length > 1 || added.length > 1 || removed.length + added.length === 0)
                    throw new Error('每次增加、移除或替换一名系统管理员');
                appointment = {kind: 'administrator', previous: removed[0], person: added[0]};
            }
            if (protectedRole && role.roleCode === 'ACCOUNT_ADMINISTRATOR') {
                appointment = { kind: 'accountAdministrators', people: assignments.map(row => row.personCid) };
            }
            review({ title: '确认岗位任职变更', appointment,
                changes: { assignmentChanges: [{ roleCode: role.roleCode, assignments }] },
                rows: [{ label: role.roleName, before: assignmentSummary(state, role.termRequired, role.assignments), after: assignmentSummary(state, role.termRequired, assignments) }] });
        }
        catch (e) {
            notice.error(e, '任职校验失败');
        }
    };
    return <Frame title={title} actions={<Button type="primary" disabled={!editable.length} onClick={() => {
        chooseRole(editable.length === 1 ? editable[0].roleCode : undefined);
        setEdit(true);
    }}>任职变更</Button>}>
    <Table className={surfaceClass} rowKey="key" pagination={false} dataSource={assignments.slice(start, end)} columns={[
            { title: '岗位', render: (_, { role, assignment }) => {
                const office = offices.get(role.roleCode);
                return <>{role.roleName}{office && assignment === role.assignments[0] && <GovernmentOfficeProgress office={office}/>}</>;
            } },
            { title: '任职人员', render: (_, { assignment }) => assignment ? <IdentityCidText value={assignment.personCid}/> : '—' },
            { title: '任期开始', render: (_, { role, assignment }) => !assignment ? '—' : role.termRequired ? dateFromDay(assignment.termStart) || '-' : '无任期' },
            { title: '任期结束', render: (_, { role, assignment }) => !assignment ? '—' : role.termRequired ? dateFromDay(assignment.termEnd) || '-' : '无任期' },
            { title: '状态', render: (_, { assignment }) => !assignment ? '空缺' : assignment.effective ? '有效' : assignment.active ? '未生效或已到期' : '已结束' },
            { title: '任职来源', render: (_, { assignment }) => assignment?.sourceLabel ?? '—' },
            { title: '操作', render: (_, { role, assignment }) => assignment && own && props.auth.roleCodes.includes(role.roleCode)
                    && assignment.personCid === props.auth.personCid ? <AssignmentPasskeyButton/> : null },
        ]}/>
    <DirectoryPager {...pagination} />
    <OperationModal cancelText="取消" title="任职变更" open={edit} onCancel={() => setEdit(false)}
      onOk={governmentOffice ? undefined : confirm} okButtonProps={{ disabled: !role || identifyingRepresentative }} okText="核对变更" width={800} zIndex={CID_MODAL_Z_INDEX.business}>
      {edit && <Space direction="vertical" size={16} style={{ width: '100%' }}>
        <RoleSelect label="任职岗位" value={roleCode} onChange={chooseRole}
          options={editable.map(item => roleOption(item.roleCode, item.roleName))}/>
        {role && (governmentOffice ? <GovernmentOfficePanel key={role.roleCode} office={governmentOffice}
          role={role} auth={props.auth} cidNumber={state.cidNumber} canWrite={canAppointOffice} onDraft={review}/>
          : role.roleCode === state.legalRoleCode ? <Space direction="vertical" style={{ width: '100%' }}>
              {state.representative && <Checkbox checked={vacate} onChange={event => {
                  setVacate(event.target.checked);
                  setIdentifyingRepresentative(false);
              }}>法定代表人设为空缺</Checkbox>}
              {!vacate && <>
                <AssignmentEditor key={role.roleCode} auth={props.auth} cidNumber={state.cidNumber}
                  lookup={{ purpose: 'assignment', roleCode: role.roleCode }} termRequired={false} max={1}
                  rows={representative ? [{ personCid: representative.personCid, start: '', end: '' }] : []}
                  onChange={people => { if (!people.length) setRepresentative(undefined); }}
                  onIdentifying={setIdentifyingRepresentative} onIdentified={person => {
                      setRepresentative(person);
                      setName({ familyName: '', givenName: '' });
                  }}/>
                {representative && !representative.familyName && <Input aria-label="法定代表人姓" placeholder="姓" value={name.familyName}
                  onChange={event => setName({ ...name, familyName: event.target.value })}/>}
                {representative && !representative.givenName && <Input aria-label="法定代表人名" placeholder="名" value={name.givenName}
                  onChange={event => setName({ ...name, givenName: event.target.value })}/>}
              </>}
            </Space>
          : <AssignmentEditor key={role.roleCode} auth={props.auth} cidNumber={state.cidNumber}
              lookup={{ purpose: 'assignment', roleCode: role.roleCode }} termRequired={role.termRequired} max={role.maxAssignments}
              rows={rows} onChange={setRows}/>)}
      </Space>}
    </OperationModal>
    <GovernanceReview auth={props.auth} state={state} draft={draft} onClose={() => setDraft(null)} onSubmitted={reload}
      onStateChanged={() => { setDraft(null); chooseRole(); reload(); }}/>
  </Frame>;
}

function GovernmentOfficeProgress({ office }: { office: GovernmentOffice }) {
    return <div>
        {office.voteId && <Alert type="info" message={`表决提案 ${office.voteId}`} description={office.approved
            ? '表决已通过，等待链上执行。' : '参议员或众议员可在立法模块按提案编号表决。'}/>}
        {office.procedure === 'legislature' && <Typography.Text>
            常规案驳回 {office.regularRejections}/3，重要案未通过 {office.majorRejections}/3
        </Typography.Text>}
        {office.pending && <Typography.Text>
            {office.approved ? '表决已通过' : '当前任免事项'} · {office.pending.member?.personCid || office.pending.previous}
        </Typography.Text>}
    </div>;
}

function GovernmentOfficePanel({ office, role, auth, cidNumber, canWrite, onDraft }: {
    office: GovernmentOffice; role: GovernanceRole; auth: AdminAuth; canWrite: boolean;
    cidNumber: string;
    onDraft: (draft: GovernanceDraft) => void;
}) {
    const policy = useContext(InstitutionGovernancePolicyContext);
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
            if (!previous && !person.trim()) throw new Error('请选择离任人员，或点击『添加人员』');
            const member = person.trim() ? {
                personCid: person.trim(),
                termStart: office.procedure === 'legislature' ? dayFromDate(start) : 0,
                termEnd: office.procedure === 'legislature' ? dayFromDate(end) : 0,
            } : undefined;
            review(previous, member);
        } catch (error) { notice.error(error, '任免资料无效'); }
    };
    return <Space direction="vertical" style={{ marginTop: 16 }}>
        <GovernmentOfficeProgress office={office}/>
        {canWrite && !office.voteId && (policy.officeAppointmentRoles?.(auth).length ?? 0) > 0 &&
            <Button onClick={() => {
                if (ready && office.pending) {
                    review(office.pending.previous ?? undefined, office.pending.member ?? undefined);
                } else {
                    setPrevious(undefined); setPerson(''); setStart(''); setEnd(''); setOpen(true);
                }
            }}>{title}</Button>}
        <OperationModal title={title} open={open} onCancel={() => setOpen(false)} onOk={confirm}
            okText="核对变更" cancelText="取消" zIndex={CID_MODAL_Z_INDEX.business}>
            <Space direction="vertical" style={{ width: '100%' }}>
                <Select aria-label="离任人员" placeholder="离任人员" allowClear value={previous} onChange={setPrevious}
                    style={{ width: '100%' }} options={role.assignments.filter(row => row.active)
                        .map(row => ({ value: row.personCid, label: row.personCid }))}/>
                {open && <AssignmentEditor auth={auth} cidNumber={cidNumber}
                    lookup={{ purpose: 'office', roleCode: role.roleCode, action }}
                    termRequired={office.procedure === 'legislature'} max={1}
                    rows={person ? [{ personCid: person, start, end }] : []} onChange={([member]) => {
                        setPerson(member?.personCid ?? '');
                        setStart(member?.start ?? '');
                        setEnd(member?.end ?? '');
                    }}/>}
            </Space>
        </OperationModal>
    </Space>;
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
      <span ref={text} className="permission-summary-text" style={{ flex: 1, minWidth: 0, textAlign: 'center', whiteSpace: 'nowrap', overflow: 'hidden', textOverflow: 'ellipsis', lineHeight: '20px' }}>{summary}</span>
      {overflow && <Button type="link" aria-label={`查看${role.roleName}全部权限`} onClick={onMore}
        style={{ color: '#1677ff', padding: 0, height: 20, lineHeight: '20px', flexShrink: 0 }}>更多</Button>}
    </div>;
}

export type RolesViewProps = GovernanceViewProps & {
    frame?: PanelFrame;
    localRolesPanel?: React.ComponentType<LocalRolePanelProps>;
    addLabel?: string;
    onCreateClose?: () => void;
    onCreated?: () => void;
};

export function RolesView(props: RolesViewProps) {
    // 身份或目标切换时销毁草稿和认证流程，防止旧机构变更沿用到新页面。 / Destroy the draft and authentication process when the identity or target is switched to prevent the old agency from changing to the new page.
    return <GovernanceTarget props={props} render={cid => <RolesPanel key={`${props.auth.accessToken}|${props.auth.personCid}|${props.auth.walletEpoch}|${props.auth.accountId}|${props.auth.institutionCidNumber}|${props.auth.roleCodes.join()}|${cid}`} {...props} cidNumber={cid}/>} />;
}
function RolesPanel(props: RolesViewProps) {
    const policy = useContext(InstitutionGovernancePolicyContext);
    const { Frame: hostFrame, surfaceClass } = useWorkbenchLayout();
    const Frame = props.frame ?? hostFrame;
    const { state, error, loading, reload } = useGovernanceState(props);
    const [query, setQuery] = useState('');
    const [creating, setCreating] = useState(!!props.onCreateClose);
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
        if (props.onCreateClose) return <OperationModal open title="添加岗位" onCancel={props.onCreateClose}>{status}</OperationModal>;
        return props.frame ? <Frame title="岗位管理">{status}</Frame> : status;
    }
    const own = props.auth.institutionCidNumber === state.cidNumber;
    const externalReview = policy.externalConfiguration?.review(state);
    const editingExternal = !own && !!externalReview;
    const writeReview = own ? state.configurationReview : externalReview;
    const writable = props.canWrite !== false &&
        !!writeReview?.signers.some(signer => signer.personCid === props.auth.personCid && props.auth.roleCodes.includes(signer.roleCode));
    if (props.onCreateClose && !writable) return <OperationModal open title="添加岗位" onCancel={props.onCreateClose}>
      <Alert type="info" message="当前签名钱包没有本机构的岗位配置权限" />
    </OperationModal>;
    const createDraft = () => {
        try {
            if (!name.trim() || !permissions.length || !Number.isInteger(seats) || seats! < 1 || seats! > state.maxSeats)
                throw new Error('请填写岗位名称并添加权限');
            const targets = editingExternal ? [] : assignmentRows(state, { termRequired: term, minAssignments: 0, maxAssignments: seats ?? 0 }, assignments);
            setDraft({ title: '确认岗位创建', changes: { roleMutations: [{ mutation: 'CREATE', roleName: name.trim(), termRequired: term, seats, permissions, assignments: targets }] }, rows: [{ label: '席位容量', before: '未创建', after: String(seats) }, { label: '岗位名称', before: '未创建', after: name.trim() }, { label: '岗位权限', before: '无', after: permissions.map(permissionLabel).join('；') }, { label: '任期规则', before: '无', after: term ? '要求任期' : '无任期' }, ...(editingExternal ? [] : [{ label: '初始任职', before: '无', after: assignmentSummary(state, term, targets) }])] });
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
                const targets = editingExternal ? role.assignments : assignmentRows(state, { termRequired: term, minAssignments: 0, maxAssignments: seats! }, assignments);
                if (!enabled && targets.length) throw new Error(editingExternal ? '该岗位仍有任职，请先由目标机构处理' : '停用岗位必须同案清空任职');
                setDraft({ title: editingExternal ? '确认岗位属性变更' : '确认岗位属性及任职变更', changes: { roleMutations: [{ mutation: 'CONFIGURE', roleCode: role.roleCode, seats, termRequired: term, active: enabled }], assignmentChanges: editingExternal ? undefined : [{ roleCode: role.roleCode, assignments: targets }] }, rows: [
                    { label: '席位', before: String(role.seats), after: String(seats) },
                    { label: '任期', before: role.termRequired ? '要求任期' : '无任期', after: term ? '要求任期' : '无任期' },
                    { label: '状态', before: role.active ? '启用' : '停用', after: enabled ? '启用' : '停用' },
                    ...(editingExternal ? [] : [{ label: '任职', before: assignmentSummary(state, role.termRequired, role.assignments), after: assignmentSummary(state, term, targets) }]),
                ] });
            }
            setEditing(null);
        } catch (error) { notice.error(error, '岗位校验失败'); }
    };
    const LocalRolesPanel = props.localRolesPanel;
    if (LocalRolesPanel && roleSource === 'local' && props.auth.institutionCidNumber === props.cidNumber) {
        const back = <Button onClick={() => { setRoleSource('chain'); setLocalCreate(false); }}>查看链上岗位</Button>;
        if (props.frame) return <LocalRolesPanel auth={props.auth} createOnOpen={localCreate} frame={Frame} actions={back}/>;
        return <Space direction="vertical" style={{width:'100%'}}>
            {back}<LocalRolesPanel auth={props.auth} createOnOpen={localCreate}/>
        </Space>;
    }
    return <>
    {!props.onCreateClose && <Frame title="链上岗位" actions={<Space wrap>
      {LocalRolesPanel && props.auth.institutionCidNumber === props.cidNumber && <Button onClick={() => setRoleSource('local')}>查看链下岗位</Button>}
      <Input.Search aria-label="搜索岗位名称" placeholder="搜索岗位名称" value={query} onChange={e => setQuery(e.target.value)} style={{ maxWidth: 360 }}/>
      <Button onClick={() => { setPermissionDetails(null); reload(); }}>刷新</Button>

      {own && state.configurationReview && <Button disabled={!writable} onClick={() => { setThreshold(state.governanceThreshold ?? undefined); setThresholdEditing(true); }}>治理阈值</Button>}
      <Button type="primary" disabled={!writable} onClick={() => {
          if (editingExternal) {
              setName(''); setTerm(false); setSeats(undefined); setPermissions([]); setAssignments([]); setStep(0); setCreating(true);
          } else setChoosingKind(true);
      }}>{props.addLabel ?? '新增岗位'}</Button>
    </Space>}>
    <Table className={surfaceClass} rowKey="roleCode" pagination={false} tableLayout="fixed" scroll={{ x: 960 }} dataSource={state.roles.filter(r => r.roleName.includes(query))} columns={[
            { title: '岗位名称', align: 'center', dataIndex: 'roleName', width: 160 }, { title: '席位容量', align: 'center', dataIndex: 'seats', width: 88 }, { title: '岗位类型', align: 'center', width: 100, render: (_, r) => r.fixed ? '固定岗位' : '自定义' },
            { title: '权限摘要', align: 'center', render: (_, r) => <PermissionSummary role={r} onMore={() => setPermissionDetails(r)}/> },
            { title: '有效任职', align: 'center', width: 88, render: (_, r) => `${r.assignments.filter(a => a.effective).length} 人` },
            { title: '任期规则', align: 'center', width: 100, render: (_, r) => r.termRequired ? '有任期' : '无任期' },
            { title: '操作', align: 'center', width: 200, render: (_, r) => <Space><Button type="link" onClick={() => { setSelected(r); setMode('view'); }}>查看</Button>{(writable && writeReview) && !r.fixed && r.roleCode.startsWith('R_') && <><Button type="link" onClick={() => openEdit(r, 'attributes')}>配置</Button></>}{(writable && writeReview) && !r.fixed && r.roleCode.startsWith('R_') && <Button type="link" onClick={() => openEdit(r, 'permissions')}>权限</Button>}{writable && (r.active || editingExternal) && !r.fixed && <><Button type="link" onClick={() => { setSelected(r); setMode('rename'); setName(r.roleName); }}>改名</Button><Button type="link" danger onClick={() => remove(r)}>删除</Button></>}</Space> },
        ]}/>
    </Frame>}
    <OperationModal title="全部权限" open={!!permissionDetails} onCancel={() => setPermissionDetails(null)} zIndex={CID_MODAL_Z_INDEX.business} dismissible cancelText="关闭">
      <Typography.Text strong>{permissionDetails?.roleName}</Typography.Text>
      {permissionDetails?.permissions.length ? <ol style={{ marginTop: 16, paddingLeft: 24 }}>
        {permissionDetails.permissions.map((permission, index) => <li key={index} style={{ padding: '4px 0', overflowWrap: 'anywhere' }}>{permissionLabel(permission)}</li>)}
      </ol> : <p>无业务权限</p>}
    </OperationModal>
    <OperationModal title="选择岗位类型" open={choosingKind} onCancel={() => setChoosingKind(false)} dismissible>
      <Space>
        <Button onClick={() => {
            setChoosingKind(false); setName(''); setTerm(false); setSeats(undefined);
            setPermissions([]); setAssignments([]); setStep(0); setCreating(true);
        }}>链上岗位</Button>
        {writable && <Button onClick={() => {
            setChoosingKind(false); setLocalCreate(true); setRoleSource('local');
        }}>链下岗位</Button>}
      </Space>
    </OperationModal>
    <OperationModal title="创建岗位" open={creating} onCancel={props.onCreateClose ?? (() => setCreating(false))} width={820} zIndex={CID_MODAL_Z_INDEX.business}
      okText={step < (editingExternal ? 1 : 2) ? '下一步' : '核对变更'} onOk={() => {
        if (step >= (editingExternal ? 1 : 2)) { createDraft(); return; }
        if (step === 0 && !name.trim()) { notice.error(new Error('请填写岗位名称')); return; }
        setStep(step + 1);
      }}>
      {step > 0 && <Button type="link" icon={<BackArrow />} onClick={() => setStep(step - 1)}>上一步</Button>}
      <Steps size="small" current={step} items={[{ title: '基本信息' }, { title: '权限与任期' }, ...(editingExternal ? [] : [{ title: '可选初始任职' }])]}/>
      {step === 0 && <Form layout="vertical"><Form.Item label="岗位名称"><Input aria-label="新岗位名称" maxLength={128} value={name} onChange={e => setName(e.target.value)}/></Form.Item><Form.Item label="席位数量"><InputNumber aria-label="新岗位席位数量" min={1} max={state.maxSeats} precision={0} value={seats} onChange={v => setSeats(v ?? undefined)}/></Form.Item></Form>}
      {step === 1 && <Space direction="vertical" style={{ width: '100%', marginTop: 16 }}><Checkbox checked={term} onChange={e => setTerm(e.target.checked)}>要求任期</Checkbox>
        <PermissionEditor permissions={permissions} onChange={setPermissions} moduleTag={state.moduleTag}/>
      </Space>}
      {creating && step === 2 && <AssignmentEditor auth={props.auth} cidNumber={state.cidNumber}
        lookup={{ purpose: 'configuration' }} termRequired={term} max={seats ?? 0} rows={assignments} onChange={setAssignments}/>}
    </OperationModal>
    <OperationModal open={!!selected} title={mode === 'view' ? '岗位详情' : '岗位改名'} onCancel={() => setSelected(null)} zIndex={CID_MODAL_Z_INDEX.business} dismissible={mode === 'view'} onOk={mode === 'view' ? undefined : () => {
            if (!selected)
                return;
            if (!name.trim()) {
                notice.error(new Error('请填写岗位名称'));
                return;
            }
            setDraft({ title: '确认岗位改名', changes: { roleMutations: [{ mutation: 'RENAME', roleCode: selected.roleCode, roleName: name.trim() }] }, rows: [{ label: '岗位名称', before: selected.roleName, after: name.trim() }] });
            setSelected(null);
        }} cancelText={mode === 'view' ? '关闭' : '取消'} okText="核对变更">
      {mode === 'view' ? <><p>岗位名称：{selected?.roleName}</p><p>权限：{selected?.permissions.map(permissionLabel).join('；') || '无'}</p></> : <Input aria-label="新岗位名称" value={name} onChange={e => setName(e.target.value)} maxLength={128}/>}
    </OperationModal>
    <OperationModal cancelText="取消" open={!!editing} title={editing?.kind === 'permissions' ? '原生权限政策' : editingExternal ? '岗位属性' : '岗位属性及任职'} onCancel={() => setEditing(null)} onOk={finishEdit} okText="核对变更" width={820} zIndex={CID_MODAL_Z_INDEX.business}>
      {editing?.kind === 'permissions' ? <PermissionEditor permissions={permissions} onChange={setPermissions} moduleTag={state.moduleTag}/> : <Space direction="vertical" style={{ width: '100%' }}>
        <Form.Item label="目标席位"><InputNumber aria-label="目标席位" min={1} max={state.maxSeats} precision={0} value={seats} onChange={value => setSeats(value ?? undefined)}/></Form.Item>
        <Checkbox checked={term} onChange={event => setTerm(event.target.checked)}>要求任期</Checkbox>
        <Checkbox checked={enabled} onChange={event => setEnabled(event.target.checked)}>启用岗位</Checkbox>
        {!editingExternal && editing && <>
          <AssignmentEditor auth={props.auth} cidNumber={state.cidNumber} lookup={{ purpose: 'configuration', roleCode: editing.role.roleCode }}
            termRequired={term} max={seats ?? 0} rows={assignments} onChange={setAssignments}/>
          <Button danger onClick={() => setAssignments([])}>清空本次目标任职</Button>
        </>}
      </Space>}
    </OperationModal>
    <OperationModal cancelText="取消" title="共同治理阈值" open={thresholdEditing} onCancel={() => setThresholdEditing(false)} zIndex={CID_MODAL_Z_INDEX.business} onOk={() => {
        if (!Number.isInteger(threshold) || threshold! < 2) { notice.error(new Error('共同阈值必须至少为2')); return; }
        setDraft({ title: '确认共同阈值政策', changes: { policy: { permissionChanges: [], threshold } }, rows: [{ label: '共同阈值', before: String(state.governanceThreshold), after: String(threshold) }] });
        setThresholdEditing(false);
    }} okText="核对变更"><InputNumber aria-label="共同阈值" min={2} precision={0} value={threshold} onChange={value => setThreshold(value ?? undefined)}/></OperationModal>

    <GovernanceReview auth={props.auth} state={state} draft={draft} onClose={() => { setDraft(null); props.onCreateClose?.(); }} onSubmitted={() => { reload(); props.onCreated?.(); }}/>
  </>;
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

// 机构管理只展示当前法定代表人资料。
export function RepresentativeInformation({ auth, current, photo }: {
  auth?: AdminAuth;
  current?: GovernanceState['representative'];
  photo?: Pick<Institution, 'photoPath' | 'photoName'> | null;
}) {
  return <div style={{ display: 'flex', flexWrap: 'wrap', gap: 24, alignItems: 'flex-start' }}>
    <div style={{ flexShrink: 0 }}>
      <LegalRepresentativePhoto auth={auth} path={photo?.photoPath} name={photo?.photoName}/>
    </div>
    <Descriptions bordered column={1} size="small" layout="horizontal"
      style={{ flex: '1 1 320px', minWidth: 0 }}
      styles={{ label: { width: 120 }, content: { overflowWrap: 'anywhere' } }}>
      <Descriptions.Item label="姓名">{current ? current.familyName + current.givenName : '暂无法定代表人'}</Descriptions.Item>
      <Descriptions.Item label="身份CID号"><IdentityCidText value={current?.personCid ?? '-'}/></Descriptions.Item>
    </Descriptions>
  </div>;
}
