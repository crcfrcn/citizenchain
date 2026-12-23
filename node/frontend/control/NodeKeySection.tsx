import {WindowNotice} from '../desktop/MetricHelp';
import {t} from 'i18next';
import {useTranslation} from 'react-i18next';
// 始终展示本机节点配置状态，按有效岗位授权和设备密码管理密钥导入。 / Always display the configuration status of the local node and import it according to the valid job authorization and device password management key.

import { sanitizeError } from "../client/tauri";
import { settingsApi as api } from "./api";
import type { BootnodeKey } from "./types";
import { useEffect, useRef, useState } from 'react';

type Props = {
  canManage: boolean;
  nodeKey: BootnodeKey;
  onUpdated: (next: BootnodeKey) => void;
  onApplied: () => void;
};

type KeyAction = 'bootnode' | 'grandpa' | 'onstate';
type HostKeyStatus = { configured: boolean | null; error?: string };
// 仅保留公开的配置状态，切换 tab 时先显示上次结果；不缓存任何密钥材料。 / Only keep the public configuration state, and display the last result first when switching tab; do not cache any key material.
let lastHostKeyConfigured: boolean | null = null;
const HOST_KEY_PLACEHOLDER = '请输入链上中国主机HTTPS密钥';

export function NodeKeySection({ canManage, nodeKey, onUpdated, onApplied }: Props) {
  useTranslation();
  const [input, setInput] = useState('');
  const [grandpaInput, setGrandpaInput] = useState('');
  const [hostKeyInput, setHostKeyInput] = useState('');
  const [grandpaConfigured, setGrandpaConfigured] = useState<boolean | null>(null);
  const [hostKeyStatus, setHostKeyStatus] = useState<HostKeyStatus>(() => ({ configured: lastHostKeyConfigured }));
  const hostKeyUploaded = useRef(false);
  const [unlockPassword, setUnlockPassword] = useState('');
  const [pendingAction, setPendingAction] = useState<KeyAction | null>(null);
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState<string | null>(null);

  // 配置状态始终可见；授权失效时立即清除输入与待确认密码，不保留可提交草稿。 / The configuration status is always visible; when the authorization fails, the input and the password to be confirmed will be cleared immediately, and the draft can be submitted without reservation.
  useEffect(() => {
    if (canManage) return;
    setInput('');setGrandpaInput('');setHostKeyInput('');
    setUnlockPassword('');setPendingAction(null);setError(null);
  }, [canManage]);

  useEffect(() => {
    // 保持原有授权后的读取边界，未核验的配置不能显示为“未设置”。 / Maintain the read boundary after the original authorization, and the unverificationd configuration cannot be displayed as "not set".
    if (!canManage) return;
    hostKeyUploaded.current = false;
    let cancelled = false;
    void api.getGrandpaKey().then((key) => {
      if (!cancelled) setGrandpaConfigured(Boolean(key.shortName));
    }).catch(() => undefined);
    void api.getOnStateHostKeyStatus().then((configured) => {
      if (!cancelled && !hostKeyUploaded.current) {
        lastHostKeyConfigured = configured;
        setHostKeyStatus({ configured });
      }
    }).catch((error) => {
      if (!cancelled && !hostKeyUploaded.current) {
        setHostKeyStatus((current) => ({ ...current, error: sanitizeError(error) }));
      }
    });
    return () => { cancelled = true; };
  }, [canManage]);

  function requestUpload(action: KeyAction, value: string, emptyMessage: string) {
    if (!canManage) return;
    if (!value.trim()) {
      setError(emptyMessage);
      return;
    }
    setError(null);
    setUnlockPassword('');
    setPendingAction(action);
  }

  function closePasswordModal() {
    if (saving) return;
    setPendingAction(null);
    setUnlockPassword('');
    setError(null);
  }

  async function uploadKey() {
    if (!canManage || pendingAction === null) return;
    const password = unlockPassword.trim();
    if (!password) {
      setError('请输入设备开机密码');
      return;
    }
    setSaving(true);
    setError(null);
    try {
      switch (pendingAction) {
        case 'bootnode': {
          const next = await api.setBootnodeKey(input.trim(), password);
          onUpdated(next);
          onApplied();
          setInput('');
          break;
        }
        case 'grandpa': {
          const next = await api.setGrandpaKey(grandpaInput.trim(), password);
          setGrandpaConfigured(Boolean(next.shortName));
          onApplied();
          setGrandpaInput('');
          break;
        }
        case 'onstate': {
          await api.setOnStateHostKey(hostKeyInput.trim(), password);
          hostKeyUploaded.current = true;
          lastHostKeyConfigured = true;
          setHostKeyStatus({ configured: true });
          setHostKeyInput('');
          break;
        }
      }
      setPendingAction(null);
    } catch (error) {
      setError(sanitizeError(error));
    } finally {
      setUnlockPassword('');
      setSaving(false);
    }
  }

  return (
    <section className="section settings-nodekey-section">
      <div className="settings-credential-row">
        <div className="settings-credential-label">
          <h2>{t("引导节点")}</h2>
          <span className="settings-credential-state">{nodeKey.peerId ? t("已设置") : t("未设置")}</span>
        </div>
        <input
          value={input}
          onChange={(e) => setInput(e.target.value)}
          placeholder={t("请输入引导节点私钥（Ed25519 十六进制）")}
          type="password"
          disabled={saving || !canManage}
        />
        <button
          className="settings-credential-action"
          disabled={saving || !canManage}
          onClick={() => requestUpload('bootnode', input, '请输入引导节点私钥')}
        >
          {saving && pendingAction === 'bootnode' ? t("绑定中...") : t("绑定身份")}
        </button>
      </div>
      <div className="settings-credential-row">
        <div className="settings-credential-label">
          <h2>{t("最终性节点")}</h2>
          <span className="settings-credential-state">{grandpaConfigured === null ? t("未核验") : grandpaConfigured ? t("已设置") : t("未设置")}</span>
        </div>
        <input
          value={grandpaInput}
          onChange={(e) => setGrandpaInput(e.target.value)}
          placeholder={t("请输入最终性节点私钥")}
          type="password"
          disabled={saving || !canManage}
        />
        <button
          className="settings-credential-action"
          disabled={saving || !canManage}
          onClick={() => requestUpload('grandpa', grandpaInput, '请输入最终性节点私钥')}
        >
          {saving && pendingAction === 'grandpa' ? t("上传中...") : t("上传私钥")}
        </button>
      </div>
      <div className="settings-credential-row">
        <div className="settings-credential-label">
          <h2>{t("链上中国主机")}</h2>
          <span className="settings-credential-state">
            {hostKeyStatus.configured === null ? t("未核验") : hostKeyStatus.configured ? t("已设置") : t("未设置")}
          </span>
        </div>
        <input
          value={hostKeyInput}
          onChange={(e) => setHostKeyInput(e.target.value)}
          onPaste={(e) => {
            const pasted = e.clipboardData.getData('text');
            if (/[\r\n]/.test(pasted)) {
              // 单行密码框会丢弃换行，直接保留剪贴板中的多行 PEM。 / The single-line password box will discard the line change and directly retain the multi-line PEM in the clipboard.
              e.preventDefault();
              setHostKeyInput(pasted);
            }
          }}
          placeholder={t(HOST_KEY_PLACEHOLDER ?? '')}
          type="password"
          autoComplete="off"
          spellCheck={false}
          disabled={saving || !canManage}
        />
        <button
          className="settings-credential-action"
          aria-label={t("上传链上中国主机私钥")}
          disabled={saving || !canManage}
          onClick={() => requestUpload('onstate', hostKeyInput, HOST_KEY_PLACEHOLDER)}
        >
          {saving && pendingAction === 'onstate' ? t("上传中...") : t("上传私钥")}
        </button>
      </div>
      {hostKeyStatus.error && <WindowNotice>{t(hostKeyStatus.error)}</WindowNotice>}
      {!pendingAction && error && <WindowNotice>{t(error ?? '')}</WindowNotice>}

      {pendingAction && (
        <div className="unlock-modal-mask" onClick={closePasswordModal}>
          <div className="unlock-modal" onClick={(e) => e.stopPropagation()}>
            <h3>{t("设备密码验证")}</h3>
            <input
              className="unlock-password-input"
              type="password"
              value={unlockPassword}
              onChange={(e) => setUnlockPassword(e.target.value)}
              placeholder={t("请输入设备开机密码")}
              disabled={saving || !canManage}
            />
            {error && <WindowNotice>{t(error ?? '')}</WindowNotice>}
            <div className="unlock-modal-actions">
              <button onClick={closePasswordModal} disabled={saving || !canManage}>{t("取消")}</button>
              <button onClick={uploadKey} disabled={saving || !canManage}>
                {saving ? t("验证中...") : t("确认")}
              </button>
            </div>
          </div>
        </div>
      )}
    </section>
  );
}
