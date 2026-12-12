import { Alert, Descriptions, Spin, Tabs, Typography } from 'antd';
import { useCallback, useEffect, useState } from 'react';
import type { AdminAuth } from '@gmb/onchina-platform/authentication/types';
import { request } from '@gmb/onchina-platform/http';
import { encodeCc58 } from '@gmb/onchina-platform/codes/cc58';
import { Projects } from './projects';
import { Receipts } from './receipts';
import { Agreements } from './agreements';

export type MerchantRequest = <T>(path: string, init?: RequestInit) => Promise<T>;
export type Anchor = { genesisHash: string; blockHash: string; blockHeight: number };

type Context = {
  cid: string;
  kind: 'personal' | 'institution';
  account: string;
  mainWallet?: string;
  backupWallets?: [string, string] | null;
  compatible: boolean;
  anchor: Anchor;
};

type PersonalView = 'account' | 'receipts' | 'projects';

function Address({ account }: { account?: string }) {
  if (!account || !/^0x[0-9a-f]{64}$/.test(account)) return '—';
  const address = encodeCc58(account);
  return <Typography.Text copyable={{ text: address, tooltips: false }}>{address}</Typography.Text>;
}

export function CitizenPayPanel({ accessToken, institutionAuth, personalView }: {
  accessToken: string; institutionAuth?: AdminAuth; personalView?: PersonalView;
}) {
  const call: MerchantRequest = useCallback(<T,>(path: string, init?: RequestInit) => {
    const headers = new Headers(init?.headers);
    headers.set('Authorization', `Bearer ${accessToken}`);
    if (init?.body) headers.set('Content-Type', 'application/json');
    return request<T>(`/api/citizenpay/${path}`, { ...init, headers });
  }, [accessToken]);
  const [result, setResult] = useState<{ token: string; data?: Context; error?: string }>();
  useEffect(() => {
    if (personalView === 'receipts') return;
    const abort = new AbortController();
    call<Context>('context', { signal: abort.signal }).then(data => {
      if (!abort.signal.aborted) setResult({ token: accessToken, data });
    }).catch((error: unknown) => {
      if (!abort.signal.aborted) setResult({ token: accessToken, error: error instanceof Error ? error.message : '读取收款主体失败' });
    });
    return () => abort.abort();
  }, [accessToken, call, personalView]);

  if (personalView === 'receipts') return <Receipts key={accessToken} call={call} personal />;
  if (result?.token !== accessToken) return <Spin />;
  if (!result.data) return <Alert type="error" showIcon message={result.error} />;
  const merchant = result.data;
  if (personalView && merchant.kind !== 'personal') return null;
  if (personalView === 'projects') return <Projects key={accessToken} call={call} compatible={merchant.compatible} />;
  if (personalView === 'account') {
    return <Descriptions bordered column={1} items={[
      { key: 'cid', label: '身份CID号', children: merchant.cid },
      { key: 'account', label: '收款地址', children: <Address account={merchant.account} /> },
      { key: 'main', label: '绑定主账户', children: <Address account={merchant.mainWallet} /> },
      { key: 'first', label: '绑定副账户', children: <Address account={merchant.backupWallets?.[0]} /> },
      { key: 'second', label: '绑定副账户', children: <Address account={merchant.backupWallets?.[1]} /> },
    ]} />;
  }
  if (merchant.kind !== 'institution') return null;
  return <section key={accessToken} aria-label="公民付">
    <Descriptions bordered column={1} items={[
      { key: 'cid', label: '收款 CID', children: merchant.cid },
      { key: 'account', label: '机构公民付账户', children: merchant.account },
    ]} />
    {!merchant.compatible && <Alert type="info" showIcon message="当前链尚未开放可用的公民付接口。" />}
    <Tabs items={[
      { key: 'projects', label: '收款项目', children: <Projects call={call} compatible={merchant.compatible} /> },
      { key: 'receipts', label: '到账记录', children: <Receipts call={call} /> },
      { key: 'agreements', label: '续费合约', children: <Agreements call={call} institutionAuth={institutionAuth} /> },
    ]} />
  </section>;
}
