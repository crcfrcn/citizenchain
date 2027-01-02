import { OperationModal, roleOption } from '@citizenchain/onstate-platform/controls/modalStack';
// 注册局公民工作台，负责公民档案、身份和办理流程。
import dayjs from 'dayjs';
import type { AdminAuth } from '@citizenchain/onstate-platform/authentication/types';
import { assertPasskey, PASSKEY_ASSERTION_HEADER } from '@citizenchain/onstate-platform/authentication/passkeyClient';
import { passkeySubmitHeaders } from '@citizenchain/onstate-platform/authentication/security';
import { adminHeaders, adminRequest, ApiError, request, RequestTimeoutError } from '@citizenchain/onstate-platform/http';
import { cloneElement, isValidElement, useEffect, useMemo, useState, useCallback, useRef } from 'react';
import { Alert, Button, DatePicker, Form, Input, Select, Switch, Card, ConfigProvider, Descriptions, Space, Table, Tag, Typography, Upload } from 'antd';
import type { Dayjs } from 'dayjs';
import { getCidMeta, listCidCities, listCidTowns, registrationOffices, saveRegistrationDetails, setFinalizedDirectoryBlock, useScope, type CidCityItem, type CidProvinceItem, type CidTownItem } from './regions';
import { notice } from '@citizenchain/onstate-platform/controls/notice';
import { submitChainSign, useChainSign } from '@citizenchain/onstate-platform/qr/useChainSign';
import { IdentityCidText } from '@citizenchain/onstate-platform/codes/identityCid';
import { encodeCc58 } from '@citizenchain/onstate-platform/codes/cc58';
import type { CSSProperties } from 'react';
import { CloudUploadOutlined, DeleteOutlined, DownloadOutlined, EditOutlined, ScanOutlined, UploadOutlined } from '@ant-design/icons';
import type { UploadFile } from 'antd/es/upload/interface';
import { DirectoryCard, DirectoryPager, DirectorySearch, directoryListStyle, glassCardHeadStyle, glassCardStyle, useDirectoryCursor, useDirectorySize } from '@citizenchain/onstate-platform/controls/cardStyles';
import { CitizenSignatureModal } from '@citizenchain/onstate-platform/qr/CitizenSignatureModal';
import { ScanAccountModal } from '@citizenchain/onstate-platform/qr/ScanAccountModal';
import type { ColumnsType } from 'antd/es/table';
import { useAuth } from '@citizenchain/onstate-platform/authentication/useAuth';
import type { PaginationProps } from 'antd';
import leftArrow from '../../../assets/icons/left.svg?url';
import rightArrow from '../../../assets/icons/right.svg?url';

const backArrow = <img src={leftArrow} width={12} height={12} alt="" aria-hidden="true" />;
// 双向翻页和跳页复用原按钮，只换方向图标。
const renderPage: PaginationProps['itemRender'] = (_page, type, button) => {
  if (!isValidElement(button)) return button;
  if (type === 'prev' || type === 'jump-prev') return cloneElement(button, undefined, backArrow);
  if (type === 'next' || type === 'jump-next') return cloneElement(button, undefined, <img src={rightArrow} width={16} height={16} alt="" aria-hidden="true" />);
  return button;
};


// 调用公民录入、编辑、身份查询及办理签名接口。 / Call the interface of citizen entry, editing, identity inquiry and signature processing.


const registryRoleLabels: Record<string, string> = {
  FEDERAL_REGISTRY_COMMISSIONER: '联邦注册局专员',
  CITY_REGISTRY_COMMISSIONER: '市注册局专员',
  LR: '法定代表人',
  SYSTEM_ADINISTRATOR: '系统管理员',
};

export type CitizenState = 'NORMAL' | 'REVOKED';
export type CitizenSex = 'MALE' | 'FEMALE';
export type CitizenOnchainIdentityLevel = 'real_name' | 'voting' | 'candidate';

function jsonAdminHeaders(auth: AdminAuth): Record<string, string> {
  return {
    'content-type': 'application/json',
    ...Object.fromEntries(new Headers(adminHeaders(auth)).entries()),
  };
}

export type CitizenRow = {
  id: number;
  cidNumber: string;
  passportNo: string;
  familyName: string;
  givenName: string;
  citizenSex: CitizenSex;
  citizenBirthDate: string;
  accountId?: string | null;
  bindingBlockNumber?: number | null;
  bindingBlockHash?: string | null;
  citizenStatus: CitizenState;
  votingEligible: boolean;
  voteStatus: CitizenState;
  identityStatus: CitizenState;
  passportValidFrom: string;
  passportValidUntil: string;
  statusUpdatedAt?: number;
  provinceCode: string;
  cityCode: string;
  townCode: string;
  provinceName?: string;
  cityName?: string;
  townName?: string;
  birthProvinceCode: string;
  birthCityCode: string;
  birthTownCode: string;
  birthProvinceName?: string;
  birthCityName?: string;
  birthTownName?: string;
  archiveHash?: string;
  onchainTxHash?: string;
  onchainBlockNumber?: number;
  onchainAt?: string;
};

export type PageResult<T> = {
  items: T[];
  pageSize: number;
  nextCursor?: string | null;
  hasMore: boolean;
};

/** 人主体类型:CTZN(公民)/ NATP(居民)。 / Human subject type: CTZN (citizen)/ NATP (resident). */
export type CitizenType = 'CTZN' | 'NATP';

/**
 * 占号 prepare 请求 DTO。占即绑:仅人主体类型必填，办理权限由后端按当前会话判断, / Occupy the number prepare request DTO. Occupy and bind: only the main body type is required, and the processing authority is judged by the back-end according to the current session.
 * 姓名/性别/出生/护照等档案占号后为空、后续经「编辑资料」补齐(与后端 AdminCreateCitizenInput 对齐)。 / The name/gender/birth/passport and other files are empty after the number is occupied, and the follow-up will be supplemented by "edited information" (aligned with the back-end AdminCreateCitizenInput).
 */
export type CreateCitizenInput = {
  provinceName?: string;
  cidType: CitizenType;
  accountIds: [string, string, string];
  actorRoleCode?: string;
};

/** 直接录入公民返回 DTO。 / Directly enter the citizen to return to DTO. */
export type CreateCitizenResult = {
  id: number;
  cidNumber: string;
  passportNo: string;
  familyName: string;
  givenName: string;
  citizenSex: CitizenSex;
  citizenBirthDate: string;
  citizenStatus: CitizenState;
  votingEligible: boolean;
  accountId?: string | null;
  passportValidFrom: string;
  passportValidUntil: string;
  provinceCode: string;
  cityCode: string;
  townCode: string;
  birthProvinceCode: string;
  birthCityCode: string;
  birthTownCode: string;
  archiveHash?: string;
};

export type PrepareCitizenOnchainResult = {
  cidNumber: string;
  identityLevel: CitizenOnchainIdentityLevel;
  accountId: string;
  payloadHex: string;
  signRequest: string;
  actionLabelZh: string;
  expiresAt: number;
};

export type CompleteCitizenOnchainResult = {
  requestId: string;
  cidNumber: string;
  identityLevel: CitizenOnchainIdentityLevel;
  accountId: string;
  chainAction: number;
  callDataHex: string;
  citizenSignature: string;
  identitySignRequest: string;
  expiresAt: number;
};

export const CITIZEN_DOCUMENT_TYPES = ['护照相片', '出生证明', '监护人护照', '证件照片', '其他材料'] as const;

export type CitizenDocumentType = (typeof CITIZEN_DOCUMENT_TYPES)[number];

export type CitizenDocument = {
  id: number;
  cidNumber: string;
  fileName: string;
  documentType: CitizenDocumentType;
  fileSize: number;
  fileHash: string;
  uploaderAccountId: string;
  uploadedAt: string;
};

export interface LegalRepresentativeCitizenSearchContext {
  targetCidNumber?: string;
  provinceName?: string;
  cityName?: string;
  subjectProperty?: string;
  institution?: string;
  educationType?: string;
  parentCidNumber?: string;
}

export type CitizenIdentityDisplay = 'ANONYMOUS' | 'REAL_NAME' | 'VOTING' | 'CANDIDATE' | 'REVOKED';

export type CitizenChainLookup = {
  cidNumber: string;
  status: 'MISSING' | 'ACTIVE' | 'REVOKED';
  identityLevel: CitizenIdentityDisplay | null;
  availableForRealName?: boolean;
};

type CitizenPage = PageResult<CitizenListRow> & {
  registrars: Record<string, string | null>;
  chainLookup: CitizenChainLookup | null;
  identityLevels?: Record<string, CitizenIdentityDisplay>;
  chainUnavailable: boolean;
};

export async function listCitizens(
  auth: AdminAuth,
  cidNumber: string,
  cursor?: string | null,
  pageSize = 50,
): Promise<CitizenPage> {
  const params = new URLSearchParams({ pageSize: String(pageSize) });
  setFinalizedDirectoryBlock(auth, params);
  if (cidNumber) params.set('cidNumber', cidNumber);
  if (cursor) params.set('cursor', cursor);
  return request<CitizenPage>(`/api/onstate/registry/citizens?${params.toString()}`, {
    headers: adminHeaders(auth),
  });
}

/**
 * 编辑公民资料输入。 / Edit the input of citizen information.
 *
 * 可变:姓、名、居住市、居住镇、选举资格。不可变(现实不可变,初始化后锁定): / Variable: surname, first name, city of residence, town of residence, election qualification. Immutable (reality is unchangeable, pinned after initialization):
 * 性别/出生日期/出生地;护照号与有效期由服务端在出生日期就绪时确定性签发,不在此提交。 / Gender/date of birth/place of birth; passport number and validity period are issued by the server when the date of birth is ready, and are not submitted here.
 * 居住省(= CID 省)与身份 CID 不变;跨省居住迁移属"跨地区",后续单独处理。 / The province of residence (= CID province) and the identity CID remain unchanged; cross-provincial residence migration is "cross-regional", and it will be handled separately in the future.
 */
export type EditCitizenInput = {
  provinceName?: string;
  actorRoleCode?: string;
  familyName: string;
  givenName: string;
  citizenSex: CitizenSex | '';
  citizenBirthDate: string;
  birthProvinceCode: string;
  birthCityCode: string;
  birthTownCode: string;
  cityCode: string;
  townCode: string;
  votingEligible: boolean;
};

/** 编辑/补齐公民本地档案(不可变字段锁定),返回最新档案行。 / Edit/complenish the citizen's local file (immutable field pinned) and return to the latest file line. */
export async function editCitizen(
  auth: AdminAuth,
  cidNumber: string,
  payload: EditCitizenInput,
): Promise<CitizenRow> {
  return adminRequest<CitizenRow>(
    `/api/onstate/registry/citizens/${encodeURIComponent(cidNumber)}/edit`,
    auth,
    {
      method: 'POST',
      headers: await passkeySubmitHeaders(auth, { 'content-type': 'application/json' }),
      body: JSON.stringify(payload),
    },
  );
}

export async function searchLegalRepresentativeCitizens(
  auth: AdminAuth,
  q: string,
  context: LegalRepresentativeCitizenSearchContext,
  pageSize = 20,
): Promise<string[]> {
  const params = new URLSearchParams({
    q: q.trim(),
    pageSize: String(pageSize),
  });
  Object.entries(context).forEach(([key, value]) => {
    const trimmed = typeof value === 'string' ? value.trim() : '';
    if (trimmed) params.set(key, trimmed);
  });
  return request<string[]>(`/api/onstate/registry/citizens/legal-representatives?${params.toString()}`, {
    headers: adminHeaders(auth),
  });
}

/**
 * 发号后为三个指定钱包分别生成授权二维码。 / Issue the CID and generate authorization requests for all three named wallets.
 * 此步不落任何档案 —— 公民占号签名回来 → 段2 组装 occupy_cid → / This step does not drop any files - the citizen's signature comes back → Section 2 Assembly occupy_cid →
 * 管理员冷签交易 finalized+ExtrinsicSuccess 且同块状态核验通过后才建档。 / The administrator's cold signing transaction is finalized+ExtrinsicSuccess and the same block status verification is passed before the file is established.
 */
export type PrepareCitizenOccupyResult = {
  requestId: string;
  cidNumber: string;
  citizenSignRequests: string[];
  expiresAt: number;
};

/** 占号 submit(段2)返回:管理员冷签 QR(段3 chain/submit 用)。 / Account number submit (segment 2) return: administrator cold sign QR (for segment 3 chain/submit). */
export type SubmitCitizenOccupyResult = {
  requestId: string;
  cidNumber: string;
  signRequest: string;
  expiresAt: number;
};

/** 为指定新钱包生成完整换绑授权二维码。 / Generate a full rebind request for the named new wallet. */
export type PrepareCitizenRebindResult = {
  requestId: string;
  cidNumber: string;
  walletSignRequest: string;
  expiresAt: number;
};

/** 换绑 submit(段2)返回:管理员冷签 QR。 / Change the binding submit (section 2) return: administrator cold sign QR. */
export type SubmitCitizenRebindResult = {
  requestId: string;
  cidNumber: string;
  signRequest: string;
  expiresAt: number;
};

/** 所有注册局可见的 finalized CID 公开绑定，不包含任何链下公民档案。 / The public binding of finalized CID visible to all registries does not include any off-chain citizen files. */
export type FinalizedCitizenBinding = {
  profile?: Partial<Pick<CitizenRow,
    'familyName' | 'givenName' | 'citizenSex' | 'citizenBirthDate' | 'passportValidFrom' | 'passportValidUntil' |
    'provinceCode' | 'cityCode' | 'townCode' | 'provinceName' | 'cityName' | 'townName' |
    'birthProvinceCode' | 'birthCityCode' | 'birthTownCode' | 'birthProvinceName' | 'birthCityName' | 'birthTownName'>>;
  cidNumber: string;
  cidStatus: 'ACTIVE' | 'REVOKED';
  bindingActive: boolean;
  accountId?: string | null;
  backups: [string, string] | null;
  supportsRealName?: boolean;
  chainNowSeconds?: number;
  realNameIdentity?: boolean;
  votingIdentity: boolean;
  candidateIdentity: boolean;
  registrarCidNumber?: string | null;
  finalizedBlockNumber: number;
  finalizedBlockHash: string;
  genesisHash: string;
};

/** 吊销 prepare 返回:冷签 QR。 / Revoke prepare Return: cold signature QR. */
export type PrepareCitizenRevokeResult = {
  requestId: string;
  cidNumber: string;
  signRequest: string;
  expiresAt: number;
};

/**
 * 占号段1 prepare:后端发号,返回给公民本人钱包/公民App 的域签名占号 QR(占即绑)。 / Occupy segment 1 prepare: the back-end issues the number and returns it to the citizen's wallet/CitizenApp's domain signature QR (occupy is tied).
 * 此步不落任何档案 —— 公民签名回来后走段2、段3 进块才建匿名记录。 / This step does not leave any files - after the citizen's signature comes back, go through paragraph 2 and paragraph 3 to enter the block to build an anonymous record.
 */
export async function prepareCitizenOccupy(
  auth: AdminAuth,
  payload: CreateCitizenInput,
): Promise<PrepareCitizenOccupyResult> {
  // 链上写(occupy_cid)= passkey + 冷签:prepare 段消费一次 passkey 断言(冷签在段3 chain/submit)。 / Write on the chain (occupy_cid) = passkey + cold sign: prepare segment consumes passkey assertions once (cold sign in paragraph 3 chain/submit).
  const assertion = await assertPasskey(auth);
  const headers = { ...jsonAdminHeaders(auth), [PASSKEY_ASSERTION_HEADER]: assertion };
  return request<PrepareCitizenOccupyResult>('/api/onstate/registry/citizens', {
    method: 'POST',
    headers,
    body: JSON.stringify(payload),
  });
}

/**
 * 占号段2 submit:回传公民钱包的占号签名(account_id + occupy_signature), / Occupy segment 2 submit: return the account signature of CitizenWallet (account_id + occupy_signature),
 * 后端验签 → 组装 occupy_cid 占即绑交易 → 返回管理员冷签 QR(段3 用)。 / Back-end signature verification → assemble occupy_cid to bind the transaction → return to the administrator's cold signature QR (for section 3).
 */
export async function submitCitizenOccupy(
  auth: AdminAuth,
  requestId: string,
  signatures: string[],
): Promise<SubmitCitizenOccupyResult> {
  return request<SubmitCitizenOccupyResult>('/api/onstate/registry/citizens/occupy/submit', {
    method: 'POST',
    headers: jsonAdminHeaders(auth),
    body: JSON.stringify({ requestId, signatures }),
  });
}

/**
 * 换绑段1 prepare:直接按链上 finalized 绑定真源发起。 / Change binding section 1 prepare: directly press the finalized binding on the chain to initiate the real source.
 * 详情办理权限按链上登记归属校验。 / Registry operations use the recorded on-chain registrar.
 * 最终辖区权限由 Runtime 统一裁决。新钱包签名，不要求当前钱包。 / The final jurisdictional authority is decided by Runtime. The signature of the new wallet does not require the current wallet.
 */
export async function prepareCitizenRebind(
  auth: AdminAuth,
  cidNumber: string,
  slot: number,
  newAccountId: string,
): Promise<PrepareCitizenRebindResult> {
  // 链上写(registrar_rebind_cid)= passkey + 冷签:prepare 段消费一次 passkey 断言(冷签在段3)。 / On-chain writing (registrar_rebind_cid) = passkey + cold signature: prepare segment consumes one passkey assertions (cold signature in paragraph 3).
  const assertion = await assertPasskey(auth);
  const headers = { ...jsonAdminHeaders(auth), [PASSKEY_ASSERTION_HEADER]: assertion };
  return request<PrepareCitizenRebindResult>('/api/onstate/registry/citizens/rebind/prepare', {
    method: 'POST',
    headers,
    body: JSON.stringify({ cidNumber, slot, newAccountId }),
  });
}

/**
 * 换绑段2 submit:回传新钱包的换绑签名(new_account_id + new_account_signature), / Change binding paragraph 2 submit: return the binding signature of the new wallet (new_account_id + new_account_signature),
 * 后端验签 → 组装 registrar_rebind_cid → 返回管理员冷签 QR(段3 用)。 / Back-end signature verification → Assemble registrar_rebind_cid → Return to the administrator's cold signature QR (for section 3).
 */
export async function submitCitizenRebind(
  auth: AdminAuth,
  requestId: string,
  newAccountId: string,
  newAccountSignature: string,
  currentAccountId?: string,
  currentAccountSignature?: string,
): Promise<SubmitCitizenRebindResult> {
  return request<SubmitCitizenRebindResult>('/api/onstate/registry/citizens/rebind/submit', {
    method: 'POST',
    headers: jsonAdminHeaders(auth),
    body: JSON.stringify({
      requestId: requestId,
      newAccountId: newAccountId,
      newAccountSignature: newAccountSignature,
      ...(currentAccountId ? { currentAccountId: currentAccountId } : {}),
      ...(currentAccountSignature
        ? { currentAccountSignature: currentAccountSignature }
        : {}),
    }),
  });
}

export async function fetchFinalizedCitizenBinding(
  auth: AdminAuth,
  cidNumber: string,
  signal?: AbortSignal,
): Promise<FinalizedCitizenBinding> {
  return request<FinalizedCitizenBinding>(
    `/api/onstate/registry/citizens/${encodeURIComponent(cidNumber)}/binding`,
    { headers: adminHeaders(auth), signal, reportTimeout: true },
  );
}

/**
 * 吊销 prepare:登记表墓碑(号永不复用),最严档 PASSKEY_COLD_SIGN grant。 / Revocation prepare: registration form tombstone (number will never be reused), the strictest PASSKEY_COLD_SIGN grant.
 * 返回冷签 QR,回签后同样走 core 统一提交入口。 / Return to the cold signature QR, and after signing back, go to the core unified submission entrance.
 */
export async function prepareCitizenRevoke(
  auth: AdminAuth,
  cidNumber: string,
): Promise<PrepareCitizenRevokeResult> {
  const assertion = await assertPasskey(auth);
  const headers = { ...jsonAdminHeaders(auth), [PASSKEY_ASSERTION_HEADER]: assertion };
  return request<PrepareCitizenRevokeResult>(
    `/api/onstate/registry/citizens/${encodeURIComponent(cidNumber)}/onchain/revoke/prepare`,
    {
      method: 'POST',
      headers,
      body: JSON.stringify({}),
    },
  );
}

export async function prepareCitizenOnchainSignature(
  auth: AdminAuth,
  cidNumber: string,
  accountId: string,
  identityLevel: CitizenOnchainIdentityLevel,
): Promise<PrepareCitizenOnchainResult> {
  // 此阶段只准备公民授权，Passkey 留到 complete 创建管理员冷签会话时验证。 / At this stage, only citizen authorization is prepared, and Passkey is left for verification when the complete creates the administrator's cold signature session.
  const headers = jsonAdminHeaders(auth);
  return request<PrepareCitizenOnchainResult>(
    `/api/onstate/registry/citizens/${encodeURIComponent(cidNumber)}/onchain/prepare`,
    {
      method: 'POST',
      headers,
      body: JSON.stringify({
        accountId,
        identityLevel: identityLevel,
      }),
    },
  );
}

export async function completeCitizenOnchainSignature(
  auth: AdminAuth,
  cidNumber: string,
  accountId: string,
  identityLevel: CitizenOnchainIdentityLevel,
  signResponse: string,
): Promise<CompleteCitizenOnchainResult> {
  const assertion = await assertPasskey(auth);
  const headers = { ...jsonAdminHeaders(auth), [PASSKEY_ASSERTION_HEADER]: assertion };
  return request<CompleteCitizenOnchainResult>(
    `/api/onstate/registry/citizens/${encodeURIComponent(cidNumber)}/onchain/complete`,
    {
      method: 'POST',
      headers,
      body: JSON.stringify({
        accountId,
        identityLevel: identityLevel,
        signResponse: signResponse,
      }),
    },
  );
}

export async function listCitizenDocuments(
  auth: AdminAuth,
  cidNumber: string,
): Promise<CitizenDocument[]> {
  return adminRequest<CitizenDocument[]>(
    `/api/onstate/registry/citizens/${encodeURIComponent(cidNumber)}/documents`,
    auth,
  );
}

// 公民资料库独立于机构资料库,字段名使用 document_type,不复用机构 doc_type。 / The citizen database is independent of the institutional database. The field name uses document_type, and the institutional doc_type is not reused.
export async function uploadCitizenDocument(
  auth: AdminAuth,
  cidNumber: string,
  file: File,
  documentType: CitizenDocumentType,
): Promise<CitizenDocument> {
  const formData = new FormData();
  formData.append('file', file);
  formData.append('document_type', documentType);
  return adminRequest<CitizenDocument>(
    `/api/onstate/registry/citizens/${encodeURIComponent(cidNumber)}/documents`,
    auth,
    {
      method: 'POST',
      headers: await passkeySubmitHeaders(auth),
      body: formData,
    },
  );
}

export async function downloadCitizenDocument(
  auth: AdminAuth,
  cidNumber: string,
  docId: number,
  fileName: string,
): Promise<void> {
  const resp = await fetch(
    `/api/onstate/registry/citizens/${encodeURIComponent(cidNumber)}/documents/${docId}/download`,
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

export async function deleteCitizenDocument(
  auth: AdminAuth,
  cidNumber: string,
  docId: number,
): Promise<void> {
  await adminRequest<string>(
    `/api/onstate/registry/citizens/${encodeURIComponent(cidNumber)}/documents/${docId}`,
    auth,
    { method: 'DELETE', headers: await passkeySubmitHeaders(auth) },
  );
}

// 编辑或补齐公民档案，并锁定已存在的不可变身份字段。 / Edit or complete the citizen file, and pinned the existing immatable identity fields.


type CitizenDetailRow = Pick<CitizenRow, 'cidNumber'> & Partial<CitizenRow>;

function hasCitizenArchive(row: CitizenDetailRow): row is CitizenRow {
  return row.id !== undefined;
}

interface Props {
  auth: AdminAuth | null;
  open: boolean;
  citizen: CitizenDetailRow;
  onClose: () => void;
  onSaved: (next: CitizenRow) => void;
  chainBinding?: FinalizedCitizenBinding;
  onFinalized: (registrarCidNumber: string) => Promise<unknown>;
}

const DATE_FORMAT = 'YYYY-MM-DD';

interface FormValues {
  registrar?: 'FRG' | 'CREG';
  signer?: string;
  provinceName?: string;
  actorRoleCode?: string;
  familyName: string;
  givenName: string;
  citizenSex: CitizenSex | '';
  citizenBirthDate: Dayjs | null;
  birthProvinceCode: string;
  birthCityCode: string;
  birthTownCode: string;
  cityCode: string;
  townCode: string;
  votingEligible: boolean;
}

function isSet(value?: string | null): boolean {
  return typeof value === 'string' && value.trim() !== '';
}

function readTimeout(error: unknown): boolean {
  return error instanceof RequestTimeoutError || (error instanceof ApiError && error.status === 504);
}

function readError(error: unknown, subject: string): string {
  if (readTimeout(error)) {
    return `${subject}超时`;
  }
  return error instanceof Error ? error.message : `${subject}失败`;
}

function ageAtToday(birth?: Dayjs | null): number | null {
  if (!birth) return null;
  const today = new Date();
  let age = today.getFullYear() - birth.year();
  const month = today.getMonth() + 1;
  const day = today.getDate();
  if (month < birth.month() + 1 || (month === birth.month() + 1 && day < birth.date())) {
    age -= 1;
  }
  return age;
}

export function EditCitizenModal({ auth, open, citizen, onClose, onSaved, chainBinding, onFinalized }: Props) {
  const [form] = Form.useForm<FormValues>();
  const [submitting, setSubmitting] = useState(false);
  const { signChain, chainSignModal } = useChainSign('注册局链交易签名');
  const [birthProvinces, setBirthProvinces] = useState<CidProvinceItem[]>([]);
  const [birthCities, setBirthCities] = useState<CidCityItem[]>([]);
  const [birthTowns, setBirthTowns] = useState<CidTownItem[]>([]);
  const [residenceCities, setResidenceCities] = useState<CidCityItem[]>([]);
  const [residenceTowns, setResidenceTowns] = useState<CidTownItem[]>([]);
  const [birthCityError, setBirthCityError] = useState('');
  const [residenceCityError, setResidenceCityError] = useState('');
  const [birthCityAttempt, retryBirthCities] = useState(0);
  const [residenceCityAttempt, retryResidenceCities] = useState(0);

  // 锁定判定:不可变字段现存非空即锁定,只有创世等未初始化档案放开对应字段。 / Pinned judgment: The existing non-empty field is pinned, and only the uninitialized files such as Genesis release the corresponding fields.
  const sexLocked = isSet(citizen.citizenSex);
  const birthDateLocked = isSet(citizen.citizenBirthDate);
  const birthPlaceLocked =
    isSet(citizen.birthProvinceCode) &&
    isSet(citizen.birthCityCode) &&
    isSet(citizen.birthTownCode);

  const newArchive = !hasCitizenArchive(citizen);
  const federal = auth?.institutionCode === 'FRG';
  const registrar = federal ? 'FRG' : 'CREG';
  const localEditable = !chainBinding || !newArchive;
  const chooseResidenceProvince = !!chainBinding || (federal && newArchive && !citizen.provinceName);
  const roles = (auth?.occupyRoles ?? []).filter(role => federal || !citizen.provinceName || role.province === citizen.provinceName);
  const actorRoleCode = Form.useWatch('actorRoleCode', form);
  const selectedRole = roles.length === 1 ? roles[0] : roles.find(role => role.code === actorRoleCode);
  const selectedProvince = Form.useWatch('provinceName', form);
  const residenceProvinceName = chainBinding ? selectedProvince : citizen.provinceName
    || (newArchive ? federal ? selectedProvince : selectedRole?.province : undefined);
  const resident = citizenTypeLabel(citizen.cidNumber) === '居民';

  const birthProvinceCode = Form.useWatch('birthProvinceCode', form);
  const birthCityCode = Form.useWatch('birthCityCode', form);
  const residenceCityCode = Form.useWatch('cityCode', form);
  const birthDate = Form.useWatch('citizenBirthDate', form);
  const age = useMemo(() => ageAtToday(birthDate), [birthDate]);

  // 打开时回填现有档案,加载居住省下的市列表 + 现居市的镇列表;出生地未锁定才拉省份。 / When opening, fill in the existing file and load the list of cities under the province where you live + the list of towns where you currently live; the place of birth has not been pinned before pulling the province.
  useEffect(() => {
    if (!open || !auth) return;
    form.setFieldsValue({
      provinceName: chainBinding ? citizen.provinceName || undefined : undefined,
      registrar,
      signer: chainBinding?.accountId ?? undefined,
      familyName: citizen.familyName ?? '',
      givenName: citizen.givenName ?? '',
      citizenSex: (citizen.citizenSex as CitizenSex) ?? '',
      citizenBirthDate: isSet(citizen.citizenBirthDate)
        ? dayjs(citizen.citizenBirthDate, DATE_FORMAT)
        : null,
      birthProvinceCode: citizen.birthProvinceCode ?? '',
      birthCityCode: citizen.birthCityCode ?? '',
      birthTownCode: citizen.birthTownCode ?? '',
      cityCode: citizen.cityCode ?? '',
      townCode: citizen.townCode ?? '',
      votingEligible: Boolean(citizen.votingEligible),
      actorRoleCode: undefined,
    });
    setBirthCities([]);
    setBirthTowns([]);
    setResidenceTowns([]);
    if (!birthPlaceLocked || chooseResidenceProvince) {
      getCidMeta(auth)
        .then((meta) =>
          setBirthProvinces(meta.allProvinces?.length ? meta.allProvinces : meta.provinces),
        )
        .catch((err) => notice.error(err, '行政区加载失败'));
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [open, auth, citizen, chainBinding]);

  useEffect(() => {
    setResidenceCities([]);
    setResidenceCityError('');
    if (!open || !auth || !residenceProvinceName) return;
    const controller = new AbortController();
    void listCidCities(auth, residenceProvinceName, controller.signal)
      .then(rows => { if (!controller.signal.aborted) setResidenceCities(rows); })
      .catch(error => {
        if (!controller.signal.aborted) setResidenceCityError(readError(error, '居住市加载'));
      });
    return () => controller.abort();
  }, [open, auth, residenceProvinceName, residenceCityAttempt]);

  useEffect(() => {
    setResidenceTowns([]);
    if (!open || !auth || !residenceProvinceName || !residenceCityCode) return;
    let active = true;
    listCidTowns(auth, residenceProvinceName, residenceCityCode)
      .then(rows => { if (active) setResidenceTowns(rows); })
      .catch(err => { if (active) notice.error(err, '居住镇加载失败'); });
    return () => { active = false; };
  }, [open, auth, residenceProvinceName, residenceCityCode]);

  // 出生省变更 → 加载出生市(仅出生地未锁定时生效)。 / Birth province change → load birth city (effective only when the place of birth is not pinned).
  useEffect(() => {
    setBirthCities([]);
    setBirthCityError('');
    if (!open || !auth || birthPlaceLocked || !birthProvinceCode) return;
    const province = birthProvinces.find((p) => p.provinceCode === birthProvinceCode);
    if (!province) return;
    const controller = new AbortController();
    void listCidCities(auth, province.provinceName, controller.signal)
      .then((rows) => {
        if (!controller.signal.aborted) setBirthCities(rows);
      })
      .catch(error => {
        if (!controller.signal.aborted) setBirthCityError(readError(error, '出生市加载'));
      });
    return () => controller.abort();
  }, [open, auth, birthProvinceCode, birthProvinces, birthPlaceLocked, birthCityAttempt]);

  // 出生市变更 → 加载出生镇。 / Change the birth city → Load the birth town.
  useEffect(() => {
    if (!auth || birthPlaceLocked || !birthProvinceCode || !birthCityCode) return;
    const province = birthProvinces.find((p) => p.provinceCode === birthProvinceCode);
    if (!province) return;
    listCidTowns(auth, province.provinceName, birthCityCode)
      .then((rows) => {
        setBirthTowns(rows);
        form.setFieldsValue({ birthTownCode: '' });
      })
      .catch((err) => notice.error(err, '出生镇加载失败'));
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [auth, birthProvinceCode, birthCityCode, birthProvinces, birthPlaceLocked]);

  // 未满 16 周岁强制清除选举资格。 / Compulsory removal of election qualification under the age of 16.
  useEffect(() => {
    if (age !== null && age < 16) {
      form.setFieldsValue({ votingEligible: false });
    }
  }, [age, form]);

  const onSubmit = async (values: FormValues) => {
    if (!auth) {
      notice.error('请先登录');
      return;
    }
    if (!chainBinding && newArchive && !selectedRole) {
      notice.error('请选择办理岗位');
      return;
    }
    const payload: EditCitizenInput = {
      provinceName: values.provinceName,
      familyName: values.familyName?.trim() ?? '',
      givenName: values.givenName?.trim() ?? '',
      citizenSex: values.citizenSex ?? '',
      citizenBirthDate: values.citizenBirthDate
        ? values.citizenBirthDate.format(DATE_FORMAT)
        : '',
      birthProvinceCode: values.birthProvinceCode ?? '',
      birthCityCode: values.birthCityCode ?? '',
      birthTownCode: values.birthTownCode ?? '',
      cityCode: values.cityCode ?? '',
      townCode: values.townCode ?? '',
      votingEligible: !resident && Boolean(values.votingEligible),
      ...(newArchive && selectedRole ? { actorRoleCode: selectedRole.code } : {}),
    };
    setSubmitting(true);
    try {
      const residenceChanged = chainBinding && (
        values.registrar !== registrar || values.provinceName !== (citizen.provinceName || undefined)
        || payload.cityCode !== (citizen.cityCode ?? '')
        || (chainBinding.votingIdentity && payload.townCode !== (citizen.townCode ?? ''))
      );
      const archiveChanged = localEditable && (
        payload.familyName !== (citizen.familyName ?? '') || payload.givenName !== (citizen.givenName ?? '')
        || payload.citizenSex !== (citizen.citizenSex ?? '') || payload.citizenBirthDate !== (citizen.citizenBirthDate ?? '')
        || payload.birthProvinceCode !== (citizen.birthProvinceCode ?? '') || payload.birthCityCode !== (citizen.birthCityCode ?? '')
        || payload.birthTownCode !== (citizen.birthTownCode ?? '') || payload.votingEligible !== Boolean(citizen.votingEligible)
      );
      if (residenceChanged) {
        if (archiveChanged) throw new Error('请分别保存档案和链上居住资料');
        const province = birthProvinces.find(item => item.provinceName === values.provinceName);
        if (!province || !values.signer) throw new Error('请选择居住地和签名钱包');
        const base = `/api/onstate/registry/citizens/${encodeURIComponent(citizen.cidNumber)}/onchain`;
        const registrarCidNumber = await saveRegistrationDetails(auth, `${base}/prepare`, `${base}/complete`, {
          signer: values.signer, area: province.provinceCode + values.cityCode,
          town: chainBinding.votingIdentity ? values.townCode : undefined, federal: values.registrar === 'FRG',
        }, signChain);
        onClose();
        notice.success('资料变更已确认');
        void onFinalized(registrarCidNumber).catch(error => notice.error(error, '链上资料读取失败'));
      } else if (!chainBinding || archiveChanged) {
        const updated = await editCitizen(auth, citizen.cidNumber, payload);
        notice.success('公民资料已保存');
        onClose();
        onSaved(updated);
      } else {
        onClose();
      }
    } catch (err) {
      notice.error(err, '公民资料保存失败');
    } finally {
      setSubmitting(false);
    }
  };

  const birthPlaceText = [citizen.birthProvinceName, citizen.birthCityName, citizen.birthTownName]
    .filter((v) => v?.trim())
    .join(' / ');

  return (<>
    <OperationModal directCancel
      title={<div style={{ textAlign: 'center', width: '100%' }}>编辑公民资料</div>}
      open={open}
      onCancel={onClose}
      destroyOnHidden
      width={680}
      action={<Button key="submit" type="primary" loading={submitting} onClick={() => form.submit()}>
          {submitting ? '保存中...' : '保存'}
        </Button>}
        busy={submitting}
    >
      {!chainBinding && <Alert
        type="info"
        showIcon
        style={{ marginBottom: 16 }}
        message="性别、出生日期、出生地一经保存即锁定,不可再改;护照号由系统在出生日期就绪时自动签发。姓名与居住市镇可修改。"
      />}
      <Form form={form} layout="vertical" onFinish={onSubmit}>
        {!chainBinding && newArchive && roles.length === 1 && <Form.Item label="办理岗位">{roleOption(roles[0].code, registryRoleLabels[roles[0].code]).label}</Form.Item>}
        {!chainBinding && newArchive && roles.length > 1 && <Form.Item label="办理岗位" name="actorRoleCode"
          rules={[{ required: true, message: '请选择办理岗位' }]}>
          <Select placeholder="选择居住地对应的办理岗位"
            options={roles.map(role => ({ value: role.code, label: [roleOption(role.code, registryRoleLabels[role.code]).label, role.province, role.city].filter(Boolean).join(' · ') }))}
            onChange={() => form.setFieldsValue({ cityCode: '', townCode: '' })}
          />
        </Form.Item>}
        {localEditable && <>
        <div style={{ display: 'grid', gridTemplateColumns: '1fr 1fr', columnGap: 16 }}>
          <Form.Item label="姓" name="familyName" rules={[{ required: !chainBinding, message: '请输入姓' }]}>
            <Input placeholder="姓" allowClear />
          </Form.Item>
          <Form.Item label="名" name="givenName" rules={[{ required: !chainBinding, message: '请输入名' }]}>
            <Input placeholder="名" allowClear />
          </Form.Item>
        </div>

        <div style={{ display: 'grid', gridTemplateColumns: '1fr 1fr', columnGap: 16 }}>
          <Form.Item label="性别" name="citizenSex" rules={[{ required: !chainBinding, message: '请选择性别' }]}>
            <Select
              placeholder="性别"
              disabled={sexLocked}
              options={[
                { value: 'MALE', label: '男' },
                { value: 'FEMALE', label: '女' },
              ]}
            />
          </Form.Item>
          <Form.Item
            label="出生日期"
            name="citizenBirthDate"
            rules={[{ required: !chainBinding, message: '请选择出生日期' }]}
          >
            <DatePicker style={{ width: '100%' }} format={DATE_FORMAT} disabled={birthDateLocked} />
          </Form.Item>
        </div>

        {birthPlaceLocked ? (
          <Form.Item label="出生地">
            <Input readOnly value={birthPlaceText || '-'} />
          </Form.Item>
        ) : (
          <div style={{ display: 'grid', gridTemplateColumns: '1fr 1fr 1fr', columnGap: 16 }}>
            <Form.Item
              label="出生省"
              name="birthProvinceCode"
              rules={[{ required: !chainBinding, message: '请选择出生省' }]}
            >
              <Select
                placeholder="出生省"
                onChange={() => {
                  setBirthTowns([]);
                  form.setFieldsValue({ birthCityCode: '', birthTownCode: '' });
                }}
                showSearch
                optionFilterProp="label"
                options={birthProvinces.map((p) => ({ value: p.provinceCode, label: p.provinceName }))}
              />
            </Form.Item>
            <Form.Item
              label="出生市"
              name="birthCityCode"
              rules={[{ required: !chainBinding, message: '请选择出生市' }]}
              extra={birthCityError && <Space><span role="alert">{birthCityError}</span><Button type="link" onClick={() => retryBirthCities(attempt => attempt + 1)}>重试</Button></Space>}
            >
              <Select
                placeholder="出生市"
                showSearch
                optionFilterProp="label"
                disabled={!birthProvinceCode}
                options={birthCities.map((city) => ({ value: city.cityCode, label: city.cityName }))}
              />
            </Form.Item>
            <Form.Item
              label="出生镇"
              name="birthTownCode"
              rules={[{ required: !chainBinding, message: '请选择出生镇' }]}
            >
              <Select
                placeholder="出生镇"
                showSearch
                optionFilterProp="label"
                disabled={!birthCityCode}
                options={birthTowns.map((town) => ({ value: town.townCode, label: town.townName }))}
              />
            </Form.Item>
          </div>
        )}

        </>}
        <div style={{ display: 'grid', gridTemplateColumns: '1fr 1fr 1fr', columnGap: 16 }}>
          {chooseResidenceProvince ? (
            <Form.Item label="居住省" name="provinceName" rules={[{ required: true, message: '请选择居住省' }]}>
              <Select
                onChange={() => form.setFieldsValue({ cityCode: '', townCode: '' })}
                options={birthProvinces.map(({ provinceName }) => ({ value: provinceName, label: provinceName }))}
              />
            </Form.Item>
          ) : (
            <Form.Item label="居住省"><Input readOnly value={residenceProvinceName ?? ''} /></Form.Item>
          )}
          <Form.Item label="居住市" name="cityCode" rules={[{ required: true, message: '请选择居住市' }]}
            extra={residenceCityError && <Space><span role="alert">{residenceCityError}</span><Button type="link" onClick={() => retryResidenceCities(attempt => attempt + 1)}>重试</Button></Space>}>
            <Select
              placeholder="居住市"
              disabled={!residenceProvinceName}
              onChange={() => form.setFieldsValue({ townCode: '' })}
              showSearch
              optionFilterProp="label"
              options={residenceCities.map((city) => ({ value: city.cityCode, label: city.cityName }))}
            />
          </Form.Item>
          {(!chainBinding || chainBinding.votingIdentity) && <Form.Item label="居住镇" name="townCode" rules={[{ required: true, message: '请选择居住镇' }]}>
            <Select
              placeholder="居住镇"
              showSearch
              optionFilterProp="label"
              disabled={!residenceCityCode}
              options={residenceTowns.map((town) => ({ value: town.townCode, label: town.townName }))}
            />
          </Form.Item>}
        </div>

        {chainBinding && <>
          <Form.Item label="所属注册局" name="registrar" rules={[{ required: true }]}>
            <Select options={registrationOffices} />
          </Form.Item>
          <Form.Item label="签名钱包" name="signer" rules={[{ required: true }]}>
            <Select options={[chainBinding.accountId, ...(chainBinding.backups ?? [])].flatMap((value, index) =>
              value ? [{ value, label: index === 0 ? '主钱包' : `副钱包 ${index}` }] : [])} />
          </Form.Item>
        </>}
        {localEditable && !resident && <Form.Item label="选举资格" name="votingEligible" valuePropName="checked">
          <Switch checkedChildren="有" unCheckedChildren="无" disabled={age !== null && age < 16} />
        </Form.Item>}
      </Form>
    </OperationModal>
    {chainSignModal}
  </>);
}

// 采集公民或居民类型，协调CID占号、账户回签及管理员冷签。 / Collect the type of citizen or resident, coordinate the CID account number, account back signature and administrator cold signature.


interface CitizenCreateModalProps {
  auth: AdminAuth | null;
  open: boolean;
  onClose: () => void;
  /** 占号成功后回填新身份CID号 并刷新列表。 / After the account is successful, fill in the new identity CID number and refresh the list. */
  onCreated: (cidNumber: string) => Promise<void> | void;
}

interface CitizenCreateModalFormValues {
  provinceName?: string;
  cidType: CitizenType;
  mainAccount: string;
  firstBackup: string;
  secondBackup: string;
  actorRoleCode?: string;
}

export function CitizenCreateModal({
  auth,
  open,
  onClose,
  onCreated,
}: CitizenCreateModalProps) {
  const [form] = Form.useForm<CitizenCreateModalFormValues>();
  const [submitting, setSubmitting] = useState(false);
  // 两次扫码:公民本人扫「占号签名」,注册局经办人扫「链上占即绑冷签」。 / Scan the code twice: the citizen himself scans the "signature of the account", and the registry officer scans the "on-chain occupation is tied to the cold signature".
  const { signChain: signCitizen, chainSignModal: citizenSignModal } = useChainSign(
    '请公民本人用公民钱包 / 公民App 扫码占号',
  );
  const { signChain: signAdmin, chainSignModal: adminSignModal } = useChainSign(
    '注册局经办人冷签占号交易',
  );

  const roles = auth?.occupyRoles ?? [];
  const federal = auth?.institutionCode === 'FRG';
  const [provinces, setProvinces] = useState<CidProvinceItem[]>([]);
  useEffect(() => {
    if (!open || !auth || !federal) return;
    let active = true;
    getCidMeta(auth)
      .then(meta => { if (active) setProvinces(meta.allProvinces ?? meta.provinces); })
      .catch(err => { if (active) notice.error(err, '行政区加载失败'); });
    return () => { active = false; };
  }, [open, auth, federal]);

  const selectedCode = Form.useWatch('actorRoleCode', form);
  const selectedRole = roles.length === 1 ? roles[0] : roles.find(role => role.code === selectedCode);

  const onSubmit = async (values: CitizenCreateModalFormValues) => {
    if (!auth) {
      notice.error('请先登录');
      return;
    }
    const role = roles.length === 1 ? roles[0] : roles.find(option => option.code === values.actorRoleCode);
    if (!role) {
      notice.error('请选择有效的办理岗位');
      return;
    }
    const payload: CreateCitizenInput = {
      provinceName: values.provinceName,
      cidType: values.cidType,
      actorRoleCode: role.code,
      accountIds: [values.mainAccount, values.firstBackup, values.secondBackup],
    };
    setSubmitting(true);
    try {
      // 段1:发号 + 公民钱包域签名占号 QR(占即绑,b.u 空、钱包自填本账户)。 / Section 1: Issue number + CitizenWallet domain signature account number QR (occupy immediately bind, b.u empty, wallet self-fill in this account).
      const prepared = await prepareCitizenOccupy(auth, payload);
      // 段1→2:公民本人扫码占号,返回其钱包账户与占号签名。 / Paragraph 1→2: The citizen himself scans the code and returns to his wallet account and signature.
      const signatures: string[] = [];
      for (const [slot, request] of prepared.citizenSignRequests.entries()) {
        const signed = await signCitizen(`${prepared.requestId}-${slot}`, request);
        signatures.push(signed.signature);
      }
      const admin = await submitCitizenOccupy(
        auth,
        prepared.requestId,
        signatures,
      );
      // 段2→3:注册局经办人冷签占即绑 extrinsic 并提交进块。 / Section 2→3: The registry administrator's cold signature immediately binds extrinsic and submits it into the block.
      const adminSigned = await signAdmin(admin.requestId, admin.signRequest);
      const submitted = await submitChainSign<CreateCitizenResult>(
        auth,
        admin.requestId,
        adminSigned.accountId,
        adminSigned.signature,
      );
      const result = submitted.citizen;
      if (!result) {
        throw new Error('占号已上链,但记录落库结果缺失');
      }
      notice.success(`占号上链成功,身份CID号：${result.cidNumber}`);
      form.resetFields();
      onClose();
      await onCreated(result.cidNumber);
    } catch (err) {
      notice.error(err, '占号失败');
    } finally {
      setSubmitting(false);
    }
  };

  return (
    <>
      <OperationModal directCancel
        title={<div style={{ textAlign: 'center', width: '100%' }}>注册局占号(新增公民 / 居民)</div>}
        open={open}
        onCancel={onClose}
        destroyOnHidden
        width={560}
        action={<Button
            key="submit"
            type="primary"
            loading={submitting}
            disabled={!selectedRole}
            onClick={() => form.submit()}
          >
            {submitting ? '占号中...' : '发起占号'}
          </Button>}
        busy={submitting}
      >
        <Alert
          type="info"
          showIcon
          style={{ marginBottom: 16 }}
          message="先填主账户和两个副账户。三个钱包分别扫码授权后，由注册局经办人冷签上链。"
        />
        <Form form={form} layout="vertical" onFinish={onSubmit} initialValues={{ cidType: 'CTZN' }}>
          {roles.length === 1 && <Form.Item label="办理岗位">{roleOption(roles[0].code, registryRoleLabels[roles[0].code]).label}</Form.Item>}
          {roles.length > 1 && <Form.Item name="actorRoleCode" label="办理岗位"
            rules={[{ required: true, message: '请选择办理岗位' }]}>
            <Select options={roles.map(role => ({
              value: role.code, label: [roleOption(role.code, registryRoleLabels[role.code]).label, role.province, role.city].filter(Boolean).join(' · '),
            }))} />
          </Form.Item>}

          {federal && <Form.Item label="居住省" name="provinceName" rules={[{ required: true, message: '请选择居住省' }]}>
            <Select options={provinces.map(({ provinceName }) => ({ value: provinceName, label: provinceName }))} />
          </Form.Item>}
          <Form.Item
            label="人主体类型"
            name="cidType"
            rules={[{ required: true, message: '请选择人主体类型' }]}
          >
            <Select
              options={[
                { value: 'CTZN', label: '公民(CTZN)' },
                { value: 'NATP', label: '居民(NATP)' },
              ]}
            />
          </Form.Item>
          {([
            ['mainAccount', '主账户'],
            ['firstBackup', '副账户 2'],
            ['secondBackup', '副账户 3'],
          ] as const).map(([name, label]) => (
            <Form.Item key={name} name={name} label={label} rules={[{ required: true }]}>
              <Input />
            </Form.Item>
          ))}
          <div style={{ display: 'grid', gridTemplateColumns: '1fr 1fr', columnGap: 16 }}>
            <Form.Item label="居住省">
              <Input readOnly value={selectedRole?.province ?? ''} />
            </Form.Item>
            {selectedRole?.city && <Form.Item label="居住市">
              <Input readOnly value={selectedRole.city} />
            </Form.Item>}
          </div>
        </Form>
      </OperationModal>
      {citizenSignModal}
      {adminSignModal}
    </>
  );
}

// 展示公民档案及身份办理状态，组织详情操作和签名交互。 / Display the status of citizen files and identity processing, and organize detailed operation and signature interaction.


// 公民详情页承接单个公民档案展示与链上身份推送。 / The citizen details page undertakes the display of individual citizen files and the on-chain identity push.
// 身份授权直接使用最新finalized绑定钱包；本页不再重复录入或扫描账户。 / Identity authorization directly uses the latest finallyized binding wallet; this page will no longer re-enter or scan the account.


type CitizenDetailPageProps = {
  auth: AdminAuth;
  citizen: CitizenDetailRow;
  canWrite: boolean;
  provinceName?: string | null;
  cityName?: string | null;
  onBack: () => void;
  onTransferred?: (cidNumber: string) => void;
  onUpdated: (next: CitizenRow) => void;
};

type IdentityChoice = {
  source: 'none' | CitizenOnchainIdentityLevel;
  level?: CitizenOnchainIdentityLevel;
  editing: boolean;
};

const identityLabels = {
  none: '匿名', real_name: '实名认证', voting: '投票身份', candidate: '竞选身份',
} as const;
const identityRanks = { none: 0, real_name: 1, voting: 2, candidate: 3 } as const;
const identityTargets: readonly CitizenOnchainIdentityLevel[] = ['voting', 'candidate', 'real_name'];

function finalizedIdentity(binding?: FinalizedCitizenBinding | null): IdentityChoice['source'] {
  if (binding?.candidateIdentity) return 'candidate';
  if (binding?.votingIdentity) return 'voting';
  return binding?.realNameIdentity ? 'real_name' : 'none';
}

function canUpgradeIdentity(from: IdentityChoice['source'], to: CitizenOnchainIdentityLevel): boolean {
  return identityRanks[to] > identityRanks[from];
}

type BindingSlot = 0 | 1 | 2;

function bindingLabel(slot: BindingSlot) {
  return slot === 0 ? '主账户' : slot === 1 ? '第一个副账户' : '第二个副账户';
}

function aborted(error: unknown) {
  return error instanceof DOMException && error.name === 'AbortError';
}

function makeCitizenName(row: Pick<CitizenDetailRow, 'familyName' | 'givenName'>) {
  return `${row.familyName ?? ''}${row.givenName ?? ''}`.trim();
}

function formatDate(value?: string) {
  if (!value) return '';
  const parts = value.split('-');
  if (parts.length !== 3) return value;
  return `${parts[0]}年${parts[1]}月${parts[2]}日`;
}

function formatDateRange(from?: string, until?: string) {
  if (!from || !until) return '';
  return `${formatDate(from)}-${formatDate(until)}`;
}

function sexText(sex?: string) {
  if (sex === 'MALE') return '男';
  if (sex === 'FEMALE') return '女';
  return '';
}

// 只限定详情属性表的尺寸，不能让长值、标签或控件把40px行撑开。 / Only limit the size of the detailed attribute table, and do not let the long value, label or control support the 40px line.
const detailCell: CSSProperties = { height: 40, boxSizing: 'border-box', padding: '8px 16px', fontSize: 14, lineHeight: '20px', verticalAlign: 'middle' };
const textAction: CSSProperties = { height: 20, minHeight: 0, minWidth: 0, lineHeight: '20px', fontSize: 14, padding: 0, margin: 0, border: 0, background: 'transparent', boxShadow: 'none', flexShrink: 0 };
const identityTheme = { token: { controlHeight: 20 }, components: { Select: { optionHeight: 40, optionPadding: '9px 12px' } } };

function DetailValue({ value, cid = false }: { value: string | number | null | undefined; cid?: boolean }) {
  const text = value === null || value === undefined || value === '' ? '' : String(value);
  return <span title={text} style={cid
    ? { display: 'block', lineHeight: '20px' }
    : { display: 'block', height: 20, lineHeight: '20px', whiteSpace: 'nowrap', overflow: 'hidden', textOverflow: 'ellipsis' }
  }>{cid ? <IdentityCidText value={text} /> : text}</span>;
}

function statusTag(status?: string) {
  if (!status) return null;
  const text = status === 'NORMAL' ? '正常' : '注销';
  return <div style={{ display: 'flex', alignItems: 'center', height: 20 }}><Tag title={text} color={status === 'NORMAL' ? 'green' : status === 'REVOKED' ? 'red' : undefined}
    style={{ height: 20, lineHeight: '18px', margin: 0, verticalAlign: 'top' }}>{text}</Tag></div>;
}

function statusText(status?: string) {
  if (status === 'NORMAL') return '正常';
  if (status === 'REVOKED') return '注销';
  return '';
}

function areaText(province?: string, city?: string, town?: string) {
  return [province, city, town].filter((v) => v?.trim()).join(' / ');
}

function formatFileSize(bytes?: number): string {
  if (!bytes || bytes <= 0) return '0 B';
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
}

function formatDateTime(value?: string) {
  if (!value) return '-';
  const date = new Date(value);
  if (Number.isNaN(date.getTime())) return value;
  return date.toLocaleString('zh-CN');
}

function calculateAgeYears(birthDate?: string, referenceDay?: string) {
  if (!birthDate) return null;
  const birth = new Date(`${birthDate}T00:00:00`);
  if (Number.isNaN(birth.getTime())) return null;
  const today = referenceDay ? new Date(`${referenceDay}T00:00:00`) : new Date();
  let age = today.getFullYear() - birth.getFullYear();
  const beforeBirthday =
    today.getMonth() < birth.getMonth() ||
    (today.getMonth() === birth.getMonth() && today.getDate() < birth.getDate());
  if (beforeBirthday) age -= 1;
  return age;
}

// 更换公民或登录会话时销毁旧选择、二维码与迟到的读取，不能跨上下文沿用草稿。 / Destroy old options, QR codes and late readings when changing citizens or logging in to the session, and do not use drafts across contexts.
export function CitizenDetailPage(props: CitizenDetailPageProps) {
  return <CitizenDetailContent key={`${props.auth.accessToken}|${props.auth.accountId}|${props.auth.institutionCidNumber}|${props.citizen.cidNumber}`} {...props} />;
}

function CitizenDetailContent({
  auth,
  citizen,
  canWrite,
  provinceName,
  cityName,
  onBack,
  onTransferred,
  onUpdated,
}: CitizenDetailPageProps) {
  const [current, setCurrent] = useState(citizen);
  const [binding, setBinding] = useState<FinalizedCitizenBinding | null>(null);
  const [bindingLoading, setBindingLoading] = useState(true);
  const [bindingError, setBindingError] = useState<string | null>(null);
  const [identityChoice, setIdentityChoice] = useState<IdentityChoice | null>(null);
  const alive = useRef(true);
  const bindingSequence = useRef(0);
  const bindingRequest = useRef<{ controller: AbortController; result: Promise<FinalizedCitizenBinding> } | undefined>(undefined);
  const onUpdatedRef = useRef(onUpdated);
  onUpdatedRef.current = onUpdated;
  const currentRef = useRef(current);
  currentRef.current = current;
  const [editOpen, setEditOpen] = useState(false);
  const [prepareLoading, setPrepareLoading] = useState(false);
  const [walletChoice, setWalletChoice] = useState<{
    binding: FinalizedCitizenBinding;
    target: CitizenOnchainIdentityLevel;
  } | null>(null);
  const [completeLoading, setCompleteLoading] = useState(false);
  const [prepared, setPrepared] = useState<PrepareCitizenOnchainResult | null>(null);
  const [documents, setDocuments] = useState<CitizenDocument[]>([]);
  const [documentsLoading, setDocumentsLoading] = useState(false);
  const [documentUploading, setDocumentUploading] = useState(false);
  const [selectedDocumentType, setSelectedDocumentType] = useState<CitizenDocumentType>('其他材料');
  const { signChain, chainSignModal } = useChainSign('注册局链交易签名');
  const [chainSubmitting, setChainSubmitting] = useState(false);
  // 换绑钱包:新钱包本人扫「换绑签名」,再由管理员冷签(复用上面的 signChain)。 / Change the binding wallet: The new wallet will scan the "change the binding signature", and then the administrator will sign it coldly (reuse the above signChain).
  const { signChain: signNewWallet, chainSignModal: newWalletSignModal } = useChainSign(
    '请新钱包本人用公民钱包 / 公民App 扫码换绑',
  );
  const [rebinding, setRebinding] = useState(false);
  const [rebindSlot, setRebindSlot] = useState<BindingSlot | null>(null);
  const [rebindAddress, setRebindAddress] = useState('');
  const [rebindScanOpen, setRebindScanOpen] = useState(false);

  const archived = hasCitizenArchive(current);
  const details = useMemo(() => {
    const profile = binding?.profile;
    if (!archived) return { ...current, ...profile };
    if (!profile || !(binding?.realNameIdentity || binding?.votingIdentity)) return current;
    // 已登记居民和公民的居住地以最终块为准，原档案只保留本地资料。
    return { ...current,
      provinceCode: profile.provinceCode ?? '', provinceName: profile.provinceName ?? '',
      cityCode: profile.cityCode ?? '', cityName: profile.cityName ?? '',
      townCode: profile.townCode ?? '', townName: profile.townName ?? '',
    };
  }, [archived, current, binding]);
  const ageYears = useMemo(() => calculateAgeYears(details.citizenBirthDate), [details.citizenBirthDate]);


  const actualIdentity = finalizedIdentity(binding);
  const choice = identityChoice?.source === actualIdentity ? identityChoice : null;
  const editingIdentity = actualIdentity === 'voting' && !!choice?.editing;
  const changingIdentity = actualIdentity === 'voting' && !editingIdentity;
  const selectedIdentity = choice?.level && canUpgradeIdentity(actualIdentity, choice.level)
    ? choice.level : undefined;
  const identityValue = selectedIdentity ?? (actualIdentity === 'none' ? undefined : actualIdentity);
  const busy = prepareLoading || completeLoading || chainSubmitting || rebinding || !!prepared || !!walletChoice;
  const bindingReady = !!binding && !bindingLoading && !bindingError && binding.bindingActive
    && binding.cidStatus === 'ACTIVE' && !!binding.accountId;
  const boundAccounts: [string | null, string | null, string | null] = bindingReady
    ? [binding.accountId ?? null, binding.backups?.[0] ?? null, binding.backups?.[1] ?? null]
    : [null, null, null];
  const canRebindWallet = canWrite && boundAccounts.every(Boolean) && !busy;
  const ownedByRegistry = binding?.registrarCidNumber === auth.institutionCidNumber;
  const firstFederalRegistration = bindingReady && binding.registrarCidNumber === 'SELF'
    && auth.institutionCode === 'FRG' && !binding.realNameIdentity && !binding.votingIdentity && !binding.candidateIdentity;
  const canManageArchive = canWrite && (ownedByRegistry || firstFederalRegistration);
  const canEditDetails = canManageArchive && bindingReady;
  const canPushOnchain = canManageArchive && archived
    && current.citizenStatus === 'NORMAL' && current.identityStatus === 'NORMAL'
    && current.votingEligible && typeof ageYears === 'number' && ageYears >= 16;
  const kind = citizenTypeLabel(current.cidNumber) === '居民' ? '居民' : '公民';
  const canChooseVotingIdentity = kind === '公民' && canPushOnchain && !changingIdentity;
  const canChangeIdentity = bindingReady && kind === '公民' && canPushOnchain && !busy && changingIdentity;
  const realNameDay = binding?.chainNowSeconds
    ? new Date((binding.chainNowSeconds + 8 * 3600) * 1000).toISOString().slice(0, 10)
    : undefined;
  const realNameAge = calculateAgeYears(details.citizenBirthDate, realNameDay);
  const realNameDocuments = kind === '居民' ? ['证件照片']
    : typeof realNameAge !== 'number' ? []
    : ['护照相片', realNameAge < 18 ? '监护人护照' : '出生证明'];
  const missingRealNameDocuments = realNameDocuments.filter(type =>
    !documents.some(document => document.documentType === type));
  const canChooseRealName = canEditDetails && actualIdentity === 'none' && !!binding?.supportsRealName;
  const canRegisterRealName = canChooseRealName && archived && bindingReady && !busy && !documentsLoading
    && realNameDocuments.length > 0 && missingRealNameDocuments.length === 0;
  const identityOptions = identityTargets
    .filter(level => canUpgradeIdentity(actualIdentity, level) && (kind === '公民' || level === 'real_name'))
    .map(level => ({
      value: level,
      label: identityLabels[level],
      disabled: level === 'real_name' ? !canChooseRealName : !canChooseVotingIdentity,
    }));
  const identityEditable = bindingReady && !busy && identityOptions.some(option => !option.disabled);
  const canSignIdentity = !!selectedIdentity && (selectedIdentity === 'real_name'
    ? canRegisterRealName : identityEditable && canChooseVotingIdentity);
  const identityLabel = binding?.candidateIdentity ? '竞选'
    : binding?.votingIdentity ? '投票'
    : binding?.realNameIdentity ? '实名' : '匿名';
  const titleText = provinceName && cityName ? `${provinceName} · ${cityName}` : `${kind}详情`;

  const loadDocuments = useCallback(() => {
    if (!archived || !canManageArchive) return;
    setDocumentsLoading(true);
    listCitizenDocuments(auth, current.cidNumber)
      .then(setDocuments)
      .catch((err) => notice.error(err, '公民资料库加载失败'))
      .finally(() => setDocumentsLoading(false));
  }, [archived, canManageArchive, auth, current.cidNumber]);

  useEffect(() => {
    loadDocuments();
  }, [loadDocuments]);

  const applyFinalizedBinding = useCallback(
    (binding: FinalizedCitizenBinding) => {
      const accountId = binding.bindingActive ? binding.accountId ?? null : null;
      const next: CitizenDetailRow = {
        ...currentRef.current,
        accountId,
        bindingBlockNumber: binding.finalizedBlockNumber,
        bindingBlockHash: binding.finalizedBlockHash,
      };
      setBinding(binding);
      currentRef.current = next;
      setCurrent(next);
      if (hasCitizenArchive(next)) onUpdatedRef.current(next);
    },
    [],
  );

  const loadFinalizedBinding = useCallback((refresh = false) => {
    if (!refresh && bindingRequest.current) return bindingRequest.current.result;
    bindingRequest.current?.controller.abort();
    const controller = new AbortController();
    const sequence = ++bindingSequence.current;
    setBindingLoading(true);
    setBindingError(null);
    const result = fetchFinalizedCitizenBinding(auth, currentRef.current.cidNumber, controller.signal).then(next => {
      if (!alive.current || sequence !== bindingSequence.current) throw new DOMException('stale binding response', 'AbortError');
      applyFinalizedBinding(next);
      return next;
    }).catch(error => {
      if (alive.current && sequence === bindingSequence.current && !aborted(error)) {
        setBindingError(readTimeout(error) ? '钱包绑定查询超时' : '链上身份读取失败');
      }
      throw error;
    }).finally(() => {
      if (bindingRequest.current?.controller === controller) bindingRequest.current = undefined;
      if (alive.current && sequence === bindingSequence.current) setBindingLoading(false);
    });
    bindingRequest.current = { controller, result };
    return result;
  }, [applyFinalizedBinding, auth.accessToken, auth.accountId, auth.institutionCidNumber]);

  useEffect(() => {
    alive.current = true;
    void loadFinalizedBinding().catch(error => {
      if (!aborted(error)) notice.error(error, '链上身份和钱包绑定加载失败');
    });
    return () => {
      alive.current = false;
      bindingSequence.current++;
      bindingRequest.current?.controller.abort();
      bindingRequest.current = undefined;
    };
  }, [loadFinalizedBinding]);

  const prepareOnchainSignature = async (target: CitizenOnchainIdentityLevel | undefined = selectedIdentity, signer?: string) => {
    if (!target || prepareLoading) return;
    if (signer ? walletChoice?.target !== target
      : !(target === 'real_name' ? canRegisterRealName : canSignIdentity)) return;
    let requested = false;
    setPrepareLoading(true);
    setPrepared(null);
    try {
      // 准备前重读：别人可能已经登记或升级，不能用旧选择生成重复授权。 / Reread before preparation: Others may have registered or upgraded, and duplicate authorization cannot be generated with the old selection.
      const next = walletChoice?.binding ?? await loadFinalizedBinding(true);
      if (!next.bindingActive || !next.accountId) throw new Error('公民当前没有有效绑定钱包，不能生成身份授权');
      if (!canUpgradeIdentity(finalizedIdentity(next), target)) {
        throw new Error('链上身份已变化，请按当前身份重新操作');
      }
      if (!signer && next.backups) {
        setWalletChoice({ binding: next, target });
        return;
      }
      setWalletChoice(null);
      requested = true;
      const output = await prepareCitizenOnchainSignature(auth, currentRef.current.cidNumber, signer ?? next.accountId, target);
      if (!alive.current) return;
      setPrepared(output);
      notice.success('公民钱包签名二维码已生成');
    } catch (error) {
      if (!aborted(error) && alive.current) {
        notice.error(error, '生成签名二维码失败');
        if (requested) await loadFinalizedBinding(true).catch(() => {});
      }
    } finally {
      if (alive.current) setPrepareLoading(false);
    }
  };

  const completeOnchainSignature = async (raw: string) => {
    if (!prepared) return;
    const { accountId, identityLevel } = prepared;
    setCompleteLoading(true);
    try {
      const output = await completeCitizenOnchainSignature(
        auth,
        current.cidNumber,
        accountId,
        identityLevel,
        raw,
      );
      if (!alive.current) return;
      setPrepared(null);
      notice.success('公民钱包签名已验证，请用注册局经办人公民钱包签名并提交上链');
      // 身份上链交易由 OnState 组装提交，注册局经办人 CitizenWallet 只签名一次并显示响应二维码。 / Identity on-chain transactions are assembled and submitted by OnState, and CitizenWallet, the registry officer, only signs once and displays the response QR code.
      const signed = await signChain(output.requestId, output.identitySignRequest, { expiresAt: output.expiresAt });
      if (!alive.current) return;
      setChainSubmitting(true);
      try {
        const submitted = await submitChainSign(
          auth,
          output.requestId,
          signed.accountId,
          signed.signature,
        );
        notice.success(`公民身份已上链,交易哈希：${submitted.txHash}`);
        // 页面只采用 finalized 六读闭环结果，不信任准备阶段或扫码响应中的账户。 / The page only adopts the finalized six-read closed-loop results, and does not trust the accounts in the preparation stage or scanning response.
        await loadFinalizedBinding(true);
      } finally {
        setChainSubmitting(false);
      }
    } catch (err) {
      setPrepared(null);
      if (alive.current && !aborted(err)) {
        notice.error(err, '公民身份上链失败');
        // 冲突、冷签取消或回执丢失后也以真实链上结果收敛，不能保留可编辑的旧身份。 / Conflicts, cold signature cancellations or receipts are lost will also converge with real on-chain results, and the old identity that can be edited cannot be retained.
        await loadFinalizedBinding(true).catch(() => {});
      }
    } finally {
      setCompleteLoading(false);
    }
  };

  const revokeOnchain = async () => {
    if (!canWrite || !ownedByRegistry || current.citizenStatus === 'REVOKED' || chainSubmitting || prepareLoading || completeLoading || rebinding) return;
    setChainSubmitting(true);
    try {
      // 吊销同样只做一次 Passkey 和一次最终链签。 / The cancellation also only does one Passkey and one final chain sign.
      const prep = await prepareCitizenRevoke(
        auth,
        current.cidNumber,
      );
      const signed = await signChain(prep.requestId, prep.signRequest);
      const submitted = await submitChainSign(
        auth,
        prep.requestId,
        signed.accountId,
        signed.signature,
      );
      notice.success(`公民身份已吊销,交易哈希：${submitted.txHash}`);
      await loadFinalizedBinding(true);
    } catch (err) {
      notice.error(err, '公民身份吊销失败');
    } finally {
      setChainSubmitting(false);
    }
  };

  const rebindWallet = async (slot: BindingSlot, newAddress: string) => {
    if (!canRebindWallet || !newAddress) return;
    setRebinding(true);
    try {
      // 段1:发起换绑,返回给新钱包的域签名 QR。 / Paragraph 1: Initiate a rebinding and return the domain signature QR to the new wallet.
      const prep = await prepareCitizenRebind(auth, current.cidNumber, slot, newAddress);
      // 段1→2:新钱包本人扫码换绑(占即绑,自填本账户)。 / Paragraph 1→2: In the new wallet, I scan the code to change the binding (occupy and bind, fill in this account by yourself).
      const newWalletSigned = await signNewWallet(prep.requestId, prep.walletSignRequest);
      const admin = await submitCitizenRebind(
        auth,
        prep.requestId,
        newWalletSigned.accountId,
        newWalletSigned.signature,
        newWalletSigned.currentAccountId,
        newWalletSigned.currentAccountSignature,
      );
      // 段2→3:注册局经办人冷签换绑 extrinsic。 / Section 2→3: The registry officer cold-signs the wallet rebind transaction.
      const adminSigned = await signChain(admin.requestId, admin.signRequest);
      const submitted = await submitChainSign(
        auth,
        admin.requestId,
        adminSigned.accountId,
        adminSigned.signature,
      );
      notice.success(`换绑上链成功,交易哈希：${submitted.txHash}`);
      // 新钱包签名只证明控制权；显示账户必须重新读取 finalized 链上闭环。 / The new wallet signature only proves control; it shows that the account must re-read the closed loop on the finalized chain.
      await loadFinalizedBinding(true);
      setRebindSlot(null);
      setRebindAddress('');
      setRebindScanOpen(false);
    } catch (err) {
      notice.error(err, '换绑钱包失败');
    } finally {
      setRebinding(false);
    }
  };

  const uploadDocument = async (file: UploadFile) => {
    const rawFile = file as unknown as File;
    if (!rawFile || !rawFile.name) return false;
    setDocumentUploading(true);
    try {
      await uploadCitizenDocument(auth, current.cidNumber, rawFile, selectedDocumentType);
      notice.success('公民资料上传成功');
      loadDocuments();
    } catch (err) {
      notice.error(err, '公民资料上传失败');
    } finally {
      setDocumentUploading(false);
    }
    return false;
  };

  const downloadDocument = async (doc: CitizenDocument) => {
    try {
      await downloadCitizenDocument(auth, current.cidNumber, doc.id, doc.fileName);
    } catch (err) {
      notice.error(err, '公民资料下载失败');
    }
  };

  const [deleting, setDeleting] = useState<CitizenDocument>();
  const [deletingBusy, setDeletingBusy] = useState(false);
  const deleteDocument = async (doc: CitizenDocument) => {
    setDeletingBusy(true);
    try {
      await deleteCitizenDocument(auth, current.cidNumber, doc.id);
      notice.success('公民资料已删除');
      setDeleting(undefined);
      loadDocuments();
    } catch (err) {
      notice.error(err, '公民资料删除失败');
    } finally { setDeletingBusy(false); }
  };

  return (
    <>
      <Card
        title={
          <div style={{ position: 'relative', display: 'flex', alignItems: 'center', minHeight: 32 }}>
            <Button type="link" icon={backArrow} style={{ paddingLeft: 0 }} onClick={onBack}>
              返回
            </Button>
            <span style={{ position: 'absolute', left: '50%', transform: 'translateX(-50%)' }}>
              {titleText}
            </span>
            {canManageArchive && (
              <Space style={{ position: 'absolute', right: 0 }}>
                <Button
                  type="link"
                  danger
                  icon={<CloudUploadOutlined />}
                  loading={chainSubmitting}
                  disabled={!ownedByRegistry || current.citizenStatus === 'REVOKED' || chainSubmitting || prepareLoading || completeLoading || rebinding}
                  onClick={revokeOnchain}
                >
                  吊销身份
                </Button>
                <Button type="link" icon={<EditOutlined />} disabled={!canEditDetails}
                  style={{ paddingRight: 0 }} onClick={() => setEditOpen(true)}>
                  编辑资料
                </Button>
              </Space>
            )}
          </div>
        }
        bordered={false}
        style={glassCardStyle}
        headStyle={glassCardHeadStyle}
      >
        <Typography.Title level={4} style={{ marginTop: 0, marginBottom: 16 }}>
          {kind}详情
          <Tag style={{ marginLeft: 8 }}>{bindingLoading || bindingError ? '待核对' : identityLabel}</Tag>
        </Typography.Title>

        <style>{`.citizen-details.ant-descriptions-bordered > .ant-descriptions-view > table { table-layout: fixed; } .citizen-details .ant-descriptions-row { height: 40px; }`}</style>
        <div style={{ display: 'grid', gridTemplateColumns: 'repeat(2, minmax(0, 1fr))', gap: 24, alignItems: 'start' }}>
          <Descriptions className="citizen-details" column={1} size="small" bordered style={{ minWidth: 0 }} styles={{ label: { ...detailCell, width: 120, minWidth: 120, maxWidth: 120 }, content: { ...detailCell, overflow: 'hidden' } }}>
            <Descriptions.Item label="护照号"><DetailValue value={details.passportNo} /></Descriptions.Item>
            <Descriptions.Item label="身份CID号"><DetailValue value={details.cidNumber} cid /></Descriptions.Item>
            <Descriptions.Item label="姓名">
              <DetailValue value={makeCitizenName(details)} />
            </Descriptions.Item>
            <Descriptions.Item label="性别"><DetailValue value={sexText(details.citizenSex)} /></Descriptions.Item>
            <Descriptions.Item label="出生日期"><DetailValue value={formatDate(details.citizenBirthDate)} /></Descriptions.Item>
            <Descriptions.Item label="年龄"><DetailValue value={typeof ageYears === 'number' ? `${ageYears}周岁` : undefined} /></Descriptions.Item>
            <Descriptions.Item label="居住地">
              <DetailValue value={areaText(details.provinceName, details.cityName, details.townName)} />
            </Descriptions.Item>
            <Descriptions.Item label="出生地">
              <DetailValue value={areaText(details.birthProvinceName, details.birthCityName, details.birthTownName)} />
            </Descriptions.Item>
            <Descriptions.Item label="有效期">
              <DetailValue value={formatDateRange(details.passportValidFrom, details.passportValidUntil)} />
            </Descriptions.Item>
          </Descriptions>
          <Descriptions className="citizen-details" column={1} size="small" bordered style={{ minWidth: 0 }} styles={{ label: { ...detailCell, width: 120, minWidth: 120, maxWidth: 120 }, content: { ...detailCell, overflow: 'hidden' } }}>
            {([0, 1, 2] as const).map(slot => <Descriptions.Item key={slot} label={slot === 0 ? '主账户' : '副账户'}>
              <div style={{ display: 'flex', alignItems: 'center', gap: 12, width: '100%', height: 20 }}>
                <div style={{ flex: 1, minWidth: 0 }}><DetailValue value={boundAccounts[slot] ? encodeCc58(boundAccounts[slot]) : undefined} /></div>
                {canWrite && <Button type="link" style={textAction} aria-busy={rebinding} aria-label={`更换${bindingLabel(slot)}`}
                  disabled={!canRebindWallet}
                  onClick={() => { setRebindAddress(''); setRebindSlot(slot); }}>更换</Button>}
              </div>
            </Descriptions.Item>)}
            <Descriptions.Item label="身份上链">
              <div style={{ display: 'flex', alignItems: 'center', gap: 12, width: '100%', height: 20 }}>
                <div style={{ flex: 1, minWidth: 0 }}>
                  <ConfigProvider theme={identityTheme}>
                  <Select<CitizenOnchainIdentityLevel>
                    aria-label="链上身份"
                    size="middle"
                    variant="borderless"
                    placeholder="选择身份"
                    value={identityValue}
                    disabled={!identityEditable}
                    style={{ width: 100, maxWidth: '100%', height: 20 }}
                    onChange={level => setIdentityChoice({ source: actualIdentity, level, editing: editingIdentity })}
                    labelRender={({ value }) => identityLabels[value as CitizenOnchainIdentityLevel]}
                    options={identityOptions}
                  />
                  </ConfigProvider>
                </div>
                <Button type="link" danger={changingIdentity}
                  style={{ ...textAction, ...(!changingIdentity && canSignIdentity ? { color: '#1677ff' } : {}) }}
                  disabled={changingIdentity ? !canChangeIdentity : !canSignIdentity}
                  aria-busy={prepareLoading || completeLoading || chainSubmitting}
                  onClick={() => {
                    if (changingIdentity) setIdentityChoice({ source: 'voting', editing: true });
                    else void prepareOnchainSignature();
                  }}>{changingIdentity ? '更换' : '签名'}</Button>
              </div>
            </Descriptions.Item>
            <Descriptions.Item label="绑定区块号">
              <DetailValue value={details.bindingBlockNumber} />
            </Descriptions.Item>
            <Descriptions.Item label="选举权利"><DetailValue value={details.votingEligible === undefined ? undefined : details.votingEligible ? '有' : '无'} /></Descriptions.Item>
            <Descriptions.Item label="公民状态">{statusTag(binding?.cidStatus === 'REVOKED' ? 'REVOKED' : details.citizenStatus ?? (binding?.cidStatus === 'ACTIVE' ? 'NORMAL' : undefined))}</Descriptions.Item>
            <Descriptions.Item label="投票身份状态"><DetailValue value={statusText(details.identityStatus)} /></Descriptions.Item>
          </Descriptions>
        </div>
        {bindingError && <Space style={{ marginTop: 8 }}><Typography.Text type="danger">{bindingError}</Typography.Text><Button type="link" style={textAction} onClick={() => { void loadFinalizedBinding().catch(() => {}); }}>重试</Button></Space>}
        {kind === '公民' && archived && !canPushOnchain && selectedIdentity !== 'real_name' && !canChooseRealName && <Alert type="warning" showIcon style={{ marginTop: 8 }} message="当前档案或登录权限不满足身份上链条件" description="公民必须年满16周岁、档案正常且具有选举资格。" />}

      </Card>

      <Card
        title="资料库"
        bordered={false}
        style={{ ...glassCardStyle, marginTop: 16 }}
        headStyle={glassCardHeadStyle}
        extra={
          canManageArchive && archived && (
            <Space wrap>
              <Select<CitizenDocumentType>
                value={selectedDocumentType}
                onChange={setSelectedDocumentType}
                style={{ width: 140 }}
                options={CITIZEN_DOCUMENT_TYPES.map((documentType) => ({
                  value: documentType,
                  label: documentType,
                }))}
              />
              <Upload
                beforeUpload={uploadDocument}
                showUploadList={false}
                accept=".pdf,.jpg,.jpeg,.png,.webp"
              >
                <Button type="primary" icon={<UploadOutlined />} loading={documentUploading}>
                  上传资料
                </Button>
              </Upload>
            </Space>
          )
        }
      >
        {!!missingRealNameDocuments.length && !binding?.realNameIdentity &&
          <Alert type="info" showIcon message={`实名必交：${missingRealNameDocuments.join('、')}`} />}
        <Table<CitizenDocument>
          className="onstate-list-surface"
          rowKey="id"
          loading={documentsLoading}
          dataSource={documents}
          pagination={documents.length > 10 ? { pageSize: 10, itemRender: renderPage } : false}
          scroll={{ x: 860 }}
          columns={[
            { title: '文件名', dataIndex: 'fileName', ellipsis: true },
            {
              title: '资料类型',
              dataIndex: 'documentType',
              width: 130,
              render: (value: CitizenDocumentType) => <Tag color="blue">{value}</Tag>,
            },
            {
              title: '大小',
              dataIndex: 'fileSize',
              width: 100,
              render: (value: number) => formatFileSize(value),
            },
            {
              title: '上传人',
              dataIndex: 'uploaderAccountId',
              ellipsis: true,
            },
            {
              title: '上传时间',
              dataIndex: 'uploadedAt',
              width: 180,
              render: (value: string) => formatDateTime(value),
            },
            {
              title: '操作',
              width: 120,
              align: 'center',
              render: (_value, row) => (
                <Space size={4}>
                  <Button
                    type="link"
                    size="small"
                    icon={<DownloadOutlined />}
                    onClick={() => downloadDocument(row)}
                  />
                  {canManageArchive && (
                    <Button type="link" size="small" danger aria-label="删除公民资料" icon={<DeleteOutlined />}
                      onClick={() => setDeleting(row)} />
                  )}
                </Space>
              ),
            },
          ]}
        />
      </Card>

      <EditCitizenModal
        auth={auth}
        open={editOpen}
        citizen={details}
        chainBinding={bindingReady && (binding.realNameIdentity || binding.votingIdentity) ? binding : undefined}
        onFinalized={async registrarCidNumber => {
          // 迁出后沿用返回入口重新读取列表，同局只刷新当前详情。
          if (registrarCidNumber === auth.institutionCidNumber) {
            await loadFinalizedBinding(true);
          } else if (onTransferred) {
            onTransferred(current.cidNumber);
          } else {
            onBack();
          }
        }}
        onClose={() => setEditOpen(false)}
        onSaved={(next) => {
          currentRef.current = next;
          setCurrent(next);
          onUpdated(next);
        }}
      />

      {deleting && <OperationModal directCancel open title="删除公民资料" dismissible confirmLoading={deletingBusy}
        onCancel={() => setDeleting(undefined)} onOk={() => void deleteDocument(deleting)}
        okText="删除" okButtonProps={{ danger: true }}><p>{deleting.fileName}</p></OperationModal>}

      <OperationModal directCancel
        title={rebindSlot === null ? '确认更换账户' : `确认更换${bindingLabel(rebindSlot)}`}
        open={rebindSlot !== null}
        onCancel={() => { setRebindSlot(null); setRebindAddress(''); setRebindScanOpen(false); }}
        confirmLoading={rebinding}
        okText="确认更换"
        cancelText="取消"
        okButtonProps={{ disabled: rebindSlot === null || !canRebindWallet || !rebindAddress.trim() }}
        onOk={() => {
          if (rebindSlot === null) return;
          // 目标位置由所点击行固定，后续签名与提交不再允许另选位置。 / The clicked row fixes the slot for signing and submission.
          void rebindWallet(rebindSlot, rebindAddress.trim());
        }}
      >
        <Typography.Paragraph>仅更换{rebindSlot === null ? '' : bindingLabel(rebindSlot)}，另外两个账户保持不变。</Typography.Paragraph>
        <Typography.Paragraph>身份CID号：<IdentityCidText value={current.cidNumber} /></Typography.Paragraph>
        <Typography.Paragraph style={{ overflowWrap: 'anywhere' }}>当前账户：{rebindSlot !== null && boundAccounts[rebindSlot] ? encodeCc58(boundAccounts[rebindSlot]) : '-'}</Typography.Paragraph>
        <Typography.Paragraph><label htmlFor="citizen-rebind-address">新钱包地址</label></Typography.Paragraph>
        <Space.Compact block>
          <Input id="citizen-rebind-address" value={rebindAddress} placeholder="新地址" onChange={event => setRebindAddress(event.target.value)} />
          <Button icon={<ScanOutlined />} aria-label="扫描账户码" title="扫描账户码" onClick={() => setRebindScanOpen(true)} />
        </Space.Compact>
        <Typography.Paragraph>确认后由新钱包签名，并由当前管理员验证密钥、冷签提交。</Typography.Paragraph>
      </OperationModal>

      {rebindSlot !== null && rebindScanOpen && <ScanAccountModal
        open
        onClose={() => setRebindScanOpen(false)}
        onResolved={(accountId) => {
          setRebindAddress(encodeCc58(accountId));
          setRebindScanOpen(false);
        }}
      />}

      {walletChoice && <OperationModal directCancel
        title={<div style={{ textAlign: 'center' }}>选择签名钱包</div>}
        centered
        width={720}
        open
        dismissible
        onCancel={() => setWalletChoice(null)}
        styles={{
          content: { minHeight: 300, padding: '20px 16px', maxHeight: 'calc(100dvh - 32px)', overflow: 'auto' },
          header: { paddingBottom: 16, marginBottom: 16 },
        }}
      >
        <div style={{ display: 'flex', flexDirection: 'column', gap: 12, width: '100%' }}>
          {([0, 1, 2] as const).map(slot => {
            const { binding, target } = walletChoice;
            const account = slot === 0 ? binding.accountId : binding.backups?.[slot - 1];
            if (!account) return null;
            const address = encodeCc58(account);
            return <Button key={slot} onClick={() => void prepareOnchainSignature(target, account)}
              title={address} style={{ width: '100%', height: 56, justifyContent: 'flex-start', overflow: 'hidden' }}>
              <span style={{ flexShrink: 0 }}>{slot === 0 ? '主账户' : '副账户'}｜</span>
              <span style={{ overflowWrap: 'anywhere', textAlign: 'left', whiteSpace: 'normal' }}>{address}</span>
            </Button>;
          })}
        </div>
      </OperationModal>}

      <CitizenSignatureModal
        title={prepared?.actionLabelZh ?? '公民签名确认'}
        open={!!prepared}
        onCancel={() => setPrepared(null)}
        qrTitle="身份载荷签名二维码"
        qrValue={prepared?.signRequest}
        qrHint="使用该公民本人的公民钱包扫码签名"
        scannerHint="扫描该公民钱包生成的签名响应二维码"
        scannerDisabled={completeLoading}
        scannerLoading={completeLoading}
        onDetected={completeOnchainSignature}
        onScannerError={(msg) => notice.error(msg)}
      />

      {chainSignModal}
      {newWalletSignModal}
    </>
  );
}

// 展示辖区公民列表、类型筛选及档案详情入口。 / Display the list of citizens in the jurisdiction, type screening and file details.


// 注册局顶层视图 —— activeView === 'citizens' 分支。 / Top-level view of the registry - activeView === 'citizens' branch.
// 包含:citizen 列表 + 搜索栏 + 表格 + 直接录入公民弹窗。 / Including: citizen list + search bar + table + direct input citizen pop-up window.


function CitizensViewMakeCitizenName(row: Pick<CitizenRow, 'familyName' | 'givenName'>) {
  return `${row.familyName ?? ''}${row.givenName ?? ''}`.trim() || '-';
}

/** 从 CID 机构段(第二段前 4 位)派生人主体类型:CTZN=公民 / NATP=居民。 / The main type of people derived from the CID institutional segment (the first 4 digits of the second paragraph): CTZN = citizen / NATP = resident. */
function citizenTypeLabel(cidNumber: string): string {
  const code = cidNumber.split('-')[1]?.slice(0, 4);
  if (code === 'CTZN') return '公民';
  if (code === 'NATP') return '居民';
  return '-';
}

type CitizenListRow = CitizenRow | { id: null; cidNumber: string };

export function CitizensView() {
  const { auth, capabilities } = useAuth();
  const scope = useScope(auth);
  const [searchInput, setSearchInput] = useState('');
  const [rows, setRows] = useState<CitizenListRow[]>([]);
  const [loading, setLoading] = useState(false);
  const [searchCid, setSearchCid] = useState('');
  const [nextCursor, setNextCursor] = useState<string | null>(null);
  const [refresh, setRefresh] = useState(0);
  const { frame, size } = useDirectorySize();
  const pager = useDirectoryCursor<string>(JSON.stringify([auth?.accessToken, searchCid, refresh, size]));
  const { page, cursor } = pager;

  // 直接录入弹窗控制 / Directly enter the pop-up window control
  const [createModalOpen, setCreateModalOpen] = useState(false);
  const [selectedCitizen, setSelectedCitizen] = useState<CitizenListRow | null>(null);
  const [registrars, setRegistrars] = useState<Record<string, string | null>>({});
  const [identityLevels, setIdentityLevels] = useState<Record<string, CitizenIdentityDisplay>>({});
  const [chainLookup, setChainLookup] = useState<CitizenChainLookup | null>(null);
  const [chainUnavailable, setChainUnavailable] = useState(false);
  const requestVersion = useRef(0);
  const activeProvinceName = scope.lockedProvinceName;
  const activeCityName = scope.lockedCityName;

  const refreshList = useCallback(async (cidNumber: string, cursor?: string | null) => {
    if (!auth) return;
    const version = ++requestVersion.current;
    setLoading(true);
    try {
      const page = await listCitizens(auth, cidNumber, cursor, size);
      if (version !== requestVersion.current) return;
      setRows(page.items);
      setNextCursor(page.nextCursor ?? null);
      setRegistrars(page.registrars);
      setIdentityLevels(page.identityLevels ?? {});
      setChainLookup(page.chainLookup);
      setChainUnavailable(page.chainUnavailable);
    } catch (error) {
      if (version !== requestVersion.current) return;
      setRows([]);
      setNextCursor(null);
      setRegistrars({});
      setIdentityLevels({});
      setChainLookup(null);
      setChainUnavailable(false);
      notice.error(error, '查询失败');
    } finally {
      if (version === requestVersion.current) setLoading(false);
    }
  }, [auth, size]);

  useEffect(() => {
    setRows([]);
    setSearchCid('');
    setNextCursor(null);
    setSelectedCitizen(null);
    setCreateModalOpen(false);
    setRegistrars({});
    setIdentityLevels({});
    setChainLookup(null);
    setChainUnavailable(false);
    setLoading(false);
    setSearchInput('');
  }, [auth]);

  const browsing = !selectedCitizen;
  useEffect(() => {
    if (!browsing) return;
    void refreshList(searchCid, cursor);
    return () => { requestVersion.current++; };
  }, [browsing, refreshList, searchCid, cursor, refresh]);

  const onSearch = (input: string) => {
    const trimmed = input.trim();
    const upper = trimmed.toUpperCase();
    const cidNumber = upper.includes('-') ? upper : upper.replace(
      /^([A-Z0-9]{5})((?:CTZN|NATP)[A-Z0-9])([0-9]{9})([0-9]{4,10})$/,
      '$1-$2-$3-$4',
    );
    if (trimmed && (!/^[A-Za-z0-9-]+$/.test(trimmed)
        || !/^[A-Z0-9]{5}-(CTZN|NATP)[A-Z0-9]-[0-9]{9}-[0-9]{4,10}$/.test(cidNumber))) {
      notice.warning('请输入完整的公民或居民身份CID号');
      return;
    }
    setSearchCid(cidNumber);
    setRefresh(value => value + 1);
    pager.first();
  };

  // 录入完成后，以实际返回的 CID 重新查询。 / Refresh by the returned CID after creation.
  const handleCreated = (createdCid?: string) => {
    const next = createdCid?.trim();
    if (next) {
      setSearchInput(next);
      setSearchCid(next);
    }
    setRefresh(value => value + 1);
  };

  const handleCitizenUpdated = useCallback((next: CitizenRow) => {
    setSelectedCitizen(next);
    setRows(prev => prev.some(row => row.cidNumber === next.cidNumber)
      ? prev.map(row => row.cidNumber === next.cidNumber ? next : row) : [next]);
  }, []);

  const statusTag = (status: string | undefined) => (
    status === 'NORMAL' ? <Tag color="green">正常</Tag> : <Tag color="red">注销</Tag>
  );

  const citizenColumns: ColumnsType<CitizenListRow> = [
    {
      title: '序号',
      width: 80,
      align: 'center',
      render: (_v: unknown, _r: CitizenListRow, idx: number) => (page - 1) * size + idx + 1,
    },
    {
      title: '护照号',
      dataIndex: 'passportNo',
      align: 'center',
      render: (v: string | undefined) => v ?? '-',
    },
    {
      title: '身份CID号',
      dataIndex: 'cidNumber',
      align: 'center',
      render: (v: string | undefined) => <IdentityCidText value={v ?? '-'} />,
    },
    {
      title: '类型',
      width: 90,
      align: 'center',
      render: (_v: unknown, row) =>
        row.cidNumber ? <Tag color="geekblue">{citizenTypeLabel(row.cidNumber)}</Tag> : '-',
    },
    {
      title: '姓名',
      align: 'center',
      render: (_v: unknown, row) => row.id === null ? '-' : CitizensViewMakeCitizenName(row),
    },
    {
      title: '注册局',
      align: 'center',
      render: (_value, row) => chainUnavailable ? '读取失败' : registrars[row.cidNumber] ?? '无',
    },
    {
      title: '链上身份',
      width: 120,
      align: 'center',
      render: (_value: unknown, row) => {
        const level = chainLookup?.cidNumber === row.cidNumber
          ? chainLookup.status === 'REVOKED' ? 'REVOKED' : chainLookup.identityLevel
          : identityLevels[row.cidNumber];
        switch (level) {
          case 'REVOKED': return statusTag('REVOKED');
          case 'CANDIDATE': return <Tag color="blue">竞选</Tag>;
          case 'VOTING': return <Tag color="green">投票</Tag>;
          case 'REAL_NAME': return <Tag color="cyan">实名</Tag>;
          case 'ANONYMOUS': return <Tag>匿名</Tag>;
          default: return chainUnavailable ? '读取失败' : '-';
        }
      },
    },
  ];

  if (auth && selectedCitizen) {
    const citizen: CitizenDetailRow = selectedCitizen.id === null ? { cidNumber: selectedCitizen.cidNumber } : selectedCitizen;
    return (
      <CitizenDetailPage
        auth={auth}
        citizen={citizen}
        canWrite={capabilities.canBusinessWrite && scope.canWrite}
        provinceName={citizen.provinceName ?? activeProvinceName}
        cityName={citizen.cityName ?? activeCityName}
        onBack={() => setSelectedCitizen(null)}
        onTransferred={cid => {
          setRows(previous => previous.filter(row => row.cidNumber !== cid));
          setChainLookup(null);
          setSelectedCitizen(null);
        }}
        onUpdated={handleCitizenUpdated}
      />
    );
  }



  return (
    <>
      <DirectoryCard title="公民 / 居民列表" actions={
        <DirectorySearch label="查询公民或居民" placeholder="请输入身份CID号查询"
          value={searchInput} onChange={setSearchInput} onSearch={onSearch} disabled={!auth}
          onCreate={capabilities.canBusinessWrite && scope.canWrite ? () => setCreateModalOpen(true) : undefined}
          createDisabled={!auth?.occupyRoles?.length}
        />
      }>
        <div ref={frame} style={directoryListStyle}>
        {chainUnavailable && <Alert type="warning" showIcon message="链上查询失败" style={{ marginBottom: 12 }} />}
        {chainLookup?.status === 'MISSING' && rows.length > 0 &&
          <Alert type="info" showIcon message="链上未查到该 CID" style={{ marginBottom: 12 }} />}
        <Table<CitizenListRow> className="onstate-directory-table" tableLayout="fixed"
          rowKey="cidNumber"
          dataSource={rows}
          loading={loading}
          pagination={false}
          columns={citizenColumns}
          scroll={{ x: 980 }}
          onRow={(record) => ({
            onClick: (event) => {
              // 行点击进入公民详情页,详情页再承接钱包签名与链上推送。 / Click to enter the citizen details page, and the details page will then undertake the wallet signature and on-chain push.
              const target = event.target as EventTarget | null;
              if (target instanceof Element && target.closest('[data-row-action="true"]')) return;
              setSelectedCitizen(record);
            },
            onKeyDown: event => {
              if (event.target !== event.currentTarget || (event.key !== 'Enter' && event.key !== ' ')) return;
              event.preventDefault();
              setSelectedCitizen(record);
            },
            tabIndex: 0,
            style: { cursor: 'pointer' },
          })}
        />
        <DirectoryPager page={page} busy={loading} first={pager.first} previous={pager.previous}
          next={!searchCid && nextCursor ? () => pager.next(nextCursor) : undefined} />
        </div>
      </DirectoryCard>

      {auth && capabilities.canBusinessWrite && scope.canWrite && (
        <CitizenCreateModal
          auth={auth}
          open={createModalOpen}
          onClose={() => setCreateModalOpen(false)}
          onCreated={handleCreated}
        />
      )}
    </>
  );
}
