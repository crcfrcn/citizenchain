// 所有模块使用相同的扫码登录界面和 HTTP 流程。
import { useCallback, useEffect, useMemo, useRef, useState, type ReactNode } from 'react';
import { Button, Input, Modal, Radio, Space, Typography, message } from 'antd';
import { QrcodeOutlined } from '@ant-design/icons';
import { CitizenSignaturePanel, parseSignedLoginPayload } from './qr';
import { parseQrEnvelope } from '../client/citizenQr';

type Request = <T>(path: string, init?: RequestInit) => Promise<T>;
type Binding = { bindingChallengeId: string; candidateId: string };

type LoginProps<Admin, Personal> = {
  request?: Request;
  onAdminLogin?: (auth: Admin & {accessToken: string}) => void;
  onPersonalLogin?: (auth: Personal & {accessToken: string}) => void;
  onMerchantLogin?: (path: string) => void;
  confirmBinding?: (binding: Binding) => Promise<{accessToken: string; admin: Admin}>;
  preferredInstitutionCid?: string;
  merchant?: boolean;
  renderCandidateCid?: (cid: string) => ReactNode;
  report?: {error: (error: unknown, fallback?: string) => unknown; warning: (text: string) => unknown};
};

type AdminQrSignRequestResult = {
  candidates: {cid: string; kind: 'personal' | 'institution'; name?: string | null}[];
  challengeId: string;
  loginQrPayload: string;
  sessionId: string;
  expiresAt: number;
};

type LoginResult<Admin, Personal> = {
  status: 'SUCCESS' | 'PENDING' | 'EXPIRED' | 'BINDING_REQUIRED';
  accessToken?: string;
  personal?: Personal;
  admin?: Admin;
  binding?: {bindingChallengeId: string};
  path?: string;
};

const defaultNotice = {
  warning: (text: string) => message.warning(text),
  error: (error: unknown, fallback = '登录失败') =>
    message.error(error instanceof Error ? error.message : typeof error === 'string' ? error : fallback),
};

async function requestLogin<T>(path: string, init?: RequestInit): Promise<T> {
  const response = await fetch(path, { ...init, cache: 'no-store' });
  const body = await response.json().catch(() => null);
  if (!response.ok || body?.code !== 0) {
    throw Object.assign(new Error(body?.message ?? '登录请求失败'), { status: response.status });
  }
  return body.data as T;
}

function hasFinalStatus(error: unknown) {
  if (!error || typeof error !== 'object' || !('status' in error)) return false;
  const { status } = error;
  return typeof status === 'number' && status >= 400 && status < 500 && status !== 429;
}

export function loginApi<Admin = never, Personal = never>(request: Request = requestLogin) {
  const post = <T,>(path: string, input: object) => request<T>(path, {
    method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify(input),
  });
  return {
    start: (input: {identityQr: string; origin: string; sessionId: string; institutionCid?: string}) =>
      post<AdminQrSignRequestResult>('/api/admin/auth/qr/sign-request', input),
    complete: (input: {challengeId: string; sessionId: string; candidateCid: string; accountId: string;
      signature: string; response?: string}) => post<LoginResult<Admin, Personal>>('/api/admin/auth/qr/complete', input),
    result: (challengeId: string, sessionId: string) => {
      const query = new URLSearchParams({ challengeId, sessionId });
      return request<LoginResult<Admin, Personal>>(`/api/admin/auth/qr/result?${query}`, { method: 'GET' });
    },
  };
}

function createSessionId(): string {
  if (typeof crypto !== 'undefined' && typeof crypto.randomUUID === 'function') {
    return crypto.randomUUID();
  }
  return `sid-${Date.now()}-${Math.random().toString(16).slice(2)}`;
}

export function LoginView<Admin = never, Personal = never>({
  request = requestLogin, onAdminLogin, onPersonalLogin, onMerchantLogin, confirmBinding,
  preferredInstitutionCid, merchant = false, renderCandidateCid, report,
}: LoginProps<Admin, Personal>) {
  const [institutionCid, setInstitutionCid] = useState(preferredInstitutionCid ?? '');
  const [walletCode, setWalletCode] = useState('');
  const [manualResponse, setManualResponse] = useState('');
  const notice = report ?? defaultNotice;
  const api = useMemo(() => loginApi<Admin, Personal>(request), [request]);
  const [pendingChoice, setPendingChoice] = useState<AdminQrSignRequestResult | null>(null);
  const [pendingQrLogin, setPendingQrLogin] = useState<AdminQrSignRequestResult | null>(null);
  const [now, setNow] = useState(() => Math.floor(Date.now() / 1000));
  const remainingSeconds = pendingQrLogin ? Math.max(0, pendingQrLogin.expiresAt - now) : 0;
  const [selectedCandidateId, setSelectedCandidateId] = useState('');
  const [challengeLoading, setChallengeLoading] = useState(false);
  const [scanSubmitting, setScanSubmitting] = useState(false);
  const creating = useRef(false);
  const submitting = useRef(false);

  const finishLogin = useCallback((accessToken: string, admin: Admin) => {
    onAdminLogin?.({ ...admin, accessToken });
    setPendingQrLogin(null);
    setPendingChoice(null);
    setSelectedCandidateId('');
  }, [onAdminLogin]);

  const finishPersonalLogin = useCallback((accessToken: string, personal: Personal) => {
    if (!onPersonalLogin) return;
    onPersonalLogin({ ...personal, accessToken });
    setPendingQrLogin(null);
    setSelectedCandidateId('');
  }, [onPersonalLogin]);

  // 登录第 1 步只收账户码：管理员私钥保管在离线的 CitizenWallet，账户码由它自己就能 / Log in step 1 Only receive the account code: the administrator's private key is kept in the offline CitizenWallet, and the account code can be done by itself.
  // 出示，不需要联网热钱包参与。CID 与管理员姓名一律由链上反查，不信二维码自述。 / Show it, you don't need to participate in the online hot wallet. CID and the administrator's name are all checked on the chain. If you don't believe the QR code, it will be self-reported.
  const onScanIdentity = useCallback(async (raw: string) => {
    if (creating.current || (merchant && !institutionCid.trim())) return;
    creating.current = true;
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
      const challenge = await api.start({
        identityQr: raw,
        origin,
        sessionId,
        ...(merchant ? { institutionCid: institutionCid.trim() } : {}),
      });
      const first = challenge.candidates[0];
      const timestamp = Math.floor(Date.now() / 1000);
      if (challenge.expiresAt <= timestamp) throw new Error('二维码已过期，请重新识别账户码');
      const preferred = challenge.candidates.find(candidate => candidate.cid === preferredInstitutionCid);
      setSelectedCandidateId(preferred?.cid ?? first?.cid ?? '');
      if (challenge.candidates.length === 1 && (merchant || first?.kind === 'personal')) {
        setNow(timestamp);
        setPendingQrLogin(challenge);
      } else {
        setPendingChoice(challenge);
      }
    } catch (err) {
      notice.error(err, '账户码读取失败');
      setPendingQrLogin(null);
    } finally {
      creating.current = false;
      setChallengeLoading(false);
    }
  }, [api, institutionCid, merchant, notice, preferredInstitutionCid]);

  const resetIdentityScan = () => {
    setManualResponse('');
    setPendingQrLogin(null);
    setSelectedCandidateId('');
  };

  const onCompleteSignedLogin = useCallback(async (raw: string) => {
    if (!pendingQrLogin || !selectedCandidateId) {
      notice.error('请先重新识别账户码');
      return;
    }
    if (submitting.current) return;
    submitting.current = true;
    setScanSubmitting(true);
    try {
      const payload = parseSignedLoginPayload(raw, pendingQrLogin.challengeId);
      const completion = await api.complete({
        challengeId: payload.challengeId,
        sessionId: pendingQrLogin.sessionId,
        candidateCid: selectedCandidateId,
        accountId: payload.accountId,
        signature: payload.signature,
        ...(merchant ? { response: raw.trim() } : {}),
      });
      if (completion.status === 'SUCCESS' && completion.path && onMerchantLogin) {
        setPendingQrLogin(null);
        onMerchantLogin(completion.path);
        return;
      }
      if (completion.status === 'BINDING_REQUIRED' && completion.binding && confirmBinding) {
        const result = await confirmBinding({
          bindingChallengeId: completion.binding.bindingChallengeId,
          candidateId: selectedCandidateId,
        });
        finishLogin(result.accessToken, result.admin);
        return;
      }
      if (completion.status === 'SUCCESS' && completion.accessToken && completion.personal) {
        finishPersonalLogin(completion.accessToken, completion.personal);
        return;
      }
      if (completion.status === 'SUCCESS' && completion.accessToken && completion.admin) {
        finishLogin(completion.accessToken, completion.admin);
        return;
      }
      const status = await api.result(
        pendingQrLogin.challengeId,
        pendingQrLogin.sessionId,
      );
      if (status.status === 'SUCCESS' && status.accessToken && status.personal) {
        finishPersonalLogin(status.accessToken, status.personal);
      } else if (status.status === 'SUCCESS' && status.accessToken && status.admin) {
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
      submitting.current = false;
      setScanSubmitting(false);
    }
  }, [api, confirmBinding, finishLogin, finishPersonalLogin, merchant, notice, onMerchantLogin, pendingQrLogin, selectedCandidateId]);

  const cancelChoice = () => {
    setPendingChoice(null);
    setSelectedCandidateId('');
  };
  const confirmChoice = () => {
    if (!pendingChoice || !selectedCandidateId) return;
    const timestamp = Math.floor(Date.now() / 1000);
    if (pendingChoice.expiresAt <= timestamp) {
      cancelChoice();
      return;
    }
    setNow(timestamp);
    setPendingQrLogin(pendingChoice);
    setPendingChoice(null);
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
  }, [notice, pendingQrLogin, remainingSeconds]);

  // QR 后台轮询 effect / QR background polling effect
  useEffect(() => {
    if (!pendingQrLogin || scanSubmitting || merchant) return;
    let cancelled = false;
    let polling = false;
    const timer = window.setInterval(async () => {
      if (cancelled || polling) return;
      polling = true;
      try {
        const status = await api.result(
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
        if (status.status === 'SUCCESS' && status.accessToken && status.personal) {
          finishPersonalLogin(status.accessToken, status.personal);
        } else if (status.status === 'SUCCESS' && status.accessToken && status.admin) {
          finishLogin(status.accessToken, status.admin);
        }
      } catch (error) {
        if (cancelled) return;
        if (hasFinalStatus(error)) {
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
  }, [api, finishLogin, finishPersonalLogin, merchant, notice, pendingQrLogin, scanSubmitting]);

  return (
    <div
      style={{
        width: 'var(--login-card-width, 780px)',
        maxWidth: 'var(--login-card-max-width, 95vw)',
        background: 'var(--login-card-background, rgba(255,255,255,0.92))',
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
          background: 'var(--login-card-header-background, linear-gradient(135deg, #0d9488 0%, #0f766e 50%, #115e59 100%))',
          padding: 'var(--login-card-header-padding, 28px 32px)',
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
      <div style={{ padding: 'var(--login-card-body-padding, 32px 36px 36px)' }}>
        {merchant && !pendingQrLogin && <Space direction="vertical" style={{ width: '100%', marginBottom: 16 }}>
          <label>机构 CID<Input value={institutionCid} onChange={event => setInstitutionCid(event.currentTarget.value)} /></label>
          <label>钱包码<Input.TextArea value={walletCode} onChange={event => setWalletCode(event.currentTarget.value)} /></label>
          <Button type="primary" loading={challengeLoading} disabled={!institutionCid.trim() || !walletCode.trim()}
            onClick={() => void onScanIdentity(walletCode.trim())}>生成登录挑战码</Button>
        </Space>}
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
              : '扫描身份CID号绑定的钱包账户码'
          }
          primaryActionText={pendingQrLogin ? '重新扫描账户码' : undefined}
          primaryActionLoading={challengeLoading}
          onPrimaryAction={resetIdentityScan}
          scannerButtonText={pendingQrLogin ? '扫描签名响应' : '识别账户码'}
          scannerRequiresQr={pendingQrLogin !== null}
          scannerDisabled={(merchant && !institutionCid.trim()) || challengeLoading || scanSubmitting || !!pendingChoice || (pendingQrLogin !== null && remainingSeconds === 0)}
          scannerLoading={challengeLoading || scanSubmitting}
          onDetected={pendingQrLogin ? onCompleteSignedLogin : onScanIdentity}
          onScannerError={(msg) => notice.error(msg)}
        />
        {merchant && pendingQrLogin && <label>签名回执
          <Input.Search enterButton="提交签名" value={manualResponse} loading={scanSubmitting}
            onChange={event => setManualResponse(event.currentTarget.value)}
            onSearch={value => { if (value.trim()) void onCompleteSignedLogin(value.trim()); }} />
        </label>}
        <Modal
          title="选择登录身份"
          open={!!pendingChoice}
          onCancel={cancelChoice}
          footer={[
            <Button key="cancel" onClick={cancelChoice}>
              取消
            </Button>,
            <Button
              key="confirm"
              type="primary"
              disabled={!selectedCandidateId}
              onClick={confirmChoice}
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
              {pendingChoice?.candidates.map((candidate) => (
                  <Radio key={candidate.cid} value={candidate.cid}>
                    <div>
                      <Typography.Text strong>{candidate.kind === 'personal' ? '个人' : candidate.name || candidate.cid}</Typography.Text>
                      <br />
                      <Typography.Text type="secondary">
                        {renderCandidateCid ? renderCandidateCid(candidate.cid) : candidate.cid}
                      </Typography.Text>
                    </div>
                  </Radio>
              ))}
            </Space>
          </Radio.Group>
        </Modal>
      </div>
    </div>
  );
}
