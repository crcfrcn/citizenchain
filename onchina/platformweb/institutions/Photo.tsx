// 复用受权限保护的照片读取，在法代详情中显示证件照并支持放大。
import { useCallback, useEffect, useRef, useState } from 'react';
import { Button, Image, Modal } from 'antd';
import type { AdminAuth } from '../authentication/types';
import { adminBlobRequest } from '../workspace/http';

type PhotoProps = {
  auth: AdminAuth;
  path?: string | null;
  name?: string | null;
};

export function LegalRepresentativePhoto(props: PhotoProps) {
  return <PhotoContent key={`${props.auth.accessToken}|${props.auth.institutionCidNumber}|${props.auth.roleCode}|${props.path ?? ''}`} {...props}/>;
}

function PhotoContent({ auth, path, name }: PhotoProps) {
  const [src, setSrc] = useState('');
  const [loading, setLoading] = useState(false);
  const [failed, setFailed] = useState(false);
  const [open, setOpen] = useState(false);
  const pending = useRef<AbortController | null>(null);
  // 原照片接口固定同源路径；不向任意服务端地址发送会话凭证。
  const valid = !!path && /^\/api\/institutions\/legal-representative\/photo\/[0-9a-f]{8}(?:-[0-9a-f]{4}){3}-[0-9a-f]{12}$/.test(path);
  const read = useCallback(async () => {
    if (!valid || !path) return;
    const controller = new AbortController();
    pending.current?.abort();
    pending.current = controller;
    setLoading(true);
    setFailed(false);
    try {
      const blob = await adminBlobRequest(path, auth, controller.signal);
      if (!controller.signal.aborted) {
        setSrc(URL.createObjectURL(blob));
      }
    } catch {
      if (!controller.signal.aborted) {
        setFailed(true);
      }
    } finally {
      if (!controller.signal.aborted) setLoading(false);
    }
  }, [path, valid, auth.accessToken]);
  useEffect(() => {
    void read();
    return () => { pending.current?.abort(); };
  }, [read]);
  useEffect(() => () => { if (src) URL.revokeObjectURL(src); }, [src]);

  return <>
    <Button className="representative-portrait" title={name || '法定代表人证件照'} loading={loading} disabled={!valid || loading}
      aria-label={src ? '查看法定代表人证件照' : failed ? '重新读取法定代表人证件照' : '法定代表人证件照'}
      onClick={() => src ? setOpen(true) : void read()}
      style={{ width: 120, height: 160, padding: 0, borderRadius: 8, overflow: 'hidden', flexShrink: 0, whiteSpace: 'normal' }}>
      {src ? <img src={src} alt="法定代表人证件照" onError={() => { setFailed(true); setSrc(''); }} style={{ display: 'block', width: '100%', height: '100%', objectFit: 'contain' }}/>
        : <span style={{ padding: 8 }}>{loading ? '加载中' : failed ? '读取失败，点击重试' : path && !valid ? '照片需重新上传' : '暂无照片'}</span>}
    </Button>
    <Modal title="法定代表人证件照" open={open && !!src} footer={null} onCancel={() => setOpen(false)}>
      {src && <Image src={src} alt="法定代表人证件照" preview={false} style={{ maxWidth: '100%' }}/>}
    </Modal>
  </>;
}
