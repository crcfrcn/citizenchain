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

export class RequestTimeoutError extends Error {
  constructor() {
    super('请求超时，请重试');
    this.name = 'RequestTimeoutError';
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

export async function request<T>(path: string, init?: RequestInit & { reportTimeout?: boolean }): Promise<T> {
  // 只允许请求发起时所属的会话处理401，旧请求不能清退后来登录的会话。 / Only the session to which the request was initiated is allowed to process 401, and the old request cannot clear the session logged in later.
  const authenticated = /^Bearer\s+\S+/i.test(new Headers(init?.headers).get('authorization') ?? '');
  const unauthorized = authenticated ? onUnauthorized : null;
  const { reportTimeout, ...options } = init ?? {};
  const deadline = (options.method ?? 'GET').toUpperCase() === 'GET' ? AbortSignal.timeout(15000) : undefined;
  const signal = deadline && options.signal ? AbortSignal.any([deadline, options.signal]) : deadline ?? options.signal;
  let resp: Response;
  let text: string;
  try {
    resp = await fetch(path, { ...options, signal });
  } catch (error) {
    if (reportTimeout && signal?.aborted) {
      if (signal.reason?.name === 'TimeoutError') throw new RequestTimeoutError();
      throw signal.reason;
    }
    const msg = error instanceof Error ? error.message : String(error);
    throw new Error(`无法连接服务器：${msg}`);
  }
  try {
    text = await resp.text();
  } catch (error) {
    if (reportTimeout && signal?.aborted) {
      if (signal.reason?.name === 'TimeoutError') throw new RequestTimeoutError();
      throw signal.reason;
    }
    throw error;
  }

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
// 大屏只读看板(/api/onstate/legislation/display/board)经此拉取。 / The large screen read-only board (/api/onstate/legislation/display/board) is pulled through this.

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
const catalogs = new Map<string, ModuleAsset[]>();
const manifests = new Map<string, { pending: boolean; result: Promise<ModuleAsset[]> }>();
const manifestFailures = new Map<string, Error>();
const installed = new Map<string, { revision: string; remove(): void }>();
const loading = new Map<string, Promise<void>>();
const failures = new Map<string, Error>();
const MODULE_ID = /^[a-z][a-z0-9_]{0,63}$/;

type FailureReason = 'health_network' | 'health_timeout' | 'health_http' | 'manifest_invalid'
  | 'declaration_invalid' | 'duplicate_declaration' | 'asset_address'
  | 'stylesheet_error' | 'script_error' | 'stylesheet_timeout' | 'script_timeout' | 'assets_timeout'
  | 'metadata_missing' | 'metadata_mismatch' | 'exports_missing';

class ModuleLoadError extends Error {
  constructor(readonly reason: FailureReason, message: string) {
    super(message);
  }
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
async function loadModule(asset: ModuleAsset): Promise<() => void> {
  if (!MODULE_ID.test(asset.id) || !/^\d+\.\d+\.\d+$/.test(asset.version)
      || asset.interface_version !== 3 || !Array.isArray(asset.exports) || !Array.isArray(asset.institution_codes)) {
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
    const exports = globalThis.OnStateModules[asset.id];
    Object.defineProperty(globalThis.OnStateModules, asset.id, { configurable: true, get: () => exports, set: () => {} });
    return () => { stylesheet.remove(); script.remove(); };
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

function manifest(endpoint: string, refresh = false): Promise<ModuleAsset[]> {
  const previous = manifests.get(endpoint);
  if (previous && (!refresh || previous.pending)) return previous.result;
  const entry: { pending: boolean; result: Promise<ModuleAsset[]> } = { pending: true, result: loadManifest(endpoint).then(health => {
    const assets = health.modules.map(asset => {
      if (!('interfaceVersion' in asset)) return asset;
      const { interfaceVersion, institutionCodes, ...fields } = asset;
      return { ...fields, interface_version: interfaceVersion, institution_codes: institutionCodes };
    });
    if (!catalogs.has(endpoint)) catalogs.set(endpoint, assets);
    manifestFailures.delete(endpoint);
    return assets;
  }).catch(error => {
    const failure = error instanceof Error ? error : new Error('模块清单装载失败');
    manifestFailures.set(endpoint, failure);
    throw failure;
  }).finally(() => { entry.pending = false; }) };
  manifests.set(endpoint, entry);
  return entry.result;
}

const assetRevision = (asset: ModuleAsset) => JSON.stringify([asset.version, asset.script, asset.stylesheet]);

function recordAsset(endpoint: string, id: string, asset: ModuleAsset | undefined) {
  const current = [...(catalogs.get(endpoint) ?? [])];
  const index = current.findIndex(item => item.id === id);
  if (index < 0) {
    if (asset) current.push(asset);
  } else if (asset) current[index] = asset;
  else current.splice(index, 1);
  catalogs.set(endpoint, current);
}

function requireModule(endpoint: string, id: string, retry = false): Promise<void> {
  const pending = loading.get(id);
  if (pending) return pending;
  const task = (async () => {
    const failure = failures.get(id);
    if (!retry && failure) throw failure;
    const select = (assets: ModuleAsset[]) => {
      const entries = assets.filter(asset => asset.id === id);
      if (entries.length > 1) throw new ModuleLoadError('duplicate_declaration', '重复模块声明');
      return entries[0];
    };
    const load = async (asset: ModuleAsset | undefined) => {
      if (!asset) throw new Error('模块清单未包含所选模块');
      const revision = assetRevision(asset);
      const current = installed.get(id);
      if (current?.revision === revision && globalThis.OnStateModules[id]) return;
      current?.remove();
      installed.delete(id);
      delete globalThis.OnStateModules[id];
      installed.set(id, { revision, remove: await loadModule(asset) });
    };
    const asset = select(await manifest(endpoint, retry));
    if (retry) recordAsset(endpoint, id, asset);
    try {
      await load(asset);
    } catch (error) {
      // 安装切换可能发生在清单与资源请求之间，只重取当前模块的新摘要一次。
      if (!asset || !(error instanceof ModuleLoadError)
          || !['stylesheet_error', 'script_error', 'metadata_mismatch'].includes(error.reason)
          || !/\bv=[a-f0-9]{64}\b/.test(asset.script)) throw error;
      const updated = select(await manifest(endpoint, true));
      recordAsset(endpoint, id, updated);
      if (!updated || assetRevision(updated) === assetRevision(asset)) throw error;
      await load(updated);
    }
    failures.delete(id);
  })().catch(error => {
    const failure = error instanceof Error ? error : new Error('模块装载失败');
    failures.set(id, failure);
    throw failure;
  }).finally(() => { loading.delete(id); });
  loading.set(id, task);
  return task;
}

/** 传入空数组只读取清单，业务入口可以单独等待需要的模块。 */
export async function initializeModules(endpoint: string, selected?: readonly string[], retry = false): Promise<void> {
  if (selected?.length) {
    await Promise.all(selected.map(id => requireModule(endpoint, id, retry).catch(() => undefined)));
    return;
  }
  const assets = await manifest(endpoint, retry);
  if (retry && selected?.length === 0) catalogs.set(endpoint, assets);
  await Promise.all((selected ?? assets.map(asset => asset.id)).map(id => requireModule(endpoint, id).catch(() => undefined)));
}
/** 产品提供清单地址和模块声明，节点负责合并并发重试及校验资源。 */
export async function loadModuleView<Props extends object>(
  endpoint: string, id: string, name: string, retry = false,
): Promise<ComponentType<Props>> {
  await requireModule(endpoint, id, retry);
  return moduleView<Props>(id, name);
}

export function moduleLoadFailure(id: string): string {
  return (failures.get(id) ?? manifestFailures.values().next().value)?.message ?? '模块清单未包含所选模块';
}


export function moduleView<Props extends object>(id: string, name: string): ComponentType<Props> {
  const failure = failures.get(id); if (failure) throw failure;
  const value = globalThis.OnStateModules[id]?.[name];
  if (typeof value !== 'function') throw new Error('所需模块未装载');
  return value as ComponentType<Props>;
}

// 只向产品工作台公开已通过清单及资源校验的模块。
export function availableModules(): ModuleAsset[] {
  return declaredModules().filter(asset => installed.get(asset.id)?.revision === assetRevision(asset));
}

/** 清单发现与脚本执行独立，单个模块失败后仍可在自己的入口重试。 */
export function declaredModules(): ModuleAsset[] {
  return [...new Map([...catalogs.values()].flat().map(asset => [asset.id, asset])).values()];
}
