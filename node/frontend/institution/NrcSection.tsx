// 组合国家储委会委员列表及详情页面。 / List of members of the National Reserve Committee and details page.

import { AssignmentsPage } from "./index";
import { InstitutionDetailPage } from "./InstitutionDetailPage";
import { ProposalDetailPage } from "../proposal/ProposalDetailPage";
import type { RoleSigner } from "./council";
// 国家储委会顶级 Section：直接渲染国家储委会机构详情页（单机构，无列表层）。 / Top Section of the National Reserve Commission: Directly render the details page of the National Reserve Commission (single institution, no list layer).
// 机构详情负责发起提案，本层保留其他子页导航。 / The details of the institution are responsible for initiating the proposal, and this level retains other sub-page navigation.
import { useState } from 'react';

// 国家储委会 cidNumber（全链唯一，直接进入详情）。 / National Reserve Commission cidNumber (the only one in the whole chain, go directly to the details).
const NRC_CID_NUMBER = 'LN001-NRC0G-944805165-2026';

type NrcView =
  | { page: 'detail' }
  | { page: 'assignments' }
  | { page: 'proposal-detail'; proposalId: string; roleSigners: RoleSigner[]; cidNumber?: string };

export function NrcSection() {
  const [view, setView] = useState<NrcView>({ page: 'detail' });

  const backToDetail = () => setView({ page: 'detail' });

  if (view.page === 'assignments') {
    return (
      <AssignmentsPage
        cidNumber={NRC_CID_NUMBER}
        orgType={0}
        accountRef={{ cidNumber: NRC_CID_NUMBER, institutionCode: 'NRC' }}
        onBack={backToDetail}
      />
    );
  }

  if (view.page === 'proposal-detail') {
    return (
      <ProposalDetailPage
        proposalId={view.proposalId}
        roleSigners={view.roleSigners}
        cidNumber={view.cidNumber}
        onBack={backToDetail}
      />
    );
  }

  // 默认直接渲染国家储委会机构详情（hideBackButton 以保持 tab 语义）。 / By default, directly render the details of the National Reserve Committee (hideBackButton to maintain tab semantics).
  return (
    <InstitutionDetailPage
      cidNumber={NRC_CID_NUMBER}
      onBack={backToDetail}
      hideBackButton
      onOpenAssignments={() => setView({ page: 'assignments' })}
      onSelectProposal={(proposalId, roleSigners, sid) =>
        setView({ page: 'proposal-detail', proposalId, roleSigners, cidNumber: sid })
      }
    />
  );
}
