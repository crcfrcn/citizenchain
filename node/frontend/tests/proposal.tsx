// 验证公开提案分页、只读详情及原冻结票据展示。

import {beforeEach, expect, it, vi} from 'vitest';
import {readFileSync} from 'node:fs';
import {resolve} from 'node:path';
import { fireEvent, render, screen, within, waitFor, act } from '@testing-library/react';
import { accountIdToCc58 } from '../client/cc58';
import {proposalApi} from '../proposal/api';
import { ProposalDetailPage } from '../proposal/detail';
import { DesktopReadContext, DesktopReads } from '../institution/council';
const mocks=vi.hoisted(()=>({invoke:vi.fn()}));
vi.mock('../client/tauri',()=>({invoke:mocks.invoke,sanitizeError:String}));
const api=proposalApi;
beforeEach(() => {
  mocks.invoke.mockReset(); window.localStorage.clear();
});
it("getInstitutionProposalPage保留唯一IPC合同且返回真实回执", async () => { const receipt = { receipt: '合成回执' }; mocks.invoke.mockResolvedValueOnce(receipt); await expect(api.getInstitutionProposalPage("44","7",20)).resolves.toBe(receipt); expect(mocks.invoke).toHaveBeenCalledExactlyOnceWith("get_institution_proposal_page", {"cidNumber":"44","startId":"7","count":20}); });
it('按机构码查询使用已注册的提案索引命令', async () => {
  mocks.invoke.mockResolvedValueOnce(['0']);
  await expect(api.listProposalsByInstitutionCode('NRC')).resolves.toEqual(['0']);
  expect(mocks.invoke).toHaveBeenCalledExactlyOnceWith('list_proposals_by_institution', { institutionCode: 'NRC' });
});
it('IPC失败保留拒绝状态且不自动重放', async()=>{const failure=new Error('合成失败');mocks.invoke.mockRejectedValueOnce(failure);await expect(api.getInstitutionProposalPage("44","7",20)).rejects.toBe(failure);expect(mocks.invoke).toHaveBeenCalledOnce();});

it.each([0, 1])('提案类型 %i 向所有人只读展示原投票状态', async (kind) => {
  const cidNumber = 'TEST-CID';
  const roleCode = 'COMMITTEE_MEMBER';
  const accounts = ['01', '02', '03', '04'].map((byte) => '0x' + byte.repeat(32));
  const [approved, rejected, unvoted, failed] = accounts;
  const votes = new Map<string, boolean | null>([[approved, true], [rejected, false], [unvoted, null]]);
  mocks.invoke.mockImplementation(async (command: string) => {
    switch (command) {
      case 'get_proposal_detail':
        return {
          meta: { proposalId: '7', kind, stage: kind, status: 0, subjectCidNumbers: [cidNumber] },
          voterRoleSubjects: [{ cidNumber, roleCode }],
          frozenVoteView: { genesisHash: '0xchain', blockHash: '0xfinal', blockNumber: '5', endBlock: '100', kind, stage: kind, status: 0, actorCidNumber: cidNumber, scopeError: null,
            roles: [{ cidNumber, roleCode, error: null, voters: accounts.map(accountId => ({ personCid:'person-'+accountId,accountId, vote: votes.get(accountId) ?? null, voteError: accountId === failed ? '合成RPC失败' : null })) }] },
        };
      case 'get_proposal_display': return null;
      case 'get_institution_roles': return {cidNumber,roles:[]};
      case 'get_account_balances': return {};
      case 'get_institution_detail': return { roles: [] };
      default: throw new Error(`意外调用 ${command}`);
    }
  });

  const pendingKey = 'proposal-vote:' + JSON.stringify(['0xchain', '7', cidNumber, roleCode, 'person-'+unvoted]);
  localStorage.setItem(pendingKey, '原待确认记录');
  render(<ProposalDetailPage proposalId="7" cidNumber={cidNumber} onBack={() => {}} />);
  await screen.findByText('未投票');
  expect(screen.queryByText(/管理员投票状态/)).toBeNull();
  expect(screen.getAllByText('未填写')).toHaveLength(4);
  expect(screen.queryByText('姓名及岗位名称：历史资料未记录')).toBeNull();
  expect(mocks.invoke.mock.calls.some(([command]) => command === 'get_institution_detail' || command === 'get_role_access')).toBe(false);

  const card = (accountId: string) =>
    within(screen.getByText(accountIdToCc58(accountId)).closest<HTMLElement>('.institution-assignment-card')!);
  expect(card(approved).getByText('赞成').classList.contains('vote-yes-tag')).toBe(true);
  expect(card(rejected).getByText('反对').classList.contains('vote-no-tag')).toBe(true);
  expect(card(failed).getByText(/投票状态未知/)).toBeTruthy();
  expect(card(unvoted).getByText('未投票')).toBeTruthy();
  expect(screen.getAllByRole('button').map(button => button.textContent)).toEqual(['← 返回']);
  expect(localStorage.getItem(pendingKey)).toBe('原待确认记录');
});

it.each(['后端到期', '本地最终高度'])('旧转账明细和历史钱包只读可见，%s时移除已有详情', async (source) => {
  const cidNumber = 'LN001-NRC0G-944805165-2026';
  const wallet = '0x' + '11'.repeat(32);
  const info = {
    meta: { proposalId: '0', kind: 0, stage: 0, status: 3, actorCidNumber: cidNumber, subjectCidNumbers: [cidNumber] },
    announcementEnd: 21703,
    fullName: '国家储委会',
    transferDetail: { fundingAccountId: wallet, beneficiaryAccountId: wallet, proposerAccountId: wallet,
      amountFen: '100000', remark: '旧转账备注' },
    frozenVoteView: { genesisHash: '0xchain', blockNumber: '21702', status: 3, kind: 0, actorCidNumber: cidNumber,
      roles: [{ cidNumber, roleCode: 'COMMITTEE_MEMBER', error: null,
        historicalWallets: true, voters: [{ personCid: null, accountId: wallet, vote: true, voteError: null }] }] },
  };
  let expired = false;
  mocks.invoke.mockImplementation(async (command: string) => {
    if (command === 'get_proposal_detail') {
      if (expired) throw '提案公告期已结束';
      return info;
    }
    if (command === 'get_proposal_display') return { year: 2026, seqInYear: '0' };
    throw new Error('unexpected ' + command);
  });
  vi.useFakeTimers();
  const reads = new DesktopReads();
  const detail = (height: number) => <DesktopReadContext.Provider value={{reads, height}}>
    <ProposalDetailPage proposalId="0" onBack={() => {}} />
  </DesktopReadContext.Provider>;
  const page = render(detail(21702));
  try {
    await act(async () => {});
    expect(screen.getByText('2026000000')).toBeTruthy();
    expect(screen.getByText('旧转账备注')).toBeTruthy();
    expect(screen.getByText('历史钱包')).toBeTruthy();
    expect(screen.queryByRole('button', { name: '投票' })).toBeNull();
    if (source === '后端到期') {
      expired = true;
      await act(async () => { await vi.advanceTimersByTimeAsync(5000); });
    } else {
      page.rerender(detail(21703));
    }
    expect(screen.getByText('提案公告期已结束')).toBeTruthy();
    expect(screen.queryByText('旧转账备注')).toBeNull();
    expect(screen.queryByText('历史钱包')).toBeNull();
  } finally {
    page.unmount();
    vi.useRealTimers();
  }
});

// 业务详情共用原提案标题和状态。
it.each(['transferDetail', 'safetyFundDetail', 'runtimeUpgradeDetail', 'resolutionDestroyDetail', 'resolutionIssuanceDetail', 'feeRateDetail'])(
  '%s 将提案信息放入详情卡片且保留返回与状态', async (detailKey) => {
    const accountId = '0x' + '01'.repeat(32);
    const info = {
      meta: { proposalId: '7', kind: 0, stage: 0, status: 1, subjectCidNumbers: [] },
      fullName: '测试机构全称', voterRoleSubjects: [],
      transferDetail: null, safetyFundDetail: null, runtimeUpgradeDetail: null,
      [detailKey]: {
        fundingAccountId: accountId, institutionAccountId: accountId,
        beneficiaryAccountId: accountId, proposerAccountId: accountId,
        amountFen: '100', totalAmountFen: '100', newRateBp: 150, allocations: [{recipientAccountId: accountId,amountFen:'100'}], remark: '测试备注', reason: '测试原因', codeHashHex: 'abcd',
      },
    };
    mocks.invoke.mockImplementation(async (command: string) => {
      if (command === 'get_proposal_detail') return info;
      if (command === 'get_proposal_display') return null;
      throw new Error(`意外调用 ${command}`);
    });
    const onBack = vi.fn();
    render(<ProposalDetailPage proposalId="7" onBack={onBack} />);
    const title = await screen.findByRole('heading', { name: /内部投票/ });
    const heading = title.closest<HTMLElement>('.proposal-detail-heading')!;
    expect(within(heading).getByText('测试机构全称')).toBeTruthy();
    expect(heading.parentElement!.classList.contains(
      detailKey === 'transferDetail' || detailKey === 'safetyFundDetail' ? 'proposal-transfer-card-heading' : 'institution-info-section',
    )).toBe(true);
    expect(title.querySelector('.proposal-detail-number')!.textContent).toBeTruthy();
    expect(screen.getAllByText('测试机构全称')).toHaveLength(1);
    expect(screen.queryByRole('heading', { name: /详情$/ })).toBeNull();
    const back = screen.getByRole('button', { name: '← 返回' });
    const toolbar = back.closest<HTMLElement>('.proposal-detail-toolbar')!;
    expect(within(toolbar).getByText('已通过').getAttribute('data-status')).toBe('1');
    expect(toolbar.querySelector('.proposal-detail-heading')).toBeNull();
    if (detailKey === 'transferDetail' || detailKey === 'safetyFundDetail') {
      expect(screen.getByText('转账金额')).toBeTruthy();
      expect(screen.getByText('转出账户')).toBeTruthy();
    } else if (detailKey === 'resolutionDestroyDetail') {
      expect(screen.getByText('决议销毁')).toBeTruthy();
      expect(screen.getByText('账户地址')).toBeTruthy();
    } else if (detailKey === 'resolutionIssuanceDetail') {
      expect(screen.getByText('决议发行')).toBeTruthy();
      expect(screen.getByRole('listitem').textContent).toContain(accountIdToCc58(accountId));
    } else if (detailKey === 'feeRateDetail') {
      expect(screen.getByText('1.5%')).toBeTruthy();
    } else {
      expect(screen.getByText('测试原因')).toBeTruthy();
    }
    fireEvent.click(back);
    expect(onBack).toHaveBeenCalledOnce();
  },
);

const oldWallet = '0x' + '11'.repeat(32);
it('同人跨岗位保留两张原冻结票，新任人员不替换原票据', async () => {
  const cid='original-CID';
  mocks.invoke.mockImplementation(async (c:string) => {
    if(c==='get_proposal_display') return null;
    if(c==='get_proposal_detail') return {meta:{proposalId:'7',kind:0,stage:0,status:0,actorCidNumber:cid,subjectCidNumbers:[cid]},voterRoleSubjects:[],frozenVoteView:{genesisHash:'A',blockHash:'final',blockNumber:'1',endBlock:'100',kind:0,stage:0,status:0,scopeError:null,actorCidNumber:cid,roles:[{cidNumber:cid,roleCode:'ROLE_1',error:null,voters:[{personCid:'fixture-person',accountId:oldWallet,vote:false,voteError:null}]},{cidNumber:cid,roleCode:'ROLE_2',voters:[{personCid:'fixture-person',accountId:null,vote:null,voteError:null}],error:'人员当前绑定缺失'}]}};
    if(c==='get_institution_roles')return {cidNumber:cid,roles:[{roleCode:'ROLE_1',roleName:'委员',assignments:[{personCid:'new-person',accountId:'0x'+'33'.repeat(32),familyName:'新',givenName:'任'}]}]};
    if(c==='get_account_balances')return {};
    throw new Error('非预期调用');
  });
  render(<ProposalDetailPage proposalId="7" cidNumber={cid} onBack={()=>{}} />);
  await screen.findByText('反对');
  expect(screen.queryByText(/管理员投票状态/)).toBeNull();
  expect(document.querySelectorAll('.proposal-detail-vote-grid > .institution-assignment-card')).toHaveLength(2);
  expect(screen.getAllByText(accountIdToCc58(oldWallet))).toHaveLength(1);
  expect(screen.queryByText(accountIdToCc58('0x'+'33'.repeat(32)))).toBeNull();
  expect(screen.queryByText('新任')).toBeNull();
  expect(screen.queryByRole('button',{name:'投票'})).toBeNull();
});
it('切换提案后丢弃旧提案迟到结果', async () => {
  let resolveOld!: (v:unknown)=>void;
  mocks.invoke.mockImplementation(async(c:string,a:{proposalId:string})=>{
    if(c==='get_proposal_display') return null;
    if(a.proposalId==='7') return new Promise(resolve=>{resolveOld=resolve;});
    return {meta:{proposalId:'8',kind:0,stage:0,status:1,subjectCidNumbers:[]},fullName:'新提案机构',voterRoleSubjects:[],frozenVoteView:null};
  });
  const view=render(<ProposalDetailPage proposalId="7" onBack={()=>{}} />);
  view.rerender(<ProposalDetailPage proposalId="8" onBack={()=>{}} />);
  await screen.findByText('新提案机构');
  await act(async()=>resolveOld({meta:{proposalId:'7',kind:0,stage:0,status:0,subjectCidNumbers:[]},fullName:'旧提案迟到',voterRoleSubjects:[]}));
  expect(screen.queryByText('旧提案迟到')).toBeNull();
});


function cardProposal(cid='card-cid',id='7'){
 return {meta:{proposalId:id,kind:0,stage:0,status:0,actorCidNumber:cid,subjectCidNumbers:[cid]},voterRoleSubjects:[],fullName:cid,
 frozenVoteView:{genesisHash:'chain',blockHash:'final',blockNumber:'1',endBlock:'100',kind:0,stage:0,status:0,scopeError:null,actorCidNumber:cid,
 roles:[{cidNumber:cid,roleCode:'COMMITTEE_MEMBER',error:null,voters:[{personCid:'person-1',accountId:oldWallet,vote:null,voteError:null}]}]}};
}
function cardRoles(cid='card-cid'){
 return {cidNumber:cid,roles:[{roleCode:'COMMITTEE_MEMBER',roleName:'委员',seats:19,termRequired:false,assignments:[
  {personCid:'person-1',accountId:oldWallet,familyName:'合成',givenName:'委员',assignmentSourceLabel:'创世',assignmentSourceRef:'0xdeadbeef',termStart:0,termEnd:0},
  {personCid:'extra-current',accountId:'0x'+'33'.repeat(32),familyName:'额外',givenName:'现任',assignmentSourceLabel:'注册局',termStart:0,termEnd:0},
 ]}]};
}
it('投票详情保留原卡片资料、方形序号及右侧状态，现任目录不能增加原票据',async()=>{
 mocks.invoke.mockImplementation(async(c:string)=>c==='get_proposal_detail'?cardProposal():c==='get_institution_roles'?cardRoles():c==='get_account_balances'?{[oldWallet]:'12345'}:null);
 const view=render(<ProposalDetailPage proposalId="7" cidNumber="card-cid" onBack={()=>{}}/>);
 await screen.findByText('合成委员');await screen.findByText('123.45 元');
 const cards=view.container.querySelectorAll('.proposal-detail-vote-grid > .metric-card');expect(cards).toHaveLength(1);
 const card=cards[0];expect(card.querySelector('.institution-assignment-top > .admin-card-index')?.textContent).toBe('1');
 expect(card.querySelector('.institution-assignment-top-action .vote-result-tag')?.textContent).toBe('未投票');
 expect(card.querySelector('.institution-assignment-account')?.textContent).toContain('来源:创世任期:无固定任期账户余额:123.45 元');
 expect(Array.from(card.querySelectorAll('.institution-assignment-account > .institution-assignment-field .institution-assignment-label')).map(node=>node.textContent)).toEqual(['账户余额:','身份CID号:','绑定主账户:']);
 expect(card.textContent).toContain('身份CID号:person-1');
 expect(card.textContent).toContain(accountIdToCc58(oldWallet));expect(card.textContent).not.toContain('依据');expect(card.textContent).not.toContain('deadbeef');
 expect(screen.queryByText('额外现任')).toBeNull();expect(screen.queryByText(/姓名及岗位名称：历史资料未记录/)).toBeNull();
 expect(mocks.invoke).toHaveBeenCalledWith('get_account_balances',{accountIds:[oldWallet]});view.unmount();
});
it('展示资料读取失败仍保留原投票卡片及资格，缺失余额显示未知',async()=>{
 mocks.invoke.mockImplementation(async(c:string)=>{if(c==='get_proposal_detail')return cardProposal();if(c==='get_proposal_display')return null;throw Error('合成读取失败');});
 const view=render(<ProposalDetailPage proposalId="7" cidNumber="card-cid" onBack={()=>{}}/>);
 await screen.findByText('人员资料读取失败；账户余额读取失败');
 expect(view.container.querySelectorAll('.proposal-detail-vote-grid > .metric-card')).toHaveLength(1);
 expect(screen.queryByRole('button',{name:'投票'})).toBeNull();
 expect(view.container.querySelector('.institution-assignment-account')?.textContent).toContain('账户余额:—');
 expect(screen.queryByText('0.00 元')).toBeNull();view.unmount();
});
it('姓名只匹配同一人员与当前钱包',async()=>{
 const roles=cardRoles();roles.roles[0].assignments[0].accountId='0x'+'42'.repeat(32);
 mocks.invoke.mockImplementation(async(c:string)=>c==='get_proposal_detail'?cardProposal():c==='get_institution_roles'?roles:c==='get_account_balances'?{[oldWallet]:'0'}:null);
 const view=render(<ProposalDetailPage proposalId="7" cidNumber="card-cid" onBack={()=>{}}/>);
 await screen.findByText('0.00 元');expect(screen.queryByText('合成委员')).toBeNull();expect(screen.getByText('未填写')).toBeTruthy();
 expect(screen.queryByRole('button',{name:'投票'})).toBeNull();view.unmount();
});
it('切换提案后丢弃旧卡片资料，原票据空角色的错误仍显示',async()=>{
 let finish!:(value:unknown)=>void;
 mocks.invoke.mockImplementation(async(c:string,args:{proposalId?:string;cidNumber?:string})=>{
  if(c==='get_proposal_display')return null;
  if(c==='get_proposal_detail')return cardProposal(args.proposalId==='7'?'old-cid':'new-cid',args.proposalId);
  if(c==='get_account_balances')return{};
  if(args.cidNumber==='old-cid')return new Promise(resolve=>{finish=resolve;});
  const roles=cardRoles('new-cid');roles.roles[0].assignments[0].givenName='新页面';return roles;
 });
 const view=render(<ProposalDetailPage proposalId="7" cidNumber="old-cid" onBack={()=>{}}/>);
 await waitFor(()=>expect(finish).toBeDefined());
 view.rerender(<ProposalDetailPage proposalId="8" cidNumber="new-cid" onBack={()=>{}}/>);
 await screen.findByText('合成新页面');await act(async()=>finish(cardRoles('old-cid')));
 expect(screen.queryByText('合成委员')).toBeNull();view.unmount();
 const data=cardProposal();data.frozenVoteView.roles[0].voters=[];Object.assign(data.frozenVoteView.roles[0],{error:'原票据读取失败'});
 mocks.invoke.mockImplementation(async c=>c==='get_proposal_detail'?data:null);
 const empty=render(<ProposalDetailPage proposalId="7" cidNumber="card-cid" onBack={()=>{}}/>);
 await screen.findByText('原票据读取失败');empty.unmount();
});


it('提案原有状态刷新不重复读取卡片资料和余额',async()=>{
 mocks.invoke.mockImplementation(async(c:string)=>c==='get_proposal_detail'?cardProposal():c==='get_institution_roles'?cardRoles():c==='get_account_balances'?{[oldWallet]:'12345'}:null);
 vi.useFakeTimers();
 const view=render(<ProposalDetailPage proposalId="7" cidNumber="card-cid" onBack={()=>{}}/>);
 try{
  await act(async()=>{});expect(screen.getByText('合成委员')).toBeTruthy();
  await act(async()=>vi.advanceTimersByTimeAsync(15000));
  expect(mocks.invoke.mock.calls.filter(([c])=>c==='get_proposal_detail')).toHaveLength(4);
  expect(mocks.invoke.mock.calls.filter(([c])=>c==='get_institution_roles')).toHaveLength(1);
  expect(mocks.invoke.mock.calls.filter(([c])=>c==='get_account_balances')).toHaveLength(1);
 }finally{view.unmount();vi.useRealTimers();}
});

it('投票详情恢复原四列自适应卡片与方形序号样式',()=>{
 const style=document.createElement('style');style.textContent=readFileSync(resolve(process.cwd(),'institution/styles.css'),'utf8');document.head.append(style);
 const host=document.createElement('div');host.className='proposal-detail-page';host.innerHTML='<div class="institution-row-grid proposal-detail-vote-grid"><div class="metric-card institution-assignment-card institution-assignment-compact-vote"><div class="institution-assignment-top"><span class="admin-card-index">1</span><div class="institution-assignment-top-action"></div></div></div></div>';document.body.append(host);
 try{
  expect(getComputedStyle(host.querySelector('.proposal-detail-vote-grid')!).gridTemplateColumns).toBe('repeat(auto-fit, minmax(min(100%, max(268px, calc((100% - 36px) / 4))), 1fr))');
  const index=getComputedStyle(host.querySelector('.admin-card-index')!);expect(index.minWidth).toBe('28px');expect(index.height).toBe('28px');expect(index.borderRadius).toBe('8px');
  expect(getComputedStyle(host.querySelector('.institution-assignment-top-action')!).marginLeft).toBe('auto');
 }finally{host.remove();style.remove();}
});


it('原票据没有个人CID时身份CID号显示未知，不用账户或现任CID替代',async()=>{
 const data=cardProposal();Object.assign(data.frozenVoteView.roles[0].voters[0],{personCid:null});
 mocks.invoke.mockImplementation(async(c:string)=>c==='get_proposal_detail'?data:c==='get_institution_roles'?cardRoles():c==='get_account_balances'?{[oldWallet]:'0'}:null);
 const page=render(<ProposalDetailPage proposalId="7" cidNumber="card-cid" onBack={()=>{}}/>);
 await screen.findByText('0.00 元');
 const fields=Array.from(page.container.querySelectorAll('.institution-assignment-account > .institution-assignment-field'));
 expect(fields.map(node=>node.querySelector('.institution-assignment-label')?.textContent)).toEqual(['账户余额:','身份CID号:','绑定主账户:']);
 expect(fields[1].textContent).toBe('身份CID号:—');expect(fields[2].textContent).toContain(accountIdToCc58(oldWallet));
 expect(screen.queryByRole('button',{name:'投票'})).toBeNull();page.unmount();
});
