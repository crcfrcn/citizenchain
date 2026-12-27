import { useId, useState, type ReactNode } from 'react';
import { institutionGovernanceTabs, useGovernancePublicRead, type AdminAuth, type PublicInstitution } from '@citizenchain/onstate-platform';
import { ReserveAssignments } from './assignments';
import { InstitutionDirectory } from './directory';
import { AuthenticatedWorkbench, PublicWorkbench, governanceBase } from './workbench';
import { ProvincePicker } from './province';

type Tab = typeof institutionGovernanceTabs[number]['key'];

export function PrcWorkspace({ auth }: { auth: AdminAuth }) {
  if (typeof useGovernancePublicRead !== 'function') {
    return <p role="status">更新节点和链上中国基础宿主后可办理治理业务。</p>;
  }
  return <><style>{workspaceStyles}</style><InstitutionWorkspace key={auth.institutionCidNumber}
    cid={auth.institutionCidNumber} auth={auth} /></>;
}

export function PrcPublicWorkspace() {
  const directory = useGovernancePublicRead<PublicInstitution[]>(governanceBase, 'view=institutions');
  const [requestedCid, setRequestedCid] = useState(() => new URLSearchParams(window.location.search).get('cid') ?? '');
  const list = directory?.data ?? [];
  const cid = list.some(item => item.cid === requestedCid) ? requestedCid : list[0]?.cid;
  return <section aria-label="省储委会" className="prc-public">
    <style>{workspaceStyles}</style>
    {cid && list.length > 1 && <ProvincePicker institutions={list} cid={cid} onChange={setRequestedCid} />}
    {directory?.error && <p role="alert">{directory.error}</p>}
    {!directory && <p role="status">正在读取机构</p>}
    {cid && <InstitutionWorkspace key={cid} cid={cid} />}
  </section>;
}

/** 页签按职责挂载本模块页面，切换机构时销毁上一机构的视图状态。 */
function InstitutionWorkspace({ cid, auth }: { cid: string; auth?: AdminAuth }) {
  const [active, setActive] = useState<Tab>('workbench');
  return <ReserveTabs label={auth?.shortName || '省储委会'} active={active} onChange={setActive}>
    {tab => {
      if (tab === 'workbench') return auth ? <AuthenticatedWorkbench auth={auth} /> : <PublicWorkbench cid={cid} />;
      if (tab !== active) return null;
      if (tab === 'assignments') return <ReserveAssignments base={governanceBase} cid={cid} />;
      return <InstitutionDirectory base={governanceBase} cid={cid} tab={tab} auth={auth} />;
    }}
  </ReserveTabs>;
}

// 本模块的六项导航和面板布局与总统府页面视觉对齐。
function ReserveTabs({ label, active, onChange, children }: {
  label: string; active: Tab; onChange: (key: Tab) => void; children: (key: Tab) => ReactNode;
}) {
  const id = useId();
  return <div className="prc-workspace">
    <div role="tablist" aria-label={label} className="prc-tabs">
      {institutionGovernanceTabs.map(({key, title}, index, tabs) =>
        <button type="button" role="tab" key={key} id={id + key} aria-selected={key === active}
          aria-controls={id + key + '-panel'} tabIndex={key === active ? 0 : -1} onClick={() => onChange(key)}
          onKeyDown={event => {
            const next = event.key === 'Home' ? 0 : event.key === 'End' ? tabs.length - 1
              : event.key === 'ArrowLeft' ? (index + tabs.length - 1) % tabs.length
              : event.key === 'ArrowRight' ? (index + 1) % tabs.length : undefined;
            if (next === undefined) return;
            event.preventDefault();
            const target = tabs[next].key;
            event.currentTarget.ownerDocument.getElementById(id + target)?.focus();
            onChange(target);
          }}>{title}</button>)}
    </div>
    {institutionGovernanceTabs.map(({key}) => <div key={key} role="tabpanel" id={id + key + '-panel'}
      aria-labelledby={id + key} hidden={key !== active} data-workspace-panel className="prc-panel">{children(key)}</div>)}
  </div>;
}

const workspaceStyles = `
.prc-public, .prc-workspace { height: 100%; min-height: 0; }
.prc-workspace { display: flex; flex-direction: column; }
.prc-tabs {
  display: flex; gap: 6px; margin-bottom: 20px; padding: 8px 12px; width: fit-content; max-width: 100%;
  background: rgb(255 255 255 / 8%); backdrop-filter: blur(12px); border: 1px solid rgb(255 255 255 / 10%);
  border-radius: 14px; flex: none; flex-wrap: wrap;
}
.prc-tabs button {
  padding: 8px 20px; border-radius: 10px; border: 0; background: transparent; color: rgb(255 255 255 / 70%);
  cursor: pointer; font-size: 14px; font-weight: 500;
}
.prc-tabs button[aria-selected="true"] {
  color: #fff; background: linear-gradient(135deg, #0d9488, #0f766e); box-shadow: 0 2px 8px rgb(13 148 136 / 35%);
}
.prc-panel { flex: 1; min-width: 0; min-height: 0; overflow: auto; }
`;
