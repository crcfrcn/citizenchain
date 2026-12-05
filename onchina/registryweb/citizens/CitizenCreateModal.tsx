// 采集公民或居民类型，协调CID占号、账户回签及管理员冷签。 / Collect the type of citizen or resident, coordinate the CID account number, account back signature and administrator cold signature.

import { useState } from 'react';
import { Alert, Button, Form, Input, Modal, Select } from 'antd';

import type { AdminAuth } from '@gmb/onchina-platform/authentication/types';
import { submitChainSign, useChainSign } from '@gmb/onchina-platform/qr/useChainSign';
import {
  prepareCitizenOccupy,
  submitCitizenOccupy,
  type CreateCitizenInput,
  type CreateCitizenResult,
  type CitizenType,
} from './api';
import { notice } from '@gmb/onchina-platform/controls/notice';

interface Props {
  auth: AdminAuth | null;
  open: boolean;
  provinceName: string | null;
  cityName: string | null;
  onClose: () => void;
  /** 占号成功后回填新身份CID号 并刷新列表。 / After the account is successful, fill in the new identity CID number and refresh the list. */
  onCreated: (cidNumber: string) => Promise<void> | void;
}

interface FormValues {
  cidType: CitizenType;
  mainAccount: string;
  firstBackup: string;
  secondBackup: string;
}

export function CitizenCreateModal({
  auth,
  open,
  provinceName,
  cityName,
  onClose,
  onCreated,
}: Props) {
  const [form] = Form.useForm<FormValues>();
  const [submitting, setSubmitting] = useState(false);
  // 两次扫码:公民本人扫「占号签名」,注册局管理员扫「链上占即绑冷签」。 / Scan the code twice: the citizen himself scans the "signature of the account", and the administrator of the registry scans the "on-chain occupation is tied to the cold signature".
  const { signChain: signCitizen, chainSignModal: citizenSignModal } = useChainSign(
    '请公民本人用公民钱包 / 公民App 扫码占号',
  );
  const { signChain: signAdmin, chainSignModal: adminSignModal } = useChainSign(
    '注册局管理员冷签占号交易',
  );

  const scopeReady = Boolean(auth && provinceName && cityName);

  const onSubmit = async (values: FormValues) => {
    if (!auth) {
      notice.error('请先登录');
      return;
    }
    if (!scopeReady) {
      notice.error('当前登录缺少办理城市');
      return;
    }
    const payload: CreateCitizenInput = {
      cidType: values.cidType,
      accountIds: [values.mainAccount, values.firstBackup, values.secondBackup],
    };
    setSubmitting(true);
    try {
      // 段1:发号 + 公民钱包域签名占号 QR(占即绑,b.u 空、钱包自填本账户)。 / Section 1: Issue number + CitizenWallet domain signature account number QR (occupy immediately bind, b.u empty, wallet self-fill in this account).
      const prepared = await prepareCitizenOccupy(auth, payload);
      // 段1→2:公民本人扫码占号,返回其钱包账户与占号签名。 / Paragraph 1→2: The citizen himself scans the code and returns to his wallet account and signature.
      const signatures: string[] = [];
      for (const [slot, request] of prepared.citizenSignRequests.entries()) {
        const signed = await signCitizen(`${prepared.requestId}-${slot}`, request);
        signatures.push(signed.signature);
      }
      const admin = await submitCitizenOccupy(
        auth,
        prepared.requestId,
        signatures,
      );
      // 段2→3:注册局管理员冷签占即绑 extrinsic 并提交进块。 / Section 2→3: The registry administrator's cold signature immediately binds extrinsic and submits it into the block.
      const adminSigned = await signAdmin(admin.requestId, admin.signRequest);
      const submitted = await submitChainSign<CreateCitizenResult>(
        auth,
        admin.requestId,
        adminSigned.accountId,
        adminSigned.signature,
      );
      const result = submitted.citizen;
      if (!result) {
        throw new Error('占号已上链,但记录落库结果缺失');
      }
      notice.success(`占号上链成功,身份CID号：${result.cidNumber}`);
      form.resetFields();
      onClose();
      await onCreated(result.cidNumber);
    } catch (err) {
      notice.error(err, '占号失败');
    } finally {
      setSubmitting(false);
    }
  };

  return (
    <>
      <Modal
        title={<div style={{ textAlign: 'center', width: '100%' }}>注册局占号(新增公民 / 居民)</div>}
        open={open}
        onCancel={onClose}
        destroyOnClose
        width={560}
        footer={[
          <Button key="cancel" onClick={onClose}>
            取消
          </Button>,
          <Button
            key="submit"
            type="primary"
            loading={submitting}
            disabled={!scopeReady}
            onClick={() => form.submit()}
          >
            {submitting ? '占号中...' : '发起占号'}
          </Button>,
        ]}
      >
        {!scopeReady && (
          <Alert
            type="warning"
            showIcon
            style={{ marginBottom: 16 }}
            message="请先选择办理城市后再占号"
          />
        )}
        <Alert
          type="info"
          showIcon
          style={{ marginBottom: 16 }}
          message="先填主账户和两个副账户。三个钱包分别扫码授权后，由注册局管理员冷签上链。"
        />
        <Form form={form} layout="vertical" onFinish={onSubmit} initialValues={{ cidType: 'CTZN' }}>
          <Form.Item
            label="人主体类型"
            name="cidType"
            rules={[{ required: true, message: '请选择人主体类型' }]}
          >
            <Select
              options={[
                { value: 'CTZN', label: '公民(CTZN)' },
                { value: 'NATP', label: '居民(NATP)' },
              ]}
            />
          </Form.Item>
          {([
            ['mainAccount', '主账户'],
            ['firstBackup', '副账户 2'],
            ['secondBackup', '副账户 3'],
          ] as const).map(([name, label]) => (
            <Form.Item key={name} name={name} label={label} rules={[{ required: true }]}>
              <Input />
            </Form.Item>
          ))}
          <div style={{ display: 'grid', gridTemplateColumns: '1fr 1fr', columnGap: 16 }}>
            <Form.Item label="居住省">
              <Input readOnly value={provinceName ?? ''} />
            </Form.Item>
            <Form.Item label="居住市">
              <Input readOnly value={cityName ?? ''} />
            </Form.Item>
          </div>
        </Form>
      </Modal>
      {citizenSignModal}
      {adminSignModal}
    </>
  );
}
