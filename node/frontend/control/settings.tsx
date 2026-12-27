import {WindowNotice} from '../desktop/help';
import {t} from 'i18next';
import {useTranslation} from 'react-i18next';
// 组合节点模式、密钥、奖励账户和设备认证等设置区块。 / Combination node mode, key, reward account and device authentication and other setting blocks.

import { rolesApi } from "../institution/roles";
import { MetricHelp } from "../desktop/help";
import { homeNodeApi, settingsApi, type ModuleAutostart } from "./api";
import { RewardAccountSection } from "./rewards";
import { NodeModeSection } from "./mode";
import { NodeKeySection } from "./keys";
import { hasDesktopUpdate } from "./update";
import type { ChainStatus, BootnodeKey, DesktopUpdateInfo, NodeModeState, RewardAccount } from "./types";
import { useCallback, useEffect, useRef, useState } from 'react';

type SettingsSectionProps = {
  desktopUpdateInfo: DesktopUpdateInfo;
  onUpdateDesktop: () => Promise<void>;
};

const PROTOCOL_HELP = [
  '公民协议是公民链的统一运行时协议，即链上Runtime WASM，是公民链的运行核心。',
  '公民协议的版本升级由国家储委会或任意省储委会管理员发起联合投票提案进行升级。',
  '协议升级提案通过的则全链热升级为统一运行时协议，提案否决的则运行原版协议。',
  '公民协议升级后的版本与宪法守卫和节点守卫冲突的，节点可拒绝新版协议并形成硬分叉。',
  '节点程序的宪法守卫和节点守卫是公民链节点拒绝非法协议的防火墙，新版公民协议必须遵守宪法守卫和节点守卫。',
];

const publicModules = ['citizenchain', 'citizenpay', 'courtyard', 'registry', 'legislation', 'judicial'];
const reserveModules = ['nrc', 'prc', 'prb', 'offbank'];
const reserveShortNames = new Map([
  ['国家储委会', '国储会'],
  ['省储委会', '省储会'],
  ['國家儲委會', '國儲會'],
  ['省儲委會', '省儲會'],
]);

function AutostartSettings() {
  const [open, setOpen] = useState(false);
  const [options, setOptions] = useState<ModuleAutostart[]>([]);
  const [saving, setSaving] = useState<string[]>([]);
  const settingsButton = useRef<HTMLButtonElement>(null);
  const dialog = useRef<HTMLDivElement>(null);

  useEffect(() => {
    if (!open) return;
    dialog.current?.focus();
    let active = true;
    settingsApi.moduleAutostart().then(items => {
      if (active) setOptions(items);
    }).catch(error => {
      console.error('读取默认启动模块失败', error);
    });
    return () => { active = false; };
  }, [open]);

  function close() {
    setOpen(false);
    settingsButton.current?.focus();
  }

  async function update(id: string, enabled: boolean) {
    setSaving(items => [...items, id]);
    try {
      await settingsApi.setModuleAutostart(id, enabled);
      setOptions(items => items.map(item => item.id === id ? { ...item, enabled } : item));
    } catch (error) {
      console.error('保存默认启动模块失败', id, error);
      try {
        const actual = (await settingsApi.moduleAutostart()).find(item => item.id === id);
        if (actual) setOptions(items => items.map(item => item.id === id ? actual : item));
      } catch (readError) {
        console.error('读取默认启动模块失败', readError);
      }
    } finally {
      setSaving(items => items.filter(item => item !== id));
    }
  }

  function checkbox(item: ModuleAutostart) {
    const title = t(item.id === 'offbank' ? '清算行' : item.name);
    return <label key={item.id}>
      <input type="checkbox" checked={item.enabled} disabled={item.fixed || saving.includes(item.id)}
        onChange={event => { void update(item.id, event.currentTarget.checked); }} />
      <span>{reserveShortNames.get(title) ?? title}</span>
    </label>;
  }

  return <>
    <section className="section settings-autostart">
      <span>{t("默认启动")}</span>
      <button ref={settingsButton} type="button" onClick={() => setOpen(true)}>{t("设置")}</button>
    </section>
    {open && <div className="settings-confirm-mask" onClick={close}>
      <div ref={dialog} tabIndex={-1} className="settings-confirm settings-autostart-dialog" role="dialog" aria-modal="true"
        aria-labelledby="autostart-title" onClick={event => event.stopPropagation()}
        onKeyDown={event => { if (event.key === 'Escape') close(); }}>
        <div className="settings-autostart-header">
          <h3 id="autostart-title">{t("设置默认启动模块")}</h3>
        </div>
        <div className="settings-autostart-columns">
          <div>{options.filter(item => !publicModules.includes(item.id) && !reserveModules.includes(item.id)).map(checkbox)}</div>
          <div>{reserveModules.flatMap(id => options.filter(item => item.id === id).map(checkbox))}</div>
          <div>{publicModules.flatMap(id => options.filter(item => item.id === id).map(checkbox))}</div>
        </div>
      </div>
    </div>}
  </>;
}

export function SettingsSection({
  desktopUpdateInfo,
  onUpdateDesktop,
}: SettingsSectionProps) {
  useTranslation();
  const [nodeMode, setNodeMode] = useState<NodeModeState | null>(null);
  const [rewardAccount, setRewardAccount] = useState<RewardAccount>({
    accountId: null,
  });
  const [nodeKey, setNodeKey] = useState<BootnodeKey>({
    nodeKey: null,
    peerId: null,
    shortName: null,
  });
  const [chainStatus, setChainStatus] = useState<ChainStatus | null>(null);
  const [hasAccess, setHasAccess] = useState(false);

  const loadSettings = useCallback(async () => {
    const [m, w, k, c, a] = await Promise.allSettled([
      settingsApi.getNodeMode(),
      settingsApi.getRewardAccount(),
      settingsApi.getBootnodeKey(),
      homeNodeApi.getChainStatus(),
      rolesApi.hasRoleAccess(),
    ]);
    if (m.status === 'fulfilled') setNodeMode(m.value);
    if (w.status === 'fulfilled') setRewardAccount(w.value);
    if (k.status === 'fulfilled') setNodeKey(k.value);
    if (c.status === 'fulfilled') setChainStatus(c.value);
    setHasAccess(a.status==='fulfilled'&&a.value);
  }, []);

  useEffect(() => {
    void loadSettings().catch(() => undefined);
  }, [loadSettings]);

  return (
    <>
      <NodeModeSection nodeMode={nodeMode} onUpdated={setNodeMode} />
      <AutostartSettings />
      <RewardAccountSection
        rewardAccount={rewardAccount}
        onUpdated={setRewardAccount}
      />
      <NodeKeySection
        canManage={hasAccess}
        nodeKey={nodeKey}
        onUpdated={setNodeKey}
        onApplied={() => {
          void loadSettings();
        }}
      />
      {chainStatus && (
        <div className="settings-version-section">
          <div className="settings-version-row">
            <span className="settings-version-label">{t("节点程序版本")}</span>
            <span className="settings-version-value-wrap">
              {['downloading', 'ready', 'installing'].includes(desktopUpdateInfo.status) && (
                <span className="settings-download-progress">
                  <progress aria-label={t("新版下载进度")} max={desktopUpdateInfo.total || 1}
                    value={desktopUpdateInfo.downloaded || 0} />
                  <span>{desktopUpdateInfo.total
                    ? `${Math.floor((desktopUpdateInfo.downloaded || 0) * 100 / desktopUpdateInfo.total)}%` : '0%'}</span>
                </span>
              )}
              {hasDesktopUpdate(desktopUpdateInfo) ? (
                <button type="button" className="settings-update-button"
                  disabled={desktopUpdateInfo.status === 'downloading' || desktopUpdateInfo.status === 'installing'}
                  title={desktopUpdateInfo.latestVersion ? t("更新到 {{v0}}", {v0: desktopUpdateInfo.latestVersion}) : undefined}
                  onClick={() => { void onUpdateDesktop(); }}>
                  {desktopUpdateInfo.status === 'downloading' ? t("下载中")
                    : desktopUpdateInfo.status === 'installing' ? t("安装中")
                    : desktopUpdateInfo.status === 'error' ? t("重试下载") : t("安装更新")}
                </button>
              ) : null}
              <span className="settings-version-value">v{chainStatus.nodeVersion}</span>
            </span>
          </div>
          {desktopUpdateInfo.status === 'ready' && <p>{t("下载完成，点击安装更新后将退出当前程序，安装并启动新版。")}</p>}
          {/* 自动检查更新失败时静默，已取得新版后的下载、安装错误仍保留反馈。 / The automatic check is silent when the update fails, and the feedback is still retained for download and installation errors after obtaining the new version. */}
          {desktopUpdateInfo.error && desktopUpdateInfo.latestVersion ? <WindowNotice>{t(desktopUpdateInfo.error)}</WindowNotice> : null}
          <div className="settings-version-row">
            <div className="settings-version-label metric-label-with-help">
              <span>{t("公民协议版本")}</span>
              <MetricHelp title={t("公民协议说明")} items={PROTOCOL_HELP} />
            </div>
            <span className="settings-version-value">
              {chainStatus.specVersion != null ? `Runtime ${chainStatus.specVersion}` : t("节点未运行")}
            </span>
          </div>
          <div className="settings-version-row">
            <span className="settings-version-label">{t("交易签名版本")}</span>
            <span className="settings-version-value">
              {chainStatus.transactionVersion ?? t("未取得链上版本")}
            </span>
          </div>
        </div>
      )}
    </>
  );
}
