// 组合本机构账户查询及自定义账户新增和关闭提案界面。 / Combine the agency's account inquiry and custom account to add and close the proposal interface.

import { useEffect, useState } from 'react';
import { Alert, Button, Card, Input, Space } from 'antd';
import type { AdminAuth } from '../authentication/types';
import { getOwnInstitution } from '../institutions/governance';
import { submitChainSign, useChainSign } from '../qr/useChainSign';
import { deleteAccount, listAccounts, type InstitutionAccount } from './api';
import { AccountList } from './AccountList';
import { CreateAccountModal } from './CreateAccountModal';
import { notice } from '../controls/notice';

export type AccountManageSectionProps = {
  auth: AdminAuth;
};

export function AccountManageSection({ auth }: AccountManageSectionProps) {
  const [cidNumber, setCidNumber] = useState('');
  const [cidFullName, setCidFullName] = useState('');
  const [accounts, setAccounts] = useState<InstitutionAccount[]>([]);
  const [loading, setLoading] = useState(false);
  const [createOpen, setCreateOpen] = useState(false);
  // 删除账户提案的发起岗位码;runtime 据此校验发起提案权限。 / Delete the initiating position code of the account proposal; runtime will verify the authority to initiate the proposal accordingly.
  const [proposerRoleCode, setProposerRoleCode] = useState('');
  // refreshKey 自增触发本机构账户重载(增删成功后调用 reload)。 / refreshKey self-increment triggers the reload of the institution's account (call reload after successful addition and deletion).
  const [refreshKey, setRefreshKey] = useState(0);
  // 增/删都是发起内部投票提案,复用统一冷签扫码 hook。 / The addition/deletion is to initiate an internal voting proposal, and reuse the unified cold sign to scan the code hook.
  const { signChain, chainSignModal } = useChainSign('账户提案签名');

  useEffect(() => {
    let cancelled = false;
    setLoading(true);
    getOwnInstitution(auth)
      .then(async (detail) => {
        if (cancelled) return;
        const cid = detail.institution.cidNumber;
        setCidNumber(cid);
        setCidFullName(detail.institution.cidFullName ?? '');
        // 账户明细一律从链上真源读取(/accounts 后端已改链读)。 / All account details are read from the real source on the chain (/accounts back-end has been changed to chain reading).
        const list = await listAccounts(auth, cid);
        if (!cancelled) setAccounts(list);
      })
      .catch((err) => {
        if (!cancelled) notice.error(err, '加载本机构账户失败');
      })
      .finally(() => {
        if (!cancelled) setLoading(false);
      });
    return () => {
      cancelled = true;
    };
  }, [auth.accessToken, refreshKey]);

  const reload = () => setRefreshKey((v) => v + 1);

  const onDeleteAccount = async (accountName: string) => {
    const roleCode = proposerRoleCode.trim();
    if (!roleCode) {
      notice.error('请先填写发起岗位码');
      return;
    }
    try {
      const prepared = await deleteAccount(auth, cidNumber, accountName, roleCode);
      const signed = await signChain(prepared.requestId, prepared.signRequest);
      await submitChainSign(auth, prepared.requestId, signed.accountId, signed.signature);
      notice.success(`账户 "${accountName}" 关闭提案已提交,机构内部投票通过后生效`);
      reload();
    } catch (err) {
      notice.error(err, '');
    }
  };

  return (
    <Card
      title={`账户管理(${accounts.length})`}
      extra={
        <Button type="primary" disabled={!cidNumber} onClick={() => setCreateOpen(true)}>
          + 新建账户
        </Button>
      }
    >
      <Space direction="vertical" size={12} style={{ width: '100%' }}>
        <Alert
          type="info"
          showIcon
          message="账户增删都是发起本机构内部投票提案,不会立即生效"
          description="管理员公民钱包扫码后只签名一次并显示响应二维码;链上中国回扫响应后统一验签、预检并提交链上。机构内部投票通过后账户才在链上生效。"
        />
        <Input
          placeholder="发起岗位码(删除账户提案需要)"
          value={proposerRoleCode}
          onChange={(e) => setProposerRoleCode(e.target.value)}
          maxLength={64}
          style={{ maxWidth: 320 }}
        />
        <AccountList accounts={accounts} loading={loading} canDelete onDelete={onDeleteAccount} />
      </Space>
      <CreateAccountModal
        auth={auth}
        cidNumber={cidNumber}
        cidFullName={cidFullName}
        existingAccounts={accounts}
        open={createOpen}
        onCancel={() => setCreateOpen(false)}
        onCreated={() => {
          setCreateOpen(false);
          reload();
        }}
      />
      {chainSignModal}
    </Card>
  );
}
