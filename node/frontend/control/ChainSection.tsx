import {t} from 'i18next';
import {useTranslation} from 'react-i18next';
// 展示本机链状态及版本和高度信息。 / Display the status, version and height information of this machine chain.

import { MetricHelp } from "../desktop/MetricHelp";
import type { ChainStatus } from "./types";


type Props = {
  chain: ChainStatus;
  nodeRunning: boolean;
};

export function ChainSection({ chain, nodeRunning }: Props) {
  useTranslation();
  const status = (() => {
    if (!nodeRunning) return '暂停同步';
    if (chain.syncing === true) return '同步中';
    if (chain.syncing === false) {
      if (chain.blockHeight != null && chain.finalizedHeight != null) {
        return chain.blockHeight - chain.finalizedHeight <= 1 ? '已同步' : '同步中';
      }
      return '已同步';
    }
    if (chain.blockHeight != null && chain.finalizedHeight != null) {
      return chain.blockHeight - chain.finalizedHeight <= 1 ? '已同步' : '同步中';
    }
    return '同步中';
  })();

  return (
    <section className="section home-summary-section">
      <h2 className="metric-label-with-help">
        <span>{t("区块")}</span>
        <span className="metric-label">
          <MetricHelp title={t("公民链说明")} dialogClassName="home-metric-help-dialog chain-help-dialog" items={[
            t("公民链采用PoW工作量证明共识出块+GRANDPA最终性验证区块。"),
            t("公民链采用动态难度的PoW工作量证明共识，出块时间设计为预计6分钟。"),
            t("公民链采用安全优先的链上交易+效率优先的链下交易双层交易模式设计。"),
            t("链上由PoW+GRANDPA混合共识保证安全，链下由注册局注册的清算行节点保证效率。"),
            t("公民链由「公民协议、节点程序、链上中国」三大部分组成，公民协议即公民链Runtime运行时协议。"),
            t("公民链节点程序和公民协议均拒绝空块上链，没有交易的空块将被抛弃。"),
            t("最终性投票由44个权威节点按严格超过 2/3 的投票固化形成最终区块。"),
          ]} />
        </span>
      </h2>
      <p className="home-chain-detail-row"><span>{t("当前高度:")}</span><span>{chain.blockHeight ?? '-'}</span></p>
      <p className="home-chain-detail-row"><span>{t("最终高度:")}</span><span>{chain.finalizedHeight ?? '-'}</span></p>
    </section>
  );
}
