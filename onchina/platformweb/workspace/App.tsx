// 装配管理员认证、页面布局和当前机构工作台。 / Assembly administrator certification, page layout and current institutional workbench.

import { initializeModules } from "./modules";
import { useEffect, useRef, useState } from 'react';
import { QrcodeOutlined } from '@ant-design/icons';
import { Button, Card, Layout, Typography } from 'antd';
import { AuthProvider } from "../authentication/Context";
import { useAuth } from "../authentication/useAuth";
import { usePasskeyRegistration } from "../authentication/usePasskey";
import { writeStoredAuth, clearStoredAuth } from "../authentication/storage";
import type { AdminAuth } from "../authentication/types";
import { adminLogout, checkAdminAuth } from "../authentication/api";
import type { CidMetaResult } from "../codes/api";
import { LoginView } from "../authentication/LoginView";
import { WorkspaceRouter } from "./WorkspaceRouter";
import { notice } from "../controls/notice";

const { Header, Content } = Layout;

/** Header 右上角管理员身份；姓名仍保留姓、名两个精确字段，渲染时才拼接。 / The administrator identity in the upper right corner of the header; the name still retains the two precise fields of surname and first name, and it is only spliced when rendering. */
function resolveHeaderAdminIdentity(auth: AdminAuth | null): { cidShortName: string; familyName: string; givenName: string } {
  if (!auth) return { cidShortName: '', familyName: '', givenName: '' };
  const cidShortName = typeof auth.cidShortName === 'string' ? auth.cidShortName.trim() : '';
  return { cidShortName, familyName: auth.familyName.trim(), givenName: auth.givenName.trim() };
}

function AppInner() {
  const { auth, setAuth, capabilities } = useAuth();
  const { busy: passkeyBusy, register: registerPasskey } = usePasskeyRegistration();
  const authRef = useRef(auth);
  authRef.current = auth;
  const requestedModule = new URLSearchParams(window.location.search).get('module');
  const [bootstrapping, setBootstrapping] = useState(true);
  const [cidMeta, setCidMeta] = useState<CidMetaResult | null>(null);

  useEffect(() => {
    setCidMeta(null);
  }, [auth?.accountId, auth?.institutionCode]);

  useEffect(() => {
    let cancelled = false;
    const bootstrap = async () => {
      // 复用原启动等待状态；资源失败由原错误边界处理，不改变登录凭证。 / Reuse the original startup waiting state; resource failure is handled by the original error boundary, and the login credentials are not changed.
      await initializeModules().catch(() => undefined);
      if (!auth) {
        setBootstrapping(false);
        return;
      }
      try {
        const checked = await checkAdminAuth(auth);
        // 启动核验期间退出或换会话，迟到结果不得恢复旧登录态。 / If you exit or change the session during the activation verification, you will not be allowed to return to the old login state if you are late.
        if (cancelled || authRef.current !== auth) return;
        const refreshedAuth: AdminAuth = {
          ...auth,
          bindingRevision: checked.bindingRevision,
          personCid: checked.personCid,
          roleCode: checked.roleCode,
          setupRequired: checked.setupRequired,
          accountId: checked.accountId,
          institutionCidNumber: checked.institutionCidNumber,
          institutionCode: checked.institutionCode,
          adminLevel: checked.adminLevel ?? null,
          capabilities: checked.capabilities,
          workspace: checked.workspace ?? auth.workspace,
          familyName: checked.familyName,
          givenName: checked.givenName,
          scopeProvinceName: checked.scopeProvinceName ?? null,
          scopeCityName: checked.scopeCityName ?? null,
          scopeTownName: checked.scopeTownName ?? null,
          cidShortName: checked.cidShortName ?? null,
        };
        setAuth(refreshedAuth);
        writeStoredAuth(refreshedAuth);
      } catch {
        if (!cancelled && authRef.current === auth) {
          clearStoredAuth();
          setAuth(null);
        }
      } finally {
        if (!cancelled) setBootstrapping(false);
      }
    };
    bootstrap();
    return () => {
      cancelled = true;
    };
  }, []);

  const headerAdminIdentity = resolveHeaderAdminIdentity(auth);

  const onLogout = () => {
    // best-effort 通知后端销毁 session,不阻塞前端退出。 / Best-effort notifies the back-end to destroy the session without blocking the front-end exit.
    if (auth) adminLogout(auth);
    setAuth(null);
    clearStoredAuth();
    setCidMeta(null);
    notice.success('已退出登录');
  };

  return (
    <Layout
      style={{
        minHeight: '100vh',
        background: 'linear-gradient(145deg, #0f172a 0%, #134e4a 42%, #0f766e 100%)',
        backgroundAttachment: 'fixed',
        position: 'relative',
      }}
    >
      <Header
        style={{
          position: 'relative',
          zIndex: 1,
          background: 'linear-gradient(135deg, rgba(13,148,136,0.7) 0%, rgba(15,118,110,0.8) 100%)',
          backdropFilter: 'blur(12px)',
          display: 'flex',
          alignItems: 'center',
          justifyContent: 'space-between',
          paddingInline: 32,
          height: 72,
          borderBottom: '1px solid rgba(255,255,255,0.15)',
          boxShadow: '0 2px 16px rgba(0,0,0,0.12)',
        }}
      >
        <div style={{ display: 'flex', alignItems: 'center', gap: 16 }}>
          <div
            style={{
              width: 44,
              height: 44,
              borderRadius: 10,
              background: 'rgba(255,255,255,0.18)',
              display: 'flex',
              alignItems: 'center',
              justifyContent: 'center',
              fontSize: 22,
              border: '1px solid rgba(255,255,255,0.25)',
            }}
          >
            <QrcodeOutlined style={{ color: '#fff' }} />
          </div>
          <div style={{ display: 'flex', flexDirection: 'column', lineHeight: 1.2 }}>
            <Typography.Text style={{ color: '#ffffff', fontSize: 20, fontWeight: 700, letterSpacing: 2 }}>
              中华民族联邦共和国
            </Typography.Text>
            <Typography.Text
              style={{
                color: 'rgba(255,255,255,0.8)',
                fontSize: 13,
                fontWeight: 500,
                letterSpacing: 4,
                marginTop: 2,
              }}
            >
              链上中国平台
            </Typography.Text>
          </div>
        </div>
        {auth && (
          <div style={{ display: 'flex', alignItems: 'center', gap: 12 }}>
            <Typography.Text
              style={{
                color: '#ffffff',
                fontSize: 14,
                fontWeight: 500,
                background: 'rgba(255,255,255,0.12)',
                padding: '6px 16px',
                borderRadius: 8,
                border: '1px solid rgba(255,255,255,0.15)',
                display: 'inline-flex',
                alignItems: 'center',
                gap: 8,
              }}
            >
              {headerAdminIdentity.cidShortName && (
                <>
                  <span>{headerAdminIdentity.cidShortName}</span>
                  <span style={{ display: 'inline-flex', alignItems: 'center', justifyContent: 'center', lineHeight: 1 }}>
                    ·
                  </span>
                </>
              )}
              <span>
                {`${headerAdminIdentity.familyName}${headerAdminIdentity.givenName}` || '暂未设置'}
              </span>
            </Typography.Text>
            <Button size="small" loading={passkeyBusy} onClick={() => void registerPasskey()} aria-label="本人密钥设置">密钥</Button>
            <Button
              size="small"
              danger
              onClick={onLogout}
              style={{
                background: 'rgba(255,255,255,0.1)',
                borderColor: 'rgba(255,255,255,0.25)',
                color: '#fca5a5',
                fontWeight: 500,
                borderRadius: 8,
              }}
            >
              退出
            </Button>
          </div>
        )}
      </Header>

      {bootstrapping ? (
        <Content
          style={{
            position: 'relative',
            zIndex: 1,
            display: 'flex',
            alignItems: 'center',
            justifyContent: 'center',
            padding: 24,
          }}
        >
          <Card bordered={false} style={{ width: 520, maxWidth: '92vw' }} loading />
        </Content>
      ) : !auth ? (
        <Content
          style={{
            position: 'relative',
            zIndex: 1,
            display: 'flex',
            alignItems: 'center',
            justifyContent: 'center',
            padding: 24,
            minHeight: 'calc(100vh - 72px)',
          }}
        >
          <LoginView />
        </Content>
      ) : (
        <Content style={{ position: 'relative', zIndex: 1, padding: '16px 24px 24px' }}>
          <WorkspaceRouter
            requestedModule={requestedModule}
            auth={auth}
            capabilities={capabilities}
            cidMeta={cidMeta}
            setCidMeta={setCidMeta}
          />
        </Content>
      )}
    </Layout>
  );
}

/**
 * AppOuter:只负责挂 <AuthProvider>。 / AppOuter: Only responsible for hanging <AuthProvider>.
 */
export default function App() {
  return (
    <AuthProvider>
      <AppInner />
    </AuthProvider>
  );
}
