// 将节点控制、设置和文档读取接口映射到原生IPC命令。 / Map the node control, setting and document reading interface to the native IPC command.

import { Channel } from '@tauri-apps/api/core';
import { invoke } from "../client/tauri";
import type { BootnodeKey, BootnodeOption, DesktopInstaller, DesktopUpdateProgress, GrandpaKey, OnStateModuleId, NodeMode, NodeModeState, RewardAccount, ChainStatus, NodeIdentity, NodeStatus, TotalIssuance, TotalStake, TotalFrozen, OtherTabsPayload, WhitepaperDocument } from "./types";
import type { RuntimeConstitutionDocument } from "../guard/types";


// 设置页专用 Tauri API。 / Set up the dedicated Tauri API on the page.
export const settingsApi = {
  moduleAutostart: () => invoke<ModuleAutostart[]>('get_module_autostart'),
  setModuleAutostart: (moduleId: string, enabled: boolean) =>
    invoke<void>('set_module_autostart', { moduleId, enabled }),
  getNodeMode: () => invoke<NodeModeState>('get_node_mode'),
  setNodeMode: (mode: NodeMode) => invoke<NodeModeState>('set_node_mode', { mode }),
  openOnStateModule: (moduleId: OnStateModuleId) => invoke<void>('open_onstate_module', { moduleId }),
  getRewardAccount: () => invoke<RewardAccount>('get_reward_account'),
  setRewardAccount: (cc58Address: string, unlockPassword: string) =>
    invoke<RewardAccount>('set_reward_account', {
      cc58Address,
      unlockPassword: unlockPassword,
    }),
  getBootnodeKey: () => invoke<BootnodeKey>('get_bootnode_key'),
  getGrandpaKey: () => invoke<GrandpaKey>('get_grandpa_key'),
  getOnStateHostKeyStatus: () => invoke<boolean>('get_onstate_host_key_status'),
  setOnStateHostKey: (key: string, unlockPassword: string) =>
    invoke<void>('set_onstate_host_key', { key, unlockPassword }),
  setBootnodeKey: (nodeKey: string, unlockPassword: string) =>
    invoke<BootnodeKey>('set_bootnode_key', { nodeKey, unlockPassword }),
  setGrandpaKey: (key: string, unlockPassword: string) =>
    invoke<GrandpaKey>('set_grandpa_key', { key, unlockPassword }),
  getGenesisBootnodeOptions: () =>
    invoke<BootnodeOption[]>('get_genesis_bootnode_options'),
  checkDesktopUpdate: () => invoke<DesktopInstaller | null>('check_desktop_update'),
  desktopUpdateStatus: () => invoke<DesktopUpdateProgress>('desktop_update_status'),
  downloadDesktopUpdate: (onProgress: (progress: DesktopUpdateProgress) => void) => {
    const channel = new Channel<DesktopUpdateProgress>();
    channel.onmessage = onProgress;
    return invoke<void>('download_desktop_update', { onProgress: channel });
  },
  installDesktopUpdate: () => invoke<void>('install_desktop_update'),
};



// 根组件与首页共用的节点状态、身份和控制IPC。 / Node status, identity, and control IPC shared by the root and home components.
export const homeNodeApi = {
  getNodeStatus: () => invoke<NodeStatus>('get_node_status'),
  startNode: () => invoke<NodeStatus>('start_node'),
  stopNode: () => invoke<NodeStatus>('stop_node'),
  getChainStatus: () => invoke<ChainStatus>('get_chain_status'),
  getNodeIdentity: () => invoke<NodeIdentity>('get_node_identity'),
  getLocalMinerCc58Address: () => invoke<string | null>('get_local_miner_cc58_address'),
  getTotalIssuance: () => invoke<TotalIssuance>('get_total_issuance'),
  getTotalStake: () => invoke<TotalStake>('get_total_stake'),
  getTotalFrozen: () => invoke<TotalFrozen>('get_total_frozen'),
};


export const otherTabsApi = {

  getOtherTabsContent: () => invoke<OtherTabsPayload>('get_other_tabs_content'),

  getWhitepaperDocument: () => invoke<WhitepaperDocument>('get_whitepaper_document')
};


// 链上应用仅将安装模块的标识交给节点；浏览器网址由节点端核验。
export type OnAppModule = {
  id: string;
  name: string;
  icon: string;
  iconData: string;
  url: string;
};

export const onAppApi = {
  modules: () => invoke<OnAppModule[]>('get_onapp_modules'),
  open: (moduleId: string) => invoke<void>('open_onapp_module', { moduleId }),
};

export type ModuleAutostart = {
  id: string;
  name: string;
  enabled: boolean;
  fixed: boolean;
};
