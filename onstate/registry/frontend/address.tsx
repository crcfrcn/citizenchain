import { OperationModal } from '@citizenchain/onstate-platform/controls/modalStack';
// 注册局公共地址工作台，负责按市查询和维护地址。
import React, { useEffect, useState } from 'react';
import { Button, Form, Input, InputNumber, Table } from 'antd';
import { adminHeaders, request } from '@citizenchain/onstate-platform/http';
import type { AdminAuth } from '@citizenchain/onstate-platform/authentication/types';
import { passkeySubmitHeaders } from '@citizenchain/onstate-platform/authentication/security';
import { DirectoryCard, DirectoryPager, directoryActionStyle, directoryListStyle } from '@citizenchain/onstate-platform/controls/cardStyles';
import { notice } from '@citizenchain/onstate-platform/controls/notice';

type Scope = { provinceCode: string; cityCode: string; townCode: string; q?: string };
type Address = {
  townCode: string;
  addressCode: number;
  addressName: string;
  addressNumber: string;
  addressDetail: string;
  postalCode: string;
  recordVersion: number;
};
type Page = { items: Address[]; pageSize: number; nextCursor?: number | null };
const emptyAddress = { addressNumber: '', addressDetail: '', postalCode: '', recordVersion: 0 };

export const AddressManageView: React.FC<{auth: AdminAuth; canWrite?: boolean}> = ({ auth, canWrite = false }) => {
  const [filters] = Form.useForm<Scope>();
  const [editor] = Form.useForm<Address>();
  const [scope, setScope] = useState<Scope>();
  const [cursors, setCursors] = useState([0]);
  const [result, setResult] = useState<{ auth: AdminAuth; scope: Scope; cursor: number; refresh: number; page?: Page }>();
  const [saving, setSaving] = useState(false);
  const [deleting, setDeleting] = useState(false);
  const [editing, setEditing] = useState<{ row?: Address; requestId: string }>();
  const [refresh, setRefresh] = useState(0);
  const city = scope && { provinceCode: scope.provinceCode, cityCode: scope.cityCode };
  const municipalArea = /^([A-Z]{2})([0-9]{3})-CREG[A-Z0-9]-/.exec(auth.institutionCidNumber);
  const canWriteCity = canWrite && !!city && (auth.institutionCode !== 'CREG' ||
    (city.provinceCode === municipalArea?.[1] && city.cityCode === municipalArea?.[2]));
  const cursor = cursors[cursors.length - 1];
  const currentResult = result?.auth === auth && result.scope === scope && result.cursor === cursor && result.refresh === refresh
    ? result : undefined;
  const listing = currentResult?.page;
  const nextCursor = listing?.nextCursor;
  const loading = !!scope && !currentResult;

  useEffect(() => {
    if (!scope) return;
    let current = true;
    const query = new URLSearchParams({ provinceCode: scope.provinceCode, cityCode: scope.cityCode, townCode: scope.townCode,
      q: scope.q ?? '', cursor: String(cursor) });
    const queryResult = { auth, scope, cursor, refresh };
    request<Page>(`/api/onstate/registry/address/items?${query}`, { headers: adminHeaders(auth) })
      .then(page => { if (current) setResult({ ...queryResult, page }); })
      .catch(() => { if (current) setResult(queryResult); });
    return () => { current = false; };
  }, [auth, scope, cursor, refresh]);

  async function synchronize() {
    if (!city) return;
    try {
      await request('/api/onstate/registry/address/sync', {
        method: 'POST', headers: { ...adminHeaders(auth), 'content-type': 'application/json' }, body: JSON.stringify(city),
      });
      setRefresh(value => value + 1);
    } catch { notice.error('地址同步失败'); }
  }

  function openEditor(row?: Address) {
    if (!canWriteCity) return;
    editor.resetFields();
    editor.setFieldsValue(row ?? emptyAddress);
    setEditing({ row, requestId: crypto.randomUUID() });
  }

  async function save(remove = false) {
    if (!canWriteCity || !city || !scope || !editing) return;
    const values = remove ? editing.row : await editor.validateFields().catch(() => undefined);
    if (!values) return;
    setSaving(true);
    try {
      const address = { ...emptyAddress, ...values, townCode: scope.townCode, recordVersion: editing.row?.recordVersion ?? 0 };
      const { synchronized } = await request<{ synchronized: boolean }>('/api/onstate/registry/address/edit', {
        method: 'POST',
        headers: await passkeySubmitHeaders(auth, { 'content-type': 'application/json' }),
        body: JSON.stringify({ city, requestId: editing.requestId, change: { address, previous: remove ? undefined : editing.row, remove } }),
      });
      setDeleting(false);
      setEditing(undefined);
      setRefresh(value => value + 1);
      notice.success(synchronized ? '已保存' : '已保存，等待本机同步');
    } catch { notice.error('地址保存失败'); }
    finally { setSaving(false); }
  }

  return <DirectoryCard title="地址库" actions={
    <Form form={filters} layout="inline" style={directoryActionStyle}
      onFinish={(value: Scope) => { setScope(value); setCursors([0]); setEditing(undefined); }}>
      <Form.Item name="provinceCode" rules={[{ required: true }]}><Input placeholder="省码" /></Form.Item>
      <Form.Item name="cityCode" rules={[{ required: true }]}><Input placeholder="市码" /></Form.Item>
      <Form.Item name="townCode" rules={[{ required: true }]}><Input placeholder="镇码" /></Form.Item>
      <Form.Item name="q"><Input placeholder="地址名称或编号" allowClear /></Form.Item>
      <Button htmlType="submit">查询</Button>
      <Button disabled={!scope} onClick={() => void synchronize()}>同步本市</Button>
      {canWriteCity && <Button onClick={() => openEditor()}>新增</Button>}
    </Form>
  }>
    <div style={directoryListStyle}>
    <Table<Address> className="onstate-directory-table" tableLayout="fixed" scroll={{ x: 780 }} dataSource={listing?.items ?? []} loading={loading} pagination={false}
      locale={{ emptyText: currentResult && !listing ? <Button onClick={() => setRefresh(value => value + 1)}>查询失败，重试</Button> : undefined }}
      rowKey={row => JSON.stringify([row.townCode, row.addressCode, row.addressNumber, row.addressDetail])}
      columns={[
        { title: '代码', dataIndex: 'addressCode' },
        { title: '名称', dataIndex: 'addressName' },
        { title: '编号', dataIndex: 'addressNumber' },
        { title: '详细地址', dataIndex: 'addressDetail' },
        { title: '邮编', dataIndex: 'postalCode' },
        ...(canWriteCity ? [{ title: '操作', render: (_: unknown, row: Address) => <Button onClick={() => openEditor(row)}>编辑</Button> }] : []),
      ]} />
    <DirectoryPager page={cursors.length} first={() => setCursors([0])} previous={() => setCursors(values => values.length > 1 ? values.slice(0,-1) : values)}
      busy={loading} next={nextCursor == null ? undefined : () => setCursors(values => [...values, nextCursor])} />
    </div>
    <OperationModal directCancel open={canWriteCity && !!editing} title={editing?.row ? '编辑地址' : '新增地址'} confirmLoading={saving}
      onCancel={() => setEditing(undefined)} onOk={() => void save()}
    >
      {editing?.row && <Button danger disabled={saving} onClick={() => setDeleting(true)}>删除</Button>}
      <Form<Address> form={editor} layout="vertical" preserve={false}>
        <Form.Item name="addressCode" label="代码" rules={[{ required: true }]}><InputNumber min={1} max={9999} disabled={!!editing?.row} /></Form.Item>
        <Form.Item name="addressName" label="名称" rules={[{ required: true }]}><Input /></Form.Item>
        <Form.Item name="addressNumber" label="编号"><Input /></Form.Item>
        <Form.Item name="addressDetail" label="详细地址"><Input /></Form.Item>
        <Form.Item name="postalCode" label="邮编" rules={[{ pattern: /^\d{6}$/ }]}><Input maxLength={6} /></Form.Item>
      </Form>
    </OperationModal>
    {deleting && editing?.row && <OperationModal directCancel open title="删除地址" dismissible confirmLoading={saving}
      onCancel={() => setDeleting(false)} onOk={() => void save(true)}
      okText="删除" okButtonProps={{ danger: true }}><p>{editing.row.addressName}</p></OperationModal>}
  </DirectoryCard>;
};
