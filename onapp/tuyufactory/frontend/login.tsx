import type { ReactNode } from 'react';
import './login.css';

export default function TuyuFactoryLogin({ title, children }: {
  title?: string;
  children: ReactNode;
}) {
  return <section className="tuyufactory-login-page">
    <header className="tuyufactory-login-header">
      <h1>{title}</h1>
      <a href="/register">注册</a>
    </header>
    <div className="tuyufactory-login-stage">{children}</div>
  </section>;
}
