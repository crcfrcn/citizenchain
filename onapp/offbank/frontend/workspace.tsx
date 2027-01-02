// 经营端只访问当前 HTTPS 来源。CID 和登录钱包由服务端会话决定。
import React,{useEffect,useRef,useState} from 'react';
import {createRoot} from 'react-dom/client';
import {LoginPage,LoginView} from '../../../node/frontend/on/login';
import {SigningExchange} from '../../../node/frontend/on/qr';
import leftArrow from '../../../assets/icons/left.svg?url';
import rightArrow from '../../../assets/icons/right.svg?url';

const pages={overview:'经营概览',accounts:'用户账户',entries:'资金流水',settlements:'批量结算',audit:'资金对账',payment:'管理员出款'};
type Page=keyof typeof pages;
type Row={id:string;recipient:string;amount:string;fee:string;remark:string;signed:number;required:number;canSign:boolean};
type Funds={balance:string;capital:string;liability:string;available:string;count:string;cursor:string|null;rows:Row[]};
type Overview={cid:string;person:string;canPay:boolean;funds:Funds};
type Report={columns:string[];rows:string[][];cursor:string|null;height:string;matched:boolean};
type Input={id:string|null;amount:string;recipient:string;remark:string};
type Quote={fee:string;after:string;capital:string};
type Scan={requestId:string;requestJson:string;expectedPayloadHash:string;signNonce:number;signBlockNumber:number};
export function fen(raw:string){
  if(!/^(0|[1-9][0-9]{0,36})([.][0-9]{1,2})?$/.test(raw))throw Error('请填写精确到分的金额');
  const [whole,part='']=raw.split('.');
  const value=BigInt(whole)*100n+BigInt(part.padEnd(2,'0'));
  if(value<=0n)throw Error('金额必须大于零');
  return value.toString();
}
export function yuan(raw:string){
  const n=BigInt(raw);
  return (n<0n?'-':'')+(n<0n?-n:n).toString().padStart(3,'0').replace(/(..)$/,'.$1');
}
export function visible(canPay:boolean){return (Object.keys(pages) as Page[]).filter(p=>canPay||p!=='payment')}
async function post<T>(action:string,data:object={}):Promise<T>{
  const r=await fetch('/api/onapp/offbank/'+action,{method:'POST',credentials:'same-origin',redirect:'error',
    headers:{'content-type':'application/json'},cache:'no-store',body:JSON.stringify(data)});
  if([401,403].includes(r.status))location.replace('/login');
  const out=await r.json();
  if(!r.ok||out.code!==0)throw Error(out.message||'操作未完成');
  return out.data;
}

export function Payments({overview,refresh}:{overview:Overview;refresh:()=>void}){
  const [amount,setAmount]=useState(''),[recipient,setRecipient]=useState(''),[remark,setRemark]=useState('');
  const [proposal,setProposal]=useState<{input:Input;quote:Quote}>(),[qr,setQr]=useState<Scan>();
  const [message,setMessage]=useState(''),[busy,setBusy]=useState(false);
  const lock=useRef(false);
  const [unknown,setUnknown]=useState(false);
  const [receipt,setReceipt]=useState<{txHash:string;cursor:number}>();
  async function act(run:()=>Promise<void>){
    if(lock.current)return;lock.current=true;setBusy(true);setMessage('');
    try{await run()}catch(e){setMessage(e instanceof Error?e.message:'操作未完成')}
    finally{lock.current=false;setBusy(false)}
  }
  function preview(row?:Row){void act(async()=>{
    const input=row?{id:row.id,amount:row.amount,recipient:row.recipient,remark:row.remark}:
        {id:null,recipient:recipient.trim(),amount:fen(amount),remark};
    setProposal({input,quote:await post<Quote>('quote',{input})});
  })}
  async function confirm(){
    if(!proposal)return;
    const {input,quote}=proposal;
    const fresh=await post<Quote>('quote',{input});
    if(fresh.fee!==quote.fee||fresh.after!==quote.after||fresh.capital!==quote.capital){
      setProposal({input,quote:fresh});setMessage('余额或费用已变化，请重新核对');return;
    }
    setQr(await post<Scan>('prepare',{input}));
  }
  function accept(responseJson:string){void act(async()=>{
    if(!qr||!proposal)return;
    const {requestJson,...signed}=qr;
    setQr(undefined);setProposal(undefined);
    try{
      const r=await post<{txHash:string;cursor:number;accepted:boolean}>('submit',{input:proposal.input,signed:{...signed,responseJson}});
      setReceipt({txHash:r.txHash,cursor:r.cursor});setMessage(r.accepted?'签名已提交，等待最终确认':'提交应答未确认，请查询原交易');
    }catch{setUnknown(true);setMessage('提交结果未知，请先核查原交易，切勿重复出款')}
  })}
  function lookup(){void act(async()=>{
    if(!receipt)return;
    const result=await post<{cursor:number;state:string}>('result',receipt);
    if(result.state==='pending'){setReceipt({...receipt,cursor:result.cursor});setMessage('等待最终确认');return}
    setMessage(({requested:'提款已发起，等待联署',signed:'联署已确认',paid:'提款已执行',failed:'交易执行失败'} as Record<string,string>)[result.state]??'请核对原交易');
    setReceipt(undefined);refresh();
  })}
  return <section><h2>管理员出款</h2>
    {message&&<p role="status">{message}</p>}
    {unknown?null:receipt?<><code>{receipt.txHash}</code> <button disabled={busy} onClick={lookup}>查询最终结果</button></>:qr?
    <SigningExchange wire={qr.requestJson} accept={accept}/>:proposal?
    <><p>收款账户　{proposal.input.recipient}</p><p>出款金额　{yuan(proposal.input.amount)} 元</p>
    <p>备注　{proposal.input.remark||"无"}</p><p>手续费　{yuan(proposal.quote.fee)} 元</p><p>出款后余额　{yuan(proposal.quote.after)} 元</p>
    <p>剩余自有资金　{yuan(proposal.quote.capital)} 元</p>
    <button disabled={busy} onClick={()=>void act(confirm)}>确认并扫码签署</button></>:
    <><form onSubmit={event=>{event.preventDefault();preview()}}>
    <label>收款账户<input required value={recipient} onChange={e=>setRecipient(e.target.value)}/></label>
    <label>出款金额（元）<input inputMode="decimal" required value={amount} onChange={e=>setAmount(e.target.value)}/></label>
    <label>备注<input value={remark} onChange={e=>setRemark(e.target.value)}/></label>
    <button disabled={busy}>核对出款</button></form>
    <h3>待联署提款</h3>{overview.funds.rows.length===0&&<p>暂无待联署提款</p>}
    {overview.funds.rows.map(row=><article key={row.id}><code>{row.recipient}</code>
    <p>{yuan(row.amount)} 元　已签 {row.signed} / {row.required}　{row.remark}</p>
    <button disabled={!row.canSign||busy} onClick={()=>preview(row)}>核对并联署</button></article>)}</>}
    {proposal&&<button disabled={busy} onClick={()=>{setQr(undefined);setProposal(undefined)}}>取消</button>}
  </section>
}

function Desk(){
  const [page,setPage]=useState<Page>('overview'),[info,setInfo]=useState<Overview>(),[report,setReport]=useState<Report>();
  const [error,setError]=useState(''),[cursor,setCursor]=useState<string|null>(null),[version,update]=useState(0);
  function refresh(){update(v=>v+1)}
  useEffect(()=>{
    let live=true;setError('');setReport(undefined);
    const load=async()=>{
      const summary=await post<Overview>('overview',{cursor:page==='payment'?cursor:null});
      if(!live)return;
      setInfo(summary);
      if(page==='payment'&&!summary.canPay){setPage('overview');return}
      if(page!=='overview'&&page!=='payment'){
        const table=await post<Report>(page,{cursor});if(live)setReport(table)
      }
    };
    load().catch(e=>{if(live){setInfo(undefined);setError(e.message)}});
    return()=>{live=false};
  },[page,version,cursor]);
  useEffect(()=>{
    // 失去任职、退出或过期后清理当前页，禁止继续显示前一次会话的资金数据。
    const id=setInterval(()=>{void post<Overview>('overview').then(value=>{
      if(!value.canPay&&page==='payment')location.replace('/workbench');
    }).catch(()=>location.replace('/login'))},30000);
    return()=>clearInterval(id);
  },[page]);
  const more=page==='payment'?info?.funds.cursor:report?.cursor;
  return <main className="desk"><style>{styles}</style>
    <header><strong>清算行经营工作台</strong><span>{info?.cid}</span>
    <button onClick={()=>void post('logout').then(()=>location.replace('/login')).catch(e=>setError(e.message))}>退出登录</button></header>
    <nav>{visible(info?.canPay===true).map(p=><button key={p} aria-current={p===page?'page':undefined}
      onClick={()=>{setCursor(null);setPage(p)}}>{pages[p]}</button>)}</nav>
    {error&&<p role="alert">{error}</p>}
    {info&&page==='overview'&&<section><h2>经营概览</h2><div className="totals">{[
      ['清算账户余额',yuan(info.funds.balance)],['全部用户负债',yuan(info.funds.liability)],
      ['自有资金',yuan(info.funds.capital)],['可提款上限（含手续费）',yuan(info.funds.available)],['开户数量',info.funds.count],
    ].map(([name,value])=><article key={name}>{name}<strong>{value}{name==='开户数量'?'':' 元'}</strong></article>)}</div></section>}
    {info?.canPay&&page==='payment'&&<Payments overview={info} refresh={refresh}/>}
    {report&&<section><h2>{pages[page]}</h2><p>最终块 {report.height}　{report.matched?'账本已核对':'账本待核对'}</p>
    <div style={{overflowX:'auto'}}><table><thead><tr>{report.columns.map(c=><th key={c}>{c}</th>)}</tr></thead>
      <tbody>{report.rows.map((row,i)=><tr key={i}>{row.map((value,j)=><td key={j}>{value}</td>)}</tr>)}</tbody></table></div>
    {!report.rows.length&&<p>暂无记录</p>}</section>}
    <footer>
      {cursor&&<button onClick={()=>setCursor(null)}><img src={leftArrow} width={12} height={12} alt="" aria-hidden="true" style={{verticalAlign:'middle',marginInlineEnd:6}}/>首页</button>}
      {more&&<button onClick={()=>setCursor(more)}>下一页<img src={rightArrow} width={16} height={16} alt="" aria-hidden="true" style={{verticalAlign:'middle',marginInlineStart:6}}/></button>}
    {page!=='payment'&&<button onClick={refresh}>刷新</button>}</footer>
  </main>
}
const styles=`
body{background:#f2f6f5;color:#172f32;font:15px system-ui,sans-serif}.desk{max-width:1240px;margin:auto;padding:24px}
.desk header,.desk nav,.desk footer{display:flex;align-items:center;gap:12px;flex-wrap:wrap}
.desk header{padding:22px;background:#103b3d;color:white;border-radius:14px}.desk header strong{font-size:20px;margin-right:auto}
.desk nav,.desk footer{padding:18px 0}.desk button{cursor:pointer;color:#124b48;background:white;border:1px solid #bfd4ce;border-radius:8px;padding:10px 16px}
.desk button[aria-current],.desk form button{background:#087366;color:white}.desk button:disabled{opacity:.48;cursor:default}
.desk section{padding:24px;border-radius:14px;background:white;overflow-wrap:anywhere}.desk h2{margin-top:0}
.desk .totals{display:grid;grid-template-columns:repeat(auto-fit,minmax(215px,1fr));gap:16px}
.desk article{background:#f3f8f6;padding:20px;border-radius:12px;margin-bottom:8px}.desk article strong{display:block;font-size:24px;margin-top:14px}
.desk table{width:100%;border-collapse:collapse;text-align:left}.desk td,.desk th{padding:12px;border-bottom:1px solid #e4ece9;min-width:110px}
.desk form label{display:block;max-width:650px}.desk form input{display:block;margin:6px 0 16px;border:1px solid #afc7bf;border-radius:6px;width:100%;box-sizing:border-box;padding:10px}
.desk code{overflow-wrap:anywhere}.desk [role=alert]{color:#a33021}`;
export function OffbankApplication(){
  if(location.origin!=='https://offbank.crcfrcn.com')return <p>工作台地址无效</p>;
  return location.pathname==='/workbench'?<Desk/>:<LoginPage title="清算行经营工作台">
    <LoginView onMerchantLogin={path=>{if(path==='/workbench')location.replace(path)}}/>
  </LoginPage>;
}
const root=document.getElementById('root');
if(root)createRoot(root).render(<OffbankApplication/>);

