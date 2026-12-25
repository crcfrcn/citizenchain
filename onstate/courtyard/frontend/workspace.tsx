import { AccountManageSection, InstitutionCitizenPay } from '@citizenchain/onstate-platform/accounts/AccountManageSection';
import { OwnInstitutionInfoPanel } from '@citizenchain/onstate-platform/institutions/InfoPanel';
import { AssignmentsView } from '@citizenchain/onstate-platform/institutions/AssignmentsView';
import { RolesView } from '@citizenchain/onstate-platform/institutions/RolesView';
import { getGovernanceState, getOwnInstitution } from '@citizenchain/onstate-platform/institutions/governance';
import { LegalRepresentativePhoto } from '@citizenchain/onstate-platform/institutions/Photo';
import { IdentityCidText } from '@citizenchain/onstate-platform/codes/identityCid';
import type { AdminAuth } from '@citizenchain/onstate-platform/authentication/types';
import { Alert, Card, Descriptions } from 'antd';
import { useEffect, useId, useState, type KeyboardEvent } from 'react';
import { Appointments } from './appointments';

type Representative = Awaited<ReturnType<typeof getGovernanceState>>['representative'];
type Institution = Awaited<ReturnType<typeof getOwnInstitution>>['institution'];

function InstitutionInfo({ auth }: { auth: AdminAuth }) {
  const [representative, setRepresentative] = useState<Representative>();
  const [institution, setInstitution] = useState<Institution>();
  const [failed, setFailed] = useState(false);
  useEffect(() => {
    let active = true;
    setRepresentative(undefined);
    setInstitution(undefined);
    setFailed(false);
    getGovernanceState(auth, auth.institutionCidNumber)
      .then(state => { if (active) setRepresentative(state.representative); })
      .catch(() => { if (active) setFailed(true); });
    getOwnInstitution(auth)
      .then(({ institution: detail }) => { if (active) setInstitution(detail); })
      .catch(() => { /* 机构资料区独立处理读取失败；未核对照片时显示占位。 */ });
    return () => { active = false; };
  }, [auth]);

  // 只展示与当前机构、当前链上法代同时匹配的照片。
  const photo = representative && institution?.cidNumber === auth.institutionCidNumber
    && institution.legalRepresentative?.cid_number === representative.personCid ? institution : undefined;
  const valueStyle = {
    display: 'block', height: 20, lineHeight: '20px',
    whiteSpace: 'nowrap', overflow: 'hidden', textOverflow: 'ellipsis',
  } as const;
  const detailCell = {
    height: 40, boxSizing: 'border-box', padding: '8px 16px', fontSize: 14,
    lineHeight: '20px', verticalAlign: 'middle',
  } as const;
  return <div style={{ display: 'flex', flexDirection: 'column', gap: 16 }}>
    <OwnInstitutionInfoPanel auth={auth}/>
    <Card title="法定代表人" loading={representative === undefined && !failed}>
      {failed ? <Alert type="error" message="暂无法读取法定代表人"/> :
        <div style={{ display: 'flex', flexWrap: 'wrap', gap: 24, alignItems: 'flex-start' }}>
          <div style={{ flexShrink: 0 }}>
            <LegalRepresentativePhoto auth={auth} path={photo?.photoPath} name={photo?.photoName}/>
          </div>
          <Descriptions className="courtyard-representative-details" column={1} size="small" bordered
            style={{ flex: '1 1 320px', minWidth: 0 }}
            styles={{ label: { ...detailCell, width: 120, minWidth: 120, maxWidth: 120 }, content: { ...detailCell, overflow: 'hidden' } }}>
            <Descriptions.Item label="姓名"><span style={valueStyle}>
              {representative ? representative.familyName + representative.givenName : '暂无法定代表人'}
            </span></Descriptions.Item>
            <Descriptions.Item label="身份CID号"><span style={valueStyle}>
              <IdentityCidText value={representative?.personCid ?? '-'}/>
            </span></Descriptions.Item>
          </Descriptions>
        </div>}
    </Card>
  </div>;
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
    workbench: <><Appointments auth={auth} overview/>{auth.roleCodes.some(role => role === 'LR' || role === 'PRESIDENT') &&
      <AssignmentsView auth={auth} cidNumber={auth.institutionCidNumber} officesOnly/>}</>,
    citizenpay: <InstitutionCitizenPay auth={auth}/>,
    accounts: <AccountManageSection auth={auth}/>,
    assignments: <Appointments auth={auth}/>,
    roles: <RolesView auth={auth} cidNumber={auth.institutionCidNumber}/>,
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
    <style>{'.courtyard-representative-details.ant-descriptions-bordered > .ant-descriptions-view > table { table-layout: fixed; } .courtyard-representative-details .ant-descriptions-row { height: 40px; }'}</style>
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
