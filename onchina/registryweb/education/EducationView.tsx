// 直接展示本局机构列表和全国公开机构搜索。 / Display the local list and nationwide institution search.

import React, { useState } from 'react';
import { Button, Card, Input } from 'antd';
import { SearchOutlined } from '@ant-design/icons';
import { EducationListTable } from './EducationListTable';
import { EducationCreateModal } from './EducationCreateModal';
import { GovDetailPage } from '../government/GovDetailPage';
import { useScope } from '@gmb/onchina-platform/authorization/useScope';
import type { AdminAuth } from '@gmb/onchina-platform/authentication/types';
import type { CidMetaResult } from '@gmb/onchina-platform/codes/api';
import { glassCardStyle, glassCardHeadStyle } from '@gmb/onchina-platform/controls/cardStyles';

interface Props {
  auth: AdminAuth;
  cidMeta: CidMetaResult | null;
}

/** 可复用的 Card title 布局:左(可选返回) + 中间绝对居中标题 / Reusable Card title layout: left (optional return) + absolute center title in the middle */
export const EducationView: React.FC<Props> = ({ auth }) => {
  const scope = useScope(auth);
  const [selectedCidNumber, setSelectedCidNumber] = useState<string | null>(null);
  const [canManage, setCanManage] = useState(false);
  const [createOpen, setCreateOpen] = useState(false);
  const [refreshKey, setRefreshKey] = useState(0);
  const [searchInput, setSearchInput] = useState('');
  const [committedSearch, setCommittedSearch] = useState('');

  const lockedProvinceName = scope.lockedProvinceName;
  const lockedCityName = scope.lockedCityName;

  // 机构详情页由公权详情页组件按存储 category 调度,列表页自身只维护返回状态。 / The details page of the institution is scheduled by the public power details page component according to the storage category, and the list page itself only maintains the return status.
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
        title="教育机构列表"
        extra={extra}
        bordered={false}
        style={glassCardStyle}
        headStyle={glassCardHeadStyle}
      >
        <EducationListTable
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

      <EducationCreateModal
        auth={auth}
        open={createOpen}
        lockedProvinceName={lockedProvinceName}
        lockedCityName={lockedCityName}
        onCancel={() => setCreateOpen(false)}
        onCreated={(result) => {
          setCreateOpen(false);
          setCanManage(true);
          setRefreshKey((k) => k + 1);
          // 创建成功直接跳详情页,继续维护账户和资料库。 / After successful creation, jump directly to the details page and continue to maintain the account and database.
          if (result?.cidNumber) {
            setSelectedCidNumber(result.cidNumber);
          }
        }}
      />
    </>
  );
};
