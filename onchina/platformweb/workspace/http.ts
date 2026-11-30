// 发送通用HTTP请求，附加认证并按原会话处理未授权响应。 / Send a general HTTP request, add authentication and handle unauthorized responses according to the original session.

import type { AdminAuth } from "../authentication/types";

let onUnauthorized: (() => void) | null = null;
let unauthorizedFired = false;

type ErrorBody = {
  code?: number;
  errorCode?: string;
  message?: string;
  traceId?: string;
};

export class ApiError extends Error {
  readonly status: number;
  readonly code?: number;
  readonly errorCode?: string;
  readonly traceId?: string;

  constructor(status: number, body: ErrorBody | null, fallback: string) {
    super(body?.message ?? fallback);
    this.name = 'ApiError';
    this.status = status;
    this.code = body?.code;
    this.errorCode = body?.errorCode;
    this.traceId = body?.traceId;
  }
}

export class AuthExpiredError extends ApiError {
  constructor(status: number, body: ErrorBody | null) {
    super(status, body, '登录已过期，请重新登录');
    this.name = 'AuthExpiredError';
  }
}

/** AuthProvider 启动时注册回调;卸载时传 null 清除。 / Register callback when AuthProvider starts; pass null clearing when uninstalling. */
export function setOnUnauthorized(cb: (() => void) | null) {
  onUnauthorized = cb;
  unauthorizedFired = false;
}

/** 请求使用相对路径；开发及预览由Vite代理，正式页面与API由OnChina宿主同源托管。 / Request to use the relative path; development and preview are represented by Vite, and the official page and API are hosted by the OnChina host. */
export async function adminRequest<T>(
  path: string,
  auth: AdminAuth,
  init?: RequestInit,
): Promise<T> {
  return request<T>(path, {
    ...init,
    headers: {
      ...adminHeaders(auth),
      ...(init?.headers || {}),
    },
  });
}

export async function request<T>(path: string, init?: RequestInit): Promise<T> {
  // 只允许请求发起时所属的会话处理401，旧请求不能清退后来登录的会话。 / Only the session to which the request was initiated is allowed to process 401, and the old request cannot clear the session logged in later.
  const unauthorized = onUnauthorized;
  let resp: Response;
  try {
    resp = await fetch(path, init);
  } catch (error) {
    const msg = error instanceof Error ? error.message : String(error);
    throw new Error(`无法连接服务器：${msg}`);
  }

  const text = await resp.text();
  let body: any = null;
  try {
    body = text ? JSON.parse(text) : null;
  } catch {
    // Axum 参数拒绝可返回纯文本；先保留 HTTP 状态，401 仍必须清退会话。 / Axum parameter rejection can return plain text; keep the HTTP status first, and 401 must still clear the session.
  }

  if (resp.status === 401) {
    if (unauthorized && onUnauthorized === unauthorized && !unauthorizedFired) {
      unauthorizedFired = true;
      unauthorized();
    }
    // 401 只代表管理员登录态失效;必须抛错中断业务流程,不能返回 undefined。 / 401 only means that the administrator's login state is invalid; the business process must be interrupted by mistake, and undefined cannot be returned.
    throw new AuthExpiredError(resp.status, body);
  }

  if (!resp.ok || !body || body.code !== 0) {
    const fallback = resp.status === 400
      ? '请求参数错误，请重试或联系管理员'
      : resp.ok ? '服务响应格式错误，请联系管理员' : `服务请求失败(${resp.status})，请稍后重试`;
    throw new ApiError(resp.status, body, fallback);
  }
  return body.data as T;
}

export function adminHeaders(auth: AdminAuth): HeadersInit {
  return {
    authorization: `Bearer ${auth.accessToken}`,
  };
}

/** 鉴权二进制读取沿用登录失效处理，令牌只进入请求头。 / Authentication binary reading follows the login invalidation processing, and the token only enters the request header. */
export async function adminBlobRequest(
  path: string,
  auth: AdminAuth,
  signal?: AbortSignal,
): Promise<Blob> {
  const unauthorized = onUnauthorized;
  const resp = await fetch(path, { headers: adminHeaders(auth), cache: 'no-store', signal });
  if (resp.ok) return resp.blob();
  const body: ErrorBody | null = await resp.json().catch(() => null);
  if (resp.status === 401) {
    if (unauthorized && onUnauthorized === unauthorized && !unauthorizedFired) {
      unauthorizedFired = true;
      unauthorized();
    }
    throw new AuthExpiredError(resp.status, body);
  }
  throw new ApiError(resp.status, body, `request failed (${resp.status})`);
}

// 公开(免登录)端点的取数变体。`request` 本身不带任何鉴权头(adminRequest 才注入 Bearer), / The number variant of the public (login-free) endpoint. `request` itself does not have any authentication header (adminRequest is injected into Bearer),
// 故公开读取直接复用同一相对路径 + {code,message,data} 解包逻辑;仅用语义化别名区分调用意图。 / Therefore, public reading directly reuses the same relative path + {code,message,data} unpacking logic; only semantic aliases are used to distinguish the call intention.
// 大屏只读看板(/api/public/legislation/display/board)经此拉取。 / The large screen read-only board (/api/public/legislation/display/board) is pulled through this.
