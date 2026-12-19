// 初始化前端测试环境和共享浏览器替身。 / Initialize the front-end test environment and share the browser als.

import { afterEach, beforeEach } from 'vitest';
import { cleanup } from '@testing-library/react';
import {i18n} from '../client/format';

// 由 Vitest 配置注入协议定义的有效期。
declare const __SIGNING_QR_LIFETIME_SECONDS__: number;
export const signingQrLifetimeSeconds = __SIGNING_QR_LIFETIME_SECONDS__;

beforeEach(async () => { await i18n.changeLanguage('zh-CN'); });

afterEach(() => { cleanup(); });
