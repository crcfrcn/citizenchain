import React from 'react';
import type { AdminAuth } from '../../../node/frontend/on/auth';
import { passkeySubmitHeaders } from '../../../node/frontend/on/auth';
import { adminHeaders, adminRequest } from '../../../node/frontend/on/http';
import type { InstitutionDocument } from '../../../node/frontend/on/orgs';
import { useCallback, useEffect, useState } from 'react';
import { Button, Popconfirm, Select, Table, Tag, Upload } from 'antd';
import { UploadOutlined, DownloadOutlined, DeleteOutlined } from '@ant-design/icons';
import type { UploadFile } from 'antd/es/upload/interface';
import { DirectoryCard, notice } from '../../../node/frontend/on/controls';

// 调用机构资料列表及文件上传、下载和删除接口。 / Call the institutional information list and file upload, download and delete interface.


export type { InstitutionDocument } from '../../../node/frontend/on/orgs';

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

// 上传资料属本地写(Passkey 档):只改 onstate 本地存储,不上链。 / Uploaded data is locally written (Passkey file): only change to local storage onstate, not on the chain.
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

// 展示并管理机构资料库的加载、上传、下载和删除。 / Display and manage the loading, upload, download and deletion of the institutional database.


interface Props {
  auth: AdminAuth;
  cidNumber: string;
  canWrite: boolean;
}

function formatFileSize(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
}

const DOC_TYPE_COLORS: Record<string, string> = {
  '公司章程': 'blue',
  '营业许可证': 'green',
  '股东会决议': 'orange',
  '法人授权书': 'purple',
  '其他': 'default',
};

export const DocsLibrary: React.FC<Props> = ({
  auth,
  cidNumber,
  canWrite,
}) => {
  const [docs, setDocs] = useState<InstitutionDocument[]>([]);
  const [loading, setLoading] = useState(false);
  const [uploading, setUploading] = useState(false);
  const [selectedDocType, setSelectedDocType] = useState<string>('其他');

  const load = useCallback(() => {
    setLoading(true);
    listDocuments(auth, cidNumber)
      .then(setDocs)
      .catch((err) => notice.error(err, ''))
      .finally(() => setLoading(false));
  }, [auth.accessToken, cidNumber]);

  useEffect(() => {
    load();
  }, [load]);

  const onUpload = async (file: UploadFile) => {
    const rawFile = file as unknown as File;
    if (!rawFile || !rawFile.name) return false;
    setUploading(true);
    try {
      // 上传资料属本地写(Passkey 档):uploadDocument 内部只带 passkey 断言提交,不走冷签。 / Uploaded materials are locally written (Passkey file): uploadDocument is only submitted with passkey assertions internally, and there is no cold signature.
      await uploadDocument(auth, cidNumber, rawFile, selectedDocType);
      notice.success('文件上传成功');
      load();
    } catch (err) {
      notice.error(err, '');
    } finally {
      setUploading(false);
    }
    return false; // 阻止 antd 默认上传 / Prevent antd from uploading by default
  };

  const onDownload = async (doc: InstitutionDocument) => {
    try {
      await downloadDocument(auth, cidNumber, doc.id, doc.fileName);
    } catch (err) {
      notice.error(err, '');
    }
  };

  const onDelete = async (doc: InstitutionDocument) => {
    try {
      // 删除资料属本地写(Passkey 档):deleteDocument 内部只带 passkey 断言提交,不走冷签。 / Deleting data is locally written (Passkey file): deleteDocument is only submitted with passkey assertions, and there is no cold signature.
      await deleteDocument(auth, cidNumber, doc.id);
      notice.success('文件已删除');
      load();
    } catch (err) {
      notice.error(err, '');
    }
  };

  return (
    <DirectoryCard
      title={`资料库(${docs.length})`}
      actions={
        canWrite && (
          <div style={{ display: 'flex', gap: 8, alignItems: 'center' }}>
            <Select
              value={selectedDocType}
              onChange={setSelectedDocType}
              style={{ width: 130 }}
              options={DOC_TYPE_OPTIONS.map((t) => ({ value: t, label: t }))}
            />
            <Upload
              beforeUpload={onUpload}
              showUploadList={false}
              accept=".pdf,.doc,.docx,.jpg,.jpeg,.png,.xls,.xlsx"
            >
              <Button icon={<UploadOutlined />} loading={uploading} type="primary">
                上传文件
              </Button>
            </Upload>
          </div>
        )
      }
    >
      <Table<InstitutionDocument>
        className="onstate-list-surface"
        rowKey="id"
        loading={loading}
        dataSource={docs}
        pagination={docs.length > 10 ? { pageSize: 10 } : false}
        columns={[
          { title: '文件名', dataIndex: 'fileName', ellipsis: true },
          {
            title: '类型',
            dataIndex: 'docType',
            width: 120,
            render: (v: string) => <Tag color={DOC_TYPE_COLORS[v] || 'default'}>{v}</Tag>,
          },
          {
            title: '大小',
            dataIndex: 'fileSize',
            width: 100,
            render: (v: number) => formatFileSize(v),
          },
          {
            title: '上传时间',
            dataIndex: 'uploadedAt',
            width: 170,
            render: (v: string) => new Date(v).toLocaleString('zh-CN'),
          },
          {
            title: '操作',
            width: 120,
            align: 'center',
            render: (_v, row) => (
              <div style={{ display: 'flex', gap: 4, justifyContent: 'center' }}>
                <Button
                  size="small"
                  type="link"
                  icon={<DownloadOutlined />}
                  onClick={() => onDownload(row)}
                />
                {canWrite && (
                  <Popconfirm
                    title={`确认删除 "${row.fileName}"?`}
                    onConfirm={() => onDelete(row)}
                    okText="删除"
                    okButtonProps={{ danger: true }}
                    cancelText="取消"
                  >
                    <Button size="small" danger type="link" icon={<DeleteOutlined />} />
                  </Popconfirm>
                )}
              </div>
            ),
          },
        ]}
      />
    </DirectoryCard>
  );
};
