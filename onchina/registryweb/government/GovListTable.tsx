// 展示公权机构目录、行政范围及状态标签。 / Display the catalog, administrative scope and status labels of public authorities.

import { IdentityCidText } from '@gmb/onchina-platform/codes/identityCid';
// 公权机构列表。确定性目录,进入页面直接显示。 / List of public authorities. Determinitive directory, directly displayed on the page.

import React, { useEffect, useMemo, useState } from 'react';
import { Alert, Button, Space, Table, Tag } from 'antd';
import type { ColumnsType } from 'antd/es/table';
import { listOfficialInstitutions } from './api';
import type { AdminAuth } from '@gmb/onchina-platform/authentication/types';
import type { InstitutionListRow } from '@gmb/onchina-platform/institutions/api';
import { useInstitutionCodeLabels } from '@gmb/onchina-platform/institutions/institutionLabels';

import { notice } from '@gmb/onchina-platform/controls/notice';
import { isSubordinateRegistry } from '@gmb/onchina-platform/authorization/registryTier';


const SUBJECT_STATUS_LABEL: Record<string, string> = {
  ACTIVE: '正常',
  REVOKED: '已注销',
};

function areaText(row: InstitutionListRow) {
  return [row.provinceName, row.cityName, row.townName].filter(Boolean).join('/') || '-';
}

function nameText(row: InstitutionListRow) {
  return row.fullName || row.shortName || '';
}

function statusTag(status: string | null | undefined, labels: Record<string, string>) {
  if (!status) return <Tag>-</Tag>;
  const color = status === 'ACTIVE' ? 'green' : 'red';
  return <Tag color={color}>{labels[status] || status}</Tag>;
}

interface Props {
  auth: AdminAuth;
  provinceName: string;
  cityName: string;
  onSelectInstitution?: (cidNumber: string, canManage: boolean) => void;
  refreshKey?: number;
  searchQuery?: string;
}

export const GovListTable: React.FC<Props> = ({
  auth,
  provinceName,
  cityName,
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
  const institutionLabels = useInstitutionCodeLabels();

  useEffect(() => {
    setCursor(null);
    setCursorStack([]);
  }, [auth.accessToken, provinceName, cityName, searchQuery, refreshKey]);

  useEffect(() => {
    let cancelled = false;
    setLoading(true);
    listOfficialInstitutions(auth, {
      provinceName, cityName: cityName || undefined,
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
  }, [auth, provinceName, cityName, searchQuery, refreshKey, cursor]);

  const columns = useMemo<ColumnsType<InstitutionListRow>>(() => {
    return [
      {
        title: '序号',
        width: 70,
        align: 'center',
        render: (_v, _row, index) =>
          cursorStack.length * 50 + index + 1,
      },
      { title: '身份CID号', dataIndex: 'cidNumber', width: 260, align: 'center', render: (value: string) => <IdentityCidText value={value} /> },
      {
        title: '机构全称',
        width: 180,
        align: 'center',
        render: (_v, row) => nameText(row) || <span style={{ color: '#999' }}>(未设置全称)</span>,
      },
      { title: '行政区', width: 180, align: 'center', render: (_v, row) => areaText(row) },
      {
        title: '机构类型',
        dataIndex: 'institutionCode',
        width: 130,
        align: 'center',
        render: (v: string) => institutionLabels[v] || v,
      },
      {
        title: '状态',
        dataIndex: 'status',
        width: 100,
        align: 'center',
        render: (v: string) => statusTag(v, SUBJECT_STATUS_LABEL),
      },
      { title: '注册局', dataIndex: 'registrarName', width: 170, align: 'center', render: (name, row) =>
        <>{name ?? '未记录'}{row.hasLocalRecord === false && <div>本局无档案</div>}</> },
      { title: '账户数', dataIndex: 'accountCount', width: 90, align: 'center' },
    ];
  }, [cursorStack.length, institutionLabels]);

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
        dataSource={rows.filter(row => !isSubordinateRegistry(row.institutionCode))}
        pagination={false}
        onRow={(row) => ({
          onClick: row.hasLocalRecord === false ? undefined : () => onSelectInstitution?.(row.cidNumber, row.canManageRegistration === true),
          style: onSelectInstitution && row.hasLocalRecord !== false ? { cursor: 'pointer' } : undefined,
        })}
        columns={columns}
      />
      <Space style={{ marginTop: 12 }} wrap>
        <Button disabled={loading || cursorStack.length === 0} onClick={onPrevPage}>上一页</Button>
        <Button disabled={loading || !nextCursor} onClick={onNextPage}>下一页</Button>
      </Space>
    </div>
  );
};
