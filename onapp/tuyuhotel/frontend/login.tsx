import type { ReactNode } from 'react';
import './login.css';

export default function TuyuHotelLogin({ title, children }: {
  title?: string;
  children: ReactNode;
}) {
  return <section className="tuyuhotel-login-page">
    <header className="tuyuhotel-login-header">
      <h1>{title}</h1>
      <a href="/register">注册</a>
    </header>
    <div className="tuyuhotel-login-stage">{children}</div>
  </section>;
}
