// 定义与后端一致的立法大屏席位、提案和看板类型。 / Define legislative large-screen seats, proposals and billboard types consistent with the back-end.

import type { LegProposalState } from '../proposals/types';

/** 单个席位(议员)对当前提案的投票态(true 赞成 / false 反对 / null 未投)。 / The voting status of a single seat (lawmaker) on the current proposal (true in favor / false against / null not voted). */
export interface SeatView {
  accountId: string|null;
  personCid:string;
  ticketId: string;
  roleCode: string;
  name: string;
  title: string;
  vote: boolean | null;
}

/** 单个活跃提案的看板视图(进度投影 + 席位板 + 聚合计数)。 / Kanban view of a single active proposal (progress projection + seat board + aggregate count). */
export interface ActiveProposalView {
  state: LegProposalState;
  seats: SeatView[];
  approvedCount: number;
  rejectedCount: number;
  pendingCount: number;
}

/** 大屏看板顶层快照(本节点机构 + 名册规模 + 活跃提案列表)。 / Top-level snapshot of the large-screen board (node organization + roster scale + active proposal list). */
export interface DisplayBoard {
  institutionCode: string;
  cidShortName?: string | null;
  scopeLabel: string;
  rosterTotal: number;
  activeProposals: ActiveProposalView[];
}
