import {WindowNotice} from '../desktop/MetricHelp';
import {t} from 'i18next';
import {useTranslation} from 'react-i18next';
// 展示节点模式选项并保存允许的运行模式。 / Display the node mode options and save the allowed running mode.

import { sanitizeError } from "../client/tauri";
import { settingsApi as api } from "./api";
import type { NodeMode, NodeModeState } from "./types";
import { useMemo, useState } from 'react';

type Props = {
  nodeMode: NodeModeState | null;
  onUpdated: (next: NodeModeState) => void;
};

export function NodeModeSection({ nodeMode, onUpdated }: Props) {
  useTranslation();
  const [savingMode, setSavingMode] = useState<NodeMode | null>(null);
  const [error, setError] = useState<string | null>(null);

  const effectiveModeLabel = useMemo(() => {
    if (!nodeMode) return '读取中';
    if (!nodeMode.effectiveMode) return '未运行';
    return (
      nodeMode.options.find((option) => option.mode === nodeMode.effectiveMode)?.label ??
      '归档全节点'
    );
  }, [nodeMode]);

  const selectedMode = nodeMode?.selectedMode ?? 'canon';

  const selectMode = async (mode: NodeMode) => {
    if (!nodeMode || mode === nodeMode.selectedMode) return;
    setSavingMode(mode);
    setError(null);
    try {
      const next = await api.setNodeMode(mode);
      onUpdated(next);
    } catch (e) {
      setError(sanitizeError(e));
    } finally {
      setSavingMode(null);
    }
  };

  return (
    <section className="section settings-node-mode-section">
      <div className="node-mode-panel">
        <div className="node-mode-header">
          <h2>{t("全节点模式")}</h2>
          <span className="node-mode-effective">{t("当前运行：")}{t(effectiveModeLabel ?? '')}</span>
        </div>
        {nodeMode ? (
          <div className="node-mode-options" role="group" aria-label={t("全节点模式")}>
            {nodeMode.options.map((option) => {
              const selected = option.mode === selectedMode;
              const classes = [
                'node-mode-option',
                selected ? 'node-mode-option-selected' : '',
                option.implementationStatus === 'pending' ? 'node-mode-option-pending' : '',
              ]
                .filter(Boolean)
                .join(' ');

              // 这里仅选择链数据模式；聊天投递不再由区块链节点承载。 / Only the chain data mode is selected here; chat delivery is no longer carried by the blockchain node.
              return (
                <button
                  key={option.mode}
                  type="button"
                  className={classes}
                  aria-pressed={selected}
                  disabled={savingMode !== null || !option.enabled}
                  onClick={() => {
                    void selectMode(option.mode);
                  }}
                >
                  <span className="node-mode-option-title">
                    <span className="node-mode-option-label">{t(option.label)}</span>
                  </span>
                  <span className="node-mode-option-description">{t(option.description)}</span>
                </button>
              );
            })}
          </div>
        ) : (
          <p className="section-inline-hint">{t("正在读取全节点模式...")}</p>
        )}
        {error ? <WindowNotice>{t(error ?? '')}</WindowNotice> : null}
        {nodeMode && nodeMode.selectedMode !== nodeMode.effectiveMode ? <WindowNotice tone="info">{t('已保存，重启节点后生效。')}</WindowNotice> : null}
      </div>
    </section>
  );
}
