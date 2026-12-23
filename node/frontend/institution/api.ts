// 封装机构资料、账户及岗位人员状态的只读原生命令。 / Read-only native commands that encapsulate institutional information, accounts and status of post personnel.

import { invoke } from "../client/tauri";
import type { EligibleOffbankCandidate, InstitutionDetail, InstitutionProposalPage } from "./types";


// 清算行机构身份只读 Tauri API。机构创建归 onstate 控制台,节点不承接。
export const institutionReadApi = {
  searchEligibleOffbanks: (query: string, limit?: number) =>
    invoke<EligibleOffbankCandidate[]>('search_eligible_offbanks', { query, limit }),

  fetchInstitutionDetail: (cidNumber: string) =>
    invoke<InstitutionDetail | null>('fetch_offbank_institution_detail', { cidNumber }),

  fetchInstitutionProposals: (cidNumber: string, startId: string, pageSize: number) =>
    invoke<InstitutionProposalPage>('fetch_offbank_institution_proposals', {
      cidNumber,
      startId,
      pageSize,
    }),
};
