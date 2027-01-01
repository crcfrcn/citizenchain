import React from 'react';
import { act, cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import SelfRegistration, { type Receipt, type SelfRegistrationApi } from '../frontend/self';
import leftArrow from '../../../assets/icons/left.svg?url';

// 使用真实扫码面板，只替换相机与二维码传输夹具。
vi.mock('@citizenchain/protocol',async original=>{
  const protocol=await original<typeof import('@citizenchain/protocol')>();
  return {
    ...protocol,
    SigningQr: ({renderFrame}: React.ComponentProps<typeof protocol.SigningQr>) =>
      renderFrame?.(<span>挑战二维码</span>),
    ScannerView: ({active,onRawValue}: React.ComponentProps<typeof protocol.ScannerView>) =>
      active?<button type="button" onClick={()=>void onRawValue('isolated-signature')}>模拟扫描签名二维码</button>:null,
    createQrAssembler: ()=>Object.assign(async (wire:string)=>wire,{close:vi.fn()}),
  };
});

vi.mock('../../../node/frontend/on/signing', async original => {
  const signing = await original<typeof import('../../../node/frontend/on/signing')>();
  return { ...signing, WalletAddressInput: (props: React.ComponentProps<typeof signing.WalletAddressInput>) =>
    <><signing.WalletAddressInput {...props}/><button type="button" onClick={() => props.onScan?.('another-wallet')}>
      模拟扫描同一人员的另一个钱包
    </button></> };
});

const provinces = [{ code: 'A1', label: '甲省' }, { code: 'B2', label: '乙省' }];
const kinds = [
  { code: 'SFLP', label: '合伙企业', chooseProfit: false },
];
const prepared = { requestId: 'request-1', signRequest: 'isolated-sign-request' };
const deadline = Math.floor(Date.now() / 1000) + 600;
const receipt: Receipt = { institutionCid: 'institution-1', txHash: 'tx-1', finalizedBlockHash: 'block-1' };

function fixture(overrides: Partial<SelfRegistrationApi> = {}) {
  const api: SelfRegistrationApi = {
    checkTradeName: vi.fn(async () => ({ exists: false })),
    cities: vi.fn(async province => province === 'A1' ? [{ code: '001', label: '甲市' }] : [{ code: '002', label: '乙市' }]),
    cityRegistry: vi.fn(async (province, city) => ({
      cid: province + city,
      fullName: province === 'A1' ? '甲市注册局' : '乙市注册局',
    })),
    representative: vi.fn(async () => ({
      cid: 'person-cid',
      name: { familyName: '王', givenName: '民' },
      wallets: ['main-wallet', 'secondary-wallet'],
    })),
    administrator: vi.fn(async wallet => ({
      cid: wallet.replace('wallet-', ''),
      name: wallet === 'wallet-named-admin' ? { familyName: '李', givenName: '安' } : null,
      wallets: [wallet],
    })),
    approval: vi.fn<SelfRegistrationApi['approval']>(async ({ index, response }) => response
      ? { state: 'signed' } : { state: 'ready', signRequest: 'approval-' + index, expiresAt: deadline }),
    prepare: vi.fn(async () => prepared),
    submit: vi.fn<SelfRegistrationApi['submit']>(async () => ({ state: 'pending', txHash: receipt.txHash })),
    status: vi.fn<SelfRegistrationApi['status']>(async () => ({ state: 'pending', txHash: receipt.txHash })),
    ...overrides,
  };
  const onFinalized = vi.fn();
  const props = {
    api, kinds, provinces, onFinalized, moduleId: 'test-module', minimumAdministrators: 2,
  };
  return { api, onFinalized, props };
}

const typeInto = (label: string, value: string) => fireEvent.change(screen.getByLabelText(label, { exact: true }), { target: { value } });
const click = (name: string) => fireEvent.click(screen.getByRole('button', { name }));

async function selectCity(province = 'A1', city = '001', name = '甲市') {
  typeInto('所在省', province);
  await screen.findByRole('option', { name });
  typeInto('所在市', city);
  await screen.findByDisplayValue(name + '注册局');
}

async function completeForm() {
  typeInto('机构类型', 'SFLP');
  typeInto('商号', '测试机构');
  await selectCity();
  typeInto('法定代表人签名钱包', 'secondary-wallet');
  await screen.findByDisplayValue('王民');

}

const adminCards = () => screen.getAllByRole('article', { name: '系统管理员' });
const adminInput = (index: number, cid: string) => fireEvent.change(
  within(adminCards()[index]).getByLabelText('系统管理员签名钱包'), { target: { value: 'wallet-' + cid } },
);

async function fillAdmins(cids = ['named-admin', 'unnamed-admin']) {
  cids.forEach((cid, index) => adminInput(index, cid));
  await waitFor(() => cids.forEach((cid, index) =>
    expect(within(adminCards()[index]).getByLabelText('系统管理员身份CID号')).toHaveProperty('value', cid)));
}

async function scanSignature(title:string) {
  const dialog=within(await screen.findByRole('dialog',{name:new RegExp(title)}));
  expect(dialog.getByText('挑战二维码')).toBeTruthy();
  expect(dialog.queryByText('签名回执')).toBeNull();
  expect(dialog.queryByRole('textbox')).toBeNull();
  expect(dialog.queryByRole('button',{name:'提交签名'})).toBeNull();
  fireEvent.click(dialog.getByRole('button',{name:'开启扫码'}));
  fireEvent.click(await dialog.findByRole('button',{name:'模拟扫描签名二维码'}));
}

async function signAll() {
  for (const card of adminCards()) {
    const current = within(card);
    fireEvent.click(current.getByRole('button', { name: '扫码签名' }));
    await scanSignature('系统管理员登记确认');
    await current.findByText('已签名');
  }
  const representative = within(screen.getByRole('region', { name: '法定代表人' }));
  fireEvent.click(representative.getByRole('button', { name: '扫码签名' }));
  await scanSignature('法定代表人登记签名');
  expect(screen.getByRole('button',{name:'提交注册'})).toBeTruthy();
  await representative.findByText('已签名');
}

beforeEach(() => sessionStorage.clear());
afterEach(() => { cleanup(); vi.useRealTimers(); });

describe('私权机构自主注册', () => {
  it('仅在当前商号可用时开放抬头，并忽略迟到的查询结果', async () => {
    let reply!: (value: { exists: boolean }) => void;
    const checkTradeName = vi.fn<SelfRegistrationApi['checkTradeName']>(async name => {
      if (name === '原名称') return new Promise(resolve => { reply = resolve; });
      if (name === '故障名称') throw new Error('当前链上版本尚不支持商号查询');
      return name === '途遇科技' ? { exists: true, root: '途遇' } : { exists: false };
    });
    const { props } = fixture({ checkTradeName });
    render(<SelfRegistration {...props} />);
    const heading = screen.getByLabelText<HTMLSelectElement>('机构名称抬头');
    const searchStatus = within(screen.getByLabelText('商号').closest('label')!).getByRole('status');
    expect(searchStatus.textContent).toBe('请搜索');
    expect(heading.disabled).toBe(true);
    typeInto('商号', '原名称');
    expect(checkTradeName).not.toHaveBeenCalled();
    click('查询商号');
    expect(searchStatus.textContent).toBe('搜索中');
    expect(heading.disabled).toBe(true);
    typeInto('商号', '新名称');
    await act(async () => reply({ exists: false }));
    expect(checkTradeName.mock.calls[0][1].aborted).toBe(true);
    expect(searchStatus.textContent).toBe('请搜索');
    expect(heading.disabled).toBe(true);

    click('查询商号');
    await waitFor(() => expect(searchStatus.textContent).toBe('商号可用'));
    expect(heading.disabled).toBe(false);

    typeInto('商号', '途遇科技');
    expect(searchStatus.textContent).toBe('请搜索');
    expect(heading.disabled).toBe(true);
    click('查询商号');
    expect(await screen.findByText(/受注册商号保护（途遇）/u)).toBeTruthy();
    expect(searchStatus.textContent).toBe('商号不可用');
    expect(heading.disabled).toBe(true);
    expect(screen.queryByRole('button', {name:'上传商标证书'})).toBeNull();

    typeInto('商号', '故障名称');
    click('查询商号');
    expect(await screen.findByText('当前链上版本尚不支持商号查询')).toBeTruthy();
    expect(searchStatus.textContent).toBe('查询失败');
    expect(heading.disabled).toBe(true);
  });

  it('联动省市并丢弃前一省的迟到结果，属地市注册局只读', async () => {
    let finishFirst!: (value: { code: string; label: string }[]) => void;
    const { props } = fixture({
      cities: vi.fn<SelfRegistrationApi['cities']>(province => province === 'A1'
        ? new Promise(resolve => { finishFirst = resolve; })
        : Promise.resolve([{ code: '002', label: '乙市' }])),
    });
    render(<SelfRegistration {...props} />);
    typeInto('所在省', 'A1');
    await selectCity('B2', '002', '乙市');
    await act(async () => finishFirst([{ code: '001', label: '甲市' }]));
    const cities = screen.getByRole('combobox', { name: '所在市' });
    expect(within(cities).queryByRole('option', { name: '甲市' })).toBeNull();
    expect(screen.getByLabelText('所属市注册局')).toHaveProperty('readOnly', true);
    typeInto('所在省', '');
    expect(screen.getByLabelText('所属市注册局')).toHaveProperty('value', '');
    expect(cities).toHaveProperty('value', '');
  });

  it('机构信息标题在卡片内，必填星号只标记必填字段', () => {
    const { props } = fixture();
    render(<SelfRegistration {...props} />);
    const info = screen.getByRole('group', { name: '机构信息' });
    expect(within(info).getByRole('heading', { name: '机构信息' }).closest('.registration-card')).toBe(info);
    const marked = (input: HTMLElement) => Boolean(input.closest('label, .registration-wallet')?.querySelector('.registration-required'));
    for (const name of ['机构类型', '所在省', '所在市', '商号']) {
      expect(marked(within(info).getByLabelText(name))).toBe(true);
    }
    expect(marked(within(info).getByLabelText('所属市注册局'))).toBe(false);
    expect([...info.querySelectorAll('.registration-scope > label')].map(label => label.firstChild?.textContent))
      .toEqual(['机构类型', '所在省', '所在市', '所属市注册局']);
    expect([...info.querySelectorAll('.registration-names > label')])
      .toEqual(['商号', '机构名称抬头', '机构全称'].map(name => within(info).getByLabelText(name).closest('label')));
    expect(screen.queryByText('先选机构类型与所在地')).toBeNull();
    expect(screen.getAllByRole('button', { name: '扫描账户码' })).toHaveLength(3);
    expect(screen.getAllByRole('button', { name: '扫码签名' }).every(button => button.classList.contains('ant-btn-link')))
      .toBe(true);

    for (const name of ['法定代表人身份CID号', '法定代表人签名钱包']) {
      expect(marked(screen.getByLabelText(name))).toBe(true);
    }
    expect(marked(screen.getByLabelText('法定代表人姓名'))).toBe(false);
    for (const card of adminCards()) {
      const fields = within(card);
      const cid = fields.getByLabelText('系统管理员身份CID号');
      const name = fields.getByLabelText('系统管理员姓名');
      const wallet = fields.getByLabelText('系统管理员签名钱包');
      expect(marked(cid)).toBe(true);
      expect(marked(name)).toBe(false);
      expect(marked(wallet)).toBe(true);
      expect(cid.closest('[data-registration-fields]')).not.toBeNull();
      expect(cid.closest('[data-registration-fields]')).toBe(name.closest('[data-registration-fields]'));
      expect(wallet.closest('[data-registration-fields]')).toBe(cid.closest('[data-registration-fields]'));
    }
  });

  it('法代兼任系统管理员，无姓名管理员与新增管理员分别签名', async () => {
    const { api, props } = fixture();
    render(<SelfRegistration {...props} />);
    await completeForm();
    expect(screen.queryByLabelText('上级法人名称')).toBeNull();
    expect(screen.getByLabelText('法定代表人姓名')).toHaveProperty('readOnly', true);
    expect(adminCards()).toHaveLength(2);
    expect(screen.getByText("（每个机构至少添加2名系统管理员）")).toBeTruthy();
    expect(screen.queryByRole('button', { name: '删除管理员' })).toBeNull();
    click('添加管理员');
    expect(adminCards()).toHaveLength(3);
    const remove = within(adminCards()[2]).getByRole('button', { name: '删除管理员' });
    expect(remove.closest('header')).not.toBeNull();
    fireEvent.click(remove);
    expect(adminCards()).toHaveLength(2);
    click('添加管理员');
    expect(screen.getByLabelText('机构全称')).toHaveProperty('value', '甲甲测试机构合伙企业');
    click('查询商号');
    await screen.findByText('商号可用');
    typeInto('机构名称抬头', 'none');
    expect(within(screen.getByRole('group', { name: '机构信息' })).getByLabelText('机构全称')).toHaveProperty('value', '测试机构合伙企业');
    await fillAdmins(['named-admin', 'unnamed-admin', 'person-cid']);
    const named = within(adminCards()[0]);
    const unnamed = within(adminCards()[1]);
    expect(named.getByLabelText('系统管理员姓名')).toHaveProperty('readOnly', true);
    expect(named.getByLabelText('系统管理员姓名')).toHaveProperty('value', '李安');
    expect(unnamed.getByLabelText('系统管理员身份CID号')).toHaveProperty('readOnly', true);
    expect(unnamed.getByLabelText('系统管理员姓名')).toHaveProperty('readOnly', true);
    expect(unnamed.getByLabelText('系统管理员姓名')).toHaveProperty('value', '');
    expect(unnamed.getByRole('button', { name: '扫描账户码' })).toBeTruthy();
    await signAll();
    expect(api.approval).toHaveBeenCalledTimes(6);
    expect(api.prepare).toHaveBeenCalledWith({
      draft: expect.objectContaining({
        institution: 'SFLP', representativeCid: 'person-cid',
        administrators: ['named-admin', 'unnamed-admin', 'person-cid']
          .map(cid => ({ cid, wallet: 'wallet-' + cid })),
      }),
      expiresAt: deadline, approvals: Array(3).fill('isolated-signature'),
    });
    const back = screen.getByRole('button', { name: '返回修改' });
    expect(back.querySelector('img[alt=""]')?.getAttribute('src')).toBe(leftArrow);
    fireEvent.click(back);
    expect(screen.getByLabelText('机构全称')).toHaveProperty('value', '测试机构合伙企业');
    expect(screen.getByLabelText('商号').matches(':disabled')).toBe(false);
    expect(screen.queryByRole('button', { name: '返回修改' })).toBeNull();
    expect(api.submit).not.toHaveBeenCalled();
  }, 45_000);

  it('法代可以兼任，另一绑定钱包也不能占第二个系统管理员席位', async () => {
    const { props } = fixture({
      administrator: vi.fn(async wallet => ({ cid: 'person-cid', name: null, wallets: [wallet] })),
    });
    render(<SelfRegistration {...props}/>);
    await completeForm();
    adminInput(0, 'person-cid');
    await waitFor(() => expect(within(adminCards()[0]).getByLabelText('系统管理员身份CID号')).toHaveProperty('value', 'person-cid'));
    const card = within(adminCards()[1]);
    fireEvent.click(card.getByRole('button', { name: '模拟扫描同一人员的另一个钱包' }));
    expect((await card.findByRole('alert')).textContent).toContain('该人员已占用本岗位的其他席位');
    expect(card.getByLabelText('系统管理员签名钱包')).toHaveProperty('value', '');
    expect(card.getByLabelText('系统管理员身份CID号')).toHaveProperty('value', '');
  });

  it('管理员换钱包后清除旧姓名，扫码回填时单空姓名也保持空白', async () => {
    const { props } = fixture({
      administrator: vi.fn(async wallet => ({
        cid: wallet,
        name: wallet === 'wallet-named-admin' ? { familyName: '李', givenName: '安' } : { familyName: '', givenName: '安' },
        wallets: [wallet],
      })),
    });
    render(<SelfRegistration {...props} />);
    await completeForm();
    adminInput(0, 'named-admin');
    const card = within(adminCards()[0]);
    const name = card.getByLabelText('系统管理员姓名');
    expect(await card.findByDisplayValue('李安')).toBe(name);
    adminInput(0, 'other-admin');
    expect(name).toHaveProperty('value', '');
    fireEvent.click(card.getByRole('button', { name: '模拟扫描同一人员的另一个钱包' }));
    await waitFor(() => expect(card.getByLabelText('系统管理员身份CID号')).toHaveProperty('value', 'another-wallet'));
    expect(name).toHaveProperty('value', '');
    expect(name).toHaveProperty('readOnly', true);
  });

  it('无链上姓名的法代保留空白只读姓名并可生成原签名请求', async () => {
    const { props, api } = fixture({
      representative: vi.fn(async () => ({ cid: 'person-cid', name: null, wallets: ['secondary-wallet'] })),
    });
    render(<SelfRegistration {...props} />);
    typeInto('机构类型', 'SFLP');
    await selectCity();
    typeInto('商号', '测试机构');
    typeInto('法定代表人签名钱包', 'secondary-wallet');
    await screen.findByDisplayValue('person-cid');
    expect(screen.getByLabelText('法定代表人姓名')).toHaveProperty('readOnly', true);
    expect(screen.getByLabelText('法定代表人姓名')).toHaveProperty('value', '');
    await fillAdmins();
    await signAll();
    expect(api.prepare).toHaveBeenCalledWith(expect.objectContaining({
      draft: expect.objectContaining({ representativeCid: 'person-cid', signer: 'secondary-wallet' }),
    }));
  });

  it('自主注册不显示股份公司、分支机构和四类学校', async () => {
    const { api, props } = fixture();
    render(<SelfRegistration {...props} />);
    await completeForm();
    expect(screen.queryByRole('option', { name: /股份公司|分支|私立大学|教会大学|私立学校|教会学校/ })).toBeNull();
    expect(screen.queryByLabelText('上级法人身份CID号')).toBeNull();
    await fillAdmins();
    await signAll();
    expect(api.prepare).toHaveBeenCalledWith(expect.objectContaining({
      draft: expect.objectContaining({ institution: 'SFLP' }),
    }));
  });

  it('提交前保存原请求，断线刷新后只查该请求并回传最终结果', async () => {
    const submit = vi.fn<SelfRegistrationApi['submit']>(async () => { throw new Error('连接中断'); });
    const status = vi.fn<SelfRegistrationApi['status']>(async () => ({ state: 'pending', txHash: receipt.txHash }));
    const { props, onFinalized } = fixture({ submit, status });
    const first = render(<SelfRegistration {...props} />);
    await completeForm();
    await fillAdmins();
    await signAll();
    click('提交注册');
    await screen.findByText('连接中断');
    expect(sessionStorage.getItem('onapp:registration:test-module')).toBe(prepared.requestId);
    expect(onFinalized).not.toHaveBeenCalled();
    first.unmount();
    status.mockResolvedValue({ state: 'finalized', receipt });
    render(<SelfRegistration {...props} />);
    await screen.findByText(receipt.institutionCid);
    expect(status).toHaveBeenCalledWith(prepared.requestId);
    expect(submit).toHaveBeenCalledTimes(1);
    expect(onFinalized).toHaveBeenCalledExactlyOnceWith(receipt);
    expect(sessionStorage.getItem('onapp:registration:test-module')).toBeNull();
  });

  it('入池后等待最终确认，执行失败不会回传机构 CID', async () => {
    const { props, onFinalized } = fixture({
      status: vi.fn<SelfRegistrationApi['status']>(async () => ({ state: 'failed', message: '链上执行失败' })),
    });
    render(<SelfRegistration {...props} />);
    await completeForm();
    await fillAdmins();
    await signAll();
    click('提交注册');
    await screen.findByText('等待链上最终确认');
    await waitFor(() => expect(onFinalized).not.toHaveBeenCalled());
    await screen.findByText('链上执行失败', {}, { timeout: 3500 });
    expect(onFinalized).not.toHaveBeenCalled();
    expect(screen.queryByText(receipt.institutionCid)).toBeNull();
  }, 15_000);
});
