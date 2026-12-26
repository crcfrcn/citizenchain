import type { ReactNode } from 'react';
import './login.css';

export default function TuyuFoodLogin({ title, children }: {
  title?: string;
  children: ReactNode;
}) {
  return <section className="tuyufood-login-page">
    <header className="tuyufood-login-header">
      <h1>{title}</h1>
      <a href="/register">注册</a>
    </header>
    <div className="tuyufood-login-stage">{children}</div>
  </section>;
}
