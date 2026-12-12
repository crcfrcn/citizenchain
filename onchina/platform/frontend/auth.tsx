import React from 'react';
import type { CapabilitySet } from './modules';
import type { InstitutionWorkspace } from './workspace';
import { adminHeaders, request, adminRequest, setOnUnauthorized, ApiError } from './http';
import { createContext, useCallback, useContext, useEffect, useMemo, useRef, useState } from 'react';
import { notice } from './controls';
import { EMPTY_CAPABILITIES } from './modules';
import { IdentityCidText } from './codes';
import { Button, Modal, Radio, Space, Typography } from 'antd';
import { QrcodeOutlined } from '@ant-design/icons';
import { parseSignedLoginPayload, CitizenSignaturePanel, parseQrEnvelope } from './qr';

// 定义管理员登录身份、令牌及后端工作台能力的前端类型。 / Define the front-end type of administrator login identity, token and back-end workbench capabilities.


export type TokenAdminAuth = {
  bindingRevision: string;
  personCid: string;
  roleCode: string;
  /** 服务端会话阶段；未完成首次密钥设置时不得进入业务工作台。 / Server session stage; do not enter the business workbench when the initial key setting is not completed. */
  setupRequired: boolean;
  accessToken: string;
  accountId: string;
  /** 当前会话绑定的准确机构 CID；由后端根据激活节点绑定派生。 / The accurate mechanism of the current session binding CID; derived from the back-end binding according to the activation node. */
  institutionCidNumber: string;
  /** 所属机构码(3/4 字符文本,如 FRG/CREG)。 / Affiliated institution code (3/4 character text, such as FRG/CREG). */
  institutionCode: string;
  /** 行政层级标签(NATIONAL/PROVINCE/CITY/TOWN);私权法人/非法人为空。 / ADMINISTRATIVE LEVEL LABEL (NATIONAL/PROVINCE/CITY/TOWN); PRIVATE LEGAL PERSON/ILLEGAL PERSON IS EMPTY. */
  adminLevel?: string | null;
  /** 机构能力位(后端单源下发);前端据此渲染工作台入口。 / Institutional capability position (back-end single source issuance); the front-end renders the entrance of the workbench accordingly. */
  capabilities?: CapabilitySet;
  /** 当前机构工作台清单,用于按机构类型挂载 UI。 / The current institutional workbench list is used to mount UI by institutional type. */
  workspace?: InstitutionWorkspace;
  /** 管理员姓、名与链上管理员记录保持同名；页面仅在展示时合并。 / The administrator's surname and first name remain the same as the administrator record on the chain; the page is only merged when displayed. */
  familyName: string;
  givenName: string;
  scopeProvinceName?: string | null;
  /** 市级及以下机构所属的市。 / The city to which the institutions at the municipal level and below belong. */
  scopeCityName?: string | null;
  /** 镇级机构所属的镇。 / The town to which the town-level institution belongs. */
  scopeTownName?: string | null;
  /** 当前管理员所属机构简称,字段名与 subjects.short_name 保持唯一命名。 / The abbreviation of the current administrator's institution, the field name and subjects.short_name are uniquely named. */
  shortName?: string | null;
};

export type AdminAuth = TokenAdminAuth;

export function isTokenAuth(auth: AdminAuth): auth is TokenAdminAuth {
  return 'accessToken' in auth;
}

// 在sessionStorage保存和校验管理员公开登录态。 / Save and check the administrator's public login status in sessionStorage.


// 登录态只保留当前严格形状（完整会话上下文及setupRequired）； / The login state only retains the current strict shape (complete session context and setupRequired);
// 解析失败的历史形状一律丢弃，避免读出空字段或形成兼容分支。 / All historical shapes that fail to parse should be discarded to avoid reading empty fields or forming compatible branches.
const AUTH_STORAGE_KEY = 'onchina_admin_auth';

export function readStoredAuth(): AdminAuth | null {
  try {
    const raw = sessionStorage.getItem(AUTH_STORAGE_KEY);
    if (!raw) return null;
    const parsed = JSON.parse(raw) as Partial<AdminAuth>;
    if (
      typeof parsed === 'object' &&
      parsed &&
      typeof parsed.bindingRevision === 'string' && /^[1-9][0-9]*$/.test(parsed.bindingRevision) &&
      BigInt(parsed.bindingRevision) <= 18446744073709551615n &&
      typeof parsed.personCid === 'string' && parsed.personCid.length > 0 && typeof parsed.roleCode === 'string' && parsed.roleCode.length > 0 && !('walletRevision' in parsed) && !('walletNamespace' in parsed) &&
      typeof parsed.institutionCidNumber === 'string' && parsed.institutionCidNumber.length > 0 &&
      typeof parsed.setupRequired === 'boolean' &&
      'accessToken' in parsed &&
      typeof parsed.accessToken === 'string' &&
      typeof parsed.accountId === 'string' &&
      typeof parsed.institutionCode === 'string' && typeof parsed.familyName === 'string' && typeof parsed.givenName === 'string'
    ) {
      return parsed as AdminAuth;
    }
    return null;
  } catch {
    return null;
  }
}

export function writeStoredAuth(auth: AdminAuth) {
  try {
    sessionStorage.setItem(AUTH_STORAGE_KEY, JSON.stringify(auth));
  } catch {
    // 静默:隐身模式或 sessionStorage 不可用时不阻塞流程 / Silent: Do not block the flow when stealth mode or sessionStorage is not available
  }
}

export function clearStoredAuth() {
  try {
    sessionStorage.removeItem(AUTH_STORAGE_KEY);
  } catch {
    // 静默 / Be silent
  }
}

// 调用登录二维码、会话检查、登出和节点绑定接口。 / Call the login QR code, session check, logout and node binding interface.


export type AdminAuthCheck = {
  bindingRevision: string;
  personCid: string;
  roleCode: string;
  setupRequired: boolean;
  ok: boolean;
  accountId: string;
  institutionCidNumber: string;
  institutionCode: string;
  adminLevel?: string | null;
  capabilities?: CapabilitySet;
  workspace?: InstitutionWorkspace;
  familyName: string;
  givenName: string;
  scopeProvinceName?: string | null;
  scopeCityName?: string | null;
  scopeTownName?: string | null;
  shortName?: string | null;
};

export type AdminIdentifyResult = {
  bindingRevision: string;
  personCid: string;
  roleCode: string;
  setupRequired: boolean;
  accountId: string;
  institutionCidNumber: string;
  institutionCode: string;
  adminLevel?: string | null;
  capabilities?: CapabilitySet;
  workspace?: InstitutionWorkspace;
  familyName: string;
  givenName: string;
  scopeProvinceName?: string | null;
  scopeCityName?: string | null;
  scopeTownName?: string | null;
  shortName?: string | null;
};

export type AdminQrSignRequestResult = {
  challengeId: string;
  challengePayload: string;
  loginQrPayload: string;
  origin: string;
  domain: string;
  sessionId: string;
  expiresAt: number;
};

export type AdminVerifyResult = {
  accessToken: string;
  expiresAt: number;
  admin: AdminIdentifyResult;
};

export type AdminInstitutionCandidate = {
  candidateId: string;
  personCid: string;
  roleCode: string;
  roleName: string;
  institutionCode: string;
  adminLevel?: string | null;
  institutionCidNumber?: string | null;
  frgProvinceCode?: string | null;
  fullName?: string | null;
  shortName?: string | null;
  fullNameZh?: string | null;
  shortNameZh?: string | null;
  fullNameEn?: string | null;
  shortNameEn?: string | null;
  scopeProvinceName?: string | null;
  scopeCityName?: string | null;
  scopeTownName?: string | null;
};

export type NodeBindingRequired = {
  bindingChallengeId: string;
  accountId: string;
  candidates: AdminInstitutionCandidate[];
};

export type PersonalIdentity = {
  cid: string;
  wallet: string;
  mainWallet: string;
  genesisHash: string;
  bindingRevision: string;
};

export type PersonalAuth = PersonalIdentity & { accessToken: string };

const PERSONAL_STORAGE_KEY = 'onchina_personal_auth';

export function readPersonalAuth(): PersonalAuth | null {
  try {
    const data: unknown = JSON.parse(sessionStorage.getItem(PERSONAL_STORAGE_KEY) ?? 'null');
    if (!data || typeof data !== 'object') return null;
    const value = data as Record<string, unknown>;
    if (typeof value.accessToken !== 'string' || !value.accessToken || typeof value.cid !== 'string'
      || typeof value.wallet !== 'string' || typeof value.mainWallet !== 'string'
      || typeof value.genesisHash !== 'string' || typeof value.bindingRevision !== 'string') return null;
    return {
      accessToken: value.accessToken, cid: value.cid, wallet: value.wallet,
      mainWallet: value.mainWallet, genesisHash: value.genesisHash, bindingRevision: value.bindingRevision,
    };
  } catch {
    return null;
  }
}

export function savePersonalAuth(auth: PersonalAuth | null) {
  try {
    if (auth) sessionStorage.setItem(PERSONAL_STORAGE_KEY, JSON.stringify(auth));
    else sessionStorage.removeItem(PERSONAL_STORAGE_KEY);
  } catch {
    // The current tab can keep the session in memory.
  }
}

export function checkPersonalAuth(auth: PersonalAuth): Promise<PersonalIdentity> {
  return request('/api/personal/auth/check', { headers: { Authorization: `Bearer ${auth.accessToken}` } });
}

export function personalLogout(auth: PersonalAuth): Promise<void> {
  return request('/api/personal/auth/logout', { method: 'POST', headers: { Authorization: `Bearer ${auth.accessToken}` } });
}

export type AdminLoginCompleteResult = {
  status: 'SUCCESS' | 'BINDING_REQUIRED';
  accessToken?: string;
  expiresAt?: number;
  personal?: PersonalIdentity;
  admin?: AdminIdentifyResult;
  binding?: NodeBindingRequired;
};

export type AdminQrLoginStatus = {
  status: 'PENDING' | 'SUCCESS' | 'EXPIRED';
  message: string;
  accessToken?: string;
  expiresAt?: number;
  personal?: PersonalIdentity;
  admin?: AdminIdentifyResult;
};

export async function createAdminQrSignRequest(input: {
  identityQr: string;
  origin: string;
  sessionId: string;
  personal?: boolean;
}): Promise<AdminQrSignRequestResult> {
  return request<AdminQrSignRequestResult>('/api/admin/auth/qr/sign-request', {
    method: 'POST',
    headers: { 'content-type': 'application/json' },
    body: JSON.stringify(input),
  });
}

export async function queryAdminQrLoginResult(
  challengeId: string,
  sessionId: string,
): Promise<AdminQrLoginStatus> {
  const params = new URLSearchParams({ challengeId, sessionId });
  return request<AdminQrLoginStatus>(`/api/admin/auth/qr/result?${params.toString()}`, {
    method: 'GET',
  });
}

export async function completeAdminQrLogin(input: {
  challengeId: string;
  sessionId?: string;
  accountId: string;
  signature: string;
}): Promise<AdminLoginCompleteResult> {
  return request<AdminLoginCompleteResult>('/api/admin/auth/qr/complete', {
    method: 'POST',
    headers: { 'content-type': 'application/json' },
    body: JSON.stringify(input),
  });
}

export async function confirmNodeBinding(input: {
  bindingChallengeId: string;
  candidateId: string;
}): Promise<AdminVerifyResult> {
  return request<AdminVerifyResult>('/api/admin/auth/node-binding/confirm', {
    method: 'POST',
    headers: { 'content-type': 'application/json' },
    body: JSON.stringify(input),
  });
}

/** 主动登出:通知后端销毁 session。best-effort,不阻塞前端退出流程。 / Active logout: notify the back-end to destroy the session. Best-effort, do not block the front-end exit process. */
export async function adminLogout(auth: AdminAuth): Promise<void> {
  try {
    await request<string>('/api/admin/auth/logout', {
      method: 'POST',
      headers: adminHeaders(auth),
    });
  } catch {
    // 静默:即使后端不可达也不影响前端退出。 / Silent: Even if the back-end cannot be reached, it will not affect the front-end exit.
  }
}

export async function checkAdminAuth(auth: AdminAuth): Promise<AdminAuthCheck> {
  return request<AdminAuthCheck>('/api/admin/auth/check', {
    headers: adminHeaders(auth),
  });
}

// 执行浏览器WebAuthn注册和断言，将结果换取一次性授权。 / Execute browser WebAuthn registration and assertions, and exchange the results for one-time authorization.


interface ServerPublicKeyCredentialDescriptor {
  type: "public-key";
  id: string;
  transports?: string[];
}

interface ServerCreationOptions {
  publicKey: {
    rp: { id?: string; name: string };
    user: { id: string; name: string; displayName: string };
    challenge: string;
    pubKeyCredParams: PublicKeyCredentialParameters[];
    timeout?: number;
    excludeCredentials?: ServerPublicKeyCredentialDescriptor[];
    authenticatorSelection?: AuthenticatorSelectionCriteria;
    attestation?: AttestationConveyancePreference;
  };
}

interface ServerRequestOptions {
  publicKey: {
    challenge: string;
    timeout?: number;
    rpId?: string;
    allowCredentials?: ServerPublicKeyCredentialDescriptor[];
    userVerification?: UserVerificationRequirement;
  };
}

interface PasskeyBeginResponse<T> {
  ceremonyId: string;
  challenge: T;
}

interface PasskeyAssertionResponse {
  assertionId: string;
  expiresAt: number;
}

function b64urlToBuffer(value: string): ArrayBuffer {
  const b64 = value.replace(/-/g, "+").replace(/_/g, "/");
  const pad = b64.length % 4 ? "=".repeat(4 - (b64.length % 4)) : "";
  const binary = atob(b64 + pad);
  const bytes = new Uint8Array(binary.length);
  for (let i = 0; i < binary.length; i += 1) {
    bytes[i] = binary.charCodeAt(i);
  }
  return bytes.buffer;
}

function bufferToB64url(buffer: ArrayBuffer): string {
  const bytes = new Uint8Array(buffer);
  let binary = "";
  for (let i = 0; i < bytes.length; i += 1) {
    binary += String.fromCharCode(bytes[i]);
  }
  return btoa(binary).replace(/\+/g, "-").replace(/\//g, "_").replace(/=+$/, "");
}

function toDescriptors(
  list: ServerPublicKeyCredentialDescriptor[] | undefined,
): PublicKeyCredentialDescriptor[] | undefined {
  return list?.map((c) => ({
    type: c.type,
    id: b64urlToBuffer(c.id),
    transports: c.transports as AuthenticatorTransport[] | undefined,
  }));
}

function ensurePasskeyAvailable() {
  if (typeof window === "undefined" || typeof navigator === "undefined") {
    throw new Error("当前环境不支持 passkey");
  }
  if (!window.isSecureContext) {
    throw new Error("当前页面不是安全环境，请使用节点显示的链上中国公信 HTTPS 入口访问");
  }
  if (!("PublicKeyCredential" in window) || !navigator.credentials) {
    throw new Error("当前浏览器不支持 passkey，请使用新版 Chrome 或 Edge");
  }
}

function passkeyBrowserError(error: unknown, fallback: string): Error {
  if (!(error instanceof DOMException)) {
    return error instanceof Error ? error : new Error(fallback);
  }
  if (error.name === "NotAllowedError") {
    return new Error("passkey 验证已取消或未完成，请重试");
  }
  if (error.name === "SecurityError") {
    return new Error("登录域名或浏览器安全校验未通过，请使用节点显示的链上中国公信 HTTPS 入口访问");
  }
  if (error.name === "NotSupportedError") {
    return new Error("当前浏览器不支持 passkey，请使用新版 Chrome 或 Edge");
  }
  if (error.name === "InvalidStateError") {
    return new Error("当前管理员已注册过 passkey，可直接更新或使用已有密钥");
  }
  if (error.name === "AbortError") {
    return new Error("passkey 操作已取消");
  }
  return new Error(error.message || fallback);
}

/** 注册一个新的 passkey 到当前管理员账户。 / Register a new passkey to the current administrator account. */
export async function registerPasskey(auth: AdminAuth): Promise<void> {
  ensurePasskeyAvailable();
  // 首次强制初始化不能要求尚不存在的旧密钥；已有凭证变更验证一次现有Passkey。 / The first forced initialization cannot require an old key that does not exist; the existing pass is changed to verify the existing Passkey once.
  const assertion = auth.setupRequired ? null : await assertPasskey(auth);
  const begin = await adminRequest<PasskeyBeginResponse<ServerCreationOptions>>(
    "/api/admin/auth/passkey/register/begin",
    auth,
    { method: "POST" },
  );
  const pk = begin.challenge.publicKey;
  const publicKey: PublicKeyCredentialCreationOptions = {
    rp: pk.rp,
    user: {
      id: b64urlToBuffer(pk.user.id),
      name: pk.user.name,
      displayName: pk.user.displayName,
    },
    challenge: b64urlToBuffer(pk.challenge),
    pubKeyCredParams: pk.pubKeyCredParams,
    timeout: pk.timeout,
    excludeCredentials: toDescriptors(pk.excludeCredentials),
    authenticatorSelection: pk.authenticatorSelection,
    attestation: pk.attestation,
  };
  let credential: PublicKeyCredential | null;
  try {
    credential = (await navigator.credentials.create({ publicKey })) as PublicKeyCredential | null;
  } catch (error) {
    throw passkeyBrowserError(error, "passkey 注册失败");
  }
  if (!credential) {
    throw new Error("passkey 注册已取消");
  }
  const response = credential.response as AuthenticatorAttestationResponse;
  const body = {
    ceremonyId: begin.ceremonyId,
    credential: {
      id: credential.id,
      rawId: bufferToB64url(credential.rawId),
      type: credential.type,
      response: {
        attestationObject: bufferToB64url(response.attestationObject),
        clientDataJSON: bufferToB64url(response.clientDataJSON),
      },
      extensions: credential.getClientExtensionResults(),
    },
  };
  await adminRequest("/api/admin/auth/passkey/register/finish", auth, {
    method: "POST",
    headers: { "content-type": "application/json", ...(assertion ? { [PASSKEY_ASSERTION_HEADER]: assertion } : {}) },
    body: JSON.stringify(body),
  });
}

/** 完成一次 passkey 断言,返回一次性 assertion_id(作为 X-Passkey-Assertion 头)。 / Complete a passkey assertions and return a single assertion_id (as an X-Passkey-Assertion header). */
export async function assertPasskey(auth: AdminAuth): Promise<string> {
  ensurePasskeyAvailable();
  const begin = await adminRequest<PasskeyBeginResponse<ServerRequestOptions>>(
    "/api/admin/auth/passkey/assert/begin",
    auth,
    { method: "POST" },
  );
  const pk = begin.challenge.publicKey;
  const publicKey: PublicKeyCredentialRequestOptions = {
    challenge: b64urlToBuffer(pk.challenge),
    timeout: pk.timeout,
    rpId: pk.rpId,
    allowCredentials: toDescriptors(pk.allowCredentials),
    userVerification: pk.userVerification,
  };
  let credential: PublicKeyCredential | null;
  try {
    credential = (await navigator.credentials.get({ publicKey })) as PublicKeyCredential | null;
  } catch (error) {
    throw passkeyBrowserError(error, "passkey 验证失败");
  }
  if (!credential) {
    throw new Error("passkey 验证已取消");
  }
  const response = credential.response as AuthenticatorAssertionResponse;
  const body = {
    ceremonyId: begin.ceremonyId,
    credential: {
      id: credential.id,
      rawId: bufferToB64url(credential.rawId),
      type: credential.type,
      response: {
        authenticatorData: bufferToB64url(response.authenticatorData),
        clientDataJSON: bufferToB64url(response.clientDataJSON),
        signature: bufferToB64url(response.signature),
        userHandle: response.userHandle ? bufferToB64url(response.userHandle) : null,
      },
      extensions: credential.getClientExtensionResults(),
    },
  };
  const result = await adminRequest<PasskeyAssertionResponse>(
    "/api/admin/auth/passkey/assert/finish",
    auth,
    {
      method: "POST",
      headers: { "content-type": "application/json" },
      body: JSON.stringify(body),
    },
  );
  return result.assertionId;
}

export const passkeyClient = { assert: assertPasskey, register: registerPasskey };

interface PasskeyStatusResponse {
  registered: boolean;
}

/** 查询当前管理员是否已注册 passkey(驱动操作列红点 / 登录默认跳转)。 / Query whether the current administrator has registered passkey (driver operation column red dot / login default jump). */
export async function getPasskeyStatus(auth: AdminAuth): Promise<boolean> {
  const result = await adminRequest<PasskeyStatusResponse>(
    "/api/admin/auth/passkey/status",
    auth,
    { method: "GET" },
  );
  if (typeof result.registered !== 'boolean') throw new Error('密钥状态响应格式错误');
  return result.registered;
}

/** 重要/特殊操作提交头:断言令牌随此头发送给后端消费。 / Important/special operation submission header: the assertions token is sent to the back-end for consumption with this header. */
/// passkey 断言请求头名。 / Passkey assertions request the first name.
/// 全仓统一小写:后端 `platform/security.rs` 用 `HeaderName::from_static` 注册, / All warehouse unified lowercase: back-end `platform/security.rs` register with `HeaderName::from_static`,
/// 该 API 只接受小写、否则 panic;`onchina/platform/auth.rs` 同名常量亦为小写。 / This API only accepts lowercase, otherwise panic;`onchina/platform/auth.rs` constants of the same name are also lowercase.
export const PASSKEY_ASSERTION_HEADER = "x-passkey-assertion";

// 维护唯一管理员登录上下文、后端能力及会话密钥状态。 / Maintain the unique administrator login context, back-end capability and session key status.


// CapabilitySet 定义在 modules.ts;此处 re-export 保持既有引用路径。 / CapabilitySet is defined in modules.ts; here re-export maintains the existing reference path.
export type { CapabilitySet };

export type PasskeyState =
  | { status: 'loading' }
  | { status: 'ready'; registered: boolean }
  | { status: 'error' };

/** 注册状态只属于当前准确会话；换令牌或机构时消费新登录快照，旧刷新不得覆盖。 / The registration status only belongs to the current accurate session; new login snapshots are consumed when changing tokens or institutions, and old refreshes cannot be overwritten. */
function sameSession(left: AdminAuth | null, right: AdminAuth | null): boolean {
  return left !== null && right !== null
    && left.accessToken === right.accessToken
    && left.bindingRevision === right.bindingRevision
    && left.personCid === right.personCid
    && left.roleCode === right.roleCode
    && left.accountId === right.accountId
    && left.institutionCidNumber === right.institutionCidNumber
    && left.institutionCode === right.institutionCode;
}

/** 登录态 → 能力位:直接取后端会话下发的 capabilities(后端单源),未下发则空能力兜底。 / Map login state to capability bits using capabilities issued by the backend session as the sole source; fall back to an empty capability set if absent. */
export function resolveRoleCapabilities(auth: AdminAuth | null): CapabilitySet {
  return auth?.capabilities ?? EMPTY_CAPABILITIES;
}

export interface AuthContextValue {
  auth: AdminAuth | null;
  personalAuth: PersonalAuth | null;
  setPersonalAuth: (auth: PersonalAuth | null) => void;
  setAuth: (auth: AdminAuth | null) => void;
  logout: () => void;
  capabilities: CapabilitySet;
  passkeyState: PasskeyState;
  refreshPasskey: () => Promise<void>;
}

const AuthContext = createContext<AuthContextValue | null>(null);

export interface AuthProviderProps {
  children: React.ReactNode;
}

export const AuthProvider: React.FC<AuthProviderProps> = ({ children }) => {
  const [auth, setAuthState] = useState<AdminAuth | null>(() => readStoredAuth());
  const [personalAuth, setPersonalState] = useState(() => readStoredAuth() ? null : readPersonalAuth());
  const authRef = useRef(auth);
  authRef.current = auth;
  const passkeyRequest = useRef(0);
  const refreshPasskey = useCallback(async () => {
    const current = authRef.current;
    const requestId = ++passkeyRequest.current;
    if (!current) return;
    const registered = await getPasskeyStatus(current);
    if (requestId === passkeyRequest.current && sameSession(authRef.current, current)) {
      setAuthState(previous => sameSession(previous, current) && previous
        ? { ...previous, setupRequired: !registered } : previous);
    }
  }, []);

  // 登录/会话检查已返回初始化阶段；读取页面不再额外等待密钥查询。 / The login/session check has returned to the initialization stage; the reading page no longer waits for the key query.
  const passkeyState: PasskeyState = auth
    ? { status: 'ready', registered: !auth.setupRequired } : { status: 'loading' };

  // auth 变化时同步 sessionStorage。null 时走 clearStoredAuth。 / Synchronize sessionStorage when auth changes. When null, go to clearStoredAuth.
  useEffect(() => {
    if (auth) {
      writeStoredAuth(auth);
    } else {
      clearStoredAuth();
    }
  }, [auth]);

  const setPersonalAuth = useCallback((next: PersonalAuth | null) => {
    setPersonalState(next);
    savePersonalAuth(next);
    if (next) setAuthState(null);
  }, []);

  const setAuth = useCallback((next: AdminAuth | null) => {
    setAuthState(next);
    if (next) setPersonalAuth(null);
  }, [setPersonalAuth]);

  const logout = useCallback(() => {
    setAuthState(null);
    setPersonalAuth(null);
  }, [setPersonalAuth]);

  // ── 401 拦截：token 失效时自动登出 + 提示 ── / ── 401 Interception: Automatic cancellation when token is invalid + prompt ──
  const logoutRef = useRef(logout);
  logoutRef.current = logout;
  useEffect(() => {
    setOnUnauthorized(() => {
      notice.warning('登录已过期，请重新登录');
      logoutRef.current();
    });
    return () => setOnUnauthorized(null);
  }, [auth?.bindingRevision, auth?.personCid, auth?.accessToken, auth?.accountId, auth?.institutionCidNumber, auth?.institutionCode, personalAuth?.accessToken]);

  // 换会话或卸载时丢弃尚未结束的状态刷新；不在切页时发起密钥查询。 / Discard the unfinised status refresh when changing the session or uninstalling; do not initiate the key query when cutting the page.
  useEffect(() => {
    return () => { ++passkeyRequest.current; };
  }, [auth?.bindingRevision, auth?.personCid, auth?.accessToken, auth?.accountId, auth?.institutionCidNumber, auth?.institutionCode, refreshPasskey]);

  const capabilities = useMemo(() => resolveRoleCapabilities(auth), [auth]);

  const value = useMemo<AuthContextValue>(
    () => ({ auth, setAuth, personalAuth, setPersonalAuth, logout, capabilities, passkeyState, refreshPasskey }),
    [auth, setAuth, personalAuth, setPersonalAuth, logout, capabilities, passkeyState, refreshPasskey],
  );

  return <AuthContext.Provider value={value}>{children}</AuthContext.Provider>;
};

export function useAuthContext(): AuthContextValue {
  const ctx = useContext(AuthContext);
  if (!ctx) {
    throw new Error('useAuthContext 必须在 <AuthProvider> 内部使用');
  }
  return ctx;
}

// 向业务组件暴露同一认证Context中的登录态和能力。 / Expose the login status and capabilities in the same authentication Context to business components.


export type UseAuthResult = AuthContextValue;

export function useAuth(): UseAuthResult {
  return useAuthContext();
}

// 读取当前管理员Passkey状态并协调本人注册或更新。 / Read the current administrator's Password status and coordinate your registration or update.


interface UsePasskeyRegistration {
  /** 是否已注册 passkey;null=未知(加载中或出错)。 / Whether it has been registered passkey;null=unknown (loading or error). */
  registered: boolean | null;
  busy: boolean;
  register: () => Promise<void>;
  refresh: () => Promise<void>;
}

export function usePasskeyRegistration(): UsePasskeyRegistration {
  const { auth, passkeyState, refreshPasskey } = useAuth();
  const registered = passkeyState.status === 'ready' ? passkeyState.registered : null;
  const [busy, setBusy] = useState(false);

  const register = useCallback(async () => {
    if (!auth) return;
    setBusy(true);
    try {
      await passkeyClient.register(auth);
      // 工作台菜单和密钥按钮消费同一份状态，设置成功后同步刷新。 / The workbench menu and the key button consume the same state, and refresh synchronously after the setting is successful.
      await refreshPasskey();
      notice.success("passkey 密钥已设置");
    } catch (error) {
      notice.error(error, "passkey 设置失败");
    } finally {
      setBusy(false);
    }
  }, [auth, refreshPasskey]);

  return { registered, busy, register, refresh: refreshPasskey };
}

// 调用管理员敏感动作准备、冷签确认和安全授权接口。 / Call the administrator's sensitive action preparation, cold signature confirmation and security authorization interface.


export const SECURITY_GRANT_HEADER = 'x-cid-security-grant';

export type AdminActionType =
  | 'CREATE_SUBORDINATE_REGISTRY'
  | 'DELETE_SUBORDINATE_REGISTRY'
  | 'INSTITUTION_CREATE'
  | 'INSTITUTION_UPDATE'
  | 'INSTITUTION_CREATE_ACCOUNT'
  | 'INSTITUTION_DELETE_ACCOUNT'
  | 'INSTITUTION_UPLOAD_DOCUMENT'
  | 'INSTITUTION_DELETE_DOCUMENT'
  | 'NODE_BINDING_UNBIND'
  | 'CITIZEN_ONCHAIN_PUSH'
  | (string & {});

export type AdminOperationAuth = 'SESSION' | 'PASSKEY' | 'PASSKEY_COLD_SIGN';

export type PrepareAdminActionOutput = {
  actionId: string;
  actionType: AdminActionType;
  actorCidNumber: string;
  signRequest?: string | null;
  payloadHash: string;
  authType: AdminOperationAuth;
  expiresAt: number;
};

export type AdminSecurityGrantOutput = {
  grantId: string;
  actionType: AdminActionType;
  actorCidNumber: string;
  authType: AdminOperationAuth;
  target: string;
  expiresAt: number;
};

export async function prepareAdminAction(
  auth: AdminAuth,
  actionType: AdminActionType,
  payload: unknown,
): Promise<PrepareAdminActionOutput> {
  return adminRequest<PrepareAdminActionOutput>('/api/admin/actions/prepare', auth, {
    method: 'POST',
    headers: { 'content-type': 'application/json' },
    body: JSON.stringify({ actionType: actionType, payload }),
  });
}

// PASSKEY_COLD_SIGN commit 只携带 CitizenWallet 扫码签名响应字段。 / PASSKEY_COLD_SIGN commit only carries the CitizenWallet scan signature response field.
export async function commitAdminAction<T>(
  auth: AdminAuth,
  input: {
    actionId: string;
    accountId?: string;
    signature?: string;
    payloadHash: string;
    actionType: AdminActionType;
  },
): Promise<T> {
  const { actionType, ...payload } = input;
  const headers = ['CREATE_SUBORDINATE_REGISTRY', 'DELETE_SUBORDINATE_REGISTRY', 'NODE_BINDING_UNBIND'].includes(actionType)
    ? await passkeySubmitHeaders(auth, { 'content-type': 'application/json' })
    : { 'content-type': 'application/json' };
  return adminRequest<T>('/api/admin/actions/commit', auth, {
    method: 'POST',
    headers,
    body: JSON.stringify(payload),
  });
}

// 组件提供的「扫码签名」回调:给定已 prepare 的 PASSKEY_COLD_SIGN 动作, / The "scan code signature" callback provided by the component: given the prepared PASSKEY_COLD_SIGN action,
// 弹出公民钱包二维码并扫描签名响应,解析出 account_id/signature 回传。 / Pop up the CitizenWallet QR code and scan the signature response to parse the account_id/signature and send it back.
export type ScanSignResolver = (
  prepared: PrepareAdminActionOutput,
) => Promise<{ accountId: string; signature: string }>;

// 统一的 PASSKEY_COLD_SIGN 安全授权:prepare → 组件扫码签名 → commit 取回一次性 grant。 / Unified PASSKEY_COLD_SIGN security authorization: prepare → component scan code signature → commit retrieve one-time grant.
// SESSION 动作不走这里(无 commit,业务 handler 仅凭会话执行)。 / SESSION action does not go here (no commit, business handler only executes by session).
export async function createScanSignSecurityGrant(
  auth: AdminAuth,
  actionType: AdminActionType,
  payload: unknown,
  signWithScan: ScanSignResolver,
): Promise<AdminSecurityGrantOutput> {
  const prepared = await prepareAdminAction(auth, actionType, payload);
  if (prepared.authType !== 'PASSKEY_COLD_SIGN' || !prepared.signRequest) {
    throw new Error('该操作缺少公民钱包扫码签名请求');
  }
  const { accountId, signature } = await signWithScan(prepared);
  return commitAdminAction<AdminSecurityGrantOutput>(auth, {
    actionId: prepared.actionId,
    accountId,
    signature,
    payloadHash: prepared.payloadHash,
    actionType: prepared.actionType,
  });
}

// PASSKEY_COLD_SIGN 正式业务提交必须同时携带两份一次性凭证: / PASSKEY_COLD_SIGN Formal business submission must carry two one-time vouchers at the same time:
// 1) CitizenWallet 扫码签名一次得到的 security grant; / 1) CitizenWallet scans the code and signs once to get the security grant;
// 2) 当前管理员本机 passkey 断言。 / 2) The current administrator's local passkey assertions.
// 后端 require_admin_security_grant 会先消费 passkey,再消费 grant;二者缺一即 fail-closed。 / The back-end require_admin_security_grant will consume passkey first, and then consume grant; if one of the two is missing, it will fail-closed.
export async function securityGrantSubmitHeaders(
  auth: AdminAuth,
  securityGrant: AdminSecurityGrantOutput,
  baseHeaders: Record<string, string> = {},
): Promise<Record<string, string>> {
  const passkeyAssertion = await passkeyClient.assert(auth);
  return {
    ...baseHeaders,
    [SECURITY_GRANT_HEADER]: securityGrant.grantId,
    [PASSKEY_ASSERTION_HEADER]: passkeyAssertion,
  };
}

// 本地写(Passkey 档)提交头:只需当前管理员本机 passkey 断言,不走 prepare/扫码签名/commit。 / Local write (Passkey file) submission header: only need the current administrator's local passkey assertions, do not go to prepare/scan code signature/commit.
// 后端 require_admin_security_grant 对 Passkey 档只校验 passkey 断言 + 角色,不消费冷签 grant。 / The back-end require_admin_security_grant only checks the passkey assertions + role for the Passkey file, and does not consume the cold signature grant.
export async function passkeySubmitHeaders(
  auth: AdminAuth,
  baseHeaders: Record<string, string> = {},
): Promise<Record<string, string>> {
  const passkeyAssertion = await passkeyClient.assert(auth);
  return {
    ...baseHeaders,
    [PASSKEY_ASSERTION_HEADER]: passkeyAssertion,
  };
}

// 最常用路径：prepare → CitizenWallet 一次签名响应回扫 commit → passkey → 返回正式业务提交头。 / The most commonly used path: prepare → CitizenWallet one-time signature response sweep back commit → passkey → return to the formal business submission header.
// 调用方只负责传入与业务请求逐字段一致的 payload,避免授权和提交出现第二真源。 / The caller is only responsible for inputting a field-by-field payload consistent with the business request to avoid a second true source in authorization and submission.
export async function createColdSignSubmitHeaders(
  auth: AdminAuth,
  actionType: AdminActionType,
  payload: unknown,
  signWithScan: ScanSignResolver,
  baseHeaders: Record<string, string> = {},
): Promise<Record<string, string>> {
  const grant = await createScanSignSecurityGrant(auth, actionType, payload, signWithScan);
  return securityGrantSubmitHeaders(auth, grant, baseHeaders);
}

/** 本地解绑复用已有 prepare/commit 协议；无需钱包扫码，不新增界面入口。 / Locally unbind and reuse the existing prepare/commit protocol; no need to scan the wallet code, no new interface entrance is added. */
export async function unbindNodeInstitution(auth: AdminAuth): Promise<void> {
  const prepared = await prepareAdminAction(auth, 'NODE_BINDING_UNBIND', {});
  if (prepared.authType !== 'PASSKEY' || prepared.signRequest) throw new Error('解绑鉴权类型异常');
  await commitAdminAction(auth, {
    actionId: prepared.actionId, actionType: prepared.actionType,
    payloadHash: prepared.payloadHash,
  });
}

// 呈现管理员二维码登录及任职机构和岗位选择。 / Present the administrator's QR code login and the choice of the institution and position.


// 独立的登录页组件:渲染未登录态(QR 扫码登录 + 签名请求/响应), / Independent login page component: render unlogged state (QR scan login + signature request/response),
// 持有登录相关 state / handler / useEffect / videoRef, / Hold the login-related state / handler / useEffect / videoRef,
// 登录成功后通过 useAuth().setAuth 写入全局,App.tsx 只负责在 !auth 时渲染 <LoginView />。 / After logging in successfully, write to the global through useAuth().setAuth, App.tsx is only responsible for ! Render <LoginView /> when auth.


function createSessionId(): string {
  if (typeof crypto !== 'undefined' && typeof crypto.randomUUID === 'function') {
    return crypto.randomUUID();
  }
  return `sid-${Date.now()}-${Math.random().toString(16).slice(2)}`;
}

export function LoginView({ onPersonalLogin }: { onPersonalLogin?: (auth: PersonalAuth) => void } = {}) {
  const { auth, setAuth } = useAuth();
  const [personalMode, setPersonalMode] = useState(false);
  const [pendingQrLogin, setPendingQrLogin] = useState<AdminQrSignRequestResult | null>(null);
  const [pendingBinding, setPendingBinding] = useState<NodeBindingRequired | null>(null);
  const [now, setNow] = useState(() => Math.floor(Date.now() / 1000));
  const remainingSeconds = pendingQrLogin ? Math.max(0, pendingQrLogin.expiresAt - now) : 0;
  const [selectedCandidateId, setSelectedCandidateId] = useState('');
  const [challengeLoading, setChallengeLoading] = useState(false);
  const [scanSubmitting, setScanSubmitting] = useState(false);
  const [bindingSubmitting, setBindingSubmitting] = useState(false);

  const finishLogin = useCallback((accessToken: string, admin: AdminIdentifyResult) => {
    const nextAuth: AdminAuth = {
      bindingRevision: admin.bindingRevision,
      personCid: admin.personCid,
      roleCode: admin.roleCode,
      setupRequired: admin.setupRequired,
      accessToken: accessToken,
      accountId: admin.accountId,
      institutionCidNumber: admin.institutionCidNumber,
      institutionCode: admin.institutionCode,
      adminLevel: admin.adminLevel ?? null,
      capabilities: admin.capabilities,
      workspace: admin.workspace,
      familyName: admin.familyName,
      givenName: admin.givenName,
      scopeProvinceName: admin.scopeProvinceName ?? null,
      scopeCityName: admin.scopeCityName ?? null,
      scopeTownName: admin.scopeTownName ?? null,
      shortName: admin.shortName ?? null,
    };
    setAuth(nextAuth);
    writeStoredAuth(nextAuth);
    setPendingQrLogin(null);
    setPendingBinding(null);
    setSelectedCandidateId('');
    notice.success('登录成功');
  }, [setAuth]);

  const finishPersonalLogin = useCallback((accessToken: string, personal: PersonalIdentity) => {
    if (!onPersonalLogin) return;
    onPersonalLogin({ ...personal, accessToken });
    setPendingQrLogin(null);
    notice.success('登录成功');
  }, [onPersonalLogin]);

  // 登录第 1 步只收账户码：管理员私钥保管在离线的 CitizenWallet，账户码由它自己就能 / Log in step 1 Only receive the account code: the administrator's private key is kept in the offline CitizenWallet, and the account code can be done by itself.
  // 出示，不需要联网热钱包参与。CID 与管理员姓名一律由链上反查，不信二维码自述。 / Show it, you don't need to participate in the online hot wallet. CID and the administrator's name are all checked on the chain. If you don't believe the QR code, it will be self-reported.
  const onScanIdentity = useCallback(async (raw: string) => {
    setChallengeLoading(true);
    try {
      const walletCode = parseQrEnvelope(raw);
      if (walletCode.kind !== 'account_id_code') {
        throw new Error(
          `必须扫描 QR_V1 账户码（钱包 → 账户详情右上角二维码），当前类型为 ${walletCode.kind}`,
        );
      }
      const sessionId = createSessionId();
      const origin = window.location.origin;
      const challenge = await createAdminQrSignRequest({
        identityQr: raw,
        origin,
        sessionId: sessionId,
        ...(personalMode ? { personal: true } : {}),
      });
      setNow(Math.floor(Date.now() / 1000));
      setPendingQrLogin(challenge);
      notice.success('已生成该账户登录二维码');
    } catch (err) {
      notice.error(err, '账户码读取失败');
      setPendingQrLogin(null);
    } finally {
      setChallengeLoading(false);
    }
  }, [personalMode]);

  const resetIdentityScan = () => {
    setPendingQrLogin(null);
  };

  const onCompleteSignedLogin = useCallback(async (raw: string) => {
    if (!pendingQrLogin) {
      notice.error('请先重新识别账户码');
      return;
    }
    setScanSubmitting(true);
    try {
      const payload = parseSignedLoginPayload(raw, pendingQrLogin.challengeId);
      const completion = await completeAdminQrLogin({
        challengeId: payload.challengeId,
        sessionId: pendingQrLogin.sessionId,
        accountId: payload.accountId,
        signature: payload.signature,
      });
      if (completion.status === 'BINDING_REQUIRED' && completion.binding) {
        setPendingBinding(completion.binding);
        setSelectedCandidateId(completion.binding.candidates[0]?.candidateId ?? '');
        notice.success('请选择本次任职机构和岗位');
        return;
      }
      if (completion.status === 'SUCCESS' && completion.accessToken && completion.personal) {
        finishPersonalLogin(completion.accessToken, completion.personal);
        return;
      }
      if (completion.status === 'SUCCESS' && completion.accessToken && completion.admin) {
        finishLogin(completion.accessToken, completion.admin);
        return;
      }
      const status = await queryAdminQrLoginResult(
        pendingQrLogin.challengeId,
        pendingQrLogin.sessionId,
      );
      if (status.status === 'SUCCESS' && status.accessToken && status.personal) {
        finishPersonalLogin(status.accessToken, status.personal);
      } else if (status.status === 'SUCCESS' && status.accessToken && status.admin) {
        finishLogin(status.accessToken, status.admin);
      }
    } catch (err) {
      const msg = err instanceof Error ? err.message : '';
      if (msg.toLowerCase().includes('admin not found')) {
        notice.error('没有当前有效的机构岗位任职');
      } else {
        notice.error(err, '登录签名响应处理失败');
      }
    } finally {
      setScanSubmitting(false);
    }
  }, [finishLogin, finishPersonalLogin, pendingQrLogin]);

  const onConfirmBinding = async () => {
    if (!pendingBinding || !selectedCandidateId) return;
    setBindingSubmitting(true);
    try {
      const result = await confirmNodeBinding({
        bindingChallengeId: pendingBinding.bindingChallengeId,
        candidateId: selectedCandidateId,
      });
      finishLogin(result.accessToken, result.admin);
    } catch (err) {
      notice.error(err, '选择任职失败');
    } finally {
      setBindingSubmitting(false);
    }
  };

  // 倒计时只读服务端截止时间；网络重试不会延长挑战的有效期。 / The countdown is read-only server deadline; network retry will not extend the validity of the challenge.
  useEffect(() => {
    if (!pendingQrLogin) return;
    const timer = window.setInterval(() => setNow(Math.floor(Date.now() / 1000)), 1000);
    return () => window.clearInterval(timer);
  }, [pendingQrLogin]);
  useEffect(() => {
    if (!pendingQrLogin || remainingSeconds > 0) return;
    setPendingQrLogin(null);
    notice.warning('二维码已过期，请重新识别账户码');
  }, [pendingQrLogin, remainingSeconds]);

  // QR 后台轮询 effect / QR background polling effect
  useEffect(() => {
    if (auth || !pendingQrLogin) return;
    let cancelled = false;
    let polling = false;
    const timer = window.setInterval(async () => {
      if (cancelled || polling) return;
      polling = true;
      try {
        const status = await queryAdminQrLoginResult(
          pendingQrLogin.challengeId,
          pendingQrLogin.sessionId,
        );
        if (cancelled) return;
        if (status.status === 'PENDING') return;
        if (status.status === 'EXPIRED') {
          window.clearInterval(timer);
          notice.warning('二维码已过期，请重新识别账户码');
          setPendingQrLogin(null);
          return;
        }
        if (status.status === 'SUCCESS' && status.accessToken && status.personal) {
          finishPersonalLogin(status.accessToken, status.personal);
        } else if (status.status === 'SUCCESS' && status.accessToken && status.admin) {
          finishLogin(status.accessToken, status.admin);
        }
      } catch (error) {
        if (cancelled) return;
        if (error instanceof ApiError && error.status >= 400 && error.status < 500 && error.status !== 429) {
          window.clearInterval(timer);
          setPendingQrLogin(null);
          notice.error(error, '登录状态查询失败，请重新识别账户码');
        }
        // 网络暂时失败或限流时沿用轮询；参数及鉴权拒绝不能无限重试。 / When the network temporarily fails or the flow is limited, the polling will be followed; parameters and authentication rejections cannot be retried indefinitely.
      } finally {
        polling = false;
      }
    }, 1200);
    return () => {
      cancelled = true;
      window.clearInterval(timer);
    };
  }, [auth, finishLogin, finishPersonalLogin, pendingQrLogin]);

  return (
    <div
      style={{
        width: 780,
        maxWidth: '95vw',
        background: 'rgba(255,255,255,0.92)',
        backdropFilter: 'blur(20px)',
        borderRadius: 20,
        boxShadow: '0 8px 40px rgba(0,0,0,0.12), 0 1px 3px rgba(0,0,0,0.06)',
        border: '1px solid rgba(255,255,255,0.6)',
        overflow: 'hidden',
      }}
    >
      {/* 登录卡片顶部 / Login to the top of the card */}
      <div
        style={{
          background: 'linear-gradient(135deg, #0d9488 0%, #0f766e 50%, #115e59 100%)',
          padding: '28px 32px',
          textAlign: 'center',
        }}
      >
        <div
          style={{
            display: 'inline-flex',
            alignItems: 'center',
            justifyContent: 'center',
            width: 52,
            height: 52,
            borderRadius: 14,
            background: 'rgba(255,255,255,0.18)',
            marginBottom: 12,
            border: '1px solid rgba(255,255,255,0.25)',
          }}
        >
          <QrcodeOutlined style={{ fontSize: 26, color: '#fff' }} />
        </div>
        <Typography.Title
          level={4}
          style={{ color: '#fff', margin: 0, fontWeight: 600, letterSpacing: 1 }}
        >
          统一扫码登录
        </Typography.Title>
        <Typography.Text style={{ color: 'rgba(255,255,255,0.7)', fontSize: 13 }}>
          请使用「公民钱包」中的账户码生成挑战码，再由同一钱包签名登录。
        </Typography.Text>
      </div>

      {/* 登录内容区域 / Log in to the content area */}
      <div style={{ padding: '32px 36px 36px' }}>
        {onPersonalLogin && (
          <Radio.Group
            aria-label="登录身份"
            value={personalMode ? 'personal' : 'institution'}
            onChange={event => setPersonalMode(event.target.value === 'personal')}
            disabled={challengeLoading || scanSubmitting || Boolean(pendingQrLogin) || Boolean(pendingBinding)}
            style={{ marginBottom: 16 }}
          >
            <Radio.Button value="personal">个人</Radio.Button>
            <Radio.Button value="institution">机构岗位</Radio.Button>
          </Radio.Group>
        )}
        <CitizenSignaturePanel
          qrTitle={pendingQrLogin ? '定向登录二维码' : '登录请求'}
          qrValue={pendingQrLogin?.loginQrPayload}
          qrHint={
            pendingQrLogin
              ? `${remainingSeconds}秒`
              : '生成的登录挑战码，仅该钱包账户可以签名。'
          }
          scannerTitle={pendingQrLogin ? '签名响应' : '登录用户'}
          scannerHint={
            pendingQrLogin
              ? '扫描公民钱包生成的签名响应二维码'
              : personalMode
                ? '扫描本人 CID 绑定的钱包账户码，核对链上个人身份后生成登录挑战码。'
                : '扫描登录用户身份CID号绑定的钱包账户码，核对用户的链上身份和有效任职后生成登录挑战码。'
          }
          primaryActionText={pendingQrLogin ? '重新扫描账户码' : undefined}
          primaryActionLoading={challengeLoading}
          onPrimaryAction={resetIdentityScan}
          scannerButtonText={pendingQrLogin ? '扫描签名响应' : '识别账户码'}
          scannerRequiresQr={pendingQrLogin !== null}
          scannerDisabled={challengeLoading || scanSubmitting || (pendingQrLogin !== null && remainingSeconds === 0)}
          scannerLoading={challengeLoading || scanSubmitting}
          onDetected={pendingQrLogin ? onCompleteSignedLogin : onScanIdentity}
          onScannerError={(msg) => notice.error(msg)}
        />
        <Modal
          title="选择本次机构和岗位"
          open={!!pendingBinding}
          onCancel={() => !bindingSubmitting && setPendingBinding(null)}
          footer={[
            <Button key="cancel" disabled={bindingSubmitting} onClick={() => setPendingBinding(null)}>
              取消
            </Button>,
            <Button
              key="confirm"
              type="primary"
              loading={bindingSubmitting}
              disabled={!selectedCandidateId}
              onClick={onConfirmBinding}
            >
              确认选择
            </Button>,
          ]}
        >
          <Radio.Group
            value={selectedCandidateId}
            onChange={(event) => setSelectedCandidateId(event.target.value)}
            style={{ width: '100%' }}
          >
            <Space direction="vertical" style={{ width: '100%' }}>
              {pendingBinding?.candidates.map((candidate) => {
                const title = candidate.shortName || candidate.fullName || candidate.institutionCode;
                const scope = [candidate.scopeProvinceName, candidate.scopeCityName, candidate.scopeTownName]
                  .filter(Boolean)
                  .join(' / ');
                return (
                  <Radio key={candidate.candidateId} value={candidate.candidateId}>
                    <div>
                      <Typography.Text strong>{title} · {candidate.roleName}</Typography.Text>
                      <br />
                      <Typography.Text type="secondary">
                        {candidate.institutionCode}
                        {candidate.institutionCidNumber ? <> · <IdentityCidText value={candidate.institutionCidNumber} /></> : ''}
                        {scope ? ` · ${scope}` : ''}
                      </Typography.Text>
                    </div>
                  </Radio>
                );
              })}
            </Space>
          </Radio.Group>
        </Modal>
      </div>
    </div>
  );
}
