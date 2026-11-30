// 定义清算行链端点、连通性检查和节点登记响应。 / Define the clearing line chain endpoint, connection check and node registration response.

import type { InstitutionRoleInfo } from "../institution/assignments";
import type { AccountWithBalance } from "../institution/types";


export type {
  AccountWithBalance,
  EligibleClearingBankCandidate,
  InstitutionDetail,
} from '../institution/types';

export type ClearingBankNodeOnChainInfo = {
  cidNumber: string;
  peerId: string;
  rpcDomain: string;
  rpcPort: number;
  registeredAt: number;
  registrarAccountId: string;
};

export type ConnectivityCheck = {
  label: string;
  ok: boolean;
  detail?: string | null;
};

export type ConnectivityTestReport = {
  allOk: boolean;
  checks: ConnectivityCheck[];
};

export type ClearingDecryptInfo = {
  signerPublicKey: string;
  cidNumber: string;
  decryptedAtMs: number;
};

export type ClearingDecryptRequest = {
  requestJson: string;
  requestId: string;
  expectedPayloadHash: string;
  payloadHex: string;
};

/**
 * offchain/section.tsx 状态机。 / Offchain/section.tsx state machine.
 *
 *   empty                        初始 — 顶部 +添加清算行 按钮 / Empty initial - top + add clearing line button
 *   add-input-cid               输入 cid_number 或机构名,debounce 自动搜 CID 候选 / Add-input-cid Enter cid_number or institution name, debounce automatically searches for CID candidates
 *   check-multisig               链上查 Institutions[cid_number] / Check-multisig Check Institutions on the chain[cid_number]
 *                                  ├─ 已存在 -> institution-detail / ├─ Already exists -> institution-detail
 *                                  └─ 不存在 -> 提示去 onchina 控制台创建机构(节点不承接) / └─ Does not exist -> Prompt to go to onchina console to create an institution (node does not undertake)
 *   institution-detail           机构详情卡片栅格 + 折叠子页入口 + 节点信息内联 / Institution-detail institution details card grid + folding subpage entrance + node information inline
 *   other-accounts-list          其他账户列表子页(折叠卡片入口) / Other-accounts-list Other account list subpage (folding card entrance)
 *   assignments                  岗位任职子页(折叠卡片入口) / Assignments position subpage (folding card entrance)
 *   declare-node                 多签 Active 但未声明节点 -> 填 RPC + 自测 + 签名声明 / Declare-node multi-sign Active but not declare the node -> fill in RPC + self-test + signature declaration
 */
export type ClearingBankView =
  | { kind: 'empty' }
  | { kind: 'add-input-cid' }
  | { kind: 'check-multisig'; cidNumber: string; cidFullName: string }
  | { kind: 'institution-detail'; cidNumber: string }
  | { kind: 'declare-node'; cidNumber: string; cidFullName: string }
  | { kind: 'other-accounts-list'; cidNumber: string; otherAccounts: AccountWithBalance[] }
  | { kind: 'assignments'; cidNumber: string; roles: InstitutionRoleInfo[]; threshold: number };
