// 按后端清单同源装载业务模块及样式，并选择准确机构工作台。 / Load business modules and styles from the same source according to the back-end list, and select the accurate institutional workbench.

export type CapabilitySet = {
  canViewCitizens: boolean;
  canViewInstitutions: boolean;
  canViewPrivate: boolean;
  canViewEducation: boolean;
  canManageInstitutions: boolean;
  canRegisterInstitutions: boolean;
  canBusinessWrite: boolean;
  canViewCityRegistry: boolean;
  canViewFederalRegistry: boolean;
  /** 立法:查看立法/提案/大屏(立法机构通用只读位)。 / Legislation: View legislation/proposal/big screen (general read-only space of legislative bodies). */
  canViewLegislation: boolean;
  /** 立法:发起法律案(发起院/教委会/自治会;参议会无此位)。 / Legislation: Initiate legal cases (initiating the Academy/Eaching Committee/Autonomy Council; the Senate Assembly is not here). */
  canProposeLegislation: boolean;
  /** 立法：当前代表机构表决；仅提案机构无此能力。 / Legislation: The current representative body votes; only the proposing body has no such ability. */
  canCastRepresentativeVote: boolean;
  /** 立法:行政签署/三人会签/护宪终审(另线程接入,本轮恒 false)。 / Legislation: executive signature/three-person signature/constitutional protection final judgment (other thread access, this round is always false). */
  canSignLegislation: boolean;
  /** 立法:发起任免案(政府;Phase 4 接入,本轮恒 false)。 / Legislation: Initiate the appointment and dismissal case (government; Phase 4 access, this round is always false). */
  canProposePersonnel: boolean;
  /** 立法:发起预算案(政府;Phase 4 接入,本轮恒 false)。 / Legislation: Initiate the budget (government; Phase 4 access, this round is always false). */
  canProposeBudget: boolean;
};

/** 空能力:未登录、能力未下发或未知机构码时的兜底(不显示任何受限 tab)。 / Empty capabilities are the fallback when logged out, capabilities are missing, or the institution code is unknown; display no restricted tabs. */
export const EMPTY_CAPABILITIES: CapabilitySet = {
  canViewCitizens: false,
  canViewInstitutions: false,
  canViewPrivate: false,
  canViewEducation: false,
  canManageInstitutions: false,
  canRegisterInstitutions: false,
  canBusinessWrite: false,
  canViewCityRegistry: false,
  canViewFederalRegistry: false,
  canViewLegislation: false,
  canProposeLegislation: false,
  canCastRepresentativeVote: false,
  canSignLegislation: false,
  canProposePersonnel: false,
  canProposeBudget: false,
};


// 模块只更换装载方式；React、登录Context和请求状态由同一宿主实例提供。 / The module only changes the loading method; React, login Context and request status are provided by the same host instance.
import type { ComponentType } from 'react';
import type { AdminAuth } from '../authentication/types';
import { request } from "./http";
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
export type LoadedModule = Record<string, unknown> & { __onchina?: ModuleMetadata };
// 全局声明随实际公开接口进入浏览器与测试工程，不依赖编辑器隐式发现d.ts。 / The global declaration enters the browser and test project with the actual public interface, and does not rely on the editor to implicitly discover d.ts.
declare global {
  var OnChinaPlatform: Readonly<Record<string, unknown>>;
  var OnChinaModules: Record<string, LoadedModule>;
}
let assets: ModuleAsset[] = [];
let initialization: Promise<void> | null = null;
let initializationError: Error | null = null;
const failures = new Map<string, Error>();
function sameOriginAsset(value: string, id: string): string {
  const url = new URL(value, window.location.href);
  if (url.origin !== window.location.origin || !url.pathname.startsWith('/modules/' + id + '/') || url.username || url.password) {
    throw new Error('模块资源地址无效');
  }
  return url.href;
}
// 装载只等待有限时间；失败保留隔离结果，恢复仍需原有页面刷新。 / Loading only waits for a limited time; if it fails, the quarantine result will be retained, and the original page still needs to be refreshed for recovery.
const MODULE_LOAD_TIMEOUT_MS = 15000;
async function loadModule(asset: ModuleAsset): Promise<void> {
  if (!/^[a-z][a-z0-9_]{0,63}$/.test(asset.id) || !/^\d+\.\d+\.\d+$/.test(asset.version)
      || asset.interface_version !== 2 || !Array.isArray(asset.exports) || !Array.isArray(asset.institution_codes)) {
    throw new Error('模块声明无效或接口版本不匹配');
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
      const fail = (message: string) => {
        if (settled) return;
        settled = true; cleanup(); reject(new Error(message));
      };
      const ready = () => {
        if (settled || !styleReady || !scriptReady) return;
        settled = true; cleanup(); resolve();
      };
      stylesheet.onload = () => { styleReady = true; ready(); };
      stylesheet.onerror = () => fail('模块样式装载失败');
      script.onload = () => {
        if (settled) return;
        const module = globalThis.OnChinaModules[asset.id]; const metadata = module?.__onchina;
        if (!metadata || metadata.id !== asset.id || metadata.version !== asset.version
            || metadata.interface_version !== asset.interface_version
            || asset.exports.some(name => !Object.prototype.hasOwnProperty.call(module, name))) {
          fail('模块后端与前端声明不匹配'); return;
        }
        scriptReady = true; ready();
      };
      script.onerror = () => fail('模块脚本装载失败');
      timer = setTimeout(() => fail('模块资源装载超时'), MODULE_LOAD_TIMEOUT_MS);
      document.head.append(stylesheet, script);
    });
  } catch (error) {
    settled = true; cleanup(); stylesheet.remove(); script.remove();
    delete globalThis.OnChinaModules[asset.id];
    // 已开始下载的脚本可能在移除节点后才执行；本次页面禁止迟到写回，刷新后自然重建。 / The script that has been downloaded may not be executed until the node is removed; this page is prohibited from writing back late, and it will be rebuilt naturally after refreshing.
    Object.defineProperty(globalThis.OnChinaModules, asset.id, { configurable: true, get: () => undefined, set: () => {} });
    throw error;
  }
}
/** 在原启动阶段装载一次；运行期间不热替换模块。 / Load once in the original boot stage; do not hot replace the module during operation. */
export function initializeModules(): Promise<void> {
  if (initialization) return initialization;
  initialization = (async () => {
    const controller = new AbortController();
    const timer = setTimeout(() => controller.abort(), MODULE_LOAD_TIMEOUT_MS);
    const health = await request<{ modules: (HealthModuleAsset | ModuleAsset)[] }>('/api/health', { signal: controller.signal, cache: 'no-store' })
      .finally(() => clearTimeout(timer));
    if (!Array.isArray(health.modules)) throw new Error('平台未返回模块声明');
    assets = health.modules.map(asset => {
      if ('interfaceVersion' in asset) {
        const { interfaceVersion, institutionCodes, ...fields } = asset;
        return { ...fields, interface_version: interfaceVersion, institution_codes: institutionCodes };
      }
      return asset;
    });
    const ids = new Set<string>();
    await Promise.all(assets.map(async asset => {
      try {
        if (ids.has(asset.id)) throw new Error('重复模块声明');
        ids.add(asset.id); await loadModule(asset);
      } catch (error) { failures.set(asset.id, error instanceof Error ? error : new Error('模块装载失败')); }
    }));
  })().catch(error => {
    initializationError = error instanceof Error ? error : new Error('模块装载失败'); throw initializationError;
  });
  return initialization;
}
export function moduleView<Props extends object>(id: string, name: string): ComponentType<Props> {
  const failure = failures.get(id) ?? initializationError; if (failure) throw failure;
  const value = globalThis.OnChinaModules[id]?.[name];
  if (typeof value !== 'function') throw new Error('所需模块未装载');
  return value as ComponentType<Props>;
}
/** 实例入口排在前面；类型声明只提供页面入口，不能代替服务端业务授权。 / The instance entrance is in the front; the type declaration only provides the page entrance and cannot replace the server-side business authorization. */
export function moduleEntries(auth: AdminAuth): ModuleAsset[] {
  if (initializationError) return [];
  const instanceIds = auth.workspace?.workspace_modules ?? [];
  const available = assets.filter(asset => !failures.has(asset.id));
  // 后端清单中实例入口在前、类型入口在后，不能被资源装载顺序覆盖。 / In the back-end list, the instance entrance is in front and the type entrance is in the back, and cannot be overwritten by the order of resource loading.
  const instance = available.filter(asset => instanceIds.includes(asset.id))
    .sort((left, right) => instanceIds.indexOf(left.id) - instanceIds.indexOf(right.id));
  const declared = available.filter(asset => !instanceIds.includes(asset.id)
    && asset.institution_codes.includes(auth.institutionCode));
  return [...instance, ...declared];
}

/** 默认工作台保持一个首屏；其它模块可以按准确标识单独选择。 / The default workbench maintains a first screen; other modules can be selected separately according to the accurate identification. */
export function workspaceView<Props extends object>(auth: AdminAuth, id?: string): ComponentType<Props> | null {
  const entries = moduleEntries(auth);
  const workspaces = entries.filter(asset => asset.workspace);
  if (!id && !auth.workspace && workspaces.length > 1) {
    throw new Error('机构工作台缺少授权清单，无法解析归属冲突');
  }
  const asset = id ? entries.find(entry => entry.id === id) : workspaces[0];
  const name = asset?.workspace ?? asset?.exports[0];
  return asset && name ? moduleView<Props>(asset.id, name) : null;
}

export function resolveModuleLanding(auth: AdminAuth, id: string) {
  const asset = assets.find(entry => entry.id === id);
  if (!asset || initializationError || failures.has(id)) {
    return 'unavailable';
  }
  if (!moduleEntries(auth).some(entry => entry.id === id)) return 'forbidden';
  // 既有立法容器的可见门保持；这里判断工作台类型，不按模块名称新增分支。 / The visible door of the existing legislative container is maintained; the type of workbench is judged here, and branches are not added according to the module name.
  if (!asset.workspace && auth.workspace?.workspace_kind === 'legislation'
      && !auth.capabilities?.canViewLegislation) {
    return 'forbidden';
  }
  return asset.workspace ? 'workspace' : 'embedded';
}
