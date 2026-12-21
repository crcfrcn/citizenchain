import { Alert, Button, Input, List, Space, Tag, Typography } from 'antd';
import { useCallback, useEffect, useRef, useState } from 'react';
import type { AdminAuth } from '@citizenchain/onstate-platform/authentication/types';
import { passkeySubmitHeaders } from '@citizenchain/onstate-platform/authentication/security';
import { submitChainSign, useChainSign } from '@citizenchain/onstate-platform/qr/useChainSign';
import { DirectoryCard, DirectoryPager, DirectorySearch, directoryListStyle, useDirectoryCursor } from '@citizenchain/onstate-platform/controls/cardStyles';
import type { Anchor, MerchantRequest } from './panel';

type Agreement = { id: string; payer: string; recipient: string; amount: string; mode: string; state: string; termination?: string };
type Page = { items: Agreement[]; anchor: Anchor | null; cursor: string | null; state: string };
type Prepared = { requestId: string; signRequest: string };

const states: Record<string, string> = { active: '生效', retrying: '重试中', terminated: '已终止' };

export function Agreements({ call, institutionAuth }: { call: MerchantRequest; institutionAuth?: AdminAuth }) {
  const [page, setPage] = useState<Page>();
  const [payer, setPayer] = useState('');
  const [filter, setFilter] = useState('');
  const [refresh, setRefresh] = useState(0);
  const [busy, setBusy] = useState(false);
  const [terminating, setTerminating] = useState<string>();
  const [error, setError] = useState('');
  const [result, setResult] = useState('');
  const operation = useRef<AbortController | undefined>(undefined);
  useEffect(() => () => operation.current?.abort(), [call]);
  const { signChain, chainSignModal } = useChainSign('签署公民付收款合约终止');
  const pager = useDirectoryCursor<{ cursor: string; anchor: Anchor }>(JSON.stringify([filter, refresh]));
  const cursor = pager.cursor;

  const load = useCallback(async (selected: string, from: typeof cursor, signal: AbortSignal) => {
    setBusy(true);
    setError('');
    setPage(undefined);
    try {
      const params = new URLSearchParams();
      if (selected) params.set('payer', selected);
      if (from?.cursor && from.anchor) {
        params.set('cursor', from.cursor);
        params.set('blockHash', from.anchor.blockHash);
        params.set('blockHeight', String(from.anchor.blockHeight));
      }
      const data = await call<Page>(`agreements?${params}`, { signal });
      if (!signal.aborted) setPage(data);
    } catch (err) {
      if (!signal.aborted) setError(err instanceof Error ? err.message : '读取合约失败');
    } finally {
      if (!signal.aborted) setBusy(false);
    }
  }, [call]);

  useEffect(() => {
    const abort = new AbortController();
    void load(filter, cursor, abort.signal);
    return () => abort.abort();
  }, [load, filter, cursor, refresh]);

  async function terminate(row: Agreement) {
    if (!institutionAuth || terminating) return;
    const abort = new AbortController();
    operation.current = abort;
    setTerminating(row.id);
    setError('');
    setResult('');
    try {
      const headers = await passkeySubmitHeaders(institutionAuth);
      if (abort.signal.aborted) return;
      const path = `agreements/${encodeURIComponent(row.id)}`;
      const prepared = await call<Prepared>(`${path}/terminate`, { method: 'POST', headers, signal: abort.signal });
      const signed = await signChain(prepared.requestId, prepared.signRequest, { expectedAccountId: institutionAuth.accountId, signal: abort.signal });
      if (abort.signal.aborted) return;
      await submitChainSign(institutionAuth, prepared.requestId, signed.accountId, signed.signature);
      if (abort.signal.aborted) return;
      const detail = await call<{ agreement: Agreement }>(path, { signal: abort.signal });
      setResult(detail.agreement.state === 'terminated' ? '合约已在最终区块确认终止' : '交易已提交，等待核验最终合约状态');
      setRefresh(value => value + 1);
    } catch (err) {
      if (!abort.signal.aborted) setError(err instanceof Error ? err.message : '终止提交未取得最终结果，请先刷新链上状态');
    } finally {
      if (!abort.signal.aborted) setTerminating(undefined);
      if (operation.current === abort) operation.current = undefined;
    }
  }

  const next = page?.anchor && page.cursor ? { cursor: page.cursor, anchor: page.anchor } : undefined;
  return <DirectoryCard title="续费合约" actions={<Space wrap>
    <DirectorySearch label="指定付款账户" placeholder="付款账户（0x…）" value={payer}
      onChange={setPayer} onSearch={value => { setFilter(value); pager.first(); }} />
    <Button disabled={busy} onClick={() => setRefresh(value => value + 1)}>刷新</Button>
  </Space>}>
    <div style={directoryListStyle}>
    {error && <Alert type="error" showIcon message={error} />}
    {result && <Alert type="info" showIcon message={result} />}
    {page?.state === 'protocol_pending' && <Alert type="info" showIcon message="链上合约和收款方终止接口暂不可用" />}
    {page?.anchor && <Typography.Text type="secondary">最终区块 {page.anchor.blockHeight} · {page.anchor.blockHash}</Typography.Text>}
    <List className="onstate-list-surface" loading={busy} dataSource={page?.items ?? []} locale={{ emptyText: '当前页暂无合约' }}
      renderItem={row => <List.Item actions={institutionAuth && row.state !== 'terminated' ? [
        <Button key="terminate" danger disabled={!!terminating} loading={terminating === row.id}
          onClick={() => void terminate(row)}>终止此合约</Button>,
      ] : []}>
        <List.Item.Meta title={<Space>{row.amount} 分 · {row.mode === 'monthly' ? '按月' : '按年'} <Tag>{states[row.state] ?? row.state}</Tag></Space>}
          description={<><div>合约 <Typography.Text copyable>{row.id}</Typography.Text></div>
            <div>付款账户 <Typography.Text copyable>{row.payer}</Typography.Text></div>
            <div>收款账户 <Typography.Text copyable>{row.recipient}</Typography.Text></div>
            {row.termination && <div>终止原因：{row.termination}</div>}
          </>} />
      </List.Item>}
    />
    <DirectoryPager page={pager.page} busy={busy} first={pager.first} previous={pager.previous}
      next={next ? () => pager.next(next) : undefined} />
    </div>
    {chainSignModal}
  </DirectoryCard>;
}
