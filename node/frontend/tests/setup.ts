// 初始化前端测试环境和共享浏览器替身。 / Initialize the front-end test environment and share the browser als.

import { afterEach, beforeEach } from 'vitest';
import { cleanup } from '@testing-library/react';
import {i18n} from '../client/format';

beforeEach(async () => { await i18n.changeLanguage('zh-CN'); });

afterEach(() => { cleanup(); });
