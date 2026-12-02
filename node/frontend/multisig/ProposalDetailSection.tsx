import {t} from 'i18next';
import {useTranslation} from 'react-i18next';
// 展示多签转账提案的资金账户、收款及金额详情。 / Display the details of the fund account, collection and amount of the multi-sign transfer proposal.

import type { ReactNode } from "react";
import { formatBalance } from "../client/format";
import { accountIdToCc58 } from "../client/cc58";
import type { MultisigTransferProposalDetails } from "./types";

type TransferDetailCardProps = {
  heading: ReactNode;
  fundingAccountId: string;
  amountFen: string;
  beneficiaryAccountId?: string;
  remark?: string;
  proposerAccountId?: string;
};

function TransferDetailCard({
  heading, fundingAccountId, amountFen, beneficiaryAccountId, remark, proposerAccountId,
}: TransferDetailCardProps) {
  useTranslation();
  return (
    <section className="institution-info-section proposal-transfer-card">
      <header className="proposal-transfer-card-heading">
        {heading}
        <p className="proposal-transfer-amount">
          <span className="proposal-transfer-label">{t("转账金额")}</span>
          <strong>{formatBalance(amountFen)}</strong>
        </p>
      </header>
      <div className="proposal-transfer-route">
        <div className="proposal-transfer-field proposal-transfer-source">
          <span className="proposal-transfer-label">{t("转出账户")}</span>
          <code className="proposal-transfer-value">{accountIdToCc58(fundingAccountId)}</code>
        </div>
        <div className="proposal-transfer-field proposal-transfer-destination">
          <span className="proposal-transfer-label">{t("收款账户")}</span>
          {beneficiaryAccountId
            ? <code className="proposal-transfer-value">{accountIdToCc58(beneficiaryAccountId)}</code>
            : <span className="proposal-transfer-value">{t("本机构主账户")}</span>}
        </div>
        {remark != null && (
          <div className="proposal-transfer-field proposal-transfer-remark">
            <span className="proposal-transfer-label">{t("备注")}</span>
            <span className="proposal-transfer-value">{remark || '—'}</span>
          </div>
        )}
        {proposerAccountId && (
          <div className="proposal-transfer-field proposal-transfer-proposer">
            <span className="proposal-transfer-label">{t("发起人")}</span>
            <code className="proposal-transfer-value">{accountIdToCc58(proposerAccountId)}</code>
          </div>
        )}
      </div>
    </section>
  );
}

// 多签转账详情展示归 multisig 模块维护，治理详情页只负责挂载。 / The multi-sign transfer details are displayed under the maintenance of the multisig module, and the governance details page is only responsible for mounting.
export function MultisigTransferProposalDetailSection({ info, heading }: { info: MultisigTransferProposalDetails; heading: ReactNode }) {

  const { transferDetail, safetyFundDetail, sweepDetail } = info;

  return (
    <>
      {transferDetail && (
        <TransferDetailCard
          heading={heading}
          fundingAccountId={transferDetail.fundingAccountId}
          amountFen={transferDetail.amountFen}
          beneficiaryAccountId={transferDetail.beneficiaryAccountId}
          remark={transferDetail.remark}
          proposerAccountId={transferDetail.proposerAccountId}
        />
      )}
      {safetyFundDetail && (
        <TransferDetailCard
          heading={heading}
          fundingAccountId={safetyFundDetail.institutionAccountId}
          amountFen={safetyFundDetail.amountFen}
          beneficiaryAccountId={safetyFundDetail.beneficiaryAccountId}
          remark={safetyFundDetail.remark}
        />
      )}
      {sweepDetail && (
        <TransferDetailCard
          heading={heading}
          fundingAccountId={sweepDetail.institutionAccountId}
          amountFen={sweepDetail.amountFen}
        />
      )}
    </>
  );
}
