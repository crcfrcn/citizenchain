// 封装普通多签、安全基金和归集提案的准备及提交命令。 / Encapsulate the preparation and submission orders of ordinary multi-signature, safety fund and collection proposals.

import { invoke } from "../client/tauri";
import type { VoteSignRequestResult, VoteSubmitResult } from "./types";


// 多签转账模块专用 Tauri API，对齐后端 src/transaction/multisig_transfer。 / Tauri API dedicated to the multi-sign transfer module, align the back-end src/transaction/multisig_transfer.
export const multisigTransferApi = {
  buildMultisigConfirmation: (signerPublicKey: string, cid: string, paymentId: string) =>
    invoke<VoteSignRequestResult>('build_multisig_confirmation', { signerPublicKey, cid, paymentId }),
  submitMultisigConfirmation: (requestId: string, expectedPublicKey: string, expectedPayloadHash: string,
    cid: string, paymentId: string, signNonce: number, signBlockNumber: number, responseJson: string) =>
    invoke<VoteSubmitResult>('submit_multisig_confirmation', { requestId, expectedPublicKey,
      expectedPayloadHash, cid, paymentId, signNonce, signBlockNumber, responseJson }),
  buildMultisigTransferRequest: (
    signerPublicKey: string,
    actorCidNumber: string,
    proposerRoleCode: string,
    institutionAccountId: string,
    beneficiaryCc58Address: string,
    amountYuan: number,
    remark: string,
  ) =>
    invoke<VoteSignRequestResult>('build_multisig_transfer_request', {
      signerPublicKey,
      actorCidNumber: actorCidNumber,
      proposerRoleCode: proposerRoleCode,
      institutionAccountId,
      beneficiaryCc58Address,
      amountYuan: amountYuan,
      remark,
    }),
  submitMultisigTransfer: (
    requestId: string,
    expectedPublicKey: string,
    expectedPayloadHash: string,
    actorCidNumber: string,
    proposerRoleCode: string,
    institutionAccountId: string,
    beneficiaryCc58Address: string,
    amountYuan: number,
    remark: string,
    signNonce: number,
    signBlockNumber: number,
    responseJson: string,
  ) =>
    invoke<VoteSubmitResult>('submit_multisig_transfer', {
      requestId: requestId,
      expectedPublicKey,
      expectedPayloadHash: expectedPayloadHash,
      actorCidNumber: actorCidNumber,
      proposerRoleCode: proposerRoleCode,
      institutionAccountId,
      beneficiaryCc58Address,
      amountYuan: amountYuan,
      remark,
      signNonce: signNonce,
      signBlockNumber: signBlockNumber,
      responseJson: responseJson,
    }),
  buildProposeSafetyFundRequest: (
    signerPublicKey: string,
    actorCidNumber: string,
    proposerRoleCode: string,
    institutionAccountId: string,
    beneficiaryCc58Address: string,
    amountYuan: number,
    remark: string,
  ) =>
    invoke<VoteSignRequestResult>('build_multisig_safety_fund_request', {
      signerPublicKey,
      actorCidNumber: actorCidNumber,
      proposerRoleCode: proposerRoleCode,
      institutionAccountId,
      beneficiaryCc58Address,
      amountYuan: amountYuan,
      remark,
    }),
  submitProposeSafetyFund: (
    requestId: string,
    expectedPublicKey: string,
    expectedPayloadHash: string,
    actorCidNumber: string,
    proposerRoleCode: string,
    institutionAccountId: string,
    beneficiaryCc58Address: string,
    amountYuan: number,
    remark: string,
    signNonce: number,
    signBlockNumber: number,
    responseJson: string,
  ) =>
    invoke<VoteSubmitResult>('submit_multisig_safety_fund', {
      requestId: requestId,
      expectedPublicKey,
      expectedPayloadHash: expectedPayloadHash,
      actorCidNumber: actorCidNumber,
      proposerRoleCode: proposerRoleCode,
      institutionAccountId,
      beneficiaryCc58Address,
      amountYuan: amountYuan,
      remark,
      signNonce: signNonce,
      signBlockNumber: signBlockNumber,
      responseJson: responseJson,
    }),
};
