import type { ReactNode } from 'react';
import './login.css';

export default function TuyuTourLogin({ title, children }: {
  title?: string;
  children: ReactNode;
}) {
  return <section className="tuyutour-login-page">
    <header className="tuyutour-login-header">
      <h1>{title}</h1>
      <a href="/register">注册</a>
    </header>
    <div className="tuyutour-login-stage">{children}</div>
  </section>;
}
