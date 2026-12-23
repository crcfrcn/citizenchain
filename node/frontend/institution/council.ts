import {createContext, useContext, useMemo} from 'react';
// 封装机构治理、岗位激活及余额订阅，并定义公开响应模型。 / Encapsulate institutional governance, job activation and balance subscription, and define the public response model.

import { invoke } from "../client/tauri";
import type { ProposalDisplayMeta, ProposalFullInfo, ProposalListItem, ProposalPageResult, UserVoteStatus } from "../proposal/types";
import type { VoteSignRequestResult, VoteSubmitResult } from "../client/signing";

export const councilApi = {

  getGovernanceOverview: () => invoke<GovernanceOverview>('get_governance_overview'),

  getInstitutionDetail: (cidNumber: string) =>
    invoke<InstitutionDetail>('get_institution_detail', { cidNumber }),

  startGovernanceBalanceWatch: (cidNumber: string) =>
    invoke<void>('start_governance_balance_watch', { cidNumber }),

  stopGovernanceBalanceWatch: (cidNumber: string) =>
    invoke<void>('stop_governance_balance_watch', { cidNumber })
};



export type {RoleAccess,RoleSigner,RoleAccessRequest,InstitutionRoleInfo,InstitutionAssignmentInfo} from './assignments';
import type {InstitutionRoleInfo} from './assignments';

// ── 机构 ── / ── Institution ──

export type InstitutionListItem = {
  fullName: string;
  shortName: string;
  fullNameZh: string;
  shortNameZh: string;
  fullNameEn: string;
  shortNameEn: string;
  cidNumber: string;
  orgType: number;
  orgTypeLabel: string;
  mainAccountId: string;
};


export type GovernanceOverview = {
  nationalCouncils: InstitutionListItem[];
  provincialCouncils: InstitutionListItem[];
  provincialBanks: InstitutionListItem[];
  warning: string | null;
};


export type InstitutionDetail = {
  fullName: string;
  shortName: string;
  fullNameZh: string;
  shortNameZh: string;
  fullNameEn: string;
  shortNameEn: string;
  cidNumber: string;
  orgType: number;
  orgTypeLabel: string;
  mainAccountId: string;
  balanceFen: string | null;
  roles: InstitutionRoleInfo[];
  internalThreshold: number;
  jointVoteWeight: number;
  stakeAccountId: string | null;
  stakingBalanceFen: string | null;
  payAccountId: string | null;
  payBalanceFen: string | null;
  cbAccountId: string | null;
  cbPayFen: string | null;
  nrcAccountId: string | null;
  nrcPayFen: string | null;
  fundAccountId: string | null;
  fundBalanceFen: string | null;
  heAccountId: string | null;
  heBalanceFen: string | null;
  warning: string | null;
};


export type InstitutionBalanceUpdate = {
  cidNumber: string;
  balanceFen: string | null;
  stakingBalanceFen: string | null;
  payBalanceFen: string | null;
  cbPayFen: string | null;
  nrcPayFen: string | null;
  fundBalanceFen: string | null;
  heBalanceFen: string | null;
  warning: string | null;
};
// 每个节点会话独立持有最近一次成功结果。同一高度并发读取共用一个 Promise，失败不覆盖旧数据。
export class DesktopReads {
  private entries = new Map<string, {height: number; value?: unknown; pending?: Promise<unknown>}>();
  peek<T>(key: string): T | undefined {
    return this.entries.get(key)?.value as T | undefined;
  }
  invalidate(key: string) { this.entries.delete(key); }
  save<T>(key: string, height: number, value: T) {
    this.entries.set(key, {height, value});
  }
  read<T>(key: string, height: number, query: () => Promise<T>): Promise<T> {
    const old = this.entries.get(key);
    if (old && old.height === height) {
      if (old.pending) return old.pending as Promise<T>;
      return Promise.resolve(old.value as T);
    }
    const entry = {height, value: old?.value, pending: undefined as Promise<T> | undefined};
    const result = query().then(value => {
      if (this.entries.get(key) === entry) this.save(key, height, value);
      return value;
    }, error => {
      if (this.entries.get(key) === entry) {
        if (old && !old.pending) this.entries.set(key, old);
        else this.entries.delete(key);
      }
      throw error;
    });
    entry.pending = result;
    this.entries.set(key, entry);
    return result;
  }
}
export const DesktopReadContext = createContext<{reads: DesktopReads; height: number} | null>(null);
export function useDesktopReads() {
  const shared = useContext(DesktopReadContext);
  const local = useMemo(() => new DesktopReads(), []);
  return shared ?? {reads: local, height: -1};
}
