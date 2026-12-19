import React from 'react';
import { act, cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import SelfRegistration, { type Receipt, type SelfRegistrationApi } from './self';

const provinces = [{ code: 'A1', label: '甲省' }, { code: 'B2', label: '乙省' }];
const kinds = [
  { code: 'SFLP', label: '合伙企业', branch: false, chooseProfit: false },
  { code: 'UNIN', label: '非法人分支', branch: true, chooseProfit: false },
];
const prepared = { requestId: 'request-1', signRequest: 'isolated-sign-request' };
const receipt: Receipt = { institutionCid: 'institution-1', txHash: 'tx-1', finalizedBlockHash: 'block-1' };

function fixture(overrides: Partial<SelfRegistrationApi> = {}) {
  const api: SelfRegistrationApi = {
    cities: vi.fn(async province => province === 'A1' ? [{ code: '001', label: '甲市' }] : [{ code: '002', label: '乙市' }]),
    cityRegistry: vi.fn(async (province, city) => ({
      cid: province + city,
      fullName: province === 'A1' ? '甲市注册局' : '乙市注册局',
    })),
    parent: vi.fn(async cid => ({ cid, fullName: '上级法人机构' })),
    representative: vi.fn(async cid => ({
      cid,
      name: { familyName: '王', givenName: '民' },
      wallets: ['main-wallet', 'secondary-wallet'],
    })),
    administrator: vi.fn(async cid => ({
      cid,
      name: cid === 'named-admin' ? { familyName: '李', givenName: '安' } : null,
      wallets: [],
    })),
    prepare: vi.fn(async () => prepared),
    submit: vi.fn<SelfRegistrationApi['submit']>(async () => ({ state: 'pending', txHash: receipt.txHash })),
    status: vi.fn<SelfRegistrationApi['status']>(async () => ({ state: 'pending', txHash: receipt.txHash })),
    ...overrides,
  };
  const onFinalized = vi.fn();
  const props = {
    api, kinds, provinces, onFinalized, moduleId: 'test-module',
    renderSign: (_: string, onSigned: (response: string) => void) =>
      <button type="button" onClick={() => onSigned('isolated-signature')}>提交签名</button>,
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

async function completeForm(branch = false) {
  typeInto('机构类型', branch ? 'UNIN' : 'SFLP');
  ['机构全称', '机构简称', '中文全称', '中文简称', '英文全称', '英文简称']
    .forEach((name, index) => typeInto(name, '机构' + index));
  await selectCity();
  typeInto('法定代表人 CID', 'person-cid');
  click('查询法定代表人');
  await screen.findByDisplayValue('王民');
  typeInto('签名钱包', 'secondary-wallet');
  if (branch) {
    typeInto('上级法人 CID', 'parent-cid');
    fireEvent.blur(screen.getByLabelText('上级法人 CID'));
    await screen.findByDisplayValue('上级法人机构');
  }
}

beforeEach(() => sessionStorage.clear());
afterEach(() => { cleanup(); vi.useRealTimers(); });

describe('私权机构自主注册', () => {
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

  it('分支回填上级，法代姓名锁定，管理员按姓名或管理员显示', async () => {
    const { api, props } = fixture();
    render(<SelfRegistration {...props} />);
    await completeForm(true);
    expect(screen.getByLabelText('上级法人名称')).toHaveProperty('readOnly', true);
    expect(screen.getByLabelText('法定代表人姓名')).toHaveProperty('readOnly', true);
    typeInto('首任系统管理员 CID', 'named-admin');
    click('添加管理员');
    await screen.findByText('李安 named-admin');
    typeInto('首任系统管理员 CID', 'unnamed-admin');
    click('添加管理员');
    await screen.findByText('管理员 unnamed-admin');
    typeInto('首任系统管理员 CID', 'unnamed-admin');
    click('添加管理员');
    await screen.findByText('系统管理员 CID 重复');
    click('生成签名请求');
    await screen.findByRole('button', { name: '提交签名' });
    expect(api.prepare).toHaveBeenCalledWith({
      names: ['机构0', '机构1', '机构2', '机构3', '机构4', '机构5'],
      institution: 'UNIN', profitable: undefined, province: 'A1', city: '001', parentCid: 'parent-cid',
      representativeCid: 'person-cid', signer: 'secondary-wallet', administrators: ['named-admin', 'unnamed-admin'],
    });
  });

  it('切换机构类型会清除已选的上级法人', async () => {
    const { api, props } = fixture();
    render(<SelfRegistration {...props} />);
    await completeForm(true);
    typeInto('机构类型', 'SFLP');
    expect(screen.queryByLabelText('上级法人 CID')).toBeNull();
    click('生成签名请求');
    await screen.findByRole('button', { name: '提交签名' });
    expect(api.prepare).toHaveBeenCalledWith(expect.objectContaining({ institution: 'SFLP', parentCid: undefined }));
  });

  it('提交前保存原请求，断线刷新后只查该请求并回传最终结果', async () => {
    const submit = vi.fn<SelfRegistrationApi['submit']>(async () => { throw new Error('连接中断'); });
    const status = vi.fn<SelfRegistrationApi['status']>(async () => ({ state: 'pending', txHash: receipt.txHash }));
    const { props, onFinalized } = fixture({ submit, status });
    const first = render(<SelfRegistration {...props} />);
    await completeForm();
    click('生成签名请求');
    await screen.findByRole('button', { name: '提交签名' });
    click('提交签名');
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
    click('生成签名请求');
    await screen.findByRole('button', { name: '提交签名' });
    click('提交签名');
    await screen.findByText('等待链上最终确认');
    await waitFor(() => expect(onFinalized).not.toHaveBeenCalled());
    await screen.findByText('链上执行失败', {}, { timeout: 3500 });
    expect(onFinalized).not.toHaveBeenCalled();
    expect(screen.queryByText(receipt.institutionCid)).toBeNull();
  });
});
