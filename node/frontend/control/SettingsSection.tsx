import {t} from 'i18next';
import {useTranslation} from 'react-i18next';
// 组合节点模式、密钥、奖励账户和设备认证等设置区块。 / Combination node mode, key, reward account and device authentication and other setting blocks.

import { rolesApi } from "../institution/roles";
import { MetricHelp } from "../desktop/MetricHelp";
import { homeNodeApi, settingsApi } from "./api";
import { RewardAccountSection } from "./RewardAccountSection";
import { NodeModeSection } from "./NodeModeSection";
import { NodeKeySection } from "./NodeKeySection";
import { hasDesktopUpdate } from "./updateIndicator";
import type { ChainStatus, BootnodeKey, DesktopUpdateInfo, NodeModeState, RewardAccount } from "./types";
import { useCallback, useEffect, useState } from 'react';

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
          {desktopUpdateInfo.error && desktopUpdateInfo.latestVersion ? <p role="alert">{t(desktopUpdateInfo.error)}</p> : null}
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
