# 产品 README 多语言资源

六个产品的根目录 README 是简体中文唯一正文来源。语言代码、名称、排序及菜单标题直接读取现有 `readNodeCatalog()` / `languagesFor()`，使用桌面现有 17 种语言，不另维护一份语言列表。

GitHub 会过滤 README 中的脚本和样式。右上角入口因此使用 GitHub 支持的 `details` / `summary`：展开后点击语言链接，打开对应语言 Markdown。默认打开仓库根目录时始终显示简体中文，不依赖在线翻译或浏览器脚本。

- `locales/*.json`：README 正文、链接说明及配图文字的专用译文；现有 App/节点 UI ARB 文件不改。
- `language.svg`：语言入口共用图标，复制到各产品的 `assets/readme/`。
- `build.py`：离线生成器；保留命令、路径、接口名称、锚点，按翻译文本长度扩展 SVG 布局。
- 各产品的 `assets/readme/i18n/<语言>/README.md` 与同目录 SVG：生成的静态语言版本。

当前非简体中文译文为机器翻译稿，资源中保留来源和复核状态，每个译文页面显示说明。币种单位等已做定向术语修正；其他专业术语仍应逐步进行人工复核。简体中文原文保持原有内容。

在包含六个产品检出的公共父目录环境执行：

```sh
python3 crates/language/readme/build.py
python3 crates/language/readme/build.py --check
python3 crates/language/readme/validate.py
python3 crates/language/readme/test_readme.py
```

以上命令在公民链根目录运行，需要 Python 3、Node.js 及共享语言包原有 Node 依赖。可用 `NODE` 指定 Node 可执行文件。`--workspace` 可指定六个检出的父目录，`--products` 可限制处理的产品。阅读 README 本身无需这些工具。

更新根目录中文正文后，在译文资源中补充或修正相应文案，再重新生成；缺译时明确失败，不把中文回退伪装成已翻译。请勿直接编辑生成的 Markdown 或 SVG。共享生成过程没有在线翻译请求，不会向第三方发送源码或用户数据。

GitHub 格式依据：[可折叠区块](https://docs.github.com/en/get-started/writing-on-github/working-with-advanced-formatting/organizing-information-with-collapsed-sections)、[GitHub Markup 的 HTML 过滤说明](https://github.com/github/markup)。
