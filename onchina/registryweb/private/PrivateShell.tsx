// 直接展示当前私权机构类型并打开详情。 / Display the current private institution type and open its details.

import React, { useState } from 'react';
import { Card } from 'antd';
import { PrivateDetailPage } from './PrivateDetailPage';
import { useScope } from '@gmb/onchina-platform/authorization/useScope';
import type { AdminAuth } from '@gmb/onchina-platform/authentication/types';
import type { CidMetaResult } from '@gmb/onchina-platform/codes/api';
import type { PrivateType } from '@gmb/onchina-platform/institutions/api';
import { glassCardHeadStyle, glassCardStyle } from '@gmb/onchina-platform/controls/cardStyles';
import { SolePage } from "./sole";
import { PartnershipPage } from "./partnership";
import { CompanyPage } from "./company";
import { CorporationPage } from "./corporation";
import { WelfarePage } from "./welfare";
import { AssociationPage } from "./association";

interface Props {
  auth: AdminAuth;
  cidMeta: CidMetaResult | null;
  privateType: PrivateType;
}

export const PrivateShell: React.FC<Props> = ({ auth, privateType }) => {
  const scope = useScope(auth);
  const [selectedCidNumber, setSelectedCidNumber] = useState<string | null>(null);

  const [canManage, setCanManage] = useState(false);
  if (selectedCidNumber) {
    return (
      <PrivateDetailPage
        auth={auth}
        cidNumber={selectedCidNumber}
        canWrite={scope.canWrite && canManage}
        onBack={() => setSelectedCidNumber(null)}
      />
    );
  }

    const commonProps = {
      auth,
      provinceName: scope.lockedProvinceName ?? '',
      cityName: scope.lockedCityName ?? '',
      canWrite: scope.canWrite,
      onSelectInstitution: (cidNumber: string, manageable: boolean) => {
        setCanManage(manageable);
        setSelectedCidNumber(cidNumber);
      },
    };
    const body =
      privateType === 'SOLE' ? (
        <SolePage {...commonProps} />
      ) : privateType === 'PARTNERSHIP' ? (
        <PartnershipPage {...commonProps} />
      ) : privateType === 'COMPANY' ? (
        <CompanyPage {...commonProps} />
      ) : privateType === 'CORPORATION' ? (
        <CorporationPage {...commonProps} />
      ) : privateType === 'WELFARE' ? (
        <WelfarePage {...commonProps} />
      ) : (
        <AssociationPage {...commonProps} />
      );

  return (
    <Card bordered={false} style={glassCardStyle} headStyle={glassCardHeadStyle}>
      {body}
    </Card>
  );
};
