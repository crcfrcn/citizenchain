// 验证公开提案分页、只读详情与公开计票。

import {beforeEach, expect, it, vi} from 'vitest';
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

it.each([0, 1])('提案类型 %i 公开展示业务和计票', async (kind) => {
  mocks.invoke.mockImplementation(async (command: string) => {
    if (command === 'get_proposal_display') return null;
    if (command === 'get_proposal_detail') return {
      meta: { proposalId: '7', kind, stage: kind, status: 0, subjectCidNumbers: [] },
      fullName: '公开机构提案', internalTally: { yes: 4, no: 1 },
    };
    throw new Error(`意外调用 ${command}`);
  });
  render(<ProposalDetailPage proposalId="7" onBack={() => {}} />);
  await screen.findByText('公开机构提案');
  expect(screen.getByText('投票进度')).toBeTruthy();
  expect(within(screen.getByRole('heading', { name: '投票进度' }).closest('div.institution-info-section')!).getByText('内部投票')).toBeTruthy();
  expect(screen.queryByText(/管理员投票状态/)).toBeNull();
  expect(mocks.invoke.mock.calls.map(([command]) => command).sort()).toEqual(['get_proposal_detail','get_proposal_display']);
  expect(screen.getAllByRole('button').map(button => button.textContent)).toEqual(['← 返回']);
});

it.each(['后端到期', '本地最终高度'])('旧转账明细只读可见，%s时移除已有详情', async (source) => {
  const cidNumber = 'LN001-NRC0G-944805165-2026';
  const wallet = '0x' + '11'.repeat(32);
  const info = {
    meta: { proposalId: '0', kind: 0, stage: 0, status: 3, actorCidNumber: cidNumber, subjectCidNumbers: [cidNumber] },
    announcementEnd: 21703,
    fullName: '国家储委会',
    transferDetail: { fundingAccountId: wallet, beneficiaryAccountId: wallet, proposerAccountId: wallet,
      amountFen: '100000', remark: '旧转账备注' },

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
    expect(screen.queryByText('历史钱包')).toBeNull();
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

it('切换提案后丢弃旧提案迟到结果', async () => {
  let resolveOld!: (v:unknown)=>void;
  mocks.invoke.mockImplementation(async(c:string,a:{proposalId:string})=>{
    if(c==='get_proposal_display') return null;
    if(a.proposalId==='7') return new Promise(resolve=>{resolveOld=resolve;});
    return {meta:{proposalId:'8',kind:0,stage:0,status:1,subjectCidNumbers:[]},fullName:'新提案机构',voterRoleSubjects:[]};
  });
  const view=render(<ProposalDetailPage proposalId="7" onBack={()=>{}} />);
  view.rerender(<ProposalDetailPage proposalId="8" onBack={()=>{}} />);
  await screen.findByText('新提案机构');
  await act(async()=>resolveOld({meta:{proposalId:'7',kind:0,stage:0,status:0,subjectCidNumbers:[]},fullName:'旧提案迟到',voterRoleSubjects:[]}));
  expect(screen.queryByText('旧提案迟到')).toBeNull();
});
