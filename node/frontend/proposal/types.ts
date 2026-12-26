// 定义提案元数据、展示号、计票及用户投票状态。 / Define the proposal metadata, display number, vote counting and user voting status.

import type { RuntimeUpgradeDetail } from '../upgrade/types';
import type { ResolutionIssuanceDetail } from './issue';
import type { ResolutionDestroyDetail } from './destroy';
import type { MultisigTransferProposalDetails } from "../multisig/types";



// ── 投票状态 ── / ── Voting status ──

export type UserVoteStatus = {
  proposalId: string;
  kind: number;
  stage: number;
  voterRoleCode: string | null;
  internalVote: boolean | null;
  jointVote: boolean | null;
};


// ── 提案相关类型 ── / ── Proposal-related types ──

/// 双层 ID v1:展示号反查值。主键 `proposalId` 与展示号解耦。 / Double-layer ID v1: Display number reverse value check. The primary key `proposalId` is decoupled from the display number.
export type ProposalDisplayMeta = {
  year: number;
  seqInYear: string;
};


export type ProposalListItem = {
  proposalId: string;
  displayId: string;
  kind: number;
  kindLabel: string;
  stage: number;
  stageLabel: string;
  status: number;
  statusLabel: string;
  announcementEnd?: number | null;
  fullName: string | null;
  summary: string;
  card?: {
    actionLabel: string;
    amountFen: string | null;
    remark: string | null;
  } | null;
};


export type ProposalPageResult = {
  items: ProposalListItem[];
  hasMore: boolean;
  nextStartId?: string | null;
  warning: string | null;
};


export type VoteTally = {
  yes: number;
  no: number;
};


export type ProposalMeta = {
  proposalId: string;
  kind: number;
  stage: number;
  status: number;
  internalCode: string | null;
  actorCidNumber: string | null;
  executionAccountId: string | null;
  subjectCidNumbers: string[];
};


export type ProposalFullInfo = MultisigTransferProposalDetails & {
  meta: ProposalMeta;
  announcementEnd?: number | null;
  resolutionIssuanceDetail: ResolutionIssuanceDetail | null;
  resolutionDestroyDetail: ResolutionDestroyDetail | null;
  runtimeUpgradeDetail: RuntimeUpgradeDetail | null;
  internalTally: VoteTally | null;
  jointTally: VoteTally | null;
  referendumTally: { yes: number; no: number } | null;
  frozenVoteView: FrozenVoteView | null;
  voterRoleSubjects: Array<{ cidNumber: string; roleCode: string }>;
  fullName: string | null;
};

// 原提案的完整票据身份；版本使用字符串，避免JS整数精度丢失。 / The identity of the complete bill of the original proposal; the version uses strings to avoid the loss of JS integer accuracy.
export type FrozenVoteBinding = { genesisHash: string; proposalId: string; cidNumber: string; roleCode: string; accountId: string; personCid: string };
export type FrozenVoter = { personCid:string|null; accountId: string|null; vote: boolean | null; voteError: string | null };
export type FrozenRoleSnapshot = { historicalWallets?: boolean; cidNumber: string; roleCode: string; error: string | null; voters: FrozenVoter[] };
export type FrozenVoteView = { proposalId:string; genesisHash: string; blockHash: string; blockNumber: string; endBlock: string; kind: number; stage: number; status: number; actorCidNumber: string | null; scopeError: string | null; roles: FrozenRoleSnapshot[] };
export type ProposalVoteSubmitResult = { txHash: string | null; observed: boolean };

export const FIRST_PROPOSAL_CURSOR = ((1n << 128n) - 1n).toString();

export function nextProposalStart(page: ProposalPageResult): string | null {
  if (page.nextStartId !== undefined) return page.nextStartId;
  const last = BigInt(page.items[page.items.length - 1]?.proposalId ?? 0);
  return last > 0n ? (last - 1n).toString() : null;
}

// 读取警告表示本页可能漏项。保留当前游标，等原页完整返回再前进。
export function requireCompleteProposalPage(page: ProposalPageResult): ProposalPageResult {
  if (page.warning) throw new Error(page.warning);
  return page;
}

export function isAnnouncementExpired(end: number | null | undefined, finalizedHeight: number): boolean {
  return end != null && finalizedHeight >= end;
}
