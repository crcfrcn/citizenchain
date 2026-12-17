// 定义GRANDPA更换类型、请求和本机状态响应。 / Define GRANDPA replacement type, request and native status response.

import type { VoteSubmitResult } from "../client/signing";


export type GrandpaChangeKind = 'routine_rotation' | 'emergency_recovery';

export type GrandpaGovernanceMode = 'lr_administrators' | 'all_administrators';
export type GrandpaApprovalSigner = { role: string; person: string; account: string };
export type GrandpaApprovalRequest = { requestId: string; requestJson: string };

export type GrandpaKeyChangeRequest = {
  draftId: string;
  oldPublicKey: string;
  newPublicKey: string;
  proofNonce: number;
  proofExpiresAt: number;
  changeKind: GrandpaChangeKind;
  signers: GrandpaApprovalSigner[];
};

export type GrandpaKeyChangeStatus = {
  pending: boolean;
  actorCidNumber: string | null;
  oldPublicKey: string | null;
  newPublicKey: string | null;
  changeKind: GrandpaChangeKind | null;
  txHash: string | null;
};

export type GrandpaKeyChangeSubmitResult = VoteSubmitResult;
