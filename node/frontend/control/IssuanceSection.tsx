import {t} from 'i18next';
import {useTranslation} from 'react-i18next';
// 展示公民币发行及相关金额指标。 / Display the issuance of citizen coins and related amount indicators.

import { formatAmount } from "../client/format";
import { MetricHelp } from "../desktop/MetricHelp";
import type { TotalIssuance, TotalStake, TotalFrozen } from "./types";


type Props = {
  issuance: TotalIssuance;
  stake: TotalStake;
  frozen: TotalFrozen;
};

export function IssuanceSection({ issuance, stake, frozen }: Props) {
  useTranslation();
  return (
    <section className="section home-summary-section mining-section">
      <h2>{t("发行")}</h2>
      <div className="issuance-stack-grid">
        <div className="metric-card">
          <div className="metric-label metric-label-with-help">
            <span>{t("全链发行总额")}</span>
            <MetricHelp title={t("全链发行总额说明")} dialogClassName="home-metric-help-dialog" items={[
              t("显示截至最新已最终性确认区块的链上现有公民币的发行总量。"),
              t("总额包含 43 个省储行的永久质押金额。新增发行会增加总额，销毁会减少总额。"),
              t("新增发行统一由公民协议「即公民链的Runtime」的发行模组执行。"),
              t("销毁统一由公民协议「即公民链的Runtime」的决议销毁模块执行。"),
              t("在国家储委会、省储委会、省储行之间通过联合投票决议发行，各机构内部投票决议销毁。"),
              t("决议发行必须经联合投票105票全票通过发行，非全票的则进入联合公投，联合公投需超过50%的可投票公民的投票赞成。"),
            ]} />
          </div>
          <div className="metric-value">
            {issuance.totalIssuance ? (
              <>
                {formatAmount(issuance.totalIssuance)}{t("元")}<span className="metric-value-currency">{t("（公民币）")}</span>
              </>
            ) : (
              '-'
            )}
          </div>
        </div>
        <div className="metric-card">
          <div className="metric-label metric-label-with-help">
            <span>{t("永久质押金额")}</span>
            <MetricHelp title={t("永久质押金额说明")} dialogClassName="home-metric-help-dialog" items={[
              t("显示 43 个创世成立的省储行永久质押账户中的余额合计。"),
              t("这笔资金在公民链创世时发行，分别存入各省储行的永久质押地址，不可转出。"),
              t("各省储行的永久质押地址可接收公民币，并由公民协议和节点守卫同时限制转出。"),
              t("各省储行作为权益节点，其永久质押的公民币为权益节点合法性的依据。"),
              t("省储行永久质押金额按创世本金计息，前100年，第1年按1%的年利率支付质押利息，此后年利率每年线性减少0.01个百分点；利息由质押利息模块发行并汇入省储行主账户。"),
            ]} />
          </div>
          <div className="metric-value">
            {stake.totalStake ? (
              <>
                {formatAmount(stake.totalStake)}{t("元")}<span className="metric-value-currency">{t("（公民币）")}</span>
              </>
            ) : (
              '-'
            )}
          </div>
        </div>
        <div className="metric-card">
          <div className="metric-label metric-label-with-help">
            <span>{t("临时冻结金额")}</span>
            <MetricHelp title={t("全链冻结金额说明")} dialogClassName="home-metric-help-dialog" items={[
              t("所有市注册局的「主账户」达标前只进不出，达标前冻结市注册局主账户。"),
              <>
                {t("市注册局达标规则如下：")}<table aria-label={t("市注册局达标规则")}>
                  <thead><tr><th scope="col">{t("全国达标顺序")}</th><th scope="col">{t("该市注册局累计注册公民数")}</th></tr></thead>
                  <tbody>
                    <tr><td>{t("第 1～100 个")}</td><td>{t("≥ 1,001 人")}</td></tr>
                    <tr><td>{t("第 101～1,000 个")}</td><td>{t("≥ 10,001 人")}</td></tr>
                    <tr><td>{t("第 1,001 个起")}</td><td>{t("≥ 100,001 人")}</td></tr>
                  </tbody>
                </table>
              </>,
              t("市注册局的注册公民人数达标后，主账户冻结资金自动解冻。"),
            ]} />
          </div>
          <div className="metric-value">
            {frozen.totalFrozen != null ? (
              <>
                {formatAmount(frozen.totalFrozen)}{t("元")}<span className="metric-value-currency">{t("（公民币）")}</span>
              </>
            ) : '-'}
          </div>
        </div>
      </div>
    </section>
  );
}
