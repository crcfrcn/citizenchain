import { useState, useEffect, useRef, useCallback } from 'react';
import type { ReactNode } from 'react';
import { ScannerView, createQrAssembler } from '@citizenchain/protocol';
export { SigningQr } from '@citizenchain/protocol';
import { Button, ConfigProvider, Input, Space, Typography } from 'antd';
import { ScanOutlined, SearchOutlined } from '@ant-design/icons';
import { encodeCc58 } from './codes';
import { CID_MODAL_Z_INDEX, cidTheme, notice, OperationModal } from './controls';
import type { AdminAuth, PrepareAdminActionOutput } from './auth';
import { adminHeaders, request } from './http';
import {
  CitizenSignaturePanel, type CitizenSignaturePanelProps, parseSignedReceiptPayload,
} from './qr';
import { parseQrEnvelope, QrParseError, type AccountIdCodeBody } from '../client/qr';

// 业务 SDK 沿用节点的二维码协议和签名回执解析。
export {
  QR_V1, QR_KIND_CODE, FIXED_KINDS, QrParseError, isFixedKind, parseQrEnvelope,
  serializeQrEnvelope, buildSignatureMessage,
  type QrKind, type QrEnvelope, type AccountIdCodeBody, type SignResponseBody,
} from '../client/qr';
export { parseSignedReceiptPayload, type SignedReceiptPayload } from './qr';

export interface CitizenSignatureModalProps extends CitizenSignaturePanelProps {
  open: boolean;
  title: string;
  onCancel: () => void;
  zIndex?: number;
}

export function CitizenSignatureModal({
  open,
  title,
  onCancel,
  zIndex = CID_MODAL_Z_INDEX.securitySignature,
  ...panelProps
}: CitizenSignatureModalProps) {
  return <SigningDialog open={open} title={title} onCancel={onCancel} zIndex={zIndex}>
    <CitizenSignaturePanel {...panelProps} />
  </SigningDialog>;
}

export function SigningDialog({ open, title, onCancel, zIndex = CID_MODAL_Z_INDEX.securitySignature, children }: {
  open: boolean; title: string; onCancel(): void; zIndex?: number; children: ReactNode;
}) {
  return <OperationModal title={title} open={open} onCancel={onCancel} destroyOnHidden
    guardDraft={false} width={760} zIndex={zIndex}>{children}</OperationModal>;
}

export function RegistrationSignerFields({ role, titleId, actions, wallet, cid, name }: {
  role: string; titleId?: string; actions: ReactNode; wallet: ReactNode; cid: ReactNode; name: ReactNode;
}) {
  return <>
    <header style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', gap: 8, marginBottom: 4 }}>
      <div role="heading" aria-level={titleId ? 2 : 3} id={titleId} style={{ fontWeight: 600 }}>{role}</div>
      <Space wrap style={{ justifyContent: 'flex-end' }}>{actions}</Space>
    </header>
    <div data-registration-fields style={{ display: 'flex', flexWrap: 'wrap', alignItems: 'end', gap: '8px 16px' }}>
      <div style={{ flex: '1 1 44.444%', flexBasis: 'calc((100% - 32px) * 4 / 9)', minWidth: 'min(100%, 200px)' }}>{wallet}</div>
      <div style={{ flex: '0 1 calc((100% - 32px) / 3)', minWidth: 'min(100%, 152px)' }}>{cid}</div>
      <div style={{ flex: '0 1 calc((100% - 32px) * 2 / 9)', flexBasis: 'round(down, calc((100% - 32px) * 2 / 9), 1px)', minWidth: 'min(100%, 96px)' }}>{name}</div>
    </div>
  </>;
}

export function RegistrationSignButton({ disabled, onClick }: { disabled: boolean; onClick(): void }) {
  return <ConfigProvider theme={cidTheme}>
    <Button type="link" htmlType="button" disabled={disabled} onClick={onClick}
      style={{ height: 22, padding: 0, color: disabled ? undefined : cidTheme.token?.colorPrimary }}>扫码签名</Button>
  </ConfigProvider>;
}

export function SearchSuffix({ label, loading, onSearch }: { label: string; loading?: boolean; onSearch: () => void }) {
  return <span style={{ position: 'relative', display: 'block', width: 28, height: 0 }}>
    <Button type="text" size="small" htmlType="button" aria-label={label} title={label}
      icon={<SearchOutlined />} loading={loading} onClick={onSearch}
      style={{ position: 'absolute', insetInlineStart: 0, top: -16, width: 28, height: 32, padding: 0 }} />
  </span>;
}

// 扫描固定账户码并向业务表单交付规范账户标识。 / Scan the fixed account code and deliver the standardized account identification to the business form.


export function registrationNamePrefix(mode: string, province = '', city = '') {
  const short = (name: string) => name.replace(/(?:特别行政区|自治区|自治州|自治县|自治旗|地区|省|市|盟|区|县|旗)$/u, '');
  return mode === 'none' ? '' : mode === 'province' ? short(province) : mode === 'city' ? short(city) : short(province) + short(city);
}

export function claimRegistrationSeat(
  seats: Map<string, { role: string; cid: string }>,
  seat: string,
  role: string,
  cid: string | undefined,
) {
  if (!cid) {
    seats.delete(seat);
    return true;
  }
  if ([...seats].some(([id, person]) => id !== seat && person.role === role && person.cid === cid)) return false;
  seats.set(seat, { role, cid });
  return true;
}

export function WalletAddressInput({ label, value, disabled, onChange, onScan, name, required, placeholder }: {
  label: string;
  value: string;
  disabled?: boolean;
  onChange(value: string): void;
  onScan?(value: string): void;
  name?: string; required?: boolean; placeholder?: string;
}) {
  const [open, setOpen] = useState(false);
  return <>
    <ConfigProvider theme={cidTheme}><Space.Compact block>
      <Input aria-label={label} value={value} name={name} required={required} placeholder={placeholder} disabled={disabled} onChange={event => onChange(event.target.value)} />
      <Button icon={<ScanOutlined />} aria-label="扫描账户码" title="扫描账户码" disabled={disabled} onClick={() => setOpen(true)} />
    </Space.Compact></ConfigProvider>
    {open && <ScanAccountModal open={open} onClose={() => setOpen(false)} onResolved={accountId => {
      setOpen(false);
      (onScan ?? onChange)(encodeCc58(accountId));
    }} />}
  </>;
}

export function ScanAccountModal(props: {
  open: boolean;
  onClose: () => void;
  onResolved: (accountId: string) => void;
  manual?: { label: string; placeholder?: string; onResolved: (value: string) => void };
}) {
  const [error, setError] = useState<string | null>(null);
  const [manualValue, setManualValue] = useState('');
  const resolved = useRef(false);
  const [scanAttempt, setScanAttempt] = useState(0);
  const [progress,setProgress]=useState(0);
  const assembler=useRef<ReturnType<typeof createQrAssembler>|null>(null);
  useEffect(()=>{
    setProgress(0);
    const current=assembler.current ??= createQrAssembler(setProgress);
    return()=>{current.close();if(assembler.current===current)assembler.current=null;};
  },[props.open,scanAttempt]);


  useEffect(() => {
    resolved.current = false;
    if (!props.open) {
      setError(null);
      setManualValue('');
    }
  }, [props.open]);

  const acceptManual = () => {
    const value = manualValue.trim();
    if (!props.manual || !value || resolved.current) return;
    resolved.current = true;
    props.manual.onResolved(value);
  };

  const handleRawValue = async (raw: string):Promise<void|false> => {
    try {
      const complete=await (assembler.current ??= createQrAssembler(setProgress))(raw);
      if(complete===null)return false;
      const env = parseQrEnvelope(complete);
      if (env.kind !== 'account_id_code') {
        setError('请扫描账户码（钱包 → 账户详情右上角二维码）');
        setScanAttempt((attempt) => attempt + 1);
        return;
      }
      const accountId = (env.body as AccountIdCodeBody).account_id;
      if (!resolved.current) {
        resolved.current = true;
        props.onResolved(accountId);
      }
    } catch (e) {
      if (e instanceof QrParseError) {
        setError(e.message);
      } else {
        setError('二维码不是有效 QR_V1 格式');
      }
      // 共享适配器领取一次原文后会停止；错误码必须开启新扫描会话。 / The shared adapter will stop after receiving the original text once; the error code must start a new scanning session.
      setScanAttempt((attempt) => attempt + 1);
    }
  };

  return (
    <OperationModal
      title="扫描账户码"
      open={props.open}
      onCancel={props.onClose}
      guardDraft={false}
      destroyOnHidden
      width={420}
      zIndex={CID_MODAL_Z_INDEX.accountScan}
      onOk={props.manual ? acceptManual : undefined}
      okText="识别"
      okButtonProps={props.manual ? { disabled: !manualValue.trim() } : undefined}
    >
      {props.manual && <Input aria-label={props.manual.label} placeholder={props.manual.placeholder}
        value={manualValue} onChange={event => setManualValue(event.target.value)} onPressEnter={acceptManual}
        style={{ marginBottom: 12 }} />}
      <div
        style={{
          width: '100%',
          aspectRatio: '1 / 1',
          background: 'linear-gradient(145deg, #0f172a, #1e293b)',
          borderRadius: 12,
          overflow: 'hidden',
          position: 'relative',
        }}
      >
        <ScannerView
          key={scanAttempt}
          active={props.open}
          style={{ width: '100%', height: '100%', objectFit: 'cover' }}
          onRawValue={handleRawValue}
          onFailure={(failure) => setError(failure.message)}
        />
      </div>
      {progress>0 && progress<100 && <Typography.Text role="status" type="secondary" style={{fontSize:13,display:'block',textAlign:'center',marginTop:14}}>正在接收账户码 {progress}%</Typography.Text>}
      {error && (
        <Typography.Paragraph type="danger" style={{ marginTop: 12, marginBottom: 0 }}>
          {error}
        </Typography.Paragraph>
      )}
    </OperationModal>
  );
}

// 协调管理员冷签、统一链提交及同一签名会话的恢复。 / Coordinate the administrator's cold signature, unified chain submission and the recovery of the same signature session.


export type ChainSignResult = {
  accountId: string;
  signature: string;
  /** 原始QR_V1响应，机构接收证明必须原样交回服务端。 / For the original QR_V1 response, the institution's receipt certificate must be returned to the server as it is. */
  response?: string;
  /** 换绑扫码可在同一响应中附带当前账户授权，二者不得拆成两次交互。 / The current account authorization can be attached to the same response, and the two may not be split into two interactions. */
  currentAccountId?: string;
  currentAccountSignature?: string;
};

/** 所有 OnState 链交易 prepare 接口共用的最小返回结构。 / The minimum return structure shared by all OnState chain transaction prepare interfaces. */
export type ChainSignPrepare = { requestId: string; signRequest: string };

/**
 * 所有 OnState 链交易共用的提交结果。 / Submission results shared by all OnState chain transactions.
 * `citizen` 只在公民占号用途返回，其他业务不得为相同签名响应另建提交实现。 / `citizen` only returns for the purpose of citizen account, and other businesses may not be submitted separately for the same signature response.
 */
export type ChainSubmitResult<TCitizen = unknown> = {
  purpose: string;
  cidNumber: string;
  txHash: string;
  blockNumber?: number | null;
  citizen?: TCitizen | null;
};

/**
 * 回扫 CitizenWallet 签名后，由节点验签、提交并等待最终块执行结果。
 * 成功表示原交易已最终确认且执行成功；结果未知时按同一请求查询回执。
 */
export async function submitChainSign<TCitizen = unknown>(
  auth: AdminAuth,
  requestId: string,
  accountId: string,
  signature: string,
): Promise<ChainSubmitResult<TCitizen>> {
  return request<ChainSubmitResult<TCitizen>>('/api/node/chain/submit', {
    method: 'POST',
    headers: {
      'content-type': 'application/json',
      ...adminHeaders(auth),
    },
    body: JSON.stringify({
      requestId: requestId,
      accountId,
      signature,
    }),
  });
}

export type ChainSignOptions = { signal?: AbortSignal; expectedAccountId?: string; expectedAccountLabel?: string; title?: string; qrTitle?: string; qrHint?: string; expiresAt?: number; captureResponse?: boolean };

type PendingChainSign = {
  options?: ChainSignOptions;
  cleanup: () => void;
  requestId: string;
  signRequest: string;
  resolve: (value: ChainSignResult) => void;
  reject: (reason?: unknown) => void;
};

export interface UseChainSignResult {
  /** 展示 sign_request 二维码，扫描 CitizenWallet 响应并解析 account_id / signature。 / Display the sign_request QR code, scan CitizenWallet to respond and parse account_id / signature. */
  signChain: (requestId: string, signRequest: string, options?: ChainSignOptions) => Promise<ChainSignResult>;
  /** 需在组件 JSX 中渲染的扫码签名弹窗。 / Scanning signature pop-up window that needs to be rendered in the component JSX. */
  chainSignModal: ReactNode;
}

export function useChainSign(title = '管理员公民钱包签名'): UseChainSignResult {
  const [pending, setPending] = useState<PendingChainSign | null>(null);
  const [scanning, setScanning] = useState(false);
  const current = useRef<PendingChainSign | null>(null);
  useEffect(() => () => {
    const active = current.current; current.current = null;
    active?.cleanup(); active?.reject(new Error('签名页面已关闭'));
  }, []);

  const signChain = useCallback(
    (requestId: string, signRequest: string, options?: ChainSignOptions) =>
      new Promise<ChainSignResult>((resolve, reject) => {
        if (options?.signal?.aborted) { reject(new Error('签名操作已取消')); return; }
        if (options?.expiresAt && options.expiresAt * 1000 <= Date.now()) { reject(new Error('签名请求已过期，请重新核对')); return; }
        let timer: ReturnType<typeof setTimeout> | undefined;
        const previous = current.current;
        previous?.cleanup(); previous?.reject(new Error('签名请求已切换'));
        const entry: PendingChainSign = { requestId, signRequest, options, resolve, reject,
          cleanup: () => { options?.signal?.removeEventListener('abort', abort); if (timer) clearTimeout(timer); } };
        const abort = () => {
          if (current.current !== entry) return;
          current.current = null; entry.cleanup(); reject(new Error('签名操作已取消'));
          setPending(null); setScanning(false);
        };
        current.current = entry;
        options?.signal?.addEventListener('abort', abort, { once: true });
        if (options?.expiresAt) timer = setTimeout(() => {
          if (current.current !== entry) return;
          current.current = null; entry.cleanup(); reject(new Error('签名请求已过期，请重新核对'));
          setPending(null); setScanning(false);
        }, Math.max(0, options.expiresAt * 1000 - Date.now()));
        setPending(entry);
      }),
    [],
  );

  const onDetected = useCallback(
    (raw: string) => {
      if (!pending || current.current !== pending) return;
      setScanning(true);
      try {
        const signed = parseSignedReceiptPayload(raw, pending.requestId);
        if (signed.challengeId !== pending.requestId) {
          throw new Error('签名响应与当前请求不匹配');
        }
        if (pending.options?.expiresAt !== undefined && signed.expiresAt !== pending.options.expiresAt) {
          throw new Error('签名响应的截止时间与当前请求不一致');
        }
        if (!signed.accountId) {
          throw new Error('签名响应缺少 account_id');
        }
        if (pending.options?.expectedAccountId && signed.accountId.toLowerCase() !== pending.options.expectedAccountId.toLowerCase()) {
          throw new Error(pending.options.expectedAccountLabel
            ? `请用${pending.options.expectedAccountLabel}签名` : '签名钱包与本次指定账户不一致');
        }
        pending.cleanup(); current.current = null;
        // 统一把新账户签名和可选的当前账户签名交回同一个提交调用。 / Uniformly submit the new account signature and the optional current account signature back to the same submission call.
        pending.resolve({
          accountId: signed.accountId,
          signature: signed.signature,
          ...(pending.options?.captureResponse ? { response: raw } : {}),
          currentAccountId: signed.currentAccountId,
          currentAccountSignature: signed.currentAccountSignature,
        });
        setPending(null);
      } catch (err) {
        pending.cleanup(); current.current = null;
        const wrongCode = err instanceof Error && /期望 sign_response|签名二维码/.test(err.message);
        pending.reject(pending.options?.expectedAccountLabel && wrongCode ? new Error('请扫描签名回执') : err);
        setPending(null);
        if (!pending.options?.expectedAccountLabel) notice.error(err, '');
      } finally {
        setScanning(false);
      }
    },
    [pending],
  );

  const onCancel = useCallback(() => {
    current.current = null; pending?.cleanup();
    pending?.reject(new Error('已取消签名'));
    setPending(null);
    setScanning(false);
  }, [pending]);

  const chainSignModal = (
    <CitizenSignatureModal
      title={pending?.options?.title ?? title}
      open={!!pending}
      onCancel={onCancel}
      qrTitle={pending?.options?.qrTitle ?? "链交易签名二维码"}
      qrValue={pending?.signRequest ?? undefined}
      qrHint={pending?.options?.qrHint ?? "使用管理员公民钱包扫码签名"}
      scannerHint="扫描公民钱包生成的签名响应二维码"
      scannerDisabled={scanning}
      scannerLoading={scanning}
      onDetected={onDetected}
      onScannerError={(msg) => notice.error(msg)}
    />
  );

  return { signChain, chainSignModal };
}

// 为敏感动作显示扫码签名并关联账户和原始响应。 / Display the scan signature for sensitive actions and link the account and the original response.


type PendingScanSign = {
  prepared: PrepareAdminActionOutput;
  resolve: (value: { accountId: string; signature: string }) => void;
  reject: (reason?: unknown) => void;
};

export interface UseScanSignGrantResult {
  /** 传给 createScanSignSecurityGrant / create* API 的扫码签名解析回调。 / Scan signature parsing callback sent to createScanSignSecurityGrant / create* API. */
  signWithScan: (prepared: PrepareAdminActionOutput) => Promise<{ accountId: string; signature: string }>;
  /** 需在组件 JSX 中渲染的扫码签名弹窗。 / Scanning signature pop-up window that needs to be rendered in the component JSX. */
  scanSignModal: ReactNode;
}

export function useScanSignGrant(
  title = '公民钱包签名确认',
): UseScanSignGrantResult {
  const [pending, setPending] = useState<PendingScanSign | null>(null);
  const [scanning, setScanning] = useState(false);

  const signWithScan = useCallback(
    (prepared: PrepareAdminActionOutput) =>
      new Promise<{ accountId: string; signature: string }>((resolve, reject) => {
        setPending({ prepared, resolve, reject });
      }),
    [],
  );

  const onDetected = useCallback(
    async (raw: string) => {
      if (!pending) return;
      setScanning(true);
      try {
        const signed = parseSignedReceiptPayload(raw, pending.prepared.actionId);
        if (signed.challengeId !== pending.prepared.actionId) {
          throw new Error('签名响应与当前请求不匹配');
        }
        if (!signed.accountId) {
          throw new Error('签名响应缺少 account_id');
        }
        pending.resolve({ accountId: signed.accountId, signature: signed.signature });
        setPending(null);
      } catch (err) {
        pending.reject(err);
        setPending(null);
        notice.error(err, '');
      } finally {
        setScanning(false);
      }
    },
    [pending],
  );

  const onCancel = useCallback(() => {
    pending?.reject(new Error('已取消签名确认'));
    setPending(null);
    setScanning(false);
  }, [pending]);

  const scanSignModal = (
    <CitizenSignatureModal
      title={title}
      open={!!pending}
      onCancel={onCancel}
      qrTitle="签名二维码"
      qrValue={pending?.prepared.signRequest ?? undefined}
      qrHint="使用管理员公民钱包扫码签名"
      scannerHint="扫描公民钱包生成的签名响应二维码"
      scannerDisabled={scanning}
      scannerLoading={scanning}
      onDetected={onDetected}
      onScannerError={(msg) => notice.error(msg)}
    />
  );

  return { signWithScan, scanSignModal };
}
