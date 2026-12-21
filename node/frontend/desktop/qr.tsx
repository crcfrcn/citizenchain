// 浏览器工作台共用二维码解析和扫码面板。
import { useState, useEffect, useRef, type ReactNode } from 'react';
import { ScannerView, createQrAssembler, SigningQr } from '@citizenchain/protocol';
import { Alert, Button, Input, Space, Typography } from 'antd';
import { ScanOutlined } from '@ant-design/icons';

import { parseQrEnvelope, QrParseError, type SignResponseBody } from '../client/citizenQr';

// 解析登录和业务签名响应，核对统一信封字段。 / Parse the login and business signature response, and check the unified envelope field.


// 两层字段名不同,别"顺手改成一致": / The field names of the two layers are different. Don't "change them to the same":
// - QR body 层:`sign_response.b.u` 解析后叫 `signer_public_key`(与 Dart 的 / - QR body layer: `sign_response.b.u` After parsing, it is called `signer_public_key` (and Dart's
//   `signerPublicKey`、Rust 的 `u` 同名同义),表达"这次签名是谁签的"。 / `signerPublicKey`, Rust's `u` is synonymous with the same name), expressing "who signed this time".
// - 后端 DTO 层:接口收的是 `account_id`。 / - Back-end DTO layer: The interface receives `account_id`.
// sr25519 公钥即账户标识,`parseSignResponseBody` 已把 `u` 转成 `0x` + 64 hex 的 / Sr25519 public key is the account identification, `parseSignResponseBody` has converted `u` into `0x` + 64 hex
// 规范 account_id,所以此处是直接改名映射,不是格式转换。 / Standard account_id, so this is a direct name name mapping, not a format conversion.
export type SignedLoginPayload = {
  challengeId: string;
  accountId: string;
  signature: string;
};

export function parseSignedLoginPayload(
  raw: string,
  fallbackChallengeId: string,
): SignedLoginPayload {
  const { challengeId, accountId, signature } = parseSignedReceiptPayload(raw, fallbackChallengeId);
  if (!accountId) throw new Error('签名二维码缺少账户');
  return { challengeId, accountId, signature };
}

export type SignedReceiptPayload = {
  challengeId: string;
  expiresAt?: number;
  signature: string;
  accountId?: string;
  payloadHash?: string;
  currentAccountId?: string;
  currentAccountSignature?: string;
};

// 解析"挑战签名响应"二维码 payload。 / Analyze the "Challenge Signature Response" QR code payload.
// 只接受 QR_V1 envelope(sign_response)。 / Only QR_V1 envelope(sign_response) is accepted.
// 返回结构供调用方提交后端 verify/commit。 / Return the structure for the caller to submit the back-end verify/commit.
export function parseSignedReceiptPayload(
  raw: string,
  fallbackChallengeId: string,
): SignedReceiptPayload {
  const trimmed = raw.trim();
  if (!trimmed) {
    throw new Error('签名二维码内容为空');
  }
  if (!trimmed.startsWith('{')) {
    throw new Error('签名二维码必须使用 QR_V1 envelope');
  }
  let env;
  try {
    env = parseQrEnvelope(trimmed);
  } catch (e) {
    if (e instanceof QrParseError) {
      throw new Error(`签名二维码解析失败: ${e.message}`);
    }
    throw e;
  }
  if (env.kind !== 'sign_response') {
    throw new Error(`期望 sign_response,实际: ${env.kind}`);
  }
  const challengeId = env.id || fallbackChallengeId;
  const body = env.body as SignResponseBody;
  if (!challengeId || !body.signature || !body.signer_public_key) {
    throw new Error('签名二维码缺少必要字段(id/signer_public_key/signature)');
  }
  return {
    challengeId,
    expiresAt: env.expires_at,
    signature: body.signature,
    accountId: body.signer_public_key,
    currentAccountId: body.current_account_id,
    currentAccountSignature: body.current_account_signature,
  };
}

// 展示待签二维码并扫描签名响应，统一摄像头生命周期。 / Display the QR code to be signed and scan the signature response, and unify the camera lifecycle.


export interface CitizenSignaturePanelProps {
  qrTitle?: string;
  scannerTitle?: string;
  qrValue?: string | null;
  qrHint?: ReactNode;
  scannerHint?: ReactNode;
  primaryActionText?: string;
  primaryActionLoading?: boolean;
  primaryActionDisabled?: boolean;
  onPrimaryAction?: () => void;
  scannerButtonText?: string;
  scannerActiveText?: string;
  scannerDisabled?: boolean;
  /** 登录第一步需先读账户码，再创建挑战；普通签名流程仍等待真实请求。 / The first step of logging in is to read the account code before creating a challenge; the ordinary signature process is still waiting for the real request. */
  scannerRequiresQr?: boolean;
  scannerLoading?: boolean;
  onDetected: (raw: string) => void | Promise<void>;
  onScannerError?: (message: string) => void;
}


const cornerColor = '#0d9488';

export function CitizenSignaturePanel({
  qrTitle = '签名二维码',
  scannerTitle = '扫码窗口',
  qrValue,
  qrHint,
  scannerHint = '开启摄像头扫描已签名的二维码',
  primaryActionText,
  primaryActionLoading = false,
  primaryActionDisabled = false,
  onPrimaryAction,
  scannerButtonText = '开启扫码',
  scannerActiveText = '停止扫码',
  scannerDisabled = false,
  scannerRequiresQr = true,
  scannerLoading = false,
  onDetected,
  onScannerError,
}: CitizenSignaturePanelProps) {
  const [scannerActive, setScannerActive] = useState(false);
  const [scannerReady, setScannerReady] = useState(false);
  const session = useRef(0);
  useEffect(() => () => { session.current += 1; }, []);
  const [progress, setProgress] = useState(0);
  const assembler = useRef<ReturnType<typeof createQrAssembler> | null>(null);
  useEffect(() => {
    setProgress(0);
    const current = assembler.current ??= createQrAssembler(setProgress);
    return () => { current.close(); if (assembler.current === current) assembler.current = null; };
  }, [scannerActive, qrValue]);
  const assemble = (raw: string) => (assembler.current ??= createQrAssembler(setProgress))(raw);
  const displayReady = !!qrValue;
  const renderFrame = (image: ReactNode) => (
    <div data-qr-frame
      style={{
        position: 'relative',
        width: 320,
        maxWidth: '100%',
        minHeight: 'var(--signature-frame-min-height, 320px)',
        background: '#f8fffe',
        borderRadius: 16,
        border: '2px solid #e6f7f5',
        display: 'flex',
        alignItems: 'center',
        justifyContent: 'center',
        overflow: 'hidden',
      }}
    >
      <div style={{ position: 'absolute', top: 0, left: 0, width: 20, height: 20, borderTop: `3px solid ${cornerColor}`, borderLeft: `3px solid ${cornerColor}`, borderTopLeftRadius: 8 }} />
      <div style={{ position: 'absolute', top: 0, right: 0, width: 20, height: 20, borderTop: `3px solid ${cornerColor}`, borderRight: `3px solid ${cornerColor}`, borderTopRightRadius: 8 }} />
      <div style={{ position: 'absolute', bottom: 0, left: 0, width: 20, height: 20, borderBottom: `3px solid ${cornerColor}`, borderLeft: `3px solid ${cornerColor}`, borderBottomLeftRadius: 8 }} />
      <div style={{ position: 'absolute', bottom: 0, right: 0, width: 20, height: 20, borderBottom: `3px solid ${cornerColor}`, borderRight: `3px solid ${cornerColor}`, borderBottomRightRadius: 8 }} />
      <div
        aria-hidden={!displayReady}
        style={{
          filter: displayReady ? 'none' : 'blur(3px) opacity(0.4)',
          transition: 'filter 0.3s ease',
        }}
      >
        {image}
      </div>
    </div>
  );

  return (
    <div style={{ display: 'flex', gap: 'var(--signature-panel-gap, 32px)', alignItems: 'stretch', flexWrap: 'wrap' }}>
      <div
        style={{
          flex: '1 1 var(--signature-column-basis, 300px)',
          minWidth: 'var(--signature-column-min-width, 280px)',
          display: 'flex',
          flexDirection: 'column',
          alignItems: 'center',
        }}
      >
        <Typography.Text strong style={{ fontSize: 14, marginBottom: 16, color: '#374151' }}>
          {qrTitle}
        </Typography.Text>
        <SigningQr value={qrValue || 'ONSTATE_QR_PLACEHOLDER'} renderFrame={renderFrame} />

        <div style={{ marginTop: 14, textAlign: 'center' }}>
          <Typography.Text type="secondary" style={{ fontSize: 13, display: 'block', marginBottom: 12 }}>
            {qrHint}
          </Typography.Text>
          {primaryActionText ? (
            <Button
              type="primary"
              size="large"
              onClick={onPrimaryAction}
              loading={primaryActionLoading}
              disabled={primaryActionDisabled}
              style={{
                borderRadius: 10,
                fontWeight: 500,
                width: 200,
                boxShadow: '0 2px 8px rgba(13,148,136,0.3)',
              }}
            >
              {primaryActionText}
            </Button>
          ) : null}
        </div>
      </div>

      <div
        style={{
          width: 1,
          display: 'var(--signature-divider-display, block)',
          background: 'linear-gradient(to bottom, transparent, #e5e7eb, transparent)',
          alignSelf: 'stretch',
          margin: '0 4px',
        }}
      />

      <div
        style={{
          flex: '1 1 var(--signature-column-basis, 300px)',
          minWidth: 'var(--signature-column-min-width, 280px)',
          display: 'flex',
          flexDirection: 'column',
          alignItems: 'center',
        }}
      >
        <Typography.Text strong style={{ fontSize: 14, marginBottom: 16, color: '#374151' }}>
          {scannerTitle}
        </Typography.Text>
        <div data-scanner-frame
          style={{
            width: 320,
            maxWidth: '100%',
            minHeight: 'var(--signature-frame-min-height, 320px)',
            background: 'linear-gradient(145deg, #0f172a, #1e293b)',
            borderRadius: 16,
            overflow: 'hidden',
            display: 'flex',
            alignItems: 'center',
            justifyContent: 'center',
            position: 'relative',
            border: '2px solid #334155',
            boxShadow: 'inset 0 2px 8px rgba(0,0,0,0.3)',
          }}
        >
          <div style={{ position: 'absolute', top: 8, left: 8, width: 16, height: 16, borderTop: `2px solid ${cornerColor}`, borderLeft: `2px solid ${cornerColor}`, borderTopLeftRadius: 4, zIndex: 2 }} />
          <div style={{ position: 'absolute', top: 8, right: 8, width: 16, height: 16, borderTop: `2px solid ${cornerColor}`, borderRight: `2px solid ${cornerColor}`, borderTopRightRadius: 4, zIndex: 2 }} />
          <div style={{ position: 'absolute', bottom: 8, left: 8, width: 16, height: 16, borderBottom: `2px solid ${cornerColor}`, borderLeft: `2px solid ${cornerColor}`, borderBottomLeftRadius: 4, zIndex: 2 }} />
          <div style={{ position: 'absolute', bottom: 8, right: 8, width: 16, height: 16, borderBottom: `2px solid ${cornerColor}`, borderRight: `2px solid ${cornerColor}`, borderBottomRightRadius: 4, zIndex: 2 }} />
          <ScannerView
            active={scannerActive}
            style={{ width: '100%', height: '100%', objectFit: 'cover' }}
            onReady={() => setScannerReady(true)}
            onRawValue={async (raw): Promise<void | false> => {
              const current = session.current;
              try {
                const complete = await assemble(raw);
                if (current !== session.current) return;
                if (complete === null) return false;
                setScannerReady(false);
                setScannerActive(false);
                void onDetected(complete);
              } catch (error) {
                if (current !== session.current) return;
                setScannerReady(false);
                setScannerActive(false);
                onScannerError?.(String(error));
              }
            }}
            onFailure={(failure) => {
              session.current += 1;
              setScannerReady(false);
              setScannerActive(false);
              onScannerError?.(failure.message);
            }}
          />
          {!scannerReady ? (
            <div
              style={{
                position: 'absolute',
                inset: 0,
                display: 'flex',
                flexDirection: 'column',
                alignItems: 'center',
                justifyContent: 'center',
                gap: 8,
              }}
            >
              <ScanOutlined style={{ color: 'rgba(255,255,255,0.25)', fontSize: 32 }} />
              <Typography.Text style={{ color: 'rgba(255,255,255,0.5)', fontSize: 12 }}>
                {scannerActive ? '摄像头初始化中...' : '等待开启摄像头'}
              </Typography.Text>
            </div>
          ) : null}
        </div>
        <div style={{ marginTop: 14, textAlign: 'center' }}>
          {progress > 0 && progress < 100 && <Typography.Text role="status" type="secondary" style={{fontSize: 13, display: 'block', marginBottom: 12}}>正在接收签名 {progress}%</Typography.Text>}
          <Typography.Text type="secondary" style={{ fontSize: 13, display: 'block', marginBottom: 12 }}>
            {scannerHint}
          </Typography.Text>
          <Button
            size="large"
            onClick={() => {
              session.current += 1;
              setScannerReady(false);
              setScannerActive((value) => !value);
            }}
            disabled={scannerDisabled || (scannerRequiresQr && !displayReady)}
            loading={scannerLoading}
            style={{ borderRadius: 10, fontWeight: 500, width: 200 }}
          >
            {scannerActive ? scannerActiveText : scannerButtonText}
          </Button>
        </div>
      </div>
    </div>
  );
}

// 以统一弹窗外壳承载公民钱包签名面板。 / The CitizenWallet signature panel is supported by a unified pop-up shell.


/** 自主注册保留扫码和手动提交两种签名回执输入。 */
export function SigningExchange({wire, accept}: {wire: string; accept: (response: string) => void}) {
  const [response, setResponse] = useState('');
  const [error, setError] = useState('');
  return <Space direction="vertical">
    <CitizenSignaturePanel qrValue={wire} onDetected={accept} onScannerError={setError} />
    {error && <Alert type="error" message={error} />}
    <label>签名回执<Input.TextArea value={response} onChange={event => setResponse(event.currentTarget.value)} /></label>
    <Button disabled={!response.trim()} onClick={() => accept(response.trim())}>提交签名</Button>
  </Space>;
}
