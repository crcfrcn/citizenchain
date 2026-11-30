// 将节点控制、设置和文档读取接口映射到原生IPC命令。 / Map the node control, setting and document reading interface to the native IPC command.

import { Channel } from '@tauri-apps/api/core';
import { invoke } from "../client/tauri";
import type { BootnodeKey, BootnodeOption, DesktopInstaller, DesktopUpdateProgress, GrandpaKey, OnChinaModuleId, NodeMode, NodeModeState, OnChinaPlatformState, RewardAccount, ChainStatus, NodeIdentity, NodeStatus, TotalIssuance, TotalStake, TotalFrozen, OtherTabsPayload, WhitepaperDocument } from "./types";
import type { RuntimeConstitutionDocument } from "../guard/types";


// 设置页专用 Tauri API。 / Set up the dedicated Tauri API on the page.
export const settingsApi = {
  getNodeMode: () => invoke<NodeModeState>('get_node_mode'),
  setNodeMode: (mode: NodeMode) => invoke<NodeModeState>('set_node_mode', { mode }),
  getOnChinaPlatform: () => invoke<OnChinaPlatformState>('get_onchina_platform'),
  openOnChinaModule: (moduleId: OnChinaModuleId) => invoke<void>('open_onchina_module', { moduleId }),
  startOnChinaPlatform: () => invoke<OnChinaPlatformState>('start_onchina_platform'),
  stopOnChinaPlatform: () => invoke<OnChinaPlatformState>('stop_onchina_platform'),
  getRewardAccount: () => invoke<RewardAccount>('get_reward_account'),
  setRewardAccount: (cc58Address: string, unlockPassword: string) =>
    invoke<RewardAccount>('set_reward_account', {
      cc58Address,
      unlockPassword: unlockPassword,
    }),
  getBootnodeKey: () => invoke<BootnodeKey>('get_bootnode_key'),
  getGrandpaKey: () => invoke<GrandpaKey>('get_grandpa_key'),
  getOnChinaHostKeyStatus: () => invoke<boolean>('get_onchina_host_key_status'),
  setOnChinaHostKey: (key: string, unlockPassword: string) =>
    invoke<void>('set_onchina_host_key', { key, unlockPassword }),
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
