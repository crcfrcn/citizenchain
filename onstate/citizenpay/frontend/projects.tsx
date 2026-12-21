import { Alert, Button, Form, Input, Modal, Select, Space, Table } from 'antd';
import { useCallback, useEffect, useState } from 'react';
import type { MerchantRequest } from './panel';
import { DirectoryCard, DirectoryPager, DirectorySearch, directoryListStyle, useDirectoryCursor, useDirectorySize } from '@citizenchain/onstate-platform/controls/cardStyles';

type Mode = 'once' | 'monthly' | 'yearly';
type Fields = { name: string; amount: string; mode: Mode };
type Project = Fields & { id: string; revision: number };

const options = [
  { value: 'once', label: '按次' },
  { value: 'monthly', label: '按月' },
  { value: 'yearly', label: '按年' },
] as const;

export function Projects({ call, compatible, canOperate = true }: { call: MerchantRequest; compatible: boolean; canOperate?: boolean }) {
  const [form] = Form.useForm<Fields>();
  const [projects, setProjects] = useState<Project[]>([]);
  const [editing, setEditing] = useState<Project>();
  const [formOpen, setFormOpen] = useState(false);
  const [search, setSearch] = useState('');
  const [keyword, setKeyword] = useState('');
  const { frame, size } = useDirectorySize();
  const pager = useDirectoryCursor<number>(JSON.stringify([keyword, size]));
  const offset = pager.cursor ?? 0;
  const matching = projects.filter(item => item.name.toLowerCase().includes(keyword.toLowerCase()));
  const [busy, setBusy] = useState(false);
  const [busyRequest, setBusyRequest] = useState<string>();
  const [published, setPublished] = useState<string>();
  const [error, setError] = useState('');
  const load = useCallback(async (signal?: AbortSignal) => {
    try {
      const data = await call<Project[]>('projects', { signal });
      if (!signal?.aborted) setProjects(data);
    } catch (err) {
      if (!signal?.aborted) setError(err instanceof Error ? err.message : '读取收款项目失败');
    }
  }, [call]);
  useEffect(() => {
    const abort = new AbortController();
    void load(abort.signal);
    return () => abort.abort();
  }, [load]);

  async function save(fields: Fields) {
    if (!canOperate || busy) return;
    setBusy(true);
    setError('');
    try {
      await call<Project>('projects', {
        method: 'POST',
        body: JSON.stringify({ ...fields, id: editing?.id, revision: editing?.revision }),
      });
      setEditing(undefined);
      setFormOpen(false);
      form.resetFields();
      await load();
    } catch (err) {
      setError(err instanceof Error ? err.message : '保存收款项目失败');
    } finally {
      setBusy(false);
    }
  }

  async function prepare(id: string) {
    if (!canOperate || busyRequest) return;
    setBusyRequest(id);
    setError('');
    try {
      const data = await call<unknown>(`projects/${encodeURIComponent(id)}/request`, { method: 'POST' });
      setPublished(JSON.stringify(data, null, 2));
    } catch (err) {
      setError(err instanceof Error ? err.message : '生成付款请求失败');
    } finally {
      setBusyRequest(undefined);
    }
  }

  const openForm = (project?: Project) => {
    form.resetFields();
    setEditing(project);
    if (project) form.setFieldsValue(project);
    setFormOpen(true);
  };

  return <DirectoryCard title="收款项目" actions={
    <DirectorySearch label="查询收款项目" placeholder="请输入收款项目名称"
      value={search} onChange={setSearch} onSearch={value => { setKeyword(value); pager.first(); }}
      onCreate={canOperate ? () => openForm() : undefined} />
  }>
    <div ref={frame} style={directoryListStyle}>
      {error && <Alert type="error" showIcon message={error} />}
      <Table<Project> rowKey="id" dataSource={matching.slice(offset, offset + size)}
        className="onstate-directory-table" tableLayout="fixed" pagination={false}
        scroll={{ x: 600 }} locale={{ emptyText: '暂无收款项目' }} columns={[
          { title: '收款名称', dataIndex: 'name', ellipsis: true },
          { title: '价格（分）', dataIndex: 'amount', width: 110, ellipsis: true },
          { title: '收款方式', width: 100, render: (_, item) => options.find(option => option.value === item.mode)?.label ?? item.mode },
          ...(canOperate ? [{ title: '操作', width: 215, render: (_: unknown, item: Project) => <Space>
            <Button size="small" onClick={() => openForm(item)}>编辑</Button>
            <Button size="small" disabled={!compatible || !!busyRequest} loading={busyRequest === item.id}
              onClick={() => void prepare(item.id)}>生成付款请求</Button>
          </Space> }] : []),
        ]} />
      <DirectoryPager page={pager.page} first={pager.first} previous={pager.previous}
        next={offset + size < matching.length ? () => pager.next(offset + size) : undefined} />
    </div>
    <Modal title={editing ? '编辑收款项目' : '创建收款项目'} open={canOperate && formOpen} forceRender
      onCancel={() => { if (!busy) setFormOpen(false); }} onOk={() => form.submit()} confirmLoading={busy}
      okText={editing ? '保存修改' : '创建收款项目'}>
      <Form form={form} layout="vertical" onFinish={save} initialValues={{ mode: 'once' }}>
        <Form.Item name="name" label="收款名称" rules={[{ required: true, whitespace: true, max: 120 }]}>
          <Input />
        </Form.Item>
        <Form.Item name="amount" label="价格（分）" rules={[{ required: true, pattern: /^[0-9]*[1-9][0-9]*$/, message: '请输入正整数金额' }]}>
          <Input inputMode="numeric" maxLength={39} />
        </Form.Item>
        <Form.Item name="mode" label="收款方式" rules={[{ required: true }]}>
          <Select options={[...options]} />
        </Form.Item>
      </Form>
    </Modal>
    <Modal title="付款请求" open={published !== undefined} onCancel={() => setPublished(undefined)} footer={null}>
      <Input.TextArea readOnly autoSize value={published} aria-label="付款请求数据" />
    </Modal>
  </DirectoryCard>;
}
