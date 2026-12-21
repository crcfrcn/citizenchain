import { Alert, Button, Space, Table, Tag, Typography } from 'antd';
import { useEffect, useState } from 'react';
import { decodeCc58, encodeCc58 } from '@citizenchain/onstate-platform/codes/cc58';
import type { Anchor, MerchantRequest } from './panel';
import { DirectoryCard, DirectoryPager, DirectorySearch, directoryListStyle, useDirectoryCursor, useDirectorySize } from '@citizenchain/onstate-platform/controls/cardStyles';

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
  const [result, setResult] = useState<Page>();
  const [error, setError] = useState('');
  const [busy, setBusy] = useState(false);
  const [search, setSearch] = useState('');
  const [keyword, setKeyword] = useState('');
  const [refresh, setRefresh] = useState(0);
  const { frame, size } = useDirectorySize();
  const pager = useDirectoryCursor<{ anchor: Anchor; cursor: string }>(JSON.stringify([keyword, refresh, size]));
  const { page, cursor } = pager;

  useEffect(() => {
    const abort = new AbortController();
    setBusy(true);
    setError('');
    const query = new URLSearchParams({ pageSize: String(size) });
    if (keyword) query.set('q', keyword);
    if (cursor) {
      query.set('cursor', cursor.cursor);
      query.set('blockHeight', String(cursor.anchor.blockHeight));
      query.set('blockHash', cursor.anchor.blockHash);
    }
    call<Page>(`receipts?${query}`, { signal: abort.signal }).then(data => {
      if (!abort.signal.aborted) setResult(data);
    }).catch(err => {
      if (abort.signal.aborted) return;
      setResult(undefined);
      setError(err instanceof Error ? err.message : '读取到账记录失败');
    }).finally(() => {
      if (!abort.signal.aborted) setBusy(false);
    });
    return () => abort.abort();
  }, [call, cursor, keyword, refresh, size]);

  const onSearch = (value: string) => {
    let key = value;
    if (value) {
      try { key = decodeCc58(value); } catch { /* Also accept a payment ID. */ }
    }
    setKeyword(key);
    pager.first();
  };
  const next = result?.anchor && result.cursor ? { anchor: result.anchor, cursor: result.cursor } : undefined;
  return <DirectoryCard title={personal ? '收款记录' : '到账记录'} actions={<Space wrap>
    <DirectorySearch label="查询收款记录" placeholder="按付款账户或付款编号查询"
      value={search} onChange={setSearch} onSearch={onSearch} />
    <Button disabled={busy} onClick={() => setRefresh(value => value + 1)}>刷新</Button>
  </Space>}>
    <div ref={frame} style={directoryListStyle}>
      {error && <Alert type="error" showIcon message={error} />}
      {!personal && result?.state === 'protocol_pending' && <Alert type="info" showIcon message="链上回执接口暂不可用" />}
      {!personal && result?.state === 'indexing' && <Alert type="info" showIcon message="正在同步最终区块的到账回执" />}
      {!personal && result?.anchor && <Typography.Text type="secondary">已核验至区块 {result.anchor.blockHeight} · {result.anchor.blockHash}</Typography.Text>}
      <Table<Receipt> rowKey={row => row.paymentId + ':' + row.period} loading={busy} dataSource={result?.items ?? []}
        className="onstate-directory-table" tableLayout="fixed" pagination={false} scroll={{ x: 700 }}
        locale={{ emptyText: result?.state === 'ready' ? '无到账记录' : '暂无可核验的回执' }}
        columns={[
          { title: '付款账户', ellipsis: true, render: (_, row) => {
            const payer = personal ? (/^0x[0-9a-f]{64}$/.test(row.payer) ? encodeCc58(row.payer) : null) : row.payer;
            return payer ? <Typography.Text copyable={personal ? { text: payer, tooltips: false } : true}>{payer}</Typography.Text> : '—';
          } },
          { title: '金额', width: 125, render: (_, row) => `${row.amount} 分` },
          { title: '期次', width: 90, dataIndex: 'period' },
          { title: '状态', width: personal ? 105 : 155, ellipsis: true, render: (_, row) => <>
            <Tag color={row.status === 'paid' ? 'green' : undefined}>{labels[row.status] ?? row.status}</Tag>
            {!personal && row.reason}
          </> },
        ]} />
      <DirectoryPager page={page} busy={busy} first={pager.first} previous={pager.previous}
        next={next ? () => pager.next(next) : undefined} />
    </div>
  </DirectoryCard>;
}
