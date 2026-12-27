// 封装桌面公开提案查询。

import { invoke } from "../client/tauri";
import type { ProposalDisplayMeta, ProposalFullInfo, ProposalListItem, ProposalPageResult } from "./types";

export const proposalApi = {

  getProposalPage: (startId: string, count: number) =>
    invoke<ProposalPageResult>('get_proposal_page', { startId, count }),

  getProposalDetail: (proposalId: string) =>
    invoke<ProposalFullInfo>('get_proposal_detail', { proposalId }),

  getNextProposalId: () => invoke<string>('get_next_proposal_id'),

  getInstitutionProposals: (cidNumber: string) =>
    invoke<ProposalListItem[]>('get_institution_proposals', { cidNumber }),

  getInstitutionProposalPage: (cidNumber: string, startId: string, count: number) =>
    invoke<ProposalPageResult>('get_institution_proposal_page', { cidNumber, startId, count }),

  // 双层 ID + 反向索引 / Double-layer ID + reverse index
  getProposalDisplay: (proposalId: string) =>
    invoke<ProposalDisplayMeta | null>('get_proposal_display', { proposalId }),

  listProposalsByInstitutionCode: (institutionCode: string) =>
    invoke<string[]>('list_proposals_by_institution', { institutionCode }),

  listProposalsByCid: (cidNumber: string) =>
    invoke<string[]>('list_proposals_by_cid', { cidNumber }),

  listProposalsByOwner: (moduleTagHex: string) =>
    invoke<string[]>('list_proposals_by_owner', { moduleTagHex }),

};
