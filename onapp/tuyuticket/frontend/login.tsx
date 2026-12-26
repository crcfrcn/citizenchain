import type { ReactNode } from 'react';
import './login.css';

export default function TuyuTicketLogin({ title, children }: {
  title?: string;
  children: ReactNode;
}) {
  return <section className="tuyuticket-login-page">
    <header className="tuyuticket-login-header">
      <h1>{title}</h1>
      <a href="/register">注册</a>
    </header>
    <div className="tuyuticket-login-stage">{children}</div>
  </section>;
}
