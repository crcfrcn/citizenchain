// 执行浏览器WebAuthn注册和断言，将结果换取一次性授权。 / Execute browser WebAuthn registration and assertions, and exchange the results for one-time authorization.

import { adminRequest } from "../workspace/http";
import type { AdminAuth } from "./types";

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
/// 全仓统一小写:后端 `platform/security/http.rs` 用 `HeaderName::from_static` 注册, / All warehouse unified lowercase: back-end `platform/security/http.rs` register with `HeaderName::from_static`,
/// 该 API 只接受小写、否则 panic;`onchina/platform/authentication/passkey.rs` 同名常量亦为小写。 / This API only accepts lowercase, otherwise panic;`onchina/platform/authentication/passkey.rs` constants of the same name are also lowercase.
export const PASSKEY_ASSERTION_HEADER = "x-passkey-assertion";
