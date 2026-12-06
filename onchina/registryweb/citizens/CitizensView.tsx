// 展示辖区公民列表、类型筛选及档案详情入口。 / Display the list of citizens in the jurisdiction, type screening and file details.

import { IdentityCidText } from '@gmb/onchina-platform/codes/identityCid';
// 注册局顶层视图 —— activeView === 'citizens' 分支。 / Top-level view of the registry - activeView === 'citizens' branch.
// 包含:citizen 列表 + 搜索栏 + 表格 + 直接录入公民弹窗。 / Including: citizen list + search bar + table + direct input citizen pop-up window.

import { useCallback, useEffect, useRef, useState } from 'react';
import { Alert, Button, Card, Form, Input, Space, Table, Tag, Typography } from 'antd';
import { PlusOutlined, SearchOutlined } from '@ant-design/icons';

import type { ColumnsType } from 'antd/es/table';
import {
  listCitizens,
  type CitizenRow,
  type CitizenChainLookup,
} from './api';
import { useAuth } from '@gmb/onchina-platform/authentication/useAuth';
import { useScope } from '@gmb/onchina-platform/authorization/useScope';
import { glassCardStyle, glassCardHeadStyle } from '@gmb/onchina-platform/controls/cardStyles';
import { CitizenCreateModal } from './CitizenCreateModal';
import { CitizenDetailPage } from './CitizenDetailPage';
import { notice } from '@gmb/onchina-platform/controls/notice';

const CITIZEN_PAGE_SIZE = 50;

function makeCitizenName(row: Pick<CitizenRow, 'familyName' | 'givenName'>) {
  return `${row.familyName ?? ''}${row.givenName ?? ''}`.trim() || '-';
}

/** 从 CID 机构段(第二段前 4 位)派生人主体类型:CTZN=公民 / NATP=居民。 / The main type of people derived from the CID institutional segment (the first 4 digits of the second paragraph): CTZN = citizen / NATP = resident. */
function citizenTypeLabel(cidNumber: string): string {
  const code = cidNumber.split('-')[1]?.slice(0, 4);
  if (code === 'CTZN') return '公民';
  if (code === 'NATP') return '居民';
  return '-';
}

type CitizenListRow = CitizenRow | { id: null; cidNumber: string };

export function CitizensView() {
  const { auth, capabilities } = useAuth();
  const scope = useScope(auth);
  const [searchForm] = Form.useForm<{ cidNumber: string }>();
  const [rows, setRows] = useState<CitizenRow[]>([]);
  const [loading, setLoading] = useState(false);
  const [searchCid, setSearchCid] = useState('');
  const [nextCursor, setNextCursor] = useState<string | null>(null);
  const [cursorStack, setCursorStack] = useState<string[]>([]);

  // 直接录入弹窗控制 / Directly enter the pop-up window control
  const [createModalOpen, setCreateModalOpen] = useState(false);
  const [selectedCitizen, setSelectedCitizen] = useState<CitizenRow | null>(null);
  const [registrars, setRegistrars] = useState<Record<string, string | null>>({});
  const [chainLookup, setChainLookup] = useState<CitizenChainLookup | null>(null);
  const [chainUnavailable, setChainUnavailable] = useState(false);
  const requestVersion = useRef(0);
  const activeProvinceName = scope.lockedProvinceName;
  const activeCityName = scope.lockedCityName;

  const refreshList = useCallback(async (cidNumber: string, cursor?: string | null) => {
    if (!auth) return;
    const version = ++requestVersion.current;
    setLoading(true);
    try {
      const page = await listCitizens(auth, cidNumber, cursor, CITIZEN_PAGE_SIZE);
      if (version !== requestVersion.current) return;
      setRows(page.items);
      setNextCursor(page.nextCursor ?? null);
      setRegistrars(page.registrars);
      setChainLookup(page.chainLookup);
      setChainUnavailable(page.chainUnavailable);
    } catch (error) {
      if (version !== requestVersion.current) return;
      setRows([]);
      setNextCursor(null);
      setRegistrars({});
      setChainLookup(null);
      setChainUnavailable(false);
      notice.error(error, '查询失败');
    } finally {
      if (version === requestVersion.current) setLoading(false);
    }
  }, [auth]);

  useEffect(() => {
    setRows([]);
    setSearchCid('');
    setNextCursor(null);
    setCursorStack([]);
    setSelectedCitizen(null);
    setCreateModalOpen(false);
    setRegistrars({});
    setChainLookup(null);
    setChainUnavailable(false);
    setLoading(false);
    searchForm.resetFields();
    void refreshList('');
    return () => { requestVersion.current++; };
  }, [refreshList, searchForm]);

  const onSearch = async (values: { cidNumber: string }) => {
    const cidNumber = values.cidNumber?.trim() || '';
    setSearchCid(cidNumber);
    setCursorStack([]);
    await refreshList(cidNumber);
  };

  const onNextPage = async () => {
    if (!nextCursor) return;
    setCursorStack((prev) => [...prev, nextCursor]);
    await refreshList(searchCid, nextCursor);
  };

  const onPrevPage = async () => {
    if (cursorStack.length === 0) return;
    const stack = [...cursorStack];
    stack.pop();
    const prevCursor = stack.length > 0 ? stack[stack.length - 1] : null;
    setCursorStack(stack);
    await refreshList(searchCid, prevCursor);
  };

  // 录入成功后，用返回的新身份CID号 自动回填搜索框并查询，让新公民立即显示在列表。 / After successful entry, automatically fill in the search box and query with the returned new identity CID number, so that the new citizen can be displayed in the list immediately.
  // 拿不到新号(理论不应发生)时回退到沿用当前关键字刷新。 / When you can't get a new account (theory shouldn't happen), go back to the current cidNumber to refresh.
  const handleCreated = async (createdCid?: string) => {
    const next = createdCid?.trim();
    if (next) {
      searchForm.setFieldsValue({ cidNumber: next });
      setSearchCid(next);
      setCursorStack([]);
      await refreshList(next);
      return;
    }
    await refreshList(searchCid);
  };

  const handleCitizenUpdated = useCallback((next: CitizenRow) => {
    setSelectedCitizen(next);
    setRows((prev) => prev.map((row) => (row.cidNumber === next.cidNumber ? next : row)));
  }, []);

  const statusTag = (status: string | undefined) => (
    status === 'NORMAL' ? <Tag color="green">正常</Tag> : <Tag color="red">注销</Tag>
  );

  const citizenColumns: ColumnsType<CitizenListRow> = [
    {
      title: '序号',
      width: 80,
      align: 'center',
      render: (_v: unknown, _r: CitizenListRow, idx: number) => cursorStack.length * CITIZEN_PAGE_SIZE + idx + 1,
    },
    {
      title: '护照号',
      dataIndex: 'passportNo',
      align: 'center',
      render: (v: string | undefined) => v ?? '-',
    },
    {
      title: '身份CID号',
      dataIndex: 'cidNumber',
      align: 'center',
      render: (v: string | undefined) => <IdentityCidText value={v ?? '-'} />,
    },
    {
      title: '类型',
      width: 90,
      align: 'center',
      render: (_v: unknown, row) =>
        row.cidNumber ? <Tag color="geekblue">{citizenTypeLabel(row.cidNumber)}</Tag> : '-',
    },
    {
      title: '姓名',
      align: 'center',
      render: (_v: unknown, row) => row.id === null ? '-' : makeCitizenName(row),
    },
    {
      title: '注册局',
      align: 'center',
      render: (_value, row) => chainUnavailable ? '读取失败' : registrars[row.cidNumber] ?? '无',
    },
    {
      title: '投票状态',
      dataIndex: 'voteStatus',
      width: 120,
      align: 'center',
      render: (v: string | undefined, row) => {
        if (chainLookup?.cidNumber === row.cidNumber && chainLookup.status !== 'MISSING') {
          if (chainLookup.status === 'REVOKED') return statusTag('REVOKED');
          if (chainLookup.identityLevel === 'CANDIDATE') return <Tag color="blue">竞选身份</Tag>;
          if (chainLookup.identityLevel === 'VOTING') return <Tag color="green">投票身份</Tag>;
          return <Tag>仅占号</Tag>;
        }
        return row.id === null ? '-' : statusTag(v);
      },
    },
  ];

  if (auth && selectedCitizen) {
    return (
      <CitizenDetailPage
        auth={auth}
        citizen={selectedCitizen}
        canWrite={capabilities.canBusinessWrite}
        provinceName={selectedCitizen.provinceName ?? activeProvinceName}
        cityName={selectedCitizen.cityName ?? activeCityName}
        onBack={() => {
          setSelectedCitizen(null);
          void refreshList(searchCid, cursorStack.at(-1));
        }}
        onUpdated={handleCitizenUpdated}
      />
    );
  }

  const visibleRows: CitizenListRow[] =
    rows.length === 0 && chainLookup && chainLookup.status !== 'MISSING'
      ? [{ id: null, cidNumber: chainLookup.cidNumber }]
      : rows;

  return (
    <>
      <Card
        title={<Typography.Title level={4} style={{ margin: 0 }}>公民 / 居民列表</Typography.Title>}
        bordered={false}
        style={glassCardStyle}
        headStyle={glassCardHeadStyle}
        extra={
          <Form form={searchForm} layout="inline" onFinish={onSearch} style={{ rowGap: 12 }}>
            <Form.Item
              name="cidNumber"
              style={{ marginBottom: 0 }}
              rules={[{ validator: async (_rule, value?: string) => {
                const cid = value?.trim();
                if (cid && !/^[A-Z0-9]{5}-(CTZN|NATP)[A-Z0-9]-[0-9]{9}-[0-9]{4,10}$/.test(cid)) {
                  throw new Error('请输入完整的公民或居民身份CID号');
                }
              } }]}
            >
              <Input
                style={{ width: 315, maxWidth: '72vw' }}
                placeholder="请输入身份CID号查询"
                allowClear
                onClear={() => void onSearch({ cidNumber: '' })}
                disabled={!auth}
                onPressEnter={() => searchForm.submit()}
                suffix={
                  <SearchOutlined
                    onClick={() => searchForm.submit()}
                    style={{ color: loading ? '#999' : '#1677ff', cursor: 'pointer' }}
                  />
                }
              />
            </Form.Item>
            {capabilities.canBusinessWrite && (
              <Form.Item style={{ marginBottom: 0 }}>
                <Button
                  type="primary"
                  icon={<PlusOutlined />}
                  disabled={!auth || !activeProvinceName}
                  onClick={() => setCreateModalOpen(true)}
                >
                  新增公民 / 居民
                </Button>
              </Form.Item>
            )}
          </Form>
        }
      >
        {chainUnavailable && <Alert type="warning" showIcon message="链上查询失败" style={{ marginBottom: 12 }} />}
        {chainLookup?.status === 'MISSING' && rows.length > 0 &&
          <Alert type="info" showIcon message="链上未查到该 CID" style={{ marginBottom: 12 }} />}
        {visibleRows[0]?.id === null &&
          <Alert type="info" showIcon message="本局未建档" style={{ marginBottom: 12 }} />}
        <Table<CitizenListRow>
          rowKey="cidNumber"
          dataSource={visibleRows}
          locale={{ emptyText: searchCid && !chainUnavailable ? '未查询到该 CID' : '暂无档案' }}
          loading={loading}
          pagination={false}
          columns={citizenColumns}
          scroll={{ x: 980 }}
          onRow={(record) => ({
            onClick: (event) => {
              // 行点击进入公民详情页,详情页再承接钱包签名与链上推送。 / Click to enter the citizen details page, and the details page will then undertake the wallet signature and on-chain push.
              const target = event.target as EventTarget | null;
              if (target instanceof Element && target.closest('[data-row-action="true"]')) return;
              if (record.id !== null) setSelectedCitizen(record);
            },
            style: { cursor: record.id === null ? 'default' : 'pointer' },
          })}
        />
        {!searchCid && <Space style={{ marginTop: 12, width: '100%', justifyContent: 'flex-end' }}>
          <Typography.Text type="secondary">
            第 {cursorStack.length + 1} 页 · 每页 {CITIZEN_PAGE_SIZE} 条
          </Typography.Text>
          <Button disabled={loading || cursorStack.length === 0} onClick={onPrevPage}>
            上一页
          </Button>
          <Button disabled={loading || !nextCursor} onClick={onNextPage}>
            下一页
          </Button>
        </Space>}
      </Card>

      {auth && capabilities.canBusinessWrite && (
        <CitizenCreateModal
          auth={auth}
          open={createModalOpen}
          provinceName={activeProvinceName}
          cityName={activeCityName}
          onClose={() => setCreateModalOpen(false)}
          onCreated={handleCreated}
        />
      )}
    </>
  );
}
