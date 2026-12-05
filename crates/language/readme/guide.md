# 产品 README 多语言资源

六个产品的根目录 README 是简体中文唯一正文来源。语言代码、名称、排序及菜单标题直接读取现有 `readNodeCatalog()` / `languagesFor()`，使用桌面现有 17 种语言，不另维护一份语言列表。

GitHub 会过滤 README 中的脚本和样式。右上角直接横排展示语言链接，当前语言加粗标记，窄屏自然换行；点击后打开对应语言 Markdown，不展开内容或推动正文。默认打开仓库根目录时始终显示简体中文，不依赖在线翻译或浏览器脚本。

- `locales/*.json`：README 正文、链接说明及配图文字的专用译文；现有 App/节点 UI ARB 文件不改。
- `language.svg`：语言入口共用图标，复制到各产品的 `assets/readme/`。
- `build.mjs`：离线生成器；保留命令、路径、接口名称、锚点，按翻译文本长度扩展 SVG 布局。
- 六个产品的静态语言版本统一位于 `assets/i18n/<语言>/README.md` 与同目录 SVG，与 `assets/readme/` 平行。

当前非简体中文译文为机器翻译稿，资源中保留来源和复核状态，每个译文页面显示说明。币种单位等已做定向术语修正；其他专业术语仍应逐步进行人工复核。简体中文原文保持原有内容。

在包含六个产品检出的公共父目录环境执行：

```sh
node crates/language/readme/build.mjs --menus-only
node crates/language/readme/build.mjs --menus-only --check
node crates/language/readme/validate.mjs
node --test crates/language/readme/readme.test.mjs
```

以上命令在公民链根目录运行，需要现有 Node.js 25.2.1 及共享语言包原有 Node 依赖，无额外工具下载。`--workspace` 可指定六个检出的父目录，`--products` 可限制处理的产品。阅读 README 本身无需这些工具。

更新根目录中文正文后，在译文资源中补充或修正相应文案，再重新生成；缺译时明确失败，不把中文回退伪装成已翻译。请勿直接编辑生成的 Markdown 或 SVG。共享生成过程没有在线翻译请求，不会向第三方发送源码或用户数据。

GitHub 格式依据：[GitHub Markup 的 HTML 过滤说明](https://github.com/github/markup)。

菜单序列由共享语言声明统一提供：中国2027优先，其后按国家链编号；设备语言默认仅用于产品界面，README保留静态语言链接。`--menus-only`逐字节保留菜单结束标记之后的正文，不重建译文、图像或图标。原完整正文与SVG生成入口仍可通过不带该参数调用。
