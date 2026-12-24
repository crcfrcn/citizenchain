import type { ComponentType } from 'react';
import type { AdminAuth } from './auth';

// 发送通用HTTP请求，附加认证并按原会话处理未授权响应。 / Send a general HTTP request, add authentication and handle unauthorized responses according to the original session.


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

/** 请求使用相对路径；开发及预览由Vite代理，正式页面与API由OnState宿主同源托管。 / Request to use the relative path; development and preview are represented by Vite, and the official page and API are hosted by the OnState host. */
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
  const authenticated = /^Bearer\s+\S+/i.test(new Headers(init?.headers).get('authorization') ?? '');
  const unauthorized = authenticated ? onUnauthorized : null;
  let resp: Response;
  try {
    const deadline = (init?.method ?? 'GET').toUpperCase() === 'GET' ? AbortSignal.timeout(15000) : undefined;
    const signal = deadline && init?.signal ? AbortSignal.any([deadline, init.signal]) : deadline ?? init?.signal;
    resp = await fetch(path, { ...init, signal });
  } catch (error) {
    const msg = error instanceof Error ? error.message : String(error);
    throw new Error(`无法连接服务器：${msg}`);
  }

  const text = await resp.text();
  let body: any = null;
  try {
    body = text ? JSON.parse(text) : null;
  } catch {
    // 参数拒绝可返回纯文本；是否清退会话由本次请求实际携带的凭证决定。
  }

  // 登录前的401是业务拒绝；只有携带会话凭证的请求才能报告会话过期。
  if (resp.status === 401 && authenticated) {
    if (unauthorized && onUnauthorized === unauthorized && !unauthorizedFired) {
      unauthorizedFired = true;
      unauthorized();
    }
    // 已认证请求必须抛错中断业务流程，不能返回空结果。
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

export type ModuleAsset = {
  id: string; version: string; interface_version: number; script: string; stylesheet: string;
  exports: string[]; institution_codes: string[]; workspace: string | null;
};
// HTTP 响应与模块产物的元数据命名各有约定，仅在装载入口做转换。 / The HTTP response has its own agreement with the metadata naming of the module artifacts, and it is only converted at the loading entrance.
type HealthModuleAsset = Omit<ModuleAsset, 'interface_version' | 'institution_codes'> & {
  interfaceVersion: number;
  institutionCodes: string[];
};
export type ModuleMetadata = Pick<ModuleAsset, 'id' | 'version' | 'interface_version'>;
export type LoadedModule = Record<string, unknown> & { __onstate?: ModuleMetadata };
// 全局声明随实际公开接口进入浏览器与测试工程，不依赖编辑器隐式发现d.ts。 / The global declaration enters the browser and test project with the actual public interface, and does not rely on the editor to implicitly discover d.ts.
declare global {
  var OnStatePlatform: Readonly<Record<string, unknown>>;
  var OnStateModules: Record<string, LoadedModule>;
}
let assets: ModuleAsset[] = [];
let initialization: Promise<void> | null = null;
let initializationError: Error | null = null;
const failures = new Map<string, Error>();
const DIAGNOSTICS_PATH = '/api/client-diagnostics/module-load';
const DIAGNOSTICS_KEY = 'onstate-module-diagnostics';
const MAX_PENDING_DIAGNOSTICS = 12;
const MODULE_ID = /^[a-z][a-z0-9_]{0,63}$/;

type FailureReason = 'health_network' | 'health_timeout' | 'health_http' | 'manifest_invalid'
  | 'module_missing' | 'declaration_invalid' | 'duplicate_declaration' | 'asset_address'
  | 'stylesheet_error' | 'script_error' | 'stylesheet_timeout' | 'script_timeout' | 'assets_timeout'
  | 'metadata_missing' | 'metadata_mismatch' | 'exports_missing';

class ModuleLoadError extends Error {
  constructor(readonly reason: FailureReason, message: string) {
    super(message);
  }
}

type ModuleDiagnostic = {
  reason: FailureReason; moduleId?: string; attempt: number; elapsedMs: number;
  observedAt: number; status?: number; traceId?: string;
};

let pendingDiagnostics: ModuleDiagnostic[] | undefined;
let diagnosticDelivery: Promise<void> | undefined;
const reportedMissing = new Set<string>();

function diagnosticQueue(): ModuleDiagnostic[] {
  if (pendingDiagnostics) return pendingDiagnostics;
  try {
    const stored = sessionStorage.getItem(DIAGNOSTICS_KEY);
    const queue: unknown = stored && stored.length <= 8192 ? JSON.parse(stored) : null;
    pendingDiagnostics = Array.isArray(queue) ? queue.slice(-MAX_PENDING_DIAGNOSTICS) : [];
  } catch {
    pendingDiagnostics = [];
  }
  return pendingDiagnostics;
}

function saveDiagnosticQueue(queue: ModuleDiagnostic[]) {
  try {
    if (queue.length) sessionStorage.setItem(DIAGNOSTICS_KEY, JSON.stringify(queue));
    else sessionStorage.removeItem(DIAGNOSTICS_KEY);
  } catch { /* Memory remains available if browser storage is disabled. */ }
}

function flushDiagnostics() {
  const queue = diagnosticQueue();
  if (diagnosticDelivery || queue.length === 0) return;
  diagnosticDelivery = (async () => {
    while (queue.length) {
      const event = queue[0];
      const controller = new AbortController();
      const timer = setTimeout(() => controller.abort(), 4000);
      try {
        const response = await fetch(DIAGNOSTICS_PATH, {
          method: 'POST', credentials: 'omit', keepalive: true, signal: controller.signal,
          headers: { 'content-type': 'application/json' }, body: JSON.stringify(event),
        });
        // Invalid old entries cannot block the queue. Retain valid reports while the server is unavailable.
        if (!response.ok && response.status !== 400 && response.status !== 422) return;
        const index = queue.indexOf(event);
        if (index !== -1) queue.splice(index, 1);
        saveDiagnosticQueue(queue);
      } catch {
        return;
      } finally {
        clearTimeout(timer);
      }
    }
  })().finally(() => { diagnosticDelivery = undefined; });
}

function reportFailure(reason: FailureReason, startedAt: number, attempt: number, moduleId?: string, api?: ApiError) {
  const now = Date.now();
  const queue = diagnosticQueue();
  queue.push({
    reason, attempt, elapsedMs: Math.max(0, Math.min(60000, now - startedAt)), observedAt: now,
    moduleId: moduleId && MODULE_ID.test(moduleId) ? moduleId : undefined,
    status: api?.status,
    traceId: api?.traceId && /^[0-9a-f-]{36}$/i.test(api.traceId) ? api.traceId : undefined,
  });
  if (queue.length > MAX_PENDING_DIAGNOSTICS) queue.shift();
  saveDiagnosticQueue(queue);
  flushDiagnostics();
}

function sameOriginAsset(value: string, id: string): string {
  try {
    const url = new URL(value, window.location.href);
    if (url.origin === window.location.origin && url.pathname.startsWith('/modules/' + id + '/')
        && !url.username && !url.password) return url.href;
  } catch { /* A malformed URL is reported using the same stage. */ }
  throw new ModuleLoadError('asset_address', '模块资源地址无效');
}
// 装载只等待有限时间；失败保留隔离结果，恢复仍需原有页面刷新。 / Loading only waits for a limited time; if it fails, the quarantine result will be retained, and the original page still needs to be refreshed for recovery.
const MODULE_LOAD_TIMEOUT_MS = 15000;
async function loadModule(asset: ModuleAsset): Promise<void> {
  if (!MODULE_ID.test(asset.id) || !/^\d+\.\d+\.\d+$/.test(asset.version)
      || asset.interface_version !== 2 || !Array.isArray(asset.exports) || !Array.isArray(asset.institution_codes)) {
    throw new ModuleLoadError('declaration_invalid', '模块声明无效或接口版本不匹配');
  }
  // 两个地址都校验完成才创建节点，失败不能留下半套资源。 / Both addresses will be verified before creating a node, and half a set of resources cannot be left if it fails.
  const stylesheetUrl = sameOriginAsset(asset.stylesheet, asset.id);
  const scriptUrl = sameOriginAsset(asset.script, asset.id);
  const stylesheet = document.createElement('link');
  stylesheet.rel = 'stylesheet'; stylesheet.href = stylesheetUrl;
  const script = document.createElement('script');
  script.src = scriptUrl; script.async = true;
  let settled = false;
  let timer: ReturnType<typeof setTimeout> | undefined;
  const cleanup = () => {
    clearTimeout(timer);
    stylesheet.onload = stylesheet.onerror = script.onload = script.onerror = null;
  };
  try {
    await new Promise<void>((resolve, reject) => {
      let styleReady = false;
      let scriptReady = false;
      const fail = (reason: FailureReason, message: string) => {
        if (settled) return;
        settled = true; cleanup(); reject(new ModuleLoadError(reason, message));
      };
      const ready = () => {
        if (settled || !styleReady || !scriptReady) return;
        settled = true; cleanup(); resolve();
      };
      stylesheet.onload = () => { styleReady = true; ready(); };
      stylesheet.onerror = () => fail('stylesheet_error', '模块样式装载失败');
      script.onload = () => {
        if (settled) return;
        const module = globalThis.OnStateModules[asset.id]; const metadata = module?.__onstate;
        if (!metadata || !module) {
          fail('metadata_missing', '模块脚本未注册导出');
          return;
        }
        if (metadata.id !== asset.id || metadata.version !== asset.version
            || metadata.interface_version !== asset.interface_version) {
          fail('metadata_mismatch', '模块后端与前端声明不匹配');
          return;
        }
        if (asset.exports.some(name => !Object.prototype.hasOwnProperty.call(module, name))) {
          fail('exports_missing', '模块缺少声明的导出');
          return;
        }
        scriptReady = true; ready();
      };
      script.onerror = () => fail('script_error', '模块脚本装载失败');
      timer = setTimeout(() => {
        if (styleReady) fail('script_timeout', '模块脚本装载超时');
        else if (scriptReady) fail('stylesheet_timeout', '模块样式装载超时');
        else fail('assets_timeout', '模块资源装载超时');
      }, MODULE_LOAD_TIMEOUT_MS);
      document.head.append(stylesheet, script);
    });
  } catch (error) {
    settled = true; cleanup(); stylesheet.remove(); script.remove();
    delete globalThis.OnStateModules[asset.id];
    // 已开始下载的脚本可能在移除节点后才执行；本次页面禁止迟到写回，刷新后自然重建。 / The script that has been downloaded may not be executed until the node is removed; this page is prohibited from writing back late, and it will be rebuilt naturally after refreshing.
    Object.defineProperty(globalThis.OnStateModules, asset.id, { configurable: true, get: () => undefined, set: () => {} });
    throw error;
  }
}
async function loadManifest(endpoint: string): Promise<{ modules: (HealthModuleAsset | ModuleAsset)[] }> {
  for (const attempt of [1, 2]) {
    const startedAt = Date.now();
    const controller = new AbortController();
    const timer = setTimeout(() => controller.abort(), MODULE_LOAD_TIMEOUT_MS);
    try {
      const manifest = await request<{ modules: (HealthModuleAsset | ModuleAsset)[] }>(endpoint, {
        signal: controller.signal, cache: 'no-store',
      });
      if (!manifest || !Array.isArray(manifest.modules)
          || manifest.modules.some(asset => !asset || typeof asset !== 'object' || Array.isArray(asset))) {
        throw new ModuleLoadError('manifest_invalid', '平台未返回有效的模块清单');
      }
      return manifest;
    } catch (error) {
      const api = error instanceof ApiError ? error : undefined;
      const reason = error instanceof ModuleLoadError ? error.reason
        : controller.signal.aborted ? 'health_timeout'
        : api?.status === 200 ? 'manifest_invalid'
        : api ? 'health_http' : 'health_network';
      reportFailure(reason, startedAt, attempt, undefined, api);
      const retry = reason === 'health_timeout' || reason === 'health_network'
        || reason === 'health_http' && !!api && (api.status === 408 || api.status >= 500);
      if (!retry || attempt === 2) {
        const message = reason === 'health_timeout' ? '平台模块清单请求超时'
          : reason === 'health_network' ? '无法连接平台获取模块清单'
          : reason === 'health_http' ? `平台模块清单请求失败（HTTP ${api?.status}）`
          : '平台未返回有效的模块清单';
        throw new ModuleLoadError(reason, message);
      }
    } finally {
      clearTimeout(timer);
    }
  }
  throw new Error('模块清单装载失败');
}

export function initializeModules(endpoint = "/api/health"): Promise<void> {
  if (initialization) return initialization;
  initialization = (async () => {
    const health = await loadManifest(endpoint);
    flushDiagnostics();
    assets = health.modules.map(asset => {
      if ('interfaceVersion' in asset) {
        const { interfaceVersion, institutionCodes, ...fields } = asset;
        return { ...fields, interface_version: interfaceVersion, institution_codes: institutionCodes };
      }
      return asset;
    });
    const ids = new Set<string>();
    await Promise.all(assets.map(async asset => {
      const startedAt = Date.now();
      try {
        if (ids.has(asset.id)) throw new ModuleLoadError('duplicate_declaration', '重复模块声明');
        ids.add(asset.id); await loadModule(asset);
      } catch (error) {
        const failure = error instanceof ModuleLoadError ? error
          : new ModuleLoadError('declaration_invalid', '模块声明无效');
        failures.set(asset.id, failure);
        reportFailure(failure.reason, startedAt, 1, asset.id);
      }
    }));
  })().catch(error => {
    initializationError = error instanceof Error ? error : new Error('模块装载失败'); throw initializationError;
  });
  return initialization;
}
type CitizenPayProps = {
  accessToken: string;
  institutionAuth?: AdminAuth;
  personalView?: 'account' | 'receipts';
};

/** 两个工作台共用同源模块装载器，重试只清理本次公民付的失败结果。 */
export async function loadApplicationCitizenPayPanel(retry = false): Promise<ComponentType<CitizenPayProps>> {
  if (retry && (initializationError || failures.has('citizenpay') || !globalThis.OnStateModules.citizenpay)) {
    initialization = null;
    initializationError = null;
    failures.delete('citizenpay');
    delete globalThis.OnStateModules.citizenpay;
  }
  await initializeModules('/api/onapp/citizenpay-manifest');
  return moduleView<CitizenPayProps>('citizenpay', 'CitizenPayPanel');
}

export function moduleLoadFailure(id: string): string {
  return (initializationError ?? failures.get(id))?.message ?? '模块清单未包含所选模块';
}

export function reportMissingModule(id: string) {
  if (!initializationError && !failures.has(id) && !assets.some(asset => asset.id === id)
      && !reportedMissing.has(id)) {
    reportedMissing.add(id);
    reportFailure('module_missing', Date.now(), 1, id);
  }
}

export function moduleView<Props extends object>(id: string, name: string): ComponentType<Props> {
  const failure = failures.get(id) ?? initializationError; if (failure) throw failure;
  const value = globalThis.OnStateModules[id]?.[name];
  if (typeof value !== 'function') throw new Error('所需模块未装载');
  return value as ComponentType<Props>;
}

// 只向产品工作台公开已通过清单及资源校验的模块。
export function availableModules(): ModuleAsset[] {
  return initializationError ? [] : assets.filter(asset => !failures.has(asset.id));
}
