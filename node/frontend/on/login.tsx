// 所有模块使用相同的扫码登录界面和 HTTP 流程。
import { useCallback, useEffect, useMemo, useRef, useState, type ReactNode } from 'react';
import { Button, Modal, Radio, Space, Typography, message } from 'antd';
import { QrcodeOutlined } from '@ant-design/icons';
import { CitizenSignaturePanel, parseSignedLoginPayload } from './qr';
import { parseQrEnvelope } from '../client/qr';
import { OperationModal } from './controls';

type Request = <T>(path: string, init?: RequestInit) => Promise<T>;
type Binding = { bindingChallengeId: string; candidateId: string };

export type HistoricalBallotInput = { institutionCid: string; proposalId: string; role: string; approve?: boolean };

type LoginProps<Admin, Personal> = {
  request?: Request;
  onAdminLogin?: (auth: Admin & {accessToken: string}) => void;
  onPersonalLogin?: (auth: Personal & {accessToken: string}) => void;
  onMerchantLogin?: (path: string) => void;
  confirmBinding?: (binding: Binding) => Promise<{accessToken: string; admin: Admin}>;
  requestedModule?: string | null;
  historicalBallot?: HistoricalBallotInput;
  preferredInstitutionCid?: string;
  requiredInstitutionCid?: string;
  renderCandidateCid?: (cid: string) => ReactNode;
  report?: {error: (error: unknown, fallback?: string) => unknown; warning: (text: string) => unknown};
};

type Candidate = {cid: string; kind: 'personal' | 'institution'; name?: string | null};
type Challenge = {
  candidates: Candidate[];
  challengeId: string;
  loginQrPayload: string;
  sessionId: string;
  expiresAt: number;
};
type StartResult = Challenge | { candidates: Candidate[] };
type IdentityScan = { historicalBallot?: HistoricalBallotInput; module?: string; identityQr: string; origin: string; sessionId: string };
type Choice = { candidates: Candidate[]; scan: IdentityScan };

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

export function loginApi<Admin = never, Personal = never>(request: Request = requestLogin) {
  const post = <T,>(path: string, input: object) => request<T>(path, {
    method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify(input),
  });
  return {
    start: (input: IdentityScan & { candidateCid?: string }) =>
      post<StartResult>('/api/node/auth/qr/sign-request', input),
    complete: (input: {module?: string; challengeId: string; sessionId: string; candidateCid: string; accountId: string;
      signature: string; response?: string}) => post<LoginResult<Admin, Personal>>('/api/node/auth/qr/complete', input),
    result: (challengeId: string, sessionId: string, candidateCid?: string) => {
      const query = new URLSearchParams({ challengeId, sessionId });
      if (candidateCid) query.set("candidateCid", candidateCid);
      return request<LoginResult<Admin, Personal>>(`/api/node/auth/qr/result?${query}`, { method: 'GET' });
    },
  };
}

function createSessionId(): string {
  if (typeof crypto !== 'undefined' && typeof crypto.randomUUID === 'function') {
    return crypto.randomUUID();
  }
  return `sid-${Date.now()}-${Math.random().toString(16).slice(2)}`;
}

export function LoginPage({ title, brand, actions, children }: {
  title?: string; brand?: ReactNode; actions?: ReactNode; children: ReactNode;
}) {
  return <section className="citizen-login-page">
    <style>{`
      body:has(.citizen-login-page) { margin: 0; }
      .citizen-login-page {
        background: linear-gradient(145deg, #0f172a, #134e4a 42%, #0f766e);
        background-attachment: fixed;
        font-family: system-ui, sans-serif;
      }
      .citizen-login-header {
        box-sizing: border-box; height: 72px; padding-inline: clamp(12px, 4vw, 32px);
        display: flex; align-items: center; justify-content: space-between; gap: 12px;
        color: white; background: rgba(13,148,136,0.7);
      }
      .citizen-login-header:has([data-platform-brand]) { min-height: 72px; height: auto; padding-block: 6px; }
      .citizen-login-header h1 { margin: 0; font-size: clamp(18px, 3vw, 24px); }
      .citizen-login-header nav { display: flex; flex-wrap: wrap; justify-content: end; gap: 8px 16px; }
      .citizen-login-header a { color: white; }
      .citizen-login-header a[href="/register"], .citizen-login-register {
        color: inherit; font: inherit; text-decoration: none;
      }
      .citizen-login-register { padding: 0; border: 0; background: none; cursor: pointer; }
      .citizen-login-stage {
        box-sizing: border-box; min-height: calc(100svh - 72px);
        display: grid; place-items: center; padding: 16px;
      }
      @media (max-width: 740px) {
        .citizen-login-stage {
          --signature-column-basis: 100%; --signature-column-min-width: 0;
          --signature-divider-display: none; --signature-panel-gap: 20px;
          --signature-frame-min-height: min(320px, 72vw);
        }
      }
    `}</style>
    {(brand || title) && <header className="citizen-login-header">
      {brand ?? <h1>{title}</h1>}
      {actions && <nav>{actions}</nav>}
    </header>}
    <div className="citizen-login-stage">{children}</div>
  </section>;
}

export function LoginView<Admin = never, Personal = never>({
  request = requestLogin, onAdminLogin, onPersonalLogin, onMerchantLogin, confirmBinding,
  preferredInstitutionCid, requiredInstitutionCid, requestedModule, historicalBallot, renderCandidateCid, report,
}: LoginProps<Admin, Personal>) {
  const merchant = !!onMerchantLogin;
  const notice = report ?? defaultNotice;
  const api = useMemo(() => loginApi<Admin, Personal>(request), [request]);
  const [pendingChoice, setPendingChoice] = useState<Choice | null>(null);
  const [pendingQrLogin, setPendingQrLogin] = useState<Challenge | null>(null);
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
    if (creating.current) return;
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
      const scan = { identityQr: raw, origin, sessionId, ...(requestedModule ? {module: requestedModule} : {}), ...(historicalBallot ? {historicalBallot} : {}) };
      const result = await api.start(requiredInstitutionCid ? { ...scan, candidateCid: requiredInstitutionCid } : scan);
      const first = result.candidates[0];
      if (!first) throw new Error('当前账户没有可登录的身份');
      if (requiredInstitutionCid && (first.cid !== requiredInstitutionCid || !('challengeId' in result))) {
        throw new Error('当前账户没有该机构的操作身份');
      }
      if (!('challengeId' in result)) {
        if (result.candidates.length < 2) throw new Error('未取得有效登录挑战');
        const preferred = result.candidates.find(candidate => candidate.cid === preferredInstitutionCid);
        setSelectedCandidateId(preferred?.cid ?? '');
        setPendingChoice({ candidates: result.candidates, scan });
        return;
      }
      const timestamp = Math.floor(Date.now() / 1000);
      if (result.candidates.length !== 1) throw new Error('登录挑战必须对应唯一身份');
      if (result.expiresAt <= timestamp) throw new Error('二维码已过期，请重新识别账户码');
      setSelectedCandidateId(first.cid);
      setNow(timestamp);
      setPendingQrLogin(result);
    } catch (err) {
      notice.error(err, '账户码读取失败');
      // 识别失败立即清理上一个账户的候选和挑战，不能继续签名。
      setPendingQrLogin(null);
      setPendingChoice(null);
      setSelectedCandidateId('');
    } finally {
      creating.current = false;
      setChallengeLoading(false);
    }
  }, [api, notice, preferredInstitutionCid, requiredInstitutionCid, requestedModule, historicalBallot]);

  const resetIdentityScan = () => {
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
      let completion = await api.complete({
        ...(requestedModule ? {module: requestedModule} : {}),
        challengeId: payload.challengeId,
        sessionId: pendingQrLogin.sessionId,
        candidateCid: selectedCandidateId,
        accountId: payload.accountId,
        signature: payload.signature,
        ...(merchant ? { response: raw.trim() } : {}),
      });
      if (merchant && onMerchantLogin && completion.status === 'PENDING') {
        const deadline = Date.now() + 540_000;
        while (completion.status === 'PENDING' && Date.now() < deadline) {
          await new Promise<void>(resolve => window.setTimeout(resolve, 1000));
          completion = await api.result(payload.challengeId, pendingQrLogin.sessionId, selectedCandidateId);
        }
        if (completion.status !== 'SUCCESS' || !completion.path) {
          throw new Error('登录准备已超时，请重新扫码');
        }
      }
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
        selectedCandidateId,
      );
      if (status.status === 'SUCCESS' && status.accessToken && status.personal) {
        finishPersonalLogin(status.accessToken, status.personal);
      } else if (status.status === 'SUCCESS' && status.accessToken && status.admin) {
        finishLogin(status.accessToken, status.admin);
      }
    } catch (err) {
      const msg = err instanceof Error ? err.message : '';
      if (msg.toLowerCase().includes('admin not found')) {
        notice.error('该用户没有任职，请更换用户登录');
      } else {
        notice.error(err, '登录签名响应处理失败');
      }
    } finally {
      submitting.current = false;
      setScanSubmitting(false);
    }
  }, [api, confirmBinding, finishLogin, finishPersonalLogin, merchant, notice, onMerchantLogin, pendingQrLogin, selectedCandidateId, requestedModule]);

  const cancelChoice = () => {
    if (creating.current) return;
    setPendingChoice(null);
    setSelectedCandidateId('');
  };
  const confirmChoice = async () => {
    if (!pendingChoice || !selectedCandidateId || creating.current) return;
    creating.current = true;
    setChallengeLoading(true);
    try {
      const result = await api.start({ ...pendingChoice.scan, candidateCid: selectedCandidateId });
      const timestamp = Math.floor(Date.now() / 1000);
      if (!('challengeId' in result) || result.expiresAt <= timestamp) {
        throw new Error('二维码已过期，请重新识别账户码');
      }
      if (result.candidates.length !== 1 || result.candidates[0].cid !== selectedCandidateId) {
        throw new Error('登录身份已变化，请重新识别账户码');
      }
      setNow(timestamp);
      setPendingQrLogin(result);
    } catch (error) {
      notice.error(error, '登录挑战生成失败');
      setSelectedCandidateId('');
    } finally {
      setPendingChoice(null);
      creating.current = false;
      setChallengeLoading(false);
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
  }, [notice, pendingQrLogin, remainingSeconds]);

  const useOperationDialog = !!requestedModule && ['nrc', 'prc', 'prb', 'registry', 'judicial'].includes(requestedModule);
  const choices = (
    <Radio.Group
      disabled={challengeLoading}
      value={selectedCandidateId}
      onChange={(event) => setSelectedCandidateId(event.target.value)}
      style={{ width: '100%' }}
    >
      <Space direction="vertical" style={{ width: '100%' }}>
        {pendingChoice?.candidates.map((candidate) => (
            <Radio key={candidate.cid} value={candidate.cid}>
              <div>
                <Typography.Text strong>{candidate.kind === 'personal' ? '个人' : candidate.name?.trim() || '机构简称缺失'}</Typography.Text>
                <br />
                <Typography.Text type="secondary">
                  {renderCandidateCid ? renderCandidateCid(candidate.cid) : candidate.cid}
                </Typography.Text>
              </div>
            </Radio>
        ))}
      </Space>
    </Radio.Group>
  );

  return (
    <div data-citizen-login-card
      style={{
        boxSizing: 'border-box',
        width: 'min(100%, 780px)',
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
          padding: '28px clamp(12px, 4vw, 32px)',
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
      <div style={{ padding: '32px clamp(12px, 4vw, 36px) 36px' }}>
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
              ? '先用公民钱包扫描页面上的定向登录二维码并签名，再扫回钱包生成的签名响应'
              : '扫描身份CID号绑定的钱包账户码'
          }
          primaryActionText={pendingQrLogin ? '重新扫描账户码' : undefined}
          primaryActionLoading={challengeLoading}
          onPrimaryAction={resetIdentityScan}
          scannerButtonText={pendingQrLogin ? '扫描签名响应' : '识别账户码'}
          scannerRequiresQr={pendingQrLogin !== null}
          scannerDisabled={challengeLoading || scanSubmitting || !!pendingChoice || (pendingQrLogin !== null && remainingSeconds === 0)}
          scannerLoading={challengeLoading || scanSubmitting}
          onDetected={pendingQrLogin ? onCompleteSignedLogin : onScanIdentity}
          onScannerError={(msg) => notice.error(msg)}
        />
        {useOperationDialog
          ? <OperationModal directCancel dismissible title="选择登录身份" open={!!pendingChoice}
              onCancel={cancelChoice} onOk={() => void confirmChoice()} okText="确认选择"
              confirmLoading={challengeLoading} okButtonProps={{ disabled: !selectedCandidateId }}>
              {choices}
            </OperationModal>
          : <Modal
            title="选择登录身份"
            open={!!pendingChoice}
            onCancel={cancelChoice}
            footer={[
              <Button key="cancel" disabled={challengeLoading} onClick={cancelChoice}>
                取消
              </Button>,
              <Button
                key="confirm"
                type="primary"
                disabled={!selectedCandidateId}
                loading={challengeLoading}
                onClick={() => void confirmChoice()}
              >
                确认选择
              </Button>,
            ]}
          >
              {choices}
          </Modal>}
      </div>
    </div>
  );
}
