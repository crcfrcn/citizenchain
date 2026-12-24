import { formatAmount } from "../client/format";
import {WindowNotice} from '../desktop/MetricHelp';
import {t} from 'i18next';
import {useTranslation} from 'react-i18next';
// 填写多签转账对象、金额和备注并准备治理提案。 / Fill in the multi-sign transfer target, amount and remarks and prepare the governance proposal.

import { signatureSecondsRemaining } from '../client/citizenQr';

import { sanitizeError } from "../client/tauri";
import { accountIdToCc58, ADDRESS_INPUT_PLACEHOLDER } from "../client/cc58";
import { CitizenSignaturePanel } from "../desktop/signing";
import { TransferProposalDialog, type TransferProposalStep } from "./TransferProposalDialog";
import { AddressScanModal } from "../desktop/scanner";
import { multisigTransferApi as api } from "./api";
import type { RoleSigner, VoteSignRequestResult } from "./types";
import scanIcon from "../../../assets/icons/scan.svg?url";
// 创建转账提案页面：表单 + QR 签名流程。 / Create a transfer proposal page: form + QR signature process.
import { useState, useRef, useEffect, useCallback } from 'react';

type Props = {
  cidNumber: string;
  fullName: string;
  title: string;
  sourceAccountLabel: string;
  institutionAccountId: string;
  roleSigners: RoleSigner[];
  onBack: () => void;
  onSuccess: () => void;
};

export function CreateMultisigTransferPage({
  cidNumber, fullName, title, sourceAccountLabel, institutionAccountId, roleSigners, onBack, onSuccess,
}: Props) {
  useTranslation();
  const [step, setStep] = useState<TransferProposalStep>('form');

  // 表单 / Form
  const [selectedSigner, setSelectedSigner] = useState<RoleSigner | null>(
    roleSigners.length === 1 ? roleSigners[0] : null
  );
  const [beneficiary, setBeneficiary] = useState('');
  const [paymentId, setPaymentId] = useState('');
  const confirmId = useRef('');
  const [amountYuan, setAmountYuan] = useState('');
  const [remark, setRemark] = useState('');
  const [formError, setFormError] = useState<string | null>(null);
  const [submitting, setSubmitting] = useState(false);
  const [showAddressScan, setShowAddressScan] = useState(false);

  // QR 签名 / QR signature
  const [requestJson, setRequestJson] = useState('');
  const [countdown, setCountdown] = useState(0);
  const [error, setError] = useState<string | null>(null);
  const [txHash, setTxHash] = useState<string | null>(null);

  // 用 ref 持有最新值，避免摄像头回调中的闭包过期 / Use ref to hold the latest value to avoid the expiration of the closure in the camera callback.
  const formValuesRef = useRef({ beneficiary: '', amountYuan: 0, remark: '' });
  const signRequestRef = useRef<VoteSignRequestResult | null>(null);
  const selectedSignerRef = useRef(selectedSigner);
  selectedSignerRef.current = selectedSigner;


  useEffect(() => {
    if (step !== 'qr' || !requestJson) return;
    if (countdown <= 0) {
      signRequestRef.current = null;
      setError('签名请求已过期，请重新操作');
      setStep('error');
      return;
    }
    const timer = setTimeout(() => setCountdown(signatureSecondsRemaining(requestJson)), 1000);
    return () => clearTimeout(timer);
  }, [step, countdown, requestJson]);

  const validateForm = (): string | null => {
    if (!selectedSigner) return '请选择账户管理员';
    if (paymentId.trim()) return /^(0|[1-9][0-9]{0,38})$/.test(paymentId.trim()) ? null : '转账请求编号无效';
    if (!beneficiary.trim()) return ADDRESS_INPUT_PLACEHOLDER;
    const amount = parseFloat(amountYuan.replace(/,/g, ''));
    if (isNaN(amount) || amount < 1.11) return '转账金额不能低于 1.11 元';
    const remarkBytes = new TextEncoder().encode(remark);
    if (remarkBytes.length > 256) return t("备注超过 256 字节（当前 {{v0}}）", {v0: remarkBytes.length});
    return null;
  };

  const handleSubmit = async () => {
    const err = validateForm();
    if (err) { setFormError(err); return; }
    setFormError(null);
    setSubmitting(true);

    try {
      const amount = parseFloat(amountYuan.replace(/,/g, ''));
      formValuesRef.current = { beneficiary: beneficiary.trim(), amountYuan: amount, remark };

      confirmId.current = paymentId.trim();
      const result = confirmId.current
        ? await api.buildMultisigConfirmation(selectedSigner!.accountId, cidNumber, confirmId.current)
        : await api.buildMultisigTransferRequest(
        selectedSigner!.accountId, cidNumber, selectedSigner!.roleCode,institutionAccountId,
        beneficiary.trim(), amount, remark,
      );

      signRequestRef.current = result;
      setRequestJson(result.requestJson);
      setCountdown(signatureSecondsRemaining(result.requestJson));
      setStep('qr');
    } catch (e) {
      setFormError(sanitizeError(e));
    } finally {
      setSubmitting(false);
    }
  };

  // 扫描结果处理（通过 ref 读取最新值） / Scanning result processing (read the latest value through ref)
  const handleScanResult = useCallback(async (responseText: string) => {
    const req = signRequestRef.current;
    if (!req) return;
    signRequestRef.current = null;
    const wallet = selectedSignerRef.current;
    if (!wallet) {
      setError('签名请求数据丢失，请重试');
      setStep('error');
      return;
    }
    setStep('submit');
    try {
      const { beneficiary: ben, amountYuan: amt, remark: rmk } = formValuesRef.current;
      const result = confirmId.current
        ? await api.submitMultisigConfirmation(req.requestId, wallet.accountId, req.expectedPayloadHash,
            cidNumber, confirmId.current, req.signNonce, req.signBlockNumber, responseText)
        : await api.submitMultisigTransfer(
        req.requestId, wallet.accountId, req.expectedPayloadHash,
        cidNumber, wallet.roleCode,institutionAccountId, ben, amt, rmk,
        req.signNonce, req.signBlockNumber, responseText,
      );
      setTxHash(result.txHash);
      setStep('done');
    } catch (e) {
      setError(sanitizeError(e));
      setStep('error');
    }
  }, [cidNumber, institutionAccountId]);

  return (
    <TransferProposalDialog
      title={t(title)}
      institutionName={fullName}
      step={step}
      generating={submitting}
      signDisabled={!selectedSigner || (!paymentId.trim() && (!beneficiary.trim() || !amountYuan))}
      onCancel={() => { signRequestRef.current = null; onBack(); }}
      onSign={handleSubmit}
      onComplete={onSuccess}
      onRetry={() => { setError(null); setStep('form'); }}
      scanner={showAddressScan && (
        <AddressScanModal
          onResult={({ cc58Address }) => {
            // 账户码只声明账户，不带金额与备注；两者一律由本端手工填写。 / The account code only declares the account, without the amount and notes; both are filled in manually by this terminal.
            setBeneficiary(cc58Address);
            setShowAddressScan(false);
          }}
          onClose={() => setShowAddressScan(false)}
        />
      )}
    >
      {step === 'form' && (
        <div className="create-proposal-form">
          {formError && <WindowNotice>{t(formError ?? '')}</WindowNotice>}

          <div className="wallet-form-field">
            <label htmlFor="transfer-signer">{t("发起岗位人员")}</label>
            <select id="transfer-signer"
              value={selectedSigner?selectedSigner.personCid+':'+selectedSigner.roleCode:''}
              onChange={(e) => {
                const w = roleSigners.find((w) => w.personCid+':'+w.roleCode === e.target.value);
                setSelectedSigner(w || null);
              }}
              disabled={roleSigners.length <= 1 || submitting}
            >
              {roleSigners.length === 0 && <option value="">{t("无已授权岗位")}</option>}
              {roleSigners.length === 1 ? (
                <option value={roleSigners[0].personCid+':'+roleSigners[0].roleCode}>{roleSigners[0].roleName} · {accountIdToCc58(roleSigners[0].accountId)}</option>
              ) : (
                <>
                  <option value="">{t("请选择…")}</option>
                  {roleSigners.map((w) => (
                    <option key={w.personCid+':'+w.roleCode} value={w.personCid+':'+w.roleCode}>{w.roleName} · {accountIdToCc58(w.accountId)}</option>
                  ))}
                </>
              )}
            </select>
          </div>

          <div className="wallet-form-field">
            <label htmlFor="transfer-payment-id">待签转账编号</label>
            <input id="transfer-payment-id" type="text" inputMode="numeric" value={paymentId}
              onChange={event => setPaymentId(event.target.value)} placeholder="留空时发起转账" />
          </div>

          <div className="wallet-form-field">
            <label htmlFor="transfer-source">{t("转出地址（")}{t(sourceAccountLabel ?? '')}）</label>
            <input id="transfer-source" type="text" value={accountIdToCc58(institutionAccountId)} readOnly />
          </div>


          <div className="wallet-form-field">
            <label htmlFor="transfer-recipient">{t("收款地址")}</label>
            <div className="address-input-row">
              <input id="transfer-recipient"
                type="text" value={beneficiary}
                onChange={(e) => setBeneficiary(e.target.value)}
                placeholder={t(ADDRESS_INPUT_PLACEHOLDER ?? '')}
                disabled={submitting}
              />
              <button type="button" className="scan-icon-btn" onClick={() => setShowAddressScan(true)} disabled={submitting} title={t("扫码填入")}>
                <span aria-hidden="true" style={{display:"inline-block",width:18,height:18,backgroundColor:"currentColor",maskImage:`url("${scanIcon}")`,WebkitMaskImage:`url("${scanIcon}")`,maskSize:"contain",WebkitMaskSize:"contain",maskRepeat:"no-repeat",WebkitMaskRepeat:"no-repeat"}} />
              </button>
            </div>
          </div>

          <div className="wallet-form-field">
            <label htmlFor="transfer-amount">{t("转账金额（元，最少 1.11）")}</label>
            <input id="transfer-amount"
              type="text" inputMode="decimal" value={formatAmount(amountYuan) ?? ""}
              onChange={(e) => {
                const v = e.target.value.replace(/[^0-9.,]/g, '');
                const clean = v.replace(/,/g, '');
                const dot = clean.indexOf('.');
                const int = dot >= 0 ? clean.slice(0, dot) : clean;
                const dec = dot >= 0 ? clean.slice(dot) : '';
                setAmountYuan(int.replace(/\B(?=(\d{3})+(?!\d))/g, ',') + dec);
              }}
              placeholder="0.00"
              disabled={submitting}
            />
          </div>

          <div className="wallet-form-field">
            <label htmlFor="transfer-remark">{t("转账备注（选填）")}</label>
            <textarea id="transfer-remark" className="institution-transfer-remark"
              value={remark}
              onChange={(e) => setRemark(e.target.value)}
              placeholder={t("输入备注收1.00元备注手续费。")} disabled={submitting}
            />
          </div>
        </div>
      )}

      {step === 'qr' && (
        <div className="vote-signing-body">
          <CitizenSignaturePanel
            qrValue={requestJson}
            countdownSeconds={countdown}
            onScan={handleScanResult}
            onScanError={(e) => {
              if (!signRequestRef.current) return;
              signRequestRef.current = null;
              setError(e);
              setStep('error');
            }}
          />
        </div>
      )}

      {step === 'submit' && (
        <div className="vote-signing-body"><p className="qr-instruction">{t("正在提交付款签名…")}</p></div>
      )}

      {step === 'done' && (
        <div className="vote-signing-body">
          <div className="vote-success">
            <WindowNotice tone="success">{t("付款请求已提交，请在链上中国机构资金页面继续签署")}</WindowNotice>
            {txHash && <code className="tx-hash">{t("交易哈希: ")}{txHash}</code>}
          </div>
        </div>
      )}

      {step === 'error' && (
        <div className="vote-signing-body">
          <WindowNotice>{t(error ?? '')}</WindowNotice>
        </div>
      )}
    </TransferProposalDialog>
  );
}
