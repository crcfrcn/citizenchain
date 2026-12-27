// 定义提案公开查询使用的详情、编号和计票类型。

import type { ResolutionIssuanceDetail } from './issue';
import type { ResolutionDestroyDetail } from './destroy';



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


type TransferProposalDetail = {
  proposalId: string;
  actorCidNumber: string | null;
  fundingAccountId: string;
  beneficiaryAccountId: string;
  amountFen: string;
  remark: string;
  proposerAccountId: string;
};

type SafetyFundProposalDetail = {
  proposalId: string;
  actorCidNumber: string;
  institutionAccountId: string;
  beneficiaryAccountId: string;
  amountFen: string;
  remark: string;
};

type RuntimeUpgradeDetail = {
  proposalId: string;
  proposerAccountId: string;
  reason: string;
  codeHashHex: string;
};

type FeeRateProposalDetail = {
  actorCidNumber: string;
  institutionAccountId: string;
  newRateBp: number;
};

export type MultisigTransferProposalDetails = {
  transferDetail: TransferProposalDetail | null;
  safetyFundDetail: SafetyFundProposalDetail | null;
};

export type ProposalFullInfo = MultisigTransferProposalDetails & {
  meta: ProposalMeta;
  announcementEnd?: number | null;
  resolutionIssuanceDetail: ResolutionIssuanceDetail | null;
  resolutionDestroyDetail: ResolutionDestroyDetail | null;
  runtimeUpgradeDetail: RuntimeUpgradeDetail | null;
  feeRateDetail?: FeeRateProposalDetail | null;
  internalTally: VoteTally | null;
  jointTally: VoteTally | null;
  referendumTally: { yes: number; no: number } | null;
  frozenVoteView: FrozenVoteView | null;
  voterRoleSubjects: Array<{ cidNumber: string; roleCode: string }>;
  fullName: string | null;
};

export type FrozenVoter = { personCid:string|null; accountId: string|null; vote: boolean | null; voteError: string | null };
export type FrozenRoleSnapshot = { historicalWallets?: boolean; cidNumber: string; roleCode: string; error: string | null; voters: FrozenVoter[] };
export type FrozenVoteView = { proposalId:string; genesisHash: string; blockHash: string; blockNumber: string; endBlock: string; kind: number; stage: number; status: number; actorCidNumber: string | null; scopeError: string | null; roles: FrozenRoleSnapshot[] };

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
