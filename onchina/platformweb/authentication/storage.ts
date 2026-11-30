// 在sessionStorage保存和校验管理员公开登录态。 / Save and check the administrator's public login status in sessionStorage.

import type { AdminAuth } from './types';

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
