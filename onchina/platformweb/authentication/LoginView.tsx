// 呈现管理员二维码登录及任职机构和岗位选择。 / Present the administrator's QR code login and the choice of the institution and position.

import { IdentityCidText } from '../codes/identityCid';
// 独立的登录页组件:渲染未登录态(QR 扫码登录 + 签名请求/响应), / Independent login page component: render unlogged state (QR scan login + signature request/response),
// 持有登录相关 state / handler / useEffect / videoRef, / Hold the login-related state / handler / useEffect / videoRef,
// 登录成功后通过 useAuth().setAuth 写入全局,App.tsx 只负责在 !auth 时渲染 <LoginView />。 / After logging in successfully, write to the global through useAuth().setAuth, App.tsx is only responsible for ! Render <LoginView /> when auth.

import { useCallback, useEffect, useState } from 'react';
import { Button, Modal, Radio, Space, Typography } from 'antd';
import { QrcodeOutlined } from '@ant-design/icons';
import { useAuth } from './useAuth';
import { writeStoredAuth } from './storage';
import { parseSignedLoginPayload } from '../qr/parseSignedPayload';
import { CitizenSignaturePanel } from '../qr/CitizenSignaturePanel';
import { parseQrEnvelope } from '../qr/citizenQr';
import type { AdminAuth } from './types';
import type { AdminIdentifyResult, AdminQrSignRequestResult, NodeBindingRequired } from './api';
import {
  completeAdminQrLogin,
  confirmNodeBinding,
  createAdminQrSignRequest,
  queryAdminQrLoginResult,
} from './api';
import { notice } from '../controls/notice';
import { ApiError } from '../workspace/http';

function createSessionId(): string {
  if (typeof crypto !== 'undefined' && typeof crypto.randomUUID === 'function') {
    return crypto.randomUUID();
  }
  return `sid-${Date.now()}-${Math.random().toString(16).slice(2)}`;
}

export function LoginView() {
  const { auth, setAuth } = useAuth();
  const [pendingQrLogin, setPendingQrLogin] = useState<AdminQrSignRequestResult | null>(null);
  const [pendingBinding, setPendingBinding] = useState<NodeBindingRequired | null>(null);
  const [now, setNow] = useState(() => Math.floor(Date.now() / 1000));
  const remainingSeconds = pendingQrLogin ? Math.max(0, pendingQrLogin.expiresAt - now) : 0;
  const [selectedCandidateId, setSelectedCandidateId] = useState('');
  const [challengeLoading, setChallengeLoading] = useState(false);
  const [scanSubmitting, setScanSubmitting] = useState(false);
  const [bindingSubmitting, setBindingSubmitting] = useState(false);

  const finishLogin = useCallback((accessToken: string, admin: AdminIdentifyResult) => {
    const nextAuth: AdminAuth = {
      bindingRevision: admin.bindingRevision,
      personCid: admin.personCid,
      roleCode: admin.roleCode,
      setupRequired: admin.setupRequired,
      accessToken: accessToken,
      accountId: admin.accountId,
      institutionCidNumber: admin.institutionCidNumber,
      institutionCode: admin.institutionCode,
      adminLevel: admin.adminLevel ?? null,
      capabilities: admin.capabilities,
      workspace: admin.workspace,
      familyName: admin.familyName,
      givenName: admin.givenName,
      scopeProvinceName: admin.scopeProvinceName ?? null,
      scopeCityName: admin.scopeCityName ?? null,
      scopeTownName: admin.scopeTownName ?? null,
      cidShortName: admin.cidShortName ?? null,
    };
    setAuth(nextAuth);
    writeStoredAuth(nextAuth);
    setPendingQrLogin(null);
    setPendingBinding(null);
    setSelectedCandidateId('');
    notice.success('登录成功');
  }, [setAuth]);

  // 登录第 1 步只收账户码：管理员私钥保管在离线的 CitizenWallet，账户码由它自己就能 / Log in step 1 Only receive the account code: the administrator's private key is kept in the offline CitizenWallet, and the account code can be done by itself.
  // 出示，不需要联网热钱包参与。CID 与管理员姓名一律由链上反查，不信二维码自述。 / Show it, you don't need to participate in the online hot wallet. CID and the administrator's name are all checked on the chain. If you don't believe the QR code, it will be self-reported.
  const onScanIdentity = useCallback(async (raw: string) => {
    setChallengeLoading(true);
    try {
      const walletCode = parseQrEnvelope(raw);
      if (walletCode.kind !== 'account_id_code') {
        throw new Error(
          `必须扫描 QR_V1 账户码（钱包 → 账户详情右上角二维码），当前类型为 ${walletCode.kind}`,
        );
      }
      const sessionId = createSessionId();
      const origin = window.location.origin;
      const challenge = await createAdminQrSignRequest({
        identityQr: raw,
        origin,
        sessionId: sessionId,
      });
      setNow(Math.floor(Date.now() / 1000));
      setPendingQrLogin(challenge);
      notice.success('已生成该账户登录二维码');
    } catch (err) {
      notice.error(err, '账户码读取失败');
      setPendingQrLogin(null);
    } finally {
      setChallengeLoading(false);
    }
  }, []);

  const resetIdentityScan = () => {
    setPendingQrLogin(null);
  };

  const onCompleteSignedLogin = useCallback(async (raw: string) => {
    if (!pendingQrLogin) {
      notice.error('请先重新识别账户码');
      return;
    }
    setScanSubmitting(true);
    try {
      const payload = parseSignedLoginPayload(raw, pendingQrLogin.challengeId);
      const completion = await completeAdminQrLogin({
        challengeId: payload.challengeId,
        sessionId: pendingQrLogin.sessionId,
        accountId: payload.accountId,
        signature: payload.signature,
      });
      if (completion.status === 'BINDING_REQUIRED' && completion.binding) {
        setPendingBinding(completion.binding);
        setSelectedCandidateId(completion.binding.candidates[0]?.candidateId ?? '');
        notice.success('请选择本次任职机构和岗位');
        return;
      }
      if (completion.status === 'SUCCESS' && completion.accessToken && completion.admin) {
        finishLogin(completion.accessToken, completion.admin);
        return;
      }
      const status = await queryAdminQrLoginResult(
        pendingQrLogin.challengeId,
        pendingQrLogin.sessionId,
      );
      if (status.status === 'SUCCESS' && status.accessToken && status.admin) {
        finishLogin(status.accessToken, status.admin);
      }
    } catch (err) {
      const msg = err instanceof Error ? err.message : '';
      if (msg.toLowerCase().includes('admin not found')) {
        notice.error('没有当前有效的机构岗位任职');
      } else {
        notice.error(err, '登录签名响应处理失败');
      }
    } finally {
      setScanSubmitting(false);
    }
  }, [finishLogin, pendingQrLogin]);

  const onConfirmBinding = async () => {
    if (!pendingBinding || !selectedCandidateId) return;
    setBindingSubmitting(true);
    try {
      const result = await confirmNodeBinding({
        bindingChallengeId: pendingBinding.bindingChallengeId,
        candidateId: selectedCandidateId,
      });
      finishLogin(result.accessToken, result.admin);
    } catch (err) {
      notice.error(err, '选择任职失败');
    } finally {
      setBindingSubmitting(false);
    }
  };

  // 倒计时只读服务端截止时间；网络重试不会延长挑战的有效期。 / The countdown is read-only server deadline; network retry will not extend the validity of the challenge.
  useEffect(() => {
    if (!pendingQrLogin) return;
    const timer = window.setInterval(() => setNow(Math.floor(Date.now() / 1000)), 1000);
    return () => window.clearInterval(timer);
  }, [pendingQrLogin]);
  useEffect(() => {
    if (!pendingQrLogin || remainingSeconds > 0) return;
    setPendingQrLogin(null);
    notice.warning('二维码已过期，请重新识别账户码');
  }, [pendingQrLogin, remainingSeconds]);

  // QR 后台轮询 effect / QR background polling effect
  useEffect(() => {
    if (auth || !pendingQrLogin) return;
    let cancelled = false;
    let polling = false;
    const timer = window.setInterval(async () => {
      if (cancelled || polling) return;
      polling = true;
      try {
        const status = await queryAdminQrLoginResult(
          pendingQrLogin.challengeId,
          pendingQrLogin.sessionId,
        );
        if (cancelled) return;
        if (status.status === 'PENDING') return;
        if (status.status === 'EXPIRED') {
          window.clearInterval(timer);
          notice.warning('二维码已过期，请重新识别账户码');
          setPendingQrLogin(null);
          return;
        }
        if (status.status === 'SUCCESS' && status.accessToken && status.admin) {
          finishLogin(status.accessToken, status.admin);
        }
      } catch (error) {
        if (cancelled) return;
        if (error instanceof ApiError && error.status >= 400 && error.status < 500 && error.status !== 429) {
          window.clearInterval(timer);
          setPendingQrLogin(null);
          notice.error(error, '登录状态查询失败，请重新识别账户码');
        }
        // 网络暂时失败或限流时沿用轮询；参数及鉴权拒绝不能无限重试。 / When the network temporarily fails or the flow is limited, the polling will be followed; parameters and authentication rejections cannot be retried indefinitely.
      } finally {
        polling = false;
      }
    }, 1200);
    return () => {
      cancelled = true;
      window.clearInterval(timer);
    };
  }, [auth, finishLogin, pendingQrLogin]);

  return (
    <div
      style={{
        width: 780,
        maxWidth: '95vw',
        background: 'rgba(255,255,255,0.92)',
        backdropFilter: 'blur(20px)',
        borderRadius: 20,
        boxShadow: '0 8px 40px rgba(0,0,0,0.12), 0 1px 3px rgba(0,0,0,0.06)',
        border: '1px solid rgba(255,255,255,0.6)',
        overflow: 'hidden',
      }}
    >
      {/* 登录卡片顶部 / Login to the top of the card */}
      <div
        style={{
          background: 'linear-gradient(135deg, #0d9488 0%, #0f766e 50%, #115e59 100%)',
          padding: '28px 32px',
          textAlign: 'center',
        }}
      >
        <div
          style={{
            display: 'inline-flex',
            alignItems: 'center',
            justifyContent: 'center',
            width: 52,
            height: 52,
            borderRadius: 14,
            background: 'rgba(255,255,255,0.18)',
            marginBottom: 12,
            border: '1px solid rgba(255,255,255,0.25)',
          }}
        >
          <QrcodeOutlined style={{ fontSize: 26, color: '#fff' }} />
        </div>
        <Typography.Title
          level={4}
          style={{ color: '#fff', margin: 0, fontWeight: 600, letterSpacing: 1 }}
        >
          统一扫码登录
        </Typography.Title>
        <Typography.Text style={{ color: 'rgba(255,255,255,0.7)', fontSize: 13 }}>
          请使用「公民钱包」中的账户码生成挑战码，再由同一钱包签名登录。
        </Typography.Text>
      </div>

      {/* 登录内容区域 / Log in to the content area */}
      <div style={{ padding: '32px 36px 36px' }}>
        <CitizenSignaturePanel
          qrTitle={pendingQrLogin ? '定向登录二维码' : '登录请求'}
          qrValue={pendingQrLogin?.loginQrPayload}
          qrHint={
            pendingQrLogin
              ? `${remainingSeconds}秒`
              : '生成的登录挑战码，仅该钱包账户可以签名。'
          }
          scannerTitle={pendingQrLogin ? '签名响应' : '登录用户'}
          scannerHint={
            pendingQrLogin
              ? '扫描公民钱包生成的签名响应二维码'
              : '扫描登录用户身份CID号绑定的钱包账户码，核对用户的链上身份和有效任职后生成登录挑战码。'
          }
          primaryActionText={pendingQrLogin ? '重新扫描账户码' : undefined}
          primaryActionLoading={challengeLoading}
          onPrimaryAction={resetIdentityScan}
          scannerButtonText={pendingQrLogin ? '扫描签名响应' : '识别账户码'}
          scannerRequiresQr={pendingQrLogin !== null}
          scannerDisabled={challengeLoading || scanSubmitting || (pendingQrLogin !== null && remainingSeconds === 0)}
          scannerLoading={challengeLoading || scanSubmitting}
          onDetected={pendingQrLogin ? onCompleteSignedLogin : onScanIdentity}
          onScannerError={(msg) => notice.error(msg)}
        />
        <Modal
          title="选择本次机构和岗位"
          open={!!pendingBinding}
          onCancel={() => !bindingSubmitting && setPendingBinding(null)}
          footer={[
            <Button key="cancel" disabled={bindingSubmitting} onClick={() => setPendingBinding(null)}>
              取消
            </Button>,
            <Button
              key="confirm"
              type="primary"
              loading={bindingSubmitting}
              disabled={!selectedCandidateId}
              onClick={onConfirmBinding}
            >
              确认选择
            </Button>,
          ]}
        >
          <Radio.Group
            value={selectedCandidateId}
            onChange={(event) => setSelectedCandidateId(event.target.value)}
            style={{ width: '100%' }}
          >
            <Space direction="vertical" style={{ width: '100%' }}>
              {pendingBinding?.candidates.map((candidate) => {
                const title = candidate.cidShortName || candidate.cidFullName || candidate.institutionCode;
                const scope = [candidate.scopeProvinceName, candidate.scopeCityName, candidate.scopeTownName]
                  .filter(Boolean)
                  .join(' / ');
                return (
                  <Radio key={candidate.candidateId} value={candidate.candidateId}>
                    <div>
                      <Typography.Text strong>{title} · {candidate.roleName}</Typography.Text>
                      <br />
                      <Typography.Text type="secondary">
                        {candidate.institutionCode}
                        {candidate.institutionCidNumber ? <> · <IdentityCidText value={candidate.institutionCidNumber} /></> : ''}
                        {scope ? ` · ${scope}` : ''}
                      </Typography.Text>
                    </div>
                  </Radio>
                );
              })}
            </Space>
          </Radio.Group>
        </Modal>
      </div>
    </div>
  );
}
