// 清算行节点信息、连通性检查和登记管理。

import { invoke, sanitizeError } from "../client/tauri";
import type { VoteSignRequestResult, VoteSubmitResult } from "../client/signing";
import type { OffbankNodeOnChainInfo, ConnectivityTestReport } from "./types";


// 清算行 offbank 网络专用 Tauri API。机构身份只读命令归相邻目录 ../institution/api.ts。
export type Registration = {
  amount:string; expected:string; expiresAt:number; nonce:number;
  receipts:{role:string;person:string;requestId:string;wallet?:string;response:string}[];
};
export type Approval = {fee:string;draft:Registration; ready:boolean; qr:{requestId:string;requestJson:string}|null; reserve:string};
export type ExitSnapshot = { balance:string; liability:string; count:string; source:string; main:string; exitFee:string };
export type Result = { cursor:number; reason?:string; state?:'registered'|'updated'|'closed'|'failed'|'pending' };
export type HttpsAction = 'start' | 'stop' | 'reload' | 'server' | 'register' | 'keychain' | 'trust' | 'client';
export type HttpsSettings = {
  cid: string; domain: string; port: number; listen: string; enabled: boolean;
  certificate?: string; privateKey?: string;
};
export type HttpsStatus = Omit<HttpsSettings, 'cid' | 'certificate' | 'privateKey'> & {
  client: boolean; trusted: boolean; running: boolean; funds: boolean; keychain: boolean; certificatePresent: boolean; privateKeyPresent: boolean;
};

export type RegistrationSeat = {role:string;person:string;mine:boolean;bound:boolean;representative:boolean};
export type RegistrationCandidate = {cidNumber:string;fullName:string;walletKey:string;seats:RegistrationSeat[]};
export type SignedRegistration = {
  requestId:string;expectedPublicKey:string;expectedPayloadHash:string;actorCidNumber:string;
  actorRoleCode:string;peerId:string;rpcDomain:string;rpcPort:number;registration:Registration;
  signNonce:number;signBlockNumber:number;responseJson:string;
};

export const offbankApi = {
  settingsCid:()=>invoke<string|null>('offbank_settings_cid'),
  findRegistrationCandidates: (wallet:string) =>
    invoke<RegistrationCandidate[]>('find_offbank_registration_candidates',{wallet}),
  quoteRegistration: (amount:string) => invoke<string>('quote_offbank_registration',{amount}),
  verifyRegistrationSignature: (signed:SignedRegistration) =>
    invoke<string>('verify_offbank_registration_signature',{...signed}),
  httpsStatus: (cid: string) => invoke<HttpsStatus>('offbank_https_status', { cid }),
  configureHttps: (settings: HttpsSettings & { action: HttpsAction }) =>
    invoke<HttpsStatus>('configure_offbank_https', { settings }),
  exitSnapshot:(cid:string)=>invoke<ExitSnapshot>('offbank_exit_snapshot',{cid}),
  result:(txHash:string|null,cursor:number)=>invoke<Result>('offbank_result',{txHash,cursor}),
  offbankApproval: (signerPublicKey:string,actorCidNumber:string,actorRoleCode:string,peerId:string,
    rpcDomain:string,rpcPort:number,amount:string,registration:Registration|null,role:string|null,person:string|null,exit=false,wallet?:string) =>
    invoke<Approval>('offbank_approval',{signerPublicKey,actorCidNumber,actorRoleCode,peerId,
      rpcDomain,rpcPort,amount,registration,role,person,exit,...(wallet ? {wallet} : {})}),
  queryOffbankNodeInfo: (cidNumber: string) =>
    invoke<OffbankNodeOnChainInfo | null>('query_offbank_node_info', {
      cidNumber: cidNumber,
    }),

  queryLocalPeerId: () => invoke<string>('query_local_peer_id'),

  testOffbankEndpointConnectivity: (domain: string, port: number, expectedPeerId: string, offbankCid: string) =>
    invoke<ConnectivityTestReport>('test_offbank_endpoint_connectivity', {
      domain,
      port,
      expectedPeerId,
      offbankCid,
    }),

  buildRegisterOffbankRequest: (
    signerPublicKey: string,
    actorCidNumber: string,
    actorRoleCode: string,
    peerId: string,
    rpcDomain: string,
    rpcPort: number,
    registration: Registration,
  ) =>
    invoke<VoteSignRequestResult>('build_register_offbank_request', {
      signerPublicKey,
      actorCidNumber: actorCidNumber,
      actorRoleCode,
      peerId: peerId,
      rpcDomain: rpcDomain,
      rpcPort: rpcPort,
      registration,
    }),

  submitRegisterOffbank: (
    requestId: string,
    expectedPublicKey: string,
    expectedPayloadHash: string,
    actorCidNumber: string,
    actorRoleCode: string,
    peerId: string,
    rpcDomain: string,
    rpcPort: number,
    registration: Registration,
    signNonce: number,
    signBlockNumber: number,
    responseJson: string,
  ) =>
    invoke<VoteSubmitResult>('submit_register_offbank', {
      requestId: requestId,
      expectedPublicKey,
      expectedPayloadHash: expectedPayloadHash,
      actorCidNumber: actorCidNumber,
      actorRoleCode,
      peerId: peerId,
      rpcDomain: rpcDomain,
      rpcPort: rpcPort,
      registration,
      signNonce: signNonce,
      signBlockNumber: signBlockNumber,
      responseJson: responseJson,
    }),

  buildUpdateOffbankEndpointRequest: (
    signerPublicKey: string,
    actorCidNumber: string,
    actorRoleCode: string,
    newDomain: string,
    newPort: number,
  ) =>
    invoke<VoteSignRequestResult>('build_update_offbank_endpoint_request', {
      signerPublicKey,
      actorCidNumber: actorCidNumber,
      actorRoleCode,
      newDomain: newDomain,
      newPort: newPort,
    }),

  submitUpdateOffbankEndpoint: (
    requestId: string,
    expectedPublicKey: string,
    expectedPayloadHash: string,
    actorCidNumber: string,
    actorRoleCode: string,
    newDomain: string,
    newPort: number,
    signNonce: number,
    signBlockNumber: number,
    responseJson: string,
  ) =>
    invoke<VoteSubmitResult>('submit_update_offbank_endpoint', {
      requestId: requestId,
      expectedPublicKey,
      expectedPayloadHash: expectedPayloadHash,
      actorCidNumber: actorCidNumber,
      actorRoleCode,
      newDomain: newDomain,
      newPort: newPort,
      signNonce: signNonce,
      signBlockNumber: signBlockNumber,
      responseJson: responseJson,
    }),

  buildUnregisterOffbankRequest: (signerPublicKey: string, actorCidNumber: string, actorRoleCode: string, registration:Registration) =>
    invoke<VoteSignRequestResult>('build_unregister_offbank_request', {
      signerPublicKey,
      actorCidNumber: actorCidNumber,
      actorRoleCode, registration,
    }),

  submitUnregisterOffbank: (
    requestId: string,
    expectedPublicKey: string,
    expectedPayloadHash: string,
    actorCidNumber: string,
    actorRoleCode: string,
    registration:Registration, signNonce: number,
    signBlockNumber: number,
    responseJson: string,
  ) =>
    invoke<VoteSubmitResult>('submit_unregister_offbank', {
      requestId: requestId,
      expectedPublicKey,
      expectedPayloadHash: expectedPayloadHash,
      actorCidNumber: actorCidNumber,
      actorRoleCode, registration,
      signNonce: signNonce,
      signBlockNumber: signBlockNumber,
      responseJson: responseJson,
    }),

};

export function registrationError(error:unknown): string {
  const message=sanitizeError(error instanceof Error ? error.message : error).replace(/^登记已拒绝：|^submit_register_offbank task failed:\s*/, '');
  if(message.includes('Inability to pay some fees'))return '发起人余额不足，无法支付链上交易费';
  if(message.includes('Transaction is outdated'))return '交易序号已过期，请重新签署';
  if(message.includes('Transaction has a bad signature'))return '交易签名无效，请重新签署';
  if(message.includes('Transaction will be valid in the future'))return '交易序号尚未生效，请稍后重试';
  if(message.includes('Transaction would exhaust the block limits'))return '交易超过区块资源上限';
  if(message.includes('RPC 返回错误'))return '节点拒绝提交登记交易';
  if(message.includes('交易待确认，请按原哈希查询'))return '登记最终性尚未确认';
  return message;
}

export class OffbankFailure extends Error {}
// 提交回执只提供原哈希。最终成功必须匹配同一交易的业务事件。
export async function waitOffbank(hash:string,cursor:number,expected:Result['state'][]) {
  for(let i=0;i<60;i++){
    const result=await offbankApi.result(hash,cursor);
    if(result.state==='failed')throw new OffbankFailure(result.reason||'交易执行失败');
    if(result.state!=='pending'){
      if(!result.state||!expected.includes(result.state))throw new Error('最终事件与操作不符');
      return result;
    }
    cursor=result.cursor;
    await new Promise(resolve=>setTimeout(resolve,3000));
  }
  throw new Error('交易待确认，请按原哈希查询');
}
