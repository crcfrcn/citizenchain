// 展示待签二维码并扫描签名响应，统一摄像头生命周期。 / Display the QR code to be signed and scan the signature response, and unify the camera lifecycle.

import { useState, useEffect, useRef, type ReactNode } from 'react';
import { ScannerView, createQrAssembler, SigningQr } from '@gmb/scanner-react';
import { Button, Typography } from 'antd';
import { ScanOutlined } from '@ant-design/icons';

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

  return (
    <div style={{ display: 'flex', gap: 32, alignItems: 'stretch', flexWrap: 'wrap' }}>
      <div
        style={{
          flex: '1 1 300px',
          minWidth: 280,
          display: 'flex',
          flexDirection: 'column',
          alignItems: 'center',
        }}
      >
        <Typography.Text strong style={{ fontSize: 14, marginBottom: 16, color: '#374151' }}>
          {qrTitle}
        </Typography.Text>
        <div
          style={{
            position: 'relative',
            width: 320,
            maxWidth: '100%',
            minHeight: 320,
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
            {/* 占位与挑战共用同一320px二维码组件及四模块留白；固定文本不创建凭证。 / Placeotion and challenge share the same 320px QR code component and four modules to leave white space; fixed text does not create credentials. */}
            <SigningQr value={qrValue || 'ONCHINA_QR_PLACEHOLDER'} />
          </div>
        </div>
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
          background: 'linear-gradient(to bottom, transparent, #e5e7eb, transparent)',
          alignSelf: 'stretch',
          margin: '0 4px',
        }}
      />

      <div
        style={{
          flex: '1 1 300px',
          minWidth: 280,
          display: 'flex',
          flexDirection: 'column',
          alignItems: 'center',
        }}
      >
        <Typography.Text strong style={{ fontSize: 14, marginBottom: 16, color: '#374151' }}>
          {scannerTitle}
        </Typography.Text>
        <div
          style={{
            width: 320,
            maxWidth: '100%',
            minHeight: 320,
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
