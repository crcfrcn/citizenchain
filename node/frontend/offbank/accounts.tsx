import {t} from 'i18next';
import {useTranslation} from 'react-i18next';
// 展示机构其他账户及其公开余额资料。 / Display other accounts of the institution and their public balance information.

import { IdentityCidText } from '../client/cid';
import { accountIdToCc58 } from "../client/cc58";
import { formatBalance } from "../client/format";
import type { AccountWithBalance } from "../institution/types";


type Props = {
  cidNumber: string;
  otherAccounts: AccountWithBalance[];
  onBack: () => void;
};

export function OtherAccountsListPage({ cidNumber, otherAccounts, onBack }: Props) {
  useTranslation();
  return (
    <>
      <button className="back-button" onClick={onBack}>{t("← 返回")}</button>
      <div className="institution-list-header">
        <h2>{t("其他账户列表（")}{otherAccounts.length} {t("个）")}</h2>
        <code className="institution-card-address"><IdentityCidText value={cidNumber} /></code>
      </div>

      {otherAccounts.length === 0 ? (
        <p className="no-data">{t("该机构没有其他账户(仅主账户 + 公民付账户)")}</p>
      ) : (
        <div className="institution-row-grid">
          {otherAccounts.map((acc) => (
            <div key={acc.accountId} className="metric-card institution-row-card">
              <div>
                <strong>{acc.accountName}</strong>
                {acc.accountKind !== 'named' && (
                  <span className="status-badge status-registered" style={{ marginLeft: 8 }}>
                    {t("协议账户")}</span>
                )}
              </div>
              <code className="institution-card-address">{accountIdToCc58(acc.accountId)}</code>
              <span className="muted">{t("余额:")}{formatBalance(acc.balanceFen)}</span>
            </div>
          ))}
        </div>
      )}
    </>
  );
}
