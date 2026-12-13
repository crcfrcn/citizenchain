import { Alert } from 'antd';
import { useState } from 'react';
import type { PersonalAuth } from '@gmb/onchina-platform/authentication/Context';
import { moduleView } from '@gmb/onchina-platform/workspace/modules';
import { WorkspaceTabs } from '@gmb/onchina-platform/workspace/WorkspaceShell';

type PayView = 'account' | 'receipts' | 'projects';

const personalTabs = [
  { key: 'receipts', title: '首页' },
  { key: 'account', title: '公民付' },
  { key: 'projects', title: '收款项目' },
] as const;

function CitizenPay({ walletSession, view }: { walletSession: PersonalAuth; view: PayView }) {
  try {
    const Panel = moduleView<{ accessToken: string; personalView: PayView }>('citizenpay', 'CitizenPayPanel');
    return <Panel accessToken={walletSession.accessToken} personalView={view} />;
  } catch {
    return <Alert type="error" showIcon message="公民付模块暂不可用" />;
  }
}

export function PersonalWorkspace({ auth }: { auth: PersonalAuth }) {
  const [{ active, visited }, setTabs] = useState({
    active: 'receipts' as PayView, visited: new Set<PayView>(['receipts']),
  });

  const select = (key: PayView) => {
    setTabs(current => ({
      active: key,
      visited: current.visited.has(key) ? current.visited : new Set([...current.visited, key]),
    }));
  };

  return <WorkspaceTabs label="个人工作台" tabs={personalTabs} active={active} onChange={select}>
    {view => visited.has(view) ? <CitizenPay walletSession={auth} view={view} /> : null}
  </WorkspaceTabs>;
}
