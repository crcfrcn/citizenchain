import { Alert, Descriptions, Tabs } from 'antd';
import { useEffect, useState } from 'react';
import type { PersonalAuth, PersonalIdentity } from '@gmb/onchina-platform/authentication/Context';
import { request } from '@gmb/onchina-platform/http';
import { moduleView } from '@gmb/onchina-platform/workspace/modules';
import { encodeCc58 } from '@gmb/onchina-platform/codes/cc58';

type PayView = 'account' | 'receipts' | 'projects';

function displayWallet(account: string) {
  return /^0x[0-9a-f]{64}$/.test(account) ? encodeCc58(account) : '—';
}

function CitizenPay({ walletSession, view }: { walletSession: PersonalAuth; view: PayView }) {
  try {
    const Panel = moduleView<{ accessToken: string; personalView: PayView }>('citizenpay', 'CitizenPayPanel');
    return <Panel accessToken={walletSession.accessToken} personalView={view} />;
  } catch {
    return <Alert type="error" showIcon message="公民付模块暂不可用" />;
  }
}

export function PersonalWorkspace({ auth }: { auth: PersonalAuth }) {
  const [profile, setProfile] = useState<PersonalIdentity>(auth);
  const [error, setError] = useState('');
  useEffect(() => {
    const controller = new AbortController();
    request<PersonalIdentity>('/api/personal/profile', {
      headers: { Authorization: `Bearer ${auth.accessToken}` },
      signal: controller.signal,
    }).then(data => {
      if (!controller.signal.aborted) setProfile(data);
    }).catch(err => {
      if (!controller.signal.aborted) setError(err instanceof Error ? err.message : '读取个人信息失败');
    });
    return () => controller.abort();
  }, [auth.accessToken]);

  return <Tabs items={[
    { key: 'profile', label: '首页', children: <>
      {error && <Alert type="error" showIcon message={error} />}
      <Descriptions bordered column={1} items={[
        { key: 'cid', label: '个人 CID', children: profile.cid },
        { key: 'wallet', label: '登录钱包', children: displayWallet(profile.wallet) },
        { key: 'mainWallet', label: '绑定主账户', children: displayWallet(profile.mainWallet) },
      ]} />
    </> },
    { key: 'citizenpay', label: '公民付', children: <CitizenPay walletSession={auth} view="account" /> },
    { key: 'receipts', label: '收款记录', children: <CitizenPay walletSession={auth} view="receipts" /> },
    { key: 'projects', label: '收款项目', children: <CitizenPay walletSession={auth} view="projects" /> },
  ]} />;
}
