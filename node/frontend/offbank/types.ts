// 定义清算行链端点、连通性检查和节点登记响应。

import type { InstitutionRoleInfo } from "../institution/assignments";
import type { AccountWithBalance } from "../institution/types";


export type {
  AccountWithBalance,
  EligibleOffbankCandidate,
  InstitutionDetail,
} from '../institution/types';

export type OffbankNodeOnChainInfo = {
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

/**
 * offbank/section.tsx 状态机。 / Offbank/section.tsx state machine.
 *
 *   empty                        初始 — 顶部 +添加清算行 按钮 / Empty initial - top + add offbank line button
 *   institution-detail           机构详情卡片栅格 + 折叠子页入口 + 节点信息内联 / Institution-detail institution details card grid + folding subpage entrance + node information inline
 *   other-accounts-list          其他账户列表子页(折叠卡片入口) / Other-accounts-list Other account list subpage (folding card entrance)
 *   assignments                  岗位任职子页(折叠卡片入口) / Assignments position subpage (folding card entrance)
 */
export type OffbankView =
  | { kind: 'empty' }
  | { kind: 'institution-detail'; cidNumber: string }
  | { kind: 'other-accounts-list'; cidNumber: string; otherAccounts: AccountWithBalance[] }
  | { kind: 'assignments'; cidNumber: string; roles: InstitutionRoleInfo[]; threshold: number };
