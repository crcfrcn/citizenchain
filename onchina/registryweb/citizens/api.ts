// 调用公民录入、编辑、身份查询及办理签名接口。 / Call the interface of citizen entry, editing, identity inquiry and signature processing.

import type { AdminAuth } from '@gmb/onchina-platform/authentication/types';
import { assertPasskey, PASSKEY_ASSERTION_HEADER } from '@gmb/onchina-platform/authentication/passkeyClient';
import { passkeySubmitHeaders } from '@gmb/onchina-platform/authentication/security';
import { adminHeaders, adminRequest, request } from '@gmb/onchina-platform/http';

export type CitizenState = 'NORMAL' | 'REVOKED';
export type CitizenSex = 'MALE' | 'FEMALE';
export type CitizenOnchainIdentityLevel = 'voting' | 'candidate';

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
  bindingRevision: number;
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
  cidType: CitizenType;
  accountIds: [string, string, string];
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
};

export const CITIZEN_DOCUMENT_TYPES = ['护照相片', '出生证明', '监护人护照', '其他材料'] as const;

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

export type CitizenChainLookup = {
  cidNumber: string;
  status: 'MISSING' | 'ACTIVE' | 'REVOKED';
  identityLevel: 'VOTING' | 'CANDIDATE' | null;
};

type CitizenPage = PageResult<CitizenRow> & {
  registrars: Record<string, string | null>;
  chainLookup: CitizenChainLookup | null;
  chainUnavailable: boolean;
};

export async function listCitizens(
  auth: AdminAuth,
  cidNumber: string,
  cursor?: string | null,
  pageSize = 50,
): Promise<CitizenPage> {
  const params = new URLSearchParams({ pageSize: String(pageSize) });
  if (cidNumber) params.set('cidNumber', cidNumber);
  if (cursor) params.set('cursor', cursor);
  return request<CitizenPage>(`/api/admin/citizens?${params.toString()}`, {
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
    `/api/admin/citizens/${encodeURIComponent(cidNumber)}/edit`,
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
  return request<string[]>(`/api/admin/citizens/legal-representatives?${params.toString()}`, {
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
  cidNumber: string;
  cidStatus: 'ACTIVE' | 'REVOKED';
  bindingActive: boolean;
  accountId?: string | null;
  backups: [string, string] | null;
  bindingRevision?: number | null;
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
  return request<PrepareCitizenOccupyResult>('/api/admin/citizens', {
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
  return request<SubmitCitizenOccupyResult>('/api/admin/citizens/occupy/submit', {
    method: 'POST',
    headers: jsonAdminHeaders(auth),
    body: JSON.stringify({ requestId, signatures }),
  });
}

/**
 * 换绑段1 prepare:直接按链上 finalized 绑定真源发起。 / Change binding section 1 prepare: directly press the finalized binding on the chain to initiate the real source.
 * 匿名 CID 可由任一在册 CREG/FRG 办理；实名 CID 仅本市 CREG/对应省 FRG， / Anonymous CID can be handled by any registered CREG/FRG; real-name CID is only for the city's CREG/corresponding province FRG,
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
  return request<PrepareCitizenRebindResult>('/api/admin/citizens/rebind/prepare', {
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
  return request<SubmitCitizenRebindResult>('/api/admin/citizens/rebind/submit', {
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
): Promise<FinalizedCitizenBinding> {
  return request<FinalizedCitizenBinding>(
    `/api/admin/citizens/${encodeURIComponent(cidNumber)}/binding`,
    { headers: adminHeaders(auth) },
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
    `/api/admin/citizens/${encodeURIComponent(cidNumber)}/onchain/revoke/prepare`,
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
    `/api/admin/citizens/${encodeURIComponent(cidNumber)}/onchain/prepare`,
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
    `/api/admin/citizens/${encodeURIComponent(cidNumber)}/onchain/complete`,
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
    `/api/admin/citizens/${encodeURIComponent(cidNumber)}/documents`,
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
  formData.append('documentType', documentType);
  return adminRequest<CitizenDocument>(
    `/api/admin/citizens/${encodeURIComponent(cidNumber)}/documents`,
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
    `/api/admin/citizens/${encodeURIComponent(cidNumber)}/documents/${docId}/download`,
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
    `/api/admin/citizens/${encodeURIComponent(cidNumber)}/documents/${docId}`,
    auth,
    { method: 'DELETE', headers: await passkeySubmitHeaders(auth) },
  );
}
