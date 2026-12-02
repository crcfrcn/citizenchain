// 桌面跨链与兑换统一调用exchange包，钱包目录继续复用已有入口。 / Desktop transfer and swap operations use exchange, retaining the shared wallet catalog.
import {invoke} from '../client/tauri';
import type {ChainState,Operation,Prepared,ColdSession,Submission,Result,Quote} from './types';
export const exchangeApi={
  state:(accountId:string)=>invoke<ChainState>('exchange_state',{accountId}),
  quote:(input:number|null,output:number|null,amount:string,exactOutput=false)=>invoke<Quote>('exchange_quote',{input,output,amount,exactOutput}),
  prepare:(accountId:string,operation:Operation)=>invoke<Prepared>('exchange_prepare',{accountId,operation}),
  hot:(request:Prepared,unlockPassword:string)=>invoke<Submission>('exchange_submit_hot',{request,unlockPassword}),
  cold:(request:Prepared)=>invoke<ColdSession>('exchange_cold_request',{request}),
  submitCold:(request:Prepared,session:ColdSession,responseJson:string)=>invoke<Submission>('exchange_submit_cold',{request,requestId:session.requestId,expectedPayloadHash:session.expectedPayloadHash,callDataHex:session.callDataHex,signNonce:session.signNonce,signBlockNumber:session.signBlockNumber,responseJson}),
  result:(txHash:string)=>invoke<Result>('exchange_result',{txHash}),
  status:(urls:string[],source:string,nonce:string)=>invoke<Record<string,unknown>>('exchange_status',{urls,source,nonce}),
};
