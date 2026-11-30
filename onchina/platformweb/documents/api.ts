// 调用机构资料列表及文件上传、下载和删除接口。 / Call the institutional information list and file upload, download and delete interface.

import type { AdminAuth } from '../authentication/types';
import { passkeySubmitHeaders } from '../authentication/security';
import { adminHeaders, adminRequest } from "../workspace/http";
import type { InstitutionDocument } from '../institutions/api';

export type { InstitutionDocument } from '../institutions/api';

export const DOC_TYPE_OPTIONS = [
  '公司章程',
  '营业许可证',
  '股东会决议',
  '法人授权书',
  '其他',
] as const;

export async function listDocuments(
  auth: AdminAuth,
  cidNumber: string,
): Promise<InstitutionDocument[]> {
  return adminRequest<InstitutionDocument[]>(
    `/api/institutions/${encodeURIComponent(cidNumber)}/docs`,
    auth,
  );
}

// 上传资料属本地写(Passkey 档):只改 onchina 本地存储,不上链。 / Uploaded data is locally written (Passkey file): only change to local storage onchina, not on the chain.
// 提交只需当前管理员 passkey 断言,由后端 require_admin_security_grant 校验。 / Submission only needs the current administrator's passkey assertions, which is verified by the back-end require_admin_security_grant.
export async function uploadDocument(
  auth: AdminAuth,
  cidNumber: string,
  file: File,
  docType: string,
): Promise<InstitutionDocument> {
  const formData = new FormData();
  formData.append('file', file);
  formData.append('docType', docType);
  const headers = await passkeySubmitHeaders(auth);
  return adminRequest<InstitutionDocument>(
    `/api/institutions/${encodeURIComponent(cidNumber)}/docs`,
    auth,
    {
      method: 'POST',
      headers,
      body: formData,
    },
  );
}

export async function downloadDocument(
  auth: AdminAuth,
  cidNumber: string,
  docId: number,
  fileName: string,
): Promise<void> {
  const resp = await fetch(
    `/api/institutions/${encodeURIComponent(cidNumber)}/docs/${docId}/download`,
    { headers: adminHeaders(auth) },
  );
  if (!resp.ok) throw new Error(`下载失败 (${resp.status})`);
  const blob = await resp.blob();
  const url = URL.createObjectURL(blob);
  const a = document.createElement('a');
  a.href = url;
  a.download = fileName;
  a.click();
  URL.revokeObjectURL(url);
}

export async function deleteDocument(
  auth: AdminAuth,
  cidNumber: string,
  docId: number,
): Promise<void> {
  const headers = await passkeySubmitHeaders(auth);
  await adminRequest<string>(
    `/api/institutions/${encodeURIComponent(cidNumber)}/docs/${docId}`,
    auth,
    { method: 'DELETE', headers },
  );
}
