import React from 'react';
import { adminHeaders, request } from '@gmb/onchina-platform/http';
import type { AdminAuth } from '@gmb/onchina-platform/authentication/types';
import { useEffect, useMemo, useState } from 'react';
import { Button, Form, Input, Select, Space, Table, Typography } from 'antd';
import { CopyOutlined, ReloadOutlined } from '@ant-design/icons';
import { DirectoryCard, DirectoryPager, directoryActionStyle, directoryListStyle, useDirectoryCursor, useDirectorySize } from '@gmb/onchina-platform/controls/cardStyles';
import { notice } from '@gmb/onchina-platform/controls/notice';

// 调用地址名称、地址列表和变更签名准备接口。 / Call the address name, address list and change signature preparation interface.


export type AddressNameRow = {
  provinceCode: string;
  cityCode: string;
  townCode: string;
  addressNameCode: string;
  addressName: string;
  addressCount: number;
};

export type AddressRow = {
  provinceCode: string;
  cityCode: string;
  townCode: string;
  addressNameCode: string;
  addressName: string;
  addressLocalNo: string;
  addressDetail: string;
  sortOrder: number;
};

export type AddressPage<T> = {
  items: T[];
  pageSize: number;
  nextCursor?: number | null;
  hasMore: boolean;
};

export type AddressChainAction =
  | 'set_catalog_version'
  | 'set_address_name'
  | 'remove_address_name'
  | 'set_address'
  | 'remove_address';

export type AddressChainCallInput = {
  actorRoleCode: string;
  action: AddressChainAction;
  catalogVersion?: string;
  catalogHash?: string;
  provinceCode?: string;
  cityCode?: string;
  townCode?: string;
  addressNameCode?: string;
  addressName?: string;
  addressLocalNo?: string;
  addressDetail?: string;
};

export type AddressChainCallOutput = {
  action: number;
  palletIndex: number;
  callIndex: number;
  callDataHex: string;
  reviewTitle: string;
};

function scopeQuery(params: {
  provinceCode: string;
  cityCode: string;
  townCode: string;
  addressNameCode?: string;
  cursor?: number | null;
  pageSize?: number;
  q?: string;
}) {
  const q = new URLSearchParams();
  q.set('provinceCode', params.provinceCode);
  q.set('cityCode', params.cityCode);
  q.set('townCode', params.townCode);
  if (params.addressNameCode) q.set('addressNameCode', params.addressNameCode);
  if (typeof params.cursor === 'number') q.set('cursor', String(params.cursor));
  if (params.pageSize) q.set('pageSize', String(params.pageSize));
  if (params.q) q.set('q', params.q);
  return q.toString();
}

export async function listAddressNames(
  auth: AdminAuth,
  params: { provinceCode: string; cityCode: string; townCode: string; cursor?: number | null; pageSize?: number; q?: string },
): Promise<AddressPage<AddressNameRow>> {
  return request<AddressPage<AddressNameRow>>(
    `/api/admin/address/names?${scopeQuery(params)}`,
    { method: 'GET', headers: adminHeaders(auth) },
  );
}

export async function listAddressItems(
  auth: AdminAuth,
  params: {
    provinceCode: string;
    cityCode: string;
    townCode: string;
    addressNameCode: string;
    cursor?: number | null;
    pageSize?: number;
    q?: string;
  },
): Promise<AddressPage<AddressRow>> {
  return request<AddressPage<AddressRow>>(
    `/api/admin/address/items?${scopeQuery(params)}`,
    { method: 'GET', headers: adminHeaders(auth) },
  );
}

export async function prepareAddressChainCall(
  auth: AdminAuth,
  input: AddressChainCallInput,
): Promise<AddressChainCallOutput> {
  return request<AddressChainCallOutput>('/api/admin/address/chain-call', {
    method: 'POST',
    headers: { ...adminHeaders(auth), 'content-type': 'application/json' },
    body: JSON.stringify(input),
  });
}

// 查询镇下地址并呈现范围选择和链上地址变更准备界面。 / Query the address under the town and present the range selection and on-chain address change preparation interface.


type Props = {
  auth: AdminAuth;
};

type ScopeForm = {
  provinceCode: string;
  cityCode: string;
  townCode: string;
  q?: string;
};

const emptyScope: ScopeForm = {
  provinceCode: '',
  cityCode: '',
  townCode: '',
};

export const AddressManageView: React.FC<Props> = ({ auth }) => {
  const [scopeForm] = Form.useForm<ScopeForm>();
  const [chainForm] = Form.useForm();
  const [scope, setScope] = useState<ScopeForm>(emptyScope);
  const [names, setNames] = useState<AddressNameRow[]>([]);
  const [items, setItems] = useState<AddressRow[]>([]);
  const [selectedName, setSelectedName] = useState<AddressNameRow | null>(null);
  const [loadingNames, setLoadingNames] = useState(false);
  const [loadingItems, setLoadingItems] = useState(false);
  const [callData, setCallData] = useState('');
  const [namesNext, setNamesNext] = useState<number>();
  const [itemsNext, setItemsNext] = useState<number>();
  const { frame: namesFrame, size: namesSize } = useDirectorySize();
  const { frame: itemsFrame, size: itemsSize } = useDirectorySize();
  const namesPager = useDirectoryCursor<number>(JSON.stringify([auth.accessToken, scope, namesSize]));
  const [itemsSearch, setItemsSearch] = useState('');
  const [itemsQuery, setItemsQuery] = useState('');
  const itemsPager = useDirectoryCursor<number>(JSON.stringify([auth.accessToken, scope, selectedName?.addressNameCode, itemsSize, itemsQuery]));


  useEffect(() => {
    scopeForm.setFieldsValue(emptyScope);
    chainForm.resetFields();
    setScope(emptyScope);
    setNames([]);
    setItems([]);
    setSelectedName(null);
    setCallData('');
  }, [auth.accountId]);

  const scopeReady = useMemo(
    () => Boolean(scope.provinceCode && scope.cityCode && scope.townCode),
    [scope],
  );

  useEffect(() => {
    if (!scopeReady) return;
    let active = true;
    setLoadingNames(true);
    setNamesNext(undefined);
    listAddressNames(auth, { ...scope, pageSize: namesSize, cursor: namesPager.cursor }).then(page => {
      if (!active) return;
      setNames(page.items);
      setNamesNext(page.nextCursor ?? undefined);
    }).catch(err => {
      if (active) { setNames([]); notice.error(err, '地址名称查询失败'); }
    }).finally(() => { if (active) setLoadingNames(false); });
    return () => { active = false; };
  }, [auth, scope, scopeReady, namesSize, namesPager.cursor]);

  useEffect(() => {
    setItemsNext(undefined);
    if (!selectedName) return;
    let active = true;
    setLoadingItems(true);
    listAddressItems(auth, {
      provinceCode: selectedName.provinceCode, cityCode: selectedName.cityCode, townCode: selectedName.townCode,
      addressNameCode: selectedName.addressNameCode, pageSize: itemsSize, cursor: itemsPager.cursor, q: itemsQuery,
    }).then(page => {
      if (!active) return;
      setItems(page.items);
      setItemsNext(page.nextCursor ?? undefined);
    }).catch(err => {
      if (active) { setItems([]); notice.error(err, '完整地址查询失败'); }
    }).finally(() => { if (active) setLoadingItems(false); });
    return () => { active = false; };
  }, [auth, selectedName, itemsSize, itemsPager.cursor, itemsQuery]);

  const selectName = (row: AddressNameRow) => {
    setSelectedName(row);
    setItems([]);
    setItemsSearch('');
    setItemsQuery('');
    itemsPager.first();
    chainForm.setFieldsValue({
      provinceCode: row.provinceCode, cityCode: row.cityCode, townCode: row.townCode,
      addressNameCode: row.addressNameCode, addressName: row.addressName,
    });
  };

  const onScopeFinish = (values: ScopeForm) => {
    const next = { provinceCode: values.provinceCode.trim(), cityCode: values.cityCode.trim(),
      townCode: values.townCode.trim(), q: values.q?.trim() };
    setScope(next);
    setSelectedName(null);
    setItems([]);
    setItemsSearch('');
    setItemsQuery('');
    setLoadingItems(false);
    namesPager.first();
    chainForm.setFieldsValue(next);
  };

  const onPrepareChainCall = async () => {
    const values = await chainForm.validateFields();
    try {
      const output = await prepareAddressChainCall(auth, {
        actorRoleCode: values.actorRoleCode,
        action: values.action as AddressChainAction,
        catalogVersion: values.catalogVersion,
        catalogHash: values.catalogHash,
        provinceCode: values.provinceCode,
        cityCode: values.cityCode,
        townCode: values.townCode,
        addressNameCode: values.addressNameCode,
        addressName: values.addressName,
        addressLocalNo: values.addressLocalNo,
        addressDetail: values.addressDetail,
      });
      setCallData(output.callDataHex);
      notice.success('链上调用已生成');
    } catch (err) {
      notice.error(err, '生成链上调用失败');
    }
  };

  return (
    <DirectoryCard title="地址库" actions={
      <div style={directoryActionStyle}>
      <Form
        form={scopeForm}
        layout="inline"
        onFinish={onScopeFinish}
        style={directoryActionStyle}
      >
        <Form.Item name="provinceCode" style={{ margin: 0 }} rules={[{ required: true, message: '请输入省码' }]}>
          <Input placeholder="省码" style={{ width: 120 }} />
        </Form.Item>
        <Form.Item name="cityCode" style={{ margin: 0 }} rules={[{ required: true, message: '请输入市码' }]}>
          <Input placeholder="市码" style={{ width: 120 }} />
        </Form.Item>
        <Form.Item name="townCode" style={{ margin: 0 }} rules={[{ required: true, message: '请输入镇码' }]}>
          <Input placeholder="镇码" style={{ width: 120 }} />
        </Form.Item>
        <Form.Item name="q" style={{ margin: 0 }}>
          <Input placeholder="地址名称或编号" allowClear />
        </Form.Item>
        <Form.Item style={{ margin: 0 }}>
          <Button type="primary" htmlType="submit" icon={<ReloadOutlined />}>
            查询
          </Button>
        </Form.Item>
      </Form>
      <Input.Search aria-label="查询详细地址" placeholder="查询详细地址" allowClear
        style={{ width: 220 }} disabled={!selectedName} value={itemsSearch} onChange={event => setItemsSearch(event.target.value)}
        onSearch={value => { setItemsQuery(value.trim()); itemsPager.first(); }} />
      </div>
    }>

      <div style={{ display: 'grid', gridTemplateColumns: 'minmax(220px, 360px) minmax(0, 1fr)', gap: 16, flex: 1 }}>
        <div ref={namesFrame} style={directoryListStyle}>
        <Table<AddressNameRow> className="onchina-directory-table" tableLayout="fixed"
          rowKey={(row) => row.addressNameCode}
          size="small"
          loading={loadingNames}
          dataSource={names}
          pagination={false}
          onRow={(record) => ({ onClick: () => selectName(record) })}
          columns={[
            { title: '编号', dataIndex: 'addressNameCode', width: 72 },
            { title: '名称', dataIndex: 'addressName' },
            { title: '地址数', dataIndex: 'addressCount', width: 76 },
          ]}
        />
        <DirectoryPager page={namesPager.page} first={namesPager.first} previous={namesPager.previous}
          busy={loadingNames} next={namesNext !== undefined ? () => namesPager.next(namesNext) : undefined} />
        </div>
        <div ref={itemsFrame} style={directoryListStyle}>
        <Table<AddressRow> className="onchina-directory-table" tableLayout="fixed"
          rowKey={(row) => `${row.addressNameCode}-${row.addressLocalNo}-${row.addressDetail}`}
          size="small"
          loading={loadingItems}
          dataSource={items}
          pagination={false}
          columns={[
            { title: '名称编号', dataIndex: 'addressNameCode', width: 92 },
            { title: '名称', dataIndex: 'addressName', width: 160 },
            { title: '地址号', dataIndex: 'addressLocalNo', width: 96 },
            { title: '详细地址', dataIndex: 'addressDetail' },
          ]}
        />
        <DirectoryPager page={itemsPager.page} first={itemsPager.first} previous={itemsPager.previous}
          busy={loadingItems} next={itemsNext !== undefined ? () => itemsPager.next(itemsNext) : undefined} />
        </div>
      </div>

      <div style={{ marginTop: 18, borderTop: '1px solid #e5e7eb', paddingTop: 16 }}>
        <Typography.Title level={5} style={{ marginTop: 0 }}>
          链上地址变更
        </Typography.Title>
        <Form
          form={chainForm}
          layout="vertical"
          initialValues={{ action: 'set_address' }}
        >
          <div style={{ display: 'grid', gridTemplateColumns: 'repeat(4, minmax(150px, 1fr))', gap: 12 }}>
            <Form.Item
              name="actorRoleCode"
              label="任职岗位码"
              rules={[{ required: true, message: '请输入当前任职岗位码' }]}
            >
              <Input placeholder="岗位码" maxLength={64} />
            </Form.Item>
            <Form.Item name="action" label="动作" rules={[{ required: true }]}>
              <Select
                options={[
                  { label: '设置地址库版本', value: 'set_catalog_version' },
                  { label: '设置地址名称', value: 'set_address_name' },
                  { label: '删除地址名称', value: 'remove_address_name' },
                  { label: '设置完整地址', value: 'set_address' },
                  { label: '删除完整地址', value: 'remove_address' },
                ]}
              />
            </Form.Item>
            <Form.Item name="provinceCode" label="省码">
              <Input placeholder={scope.provinceCode || '省码'} disabled={!scopeReady} />
            </Form.Item>
            <Form.Item name="cityCode" label="市码">
              <Input placeholder={scope.cityCode || '市码'} disabled={!scopeReady} />
            </Form.Item>
            <Form.Item name="townCode" label="镇码">
              <Input placeholder={scope.townCode || '镇码'} disabled={!scopeReady} />
            </Form.Item>
            <Form.Item name="addressNameCode" label="地址名称编号">
              <Input placeholder={selectedName?.addressNameCode || '001'} />
            </Form.Item>
            <Form.Item name="addressName" label="地址名称">
              <Input placeholder={selectedName?.addressName || '国酒路'} />
            </Form.Item>
            <Form.Item name="addressLocalNo" label="地址号">
              <Input placeholder="0001" />
            </Form.Item>
            <Form.Item name="addressDetail" label="详细地址">
              <Input placeholder="可为空" />
            </Form.Item>
            <Form.Item name="catalogVersion" label="地址库版本">
              <Input placeholder="v1.0.0" />
            </Form.Item>
            <Form.Item name="catalogHash" label="地址库哈希">
              <Input placeholder="默认使用当前 china.sqlite 哈希" />
            </Form.Item>
          </div>
          <Space>
            <Button type="primary" onClick={onPrepareChainCall}>
              生成调用
            </Button>
            <Button
              icon={<CopyOutlined />}
              disabled={!callData}
              onClick={() => {
                navigator.clipboard.writeText(callData);
                notice.success('已复制');
              }}
            >
              复制
            </Button>
          </Space>
          {callData && (
            <Input.TextArea
              value={callData}
              readOnly
              rows={4}
              style={{ marginTop: 12, fontFamily: 'monospace' }}
            />
          )}
        </Form>
      </div>
    </DirectoryCard>
  );
};
