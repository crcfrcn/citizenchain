import type { ComponentType } from 'react';
import type { AdminAuth } from '../../../node/frontend/on/auth';
import { availableModules, declaredModules, initializeModules as loadManifest, loadModuleView, moduleView, type ModuleAsset } from '../../../node/frontend/on/http';
export { EMPTY_CAPABILITIES, type CapabilitySet } from '../../../node/frontend/on/auth';
export { moduleLoadFailure, moduleView, type ModuleAsset, type LoadedModule, type ModuleMetadata } from '../../../node/frontend/on/http';

// 链上中国自己选择模块清单，由节点共用装载器完成校验。
const endpoint = '/api/onstate/host/health';

export function initializeModules(selected?: readonly string[], retry = false) {
  return loadManifest(endpoint, selected, retry);
}

export function loadOnstateView<Props extends object>(id: string, name: string, retry = false) {
  return loadModuleView<Props>(endpoint, id, name, retry);
}

/** 实例入口排在前面；类型声明只提供页面入口，不能代替服务端业务授权。 / The instance entrance is in the front; the type declaration only provides the page entrance and cannot replace the server-side business authorization. */
export function moduleEntries(auth: AdminAuth): ModuleAsset[] {
  const instanceIds = auth.workspace?.workspace_modules ?? [];
  const available = declaredModules();
  // 后端清单中实例入口在前、类型入口在后，不能被资源装载顺序覆盖。 / In the back-end list, the instance entrance is in front and the type entrance is in the back, and cannot be overwritten by the order of resource loading.
  const instance = available.filter(asset => instanceIds.includes(asset.id))
    .sort((left, right) => instanceIds.indexOf(left.id) - instanceIds.indexOf(right.id));
  const declared = available.filter(asset => !instanceIds.includes(asset.id)
    && asset.institution_codes.includes(auth.institutionCode));
  return [...instance, ...declared];
}

const moduleNames: Readonly<Record<string, string>> = {
  nrc: '国家储委会', prc: '省储委会', prb: '省储行', courtyard: '总统府',
  registry: '注册局', legislation: '立法院', judicial: '司法院', citizenpay: '公民付',
};

export function moduleDisplayName(id?: string | null): string | undefined {
  return id && Object.hasOwn(moduleNames, id) ? moduleNames[id] : undefined;
}

/** 默认工作台和页头标识以同一个模块条目为准。 */
export function workspaceEntry(auth: AdminAuth, id?: string): ModuleAsset | undefined {
  const entries = moduleEntries(auth);
  const workspaces = entries.filter(asset => asset.workspace &&
    (asset.id !== 'legislation' || auth.workspace?.workspace_kind === 'legislation'));
  if (!id && !auth.workspace && workspaces.length > 1) {
    throw new Error('机构工作台缺少授权清单，无法解析归属冲突');
  }
  return id ? entries.find(entry => entry.id === id) : workspaces[0];
}

export function workspaceView<Props extends object>(auth: AdminAuth, id?: string): ComponentType<Props> | null {
  const asset = workspaceEntry(auth, id);
  const name = asset?.workspace ?? asset?.exports[0];
  return asset && name && availableModules().some(entry => entry.id === asset.id) ? moduleView<Props>(asset.id, name) : null;
}

const publicGovernanceExports: Readonly<Record<string, string>> = {
  nrc: 'NrcPublicWorkspace', prc: 'PrcPublicWorkspace', prb: 'PrbPublicWorkspace',
};

export function isPublicGovernanceModule(id: string | null) {
  return id !== null && Object.hasOwn(publicGovernanceExports, id);
}

export function publicGovernanceView(id: string | null) {
  if (!id || !isPublicGovernanceModule(id)) return null;
  const name = publicGovernanceExports[id];
  if (!availableModules().some(asset => asset.id === id && asset.exports.includes(name))) return null;
  return moduleView<Record<string, never>>(id, name);
}

export function resolveModuleLanding(auth: AdminAuth, id: string) {
  const asset = declaredModules().find(entry => entry.id === id);
  if (!asset) {
    return 'unavailable';
  }
  if (!moduleEntries(auth).some(entry => entry.id === id)) return 'forbidden';
  // 非立法机构进入业务嵌入页，机构管理仍归本机构的工作台。
  if (asset.id === 'legislation') {
    if (auth.workspace?.workspace_kind === 'legislation') {
      if (!auth.capabilities?.canViewLegislation) return 'forbidden';
    } else return 'embedded';
  }
  return asset.workspace ? 'workspace' : 'embedded';
}
