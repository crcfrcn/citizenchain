// 配置React和Tailwind构建、白皮书源码别名及网站缓存与输出目录。 / Configure React and Tailwind builds, whitepaper source aliases, and website cache and output directories.

import { defineConfig } from 'vite'
import react from '@vitejs/plugin-react'
import tailwindcss from '@tailwindcss/vite'
import { fileURLToPath } from 'node:url'
import { resolve } from 'node:path'

// 只声明官方插件与默认输出；本轮路径、HTTPS输入与文件生成归产品入口。 / Declare only official plugins and default outputs; the product entry point owns current-workspace paths, HTTPS inputs, and file generation.
export default defineConfig({
  root: fileURLToPath(new URL('../', import.meta.url)),
  plugins: [react(), tailwindcss()],
  resolve: { alias: { '@citizenchain': resolve(process.env.WEBSITE_WHITEPAPER_ROOT || fileURLToPath(new URL('../../', import.meta.url))) } },
  cacheDir: 'target/cache/vite',
  build: { outDir: 'target/build/dist' },
})
