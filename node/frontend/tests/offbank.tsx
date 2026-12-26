// 验证清算行端点、登记命令及失败不重放。

import qrFixtures from '../../../crates/protocol/test/qr.json';
import { signingQrLifetimeSeconds } from './setup';
import {beforeEach, expect, it, vi} from 'vitest';
import {offbankApi} from '../offbank/api';
const mocks=vi.hoisted(()=>({invoke:vi.fn()}));
vi.mock('../client/tauri',()=>({invoke:mocks.invoke,sanitizeError:String}));
const api=offbankApi as unknown as Record<string,(...args:unknown[])=>Promise<unknown>>;
beforeEach(()=>{mocks.invoke.mockReset();});
it("testOffbankEndpointConnectivity保留唯一IPC合同且返回真实回执", async () => { const receipt = { receipt: '合成回执' }; mocks.invoke.mockResolvedValueOnce(receipt); await expect(api["testOffbankEndpointConnectivity"](...["test.example",443,"peer","fixture"])).resolves.toBe(receipt); expect(mocks.invoke).toHaveBeenCalledExactlyOnceWith("test_offbank_endpoint_connectivity", {"domain":"test.example","port":443,"expectedPeerId":"peer","offbankCid":"fixture"}); });
const registration={amount:"100000000",nonce:3,expiresAt:600,expected:"00".repeat(32),receipts:[]};
it.each([
 {method:'buildRegisterOffbankRequest',command:'build_register_offbank_request',args:['public','44','ROLE_B','peer','test.example',443,registration],payload:{signerPublicKey:'public',actorCidNumber:'44',actorRoleCode:'ROLE_B',peerId:'peer',rpcDomain:'test.example',rpcPort:443,registration}},
 {method:'submitRegisterOffbank',command:'submit_register_offbank',args:['request','public','hash','44','ROLE_B','peer','test.example',443,registration,3,0,'response'],payload:{requestId:'request',expectedPublicKey:'public',expectedPayloadHash:'hash',actorCidNumber:'44',actorRoleCode:'ROLE_B',peerId:'peer',rpcDomain:'test.example',rpcPort:443,registration,signNonce:3,signBlockNumber:0,responseJson:'response'}},
 {method:'buildUpdateOffbankEndpointRequest',command:'build_update_offbank_endpoint_request',args:['public','44','ROLE_B','test.example',443],payload:{signerPublicKey:'public',actorCidNumber:'44',actorRoleCode:'ROLE_B',newDomain:'test.example',newPort:443}},
 {method:'submitUpdateOffbankEndpoint',command:'submit_update_offbank_endpoint',args:['request','public','hash','44','ROLE_B','test.example',443,3,0,'response'],payload:{requestId:'request',expectedPublicKey:'public',expectedPayloadHash:'hash',actorCidNumber:'44',actorRoleCode:'ROLE_B',newDomain:'test.example',newPort:443,signNonce:3,signBlockNumber:0,responseJson:'response'}},
 {method:'buildUnregisterOffbankRequest',command:'build_unregister_offbank_request',args:['public','44','ROLE_B',registration],payload:{signerPublicKey:'public',actorCidNumber:'44',actorRoleCode:'ROLE_B',registration}},
 {method:'submitUnregisterOffbank',command:'submit_unregister_offbank',args:['request','public','hash','44','ROLE_B',registration,3,0,'response'],payload:{requestId:'request',expectedPublicKey:'public',expectedPayloadHash:'hash',actorCidNumber:'44',actorRoleCode:'ROLE_B',registration,signNonce:3,signBlockNumber:0,responseJson:'response'}},
])('$method把明确所选岗位传至原生构建和提交，不使用默认岗位',async({method,command,args,payload})=>{
 const receipt={receipt:'合成回执'};mocks.invoke.mockResolvedValueOnce(receipt);await expect(api[method](...args)).resolves.toBe(receipt);expect(mocks.invoke).toHaveBeenCalledExactlyOnceWith(command,payload);
});
it('IPC失败保留拒绝状态且不自动重放', async()=>{const failure=new Error('合成失败');mocks.invoke.mockRejectedValueOnce(failure);await expect(api["testOffbankEndpointConnectivity"](...["test.example",443,"peer","fixture"])).rejects.toBe(failure);expect(mocks.invoke).toHaveBeenCalledOnce();});


import {act, fireEvent, render, screen, waitFor, within} from '@testing-library/react';
import {OffbankUnregisterPage, OffbankHttps, validOffbankPort} from '../offbank/node';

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
import { DesktopReadContext, DesktopReads } from '../institution/council';
import { FIRST_PROPOSAL_CURSOR } from '../proposal/types';
it('账户管理员只能进入经营工作台，桌面不开放经营或注销', async()=>{
 const signer='0x'+'01'.repeat(32);
 const roles=[{roleCode:'ACCOUNT_ADMINISTRATOR',roleName:'账户管理员',active:true,seats:3,permissions:[],
   assignments:[{personCid:'alice',accountId:signer,effective:true,active:true}]}];
 mocks.invoke.mockImplementation(async(cmd:string,args)=>{
   if(cmd==='fetch_offbank_institution_detail')return {fullName:'测试行',cidNumber:'fixture',roles,threshold:2,
     mainAccountInfo:{accountId:signer,balanceFen:'200'},payAccountInfo:null,otherAccounts:[]};
   if(cmd==='fetch_offbank_institution_proposals')return {items:[],hasMore:false};
   if(cmd==='query_offbank_node_info')return {peerId:'peer',rpcDomain:'offbank.example',rpcPort:9944,registrarAccountId:signer};
   if(cmd==='get_role_access')return [{roleCode:'ACCOUNT_ADMINISTRATOR',personCid:'alice',accountId:signer}];
   throw Error(cmd);
 });
 const view=render(<OffbankInstitutionDetailPage cidNumber="fixture" onBack={()=>{}} onOpenOtherAccounts={()=>{}} onOpenAssignments={()=>{}} onDeclareNode={()=>{}}/>);
 try{
   await screen.findByRole('button',{name:'打开经营工作台'});
   expect(screen.queryByLabelText('收款地址')).toBeNull();
   expect(screen.queryByText('待签署提款')).toBeNull();
   expect(screen.queryByRole('button',{name:'注销清算行'})).toBeNull();
   expect(mocks.invoke.mock.calls.some(([cmd])=>['offbank_funds','offbank_payment','offbank_exit_snapshot'].includes(cmd))).toBe(false);
 }finally{view.unmount();}
});

it('清算行从最新提案开始翻页，到期后隐藏缓存记录并保留公投', async () => {
  const accountId = '0x' + '01'.repeat(32);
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
      mainAccountInfo: {accountId, balanceFen: '200'}, payAccountInfo: null, otherAccounts: [],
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
    <OffbankInstitutionDetailPage cidNumber="fixture" onBack={() => {}} onOpenOtherAccounts={() => {}}
      onOpenAssignments={() => {}} onDeclareNode={() => {}} />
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

it('HTTPS 设置只传公开参数，区分监听和资金状态', async () => {
  const initial = {domain:'',port:443,listen:'127.0.0.1:8443',
    enabled:false,keychain:true,trusted:false,client:false,running:false,funds:false};
  const live = {...initial,domain:'offbanks.crcfrcn.com',enabled:true,running:true};
  mocks.invoke.mockResolvedValueOnce(initial).mockResolvedValueOnce(live).mockResolvedValueOnce(live)
    .mockResolvedValueOnce({...live,running:false,enabled:false}).mockResolvedValueOnce(live);
  const view = render(<OffbankHttps cid="fixture" domain="offbanks.crcfrcn.com" port={443}/>);
  try {
    fireEvent.click(screen.getByText('清算行 HTTPS 设置'));
    fireEvent.click(await screen.findByText('关联机构并启动 HTTPS'));
    await screen.findByText('仅身份自测');
    expect(screen.queryByText('资金服务可用')).toBeNull();
    expect(screen.getByText('保存 HTTPS 身份')).toBeTruthy();
    expect(screen.queryByText('导入银行间客户端身份')).toBeNull();
    fireEvent.click(screen.getByText('重新加载证书'));
    await screen.findByText('已重新加载证书');
    fireEvent.click(screen.getByText('停止 HTTPS'));
    await screen.findByText('HTTPS 已停止');
    fireEvent.click(screen.getByText('启动 HTTPS'));
    await screen.findByText('仅身份自测');
    expect(mocks.invoke.mock.calls.slice(1)).toEqual(['keychain','reload','stop','start'].map(action=>
      ['configure_offbank_https',{settings:{cid:'fixture',domain:'offbanks.crcfrcn.com',port:443,
        listen:'127.0.0.1:8443',enabled:action!=='stop',action}}]));
  } finally { view.unmount(); }
});

it('导入失败保留上次状态，不发起签名或重试', async () => {
  mocks.invoke.mockResolvedValueOnce({domain:'offbank.example',port:443,listen:'127.0.0.1:8443',
    enabled:true,keychain:false,trusted:true,client:true,running:true,funds:true})
    .mockRejectedValueOnce(new Error('证书不匹配'));
  const view = render(<OffbankHttps cid="fixture" domain="offbank.example" port={443}/>);
  try {
    fireEvent.click(screen.getByText('清算行 HTTPS 设置'));
    await screen.findByText('资金服务可用');
    expect(screen.queryByText('关联机构并启动 HTTPS')).toBeNull();
    fireEvent.click(screen.getByText('更新银行间客户端身份'));
    await screen.findByText(/证书不匹配/);
    expect(screen.getByText('资金服务可用')).toBeTruthy();
    expect(mocks.invoke.mock.calls.map(([method]) => method))
      .toEqual(['offbank_https_status','configure_offbank_https']);
  } finally { view.unmount(); }
});

it('证书换载失败保留原监听，停用后刷新不启动服务', async () => {
  const state={domain:'offbanks.crcfrcn.com',port:443,listen:'127.0.0.1:8443',
    enabled:true,keychain:true,trusted:false,client:false,running:true,funds:false};
  const stopped={...state,enabled:false,running:false};
  mocks.invoke.mockResolvedValueOnce(state).mockRejectedValueOnce(new Error('源站证书过期'))
    .mockResolvedValueOnce(stopped).mockResolvedValueOnce(stopped);
  const view=render(<OffbankHttps cid="fixture" domain={state.domain} port={443}/>);
  try {
    fireEvent.click(screen.getByText('清算行 HTTPS 设置'));
    fireEvent.click(await screen.findByText('重新加载证书'));
    await screen.findByText(/源站证书过期/);
    expect(screen.getByText('仅身份自测')).toBeTruthy();
    fireEvent.click(screen.getByText('停止 HTTPS'));
    await screen.findByText('HTTPS 已停止');
    fireEvent.click(screen.getByText('刷新 HTTPS 状态'));
    await waitFor(()=>expect((screen.getByText('刷新 HTTPS 状态').closest('fieldset') as HTMLFieldSetElement).disabled).toBe(false));
    expect(screen.getByText('HTTPS 已停止')).toBeTruthy();
    expect(mocks.invoke.mock.calls.map(([name])=>name)).toEqual([
      'offbank_https_status','configure_offbank_https','configure_offbank_https','offbank_https_status']);
  } finally { view.unmount(); }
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
  {role:'SYSTEM_ADINISTRATOR',person:'admin-b',mine:false,bound:true,representative:false},
]};
vi.mock('../desktop/scanner',()=>({
  QrScanner:()=> <span>摄像头扫码</span>,
  AddressScanModal:({onResult}:{onResult:(result:{cc58Address:string})=>void})=>
    <button onClick={()=>onResult({cc58Address:address})}>模拟扫描账户</button>
}));

it('统一签名弹窗在没有挑战码时先显示账户码扫描',async()=>{
  const {CitizenSignatureModal}=await vi.importActual<typeof import('../desktop/signing')>('../desktop/signing');
  const view=render(<CitizenSignatureModal open title="扫码签名" onScan={vi.fn()} onScanError={vi.fn()} onCancel={vi.fn()}/>);
  try{
    expect(screen.getByText('识别账户码')).toBeTruthy();
    expect(screen.getByText('摄像头扫码')).toBeTruthy();
    expect(screen.queryByText('识别签名')).toBeNull();
    expect(view.container.querySelector('.citizen-signature-qr-box')).toBeNull();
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

it('清算行页保留在弹窗背景，取消不会写入已添加列表',()=>{
  const previous=Object.getOwnPropertyDescriptor(HTMLDialogElement.prototype,'showModal');
  Object.defineProperty(HTMLDialogElement.prototype,'showModal',{configurable:true,value(this:HTMLDialogElement){this.open=true;}});
  mocks.invoke.mockResolvedValue('');
  const view=render(<OffbankSection/>);
  try {
    const add=screen.getByRole('button',{name:/添加清算行/});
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

it.each(['registered','failed'])('单屏扫码、报价、验签及提交只在最终事件为 registered 时保存（%s）',async terminal=>{
  const expiresAt=Math.floor(Date.now()/1000)+120;
  const qr={requestId:'challenge',requestJson:JSON.stringify({e:expiresAt})};
  let finalize:(result:{state:string;cursor:number})=>void=()=>{};
  const finalized=new Promise<{state:string;cursor:number}>(resolve=>{finalize=resolve;});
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
      case 'submit_register_offbank': return {txHash:'original-hash'};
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
    const confirm=screen.getByRole('button',{name:'确认'}) as HTMLButtonElement;
    expect(confirm.disabled).toBe(true);
    fireEvent.click(screen.getByText('签署最终交易'));
    fireEvent.click(await screen.findByText('扫描回执'));
    await waitFor(()=>expect(confirm.disabled).toBe(false));
    expect(mocks.invoke.mock.calls.some(([name])=>name==='submit_register_offbank')).toBe(false);
    fireEvent.click(confirm);fireEvent.click(confirm);
    await waitFor(()=>expect(mocks.invoke).toHaveBeenCalledWith('offbank_result',{txHash:'original-hash',cursor:9}));
    expect(mocks.invoke.mock.calls.filter(([name])=>name==='submit_register_offbank')).toHaveLength(1);
    expect(view.onRegistered).not.toHaveBeenCalled();
    finalize({state:terminal,cursor:10});
    if(terminal==='registered') {
      await waitFor(()=>expect(view.onRegistered).toHaveBeenCalledExactlyOnceWith(candidate));
    } else {
      await screen.findByText(/交易执行失败/);
      expect(view.onRegistered).not.toHaveBeenCalled();
    }
  }finally{view.close()}
});


import {OffbankSettings} from '../offbank/settings';

it('清算行只允许更换，旧钱包在确认接管后才退出已激活状态',async()=>{
  const old='0x'+'11'.repeat(32), other='0x'+'22'.repeat(32), next='0x'+'33'.repeat(32);
  const cards=[{person:'admin-a',wallets:[old,other]},{person:'admin-b',wallets:[next]}];
  let promoted=false;
  const request={requestId:'approved-rotation',requestJson:JSON.stringify({e:Math.floor(Date.now()/1000)+120})};
  mocks.invoke.mockImplementation(async(name:string,args:Record<string,unknown>)=>{
    if(name==='query_offbank_node_info')return null;
    if(name==='get_institution_roles')return{cidNumber:'test',roles:[]};
    if(name==='offbank_key_status')return{cards,current:promoted?next:old};
    if(name==='prepare_offbank_key_change'){
      expect(args.author).not.toBe(old);
      expect(args.person).toBe('admin-b');
      return request;
    }
    if(name==='confirm_offbank_key_change')return{cards,current:old,pending:next};
    throw Error(name);
  });
  const view=render(<OffbankSettings cid="test" onBack={()=>{}}/>);
  try{
    expect(await screen.findAllByText('已激活')).toHaveLength(1);
    expect(screen.queryByRole('button',{name:/删除/})).toBeNull();
    fireEvent.click(within(screen.getByText('admin-b').closest('section')!).getByRole('button',{name:'更换'}));
    const author=screen.getByLabelText('授权钱包') as HTMLSelectElement;
    expect([...author.options].map(o=>o.value)).not.toContain(old);
    expect([...author.options].map(o=>o.value)).toContain(other);
    fireEvent.change(screen.getByLabelText('钱包私钥'),{target:{value:'fixture-secret'}});
    fireEvent.change(screen.getByLabelText('保护口令'),{target:{value:'fixture-password'}});
    fireEvent.click(screen.getByRole('button',{name:/^确认$/}));
    fireEvent.click(await screen.findByText('扫描回执'));
    await waitFor(()=>expect(screen.queryByLabelText('钱包私钥')).toBeNull());
    expect(screen.getAllByText('已激活')).toHaveLength(1);
    await screen.findByText('等待新钱包接管');
    expect(within(screen.getByText('admin-a').closest('section')!).getByText('已激活')).toBeTruthy();
    expect(screen.queryByRole('button',{name:/删除/})).toBeNull();
    promoted=true;
    await waitFor(()=>expect(within(screen.getByText('admin-b').closest('section')!).getByText('已激活')).toBeTruthy(),
      {timeout:4000});
    expect(screen.getAllByText('已激活')).toHaveLength(1);
  }finally{view.unmount();}
});


it('首次设置在运行中等待接管，确认前不显示已激活',async()=>{
  const wallet='0x'+'37'.repeat(32);
  const cards=[{person:'admin-a',wallets:[wallet]}];
  let active=false;
  const back=vi.fn();
  mocks.invoke.mockImplementation(async(name:string,args:Record<string,unknown>)=>{
    if(name==='query_offbank_node_info')return null;
    if(name==='get_institution_roles')return{cidNumber:'test',roles:[]};
    if(name==='offbank_key_status')return{cards,current:active?wallet:null};
    if(name==='activate_offbank_key'){
      expect(args).toEqual({cid:'test',person:'admin-a',privateKey:'fixture-secret',password:'fixture-password'});
      return{cards,current:null,pending:wallet};
    }
    throw Error(name);
  });
  const view=render(<OffbankSettings cid="test" onBack={back}/>);
  try{
    fireEvent.click(await screen.findByRole('button',{name:/^激活$/}));
    fireEvent.change(screen.getByLabelText('钱包私钥'),{target:{value:'fixture-secret'}});
    fireEvent.change(screen.getByLabelText('保护口令'),{target:{value:'fixture-password'}});
    fireEvent.click(screen.getByRole('button',{name:/^确认$/}));
    await screen.findByText('等待新钱包接管');
    expect(screen.queryByText('已激活')).toBeNull();
    active=true;
    await screen.findByText('已激活',{}, {timeout:4000});
    expect(mocks.invoke.mock.calls.filter(([cmd])=>cmd==='activate_offbank_key')).toHaveLength(1);
    expect(mocks.invoke.mock.calls.every(([cmd])=>['query_offbank_node_info','get_institution_roles',
      'offbank_key_status','activate_offbank_key'].includes(cmd))).toBe(true);
    expect(back).not.toHaveBeenCalled();
  }finally{view.unmount();}
});
