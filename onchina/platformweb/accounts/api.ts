// 查询机构账户并请求新增或关闭账户的链上提案准备。 / Query the institutional account and request the on-chain proposal preparation to add or close the account.

import type { AdminAuth } from '../authentication/types';
import type { PrepareInstitutionChainOutput } from '../institutions/governance';
import { adminRequest } from "../workspace/http";
import type { InstitutionAccount } from '../institutions/api';

export type { InstitutionAccount, MultisigChainStatus } from '../institutions/api';

// 新增机构自定义账户 = 发起本机构「新增账户」内部投票提案(runtime call 7)。 / New institution custom account = initiate the internal voting proposal of the institution's "new account" (runtime call 7).
// 返回 sign_request,交由 useChainSign 扫码/钱包签名后提交 /api/admin/chain/submit。 / Return sign_request, submit to useChainSign to scan the code/wallet signature and submit /api/admin/chain/submit.
export async function createAccount(
  auth: AdminAuth,
  cidNumber: string,
  accountName: string,
  proposerRoleCode: string,
): Promise<PrepareInstitutionChainOutput> {
  return adminRequest<PrepareInstitutionChainOutput>(
    `/api/institutions/${encodeURIComponent(cidNumber)}/account/create`,
    auth,
    {
      method: 'POST',
      headers: { 'content-type': 'application/json' },
      body: JSON.stringify({ accountName: accountName, proposerRoleCode: proposerRoleCode }),
    },
  );
}

export async function listAccounts(
  auth: AdminAuth,
  cidNumber: string,
): Promise<InstitutionAccount[]> {
  return adminRequest<InstitutionAccount[]>(
    `/api/institutions/${encodeURIComponent(cidNumber)}/accounts`,
    auth,
  );
}

// 关闭机构自定义账户 = 发起本机构「关闭账户」内部投票提案(runtime call 1)。 / Close the institution's custom account = initiate the institution's "close the account" internal voting proposal (runtime call 1).
// DELETE 带 Json body 传岗位码;同样返回 sign_request 走 useChainSign 冷签提交。 / DELETE with Json body to pass the post code; also return to sign_request to useChainSign cold signature submission.
export async function deleteAccount(
  auth: AdminAuth,
  cidNumber: string,
  accountName: string,
  proposerRoleCode: string,
): Promise<PrepareInstitutionChainOutput> {
  return adminRequest<PrepareInstitutionChainOutput>(
    `/api/institutions/${encodeURIComponent(cidNumber)}/account/${encodeURIComponent(accountName)}`,
    auth,
    {
      method: 'DELETE',
      headers: { 'content-type': 'application/json' },
      body: JSON.stringify({ proposerRoleCode: proposerRoleCode }),
    },
  );
}

export type FundsKind = 'transfer' | 'sweep' | 'fund';
export type FundsInput = { kind: FundsKind; sourceAccountId: string; beneficiaryAccountId?: string; amountFen: string; remark: string };
export type FundsState = {
  cidNumber: string; accounts: InstitutionAccount[]; canTransfer: boolean; canSweep: boolean; canSafety: boolean;
  minimumBalanceFen: string; sweepMaxPercent: string | null; blockHash: string;
};
export type FundsQuote = {
  feeFen: string; sourceBalanceFen: string; feeBalanceFen: string; minimumBalanceFen: string;
  maximumSweepFen: string | null; beneficiaryAccountId: string; blockHash: string;
};
export type FundsVote = { proposalId: string; roleCode: string; approve: boolean };
export type FundsProposal = {
  proposalId: string; kind: string; status: number; stage: number; endBlock: number;
  sourceAccountId: string; beneficiaryAccountId: string; amountFen: string; remark: string;
  yes: number; no: number; threshold: number | null;
  voteRoles: { roleCode: string; canVote: boolean; voted: boolean | null }[];
};
export type FundsPage = { items: FundsProposal[]; nextCursor: string | null; blockHash: string };
export const getFunds = (auth: AdminAuth, cid: string) => adminRequest<FundsState>(`/api/institutions/${encodeURIComponent(cid)}/funds`, auth);
export const quoteFunds = (auth: AdminAuth, cid: string, input: FundsInput) => adminRequest<FundsQuote>(`/api/institutions/${encodeURIComponent(cid)}/funds/quote`, auth,
  { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify(input) });
export async function prepareFunds(auth: AdminAuth, cid: string, input: FundsInput, signal?: AbortSignal): Promise<PrepareInstitutionChainOutput> {
  const { passkeySubmitHeaders } = await import('../authentication/security');
  const headers = await passkeySubmitHeaders(auth, { 'content-type': 'application/json' }); signal?.throwIfAborted();
  return adminRequest(`/api/institutions/${encodeURIComponent(cid)}/funds/prepare`, auth,
    { method: 'POST', headers, signal, body: JSON.stringify(input) });
}
export function listFundsProposals(auth: AdminAuth, cid: string, cursor?: string | null, at?: string) {
  const query = new URLSearchParams(); if (cursor) query.set('cursor', cursor); if (at) query.set('at', at);
  return adminRequest<FundsPage>(`/api/institutions/${encodeURIComponent(cid)}/funds/proposals${query.size ? '?' + query : ''}`, auth);
}
export async function prepareFundsVote(auth: AdminAuth, cid: string, input: FundsVote, signal?: AbortSignal): Promise<PrepareInstitutionChainOutput> {
  const { passkeySubmitHeaders } = await import('../authentication/security');
  const headers = await passkeySubmitHeaders(auth, { 'content-type': 'application/json' }); signal?.throwIfAborted();
  return adminRequest(`/api/institutions/${encodeURIComponent(cid)}/funds/vote/prepare`, auth,
    { method: 'POST', headers, signal, body: JSON.stringify(input) });
}
