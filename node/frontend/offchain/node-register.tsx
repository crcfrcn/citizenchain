import {t} from 'i18next';
import {useTranslation} from 'react-i18next';
// 填写清算行节点资料，检测连通性并冷签登记。 / Fill in the clearing line node information, test the connection and sign for cold registration.

import { signatureSecondsRemaining } from '../client/citizenQr';

import { IdentityCidText } from '../client/identityCid';
import { sanitizeError } from "../client/tauri";
import { roleSigners as selectedRoleSigners } from "../institution/assignments";
import { rolesApi } from "../institution/roles";
import { accountIdToCc58 } from "../client/cc58";
import { CitizenSignatureModal } from "../desktop/signing";
import type { RoleSigner } from "../institution/council";
import type { VoteSignRequestResult } from "../client/signing";
import { offchainApi } from "./api";
import type { ConnectivityTestReport } from "./types";
// 声明清算行节点页:peer_id(自动)+ rpc_domain/port(手填)+ 4 重连通性自测 + QR 签名提交。 / Declaration of clearing line node page: peer_id (automatic) + rpc_domain/port (handfilling in) + 4 re-connectability self-test + QR signature submission.
//
// 校验序列: / Check the sequence:
//   1. 用户填 RPC 域名 + 端口 / 1. Users fill in the RPC domain name + port
//   2. 点"自测连通性",节点桌面端跑 DNS/wss/链ID/PeerId 4 重检查 / 2. Click "Self-test connectivity", run DNS/wss/chain ID/PeerId 4 on the node desktop to recheck
//   3. 全部通过才解锁"扫码签名提交"按钮 / 3. Pass all of them to unlock the "Scan Code to Sign and Submit" button.
//   4. 公民钱包扫请求 QR → 摄像头扫响应 QR → 链上 register_clearing_bank / 4. CitizenWallet scan request QR → Camera scan response QR → on-chain register_clearing_bank
//
// 注:peer_id 由本机 system_localPeerId RPC 拉,用户不可手改(防输错;同时与连通性 / Note: peer_id is pulled by the local system_localPeerId RPC, and users cannot change it by hand (to prevent input errors; at the same time and connectivity
//    自测的远端校验形成闭环——远端必须返回与本字段相同的 PeerId 才放行)。 / The remote check of the self-test forms a closed loop - the remote must return the same PeerId as this field before it can be released).

import { useCallback, useEffect, useRef, useState } from 'react';

type Props = {
  cidNumber: string;
  fullName: string;
  onBack: () => void;
  onSuccess: () => void;
};

type Step = 'form' | 'testing' | 'tested' | 'qr' | 'submit' | 'done' | 'error';

export function ClearingBankDeclareNodePage({ cidNumber, fullName, onBack, onSuccess }: Props) {
  useTranslation();
  const [step, setStep] = useState<Step>('form');
  const [error, setError] = useState<string | null>(null);

  // 表单 / Form
  const [peerId, setPeerId] = useState('');
  const [rpcDomain, setRpcDomain] = useState('');
  const [rpcPort, setRpcPort] = useState<string>('9944');
  const [report, setReport] = useState<ConnectivityTestReport | null>(null);

  // 按人员与岗位选择激活记录；同一钱包的不同岗位分别展示。 / Activate the record according to the selection of personnel and positions; different positions in the same wallet are displayed separately.
  const [signers, setSigners] = useState<RoleSigner[]>([]);
  const [selectedSigner, setSelectedSigner] = useState<RoleSigner | null>(null);

  // QR 流程 / QR process
  const [signRequest, setSignRequest] = useState<VoteSignRequestResult | null>(null);
  const [countdown, setCountdown] = useState(0);
  const [txHash, setTxHash] = useState<string | null>(null);

  const signRequestRef = useRef(signRequest);
  signRequestRef.current = signRequest;

  // 初始化：读取本机 PeerId、现行岗位及匹配的激活记录。 / Initialization: Read the local PeerId, the current position and the matching activation record.
  useEffect(() => {
    let cancelled = false;
    setSigners([]);
    setSelectedSigner(null);
    Promise.all([
      offchainApi.queryLocalPeerId().catch(() => ''),
      rolesApi.getRoleAccess(cidNumber, { cidNumber }),
      rolesApi.getInstitutionRoles({cidNumber}),
    ]).then(([pid, aa, state]) => {
      if (cancelled) return;
      setPeerId(pid);
      const matches=selectedRoleSigners(state?.roles??[],aa).filter(s=>s.permissions.some(p=>p.moduleTag==='offchain'&&p.actionCode===50&&p.operation===0));
      if (state?.cidNumber !== cidNumber) throw new Error('机构岗位响应不匹配');
      setSigners(matches);
      if (matches.length === 1) setSelectedSigner(matches[0]);
    }).catch(e => { if (!cancelled) setError(sanitizeError(e)); });
    return () => { cancelled = true; };
  }, [cidNumber]);

  useEffect(() => {
    if (step !== 'qr' || !signRequest) return;
    if (countdown <= 0) {
      setError('签名请求已过期,请重新生成');
      setStep('error');
      return;
    }
    const t = setTimeout(() => setCountdown(signatureSecondsRemaining(signRequest!.requestJson)), 1000);
    return () => clearTimeout(t);
  }, [step, countdown, signRequest]);

  const runConnectivityTest = useCallback(async () => {
    setError(null);
    if (!peerId) {
      setError('本机 PeerId 尚未取到,请确认节点正在运行');
      return;
    }
    if (!rpcDomain.trim()) {
      setError('请填写对外 RPC 域名');
      return;
    }
    const portNum = parseInt(rpcPort, 10);
    if (Number.isNaN(portNum) || portNum < 1024 || portNum > 65535) {
      setError('RPC 端口需在 1024-65535');
      return;
    }
    setStep('testing');
    try {
      const r = await offchainApi.testClearingBankEndpointConnectivity(rpcDomain.trim(), portNum, peerId);
      setReport(r);
      setStep('tested');
    } catch (e) {
      setError(sanitizeError(e));
      setStep('form');
    }
  }, [peerId, rpcDomain, rpcPort]);

  const startSign = useCallback(async () => {
    if (!selectedSigner) {
      setError('请先在岗位任职页授权具有节点声明权限的岗位');
      return;
    }
    if (!report || !report.allOk) {
      setError('连通性自测未全部通过,无法提交');
      return;
    }
    const portNum = parseInt(rpcPort, 10);
    setError(null);
    setSignRequest(null);
    setCountdown(0);
    setStep('qr');
    try {
      const r = await offchainApi.buildRegisterClearingBankRequest(
        selectedSigner.accountId,
        cidNumber,
        selectedSigner.roleCode,
        peerId,
        rpcDomain.trim(),
        portNum,
      );
      setSignRequest(r);
      setCountdown(signatureSecondsRemaining(r.requestJson));
    } catch (e) {
      setError(sanitizeError(e));
      setStep('error');
    }
  }, [selectedSigner, report, cidNumber, peerId, rpcDomain, rpcPort]);

  const handleScan = useCallback(async (responseJson: string) => {
    const sr = signRequestRef.current;
    if (!sr || !selectedSigner) return;
    setStep('submit');
    try {
      const r = await offchainApi.submitRegisterClearingBank(
        sr.requestId,
        selectedSigner.accountId,
        sr.expectedPayloadHash,
        cidNumber,
        selectedSigner.roleCode,
        peerId,
        rpcDomain.trim(),
        parseInt(rpcPort, 10),
        sr.signNonce,
        sr.signBlockNumber,
        responseJson,
      );
      setTxHash(r.txHash);
      setStep('done');
      setTimeout(onSuccess, 1500);
    } catch (e) {
      setError(sanitizeError(e));
      setStep('error');
    }
  }, [selectedSigner, cidNumber, peerId, rpcDomain, rpcPort, onSuccess]);

  return (
    <>
      <button className="back-button" onClick={onBack}>{t("← 返回")}</button>
      <div className="institution-list-header">
        <h2>{t("声明清算行节点")}</h2>
        <span className="institution-list-summary">{fullName} (<IdentityCidText value={cidNumber} />)</span>
      </div>

      {step === 'form' || step === 'testing' || step === 'tested' || step === 'error' ? (
        <>
          <div className="form-group">
            <label>{t("本机 PeerId(自动获取,不可改)")}</label>
            <code className="institution-card-address">{peerId || t("加载中…")}</code>
          </div>
          <div className="form-group">
            <label>{t("对外 RPC 域名")}</label>
            <input
              type="text"
              placeholder={t("例如 l2.example.com")}
              value={rpcDomain}
              onChange={(e) => setRpcDomain(e.target.value)}
            />
          </div>
          <div className="form-group">
            <label>{t("RPC 端口")}</label>
            <input
              type="number"
              min={1024}
              max={65535}
              value={rpcPort}
              onChange={(e) => setRpcPort(e.target.value)}
            />
          </div>
          <div className="form-group">
            <label>{t("已授权岗位")}</label>
            {signers.length === 0 ? (
              <p className="muted">{t("本机构尚无可声明节点的有效激活记录，请先在岗位任职页完成激活。")}</p>
            ) : signers.length === 1 ? (
              <code className="institution-card-address">{accountIdToCc58(signers[0].accountId)}</code>
            ) : (
              <select
                value={selectedSigner ? `${selectedSigner.personCid}:${selectedSigner.roleCode}` : ''}
                onChange={(e) => {
                  const found = signers.find(a => `${a.personCid}:${a.roleCode}` === e.target.value);
                  setSelectedSigner(found ?? null);
                }}
              >
                <option value="">{t("— 选择岗位 —")}</option>
                {signers.map((a) => (
                  <option key={`${a.personCid}:${a.roleCode}`} value={`${a.personCid}:${a.roleCode}`}>
                    {a.roleName} · {accountIdToCc58(a.accountId)}
                  </option>
                ))}
              </select>
            )}
          </div>

          <div className="form-actions">
            <button className="secondary-button" onClick={runConnectivityTest} disabled={step === 'testing'}>
              {step === 'testing' ? t("自测中…") : t("运行连通性自测")}
            </button>
            <button
              className="primary-button"
              onClick={startSign}
              disabled={!report || !report.allOk || !selectedSigner}
            >
              {t("扫码签名并提交")}</button>
          </div>

          {report && (
            <div className="connectivity-report">
              <h3>{t("自测结果 ")}{report.allOk ? '✅' : '❌'}</h3>
              <ul>
                {report.checks.map((c, i) => (
                  <li key={i} className={c.ok ? 'ok' : 'fail'}>
                    <strong>{t(c.label)}</strong>:{c.ok ? t("通过") : (c.detail ?? t("失败"))}
                  </li>
                ))}
              </ul>
            </div>
          )}

          {error && <div className="error">{t(error ?? '')}</div>}
        </>
      ) : null}

      <CitizenSignatureModal
        open={step === 'qr' && signRequest != null}
        title={t("声明清算行节点")}
        qrValue={signRequest?.requestJson ?? ''}
        countdownSeconds={countdown}
        onScan={handleScan}
        onScanError={(e) => { setError(e); setStep('error'); }}
        onCancel={() => setStep('tested')}
      />

      {step === 'submit' && (
        <div className="modal-overlay">
          <div className="modal-content">
            <p>{t("正在提交链上交易…")}</p>
          </div>
        </div>
      )}

      {step === 'done' && txHash && (
        <div className="modal-overlay">
          <div className="modal-content">
            <p>{t("声明成功!")}</p>
            <code className="institution-card-address">{txHash}</code>
          </div>
        </div>
      )}
    </>
  );
}
