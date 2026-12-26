import {t} from 'i18next';
import {useTranslation} from 'react-i18next';
// 展示节点身份及所属机构资料。 / Display the identity of the node and the information of the affiliated institution.

import type { NodeIdentity } from "./types";


type Props = {
  identity: NodeIdentity;
  minerAddress: string | null;
};

export function IdentitySection({ identity, minerAddress }: Props) {
  useTranslation();
  return (
    <section className="section home-summary-section">
      <h2>{t("节点")}</h2>
      <dl className="identity-details">
        <div className="identity-detail-row">
          <dt className="identity-detail-key">{t("节点角色:")}</dt>
          <dd className="identity-detail-value">{identity.role ?? t("全节点")}</dd>
        </div>
        <div className="identity-detail-row">
          <dt className="identity-detail-key">{t("矿工账户:")}</dt>
          <dd className="identity-detail-value identity-detail-code">{minerAddress || '-'}</dd>
        </div>
        <div className="identity-detail-row">
          <dt className="identity-detail-key">{t("节点地址:")}</dt>
          <dd className="identity-detail-value identity-detail-code identity-detail-node-address">
            {identity.peerId ? `/p2p/${identity.peerId}` : '-'}
          </dd>
        </div>
        <div className="identity-detail-row">
          <dt className="identity-detail-key">{t("创世哈希:")}</dt>
          <dd className="identity-detail-value identity-detail-code">
            {identity.genesisHash ?? '-'}
          </dd>
        </div>
      </dl>
    </section>
  );
}
