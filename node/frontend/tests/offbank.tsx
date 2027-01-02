// 验证清算行端点、登记命令及失败不重放。

import qrFixtures from '../../../crates/protocol/test/qr.json';
import { signingQrLifetimeSeconds } from './setup';
import {useState} from 'react';
import {readFileSync} from 'node:fs';
import {beforeEach, expect, it, vi} from 'vitest';
import {offbankApi} from '../offbank/api';
const mocks=vi.hoisted(()=>({invoke:vi.fn()}));
vi.mock('../client/tauri',()=>({invoke:mocks.invoke,sanitizeError:String}));
const api=offbankApi as unknown as Record<string,(...args:unknown[])=>Promise<unknown>>;
beforeEach(()=>{
  mocks.invoke.mockReset();
  sessionStorage.clear();
  if(!HTMLDialogElement.prototype.showModal){
    Object.defineProperty(HTMLDialogElement.prototype,'showModal',{
      configurable:true,value(this:HTMLDialogElement){this.open=true;},
    });
  }
});
it("testOffbankEndpointConnectivity保留唯一IPC合同且返回真实回执", async () => { const receipt = { receipt: '合成回执' }; mocks.invoke.mockResolvedValueOnce(receipt); await expect(api["testOffbankEndpointConnectivity"](...["test.example",443,"peer","fixture"])).resolves.toBe(receipt); expect(mocks.invoke).toHaveBeenCalledExactlyOnceWith("test_offbank_endpoint_connectivity", {"domain":"test.example","port":443,"expectedPeerId":"peer","offbankCid":"fixture"}); });
const registration={amount:"100000000",nonce:3,expiresAt:600,expected:"00".repeat(32),receipts:[]};
it.each([
 {method:'buildRegisterOffbankRequest',command:'build_register_offbank_request',args:['public','44','ROLE_B','peer','test.example',443,registration],payload:{signerPublicKey:'public',actorCidNumber:'44',actorRoleCode:'ROLE_B',peerId:'peer',rpcDomain:'test.example',rpcPort:443,registration}},
 {method:'submitRegisterOffbank',command:'submit_register_offbank',args:['request','public','hash','44','ROLE_B','peer','test.example',443,registration,3,0,'response'],payload:{requestId:'request',expectedPublicKey:'public',expectedPayloadHash:'hash',actorCidNumber:'44',actorRoleCode:'ROLE_B',peerId:'peer',rpcDomain:'test.example',rpcPort:443,registration,signNonce:3,signBlockNumber:0,responseJson:'response'}},
 {method:'buildUnregisterOffbankRequest',command:'build_unregister_offbank_request',args:['public','44','ROLE_B',registration],payload:{signerPublicKey:'public',actorCidNumber:'44',actorRoleCode:'ROLE_B',registration}},
 {method:'submitUnregisterOffbank',command:'submit_unregister_offbank',args:['request','public','hash','44','ROLE_B',registration,3,0,'response'],payload:{requestId:'request',expectedPublicKey:'public',expectedPayloadHash:'hash',actorCidNumber:'44',actorRoleCode:'ROLE_B',registration,signNonce:3,signBlockNumber:0,responseJson:'response'}},
])('$method把明确所选岗位传至原生构建和提交，不使用默认岗位',async({method,command,args,payload})=>{
 const receipt={receipt:'合成回执'};mocks.invoke.mockResolvedValueOnce(receipt);await expect(api[method](...args)).resolves.toBe(receipt);expect(mocks.invoke).toHaveBeenCalledExactlyOnceWith(command,payload);
});
it('IPC失败保留拒绝状态且不自动重放', async()=>{const failure=new Error('合成失败');mocks.invoke.mockRejectedValueOnce(failure);await expect(api["testOffbankEndpointConnectivity"](...["test.example",443,"peer","fixture"])).rejects.toBe(failure);expect(mocks.invoke).toHaveBeenCalledOnce();});


import {act, fireEvent, render, screen, waitFor, within} from '@testing-library/react';
import {OffbankUnregisterPage, OffbankHttpsRows, validOffbankPort} from '../offbank/node';

it('银行端口允许 HTTPS 默认值和自定义范围', () => {
  for (const port of [443, 1024, 8443, 65535]) expect(validOffbankPort(port)).toBe(true);
  for (const port of [0, 80, 442, 444, 1023, 1024.5, 65536, NaN]) expect(validOffbankPort(port)).toBe(false);
});
vi.mock('../desktop/signing',()=>({
  CitizenSignatureModal:({open,qrValue,onScan}:{open:boolean;qrValue?:string;onScan:(v:string)=>void})=>open&&(
    qrValue ? <button onClick={()=>onScan('fixture-response')}>扫描回执</button> :
      <div>
        <button onClick={()=>onScan('invalid')}>扫描错误码</button>
        {[addressKey,backupKey].map((wallet,index)=><button key={wallet} onClick={()=>onScan(JSON.stringify({
          ...qrFixtures.account_id_code,b:{n:wallet},
        }))}>识别账户码 {index+1}</button>)}
      </div>)
}));

const exitFixture={balance:'99999991',liability:'0',count:'0',
  source:'0x'+'07'.repeat(32),main:'0x'+'02'.repeat(32),exitFee:'100000'};

it('同人同钱包的不同岗位分别选择，换绑失效的授权不出现',async()=>{
 const accountId='0x'+'01'.repeat(32);
 const roles=['LR','SYSTEM_ADINISTRATOR','R3'].map(roleCode=>({roleCode,roleName:roleCode,seats:1,active:true,termRequired:false,permissions:[],assignments:[{personCid:'person',accountId,active:true,effective:true}]}));
 mocks.invoke.mockImplementation(async(command:string)=>{
  if(command==='offbank_result')return {cursor:1};
  if(command==='get_role_access')return roles.map(r=>({cidNumber:'fixture',roleCode:r.roleCode,personCid:'person',accountId:r.roleCode==='R3'?'0x'+'5c'.repeat(32):accountId}));
  if(command==='get_institution_roles')return {cidNumber:'fixture',roles};
 });
 const view=render(<OffbankUnregisterPage cidNumber="fixture" fullName="合成机构" exit={exitFixture} onBack={()=>{}} onSuccess={()=>{}}/>);
 try{
  const select=await screen.findByRole('combobox');
  expect([...select.querySelectorAll('option')].map(x=>x.value)).toEqual(['','person:LR','person:SYSTEM_ADINISTRATOR']);
  fireEvent.change(select,{target:{value:'person:SYSTEM_ADINISTRATOR'}});
  expect((select as HTMLSelectElement).value).toBe('person:SYSTEM_ADINISTRATOR');
 }finally{view.unmount();}
});

it('岗位读取失败明确显示错误且不提供可签名授权',async()=>{
 mocks.invoke.mockImplementation(async(command:string)=>{if(command==='get_institution_roles')throw new Error('岗位读取失败');return [];});
 const view=render(<OffbankUnregisterPage cidNumber="fixture" fullName="合成机构" exit={exitFixture} onBack={()=>{}} onSuccess={()=>{}}/>);
 try{
  await waitFor(()=>expect(screen.getByText('Error: 岗位读取失败')).toBeTruthy());
  expect((screen.getByRole('button',{name:'发起联署'}) as HTMLButtonElement).disabled).toBe(true);
 }finally{view.unmount();}
});


it('注销复用机构联署，全部余额低于注册额也可同笔转入主账户，禁止二次提款',async()=>{
 const accountId='0x'+'01'.repeat(32);
 const roles=['LR','SYSTEM_ADINISTRATOR','ACCOUNT_ADMINISTRATOR'].map((roleCode,i)=>({
   roleCode,roleName:roleCode,seats:1,active:true,termRequired:false,permissions:[],
   assignments:[{personCid:'person'+i,accountId,active:true,effective:true}]}));
 const funds=exitFixture;
 const qr={requestId:'exit',requestJson:JSON.stringify({i:'exit',e:Math.floor(Date.now()/1000)+signingQrLifetimeSeconds}),expectedPayloadHash:'hash',signNonce:7,signBlockNumber:0};
 mocks.invoke.mockImplementation(async(cmd:string,args)=>{
   if(cmd==='get_role_access')return [{cidNumber:'fixture',roleCode:'LR',personCid:'person0',accountId}];
   if(cmd==='get_institution_roles')return {cidNumber:'fixture',roles};
   if(cmd==='offbank_approval')return {draft:args.registration??{...registration,amount:funds.balance},ready:args.registration?.receipts.length===2,reserve:'07'.repeat(32),fee:'100000',qr};
   if(cmd==='build_unregister_offbank_request')return qr;
   if(cmd==='submit_unregister_offbank')return {txHash:'exit-hash'};
   if(cmd==='offbank_result')return {cursor:2,state:args.txHash?'closed':undefined};
   throw Error('非预期调用 '+cmd);
 });
 const view=render(<OffbankUnregisterPage cidNumber="fixture" fullName="合成机构" exit={funds} onBack={()=>{}} onSuccess={()=>{}}/>);
 try {
   expect(screen.queryByText('注册注资（元）')).toBeNull();
   expect(screen.queryByText('运行连通性自测')).toBeNull();
   const begin=await screen.findByRole('button',{name:'发起联署'});
   await waitFor(()=>expect((begin as HTMLButtonElement).disabled).toBe(false));
   fireEvent.click(begin);
   fireEvent.click(await screen.findByRole('button',{name:'扫描回执'}));
   expect(await screen.findByRole('button',{name:/联署 SYSTEM_ADINISTRATOR/})).toBeTruthy();
   expect(screen.queryByText(/联署 ACCOUNT_ADMINISTRATOR/)).toBeNull();
   fireEvent.click(screen.getByRole('button',{name:/联署 SYSTEM_ADINISTRATOR/}));
   fireEvent.click(await screen.findByRole('button',{name:'扫描回执'}));
   fireEvent.click(await screen.findByRole('button',{name:'扫码签名并提交'}));
   fireEvent.click(await screen.findByRole('button',{name:'扫描回执'}));
   await screen.findByText('注销完成，余额已转入机构主账户');
   expect(mocks.invoke).toHaveBeenCalledWith('offbank_approval',expect.objectContaining({exit:true,amount:funds.balance}));
   expect(mocks.invoke.mock.calls.filter(([cmd])=>cmd==='submit_unregister_offbank')).toHaveLength(1);
   expect(mocks.invoke.mock.calls.some(([cmd])=>['offbank_payment','query_local_peer_id',
     'test_offbank_endpoint_connectivity','build_register_offbank_request','submit_register_offbank'].includes(cmd))).toBe(false);
 }finally{view.unmount();}
});

it('端点更新只按原交易哈希核对，失败或错误事件不能确认成功', async()=>{
 const {waitOffbank}=await import('../offbank/api');
 mocks.invoke.mockResolvedValueOnce({state:'failed',cursor:4}).mockResolvedValueOnce({state:'closed',cursor:5});
 await expect(waitOffbank('original',3,['updated'])).rejects.toThrow('交易执行失败');
 await expect(waitOffbank('original',4,['updated'])).rejects.toThrow('最终事件与操作不符');
 expect(mocks.invoke.mock.calls.every(([cmd,args])=>cmd==='offbank_result'&&args.txHash==='original')).toBe(true);
});


import {OffbankInstitutionDetailPage} from '../offbank/detail';
import {OffbankSettings} from '../offbank/settings';
import { DesktopReadContext, DesktopReads } from '../institution/council';
import { FIRST_PROPOSAL_CURSOR } from '../proposal/types';
// 机构详情夹具包含三种协议账户，金额与任职资料可按场景覆盖。
const accountFixture = {
  mainAccountInfo:{accountName:'主账户',accountId:'0x'+'01'.repeat(32),balanceFen:'200'},
  payAccountInfo:{accountName:'公民付账户',accountId:'0x'+'02'.repeat(32),balanceFen:'300'},
  otherAccounts:[{accountName:'清算账户',accountId:'0x'+'03'.repeat(32),balanceFen:'600'}],
};

it.each([['300','3.00'],['0','0.00']])('公民付余额 %s 分显示 %s 元，清算账户固定第三行',async(balanceFen,displayBalance)=>{
  mocks.invoke.mockImplementation(async(command:string)=>{
    if(command==='fetch_offbank_institution_detail')return {
      fullName:'测试行',cidNumber:'fixture',roles:[],...accountFixture,
      payAccountInfo:{...accountFixture.payAccountInfo,balanceFen},
      otherAccounts:[{accountName:'自定义账户',accountId:'0x'+'04'.repeat(32),balanceFen:'999'},
        ...accountFixture.otherAccounts],
    };
    if(command==='fetch_offbank_institution_proposals')return {items:[],hasMore:false};
    throw Error(command);
  });
  render(<OffbankInstitutionDetailPage cidNumber="fixture" onBack={()=>{}} onOpenAssignments={()=>{}} onSettings={()=>{}}/>);
  const rows=within(await screen.findByRole('table')).getAllByRole('row');
  expect(rows).toHaveLength(4);
  const [,mainRow,payRow,clearingRow]=rows;
  expect(within(mainRow).getByRole('rowheader').textContent).toBe('主账户');
  expect(within(payRow).getByRole('rowheader').textContent).toBe('公民付账户');
  expect(within(payRow).getAllByRole('cell').map(cell=>cell.textContent)).toEqual([
    accountIdToCc58(accountFixture.payAccountInfo.accountId),displayBalance,
  ]);
  expect(within(clearingRow).getByRole('rowheader').textContent).toBe('清算账户');
  expect(within(clearingRow).getAllByRole('cell').map(cell=>cell.textContent)).toEqual([
    accountIdToCc58(accountFixture.otherAccounts[0].accountId),'6.00',
  ]);
  expect(screen.queryByText(/其他账户列表|自定义账户|清算行操作|打开经营工作台|—/)).toBeNull();
  expect(screen.queryByRole('button',{name:'注销清算行'})).toBeNull();
});

it.each(['公民付账户','清算账户'])('缺少%s时明确报错，首页不渲染不完整的账户列表',async(name)=>{
  mocks.invoke.mockImplementation(async(command:string)=>{
    if(command==='fetch_offbank_institution_detail'){
      if(name==='公民付账户')throw Error('机构缺少公民付账户');
      return {fullName:'测试行',cidNumber:'fixture',roles:[],...accountFixture,otherAccounts:[]};
    }
    if(command==='fetch_offbank_institution_proposals')return {items:[],hasMore:false};
    throw Error(command);
  });
  render(<OffbankInstitutionDetailPage cidNumber="fixture" onBack={()=>{}} onOpenAssignments={()=>{}} onSettings={()=>{}}/>);
  expect((await screen.findByRole('alert')).textContent).toContain('机构缺少'+name);
  expect(screen.queryByRole('table')).toBeNull();
});

it('清算行从最新提案开始翻页，到期后隐藏缓存记录并保留公投', async () => {
  const reads = new DesktopReads();
  const expired = { proposalId: '2', displayId: '2026000002', kindLabel: '内部投票',
    statusLabel: '已执行', summary: '执行完成', announcementEnd: 21703 };
  const civic = { proposalId: '0', displayId: '2026000000', kindLabel: '联合投票',
    statusLabel: '已移交公投', summary: '公投' };
  let firstPageReads = 0;
  let moreReads = 0;
  mocks.invoke.mockImplementation(async (command: string, args) => {
    if (command === 'fetch_offbank_institution_detail') return {
      fullName: '测试行', cidNumber: 'fixture', roles: [], threshold: 2,
      ...accountFixture,
    };
    if (command === 'fetch_offbank_institution_proposals') {
      if (args.startId === '0') {
        if (++moreReads === 1) throw new Error('合成翻页失败');
        return {items: [civic], hasMore: false, nextStartId: null};
      }
      return {items: ++firstPageReads === 1 ? [expired] : [civic], hasMore: firstPageReads === 1,
        nextStartId: firstPageReads === 1 ? '0' : null};
    }
    if (command === 'query_offbank_node_info') return null;
    throw new Error(command);
  });
  const page = (height: number) => <DesktopReadContext.Provider value={{reads, height}}>
    <OffbankInstitutionDetailPage cidNumber="fixture" onBack={() => {}}
      onOpenAssignments={() => {}} onSettings={() => {}} />
  </DesktopReadContext.Provider>;
  const view = render(page(21702));
  try {
    expect(await screen.findByText(expired.displayId)).toBeTruthy();
    expect(mocks.invoke).toHaveBeenCalledWith('fetch_offbank_institution_proposals', {
      cidNumber: 'fixture', startId: FIRST_PROPOSAL_CURSOR, pageSize: 10,
    });
    fireEvent.click(screen.getByRole('button', {name: '加载更多'}));
    expect(await screen.findByText(/合成翻页失败/)).toBeTruthy();
    fireEvent.click(await screen.findByRole('button', {name: '加载更多'}));
    expect(await screen.findByText(civic.displayId)).toBeTruthy();
    expect(moreReads).toBe(2);
    view.rerender(page(21703));
    expect(screen.queryByText(expired.displayId)).toBeNull();
    expect(await screen.findByText(civic.displayId)).toBeTruthy();
  } finally {
    view.unmount();
  }
});

const httpsStatus={domain:'offbank.example',port:443,listen:'127.0.0.1:8443',
  enabled:true,keychain:false,trusted:true,client:true,running:true,funds:true,
  certificatePresent:true,privateKeyPresent:true};
function HttpsTable({port=443,registeredAt=1}:{port?:number;registeredAt?:number}={}){
  const [busy,setBusy]=useState(false);
  return <table><tbody><OffbankHttpsRows cid="fixture" domain="offbank.example" port={port}
    peerId="peer" registeredAt={registeredAt} busy={busy} onBusyChange={setBusy}/></tbody></table>;
}
function selectCredential(label:string,fileName:string){
  const file=new File(['合成文件'],fileName);
  Object.defineProperty(file,'text',{value:async()=>fileName});
  fireEvent.change(screen.getByLabelText(label),{target:{files:[file]}});
}

it('设置显示三列，不渲染旧按钮，注销入口在配置表外并核对负债',async()=>{
  const accountId='0x'+'01'.repeat(32);
  const roles=[{roleCode:'LR',roleName:'法定代表人',active:true,seats:1,permissions:[],
    assignments:[{personCid:'person',accountId,effective:true,active:true}]}];
  mocks.invoke.mockImplementation(async(command:string)=>{
    if(command==='query_offbank_node_info')return {rpcDomain:'offbank.example',rpcPort:443,peerId:'peer'};
    if(command==='fetch_offbank_institution_detail')return {fullName:'测试行',cidNumber:'fixture',roles,...accountFixture};
    if(command==='get_role_access')return [{roleCode:'LR',personCid:'person',accountId}];
    if(command==='offbank_https_status')return httpsStatus;
    if(command==='offbank_exit_snapshot')return {...exitFixture,liability:'1'};
    throw Error(command);
  });
  render(<OffbankSettings cid="fixture" onBack={()=>{}} onDeregistered={()=>{}}/>);
  const table=await screen.findByRole('table',{name:'节点配置'});
  expect(within(table).getAllByRole('columnheader').map(cell=>cell.textContent)).toEqual(['名称','值','操作']);
  expect(within(table).getByText('offbank.example:443')).toBeTruthy();
  expect(await within(table).findAllByText('已上传')).toHaveLength(2);
  const modify=within(table).getByRole<HTMLButtonElement>('button',{name:'修改'});
  expect(modify.disabled).toBe(false);
  expect(mocks.invoke.mock.calls.some(([command])=>command==='test_offbank_endpoint_connectivity')).toBe(false);
  expect(screen.queryByText(/保存 HTTPS|刷新 HTTPS|停止 HTTPS|重新加载证书|导入客户端 CA/)).toBeNull();
  const exit=await screen.findByRole('button',{name:/注销清算行|reviewDeregisterOffbank/});
  expect(table.contains(exit)).toBe(false);
  fireEvent.click(exit);
  expect(await screen.findByText(/仍有开户或用户负债/)).toBeTruthy();
  expect(screen.queryByRole('button',{name:'发起联署'})).toBeNull();
});

it.each([
  {mode:'法定代表人参与',state:'updated'},
  {mode:'全体系统管理员',state:'updated'},
  {mode:'法定代表人参与',state:'failed'},
])('未激活也能从同款弹窗修改端点（$mode，$state）',async({mode,state})=>{
  const allAdmins=mode==='全体系统管理员';
  const cidNumber='fixture';
  const node={cidNumber,rpcDomain:'old.example',rpcPort:443,peerId:'fixture-peer',registeredAt:10};
  const candidate={
    cidNumber,fullName:'示例股份公司',walletKey:addressKey,
    seats:[
      {role:'LR',person:'representative',mine:!allAdmins,bound:true,representative:true},
      {role:'SYSTEM_ADINISTRATOR',person:'admin-a',mine:allAdmins,bound:true,representative:false},
      {role:'SYSTEM_ADINISTRATOR',person:'admin-b',mine:false,bound:true,representative:false},
    ],
  };
  const expiresAt=Math.floor(Date.now()/1000)+signingQrLifetimeSeconds;
  const qr={requestId:'update',requestJson:JSON.stringify({e:expiresAt}),expectedPayloadHash:'hash',signNonce:3,signBlockNumber:1};
  let finish:(value:unknown)=>void=()=>{};
  const nextStatus=new Promise(resolve=>{finish=resolve;});
  let submitted=false;
  let applied=false;
  const live=()=>({...httpsStatus,domain:applied?'new.example':'old.example',port:applied?9443:443});
  mocks.invoke.mockImplementation(async(command:string,args)=>{
    switch(command){
      case 'query_offbank_node_info':return applied?{...node,rpcDomain:'new.example',rpcPort:9443}:node;
      case 'fetch_offbank_institution_detail':return {fullName:'测试行',cidNumber,roles:[],...accountFixture};
      case 'get_role_access':return [];
      case 'query_local_peer_id':return node.peerId;
      case 'offbank_https_status':return submitted?nextStatus:live();
      case 'quote_offbank_registration':return '100000';
      case 'find_offbank_registration_candidates':return args.offbankCid===cidNumber?[candidate]:[];
      case 'configure_offbank_https':return {...httpsStatus,running:true};
      case 'test_offbank_endpoint_connectivity':return {allOk:true,checks:[]};
      case 'offbank_approval':{
        const draft=args.registration??{update:true,amount:'0',expected:'fixture',expiresAt,nonce:3,receipts:[]};
        return {draft,qr:args.role?qr:null,ready:draft.receipts.length===2};
      }
      case 'build_register_offbank_request':return qr;
      case 'verify_offbank_registration_signature':return 'update-hash';
      case 'submit_register_offbank':submitted=true;return {txHash:'update-hash'};
      default:throw Error(command);
    }
  });
  render(<OffbankSettings cid={cidNumber} onBack={()=>{}} onDeregistered={()=>{}}/>);
  await screen.findByText('old.example:443');
  const modify=screen.getByRole<HTMLButtonElement>('button',{name:'修改'});
  expect(modify.disabled).toBe(false);
  fireEvent.click(modify);
  const dialog=await screen.findByRole('dialog',{name:'修改清算行'});
  expect((within(dialog).getByLabelText('域名') as HTMLInputElement).value).toBe('old.example');
  expect((within(dialog).getByLabelText('注册资本（元）') as HTMLInputElement).readOnly).toBe(true);
  fireEvent.click(within(dialog).getByRole('button',{name:'扫码填入'}));
  fireEvent.click(await screen.findByText('模拟扫描账户'));
  await within(dialog).findByText('示例股份公司');
  if(allAdmins)fireEvent.change(within(dialog).getByLabelText('签名模式'),{target:{value:'admins'}});
  expect(mocks.invoke).toHaveBeenCalledWith('find_offbank_registration_candidates',{wallet:addressKey,offbankCid:cidNumber});
  fireEvent.change(within(dialog).getByLabelText('域名'),{target:{value:'new.example'}});
  fireEvent.change(within(dialog).getByLabelText('端口'),{target:{value:'9443'}});
  fireEvent.click(within(dialog).getByRole('button',{name:'连通测试'}));
  await within(dialog).findByText('已通过');
  expect(mocks.invoke).toHaveBeenCalledWith('test_offbank_endpoint_connectivity',{
    domain:'new.example',port:9443,expectedPeerId:node.peerId,offbankCid:cidNumber,
  });
  const confirm=within(dialog).getByRole<HTMLButtonElement>('button',{name:'确认'});
  const signing=within(dialog).getByRole('region',{name:'签名'});
  expect(confirm.disabled).toBe(true);
  for(const index of [0,1]){
    fireEvent.click(within(signing).getAllByRole('button',{name:'签名'})[0]);
    fireEvent.click(await screen.findByText('识别账户码 '+(index+1)));
    fireEvent.click(await screen.findByText('扫描回执'));
    await waitFor(()=>expect(within(signing).getAllByText('已签名')).toHaveLength(index+1));
  }
  expect(confirm.disabled).toBe(false);
  fireEvent.click(confirm);
  fireEvent.click(await screen.findByText('扫描回执'));
  await within(dialog).findByText('等待链上最终性');
  expect(screen.getByText('old.example:443')).toBeTruthy();
  expect(mocks.invoke).toHaveBeenCalledWith('submit_register_offbank',expect.objectContaining({
    rpcDomain:'new.example',rpcPort:9443,registration:expect.objectContaining({
      amount:'0',update:true,receipts:expect.arrayContaining([
        expect.objectContaining({role:allAdmins?'SYSTEM_ADINISTRATOR':'LR'}),
      ]),
    }),
  }));
  applied=state==='updated';
  finish({...live(),update:{txHash:'update-hash',state:applied?'applied':'failed',
    reason:applied?undefined:'端点联署已过期'}});
  if(applied){
    await screen.findByText('new.example:9443');
    expect(screen.queryByRole('dialog',{name:'修改清算行'})).toBeNull();
  }else{
    await within(dialog).findByText('端点联署已过期');
    expect(screen.getByText('old.example:443')).toBeTruthy();
    expect(screen.queryByText('new.example:9443')).toBeNull();
    expect(confirm.disabled).toBe(true);
    fireEvent.click(within(dialog).getByRole('button',{name:'取消'}));
    expect(screen.queryByRole('dialog',{name:'修改清算行'})).toBeNull();
  }
  const tlsActions=mocks.invoke.mock.calls.filter(([name])=>name==='configure_offbank_https')
    .map(([,args])=>args.settings.action);
  expect(tlsActions).toEqual(['preview']);
  expect(sessionStorage.getItem('gmb-offbank-pending-endpoint')).toBeNull();
});

it.each(['old.example',''])('重新进入设置从节点恢复待接管状态（原端点 %s）',async(oldDomain)=>{
  const cidNumber='fixture';
  const node={cidNumber,rpcDomain:'new.example',rpcPort:9443,peerId:'fixture-peer',registeredAt:10};
  let applied=false;
  mocks.invoke.mockImplementation(async(command:string)=>{
    switch(command){
      case 'query_offbank_node_info':return node;
      case 'fetch_offbank_institution_detail':return {fullName:'测试行',cidNumber,roles:[],...accountFixture};
      case 'get_role_access':return [];
      case 'offbank_https_status':return {...httpsStatus,domain:applied?'new.example':oldDomain,port:applied?9443:443,
        update:{txHash:'update-hash',state:applied?'applied':'applying'}};
      default:throw Error(command);
    }
  });
  const first=render(<OffbankSettings cid={cidNumber} onBack={()=>{}} onDeregistered={()=>{}}/>);
  await screen.findByText('待接管');
  expect(screen.getByText(oldDomain?'old.example:443':'未启用')).toBeTruthy();
  expect(screen.queryByText('new.example:9443')).toBeNull();
  expect(screen.getByRole<HTMLButtonElement>('button',{name:'修改'}).disabled).toBe(true);
  first.unmount();
  applied=true;
  render(<OffbankSettings cid={cidNumber} onBack={()=>{}} onDeregistered={()=>{}}/>);
  await screen.findByText('new.example:9443');
  expect(screen.queryByText('待接管')).toBeNull();
  expect(screen.getByRole<HTMLButtonElement>('button',{name:'修改'}).disabled).toBe(false);
});

it('首次上传配对后才请求原生导入，取消选择不产生操作',async()=>{
  const missing={...httpsStatus,certificatePresent:false,privateKeyPresent:false,running:false};
  mocks.invoke.mockResolvedValueOnce(missing).mockResolvedValueOnce(httpsStatus);
  render(<HttpsTable/>);
  expect(await screen.findAllByText('未上传')).toHaveLength(2);
  fireEvent.change(screen.getByLabelText('选择证书文件'),{target:{files:[]}});
  expect(mocks.invoke).toHaveBeenCalledOnce();
  selectCredential('选择证书文件','fixture.pem');
  expect(screen.getByText('请选择对应的私钥')).toBeTruthy();
  expect(mocks.invoke).toHaveBeenCalledOnce();
  selectCredential('选择私钥文件','fixture.key');
  expect(await screen.findAllByText('已上传')).toHaveLength(2);
  expect(mocks.invoke).toHaveBeenLastCalledWith('configure_offbank_https',{settings:{
    cid:'fixture',domain:'offbank.example',port:443,listen:'127.0.0.1:8443',enabled:true,
    action:'register',certificate:'fixture.pem',privateKey:'fixture.key',
  }});
});

it('换载失败维持设备的上传状态，连通测试只探测已登记端点',async()=>{
  mocks.invoke.mockResolvedValueOnce(httpsStatus).mockRejectedValueOnce(new Error('证书不匹配'))
    .mockResolvedValueOnce({allOk:false,checks:[{label:'端点',ok:false,detail:'无法连通'}]})
    .mockResolvedValueOnce({allOk:true,checks:[]});
  render(<HttpsTable/>);
  expect(await screen.findAllByText('已上传')).toHaveLength(2);
  selectCredential('选择证书文件','mismatch.pem');
  expect(await screen.findByText(/证书不匹配/)).toBeTruthy();
  expect(screen.getAllByText('已上传')).toHaveLength(2);
  expect(screen.getByRole('status').textContent).toBe('未测试');
  fireEvent.click(screen.getByRole('button',{name:'连通测试'}));
  expect(await screen.findByText('未连通')).toBeTruthy();
  fireEvent.click(screen.getByRole('button',{name:'连通测试'}));
  expect(await screen.findByText('已测试')).toBeTruthy();
  expect(mocks.invoke).toHaveBeenLastCalledWith('test_offbank_endpoint_connectivity',{
    domain:'offbank.example',port:443,expectedPeerId:'peer',offbankCid:'fixture',
  });
  expect(mocks.invoke.mock.calls.map(([method])=>method)).toEqual([
    'offbank_https_status','configure_offbank_https','test_offbank_endpoint_connectivity','test_offbank_endpoint_connectivity',
  ]);
});

it('按登记端点记住实测结果，重进页面和重复点击共用进行中的请求',async()=>{
  let finish!:(value:{allOk:boolean;checks:{label:string;ok:boolean}[]})=>void;
  const initial=new Promise(resolve=>{finish=resolve;});
  const probe=vi.fn().mockReturnValueOnce(initial)
    .mockRejectedValueOnce(new Error('本机调用中断'))
    .mockResolvedValueOnce({allOk:false,checks:[{label:'HTTPS 探测',ok:false}]})
    .mockResolvedValueOnce({allOk:true,checks:[]});
  mocks.invoke.mockImplementation(async (command:string)=>{
    if(command==='offbank_https_status')return httpsStatus;
    if(command==='test_offbank_endpoint_connectivity')return probe();
    if(command==='configure_offbank_https')return httpsStatus;
    throw Error(command);
  });
  let view=render(<HttpsTable registeredAt={40}/>);
  function testButton(){return screen.getByRole<HTMLButtonElement>('button',{name:'连通测试'});}
  fireEvent.click(testButton());
  expect(testButton().disabled).toBe(false);
  fireEvent.click(testButton());
  view.unmount();
  view=render(<HttpsTable registeredAt={40}/>);
  fireEvent.click(testButton());
  expect(probe).toHaveBeenCalledTimes(1);
  await act(async()=>finish({allOk:true,checks:[]}));
  expect(await screen.findByText('已测试')).toBeTruthy();

  view.unmount();
  view=render(<HttpsTable registeredAt={40}/>);
  expect(screen.getByRole('status').textContent).toBe('已测试');
  expect(probe).toHaveBeenCalledTimes(1);
  expect(await screen.findAllByText('已上传')).toHaveLength(2);
  selectCredential('选择证书文件','replacement.pem');
  await waitFor(()=>expect(mocks.invoke).toHaveBeenCalledWith('configure_offbank_https',expect.anything()));
  expect(screen.getByRole('status').textContent).toBe('已测试');
  fireEvent.click(testButton());
  expect(await screen.findByText(/本机调用中断/)).toBeTruthy();
  expect(screen.getByRole('status').textContent).toBe('已测试');
  fireEvent.click(testButton());
  expect(await screen.findByText('未连通')).toBeTruthy();

  view.unmount();
  view=render(<HttpsTable registeredAt={40}/>);
  expect(screen.getByRole('status').textContent).toBe('未连通');
  fireEvent.click(testButton());
  expect(await screen.findByText('已测试')).toBeTruthy();
  view.rerender(<HttpsTable registeredAt={40} port={9443}/>);
  expect(screen.getByRole('status').textContent).toBe('未测试');
  view.rerender(<HttpsTable registeredAt={41}/>);
  expect(screen.getByRole('status').textContent).toBe('未测试');
});

// 单屏登记使用合成钱包、席位和回执，所有链上调用由夹具捕获。
import { OffbankAddPage, matchesRegistrationMode, registrationSeats } from '../offbank/register';
import { accountIdToCc58 } from '../client/cc58';
import { OffbankSection } from '../offbank/page';
const addressKey='0x'+'11'.repeat(32);
const address=accountIdToCc58(addressKey);
const backupKey='0x'+'22'.repeat(32);
const candidate={cidNumber:'demo-one',fullName:'示例股份公司',walletKey:addressKey,seats:[
  {role:'LR',person:'rep',mine:true,bound:true,representative:true},
  {role:'SYSTEM_ADINISTRATOR',person:'admin-a',mine:false,bound:true,representative:false},
  {role:'SYSTEM_ADINISTRATOR',person:'rep',mine:true,bound:true,representative:false},
]};
vi.mock('../desktop/scanner',()=>({
  QrScanner:()=> <span>摄像头扫码</span>,
  AddressScanModal:({onResult}:{onResult:(result:{cc58Address:string})=>void})=>
    <button onClick={()=>onResult({cc58Address:address})}>模拟扫描账户</button>
}));

it('统一签名弹窗打开就保留占位二维码和账户码识别双列',async()=>{
  const {CitizenSignatureModal}=await vi.importActual<typeof import('../desktop/signing')>('../desktop/signing');
  const view=render(<CitizenSignatureModal open title="扫码签名" onScan={vi.fn()} onScanError={vi.fn()} onCancel={vi.fn()}/>);
  try{
    expect(screen.getByText('识别账户码')).toBeTruthy();
    expect(screen.getByText('摄像头扫码')).toBeTruthy();
    expect(screen.queryByText('识别签名')).toBeNull();
    expect(view.container.querySelector('.citizen-signature-qr-box')?.getAttribute('aria-hidden')).toBe('true');
    expect(view.container.querySelectorAll('.citizen-signature-pane')).toHaveLength(2);
  }finally{view.unmount();}
});

it('所选签名模式严格约束人员回执',()=>{
  const receipts=candidate.seats.slice(1).map(({role,person})=>({role,person,requestId:'fixture',response:'fixture'}));
  const admins={...registration,receipts};
  expect(matchesRegistrationMode(registrationSeats(candidate,false),false,admins)).toBe(false);
  expect(matchesRegistrationMode(registrationSeats(candidate,true),true,admins)).toBe(true);
  const representative={...registration,receipts:[{role:'LR',person:'rep',requestId:'r',response:'fixture'},receipts[0]]};
  expect(matchesRegistrationMode(registrationSeats(candidate,false),false,representative)).toBe(true);
  expect(matchesRegistrationMode(registrationSeats(candidate,true),true,representative)).toBe(false);
});

function registrationDialog(onRegistered=vi.fn()){
  const prototype=HTMLDialogElement.prototype;
  const previous=Object.getOwnPropertyDescriptor(prototype,'showModal');
  Object.defineProperty(prototype,'showModal',{configurable:true,value(this:HTMLDialogElement){this.open=true;}});
  const view=render(<OffbankAddPage onClose={()=>{}} onRegistered={onRegistered}/>);
  return {onRegistered, close:()=>{
    view.unmount();
    if(previous)Object.defineProperty(prototype,'showModal',previous);
    else Reflect.deleteProperty(prototype,'showModal');
  }};
}

it('本机未登记时开放添加，取消时保持空页',async()=>{
  const previous=Object.getOwnPropertyDescriptor(HTMLDialogElement.prototype,'showModal');
  Object.defineProperty(HTMLDialogElement.prototype,'showModal',{configurable:true,value(this:HTMLDialogElement){this.open=true;}});
  mocks.invoke.mockImplementation(async(name:string)=>name==='offbank_settings_cid'?null:'');
  const view=render(<OffbankSection/>);
  try {
    const add=await screen.findByRole('button',{name:/添加清算行/});
    fireEvent.click(add);
    const modal=screen.getByRole('dialog',{name:'添加清算行'});
    expect(modal.classList.contains('wallet-manager-modal')).toBe(true);
    expect([...modal.querySelector('header')!.children].map(node=>node.textContent)).toEqual(['取消','添加清算行','确认']);
    expect(modal.querySelector('footer')).toBeNull();
    expect(add.isConnected).toBe(true);
    const domain=within(modal).getByLabelText<HTMLInputElement>('域名');
    fireEvent.change(domain,{target:{value:'fixture.example'}});
    const files=modal.querySelectorAll('input[type=file]');
    expect(files).toHaveLength(2);
    for(const input of files){
      fireEvent(input,new Event('cancel',{bubbles:true}));
      expect(screen.getByRole('dialog',{name:'添加清算行'})).toBe(modal);
      expect(domain.value).toBe('fixture.example');
    }
    fireEvent.click(screen.getByRole('button',{name:'取消'}));
    expect(screen.queryByRole('dialog',{name:'添加清算行'})).toBeNull();
    expect(window.localStorage.getItem('gmb-offbank-known-cids')).toBeNull();
  }finally {
    view.unmount();
    if(previous)Object.defineProperty(HTMLDialogElement.prototype,'showModal',previous);
    else Reflect.deleteProperty(HTMLDialogElement.prototype,'showModal');
  }
});

const inactive={domain:'',port:443,listen:'127.0.0.1:8443',enabled:false,running:false,funds:false,keychain:true,
  trusted:false,client:false,certificatePresent:false,privateKeyPresent:false};
const selfTest={...inactive,domain:'offbanks.crcfrcn.com',enabled:true,running:true,certificatePresent:true,privateKeyPresent:true};

it.each([[false,false],[true,false],[false,true],[true,true]])(
 '登记打开即分别读取证书（%s）和私钥（%s）状态',async(certificatePresent,privateKeyPresent)=>{
  mocks.invoke.mockImplementation(async(name:string)=>{
    if(name==='offbank_https_status')return {...inactive,certificatePresent,privateKeyPresent};
    if(name==='query_local_peer_id')return 'fixture-peer';
    if(name==='quote_offbank_registration')return '100000';
    throw Error(name);
  });
  const view=registrationDialog();
  try{
    const endpoint=screen.getByLabelText('端口').closest('.offbank-registration-endpoint');
    const cert=screen.getByRole<HTMLButtonElement>('button',{name:'上传证书'});
    const key=screen.getByRole<HTMLButtonElement>('button',{name:'上传私钥'});
    expect(endpoint?.nextElementSibling?.children[0]).toBe(cert.parentElement);
    expect(endpoint?.nextElementSibling?.children[1]).toBe(key.parentElement);
    await waitFor(()=>{
      expect(cert.parentElement?.lastElementChild?.textContent).toBe(certificatePresent?'已上传':'未上传');
      expect(key.parentElement?.lastElementChild?.textContent).toBe(privateKeyPresent?'已上传':'未上传');
    });
    expect(cert.disabled||key.disabled).toBe(false);
    expect(screen.queryByRole('button',{name:'保存 HTTPS 身份'})).toBeNull();
    expect(screen.queryByRole('button',{name:'清算行 HTTPS 设置'})).toBeNull();
    expect(endpoint?.nextElementSibling?.querySelector('textarea,input:not([type=file])')).toBeNull();
    expect(screen.getByRole('button',{name:'取消'}).classList.contains('offbank-registration-cancel')).toBe(true);
    expect(screen.getByRole<HTMLButtonElement>('button',{name:'连通测试'}).disabled).toBe(true);
    expect(mocks.invoke).toHaveBeenCalledWith('offbank_https_status',{cid:''});
    expect(mocks.invoke.mock.calls.some(([name])=>name==='configure_offbank_https')).toBe(false);
  }finally{view.close();}
});

it('只在选中机构后用连通测试校验并启动 HTTPS，凭据失败禁止探测和签署',async()=>{
  let fail=true;
  let finishStatus:(status:typeof inactive)=>void=()=>{};
  const initialStatus=new Promise<typeof inactive>(resolve=>{finishStatus=resolve;});
  mocks.invoke.mockImplementation(async(name:string,args:Record<string,unknown>)=>{
    switch(name){
      case 'query_local_peer_id': return 'fixture-peer';
      case 'quote_offbank_registration': return '100000';
      case 'find_offbank_registration_candidates': return [candidate];
      case 'offbank_https_status': return args.cid ? initialStatus : {...inactive,certificatePresent:true};
      case 'configure_offbank_https':
        if(fail)throw Error('私钥与证书不匹配');
        return selfTest;
      case 'test_offbank_endpoint_connectivity': return {allOk:true,checks:[]};
      default: throw Error(name);
    }
  });
  const view=registrationDialog();
  try{
    const key=screen.getByRole('button',{name:'上传私钥'});
    const file=Object.assign(new File(['fixture-private-key'],'origin.key'),{text:async()=> 'fixture-private-key'});
    const input=key.parentElement!.querySelector('input[type=file]')!;
    fireEvent.change(input,{target:{files:[file]}});
    fireEvent.change(input,{target:{files:[]}});
    expect(key.parentElement?.lastElementChild?.textContent).toBe('已上传');

    fireEvent.change(screen.getByLabelText('发起人账户'),{target:{value:address}});
    const probe=screen.getByRole<HTMLButtonElement>('button',{name:'连通测试'});
    await waitFor(()=>expect(probe.disabled).toBe(false));
    fireEvent.click(probe);
    await screen.findByText(/私钥与证书不匹配/);
    expect(screen.getByText('未连通')).toBeTruthy();
    expect(mocks.invoke.mock.calls.some(([name])=>name==='test_offbank_endpoint_connectivity')).toBe(false);
    expect(screen.getAllByRole<HTMLButtonElement>('button',{name:'签名'}).every(button=>button.disabled)).toBe(true);
    expect(key.parentElement?.lastElementChild?.textContent).toBe('已上传');
    fail=false;
    fireEvent.click(probe);
    await screen.findByText('已通过');
    expect(mocks.invoke).toHaveBeenCalledWith('configure_offbank_https',{settings:{
      cid:candidate.cidNumber,domain:'offbanks.crcfrcn.com',port:443,listen:'127.0.0.1:8443',
      enabled:true,action:'register',certificate:undefined,privateKey:'fixture-private-key',
    }});
    await act(async()=>{finishStatus(inactive);});
    expect(screen.getAllByText('已上传')).toHaveLength(2);
    expect(screen.getByText('已通过')).toBeTruthy();
  }finally{view.close();}
});

it.each([0,1,2])('按钱包地址反查时，%i 条结果具有对应选择状态',async count=>{
  mocks.invoke.mockImplementation(async (name:string)=>{
    if(name==='find_offbank_registration_candidates')return [candidate,{...candidate,cidNumber:'demo-two',fullName:'示例第二股份公司'}].slice(0,count);
    if(name==='query_local_peer_id')return 'fixture-peer';
    if(name==='offbank_https_status')return {domain:'',port:443,listen:'127.0.0.1:8443',enabled:false,running:false,funds:false,keychain:true,trusted:false,client:false};
    if(name==='quote_offbank_registration')return '100000';
    throw Error(name);
  });
  const view=registrationDialog();
  try{
    fireEvent.change(screen.getByLabelText('发起人账户'),{target:{value:address}});
    await waitFor(()=>expect(mocks.invoke).toHaveBeenCalledWith('find_offbank_registration_candidates',{wallet:addressKey}));
    if(!count)await screen.findByText('没有可添加的机构');
    else {
      const radios=await screen.findAllByRole('radio');
      expect(radios).toHaveLength(count);
      expect(radios.filter(r=>(r as HTMLInputElement).checked)).toHaveLength(count===1?1:0);
      if(count===2){fireEvent.click(radios[1]);expect((radios[1] as HTMLInputElement).checked).toBe(true);}
    }
    expect((screen.getByRole('button',{name:'确认'}) as HTMLButtonElement).disabled).toBe(true);
  }finally{view.close()}
});

it.each(['registered','failed','payment','uncertain'])('登记联署后确认发起钱包签名和提交，按最终回执处理（%s）',async terminal=>{
  const expiresAt=Math.floor(Date.now()/1000)+120;
  const qr={requestId:'challenge',requestJson:JSON.stringify({e:expiresAt})};
  let finalize:(result:{state:string;cursor:number;reason?:string})=>void=()=>{};
  const finalized=new Promise<{state:string;cursor:number;reason?:string}>(resolve=>{finalize=resolve;});
  mocks.invoke.mockImplementation(async(name:string,args:Record<string,unknown>)=>{
    switch(name){
      case 'query_local_peer_id': return 'fixture-peer';
      case 'offbank_https_status': return {domain:'',port:443,listen:'127.0.0.1:8443',enabled:false,running:false,funds:false,keychain:true,trusted:false,client:false};
      case 'find_offbank_registration_candidates': return [candidate];
      case 'quote_offbank_registration': return args.amount==='200000000'?'200000':'100000';
      case 'configure_offbank_https': return selfTest;
      case 'test_offbank_endpoint_connectivity': return {allOk:true,checks:[]};
      case 'offbank_approval': {
        if(args.role==='LR'&&args.wallet!==addressKey)throw Error('扫码钱包未有效绑定该人员 CID');
        const draft=(args.registration??{amount:args.amount,expected:'fixture',expiresAt,nonce:3,receipts:[]}) as typeof registration;
        return {draft,qr:args.role?qr:null,ready:draft.receipts.length===2};
      }
      case 'build_register_offbank_request': return {...qr,expectedPayloadHash:'payload',signNonce:3,signBlockNumber:0};
      case 'verify_offbank_registration_signature': return 'original-hash';
      case 'offbank_result': return args.txHash?finalized:{cursor:9};
      case 'submit_register_offbank':
        if(terminal==='payment')throw Error('登记已拒绝：RPC 返回错误: {"code":1010,"message":"Invalid Transaction","data":"Inability to pay some fees (e.g. account balance too low)"}');
        if(terminal==='uncertain')throw Error('提交连接已中断');
        return {txHash:'original-hash'};
      default: throw Error(name);
    }
  });
  const view=registrationDialog();
  try{
    await screen.findByText('1,000.00 元');
    expect(screen.getByText('最低注册资本 100 万元 · 注册资本和链上交易费由发起人承担').nextElementSibling?.textContent)
      .toBe('链上交易费 1,000.00 元');
    const operations=screen.getByText('未测试').closest('.offbank-registration-credentials');
    expect([...operations!.querySelectorAll('button')].map(button=>button.textContent))
      .toEqual(['上传证书','上传私钥','连通测试']);
    expect(screen.getByText('未测试').nextElementSibling).toBe(screen.getByRole('button',{name:'连通测试'}));
    const panels=[
      screen.getByLabelText('发起人账户'),
      screen.getByRole('heading',{name:'节点配置'}),
      screen.getByLabelText('签名模式'),
    ].map(control=>control.closest('.offbank-registration-card'));
    expect(panels.every(panel=>panel instanceof HTMLElement)).toBe(true);
    expect(panels[0]?.nextElementSibling).toBe(panels[1]);
    expect(panels[1]?.nextElementSibling).toBe(panels[2]);
    expect(screen.queryByText('本节点P2P地址')).toBeNull();
    expect(screen.queryByText('HTTPS未启动')).toBeNull();
    expect(screen.queryByText('fixture-peer')).toBeNull();
    expect(screen.queryByText('注册资本与签署模式')).toBeNull();
    expect(screen.getByText('节点配置').nextElementSibling)
      .toBe(screen.getByLabelText('域名').closest('.offbank-registration-endpoint'));
    expect(screen.getByLabelText('端口').closest('.offbank-registration-endpoint'))
      .toBe(screen.getByLabelText('域名').closest('.offbank-registration-endpoint'));
    const capital=screen.getByRole('textbox',{name:'注册资本（元）'}) as HTMLInputElement;
    expect(capital.value).toBe('1,000,000');
    fireEvent.change(capital,{target:{value:'2000000.50'}});
    expect(capital.value).toBe('2,000,000.50');
    await waitFor(()=>expect(mocks.invoke).toHaveBeenCalledWith('quote_offbank_registration',{amount:'200000050'}));
    fireEvent.change(capital,{target:{value:'2000000'}});
    await screen.findByText('2,000.00 元');
    expect(capital.value).toBe('2,000,000');
    fireEvent.click(screen.getByRole('button',{name:'扫码填入'}));
    fireEvent.click(await screen.findByText('模拟扫描账户'));
    await screen.findByText('示例股份公司');
    expect((screen.getByLabelText('发起人账户') as HTMLInputElement).value).toBe(address);
    expect(screen.queryByText('发起岗位')).toBeNull();
    fireEvent.click(screen.getByText('连通测试'));
    await screen.findByText('已通过');
    const endpoint=screen.getByLabelText('域名');
    fireEvent.change(endpoint,{target:{value:'changed.example'}});
    expect(screen.getByText('未测试')).toBeTruthy();
    expect((screen.getAllByRole('button',{name:'签名'})[0] as HTMLButtonElement).disabled).toBe(true);
    fireEvent.change(endpoint,{target:{value:'offbanks.crcfrcn.com'}});
    fireEvent.click(screen.getByText('连通测试'));
    await screen.findByText('已通过');
    const signing=screen.getByRole('region',{name:'签名'});
    const mode=screen.getByLabelText('签名模式');
    expect(within(signing).getAllByRole('button',{name:'签名'})).toHaveLength(3);
    const repeated=within(signing).getAllByText('rep');
    expect(repeated).toHaveLength(2);
    expect(repeated[0].closest('.offbank-registration-seat')).not.toBe(repeated[1].closest('.offbank-registration-seat'));
    fireEvent.change(mode,{target:{value:'admins'}});
    expect(within(signing).getAllByRole('button',{name:'签名'})).toHaveLength(2);
    expect(within(signing).queryByText('法定代表人')).toBeNull();
    fireEvent.change(mode,{target:{value:'representative'}});
    for(const index of [0,1]){
      const calls=mocks.invoke.mock.calls.length;
      const wallet=index===0?addressKey:backupKey;
      fireEvent.click(within(signing).getAllByRole('button',{name:'签名'})[index]);
      expect(screen.queryByText('扫描回执')).toBeNull();
      expect(mocks.invoke.mock.calls).toHaveLength(calls);
      if(index===0){
        fireEvent.click(screen.getByText('扫描错误码'));
        await screen.findByRole('alert');
        expect(mocks.invoke.mock.calls).toHaveLength(calls);
        fireEvent.click(screen.getByText('识别账户码 2'));
        await screen.findByText(/扫码钱包未有效绑定/);
        expect(screen.queryByText('扫描回执')).toBeNull();
      }
      fireEvent.click(screen.getByText('识别账户码 '+(index+1)));
      fireEvent.click(await screen.findByText('扫描回执'));
      expect(mocks.invoke).toHaveBeenCalledWith('offbank_approval',expect.objectContaining({wallet}));
      await waitFor(()=>expect(mocks.invoke).toHaveBeenCalledWith('offbank_approval',expect.objectContaining({
        role:null,registration:expect.objectContaining({receipts:expect.arrayContaining([expect.objectContaining({wallet})])}),
      })));
      await waitFor(()=>expect(screen.getAllByText('已签名')).toHaveLength(index+1));
    }
    const confirm=screen.getByRole<HTMLButtonElement>('button',{name:'确认'});
    expect(confirm.disabled).toBe(false);
    expect(screen.queryByText('签署最终交易')).toBeNull();
    fireEvent.click(confirm);
    expect(mocks.invoke.mock.calls.some(([name])=>name==='submit_register_offbank')).toBe(false);
    fireEvent.click(await screen.findByText('扫描回执'));
    if(terminal==='payment'){
      await screen.findByText('发起人余额不足，无法支付链上交易费');
      expect(screen.getByRole<HTMLButtonElement>('button',{name:'取消'}).disabled).toBe(false);
      expect(confirm.disabled).toBe(false);
      expect(mocks.invoke.mock.calls.filter(([name,args])=>name==='offbank_result'&&args.txHash)).toHaveLength(0);
      return;
    }
    await screen.findByText('等待链上最终性');
    expect(screen.queryByText('查询原交易')).toBeNull();
    expect(mocks.invoke).toHaveBeenCalledWith('offbank_result',{txHash:'original-hash',cursor:9});
    expect(mocks.invoke.mock.calls.filter(([name])=>name==='submit_register_offbank')).toHaveLength(1);
    expect(view.onRegistered).not.toHaveBeenCalled();
    finalize({state:terminal==='uncertain'?'registered':terminal,cursor:10,reason:terminal==='failed'?'本机已登记清算行':undefined});
    if(terminal==='registered'||terminal==='uncertain') {
      await waitFor(()=>expect(view.onRegistered).toHaveBeenCalledExactlyOnceWith(candidate.cidNumber));
    } else {
      await screen.findByText('本机已登记清算行');
      expect(view.onRegistered).not.toHaveBeenCalled();
      expect(screen.getByRole<HTMLButtonElement>('button',{name:'取消'}).disabled).toBe(false);
      expect(screen.queryByText('等待链上最终性')).toBeNull();
    }
  }finally{view.close()}
});


it('已登记清算行显示三个岗位的有效人员，人员管理和设置使用统一返回',async()=>{
  const accountId='0x'+'11'.repeat(32);
  const cid='GZ018-SFGF7-000000001-2026';
  const personCid='GZ001-CTZN0-000000001-2026';
  const person={personCid,accountId,familyName:'合成',givenName:'清算人员',termStart:0,termEnd:0,assignmentSource:1,
    assignmentSourceLabel:'任免',assignmentSourceRef:'0x00',active:true,effective:true};
  const roles=['LR','SYSTEM_ADINISTRATOR','ACCOUNT_ADMINISTRATOR','DIRECTOR'].map((roleCode,index)=>({
    roleCode,roleName:['法定代表人','系统管理员','账户管理员','董事'][index],termRequired:false,
    active:true,seats:roleCode==='ACCOUNT_ADMINISTRATOR'?3:1,permissions:[],assignments:roleCode==='ACCOUNT_ADMINISTRATOR'?
      [person,{...person,personCid:'GZ001-CTZN0-000000002-2026',givenName:'已离任',accountId:'0x'+'12'.repeat(32),active:false,effective:false}]:[person],
  }));
  mocks.invoke.mockImplementation(async(name:string)=>{
    if(name==='offbank_settings_cid')return cid;
    if(name==='query_offbank_node_info')return {...selfTest,peerId:'fixture-peer',rpcDomain:selfTest.domain,rpcPort:443};
    if(name==='fetch_offbank_institution_detail')return{cidNumber:cid,fullName:'本机清算行',roles,threshold:2,
      ...accountFixture};
    if(name==='get_role_access')return [];
    if(name==='offbank_https_status')return httpsStatus;
    if(name==='get_account_balances')return {[accountId]:'12345'};
    if(name==='fetch_offbank_institution_proposals')return{items:[],hasMore:false};
    throw Error(name);
  });
  const style=document.createElement('style');
  style.textContent=['desktop/styles.css','institution/styles.css','offbank/styles.css']
    .map(file=>readFileSync(file,'utf8')).join('\n');
  document.head.append(style);
  const view=render(<main className="app"><section className="content institution-pages"><OffbankSection/></section></main>);
  try{
    const title=await screen.findByRole('heading',{name:'本机清算行'});
    const page=title.closest('.governance-section.institution-overview');
    expect(page?.parentElement?.classList.contains('institution-pages')).toBe(true);
    expect(getComputedStyle(page!).marginTop).toBe('-4px');
    const fullCid=screen.getByText(cid);
    const cidLine=fullCid.closest('.institution-overview-cid');
    expect(fullCid.closest('code')?.parentElement).toBe(cidLine);
    expect(fullCid.getAttribute('data-identity-cid')).toBe(cid);
    expect(getComputedStyle(title).fontSize).toBe('20px');
    expect(getComputedStyle(title).lineHeight).toBe('1.4');
    expect(getComputedStyle(cidLine!).fontSize).toBe('12.5px');
    expect(getComputedStyle(cidLine!).lineHeight).toBe('18px');
    const manage=screen.getByRole('button',{name:'人员管理'});
    const settings=screen.getByRole('button',{name:'设置'});
    for(const button of [manage,settings]){
      expect(button.classList.contains('institution-overview-role-button')).toBe(true);
      expect(getComputedStyle(button.querySelector('.institution-arrow[data-direction="right"]')!).maskImage).toContain('right.svg');
      const computed=getComputedStyle(button);
      expect(computed.minHeight).toBe('36px');
      expect(computed.fontSize).toBe('13px');
    }
    expect(getComputedStyle(manage).minWidth).toBe('130px');
    expect(getComputedStyle(manage).whiteSpace).toBe('nowrap');
    expect(getComputedStyle(settings).width).toBe('90px');
    expect(settings.parentElement?.lastElementChild).toBe(settings);
    expect(getComputedStyle(settings.parentElement!).marginInlineStart).toBe('auto');
    expect(screen.queryByRole('button',{name:'添加清算行'})).toBeNull();
    fireEvent.click(manage);
    expect(await screen.findByRole('heading',{name:'人员列表'})).toBeTruthy();
    expect(screen.getByText('共 3 人')).toBeTruthy();
    expect(screen.getAllByText(personCid)).toHaveLength(3);
    expect(screen.getByText('法定代表人').closest('.institution-assignment-card')).not.toBe(
      screen.getByText('系统管理员').closest('.institution-assignment-card'));
    expect(screen.queryByText('董事')).toBeNull();
    expect(screen.queryByText('合成已离任')).toBeNull();
    const accountAdmin=within(screen.getByText('账户管理员').closest<HTMLElement>('.institution-assignment-card')!);
    expect(accountAdmin.getByText('合成清算人员')).toBeTruthy();
    expect(accountAdmin.getByText(personCid).getAttribute('data-identity-cid')).toBe(personCid);
    expect(accountAdmin.getByText(accountIdToCc58(accountId))).toBeTruthy();
    await accountAdmin.findByText('123.45 元');
    expect(mocks.invoke).toHaveBeenCalledWith('get_account_balances',{accountIds:[accountId]});
    function checkBack(){
      const back=screen.getByRole('button',{name:'返回'});
      expect(getComputedStyle(back.querySelector('.institution-arrow[data-direction="left"]')!).maskImage).toContain('left.svg');
      const position=getComputedStyle(back);
      let left=parseFloat(position.left),top=parseFloat(position.top);
      const frame=back.closest('.app');
      expect(frame).toBeTruthy();
      for(let parent=back.parentElement;parent;parent=parent.parentElement){
        const padding=getComputedStyle(parent);
        left+=parseFloat(padding.paddingLeft)||0;
        top+=parseFloat(padding.paddingTop)||0;
        if(parent===frame)break;
      }
      expect([left,top]).toEqual([15,15]);
      fireEvent.click(back);
    }
    checkBack();
    fireEvent.click(await screen.findByRole('button',{name:/设置/}));
    const table=await screen.findByRole('table',{name:'节点配置'});
    expect(within(table).getByRole('button',{name:'上传证书'})).toBeTruthy();
    expect(within(table).getByRole('button',{name:'上传私钥'})).toBeTruthy();
    expect(within(table).getByRole<HTMLButtonElement>('button',{name:'修改'}).disabled).toBe(false);
    const rows=within(table).getAllByRole('row');
    expect(rows).toHaveLength(5);
    for(const row of rows){
      expect(Array.from(row.children,cell=>getComputedStyle(cell).textAlign)).toEqual(['left','center','right']);
    }
    for(const row of rows.slice(1)){
      expect(getComputedStyle(row.children[0]).fontSize).toBe('13px');
      expect(getComputedStyle(row.children[1]).color).toBe('var(--text-secondary)');
    }
    expect(screen.queryByLabelText('钱包私钥')).toBeNull();
    expect(screen.queryByText('系统管理员')).toBeNull();
    expect(mocks.invoke.mock.calls.some(([name])=>name==='offbank_key_status')).toBe(false);
    checkBack();
    expect(await screen.findByRole('button',{name:'人员管理'})).toBeTruthy();
  }finally{view.unmount();style.remove();}
});
