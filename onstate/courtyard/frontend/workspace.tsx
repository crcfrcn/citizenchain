import { AccountManageSection, InstitutionCitizenPay } from '@citizenchain/onstate-platform/accounts/AccountManageSection';
import { RolesView } from '@citizenchain/onstate-platform/institutions/RolesView';
import { getOwnInstitution, InstitutionCategoryLabel } from '@citizenchain/onstate-platform/institutions/governance';
import { IdentityCidText } from '@citizenchain/onstate-platform/codes/identityCid';
import type { AdminAuth } from '@citizenchain/onstate-platform/authentication/types';
import { Alert, Descriptions, Spin } from 'antd';
import { DirectoryCard } from '@citizenchain/onstate-platform/controls/cardStyles';
import { useEffect, useId, useState, type KeyboardEvent } from 'react';
import { Appointments } from './appointments';

type Institution = Awaited<ReturnType<typeof getOwnInstitution>>['institution'];

function InstitutionInfo({ auth }: { auth: AdminAuth }) {
  const [institution, setInstitution] = useState<Institution>();
  const [failed, setFailed] = useState(false);
  useEffect(() => {
    let active = true;
    setInstitution(undefined);
    setFailed(false);
    getOwnInstitution(auth)
      .then(({ institution: detail }) => { if (active) setInstitution(detail); })
      .catch(() => { if (active) setFailed(true); });
    return () => { active = false; };
  }, [auth]);

  const scope = institution ? [institution.provinceName, institution.cityName, institution.townName]
    : [auth.scopeProvinceName, auth.scopeCityName, auth.scopeTownName];
  const status = institution?.status;
  return <DirectoryCard title="本机构信息">
    {failed ? <Alert type="error" message="暂无法读取机构信息"/> : <Spin spinning={!institution}>
      <Descriptions bordered column={3} layout="vertical" styles={{ content: { overflowWrap:'anywhere' } }}>
        <Descriptions.Item label="机构全称">{institution?.fullName || '—'}</Descriptions.Item>
        <Descriptions.Item label="机构简称">{institution?.shortName || '—'}</Descriptions.Item>
        <Descriptions.Item label="机构码">总统府（PRS）</Descriptions.Item>
        <Descriptions.Item label="中文全称">{institution?.fullNameZh || '—'}</Descriptions.Item>
        <Descriptions.Item label="中文简称">{institution?.shortNameZh || '—'}</Descriptions.Item>
        <Descriptions.Item label="机构类别">{institution?.category ? InstitutionCategoryLabel[institution.category] : '—'}</Descriptions.Item>
        <Descriptions.Item label="英文全称">{institution?.fullNameEn || '—'}</Descriptions.Item>
        <Descriptions.Item label="英文简称">{institution?.shortNameEn || '—'}</Descriptions.Item>
        <Descriptions.Item label="主体状态">{status === 'ACTIVE' ? '正常' : status === 'REVOKED' ? '已注销' : status || '—'}</Descriptions.Item>
        <Descriptions.Item label="身份CID号"><IdentityCidText value={institution?.cidNumber || auth.institutionCidNumber}/></Descriptions.Item>
        <Descriptions.Item label="盈利属性">{institution?.p1 === '0' ? '非盈利' : institution?.p1 === '1' ? '盈利' : '—'}</Descriptions.Item>
        <Descriptions.Item label="辖区">{scope.filter(Boolean).join(' / ') || '全国'}</Descriptions.Item>
      </Descriptions>
    </Spin>}
  </DirectoryCard>;
}

const tabs = [
  { key: 'workbench', title: '工作台' },
  { key: 'citizenpay', title: '公民付' },
  { key: 'accounts', title: '账户管理' },
  { key: 'assignments', title: '任职管理' },
  { key: 'roles', title: '岗位管理' },
  { key: 'info', title: '机构信息' },
] as const;

export function CourtyardWorkspace({ auth }: { auth: AdminAuth }) {
  const id = useId();
  const [active, setActive] = useState<(typeof tabs)[number]['key']>('workbench');
  const content = {
    workbench: <Appointments auth={auth} overview/>,
    citizenpay: <InstitutionCitizenPay auth={auth} frame={DirectoryCard}/>,
    accounts: <AccountManageSection auth={auth} frame={DirectoryCard}/>,
    assignments: <Appointments auth={auth}/>,
    roles: <RolesView auth={auth} cidNumber={auth.institutionCidNumber} frame={DirectoryCard}/>,
    info: <InstitutionInfo auth={auth}/>,
  };
  function navigate(event: KeyboardEvent<HTMLButtonElement>, index: number) {
    let next: number;
    switch (event.key) {
      case 'ArrowLeft': next = (index + tabs.length - 1) % tabs.length; break;
      case 'ArrowRight': next = (index + 1) % tabs.length; break;
      case 'Home': next = 0; break;
      case 'End': next = tabs.length - 1; break;
      default: return;
    }
    event.preventDefault();
    const target = tabs[next].key;
    event.currentTarget.ownerDocument.getElementById(id + '-' + target)?.focus();
    setActive(target);
  }

  // 总统府自己的顶部导航，版式与注册局一致；外层状态栏由平台统一显示。
  return <div style={{ height: '100%', display: 'flex', flexDirection: 'column', minHeight: 0 }}>
    <div role="tablist" aria-label="总统府" style={{
      display: 'flex', gap: 6, marginBottom: 20, padding: '8px 12px',
      background: 'rgba(255,255,255,0.08)', backdropFilter: 'blur(12px)',
      borderRadius: 14, border: '1px solid rgba(255,255,255,0.1)',
      width: 'fit-content', flexWrap: 'wrap', flexShrink: 0,
    }}>
      {tabs.map(({ key, title }, index) => {
        const selected = key === active;
        return <button key={key} id={id + '-' + key} type="button" role="tab"
          aria-selected={selected} aria-controls={id + '-panel-' + key} tabIndex={selected ? 0 : -1}
          onClick={() => setActive(key)} onKeyDown={event => navigate(event, index)}
          style={{
            padding: '8px 20px', borderRadius: 10, border: 'none', cursor: 'pointer',
            fontSize: 14, fontWeight: 500, transition: 'all 0.2s ease',
            background: selected ? 'linear-gradient(135deg, #0d9488, #0f766e)' : 'transparent',
            color: selected ? '#fff' : 'rgba(255,255,255,0.7)',
            boxShadow: selected ? '0 2px 8px rgba(13,148,136,0.35)' : undefined,
          }}>{title}</button>;
      })}
    </div>
    {tabs.map(({ key }) => <div key={key} id={id + '-panel-' + key} role="tabpanel"
      aria-labelledby={id + '-' + key} hidden={key !== active} data-workspace-panel
      style={{ flex: 1, minHeight: 0, minWidth: 0, overflow: 'auto' }}>
      {key === active ? content[key] : null}
    </div>)}
  </div>;
}
