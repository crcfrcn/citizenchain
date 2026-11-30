// 定义个体经营表单字段和页面，调用所属登记与列表接口。 / Define the fields and pages of the self-employed form, and call the affiliation registration and list interface.

import React from "react";
import { type PrivateTypePageProps, PrivateTypePage } from "./PrivateTypePage";
import type { AdminAuth } from "@gmb/onchina-platform/authentication/types";
import type { CreateInstitutionInput, CreateInstitutionOutput, InstitutionListRow, PageResult, PrivateType } from "@gmb/onchina-platform/institutions/api";
import { createInstitution as createPrivateInstitution, listPrivateInstitutions } from "./api";

// 个体经营页面。只承接个体经营列表、新增和进入详情。 / Self-employed page. Only undertake the list of self-employed businesses, new additions and entry details.







export type SolePageProps = Omit<
  PrivateTypePageProps,
  'privateType' | 'title' | 'createInstitution' | 'listInstitutions'
>;

export const SolePage: React.FC<SolePageProps> = (props) => (
  <PrivateTypePage
    {...props}
    privateType={SOLE_PRIVATE_TYPE}
    title={SOLE_TITLE}
    createInstitution={createSoleInstitution}
    listInstitutions={listSoleInstitutions}
  />
);

// 个体经营 API。调用 `/api/private/sole`,不得回退到旧聚合接口。 / Self-employed API. Call `/api/private/sole`, and do not go back to the old aggregation interface.






export function createSoleInstitution(
  auth: AdminAuth,
  input: CreateInstitutionInput,
): Promise<CreateInstitutionOutput> {
  return createPrivateInstitution(auth, SOLE_ROUTE_SEGMENT, input);
}

export function listSoleInstitutions(
  auth: AdminAuth,
  query: {
    provinceName: string;
    cityName?: string;
    privateType: PrivateType;
    q: string;
    cursor?: string | null;
    pageSize?: number;
  },
): Promise<PageResult<InstitutionListRow>> {
  return listPrivateInstitutions(auth, SOLE_ROUTE_SEGMENT, query);
}

// 个体经营前端类型边界。固定 `F + GT`,无法人资格。 / Self-employed front-end type boundary. Fixed `F + GT`, not qualified.



export const SOLE_PRIVATE_TYPE: PrivateType = 'SOLE';
export const SOLE_ROUTE_SEGMENT = 'sole';
export const SOLE_TITLE = '个体经营';

export interface SoleProfileFields {
  responsibleRole: 'RESPONSIBLE_PERSON';
  hasLegalPersonality: false;
  identityCode: 'GT';
}
