// 链下岗位目录和人员任职共用机构管理接口。
import { Alert, Button, Form, Input, Select, Space, Spin, Tag } from 'antd';
import { useEffect, useState } from 'react';
import type { AdminAuth } from '../../../node/frontend/on/auth';
import { IdentityCidText } from '../../../node/frontend/client/cid';
import { adminRequest } from '../../../node/frontend/on/http';
import { DirectoryCard } from '../../src/frontend/cards';

type Role = [roleId: string, assignable: boolean];
type Catalog = Record<string, [moduleName: string, roles: Role[], ready: boolean]>;
type Assignment = [moduleId: string, roleId: string];
type People = Record<string, Assignment[]>;
type Props = { auth: AdminAuth; cidNumber: string };

function endpoint(cidNumber: string) {
  return `/api/node/institutions/${encodeURIComponent(cidNumber)}/staff`;
}

function useCatalog({ auth, cidNumber }: Props) {
  const [catalog, setCatalog] = useState<Catalog>();
  const [error, setError] = useState('');
  useEffect(() => {
    const controller = new AbortController();
    adminRequest<Catalog>(`${endpoint(cidNumber)}/roles`, auth, { signal: controller.signal })
      .then(value => { if (!controller.signal.aborted) setCatalog(value); })
      .catch(() => { if (!controller.signal.aborted) setError('无法读取模块岗位'); });
    return () => controller.abort();
  }, [auth, cidNumber]);
  return { catalog, error };
}

export function StaffRoles(props: Props) {
  const { catalog, error } = useCatalog(props);
  return <DirectoryCard title="链下岗位">
    {error ? <Alert type="error" message={error} /> : <Spin spinning={catalog === undefined}>
      {Object.entries(catalog ?? {}).map(([moduleId, [name, roles, ready]]) => (
        <section aria-label={name} key={moduleId} style={{ marginBottom: 16 }}>
          <h3>{name}</h3>
          {!ready && <Tag>站点岗位未就绪</Tag>}
          <Space wrap>{roles.map(([role, assignable]) =>
            <Tag key={role}>{role}{ready && !assignable ? '（限上游管理）' : ''}</Tag>)}</Space>
        </section>
      ))}
    </Spin>}
  </DirectoryCard>;
}

export function StaffPeople({ auth, cidNumber }: Props) {
  const { catalog, error: catalogError } = useCatalog({ auth, cidNumber });
  const [people, setPeople] = useState<People>();
  const [person, setPerson] = useState('');
  const [moduleId, setModuleId] = useState('');
  const [roleId, setRoleId] = useState('');
  const [error, setError] = useState('');
  const [busy, setBusy] = useState(false);
  const [revision, setRevision] = useState(0);
  const base = endpoint(cidNumber);

  useEffect(() => {
    const controller = new AbortController();
    adminRequest<People>(base, auth, { signal: controller.signal })
      .then(value => { if (!controller.signal.aborted) setPeople(value); })
      .catch(() => { if (!controller.signal.aborted) setError('无法读取人员任职'); });
    return () => controller.abort();
  }, [auth, base, revision]);

  async function change(action: 'assign' | 'revoke', personCid: string, module: string, role: string) {
    if (busy) return;
    setBusy(true);
    setError('');
    try {
      await adminRequest<void>(`${base}/${action}`, auth, {
        method: 'POST',
        body: new URLSearchParams({ personCid, moduleId: module, roleId: role }),
      });
      if (action === 'assign') setRoleId('');
      setPeople(undefined);
      setRevision(value => value + 1);
    } catch (failure) {
      setError(failure instanceof Error ? failure.message : '任职操作失败');
    } finally {
      setBusy(false);
    }
  }

  const modules = Object.entries(catalog ?? {}).map(([value, [label, , ready]]) => ({ value, label, disabled: !ready }));
  const roleOptions = (catalog?.[moduleId]?.[1] ?? []).filter(([, allowed]) => allowed)
    .map(([value]) => ({ value, label: value }));
  const canRevoke = !busy && people !== undefined;
  const canAssign = canRevoke && !catalogError && catalog?.[moduleId]?.[2] === true
    && roleOptions.some(({ value }) => value === roleId) && Boolean(person.trim());
  return <DirectoryCard title="人员管理">
    {(error || catalogError) && <Alert type="error" message={error || catalogError} />}
    <Form layout="vertical" onFinish={() => {
      if (canAssign) void change('assign', person.trim(), moduleId, roleId);
    }}>
      <Form.Item label="个人 CID" htmlFor="staff-cid">
        <Input id="staff-cid" value={person} onChange={event => setPerson(event.target.value)} />
      </Form.Item>
      <Form.Item label="模块" htmlFor="staff-module">
        <Select id="staff-module" aria-label="模块" options={modules} value={moduleId || undefined}
          onChange={value => { setModuleId(value); setRoleId(''); }} />
      </Form.Item>
      <Form.Item label="岗位" htmlFor="staff-role">
        <Select id="staff-role" aria-label="岗位" options={roleOptions} value={roleId || undefined}
          disabled={!moduleId} onChange={setRoleId} />
      </Form.Item>
      <Button type="primary" htmlType="submit" disabled={!canAssign}>任职</Button>
    </Form>
    <Spin spinning={people === undefined && !error}>
      {people && Object.keys(people).length === 0 && <p>暂无人员</p>}
      {Object.entries(people ?? {}).map(([cid, assignments]) => <section key={cid} style={{ marginTop: 16 }}>
        <Space>
          <IdentityCidText value={cid} />
          <Button onClick={() => setPerson(cid)} disabled={busy}>选中人员</Button>
        </Space>
        {assignments.length === 0 && <p>暂无在任岗位</p>}
        {assignments.map(([module, role]) => <div key={JSON.stringify([module, role])}>
          <Space>
            <span>{catalog?.[module]?.[0] ?? module} · {role}</span>
            <Button disabled={!canRevoke} onClick={() => void change('revoke', cid, module, role)}>解除任职</Button>
          </Space>
        </div>)}
      </section>)}
    </Spin>
  </DirectoryCard>;
}
