import { Alert, Button, List, Space, Tag, Typography } from 'antd';
import { useCallback, useEffect, useState } from 'react';
import { encodeCc58 } from '@gmb/onchina-platform/codes/cc58';
import type { Anchor, MerchantRequest } from './panel';

type Receipt = {
  paymentId: string;
  payer: string;
  recipient: string;
  period: string;
  amount: string;
  status: string;
  reason?: string;
};
type Page = { items: Receipt[]; anchor: Anchor | null; cursor: string | null; state: string };

const labels: Record<string, string> = { paid: '已到账', retrying: '重试中', failed: '失败', cancelled: '已取消' };

export function Receipts({ call, personal = false }: { call: MerchantRequest; personal?: boolean }) {
  const [page, setPage] = useState<Page>();
  const [error, setError] = useState('');
  const [busy, setBusy] = useState(false);
  const load = useCallback(async (from?: Page, signal?: AbortSignal) => {
    setBusy(true);
    setError('');
    try {
      const params = from?.anchor && from.cursor
        ? `?${new URLSearchParams({ cursor: from.cursor, blockHeight: String(from.anchor.blockHeight), blockHash: from.anchor.blockHash })}` : '';
      const data = await call<Page>(`receipts${params}`, { signal });
      if (!signal?.aborted) setPage(data);
    } catch (err) {
      if (!signal?.aborted) setError(err instanceof Error ? err.message : '读取到账记录失败');
    } finally {
      if (!signal?.aborted) setBusy(false);
    }
  }, [call]);

  useEffect(() => {
    const abort = new AbortController();
    void load(undefined, abort.signal);
    return () => abort.abort();
  }, [load]);

  return <Space direction="vertical" style={{ width: '100%' }}>
    {error && <Alert type="error" showIcon message={error} />}
    {!personal && page?.state === 'protocol_pending' && <Alert type="info" showIcon message="链上回执接口暂不可用" />}
    {!personal && page?.state === 'indexing' && <Alert type="info" showIcon message="正在同步最终区块的到账回执" />}
    {!personal && page?.anchor && <Typography.Text type="secondary">已核验至区块 {page.anchor.blockHeight} · {page.anchor.blockHash}</Typography.Text>}
    <List loading={busy} dataSource={page?.items ?? []}
      locale={{ emptyText: page?.state === 'ready' ? '无到账记录' : '暂无可核验的回执' }}
      renderItem={row => {
        const payer = personal ? (/^0x[0-9a-f]{64}$/.test(row.payer) ? encodeCc58(row.payer) : null) : row.payer;
        return <List.Item extra={<Tag color={row.status === 'paid' ? 'green' : undefined}>{labels[row.status] ?? row.status}</Tag>}>
        <List.Item.Meta title={`${row.amount} 分 · 第 ${row.period} 期`}
          description={<>付款账户 {payer ? <Typography.Text copyable={personal ? { text: payer, tooltips: false } : true}>{payer}</Typography.Text> : '—'}{!personal && row.reason && <> · {row.reason}</>}</>} />
        </List.Item>;
      }}
    />
    <Space>
      <Button disabled={busy} onClick={() => void load()}>刷新</Button>
      <Button disabled={busy || !page?.cursor} onClick={() => void load(page)}>下一页</Button>
    </Space>
  </Space>;
}
