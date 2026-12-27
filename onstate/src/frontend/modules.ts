import type { ComponentType } from 'react';
import type { AdminAuth } from '../../../node/frontend/on/auth';
import type { HistoricalBallotInput } from '../../../node/frontend/on/login';
import { availableModules, initializeModules as loadManifest, moduleView, type ModuleAsset } from '../../../node/frontend/on/http';
export { EMPTY_CAPABILITIES, type CapabilitySet } from '../../../node/frontend/on/auth';
export { moduleLoadFailure, moduleView, type ModuleAsset, type LoadedModule, type ModuleMetadata } from '../../../node/frontend/on/http';

// 链上中国自己选择模块清单，由节点共用装载器完成校验。
export function initializeModules() {
  return loadManifest('/api/onstate/host/health');
}

/** 实例入口排在前面；类型声明只提供页面入口，不能代替服务端业务授权。 / The instance entrance is in the front; the type declaration only provides the page entrance and cannot replace the server-side business authorization. */
export function moduleEntries(auth: AdminAuth): ModuleAsset[] {
  const instanceIds = auth.workspace?.workspace_modules ?? [];
  const available = availableModules();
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

/** 受限票据只能由已加载的原模块页面承接。模块前端声明不参与服务端授权。 */
export function historicalBallotView(id: string | null, auth?: AdminAuth) {
  const name = 'HistoricalBallotWorkspace';
  const asset = availableModules().find(entry => entry.id === id && entry.exports.includes(name));
  if (!asset || (auth && (!auth.accessToken.startsWith('ballot.') || !asset.institution_codes.includes(auth.institutionCode)))) {
    return null;
  }
  return moduleView<{ auth: AdminAuth; historicalBallot: HistoricalBallotInput }>(asset.id, name);
}

export function resolveModuleLanding(auth: AdminAuth, id: string) {
  const asset = availableModules().find(entry => entry.id === id);
  if (!asset) {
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
