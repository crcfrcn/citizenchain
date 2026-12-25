import { useEffect, useState } from 'react';
import { Alert, Button, Card, Checkbox, Form, Input, Modal, Select, Space, Table, Typography } from 'antd';
import type { AdminAuth } from './auth';
import { passkeySubmitHeaders } from './auth';
import { adminRequest } from './http';
import { notice, type DirectoryCard } from './controls';
import { useChainSign } from './exchange';
import { configurationCanSubmit } from './orgs';

const endpoint = '/api/admin/institution/local-roles';
const permissions = [
  { value: 'VIEW_LOCAL_ROLES', label: '查看本节点岗位和人员' },
  { value: 'VIEW_INSTITUTION_PROFILE', label: '查看本机构信息' },
];

type LocalRole = { code: string; name: string; people: string[]; permissions: string[] };
type Change = { kind: 'save'; create: boolean; role: LocalRole } | { kind: 'delete'; code: string };
type Signer = { roleCode: string; personCid: string };
type Proof = Signer & { accountId: string; signature: string };
type Review = { draft: unknown; signers: Signer[]; minimumAdministrators: number };

function post<T>(auth: AdminAuth, path: string, body: unknown, headers: HeadersInit = {'Content-Type': 'application/json'}) {
  return adminRequest<T>(endpoint + path, auth, { method: 'POST', headers, body: JSON.stringify(body) });
}

export function LocalRolesPanel({ auth, editable = true, createOnOpen = false, frame: Frame, actions }: {
  auth: AdminAuth; editable?: boolean; createOnOpen?: boolean; frame?: typeof DirectoryCard; actions?: React.ReactNode;
}) {
  const [roles, setRoles] = useState<LocalRole[]>([]);
  const [error, setError] = useState<unknown>();
  const [reload, setReload] = useState(0);
  const [editor, setEditor] = useState<LocalRole>();
  const [people, setPeople] = useState('');
  const [change, setChange] = useState<Change>();
  const [review, setReview] = useState<Review>();
  const [proofs, setProofs] = useState<Proof[]>([]);
  const [busy, setBusy] = useState(false);
  const [selectedWallet, setSelectedWallet] = useState('');
  const [selectedRole, setSelectedRole] = useState<string>();
  const { signChain, chainSignModal } = useChainSign('签署本节点岗位配置');
  const canEdit = editable && auth.roleCodes.some(role => role === 'LR' || role === 'SYSTEM_ADINISTRATOR');
  useEffect(() => {
    const request = new AbortController();
    setError(undefined);
    adminRequest<LocalRole[]>(endpoint, auth, { signal: request.signal })
      .then(value => { if (!request.signal.aborted) setRoles(value); })
      .catch(failure => { if (!request.signal.aborted) setError(failure); });
    return () => request.abort();
  }, [auth, reload]);

  const begin = (role?: LocalRole) => {
    setEditor(role ?? { code: '', name: '', permissions: [], people: [] });
    setPeople(role?.people.join('\n') ?? '');
  };

  useEffect(() => {
    if (createOnOpen && canEdit) begin();
  }, [createOnOpen, canEdit]);

  async function prepare(next: Change) {
    if (busy) return;
    setBusy(true);
    try {
      const value = await post<Review>(auth, '/review', next);
      setReview(value);
      setChange(next);
      setProofs([]);
      setSelectedWallet('');
      setSelectedRole(value.signers.find(signer => signer.personCid === auth.personCid && auth.roleCodes.includes(signer.roleCode))?.roleCode);
      setEditor(undefined);
    } catch (failure) {
      notice.error(failure, '岗位审阅失败');
    } finally { setBusy(false); }
  }

  async function approve(signer: Signer) {
    if (!review || busy) return;
    setBusy(true);
    try {
      const own = signer.personCid === auth.personCid;
      const wallet = own ? auth.accountId : selectedWallet.trim() || undefined;
      const pending = await post<{ requestId: string; signRequest: string }>(
        auth, '/sign', { draft: review.draft, ...signer, accountId: wallet },
      );
      const signed = await signChain(pending.requestId, pending.signRequest);
      setProofs(previous => [...previous.filter(p => p.personCid !== signer.personCid || p.roleCode !== signer.roleCode),
        { ...signer, accountId: signed.accountId, signature: signed.signature }]);
    } catch (failure) {
      notice.error(failure, '岗位签署失败');
    } finally { setBusy(false); }
  }

  const own = review?.signers.filter(signer => signer.personCid === auth.personCid && auth.roleCodes.includes(signer.roleCode)) ?? [];
  const submitter = own.find(signer => signer.roleCode === selectedRole);
  const ready = !!review && configurationCanSubmit(review.signers, proofs, submitter, review.minimumAdministrators)
    && proofs.some(proof => proof.roleCode === selectedRole && proof.accountId === auth.accountId);

  async function apply() {
    if (!review || !ready || busy) return;
    setBusy(true);
    try {
      const headers = await passkeySubmitHeaders(auth, { 'Content-Type': 'application/json' });
      await post(auth, '/apply', {
        draft: review.draft, roleCode: selectedRole,
        approvals: proofs.map(({ roleCode, accountId, signature }) => ({ roleCode, accountId, signature })),
      }, headers);
      setReview(undefined);
      setReload(value => value + 1);
      notice.success('本节点岗位已保存');
    } catch (failure) {
      notice.error(failure, '本节点岗位保存失败');
    } finally { setBusy(false); }
  }

  const create = canEdit && <Button onClick={() => begin()}>新增链下岗位</Button>;
  const content = <>
    {error ? <Alert type="error" message="无法读取本节点岗位" action={<Button onClick={() => setReload(value => value + 1)}>重试</Button>}/>
      : <Table rowKey="code" dataSource={roles} pagination={false} columns={[
        { title: '名称', dataIndex: 'name' },
        { title: '权限', render: (_, role) => permissions.filter(p => role.permissions.includes(p.value)).map(p => p.label).join('、') },
        { title: '人员', render: (_, role) => role.people.join('、') },
        ...(canEdit ? [{ title: '操作', render: (_: unknown, role: LocalRole) => <Space>
          <Button type="link" onClick={() => begin(role)}>编辑</Button>
          <Button type="link" danger onClick={() => void prepare({kind:'delete', code:role.code})}>删除</Button>
        </Space> }] : []),
      ]}/>}
    <Modal open={!!editor} title={editor?.code ? '编辑链下岗位' : '新增链下岗位'}
      confirmLoading={busy} onCancel={() => setEditor(undefined)} onOk={() => {
        if (!editor || !editor.name.trim() || !editor.permissions.length) {
          notice.error('请填写岗位名称并选择本地权限');
          return;
        }
        void prepare({kind:'save', create: !editor.code, role: {
          ...editor, code: editor.code || 'LOCAL_' + crypto.randomUUID().replaceAll('-', ''),
          name: editor.name.trim(), people: [...new Set(people.split(/[\s,，]+/).filter(Boolean))],
        }});
      }} okText="审阅变更">
      {editor && <Form layout="vertical">
        <Form.Item label="岗位名称"><Input value={editor.name} maxLength={128}
          onChange={event => setEditor({...editor, name:event.target.value})}/></Form.Item>
        <Form.Item label="本节点权限"><Checkbox.Group value={editor.permissions} options={permissions}
          onChange={values => setEditor({...editor, permissions:values.map(String)})}/></Form.Item>
        <Form.Item label="人员 CID"><Input.TextArea value={people} placeholder="每行一个人员 CID"
          onChange={event => setPeople(event.target.value)}/></Form.Item>
      </Form>}
    </Modal>
    <Modal open={!!review} title="本节点岗位变更联署" onCancel={() => setReview(undefined)}
      onOk={() => void apply()} okText="保存" okButtonProps={{disabled: !ready}} confirmLoading={busy}>
      <Space direction="vertical" style={{ width: '100%' }}>
        <Typography.Text>{change?.kind === 'delete'
          ? '删除 ' + (roles.find(role => role.code === change.code)?.name ?? change.code)
          : change?.role.name}</Typography.Text>
        {own.length > 1 && <Select aria-label="提交岗位" value={selectedRole} onChange={setSelectedRole}
          options={own.map(signer => ({value: signer.roleCode, label: signer.roleCode === 'LR' ? '法定代表人' : '系统管理员'}))}/>}
        <Input aria-label="其他签署人的钱包" value={selectedWallet} onChange={event => setSelectedWallet(event.target.value)}
          placeholder="其他签署人的钱包地址，留空使用其主钱包"/>
        {review?.signers.map(signer => <Space key={signer.roleCode + ':' + signer.personCid}>
          <Typography.Text>{signer.roleCode === 'LR' ? '法定代表人' : '系统管理员'} {signer.personCid}</Typography.Text>
          <Button disabled={busy || proofs.some(p => p.roleCode === signer.roleCode && p.personCid === signer.personCid)}
            onClick={() => void approve(signer)}>扫码签署</Button>
        </Space>)}
      </Space>
    </Modal>
    {chainSignModal}
  </>;
  return Frame ? <Frame title="链下岗位" actions={<Space wrap>{actions}{create}</Space>}>{content}</Frame>
    : <Card title="链下岗位" extra={create}>{content}</Card>;
}
