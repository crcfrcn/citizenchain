// 跨链页面使用字符串金额及链上资产身份。 / Exchange views use string amounts and on-chain asset identities.
export type Asset = {origin:string;id:number|null;country:string;symbol:string;decimals:number;balance:string};
// 仅省略界面符号的国家后缀；链上发行身份与请求值保持原样。 / Omit the display-only country suffix while retaining the asset origin and request values.
export function currencySymbol(asset:Asset):string {
  const suffix=`.${asset.country}`;
  return asset.symbol.endsWith(suffix)?asset.symbol.slice(0,-suffix.length):asset.symbol;
}
export type Peer = {genesis:string;country:string};
export type ChainState = {genesis:string;country:string;assets:Asset[];peers:Peer[];timestamp:number};
export type Operation = {kind:'transfer';destination:string;issuer:string;recipient:string;amount:string;expiresAt:number}
  | {kind:'swap';input:number|null;output:number|null;amount:string;limit:string;exactOutput:boolean};
export type Prepared = {genesis:string;account:string;nonce:number;specVersion:number;transactionVersion:number;callHex:string;review:Record<string,unknown>;payloadHex:string;signingMessage:string;fee:string;pqRegistered:boolean};
export type ColdSession = {requestJson:string;requestId:string;expectedPayloadHash:string;callDataHex:string;signNonce:number;signBlockNumber:number};
export type Submission = {txHash:string};
export type Quote = {amountIn:string;amountOut:string;lpFeeParts:number};

// 十进制文本只按资产精度变成整数；禁止Number货币计算。 / Convert decimal text to integer units without floating-point money calculations.
export function units(value:string,decimals:number):string {
  if (!Number.isInteger(decimals)||decimals<0||decimals>18||!/^\d+(?:\.\d+)?$/.test(value)) throw Error('金额或币种精度无效');
  const [whole,fraction='']=value.split('.');
  if(fraction.length>decimals)throw Error(`该资产最多支持${decimals}位小数`);
  const amount=BigInt(whole)*10n**BigInt(decimals)+BigInt((fraction+'0'.repeat(decimals)).slice(0,decimals)||'0');
  if(amount<=0n||amount>2n**128n-1n)throw Error('金额必须大于零且在链上范围内');
  return amount.toString();
}
export function display(value:string,decimals:number):string {
  const amount=BigInt(value),scale=10n**BigInt(decimals);
  if(!decimals)return amount.toString();
  const fraction=(amount%scale).toString().padStart(decimals,'0').replace(/0+$/,'');
  return `${amount/scale}${fraction?'.'+fraction:''}`;
}
