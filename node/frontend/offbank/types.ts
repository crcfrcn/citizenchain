// 定义清算行链端点、连通性检查和节点登记响应。

import type { InstitutionRoleInfo } from "../institution/assignments";
import type { AccountWithBalance } from "../institution/types";


export type {
  AccountWithBalance,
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

// 本机清算行详情及其子页。未登记状态归本机登记查询。
export type OffbankView =
  | { kind: 'detail' }
  | { kind: 'other-accounts-list'; otherAccounts: AccountWithBalance[] }
  | { kind: 'assignments'; roles: InstitutionRoleInfo[] }
  | { kind: 'settings' };
