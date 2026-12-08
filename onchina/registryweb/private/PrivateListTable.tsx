import { PRIVATE_TYPE_LABEL } from '@gmb/onchina-platform/institutions/labels';
// 展示当前私权类型的机构列表及详情入口。 / Display the list of institutions of the current types of private rights and the detailed entrance.

import { IdentityCidText } from '@gmb/onchina-platform/codes/identityCid';

import React, { useEffect, useMemo, useState } from 'react';
import { Alert, Button, Space, Table, Tag } from 'antd';
import type { ColumnsType } from 'antd/es/table';
import type { AdminAuth } from '@gmb/onchina-platform/authentication/types';
import type { InstitutionListRow, PageResult, PrivateType } from '@gmb/onchina-platform/institutions/api';
import { notice } from '@gmb/onchina-platform/controls/notice';

interface Props {
  auth: AdminAuth;
  provinceName: string;
  cityName: string;
  privateType: PrivateType;
  listInstitutions: (auth: AdminAuth, query: {
    provinceName: string;
    cityName?: string;
    privateType: PrivateType;
    q: string;
    cursor?: string | null;
    pageSize?: number;
  }) => Promise<PageResult<InstitutionListRow>>;
  onSelectInstitution?: (cidNumber: string, canManage: boolean) => void;
  refreshKey?: number;
  searchQuery?: string;
}

export const PrivateListTable: React.FC<Props> = ({
  auth,
   provinceName,
   cityName,
  privateType,
  listInstitutions,
  onSelectInstitution,
  refreshKey,
  searchQuery,
}) => {
  const [rows, setRows] = useState<InstitutionListRow[]>([]);
  const [loading, setLoading] = useState(false);
  const [chainUnavailable, setChainUnavailable] = useState(false);
  const [nextCursor, setNextCursor] = useState<string | null>(null);
  const [cursorStack, setCursorStack] = useState<string[]>([]);
  const [cursor, setCursor] = useState<string | null>(null);

  useEffect(() => {
    setCursor(null);
    setCursorStack([]);
  }, [auth.accessToken, provinceName, cityName, searchQuery, refreshKey]);

  useEffect(() => {
    let cancelled = false;
    setLoading(true);
    listInstitutions(auth, {
      provinceName, cityName: cityName || undefined,
      privateType,
      q: searchQuery?.trim() ?? '', cursor, pageSize: 50,
    }).then(data => {
      if (cancelled) return;
      setRows(data.items);
      setNextCursor(data.next_cursor ?? null);
      setChainUnavailable(data.chain_unavailable === true);
    }).catch(error => {
      if (cancelled) return;
      setRows([]);
      setNextCursor(null);
      notice.error(error, '机构列表读取失败');
    }).finally(() => {
      if (!cancelled) setLoading(false);
    });
    return () => { cancelled = true; };
  }, [auth, provinceName, cityName, searchQuery, refreshKey, cursor, privateType, listInstitutions]);

  const columns = useMemo<ColumnsType<InstitutionListRow>>(
    () => [
      {
        title: '序号',
        width: 70,
        align: 'center',
        render: (_v, _row, index) => cursorStack.length * 50 + index + 1,
      },
      { title: '身份CID号', dataIndex: 'cidNumber', width: 260, align: 'center', render: (value: string) => <IdentityCidText value={value} /> },
      {
        title: '机构全称',
        dataIndex: 'fullName',
        width: 180,
        align: 'center',
        render: (v: string | null) =>
          v ? v : <span style={{ color: '#999' }}>(未设置全称,待完善)</span>,
      },
      { title: '省/市', render: (_v, r) => `${r.provinceName}/${r.cityName}`, width: 160, align: 'center' },
      {
        title: '私权类型',
        key: 'private_type',
        width: 120,
        align: 'center',
        render: (_v, r) => r.privateType ? PRIVATE_TYPE_LABEL[r.privateType] : '',
      },
      {
        title: '法人资格',
        key: 'legal_personality',
        width: 110,
        align: 'center',
        render: (_v, r) => (
          <Tag color={r.hasLegalPersonality ? 'green' : 'default'}>
            {r.hasLegalPersonality ? '有法人资格' : '无法人资格'}
          </Tag>
        ),
      },
      { title: '注册局', dataIndex: 'registrarName', width: 170, align: 'center', render: (name, row) =>
        <>{name ?? '未记录'}{row.hasLocalRecord === false && <div>本局无档案</div>}</> },
      { title: '账户数', dataIndex: 'accountCount', width: 90, align: 'center' },
    ],
    [cursorStack.length],
  );

  const onNextPage = () => {
    if (!nextCursor) return;
    setCursorStack(stack => [...stack, nextCursor]);
    setCursor(nextCursor);
  };

  const onPrevPage = () => {
    const stack = cursorStack.slice(0, -1);
    setCursorStack(stack);
    setCursor(stack.at(-1) ?? null);
  };

  return (
    <div>
      {chainUnavailable && <Alert type="warning" showIcon message="全国链上目录暂不可用" />}
      <Table<InstitutionListRow>
        rowKey={(r) => r.cidNumber}
        loading={loading}
        dataSource={rows}
        pagination={false}
        onRow={(row) => ({
          onClick: row.hasLocalRecord === false ? undefined : () => onSelectInstitution?.(row.cidNumber, row.canManageRegistration === true),
          style: onSelectInstitution && row.hasLocalRecord !== false ? { cursor: 'pointer' } : undefined,
        })}
        columns={columns}
      />
      <Space style={{ marginTop: 12 }} wrap>
        <Button disabled={loading || cursorStack.length === 0} onClick={onPrevPage}>
          上一页
        </Button>
        <Button disabled={loading || !nextCursor} onClick={onNextPage}>
          下一页
        </Button>
      </Space>
    </div>
  );
};
