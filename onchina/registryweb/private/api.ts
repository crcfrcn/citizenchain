// 调用私权机构查名、登记、列表及法定代表人照片接口。 / Call the interface of private authority to check the name, register, list and photo of the legal representative.

import { passkeySubmitHeaders } from '@gmb/onchina-platform/authentication/security';
// 私权机构前端共用 API。六类私权机构必须在各自的 private_*_api.ts 中传入 routeSegment, / The front-end shared API of private rights institutions. Six types of private rights institutions must enter routeSegment in their respective private_*_api.ts,
// 本文件只负责封装共用 HTTP、查重、证件照、详情和参与主体共享接口。 / This document is only responsible for encapsulation and sharing HTTP, weighting, ID photos, details and participating subject sharing interfaces.

import type { AdminAuth } from '@gmb/onchina-platform/authentication/types';
import { adminRequest } from '@gmb/onchina-platform/http';
import type {
  CreateInstitutionInput,
  CreateInstitutionOutput,
  InstitutionCategory,
  InstitutionDetail,
  Institution,
  InstitutionListRow,
  LegalRepresentativePhoto,
  ListInstitutionsQuery,
  PageResult,
  ParentInstitutionRow,
  SearchParentsOptions,
  UpdateInstitutionInput,
} from '@gmb/onchina-platform/institutions/api';
import { buildInstitutionCreatePayload } from '@gmb/onchina-platform/institutions/api';

export type {
  CreateInstitutionInput,
  CreateInstitutionOutput,
  Institution,
  InstitutionCategory,
  InstitutionDetail,
  InstitutionListRow,
  LegalRepresentativePhoto,
  PageResult,
  ParentInstitutionRow,
  UpdateInstitutionInput,
} from '@gmb/onchina-platform/institutions/api';

export async function checkFullName(
  auth: AdminAuth,
  fullName: string,
  subjectProperty?: string,
  cityName?: string,
): Promise<{ exists: boolean }> {
  const params = new URLSearchParams({ fullName: fullName });
  if (subjectProperty) params.set('subjectProperty', subjectProperty);
  if (cityName) params.set('cityName', cityName);
  return adminRequest<{ exists: boolean }>(
    `/api/institutions/check-cid-full-name?${params.toString()}`,
    auth,
  );
}

// 创建私权机构只返回最终链交易签名请求；管理员使用签名钱包签名由表单统一处理一次。 / The creation of a private authority only returns the final chain transaction signature request; the administrator uses the signature wallet to sign and be processed by the form once.
export async function createInstitution(
  auth: AdminAuth,
  routeSegment: string,
  input: CreateInstitutionInput,
): Promise<CreateInstitutionOutput> {
  const payload = buildInstitutionCreatePayload(input);
  return adminRequest<CreateInstitutionOutput>(`/api/private/${routeSegment}`, auth, {
    method: 'POST',
    headers: await passkeySubmitHeaders(auth, { 'content-type': 'application/json' }),
    body: JSON.stringify(payload),
  });
}

export async function uploadLegalRepresentativePhoto(
  auth: AdminAuth,
  file: File,
): Promise<LegalRepresentativePhoto> {
  const form = new FormData();
  form.append('file', file);
  return adminRequest<LegalRepresentativePhoto>(
    '/api/institutions/legal-representative/photo',
    auth,
    {
      method: 'POST', headers: await passkeySubmitHeaders(auth),
      body: form,
    },
  );
}

export async function listPrivateInstitutions(
  auth: AdminAuth,
  routeSegment: string,
  query?: Omit<ListInstitutionsQuery, 'category'>,
): Promise<PageResult<InstitutionListRow>> {
  const params = new URLSearchParams();
  if (query?.privateType) params.set('privateType', query.privateType);
  if (query?.provinceName) params.set('provinceName', query.provinceName);
  if (query?.cityName) params.set('cityName', query.cityName);
  if (query?.q && query.q.trim()) params.set('q', query.q.trim());
  if (query?.cursor) params.set('cursor', query.cursor);
  if (query?.pageSize) params.set('pageSize', String(query.pageSize));
  return adminRequest<PageResult<InstitutionListRow>>(
    `/api/private/${routeSegment}?${params.toString()}`,
    auth,
  );
}

export async function getInstitution(
  auth: AdminAuth,
  cidNumber: string,
): Promise<InstitutionDetail> {
  return adminRequest<InstitutionDetail>(
    `/api/institutions/${encodeURIComponent(cidNumber)}`,
    auth,
  );
}

// 所属法人搜索。后端按 onchina/platform/institutions/subjects_unincorporated_org.rs 规则预过滤 / Search for affiliated legal persons. Back-end pre-filter according to the onchina/platform/institutions/subjects_unincorporated_org.rs rules
// (分校→本市学校本部;其它 F→私法人全国 ∪ 公法人按层级地域),前端不再兜底过滤。 / (branch campuses use school headquarters in the same city; other F subjects use private legal entities nationwide or public legal entities within the scope of their administrative level). The frontend no longer applies fallback filtering.
export async function searchParentInstitutions(
  auth: AdminAuth,
  q: string,
  opts: SearchParentsOptions,
): Promise<ParentInstitutionRow[]> {
  const params = new URLSearchParams({ q });
  params.set('fInstitution', opts.fInstitution);
  params.set('provinceName', opts.provinceName);
  params.set('cityName', opts.cityName);
  if (opts.parentProperty) params.set('parentProperty', opts.parentProperty);
  return adminRequest<ParentInstitutionRow[]>(
    `/api/institutions/search-parents?${params.toString()}`,
    auth,
  );
}

// 本地机构资料保存只消费一次Passkey，不创建冷签grant。 / Local institution data storage only consumes Passkey once, and does not create a cold signature grant.
export async function updateInstitution(
  auth: AdminAuth,
  cidNumber: string,
  input: UpdateInstitutionInput,
): Promise<Institution> {
  const headers = await passkeySubmitHeaders(auth, {
    'content-type': 'application/json',
  });
  return adminRequest<Institution>(
    `/api/institutions/${encodeURIComponent(cidNumber)}`,
    auth,
    {
      method: 'PATCH',
      headers,
      body: JSON.stringify(input),
    },
  );
}
