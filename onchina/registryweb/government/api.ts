// 调用公权目录、机构登记及法定代表人资料接口。 / Call the public authority directory, institutional registration and legal representative information interface.

import { passkeySubmitHeaders } from '@gmb/onchina-platform/authentication/security';
// 公权机构前端 API。市公安局已折叠为普通公权机构,与自动公权目录同走 gov 模块。 / Front-end API of public authorities. The Municipal Public Security Bureau has been folded into an ordinary public authority and goes to the gov module with the automatic public authority catalog.
// 手动新增两能力:公权机构(G,ZF/LF/SF/JC,排除储备体系自动目录代码)+ 公权下属非法人(F,挂公法人); / Manually add two capabilities: public authority (G, ZF/LF/SF/JC, excluding the automatic catalog code of the reserve system) + non-legal persons under public authority (F, hanging public legal person);
// JY 教育机构归 education 模块。 / JY educational institutions belong to the education module.

import type { AdminAuth } from '@gmb/onchina-platform/authentication/types';
import { adminRequest } from '@gmb/onchina-platform/http';
import type {
  CreateInstitutionInput,
  CreateInstitutionOutput,
  InstitutionDetail,
  InstitutionListRow,
  LegalRepresentativePhoto,
  PageResult,
  ParentInstitutionRow,
  SearchParentsOptions,
} from '@gmb/onchina-platform/institutions/api';
import { buildInstitutionCreatePayload } from '@gmb/onchina-platform/institutions/api';


export type { CreateInstitutionOutput, InstitutionDetail } from '@gmb/onchina-platform/institutions/api';

export interface ListOfficialInstitutionQuery {
  provinceName?: string;
  cityName?: string;
  q?: string;
  /** 机构码精确过滤(单源,如市注册局=CREG);省略=不过滤。 / Accurate filtering of institutional code (single source, such as municipal registry = CREG); omission = no filtering. */
  institutionCode?: string;
  cursor?: string | null;
  pageSize?: number;
}

export async function listOfficialInstitutions(
  auth: AdminAuth,
  query?: ListOfficialInstitutionQuery,
): Promise<PageResult<InstitutionListRow>> {
  const params = new URLSearchParams();
  if (query?.provinceName) params.set('provinceName', query.provinceName);
  if (query?.cityName) params.set('cityName', query.cityName);
  if (query?.q && query.q.trim()) params.set('q', query.q.trim());
  if (query?.institutionCode && query.institutionCode.trim())
    params.set('institutionCode', query.institutionCode.trim());
  if (query?.cursor) params.set('cursor', query.cursor);
  if (query?.pageSize) params.set('pageSize', String(query.pageSize));
  const qs = params.toString();
  return adminRequest<PageResult<InstitutionListRow>>(
    qs ? `/api/institutions/gov?${qs}` : '/api/institutions/gov',
    auth,
  );
}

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

// 创建公权机构只返回最终链交易签名请求；管理员使用签名钱包签名由表单统一处理一次。 / The creation of a public authority agency only returns the final chain transaction signature request; the administrator uses the signature wallet to sign and is processed once by the form.
export async function createInstitution(
  auth: AdminAuth,
  input: CreateInstitutionInput,
): Promise<CreateInstitutionOutput> {
  const payload = buildInstitutionCreatePayload(input);
  return adminRequest<CreateInstitutionOutput>('/api/institutions/create', auth, {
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

// 所属法人搜索(公权入口 parentProperty=G → 本市市级/本省省级/国家级公法人)。 / Search for affiliated legal persons (public authority entrance parentProperty=G → municipal/provincial/national public legal person).
// 后端按 onchina/platform/institutions/subjects_unincorporated_org.rs 规则预过滤,前端不再兜底过滤。 / The backend prefilters according to onchina/platform/institutions/subjects_unincorporated_org.rs; the frontend no longer applies fallback filtering.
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

export async function getInstitution(
  auth: AdminAuth,
  cidNumber: string,
): Promise<InstitutionDetail> {
  return adminRequest<InstitutionDetail>(
    `/api/institutions/${encodeURIComponent(cidNumber)}`,
    auth,
  );
}

/**
 * 联邦注册局机构详情(只读,绕过 scope)。 / Institutional details of the Federal Registry (read-only, bypass scope).
 * 联邦注册局是全国唯一机构(位于中枢省),其它联邦注册局管理员被普通 getInstitution 的 scope 拦截, / The Federal Registry is the only institution in the country (located in the central province). Other Federal Registry administrators are intercepted by the scope of ordinary getInstitution.
 * 故走专用只读接口。返回结构与 getInstitution 完全一致。 / Therefore, the dedicated read-only interface is used. The return structure is exactly the same as getInstitution.
 */
export async function getFederalRegistry(
  auth: AdminAuth,
): Promise<InstitutionDetail> {
  return adminRequest<InstitutionDetail>(
    '/api/institutions/federal-registry',
    auth,
  );
}
