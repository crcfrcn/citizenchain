// 节点准备换钥、逐岗位收签，再构造最终交易。 / Prepare the key change, collect role approvals and construct the final transaction.
import { invoke } from "../client/tauri";
import type { GrandpaApprovalRequest, GrandpaApprovalSigner, GrandpaGovernanceMode, GrandpaKeyChangeRequest, GrandpaKeyChangeStatus, GrandpaKeyChangeSubmitResult } from "./types";
import type { VoteSignRequestResult } from "../client/signing";

export const grandpaKeyChangeApi = {
  getStatus: () => invoke<GrandpaKeyChangeStatus>('get_grandpa_key_change_status'),
  buildRequest: (actorCidNumber: string, signerPublicKey: string, submitterRole: string, emergencyRecovery: boolean, mode: GrandpaGovernanceMode, unlockPassword: string) =>
    invoke<GrandpaKeyChangeRequest>('build_grandpa_key_change_request', {
      actorCidNumber, signerPublicKey, submitterRole, emergencyRecovery,
      allAdministrators: mode === 'all_administrators', unlockPassword,
    }),
  approval: (draftId: string, signer: GrandpaApprovalSigner) =>
    invoke<GrandpaApprovalRequest>('build_grandpa_key_approval', { draftId, role: signer.role, person: signer.person }),
  accept: (draftId: string, requestId: string, responseJson: string) =>
    invoke<boolean>('accept_grandpa_key_approval', { draftId, requestId, responseJson }),
  prepareSubmission: (draftId: string) =>
    invoke<VoteSignRequestResult>('prepare_grandpa_key_submission', { draftId }),
  submit: (request: VoteSignRequestResult, expectedPublicKey: string, responseJson: string) =>
    invoke<GrandpaKeyChangeSubmitResult>('submit_grandpa_key_change', {
      requestId: request.requestId, expectedPublicKey, expectedPayloadHash: request.expectedPayloadHash,
      signNonce: request.signNonce, signBlockNumber: request.signBlockNumber, responseJson,
    }),
};
