// 调用管理员敏感动作准备、冷签确认和安全授权接口。 / Call the administrator's sensitive action preparation, cold signature confirmation and security authorization interface.

import type { AdminAuth } from './types';
import { assertPasskey, PASSKEY_ASSERTION_HEADER } from './passkeyClient';
import { adminRequest } from "../workspace/http";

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
  const passkeyAssertion = await assertPasskey(auth);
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
  const passkeyAssertion = await assertPasskey(auth);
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
