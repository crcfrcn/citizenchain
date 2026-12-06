// 直接展示本局机构列表和全国公开机构搜索。 / Display the local list and nationwide institution search.

import React, { useEffect, useState } from 'react';
import { Button, Card, Input } from 'antd';
import { SearchOutlined } from '@ant-design/icons';
import { GovListTable } from './GovListTable';
import { GovCreateModal } from './GovCreateModal';
import { GovDetailPage } from './GovDetailPage';
import { useScope } from '@gmb/onchina-platform/authorization/useScope';
import type { AdminAuth } from '@gmb/onchina-platform/authentication/types';
import type { CidMetaResult } from '@gmb/onchina-platform/codes/api';
import { glassCardStyle, glassCardHeadStyle } from '@gmb/onchina-platform/controls/cardStyles';

interface Props {
  auth: AdminAuth;
  cidMeta: CidMetaResult | null;
  resetToken?: number;
}

/** 可复用的 Card title 布局:左(可选返回) + 中间绝对居中标题 / Reusable Card title layout: left (optional return) + absolute center title in the middle */
export const GovView: React.FC<Props> = ({ auth, resetToken = 0 }) => {
  const scope = useScope(auth);
  const [selectedCidNumber, setSelectedCidNumber] = useState<string | null>(null);
  const [canManage, setCanManage] = useState(false);
  const [createOpen, setCreateOpen] = useState(false);
  const [refreshKey, setRefreshKey] = useState(0);
  const [searchInput, setSearchInput] = useState('');
  const [committedSearch, setCommittedSearch] = useState('');

  useEffect(() => {
    // 顶层 tab 切换必须打断详情页状态,避免停留在旧详情。 / The top tab switch must interrupt the state of the details page to avoid staying in the old details.
    setSelectedCidNumber(null);
    setCreateOpen(false);
    setSearchInput('');
    setCommittedSearch('');
  }, [auth.accountId, resetToken]);

  const lockedProvinceName = scope.lockedProvinceName;
  const lockedCityName = scope.lockedCityName;

  // 机构详情页由公权详情页组件接管,列表页自身只维护返回状态。 / The institutional details page is taken over by the public power details page component, and the list page itself only maintains the return status.
  if (selectedCidNumber) {
    return (
      <GovDetailPage
        auth={auth}
        cidNumber={selectedCidNumber}
        canWrite={scope.canWrite && canManage}
        onBack={() => {
          setSelectedCidNumber(null);
          setRefreshKey((k) => k + 1);
        }}
      />
    );
  }

  const extra = (
    <div style={{ display: 'flex', flexWrap: 'wrap', gap: 8, justifyContent: 'flex-end' }}>
      <Input.Search
        aria-label="查询机构"
        placeholder="请输入机构名称或身份CID号查询"
        value={searchInput}
        allowClear
        style={{ width: 315, maxWidth: '65vw' }}
        onChange={event => {
          setSearchInput(event.target.value);
          if (!event.target.value) setCommittedSearch('');
        }}
        onSearch={value => setCommittedSearch(value.trim())}
        enterButton={<SearchOutlined aria-label="搜索" />}
      />
      {scope.canWrite && <Button type="primary" onClick={() => setCreateOpen(true)}>新增机构</Button>}
    </div>
  );

  return (
    <>
      <Card
        title="公权机构列表"
        extra={extra}
        bordered={false}
        style={glassCardStyle}
        headStyle={glassCardHeadStyle}
      >
        <GovListTable
          auth={auth}
          provinceName={lockedProvinceName ?? ''}
          cityName={lockedCityName ?? ''}
          refreshKey={refreshKey}
          searchQuery={committedSearch}
          onSelectInstitution={(cid, manageable) => {
            setCanManage(manageable);
            setSelectedCidNumber(cid);
          }}
        />
      </Card>

      <GovCreateModal
        auth={auth}
        open={createOpen}
        lockedProvinceName={lockedProvinceName}
        lockedCityName={lockedCityName}
        onCancel={() => setCreateOpen(false)}
        onCreated={(result) => {
          setCreateOpen(false);
          setCanManage(true);
          setRefreshKey((k) => k + 1);
          // 创建成功跳详情:G 公权机构只读查看,F 非法人补名称/查看所属法人 / Create successful jump details: G Public authority institution read-only view, F Incorporated person supplement name/view affiliated legal person
          if (result?.cidNumber) setSelectedCidNumber(result.cidNumber);
        }}
      />
    </>
  );
};
