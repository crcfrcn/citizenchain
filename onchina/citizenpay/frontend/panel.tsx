import { Alert, Descriptions, Spin, Tabs } from 'antd';
import { useCallback, useEffect, useState } from 'react';
import type { AdminAuth } from '@gmb/onchina-platform/authentication/types';
import { request } from '@gmb/onchina-platform/http';
import { Projects } from './projects';
import { Receipts } from './receipts';
import { Agreements } from './agreements';

export type MerchantRequest = <T>(path: string, init?: RequestInit) => Promise<T>;
export type Anchor = { genesisHash: string; blockHash: string; blockHeight: number };

type Context = {
  cid: string;
  kind: 'personal' | 'institution';
  account: string;
  compatible: boolean;
  anchor: Anchor;
};

export function CitizenPayPanel({ accessToken, institutionAuth }: { accessToken: string; institutionAuth?: AdminAuth }) {
  const call: MerchantRequest = useCallback(<T,>(path: string, init?: RequestInit) => {
    const headers = new Headers(init?.headers);
    headers.set('Authorization', `Bearer ${accessToken}`);
    if (init?.body) headers.set('Content-Type', 'application/json');
    return request<T>(`/api/citizenpay/${path}`, { ...init, headers });
  }, [accessToken]);
  const [result, setResult] = useState<{ token: string; data?: Context; error?: string }>();
  useEffect(() => {
    const abort = new AbortController();
    call<Context>('context', { signal: abort.signal }).then(data => {
      if (!abort.signal.aborted) setResult({ token: accessToken, data });
    }).catch((error: unknown) => {
      if (!abort.signal.aborted) setResult({ token: accessToken, error: error instanceof Error ? error.message : '读取收款主体失败' });
    });
    return () => abort.abort();
  }, [accessToken, call]);

  if (result?.token !== accessToken) return <Spin />;
  if (!result.data) return <Alert type="error" showIcon message={result.error} />;
  const merchant = result.data;
  return <section key={accessToken} aria-label="公民付">
    <Descriptions bordered column={1} items={[
      { key: 'cid', label: '收款 CID', children: merchant.cid },
      { key: 'account', label: merchant.kind === 'personal' ? '主钱包收款账户' : '机构公民付账户', children: merchant.account },
    ]} />
    {!merchant.compatible && <Alert type="info" showIcon message={merchant.kind === 'personal'
      ? '可以设置收款项目。个人主钱包付款和收款方终止将在协议联调后开放。'
      : '当前链尚未开放可用的公民付接口。'} />}
    <Tabs items={[
      { key: 'projects', label: '收款项目', children: <Projects call={call} compatible={merchant.compatible} /> },
      { key: 'receipts', label: '到账记录', children: <Receipts call={call} /> },
      { key: 'agreements', label: '续费合约', children: <Agreements call={call} institutionAuth={institutionAuth} /> },
    ]} />
  </section>;
}
