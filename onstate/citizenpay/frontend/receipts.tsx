import { Alert, Button, Space, Table, Tag, Typography } from 'antd';
import { useEffect, useState, type ReactNode } from 'react';
import { decodeCc58, encodeCc58 } from '@citizenchain/onstate-platform/codes/cc58';
import type { Anchor, MerchantRequest } from './panel';
import { DirectoryCard, DirectoryPager, DirectorySearch, directoryListStyle, useDirectoryCursor, useDirectorySize } from '@citizenchain/onstate-platform/controls/cardStyles';

type Receipt = {
  paymentId: string;
  source: 'payment' | 'settlement';
  eventIndex: number;
  payer: string;
  recipient: string;
  amount: string;
  status: string;
};
type Page = { items: Receipt[]; anchor: Anchor | null; cursor: string | null; state: string };

const labels: Record<string, string> = { paid: '已到账' };

export function Receipts({
  call, personal = false, frame: Frame = DirectoryCard, title, actions, children,
}: {
  call: MerchantRequest; personal?: boolean; frame?: typeof DirectoryCard;
  title?: string; actions?: ReactNode; children?: ReactNode;
}) {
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
  const next = !busy && result?.anchor && result.cursor ? { anchor: result.anchor, cursor: result.cursor } : undefined;
  return <Frame title={title ?? (personal ? '收款记录' : '到账记录')} actions={<Space wrap>
    <DirectorySearch label="查询收款记录" placeholder="按付款账户或付款编号查询"
      value={search} onChange={setSearch} onSearch={onSearch} />
    <Button disabled={busy} onClick={() => { pager.first(); setRefresh(value => value + 1); }}>刷新</Button>
    {actions}
  </Space>}>
    {children}
    <div ref={frame} style={directoryListStyle}>
      {error && <Alert type="error" showIcon message={error} />}
      {!personal && result?.state === 'protocol_pending' && <Alert type="info" showIcon message="链上回执接口暂不可用" />}
      {!personal && result?.state === 'indexing' && <Alert type="info" showIcon message="正在同步最终区块的到账回执" />}
      {!personal && result?.anchor && <Typography.Text type="secondary">已核验至区块 {result.anchor.blockHeight} · {result.anchor.blockHash}</Typography.Text>}
      <Table<Receipt> rowKey={row => row.paymentId} loading={busy} dataSource={result?.items ?? []}
        className="onstate-directory-table" tableLayout="fixed" pagination={false} scroll={{ x: 700 }}
        locale={{ emptyText: result?.state === 'ready' ? '无到账记录' : '暂无可核验的回执' }}
        columns={[
          { title: '来源', width: 105, render: (_, row) => row.source === 'settlement' ? '结算到账' : '单笔付款' },
          { title: '付款账户', ellipsis: true, render: (_, row) => {
            const payer = /^0x[0-9a-f]{64}$/.test(row.payer) ? encodeCc58(row.payer) : null;
            return payer ? <Typography.Text copyable={personal ? { text: payer, tooltips: false } : true}>{payer}</Typography.Text> : '—';
          } },
          // 金额始终为整分文本，避免转成 JS Number 后丢失精度。
          { title: '金额', width: 160, onCell: () => ({ style: { overflowWrap: 'anywhere' } }), render: (_, row) => `${row.amount} 分` },
          { title: '状态', width: personal ? 105 : 155, ellipsis: true, render: (_, row) => <>
            <Tag color={row.status === 'paid' ? 'green' : undefined}>{labels[row.status] ?? row.status}</Tag>
          </> },
        ]} />
      <DirectoryPager page={page} busy={busy} first={pager.first} previous={pager.previous}
        next={next ? () => pager.next(next) : undefined} />
    </div>
  </Frame>;
}
