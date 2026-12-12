import { Alert, Descriptions, Tabs } from 'antd';
import { useEffect, useState } from 'react';
import type { PersonalAuth, PersonalIdentity } from '@gmb/onchina-platform/authentication/Context';
import { request } from '@gmb/onchina-platform/http';
import { moduleView } from '@gmb/onchina-platform/workspace/modules';

function CitizenPay({ walletSession }: { walletSession: PersonalAuth }) {
  try {
    const Panel = moduleView<{ accessToken: string }>('citizenpay', 'CitizenPayPanel');
    return <Panel accessToken={walletSession.accessToken} />;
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
    { key: 'profile', label: '个人信息', children: <>
      {error && <Alert type="error" showIcon message={error} />}
      <Descriptions bordered column={1} items={[
        { key: 'cid', label: '个人 CID', children: profile.cid },
        { key: 'wallet', label: '登录钱包', children: profile.wallet },
        { key: 'mainWallet', label: '主钱包收款账户', children: profile.mainWallet },
      ]} />
    </> },
    { key: 'citizenpay', label: '公民付', children: <CitizenPay walletSession={auth} /> },
  ]} />;
}
