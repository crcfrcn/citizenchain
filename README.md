<!-- readme-language-menu:start -->
<div align="right">
<p>
<img src="assets/readme/language.svg" width="18" height="18" alt="语言"> <a href="README.md" lang="zh-CN" hreflang="zh-CN"><strong>简体中文 ✓</strong></a> · <a href="assets/i18n/zh-TW/README.md" lang="zh-TW" hreflang="zh-TW">繁體中文</a> · <a href="assets/i18n/en/README.md" lang="en" hreflang="en">English</a> · <a href="assets/i18n/de/README.md" lang="de" hreflang="de">Deutsch</a> · <a href="assets/i18n/fr/README.md" lang="fr" hreflang="fr">Français</a> · <a href="assets/i18n/ja/README.md" lang="ja" hreflang="ja">日本語</a> · <a href="assets/i18n/ko/README.md" lang="ko" hreflang="ko">한국어</a> · <a href="assets/i18n/hi/README.md" lang="hi" hreflang="hi">हिन्दी</a> · <a href="assets/i18n/th/README.md" lang="th" hreflang="th">ไทย</a> · <a href="assets/i18n/id/README.md" lang="id" hreflang="id">Bahasa Indonesia</a> · <a href="assets/i18n/ar/README.md" lang="ar" hreflang="ar">العربية</a> · <a href="assets/i18n/es/README.md" lang="es" hreflang="es">Español</a> · <a href="assets/i18n/it/README.md" lang="it" hreflang="it">Italiano</a> · <a href="assets/i18n/pt/README.md" lang="pt" hreflang="pt">Português</a> · <a href="assets/i18n/ru/README.md" lang="ru" hreflang="ru">Русский</a> · <a href="assets/i18n/tr/README.md" lang="tr" hreflang="tr">Türkçe</a> · <a href="assets/i18n/vi/README.md" lang="vi" hreflang="vi">Tiếng Việt</a>
</p>
</div>
<!-- readme-language-menu:end -->

<p align="center">
  <img src="assets/readme/citizenchain.png" width="104" alt="公民链标志">
</p>

# CitizenChain · 公民链

**公民参与治理，规则由协议执行，独立国家链之间实现可验证的资产互通。**

公民链是面向公民身份、数字货币和公共治理的开源主权区块链项目。它将个人与机构身份、岗位权限、提案投票、资产发行和交易规则写入链上协议。节点桌面提供「链上中国」和「链上应用」两个业务入口。

中国链白皮书以“公民建立国家，公民治理国家”为理念，提出建设自由民主的中华民族联邦共和国的目标。各国可以独立 Fork、维护并发布自己的公民链，按本国制度设置行政区、机构、投票、货币和费用规则，通过兼容协议连接其他国家链。

[开始使用](#start) · [链上应用](#onapp) · [链上中国](#onstate) · [部署节点](#deploy) · [建立本国公民链](#national) · [技术架构](#architecture) · [文档导航](#docs)

> 本 README 介绍当前仓库的源码能力。实际可用业务取决于安装包、运行中的 Runtime、配套钱包版本及链上启用状态。发布节点软件与升级链上协议分别进行。

![链上中国和链上应用分别经节点连接公民协议 Runtime。私权机构工作台和个人应用归入链上应用。](assets/readme/architecture.svg)

## 从你的用途开始

| 你想做什么 | 从哪里开始 |
|---|---|
| 使用钱包、转账、查询资产和交易 | [下载安装节点并开始使用](#start)；移动端另见 [CitizenApp](https://github.com/crcfrcn/citizenapp) |
| 参与网络同步、保存历史或挖矿 | [运行一个节点](#deploy) |
| 办理登记、公权机构业务、立法或司法业务 | [进入链上中国](#onstate) |
| 使用个人公民付、私权机构工作台或途遇经营模块 | [进入链上应用](#onapp) |
| 发行和部署本国的公民链 | [国家链部署流程](#national) |
| 了解理念、货币制度与治理规则 | [阅读白皮书](CitizenChainWhitepaper.md) |
| 开发节点、链上模块或机构业务 | [查看架构和源码分工](#architecture) |

## 公民链要实现什么

| 目标 | 如何实现 |
|---|---|
| 让公民有可验证的链上身份 | 以 CID 标识人员和机构，维护身份资格与签名账户的绑定关系 |
| 让公共决策按公开规则执行 | 共用投票引擎处理提案、资格、人口快照、计票与阶段推进，业务模块执行通过后的事项 |
| 让机构有明确的授权边界 | 以机构、岗位、有效任职和当前签名账户确定权限，分别管理公权机构、私权机构与个人多签 |
| 让货币发行和资金操作可核对 | Runtime 执行发行、销毁、费用、准备金与转账规则，用户查询链上结果 |
| 保留各国独立性并实现资产互通 | 各国独立账本、独立治理，通过 CC58 登记、最终性证明和状态证明验证跨链资产消息 |
| 保护身份资料与账户私钥 | 注册局保存完整实名档案，链上记录必要身份状态；私钥由相应签名设备管理 |

中国链的本币是 **GMB（公民币）**，当前按元展示、按分计算。创世、公民、全节点、省储行及决议发行等路径分别受协议约束；制度、发行明细和治理门槛见[白皮书](CitizenChainWhitepaper.md)。其他国家链按本国规则设置本币和制度。

每条国家公民链的原生发行业务仅发行本国原生货币，不提供用户自定义代币发行。跨链外来货币映射和 LP 份额继续作为协议记账；向外部链发行本国货币及合约发币限制另行设计。

<a id="start"></a>

## 开始使用：下载、同步、选择业务

### 1. 安装与你的设备匹配的节点包

打开[正式发布页面](https://github.com/crcfrcn/citizenchain/releases)，按平台名称和 CPU 架构选择附件。节点安装包包含节点程序、桌面端，以及链上中国和链上应用所需的配套组件。

| 平台 | CPU 架构 | 发布附件 |
|---|---|---|
| macOS | Apple Silicon / ARM64 | `citizenchain-macOS-v*.zip` |
| Windows | x86-64 | `citizenchain-Windows-v*.exe` |
| LinuxARM | ARM64 | `citizenchain-LinuxARM-v*.deb` |
| LinuxAMD | x86-64 | `citizenchain-LinuxAMD-v*.deb` |

macOS 解压后运行包内安装器；Windows 运行安装程序；Linux 安装对应 `.deb`。`WASM` 发布中的 `.wasm` 文件用于链上 Runtime 交付，日常使用请选择上表中的节点安装包。

### 2. 启动节点并等待同步

打开公民链，在 **首页 → 启动节点** 中确认启动。查看连接情况、区块高度和最终确认高度，等待节点同步。

顶部国家标识反映实际运行的链；右上角语言菜单用于切换界面语言。中国链的软件、链规和本币资料对应 CN 网络。

### 3. 选择账户并办理业务

| 桌面入口 | 主要操作 |
|---|---|
| **首页** | 选择交易钱包、查看地址和余额、发送本链本币转账 |
| **挖矿** | 查看挖矿状态及节点算力，按需要配置参与方式 |
| **链上应用** | 打开个人应用、私权机构工作台或途遇经营模块 |
| **链上中国** | 打开注册局、立法院或司法院的业务入口 |
| **跨链交易** | 选择接收链办理资产转账，或在当前持有链办理同钱包兑换 |
| **交易记录** | 查看提交后的确认状态与执行结果 |
| **国家储委会 / 省储委会 / 省储行** | 获授权人员办理对应机构治理业务 |
| **设置** | 查看节点模式、密钥、奖励账户及设备认证相关设置 |
| **白皮书 / 公民宪法** | 阅读项目理念与公共规则 |

冷账户可在钱包管理中添加地址，由 **CitizenWallet（公民钱包）** 扫描签名请求、离线审阅并返回签名；热签入口按现有设备认证流程授权。账户创建、导入与签名方式以所用钱包支持的功能和链上签名阶段为准。

**创建钱包与取得公民身份分别办理。** 公民登记通过获授权注册局完成；投票资格还须满足身份有效性、账户绑定、投票范围和提案快照等规则。

### 4. 审阅、签名、查看最终结果

办理资金或治理业务时，核对链、账户、收款方、金额、费用和具体动作，再按提示完成签名。提交后在交易记录或提案页面查看结果；“已提交”表示交易已送出，实际生效以链上执行和最终确认为准。

<a id="onapp"></a>

### 打开链上应用

在节点「链上应用」页签点击应用图标。节点启动对应模块，等登录页就绪后用系统浏览器打开。

| 应用 | 主要用途 |
|---|---|
| 个人应用 | 使用公民付，查看到账记录和收款项目 |
| 私权机构 | 扫码登录本机构工作台，办理资料、账户、岗位和治理业务 |
| 途遇餐饮、途遇酒店、途遇票务、途遇活动、途遇厂家 | 打开对应经营模块的工作台 |

各应用的登录和使用入口见[链上应用说明](CitizenChainOnapp.md)。

<a id="onstate"></a>

### 机构人员：进入链上中国

在节点「链上中国」页签点击对应模块，在系统浏览器中打开工作台。使用钱包扫码后选择一个有有效任职的机构，办理业务时按该机构内的有效岗位鉴权。

| 模块 | 主要用途 |
|---|---|
| 注册局 | 公民登记、电子护照、机构登记、岗位与人员任职等已接入业务 |
| 立法院 | 法律文库、立法提案、代表表决与阶段结果 |
| 司法院 | 机构、岗位、人员和账户工作台，以及按权限开放的业务入口 |

平台按链上授权开放功能。完整实名档案保存在注册局本地，涉及链上变更的事项经钱包签名并由 Runtime 校验执行。详见[链上中国说明](CitizenChainOnState.md)。

## 跨链转账和同钱包兑换

![各国独立维护公民链，使用 CC58 定位对端并通过消息与证明连接；转账和兑换分别执行](assets/readme/national-networks.svg)

| | 跨链转账 | 界面中的“跨链兑换” |
|---|---|---|
| 你要做的事 | 把一种资产转到另一条链上的收款账户 | 用本人持有的一种货币换取另一种货币 |
| 例子 | 中国链的 100 GMB → 另一国家链的收款钱包 | 本人在当前链用 GMB 兑换该链上已验收的美元资产 |
| 到账资产 | 保持原发行资产身份，100 GMB 仍是 GMB | 获得不同货币，数量按池内报价和签名限制确定 |
| 执行位置 | 发起链、接收链，必要时经过资产发行链 | 当前持有链的 AMM 资金池，输出回到同一签名账户 |
| 前提 | 兼容协议、完整登记、可用 RPC、最终性及状态证明 | 已验收资产、资金池、流动性、余额和有效数量限制 |

跨链转账在页面选定接收链后，节点按 **CC58 中该链的 RPC** 自动准备必要登记。用户完成一次交易签名后，由节点继续递送证明、确认到账并结算；需要发行链参与时只加入该链。用户通过现有签名和查询界面完成操作，无需另外运行中继程序。

拒收或到期未接收的转账，按协议验证的链上证明退回本金；成功发送后已收的发送费按原规则保留。网络中断或目标链停止最终确认时，任务仍需等待可验证资料，本机计时不能代替退款证明。保持节点运行可继续处理，重启后由本机持久日志恢复已签任务。

兑换使用当前持有链的资金池与报价，需确认最低到账量或最大支出量。货币精度和费用按对应链及资产读取，兑换率随储备变化。

<a id="deploy"></a>

## 运行一个节点

接入已存在的国家链，使用该链发布的节点包和**同一份冻结链规**。创建新的国家链则先完成[下一节的本国适配和创世流程](#national)。

### 桌面运行

下载安装包，在首页启动节点即可进入本机运行流程；桌面端准备本机 RPC 的 TLS 连接。初次同步需要下载并验证链数据，耗时取决于历史规模、网络和磁盘条件。

设置页提供两种节点模式，选择持久保存并在下次启动节点时生效。

- **归档全节点（canon，默认）**：保留全部主链历史，清理淘汰分叉。
- **剪裁全节点（pruned）**：保留最近128个最终块的数据，减少存储占用。

提供完整历史状态证明的互通服务应使用归档全节点。

### Linux / 无界面运行

先安装对应架构的正式 `.deb`，准备该网络的冻结链规和 RPC TLS 证书。命令行 RPC 要求**绝对路径的 PEM 证书链和 PKCS#8 DER 私钥**；具体证书准备见[部署清单第 5 章](CitizenChainDeployment.md#chapter-5)。

下面启动一个归档同步节点，关闭 CPU 和 GPU 挖矿。先将三个 `/absolute/path/...` 替换为自己的文件绝对路径，并确保数据目录可由当前用户写入：

```sh
export CC_BASE="$HOME/.local/share"
export CC_SPEC="/absolute/path/citizenchain-cn.json"
export CITIZENCHAIN_RPC_TLS_CERTIFICATE="/absolute/path/rpc-cert.pem"
export CITIZENCHAIN_RPC_TLS_PRIVATE_KEY="/absolute/path/rpc-key.der"

CITIZENCHAIN_HEADLESS=1 citizenchain \
  --chain "$CC_SPEC" \
  --base-path "$CC_BASE" \
  --name citizenchain-cn-node-1 \
  --mining-threads 0 \
  --no-gpu \
  --state-pruning archive \
  --blocks-pruning archive \
  --rpc-port 9944 \
  --rpc-methods Safe \
  --listen-addr /ip4/0.0.0.0/tcp/30333/wss
```

此例的国家目录为 `$CC_BASE/citizenchain-cn/`。`--base-path` 指向国家目录的父目录，国家 ID 由链规确定。后台长期运行时，将已验证的启动参数、环境和运行用户写入系统服务，并由服务管理器监管退出和重启。

| 接口 | 默认示例 | 用途 |
|---|---|---|
| P2P | `30333`，WSS 传输 | 节点发现、区块和交易的网络传播 |
| 本机 RPC | `https://127.0.0.1:9944` | 客户端查询与交易提交，使用节点的 TLS 连接 |
| 对外 HTTPS RPC | 由本国部署并登记 | 向兼容链提供所需查询、证明读取和交易提交能力 |
| 链上中国 | 由平台页面显示 | 浏览器中的机构业务入口 |
| 链上应用 | 由各应用入口显示 | 浏览器中的个人、私权机构和经营模块入口 |

P2P 与 RPC 各有用途。跨链后台按 CC58 定位对端 RPC，由两端 Runtime 验证证明；公开 RPC 的方法范围、证书和访问策略按部署文档配置。

启动后核对 **实际创世哈希、PeerId、同步状态和最终确认高度**。参与 PoW 可按需要调整挖矿线程、奖励账户及受支持的 GPU 配置；承担 GRANDPA 最终性投票的机构节点另须导入其获授权密钥，并完成链上任职和权威配置。普通节点接入网络不自动取得机构投票资格。

<a id="national"></a>

## 建立本国公民链

各国技术团队独立 Fork、开发、构建和发布安装包。共用兼容的互通协议，同时维护本国独立创世、账户、账本和制度。

1. **确定本国制度。** 设置行政区、机构类型、岗位、任职、权限、投票阈值、发行、销毁和费率，并编写本国白皮书、宪法与机构平台内容。
2. **选择国家身份并适配代码。** 由国家代码选择 CC58 登记资料；在自己的 Fork 中完成业务规则、机构目录、平台和测试的本国适配。
3. **生成并冻结创世。** 准备本国初始账户、权威、公钥和余额，生成本国链规，核对创世哈希与状态根，向所有节点分发同一份 `chains/citizenchain-xx.json`。
4. **部署节点与机构平台。** 使用独立数据目录、网络身份、端口和证书，完成同步、最终性、签名与机构权限验收。
5. **登记并验收互通。** 在 CC58 中完整登记本国链和 RPC，确认互通各链实际运行的 Runtime 包含兼容登记与协议，验证跨链转账、到期退款及必要的发行链转发。
6. **独立发布和维护。** 保存对应源码、节点包、Runtime、链规及验收记录，按本国治理规则处理后续升级。

国家代码负责选择登记身份；行政区、机构、权限与货币制度仍由本国实现决定。CC58 更新随相应软件和 Runtime 交付生效；接入现有链须完成协议和证明验收。链登记是技术准入，国家的官方身份与公民权利另按本国制度确认。

完整修改路径、创世生成、部署命令及验收步骤见[公民链部署清单](CitizenChainDeployment.md)。其中保留的 `crosschain-relay` CLI 可用于独立运维和诊断；当前桌面转账的自动处理路径见上文。

<a id="architecture"></a>

## 技术架构与源码分工

### 本仓库的四个主体

| 目录 | 主体 | 职责与主要技术 |
|---|---|---|
| [`node/`](node/) | 节点程序 Node | Rust、libp2p、RocksDB；PoW 出块、GRANDPA 最终性接线、宪法守卫与节点守卫；Tauri / React 桌面端 |
| [`runtime/`](runtime/) | 公民协议 Runtime | 基于 Polkadot SDK / FRAME，以 WASM 执行身份、账户、资产、发行、机构、投票、立法与治理规则 |
| [`onstate/`](onstate/) | 链上中国 OnState | Rust / Axum、PostgreSQL、React；模块化机构工作台、登录、业务办理与本地资料管理 |
| [`onapp/`](onapp/) | 链上应用 OnApp | 通用宿主、个人应用、私权机构工作台与途遇经营模块 |

PoW 负责出块，GRANDPA 负责最终性确认。原生账户交易按链上阶段采用签名规则：创世期支持 sr25519 与 ML-DSA-65，运行期采用 ML-DSA-65；钱包和节点须与目标链的阶段规则匹配。

项目同时接入 Ethereum 兼容交易与 RPC，相关钱包、合约工具和调用方式须核对当前 Runtime 已支持的能力。

### 继续定位实现

```text
citizenchain/
├── node/
│   ├── exchange/               # 跨链转账、兑换与执行结果查询
│   │   ├── transfer/           # 定向消息、证明递送、结算与退款
│   │   └── exchange/           # 当前链的同钱包兑换与报价
│   ├── frontend/               # 节点桌面界面
│   ├── guard/                  # 宪法和链状态守卫
│   └── src/                    # 节点宿主、RPC、启动与生命周期
├── runtime/
│   ├── genesis/                # 创世阶段、共享协议规则与跨端金标
│   ├── trade/crosschain/ # 转账协议与上游 AMM 薄适配
│   ├── vote/                   # VoteEngine（Runtime 9）与各类投票模块
│   ├── entity/                 # 公权与私权机构
│   ├── govern/                 # 升级、销毁与系统管理
│   └── issuance/               # 各类发行模块
├── onstate/                    # 平台宿主与机构业务模块
├── onapp/                      # 应用宿主、个人应用、私权机构与途遇模块
├── assets/                     # readme/ 说明配图与 icons/ 产品图标
├── chains/                     # 各国家的链规文件
├── crates/                     # 本仓库共享组件
└── scripts/                    # 构建、Runtime 交付与机构平台资源装配
```

### 配套产品

| 产品 | 定位 |
|---|---|
| [CitizenApp · 公民](https://github.com/crcfrcn/citizenapp) | iOS / Android 联网轻节点、热钱包、身份与投票交互 |
| [CitizenWallet · 公民钱包](https://github.com/crcfrcn/citizenwallet) | iOS / Android 离线账户管理、审阅和签名 |
| [CitizenSDK · 公民软件包](https://github.com/crcfrcn/citizensdk) | 共用账户、地址、签名、轻客户端与扫码能力 |
| [CitizenServe · 公民服务端](https://github.com/crcfrcn/citizenserve) | 移动端使用的独立链下服务 |
| [CC58](https://github.com/crcfrcn/cc58) | 国家链名称、地址前缀、币种、精度、创世身份及 RPC 等登记资料 |

### 从源码构建

先选定源码提交并保留锁文件。工具版本和平台矩阵以 [`scripts/config.mjs`](scripts/config.mjs) 为准，原生依赖和正式构建步骤见 [GitHub Actions](.github/workflows/)。当前声明使用 Rust `1.97.1`、Node.js `25.2.1`、Protobuf `35.0`、PostgreSQL `19.0`；桌面构建还需要相应平台的编译器、Tauri 原生依赖及打包工具。

构建入口为：

```sh
node scripts/build.mjs macos
node scripts/build.mjs windows
node scripts/build.mjs linux-arm
node scripts/build.mjs linux-amd
```

**每次选择与你的构建宿主及 CPU 架构匹配的一条命令。** 这些是配好依赖后的构建入口。非本机专用构建需按对应工作流准备 PostgreSQL 分发目录 `CITIZENCHAIN_PG_DIST`、Protoc 路径等环境；macOS 正式签名、公证与各平台发布使用工作流配置。产物位于 `target/build/<平台>/artifact/`。

完整安装包由脚本装配节点、前端、OnState 模块及运行资源。开发和测试的具体命令可继续查看 [Node 说明](CitizenChainNode.md)、[Runtime 说明](CitizenChainRuntime.md)及对应工作流。

<a id="docs"></a>

## 文档导航

| 文档 | 阅读内容 |
|---|---|
| [公民链白皮书](CitizenChainWhitepaper.md) | 项目理念、主权链设计、货币发行、身份、治理与配套产品 |
| [公民链部署清单](CitizenChainDeployment.md) | 本国 Fork 适配、创世、节点、RPC、互通及验收 |
| [节点说明](CitizenChainNode.md) | 节点、钱包、挖矿、机构及桌面功能 |
| [Runtime 说明](CitizenChainRuntime.md) | 链上身份、资产、机构、投票与公共规则 |
| [链上中国说明](CitizenChainOnState.md) | 机构工作台、登录、岗位与业务办理 |
| [链上应用说明](CitizenChainOnapp.md) | 个人应用、私权机构和途遇经营模块的入口与用途 |

## 参与开发与许可证

可通过 [Issues](https://github.com/crcfrcn/citizenchain/issues) 报告问题，通过 Pull Request 提交改进。涉及账户、权限、投票、创世、货币或跨链协议的变更，应同步相应文档和验收，并明确其兼容范围。

本仓库**独立自有代码采用 MIT**。上游组件、衍生修改及组合分发保留各自适用条款，详见 [LICENSE](LICENSE)、[Apache-2.0](LICENSE-APACHE-2.0) 和 [GPL-3.0](LICENSE-GPL-3.0)。感谢 Polkadot SDK 及各上游开源项目。
