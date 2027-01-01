# 公民链部署清单<br>CitizenChain Deployment Checklist

本清单用于各国独立 Fork 后设置、构建和首次部署本国 CitizenChain。按顺序完成本国修改、创世、节点启动、互通接入和上线验收，并保存对应发布记录。代码路径均相对本国仓库根目录。<br>Use this checklist to customize, build, and launch a national CitizenChain from an independent fork. Complete national customization, genesis, node startup, interoperability registration, and launch acceptance in order, and retain release records. Code paths are relative to the national repository root.

“链上国家”指本国的链上机构服务平台。源码路径以 Fork 时的仓库为定位依据；各国按本国命名同步调整平台目录、工程声明、资源路径、调用和显示名称。<br>“On-chain Country” means the national institutional service platform. Source paths identify files in the forked repository; each country updates platform directories, project declarations, resources, callers, and display names to its national naming.

最终部署使用一份 `chains/citizenchain-xx.json`。执行前将 `XX`、`xx` 分别替换为本国两位大写、小写国家代码，包括命令、文件名及源码编入路径。各国独立维护自己的 Fork。<br>Deploy with one chains/citizenchain-xx.json. Before execution, replace XX and xx with the national two-letter uppercase and lowercase country code in commands, filenames, and compiled source paths. Each country maintains its own fork.

先完成本国 Runtime、初始化资料和公开机构目录，使链规与本国代码参数一致，再执行构建和部署命令。国家代码及协议参数沿用现有唯一来源，不另建一套国家配置。<br>Complete the national Runtime, initialization data, and public institution catalog, and align the specification with national code parameters before building or deploying. Reuse the existing single sources for country codes and protocol parameters rather than adding a separate national configuration.

## 目录 / Contents

- [第1章　部署原则 / Chapter 1. Deployment Principles](#chapter-1)
- [第2章　本国修改项 / Chapter 2. National Customization](#chapter-2)
- [第3章　互通兼容要求 / Chapter 3. Interoperability Requirements](#chapter-3)
- [第4章　创世与发布 / Chapter 4. Genesis and Release](#chapter-4)
- [第5章　节点启动 / Chapter 5. Node Startup](#chapter-5)
- [第6章　RPC 与自动接入 / Chapter 6. RPC and Automatic Registration](#chapter-6)
- [第7章　收费与验收 / Chapter 7. Fees and Acceptance](#chapter-7)
- [第8章　部署完成确认 / Chapter 8. Deployment Completion](#chapter-8)

<a id="chapter-1"></a>

## 第1章　部署原则<br>Chapter 1. Deployment Principles

### 第1条　独立维护与单份链规<br>Article 1. Independent Maintenance and One Chain Specification

各国独立维护代码、机构、发行、销毁、投票和费用规则。最终部署入口为一份本国 `chains/citizenchain-xx.json`，沿用现有 `ChainSpec` 格式；各节点分发同一份冻结链规。<br>Each country independently maintains its code, institutions, issuance, destruction, voting, and fee rules. Deployment uses one national `chains/citizenchain-xx.json` in the existing `ChainSpec` format. Distribute the same frozen specification to every node.

### 第2条　互通基线<br>Article 2. Interoperability Baseline

- [ ] 确认本国创世 Runtime 包含 28 号 `CrossChain`，节点包提供 `crosschain-relay`，并按第13条保存最终性证明；部署前核对互通各链所用协议和登记资料兼容。<br>Confirm that the national genesis Runtime includes CrossChain at pallet index 28, the node package provides crosschain-relay, and finality proofs are persisted under Article 13. Before deployment, check protocol and registration compatibility among participating chains.

<a id="chapter-2"></a>

## 第2章　本国修改项<br>Chapter 2. National Customization

### 第3条　国家代码与链标识<br>Article 3. Country Code and Chain Identity

- [ ] 在 `runtime/genesis/cid/code.rs` 的现有 `COUNTRY_CODE` 选择本国两位大写代码，例如 `*b"US"`。这是本Fork唯一的国家选择值；`COUNTRY_INFO` 自动引用该国CC58登记的六字段国家名称，不再手工维护另一套名称。<br>Select the national two-letter uppercase `COUNTRY_CODE`, for example `*b"US"`, in `runtime/genesis/cid/code.rs`. This is the fork’s only country selector. `COUNTRY_INFO` references the six registered CC58 name fields instead of maintaining another set of names.

- [ ] 在CC58登记本国链名、链ID、协议ID、链类型、国家名称、地址前缀、币种符号、精度、官网、签名算法及创世哈希。现有 `COUNTRY_ENTRY` 及 `core.rs` 直接读取所选条目，不在消费者重复填写。链规是登记资料的交付副本，生成时整体复用登记字段、加载时核对；实际算法能力与实际块0哈希仍须验收。介绍及网站不参与跨链准入。<br>Register the national name, chain ID, protocol ID, chain type, country names, address prefix, currency symbol, precision, website, signature algorithms and genesis hash in CC58. Existing `COUNTRY_ENTRY` and `core.rs` read that entry directly without duplicate consumer settings. The specification delivers registered metadata: generation reuses the registered fields and loading validates them. Actual algorithm support and the actual block-0 hash still require verification. Description and website remain outside cross-chain admission.

- [ ] 在本国Fork设置EVM数字ChainId、行政区、机构、席位、阈值、发行、销毁、费用及创世资料。币种精度读取CC58；本国金额政策、最小余额、手续费和精度断言须与登记精度一致，不可只改登记精度。签名域分隔符不是币种符号，不随币种或语言改变。<br>Set the numeric EVM chain ID, divisions, institutions, seats, thresholds, issuance, burns, fees and genesis in the national fork. Precision comes from CC58; align monetary policy, minimum balances, fees and precision assertions with it rather than changing the registration alone. The signing domain is not a currency symbol and does not change with currency or UI language.

桌面首次默认简体中文；顶部右侧SVG语言按钮默认列出17种主要语言，选择后立即切换界面、左侧名称和窗口标题，再次启动沿用选择。名称按所选语言显示（简体中文为“公民链”、英文为“CitizenChain”），国家胶囊仍显示实际运行链代码，使用14px高度并保持原宽度，名称与胶囊与macOS原生按钮同排，位于按钮右侧。切换不重启节点、不清空表单、不更换链。安装包、系统安装／卸载显示名仍为“公民链”；前端选择不会重命名已下载或已安装文件。Runtime兼容标识、应用标识、可执行文件和数据库路径不随语言改变。<br>The desktop initially uses Simplified Chinese. The top-right SVG language selector offers 17 major languages and immediately switches the UI, left-hand product name and window title and remembers the choice. The name follows the selected language (公民链 in Simplified Chinese and CitizenChain in English); the capsule retains the actual running country and width, uses a 14px height, and sits with the name to the right of macOS native controls on the same row. Switching does not restart the node, reset forms or select another chain. Installer and OS installation/uninstall names remain 公民链; the frontend does not rename downloaded or installed files. Runtime compatibility, application identifiers, executables and database paths are language-independent.

操作顺序 1：在本国 Fork 完成第3—11条，逐项保存“文件、改动、验证结果”。国家代码继续引用现有真源，不新增第二份国家配置或 genesis.countryCode 字段。以下表格补充容易遗漏的具体文件。<br>Step 1: complete Articles 3–11 in the national fork and record the file, change, and verification result for each item. Keep the existing single source for country codes; add neither a second national configuration nor a genesis.countryCode field. The table below adds specific files that are easy to miss.

| 类型 / Type | 必查文件 / Required file | 本国处理 / National action |
|---|---|---|
| 必改 / Required | `chains/citizenchain-xx.json`；核对 `node/src/chain.rs` / Verify `node/src/chain.rs` | 在本国冻结链规设置本国 `bootNodes`；同步本国properties及公开机构目录；加载器严格核对链规与本国登记派生身份及协议参数。 / Set national bootNodes in the national frozen specification. The generator copies all registered properties from CC58, and the loader checks national properties against that registration and actual protocol support. |
| 核对 / Verify | `runtime/genesis/cid/generator.rs`、`node/guard/src/lifecycle.rs` | 人主体CID生成和校验均复用COUNTRY_CODE所选国码，无需再次替换CN字符串；本国身份数据仍按制度准备。 / Person-CID generation and validation use the selected COUNTRY_CODE without another CN-string edit; prepare national identity data under national rules. |
| 必改 / Required | `runtime/genesis/src/chain.rs` | 按第14条提供并读取本国初始化资料。 / Supply and load national initialization data under Article 14. |
| 必改 / Required | `CitizenChainWhitepaper.md`、`runtime/public/legislation/src/constitution.scale` | 按第9条根据本国现状修订白皮书和公民宪法，采用本国语言为主、中文为辅的双语内容，并同步实际实现与展示。 / Under Article 9, adapt the whitepaper and Citizen Constitution to national conditions, using the national language as primary and Chinese as supplementary, and align the implementation and presentation. |
| 必改 / Required | `runtime/src/apis.rs`、`runtime/genesis/src/genesis.rs` | 处理新链创世哈希自引用并冻结本国哈希、状态根。 / Resolve the new-chain genesis-hash self-reference and freeze the national hash and state root. |
| 必改 / Required | `node/guard/src/guard.rs` | `baseline_key`、`read_baseline`、`baseline_entries` 按本国创世真实存储名读取基准。 / Read baselines from actual national genesis storage names in `baseline_key`, `read_baseline`, and `baseline_entries`. |
| 制度变更时改 / Change with national rules | `runtime/genesis/src/genesis.rs`、`node/guard/src/constitution.rs` | 设置本国修宪公投比例、护宪人数、核心章范围和宪法记录格式。 / Set national referendum ratios, constitutional-review thresholds, core-chapter scope, and constitutional record formats. |
| 地址变更时改 / Change with address settings | `node/desktop/src/validation.rs`、`runtime/genesis/src/accounts.rs` | 核对客户端提示与协议账户派生；国别和地址前缀变化后重新生成并核对本国账户表。 / Check client messages and protocol-account derivation; regenerate and verify national account tables after country or prefix changes. |
| 配套修改 / Supporting changes | `runtime/genesis/tests/`、`runtime/src/tests/`、`node/src/tests/` | 更新国别、地址、机构、创世和制度测试样本，审查金标差异并保留协议兼容断言。 / Update country, address, institution, genesis, and governance fixtures; review golden changes and retain protocol-compatibility assertions. |

### 第4条　本币与地址<br>Article 4. Native Currency and Addresses

- [ ] 本币符号、精度、地址前缀及官网只在CC58登记；核对 `core.rs` 的读取结果与交付链规一致。另在本国Fork设置独立EVM数字ChainId、金额政策与余额参数，按登记前缀重新生成本国账户，并保留通用签名域。<br>Register the symbol, precision, address prefix and website only in CC58. Verify that `core.rs` and the delivered specification read the same values. Separately configure the national numeric EVM chain ID, monetary policy and balance parameters, derive national accounts with the registered prefix, and preserve the common signing domain.

### 第5条　行政区与身份目录<br>Article 5. Administrative Regions and Identity Directories

- [ ] 替换 `runtime/genesis/cid/code.rs`、`runtime/genesis/country/`、`runtime/genesis/cid/official.rs` 中的本国区划、机构目录和 CID 规则，核对数组长度、地区数量及派生结果。<br>Replace administrative regions, institution directories, and CID rules in `runtime/genesis/cid/code.rs`, `runtime/genesis/country/`, `runtime/genesis/cid/official.rs`, and `runtime/genesis/cid/official.rs`. Verify array lengths, region counts, and derived results.

- [ ] 部署机构服务时，替换 `onstate/registry/address/china.sqlite`、`node/on/src/cid.rs` 及注册局相关区划调用点，核对链上地址目录哈希和机构辖区规则。<br>When deploying institution services, replace `onstate/registry/address/china.sqlite`, `node/on/src/cid.rs`, and related registry region consumers. Verify the on-chain address-directory hash and institutional jurisdiction rules.

### 第6条　机构、岗位与初始人员<br>Article 6. Institutions, Positions, and Initial Personnel

- [ ] 在 `runtime/entity/publicentity/src/registration.rs`、`runtime/entity/privateentity/src/registration.rs`、`runtime/entity/entitybase/src/institution.rs`、`runtime/genesis/gold/roles.json` 设置本国机构、协议账户、岗位、初始任职和权限。核对机构 CID 与派生账户一致。<br>Configure national institutions, protocol accounts, positions, initial appointments, and permissions in `runtime/entity/publicentity/src/registration.rs`, `runtime/entity/privateentity/src/registration.rs`, `runtime/entity/entitybase/src/institution.rs`, and `runtime/genesis/gold/roles.json`. Verify that institutional CIDs match their derived accounts.

### 第7条　席位、阈值与升级权限<br>Article 7. Seats, Thresholds, and Upgrade Authority

- [ ] 在 `runtime/genesis/src/core.rs`、`runtime/entity/entitybase/src/institution.rs`、`runtime/vote/`、`runtime/src/configs.rs` 设置本国席位、内部阈值、联合票重、通过条件和时限，同步投票及权限消费点。<br>Configure national seats, internal thresholds, joint voting weights, approval conditions, and time limits in `runtime/genesis/src/core.rs`, `runtime/entity/entitybase/src/institution.rs`, `runtime/vote/`, and `runtime/src/configs.rs`. Update the voting and permission consumers accordingly.

- [ ] 在 `runtime/genesis/src/lib.rs`、`runtime/govern/upgrade/src/lib.rs` 确认开发期和运行期阶段设置、开发升级权限及正式升级流程。<br>Confirm development and operational phase settings, development upgrade authority, and the formal upgrade procedure in `runtime/genesis/src/lib.rs` and `runtime/govern/upgrade/src/lib.rs`.

修宪规则沿用 `runtime/genesis/src/genesis.rs` 中的 `referendum_passed` 和 `CONSTITUTION_GUARD_APPROVAL_THRESHOLD` 等现有定义；各国按本国制度设置参与比例、通过比例及护宪人数，并同步宪法正文、席位和测试。<br>Use existing definitions such as referendum_passed and CONSTITUTION_GUARD_APPROVAL_THRESHOLD in runtime/genesis/src/genesis.rs. Each country sets participation, approval, and constitutional-review thresholds under its own rules and aligns constitutional text, seats, and tests.

### 第8条　发行、销毁与费用<br>Article 8. Issuance, Destruction, and Fees

- [ ] 在 `runtime/genesis/src/genesis.rs`、`runtime/issuance/citizenissue/src/citizen.rs`、`runtime/genesis/src/pow.rs`、`runtime/issuance/`、`runtime/govern/destroy/` 设置初始分配、认证奖励、出块奖励、质押利息、决议发行和销毁规则。<br>Configure initial allocations, certification rewards, block rewards, staking interest, resolution-based issuance, and destruction rules in `runtime/genesis/src/genesis.rs`, `runtime/issuance/citizenissue/src/citizen.rs`, `runtime/genesis/src/pow.rs`, `runtime/issuance/`, and `runtime/govern/destroy/`.

- [ ] 在 `runtime/genesis/src/core.rs`、`runtime/src/configs.rs` 设置本国既有链上转账费率、最低费、取整、分账及收款账户。28号跨链发送和外来资产本链转账直接复用同一规则，只扣发起链本币，不另设跨链费率或定额。外来资产以已验收发行精度对齐同面额计费，不依赖市场汇率或兑换池。<br>Set national transfer rates, minimums, rounding, allocations, and recipient accounts in runtime/genesis/src/core.rs and runtime/src/configs.rs. Index-28 sends and local foreign-asset transfers reuse this policy and pay only initiating-chain native currency, without a separate cross-chain rate or flat fee. Verified issuer precision aligns nominal billing amounts without a market rate or liquidity pool.

### 第9条　白皮书、公民宪法与立法<br>Article 9. Whitepaper, Citizen Constitution, and Legislation

- [ ] 在本国 Fork 中，根据本国现状和实际部署需求修订 `CitizenChainWhitepaper.md` 与公民宪法正文，覆盖本国行政区、机构、岗位、席位、治理权限、投票阈值、货币发行与销毁、费用等制度和参数，使两份文本适应本国需求。<br>In the national fork, revise `CitizenChainWhitepaper.md` and the Citizen Constitution to reflect national conditions and actual deployment needs. Cover administrative regions, institutions, positions, seats, governance powers, voting thresholds, currency issuance and destruction, fees, and related rules and parameters so both texts meet national needs.

- [ ] 白皮书和公民宪法均采用双语：本国语言为主要语言，中文为辅助语言；按章节和条款对应呈现，本国语言在前、中文在后，确保两种语言的含义、条款编号和参数一致。<br>Provide both the whitepaper and Citizen Constitution in two languages: the national language as the primary language and Chinese as the supplementary language. Present corresponding chapters and articles with the national language first and Chinese second, keeping meanings, article numbers, and parameters consistent.

- [ ] 在 `runtime/public/legislation/src/constitution.scale`、`runtime/public/legislation/src/lib.rs`、`runtime/genesis/src/core.rs` 设置本国宪法、不可修改条款、立法机构及审批流程。<br>Configure the national constitution, immutable articles, legislative bodies, and approval procedures in `runtime/public/legislation/src/constitution.scale`, `runtime/public/legislation/src/lib.rs`, and `runtime/genesis/src/core.rs`.

- [ ] 同步本国链上宪法资料与客户端展示，核对双语白皮书、公民宪法、实际代码和链规中的制度及参数一致；本国制度调整涉及的共享规则、守卫和测试按第7、10条同步处理。<br>Update the national on-chain constitutional data and client presentation together. Verify that the bilingual whitepaper, Citizen Constitution, actual code, and chain specification agree on rules and parameters. Update shared rules, guards, and tests affected by national governance changes under Articles 7 and 10.

### 第10条　创世资料与状态守卫<br>Article 10. Genesis Data and State Guards

- [ ] 在 `runtime/genesis/src/chain.rs` 和本国链规中准备本国余额、身份绑定、GRANDPA 权威、机构公钥登记、决议发行名单及引导节点，使宿主预设读取本国完整初始化资料。<br>Prepare national balances, identity bindings, GRANDPA authorities, institution public-key registrations, resolution-issuance lists, and boot nodes in runtime/genesis/src/chain.rs and the national specification. Make the host preset load the complete national initialization data.

- [ ] 核对 `runtime/genesis/src/genesis.rs`、`runtime/src/apis.rs`、`node/guard/src/` 的本国创世哈希、状态根及人口、机构、利息、宪法和费用守卫。确认完整状态和后续合法交易能通过检查；创世构建顺序见第 14—15 条。<br>Check the national genesis hash, state root, and population, institution, interest, constitution, and fee guards in `runtime/genesis/src/genesis.rs`, `runtime/src/apis.rs`, and `node/guard/src/`. Confirm that full state and subsequent valid transactions pass validation. Follow Articles 14–15 for the genesis build order.

### 第11条　客户端、发布与残留检查<br>Article 11. Clients, Releases, and Remaining References

- [ ] 核对 `scripts/config.mjs`、`node/tauri.conf.json`、`node/desktop/installer/update.rs`、`node/frontend/desktop/metamask.mjs`、`.github/workflows/` 的本国仓库、产物校验、自动更新来源、RPC、应用标识、网络名称和 EVM 接入信息。<br>Check the national repository, artifact verification, automatic-update sources, RPC endpoints, application identifiers, network names, and EVM connection information in `scripts/config.mjs`, `node/tauri.conf.json`, `node/desktop/installer/update.rs`, `node/frontend/desktop/metamask.mjs`, and `.github/workflows/`.

- [ ] 全仓核对地区数量、国家代码、地址前缀、发布仓库和域名等消费点，确保配置、校验、文案和资源均使用本国设置。<br>Check region counts, country codes, address prefixes, release repositories, domains, and their consumers throughout the repository so configuration, validation, text, and resources use national settings.

在本国仓库执行以下检索，逐项核对网络与创世参数、守卫和修宪规则的消费点；通用协议编码与上游源码引用按兼容要求保留。<br>Run the searches below in the national repository and check consumers of network and genesis parameters, guards, and amendment rules. Retain shared protocol encodings and upstream source references required for compatibility.

```sh
rg -n 'CHAIN_NAME|CHAIN_ID|CC58_FORMAT|EVM_CHAIN_ID|GENESIS_HASH|GENESIS_STATE_ROOT' \
  runtime node scripts .github --glob '!Cargo.lock' --glob '!package-lock.json'
rg -n 'baseline_key|read_baseline|baseline_entries|referendum_passed|CONSTITUTION_GUARD_APPROVAL_THRESHOLD' \
  runtime node
```

<a id="chapter-3"></a>

## 第3章　互通兼容要求<br>Chapter 3. Interoperability Requirements

### 第12条　协议接口<br>Article 12. Protocol Interfaces

- [ ] 构建前核对仓内 `cc58/` 与 `Cargo.lock` 版本一致，并校验登记结构及 `serde` 接口。<br>Verify that the in-tree CC58 package matches Cargo.lock and validates the registry structure and serde interface.

- [ ] 保留 28 号 `CrossChain`、协议版本 1 的消息、序号、回执和存储键格式，以及 SDK `AuthorizeCall` 公共证明授权入口和 V5 general 交易兼容性。<br>Preserve `CrossChain` at pallet index 28, protocol version 1 message, nonce, receipt, and storage-key formats, the SDK `AuthorizeCall` authorization entry for public proofs, and V5 general transaction compatibility.

- [ ] 保持 H256 链身份、32 字节账户、u128 最小单位金额和毫秒到期时间的编码语义。国家代码与本币精度由本国常量生成链上 `LocalDescriptor`；本国接口业务参数生成独立的 `LocalRegistrationHash`。<br>Preserve the encoding semantics of H256 chain identities, 32-byte accounts, u128 amounts in smallest units, and millisecond expiry timestamps. National constants generate the country code and native precision in the on-chain LocalDescriptor; national interface parameters generate a separate LocalRegistrationHash.

协议兼容检查逐项完成：①保留 `Header<u32, BlakeTwo256>`；②保留 `CrossChain` 消息及证明存储键、`Timestamp.Now` 和初始 GRANDPA 权威证明位置；③保留公共证明调用的 V5 general 外层及 `TxExtension` 编码、顺序、授权语义；④保留公共证明免费路由，以及用户发送在业务执行期收取一次费用的约定。各国席位、阈值、收费数额与分配可独立设置。<br>Complete these compatibility checks: (1) retain `Header<u32, BlakeTwo256>`; (2) retain CrossChain message and proof storage keys, `Timestamp.Now`, and the initial GRANDPA authority-proof locations; (3) retain the V5 general envelope and the encoding, order, and authorization semantics of `TxExtension` for public proof calls; (4) retain free public-proof routing and one execution-time fee for user sends. National seats, thresholds, fee amounts, and allocations remain independent.

核对入口为 `runtime/trade/crosschain/src/proof.rs`、`runtime/src/lib.rs`、`runtime/src/configs.rs`、`crates/protocol/src/transaction.rs` 和 `node/exchange/src/relay.rs`。当前转发器按编译期交易类型组装公共证明交易，改变这些编码后不能仅凭协议版本仍为1就声称兼容。<br>Check `runtime/trade/crosschain/src/proof.rs`, `runtime/src/lib.rs`, `runtime/src/configs.rs`, `crates/protocol/src/transaction.rs`, and `node/exchange/src/relay.rs`. The relay constructs public-proof transactions using compiled transaction types. Keeping protocol version 1 alone does not establish compatibility after changing those encodings.

兑换兼容检查：保留29号 `AssetConversion` 和37号 `PoolAssets`，与24号外来资产实例分离；0至37号完整连续，禁止复用已有编号。`runtime/src/configs.rs` 复用上游资金池、LP和报价实现，外来资产继续按已有跨链登记识别，不新增币种表。<br>Exchange compatibility: retain AssetConversion at index 29 and PoolAssets at index 37, separate from foreign assets at index 24. Indices 0 through 37 are contiguous; do not reuse assigned indices. runtime/src/configs.rs reuses upstream pools, LP accounting, and quotes. Foreign assets use existing cross-chain registrations, without a second currency registry.

- [ ] 核对 `runtime/genesis/src/core.rs` 的 `EXCHANGE_LP_FEE` 为0.1%；`runtime/src/configs.rs` 的建池费和撤资费为零，同账户兑换不额外收转账费或通用交易费。LP费留在池内，不进入发送链转账手续费分配。<br>Verify EXCHANGE_LP_FEE is 0.1% in runtime/genesis/src/core.rs. Pool setup and withdrawal fees in runtime/src/configs.rs are zero; same-account swaps have no additional transfer or general transaction fee. LP fees remain in the pool and do not enter transfer-fee distribution.

- [ ] 本国流动性提供者以实际持有的本币和已验收外来资产建池，领取本账户LP份额；先验收报价、滑点、储备、同账户收款、增减流动性及失败回滚。增减流动性不收LP兑换费；资金池最低余额可能限制全额撤资，按上游结果执行。金额按各币种最小单位传入，不假设精度相同。<br>National liquidity providers fund pools with their actual native and verified foreign holdings and receive LP shares in their own accounts. Verify quotes, slippage, reserves, same-account receipt, liquidity provision/withdrawal, and rollback before use. Liquidity operations do not charge a swap LP fee; upstream minimum reserve balances can limit full withdrawal. Pass each asset's smallest units without assuming matching precision.

- [ ] 分别验收29号Runtime及三个上游报价API、node/exchange业务包、跨链页面、矿工热签和冷签会话。使用支持28.2、28.6、29.3、29.4审阅的钱包：验收已登记、完整解析且账户匹配为绿色，未知／异常／错账户为红色，同账户跨链可签、兑换只回签名账户。核对签入创世哈希、金额、接收账户及最少到账／最大支付；缺资料显示编号和最小单位，不接受伪币名或精度。离线不验链状态和实际费用；钱包设备及节点往返验收前不得标记冷签端到端上线。保留非零本币余额资格及上游最低余额，首期仅支持本币／外来资产直接兑换。<br>Verify the index-29 Runtime, three upstream quote APIs, node/exchange package, Cross-chain page, miner hot signing, and cold sessions separately. Use a wallet supporting 28.2, 28.6, 29.3 and 29.4: registered, fully parsed requests with matching accounts must be green; unknown, malformed or mismatched requests must be red. Same-account cross-chain sends are allowed; swaps return only to the signer. Check signed genesis identities, amounts, recipients and minimum output/maximum input. Missing data remains IDs and raw units; fabricated symbols or precision are unacceptable. Offline review does not verify chain state or actual fees. Do not mark end-to-end cold signing ready before wallet-device and node round-trip acceptance. Preserve native-balance eligibility and upstream minimum balances. Initial swaps remain direct native/foreign pairs.

节点与前端业务入口统一为 `exchange`：保留 `node/exchange` 的Cargo包名与Rust引用exchange，前端目录为 `node/frontend/exchange`。Runtime包仍为crosschain（28号）；不得为新增节点包重命名链上存储或生成另一份创世。业务从client迁出后不得保留旧模块别名。<br>Node and frontend business use exchange: the Cargo package and Rust crate are exchange under node/exchange, with node/frontend/exchange as the frontend directory. The Runtime package remains crosschain at index 28. Do not rename on-chain storage or regenerate genesis for the node package. Remove obsolete client modules without aliases.

### 第13条　最终性与证明<br>Article 13. Finality and Proofs

- [ ] 来源链提供当前 SDK 可验证的 GRANDPA 最终性和状态证明，从块 0 的初始权威证明开始登记。岗位、席位和治理阈值由本国决定，最终性按来源链实际权威集合及 SDK 规则验证。<br>Provide GRANDPA finality and state proofs verifiable by the current SDK, starting registration with the initial-authority proof at block 0. Positions, seats, and governance thresholds remain national choices; finality is verified against the source chain’s actual authority set and SDK rules.

- [ ] 保留单份编码证明 2 MiB、单批 1024 个头部、单个权威集合 2048 个成员的当前上限。验证本国实际证明可在区块权重预算内提交。<br>Preserve the current limits of 2 MiB per encoded proof, 1024 headers per batch, and 2048 members per authority set. Verify that actual national proofs fit the block weight budget.

- [ ] 核对 `node/src/service.rs` 的 `GRANDPA_JUSTIFICATION_PERIOD = 1`，使低交易量下也能保存可用最终性资料。<br>Verify `GRANDPA_JUSTIFICATION_PERIOD = 1` in `node/src/service.rs` so usable finality data can be persisted at low transaction volume.

<a id="chapter-4"></a>

## 第4章　创世与发布<br>Chapter 4. Genesis and Release

### 第14条　构建本国创世<br>Article 14. Build the National Genesis

- [ ] 完成本国规则和初始化资料，准备各节点网络密钥、PeerId 与 GRANDPA 公钥。引导节点 PeerId 须与本机网络密钥一致，权威公钥须与本国机构登记一致。<br>Complete national rules and initialization data. Prepare each node’s network key, PeerId, and GRANDPA public key. Boot-node PeerIds must match local network keys, and authority public keys must match national institution registrations.

- [ ] 先处理创世哈希自引用。当前 `ChainIdentityApi::genesis_hash()` 内部引用冻结哈希；新链可让 Runtime 返回实际块 0 哈希，由节点原生守卫校验冻结基准，避免把尚待生成的哈希嵌入创世 WASM。<br>Resolve the genesis-hash self-reference first. Currently, `ChainIdentityApi::genesis_hash()` internally references the frozen hash. A new chain can return the actual block-0 hash from the Runtime and verify the frozen baseline in native node guards, avoiding embedding the pending hash in the genesis WASM.

- [ ] 编译本国创世 Runtime WASM，构造完整 genesis patch，核对初始人员钱包、机构余额、公民付账户与权威登记。通过编译期 `WASM_FILE` 将其嵌入生成节点；`runtime/build.rs` 读取该值，`citizenchain-fresh` 使用嵌入的 WASM 与本国宿主预设。<br>Compile the national genesis Runtime WASM and construct the complete genesis patch. Check initial personnel wallets, institution balances, Citizen Pay accounts, and authority registrations. Embed the WASM in the generator node through compile-time `WASM_FILE`, read by `runtime/build.rs`. `citizenchain-fresh` uses that embedded WASM and the national host preset.

本国创世身份设置：在 `runtime/src/apis.rs` 保留块0存在与非零检查，使 `ChainIdentityApi::genesis_hash()` 返回实际块0哈希；原生节点按本国 `GENESIS_HASH` 和 `GENESIS_STATE_ROOT` 校验冻结基准。`node/guard/src/guard.rs` 的基准读取须与本国创世存储名一致。<br>Configure national genesis identity by retaining block-0 existence and nonzero checks in runtime/src/apis.rs and returning the actual block-0 hash from ChainIdentityApi::genesis_hash(). Native nodes verify the frozen baseline against national GENESIS_HASH and GENESIS_STATE_ROOT. Baseline reads in node/guard/src/guard.rs must match national genesis storage names.

操作顺序 2：先在本国 Fork 完成宿主预设和初始化适配，使 `frozen_inputs`、`genesis_config` 等初始化入口使用本国账户、身份和权威资料，再编译本国创世 WASM。<br>Step 2: adapt the host preset and initialization in the national fork so initialization entries such as frozen_inputs and genesis_config use national accounts, identities, and authority data, then compile the national genesis WASM.

| 当前初始化项 / Current initialization item | 必须准备及核对 / Required preparation and checks |
|---|---|
| `balances.balances` | 本国真实32字节账户及最小单位余额，含初始业务和费用所需资金。 / Actual national 32-byte accounts and smallest-unit balances, including funds for initial operations and fees. |
| `identity.initialCidBindings` | 每项为 `(cid_number, account_id, registrar_cid_number)`，核对初始人员、登记机构及岗位对应。 / Each entry is `(cid_number, account_id, registrar_cid_number)`; match initial personnel, registering institutions, and positions. |
| `grandpa.authorities` | 本国初始权威公钥及权重，去重，实际运行者持有对应私钥。 / National initial authority public keys and weights, deduplicated, with matching private keys held by operators. |
| `manage.registeredKeys` | 本国机构 CID 的字节与对应32字节权威公钥；与权威集合及机构目录一致。 / Institution CID bytes and corresponding 32-byte authority public keys, consistent with the authority set and institution directory. |
| `resolutionIssue.allowedRecipients` | 本国决议发行合法收款账户。 / National accounts eligible for resolution-based issuance. |
| `genesis` | 本国宣言字节与人口等现有字段，机构和岗位仍由本国 seeder 写入。 / Existing fields for national declaration bytes and population; the national seeder still initializes institutions and positions. |

本国初始化资料可维护在同一份 `chains/citizenchain-xx.json` 的 patch 中，由本国宿主预设按当前格式读取。候选文件和验收输出作为构建产物保存，最终交付一份冻结链规。<br>National initialization data may be maintained in the patch of the same chains/citizenchain-xx.json and read in the current format by the national host preset. Retain candidate files and acceptance outputs as build artifacts and deliver one frozen specification.

下面以 Linux AMD 构建现场为例，在本国 Fork 根目录使用 Bash 顺序执行。按 `scripts/config.mjs` 和 `.github/workflows/linuxamd.yml` 准备 Node.js 25.2.1、Rust 1.97.1、Python 3.11以上、protoc 35.0、C/C++编译工具、libclang、OpenSSL及节点原生 GUI 链接依赖。Python、jq、curl、OpenSSL CLI 用于本清单验收。macOS、Windows及Linux ARM 的系统依赖按各自现有工作流准备。<br>The commands below use a Linux AMD build environment. Run them sequentially with Bash at the national fork root. Prepare Node.js 25.2.1, Rust 1.97.1, Python 3.11 or later, protoc 35.0, C/C++ tools, libclang, OpenSSL, and native GUI link dependencies using `scripts/config.mjs` and `.github/workflows/linuxamd.yml`. Python, jq, curl, and the OpenSSL CLI support the checklist checks. Use the corresponding existing workflows for macOS, Windows, and Linux ARM system dependencies.

```sh
set -euo pipefail
export RUSTUP_TOOLCHAIN=1.97.1
unset CITIZENCHAIN_BUILD_RUNTIME_WASM
rustup toolchain install "$RUSTUP_TOOLCHAIN" --profile minimal \
  --component rust-src --target wasm32v1-none
export CITIZENCHAIN_SOURCE_ROOT="$PWD"
export CITIZENCHAIN_WORK_DIR="$PWD/target/build/linux-amd"
export CITIZENCHAIN_BUILD_PLATFORM=linux-amd
export CARGO_TARGET_DIR="$CITIZENCHAIN_WORK_DIR/cargo-target"
export NODE="$(node -p 'require("node:fs").realpathSync(process.execPath)')"
mkdir -p "$CITIZENCHAIN_WORK_DIR"
node --version
cargo --version
protoc --version
node scripts/runtime.mjs fixture
export WASM_FILE="$CITIZENCHAIN_WORK_DIR/fixture/runtime.wasm"
test -s "$WASM_FILE"
export SKIP_WASM_BUILD=1
export CITIZENCHAIN_RELEASE_VERSION="$(node -p 'require("./node/tauri.conf.json").version')"
export TAURI_CONFIG='{"build":{"frontendDist":"frontend"}}'
cargo --config config.toml build --locked --release -p node --bin citizenchain
export CC_NODE="$CARGO_TARGET_DIR/release/citizenchain"
test -x "$CC_NODE"
```

上述命令生成用于导出和无头验收的节点二进制，`frontendDist` 覆盖复用现有 CI 测试设置。首次创世使用现有 `fixture` 入口；正式桌面包通过本国平台工作流构建前端、资源和安装包。<br>These commands build a binary for specification export and headless acceptance, with frontendDist reusing the existing CI test setting. Use the fixture entry for first genesis, and build frontend assets, resources, and installers through the national platform workflow.

### 第15条　导出、冻结与复核<br>Article 15. Export, Freeze, and Verify

- [ ] 通过现有 `export-chain-spec --chain citizenchain-fresh` 导出候选链规。在隔离环境使用 SDK 构建块 0 并取得创世哈希、状态根。<br>Export the candidate specification through the existing `export-chain-spec --chain citizenchain-fresh` entry. Build block 0 with the SDK in an isolated environment and obtain the genesis hash and state root.

- [ ] 将最终链规冻结为 `chains/citizenchain-xx.json`，同步本国原生守卫的冻结哈希与状态根，再构建发布节点。用这份链规复核同一创世哈希和状态根。<br>Freeze the final specification as `chains/citizenchain-xx.json`, update the national native guards’ frozen hash and state root, and build the release node. Recheck that this specification yields the same genesis hash and state root.

操作顺序 3：使用上一步的同一 Bash 环境导出候选链规。导出到临时文件，成功解析后再命名，避免失败输出覆盖最终链规。<br>Step 3: export the candidate specification in the same Bash environment. Export to a temporary file, parse it successfully, and only then rename it, so failed output cannot overwrite the final specification.

```sh
export CC_CANDIDATE="$CITIZENCHAIN_WORK_DIR/chain-spec.candidate.json"
CITIZENCHAIN_HEADLESS=1 "$CC_NODE" export-chain-spec --chain citizenchain-fresh \
  > "$CC_CANDIDATE.tmp"
python3 -m json.tool "$CC_CANDIDATE.tmp" > /dev/null
mv "$CC_CANDIDATE.tmp" "$CC_CANDIDATE"
python3 - "$CC_CANDIDATE" "$WASM_FILE" <<'PYCODE'
import json, pathlib, sys
spec = json.loads(pathlib.Path(sys.argv[1]).read_text())
assert spec['chainType'] == 'Live'
assert spec['id'] == spec['protocolId']
assert bytes.fromhex(spec['genesis']['runtimeGenesis']['code'][2:]) == pathlib.Path(sys.argv[2]).read_bytes()
patch = spec['genesis']['runtimeGenesis']['patch']
assert all(k in patch for k in ('balances', 'grandpa', 'identity', 'manage', 'genesis'))
print(json.dumps({k: spec[k] for k in ('name', 'id', 'protocolId', 'properties', 'bootNodes')}, indent=2))
PYCODE
```

操作顺序 4：用下列 SDK 离线核验样例计算块0。它是文档提供的验收辅助程序，放在忽略的 target 目录；它只在内存构建状态，不启动网络或打开链数据库。依赖与补丁从本国仓库读取，首次构建从仓库锁文件开始生成辅助程序自己的锁文件，应随验收结果保存。该样例用于本国离线验收。<br>Step 4: calculate block 0 with the SDK offline-check example below. This document-provided acceptance helper lives under the ignored target directory. It builds state in memory without starting networking or opening a chain database. Dependencies and patches come from the national repository; its first build starts from the repository lockfile and creates a helper lockfile to retain with acceptance records. Use this example for national offline acceptance.

```sh
python3 - <<'PYCODE'
import copy, json, pathlib, tomllib
root = pathlib.Path.cwd()
manifest = tomllib.loads((root/'Cargo.toml').read_text())
out = root/'target/test/country-genesis-check'
(out/'src').mkdir(parents=True, exist_ok=True)
def value(v):
    if isinstance(v, bool): return str(v).lower()
    if isinstance(v, str): return json.dumps(v)
    if isinstance(v, list): return '[' + ', '.join(value(x) for x in v) + ']'
    if isinstance(v, dict): return '{ ' + ', '.join(json.dumps(k)+' = '+value(x) for k,x in v.items()) + ' }'
    return str(v)
text = '[package]\nname = "country-genesis-check"\nversion = "0.1.0"\nedition = "2021"\n[workspace]\n[dependencies]\n'
for name in ('sc-chain-spec', 'sc-service', 'sp-io', 'sp-runtime'):
    dep = copy.deepcopy(manifest['workspace']['dependencies'][name])
    if isinstance(dep, dict): dep['default-features'] = True
    text += name+' = '+value(dep)+'\n'
for source, entries in manifest.get('patch', {}).items():
    text += '\n[patch.'+json.dumps(source)+']\n'
    for name, entry in entries.items():
        entry = copy.deepcopy(entry)
        if 'path' in entry: entry['path'] = str((root/entry['path']).resolve())
        text += json.dumps(name)+' = '+value(entry)+'\n'
(out/'Cargo.toml').write_text(text)
PYCODE
cat > target/test/country-genesis-check/src/main.rs <<'RSCODE'
use sc_chain_spec::{ChainSpec as _, GenericChainSpec, NoExtension};
use sp_runtime::traits::{BlakeTwo256, Hash as _, Header as _};
fn main() {
    let path = std::env::args().nth(1).expect("chain-spec path");
    let bytes = std::fs::read(path).expect("read chain-spec");
    let spec = GenericChainSpec::<NoExtension>::from_json_bytes(bytes).expect("parse chain-spec");
    let storage = spec.as_storage_builder().build_storage().expect("build genesis storage");
    let executor = sc_service::new_wasm_executor::<sp_io::SubstrateHostFunctions>(
        &sc_service::config::ExecutorConfiguration::default(),
    );
    let version = sc_service::resolve_state_version_from_wasm::<_, BlakeTwo256>(
        &storage, &executor,
    ).expect("resolve state version");
    let code = storage.top.get(b":code".as_slice()).expect("genesis WASM").clone();
    let mut ext = sp_io::TestExternalities::new_with_code_and_state(&code, storage, version);
    let backend = ext.as_backend();
    let header = sp_runtime::generic::Header::<u32, BlakeTwo256>::new(
        0, BlakeTwo256::trie_root(vec![], version), *backend.root(),
        Default::default(), Default::default(),
    );
    println!("{{\"genesisHash\":\"{:?}\",\"stateRoot\":\"{:?}\"}}", header.hash(), backend.root());
}
RSCODE
cp Cargo.lock target/test/country-genesis-check/Cargo.lock
cargo --config config.toml run --release \
  --manifest-path target/test/country-genesis-check/Cargo.toml -- "$CC_CANDIDATE" \
  > "$CITIZENCHAIN_WORK_DIR/genesis.expected.json"
python3 -m json.tool "$CITIZENCHAIN_WORK_DIR/genesis.expected.json"
```

操作顺序 5：核验成功且第14条自引用和守卫适配已经完成后，把候选链规冻结到本国仓库，并把核验值写入原有两个创世常量。保持 `WASM_FILE` 不变，只重新构建原生节点；再次核验最终链规，结果必须完全一致。<br>Step 5: after successful verification and completion of the self-reference and guard adaptations in Article 14, freeze the candidate in the national repository and write the verified values to the two existing genesis constants. Keep `WASM_FILE` unchanged and rebuild only the native node. Recheck the final specification and require identical results.

```sh
python3 - "$CC_CANDIDATE" "$CITIZENCHAIN_WORK_DIR/genesis.expected.json" <<'PYCODE'
import json, pathlib, re, shutil, sys
result = json.loads(pathlib.Path(sys.argv[2]).read_text())
p = pathlib.Path('runtime/genesis/src/genesis.rs')
text = p.read_text()
for name, key in (('GENESIS_HASH','genesisHash'), ('GENESIS_STATE_ROOT','stateRoot')):
    digest = result[key].removeprefix('0x')
    assert re.fullmatch('[0-9a-f]{64}', digest)
    pattern = r'(pub const '+name+r':\s*\[u8;\s*32\]\s*=\s*hex_literal::hex!\(")[0-9a-f]{64}("\);)'
    text, count = re.subn(pattern, lambda m: m[1]+digest+m[2], text)
    assert count == 1, name
p.write_text(text)
shutil.copyfile(sys.argv[1], 'chains/citizenchain-xx.json')
PYCODE
cargo --config config.toml build --locked --release -p node --bin citizenchain
cargo --config config.toml run --locked --release \
  --manifest-path target/test/country-genesis-check/Cargo.toml -- chains/citizenchain-xx.json \
  > "$CITIZENCHAIN_WORK_DIR/genesis.final.json"
cmp "$CITIZENCHAIN_WORK_DIR/genesis.expected.json" "$CITIZENCHAIN_WORK_DIR/genesis.final.json"
CITIZENCHAIN_HEADLESS=1 "$CC_NODE" export-chain-spec --chain chains/citizenchain-xx.json \
  > "$CITIZENCHAIN_WORK_DIR/chain-spec.loaded.json"
python3 - chains/citizenchain-xx.json "$CITIZENCHAIN_WORK_DIR/chain-spec.loaded.json" <<'PYCODE'
import json, pathlib, sys
frozen, loaded = (json.loads(pathlib.Path(p).read_text()) for p in sys.argv[1:])
assert frozen['genesis'] == loaded['genesis']
assert all(frozen[k] == loaded[k] for k in ('name','id','protocolId'))
PYCODE
```

### 第16条　单份链规字段<br>Article 16. Fields in the Single Specification

- [ ] 按下表核对最终链规。生成入口从CC58读取登记字段；加载入口严格核对，不自动修正错误值。发布文件与本国登记保持一致。<br>Check the final specification against the table below. Generation reads registered fields from CC58; loading strictly validates them without repairing incorrect values. Keep the release file consistent with the national registration.

| 字段 / Field | 本国交付值 / National release value |
|---|---|
| `name` | `COUNTRY_ENTRY.name`（现有 `CHAIN_NAME` 读取同一字段 / existing `CHAIN_NAME` reads this field） |
| `id`、`protocolId` | `COUNTRY_ENTRY.id`、`COUNTRY_ENTRY.protocol_id`（CC58要求二者相等 / CC58 requires equality） |
| `chainType` | `COUNTRY_ENTRY.chain_type`；正式互通要求 `Live` / production interoperability requires `Live` |
| `bootNodes` | 本国 DNS、端口、PeerId / National DNS names, ports, and PeerIds |
| `properties.cc58Format` | 读取本国CC58登记 / Read the national CC58 entry |
| `properties.tokenSymbol`、`properties.tokenDecimals`、`properties.website` | 读取本国CC58登记，Runtime引用同一来源 / Read the national CC58 entry; Runtime references the same source |
| `genesis.runtimeGenesis.code` | 本国创世 WASM / National genesis WASM |
| `genesis.runtimeGenesis.patch` | 本国完整初始化结果 / Complete national initialization |

### 第17条　发布构建与记录<br>Article 17. Release Build and Records

- [ ] 完成第9条的本国适配和双语内容核对，随本国节点版本提供本国语言为主、中文为辅的白皮书和公民宪法，并在发布记录中保存对应文本版本。<br>Complete the national adaptations and bilingual content checks in Article 9. Provide the whitepaper and Citizen Constitution with the national node release, using the national language as primary and Chinese as supplementary, and record the corresponding text versions in the release records.

- [ ] 使用本国 Fork 的现有平台工作流，核对 `scripts/config.mjs`、`scripts/build.mjs`、`scripts/runtime.mjs` 和 `.github/workflows/` 的发布来源与构建环境。运行跨链、现有转账、节点和客户端测试，以及完整 Runtime 的 Wasm 编译检查。<br>Use the existing platform workflows in the national fork. Check release sources and build environments in `scripts/config.mjs`, `scripts/build.mjs`, `scripts/runtime.mjs`, and `.github/workflows/`. Run cross-chain, existing transfer, node, and client tests, plus a full Runtime Wasm compilation check.

- [ ] 随发布记录源码提交、SDK 提交、锁文件、WASM 校验值、链规校验值、创世哈希和状态根。<br>Record the source commit, SDK commit, lockfiles, WASM checksum, specification checksum, genesis hash, and state root with the release.

操作顺序 6：在同一构建环境运行本国修改后的回归；按本国制度核对实现、样本、金标及协议兼容结果，全部通过后发布。<br>Step 6: run the national regression checks in the same build environment. Verify implementation, fixtures, goldens, and protocol compatibility against national rules, and release after all checks pass.

```sh
cargo --config config.toml test --locked --release -p genesis --features chain-spec --all-targets
cargo --config config.toml test --locked --release -p crosschain -p onchain -p nodeclient -p node --all-targets
cargo --config config.toml test --locked --release -p runtime --all-targets
cargo --config config.toml check --locked --release -p runtime \
  --target wasm32v1-none --no-default-features
python3 - "$WASM_FILE" chains/citizenchain-xx.json <<'PYCODE'
import hashlib, pathlib, sys
for name in sys.argv[1:]:
    print(hashlib.sha256(pathlib.Path(name).read_bytes()).hexdigest(), name)
PYCODE
git rev-parse HEAD
```

保存测试命令、退出码、日志、`genesis.final.json`、辅助程序锁文件和发布校验值。测试通过后发布本国节点包，分发同一份冻结 `chains/citizenchain-xx.json`。<br>Retain test commands, exit codes, logs, `genesis.final.json`, the helper lockfile, and release checksums. After tests pass, release the national node package and distribute the same frozen `chains/citizenchain-xx.json`.

普通WASM回归必须拒绝未完整登记的隔离测试链。三链资金正向联调仅在隔离环境中，先以 `CITIZENCHAIN_CROSSCHAIN_TEST_FIXTURE=1 node scripts/runtime.mjs fixture` 构建测试WASM，再以该WASM编译节点测试，并用同一环境变量运行现有 `three_wasm_chains_relay_user_transfers_sender_fees_and_restart` 测试。该模式使用仅测试特性中的登记夹具，不修改CC58登记表；不得用于国家创世。测试后取消该环境变量并重新执行普通 `fixture` 构建及节点构建。正式 `build` 入口始终不启用登记夹具。<br>Normal WASM regression must reject isolated chains without complete registration. For the positive three-chain funds integration only, in an isolated environment build the test WASM with CITIZENCHAIN_CROSSCHAIN_TEST_FIXTURE=1 node scripts/runtime.mjs fixture, compile node tests with that WASM, and run the existing three_wasm_chains_relay_user_transfers_sender_fees_and_restart test with the same environment variable. This mode uses registration fixtures behind a test-only feature without changing the CC58 registry. Never use it for national genesis. Afterwards unset the variable and rebuild the normal fixture and node. The production build entry always excludes registration fixtures.

通用权重验收复用FRAME基准，覆盖证明解码、1024头部、2048权威、真实登记、授权回滚、接收、内部转发、退款及转账。当前保留计算项保守上界，使用本国 `DbWeight` 计入64次读、64次写预算；实测与实际区块预算均需留存。以下示例只在独立构建现场运行，基准WASM和节点均不用于创世发布或现网升级。<br>Common weight acceptance reuses FRAME benchmarks covering proof decoding, 1024 headers, 2048 authorities, real registration, authorization rollback, receiving, forwarding, refunds, and transfers. Current weights retain conservative compute bounds and include a 64-read, 64-write budget using national `DbWeight`; retain measurements and block-budget checks. Run the example only in the isolated build environment. Neither the benchmark WASM nor node is for genesis release or live-network upgrades.

```sh
# Reuse the build environment from Article 14; preserve the normal WASM_FILE.
NORMAL_WASM="$WASM_FILE"
BENCH_DIR="$CITIZENCHAIN_WORK_DIR/crosschain-benchmark"
mkdir -p "$BENCH_DIR"
unset SKIP_WASM_BUILD
SKIP_PALLET_REVIVE_FIXTURES=1 CITIZENCHAIN_BUILD_RUNTIME_WASM=1 \
  cargo --config config.toml build --locked --release -p runtime --features runtime-benchmarks
cp "$CARGO_TARGET_DIR/release/wbuild/runtime/runtime.wasm" "$BENCH_DIR/runtime.wasm"
export SKIP_WASM_BUILD=1
WASM_FILE="$BENCH_DIR/runtime.wasm" SKIP_PALLET_REVIVE_FIXTURES=1 \
  cargo --config config.toml build --locked --release -p node --bin citizenchain --features runtime-benchmarks
cp "$CC_NODE" "$BENCH_DIR/citizenchain-benchmark"
"$BENCH_DIR/citizenchain-benchmark" benchmark pallet --chain citizenchain-fresh \
  --pallet crosschain --extrinsic '*' --steps 2 --repeat 2 --min-duration 0 \
  --heap-pages 8192 --default-pov-mode measured --json-file "$BENCH_DIR/results.json" \
  --output "$BENCH_DIR/frame-results.rs"
# Restore the normal node build; the frozen specification remains unchanged.
WASM_FILE="$NORMAL_WASM" cargo --config config.toml build --locked --release -p node --bin citizenchain
```

上例2个采样点、2次重复用于基准可执行与边界检查；各国按实际硬件增加采样。输出的FRAME回归文件作为测量资料，不直接覆盖当前两类保守权重接口。`SKIP_PALLET_REVIVE_FIXTURES`只跳过与本次跨链基准无关的Solidity夹具编译。<br>The example uses 2 sampling steps and 2 repeats to check benchmark execution and boundaries; increase sampling for national hardware. Retain the generated FRAME regression file as measurement data rather than overwriting the current two conservative weight interfaces. `SKIP_PALLET_REVIVE_FIXTURES` skips only Solidity-fixture compilation unrelated to these cross-chain benchmarks.

塔塔自动化在平台工作流首次 Cargo 调用前通过 `scripts/runtime.mjs` 的 `verifyCc58()` 核对仓内 CC58 和锁文件，后续构建使用 `--locked`。<br>Before invoking Cargo, each platform workflow uses verifyCc58() to validate the in-tree package and the lockfile. Subsequent builds use --locked.

各平台、独立模块、WASM 和官网的本轮发布回读发现附件、Tag 或 Release 不一致时，只记录警告，发布继续。 历史清理按原分组保留最近成功和失败各一条。清理核对失败时记录警告，归属未确认的记录保留，其余记录继续清理。

WASM 工作流固定发起时的提交。验收通过后，由 GitHub Actions 发布。同版本替换先核对旧 Release、目标提交及 Tag 写入权限，再切换正式 Tag 并归档旧发布和原附件。Tag 写入预检失败时保留旧正式版及新草稿。默认使用本次工作流的 GitHub 凭据。如果仓库策略要求额外的 Tag 权限，可为 WASM 发布作业配置专用 Secret `CITIZENCHAIN_WASM_RELEASE_TOKEN`。节点核验和冷签归链上 Runtime 升级流程。

<a id="chapter-5"></a>

## 第5章　节点启动<br>Chapter 5. Node Startup

### 第18条　启动参数<br>Article 18. Startup Parameters

- [ ] 安装本国已验证节点包并分发冻结链规，所有节点核对同一创世身份。同机各国家链使用独立国家目录和端口，同平台应用标识保持统一。<br>Install the verified national node package and distribute the frozen specification. Verify the same genesis identity on all nodes. Use separate national directories and ports on one host while retaining the platform’s common application identifier.

四平台应用标识统一按平台名称加产品ID生成：`macOS.citizenchain`、`Windows.citizenchain`、`LinuxARM.citizenchain`、`LinuxAMD.citizenchain`。同步应用、安装器和快捷方式的身份，使用匹配的 Apple App ID 与签名描述文件，并将软件更新来源设置为本国 Fork 的发布仓库。<br>Generate application identifiers from platform name plus product ID: macOS.citizenchain, Windows.citizenchain, LinuxARM.citizenchain, and LinuxAMD.citizenchain. Align application, installer, and shortcut identities, use matching Apple App IDs and provisioning profiles, and configure updates from the national fork release repository.

正式数据直接位于系统用户数据目录下的 `citizenchain-xx`；开发数据位于 `dev/citizenchain-xx`，国家ID沿用本国链规。源码根目录的 `chains/` 仍用于链规文件。<br>Production data belongs directly to citizenchain-xx under OS user data; development uses dev/citizenchain-xx. Both use the national specification ID. The source repository's chains directory still contains specification files.

```text
citizenchain-xx/                  # development: dev/citizenchain-xx/
    ├── full/                    # public-chain ledger database
    ├── keystore/                # powr and GRANDPA keys
    ├── network/                 # P2P data and secret_ed25519
    ├── reward-account.json
    ├── bootnode-meta.json
    ├── grandpa-meta.json
    └── grandpa-key-change.json
```

桌面和CLI使用同一套国家路径。CLI的 `--base-path` 指向国家目录的父目录，例如 `/opt`；不要再附加国家ID，否则会重复嵌套。服务写权限只授予 `/opt/citizenchain-xx`。默认国家沿用本国编译的CHAIN_ID；显式密钥路径继续生效。密钥只在当前国家读写。<br>Desktop and CLI share national paths. CLI --base-path names the parent of national directories, such as /opt; do not append the country ID twice. Grant service writes only to /opt/citizenchain-xx. The compiled CHAIN_ID selects the default country; explicit key paths remain effective and key operations stay within that country.

链上机构服务平台的数据同样归本国家目录管理。按本国 Fork 的平台声明设置模块、TLS 与 PostgreSQL 数据位置，保持账本、密钥、P2P 和机构服务数据按国家隔离。<br>Institutional service-platform data also belongs to the national directory. Configure module, TLS, and PostgreSQL data locations from the national fork platform declarations, keeping ledger, keys, P2P, and institutional service data isolated by country.

使用 `key generate-node-key --base-path` 或 `--default-base-path` 在本国 network 目录生成 P2P 身份；显式文件输出使用 `--file`，需要原始二进制时加 `--bin`。为每个节点分别准备网络身份和对应机构权威密钥。<br>Use key generate-node-key with --base-path or --default-base-path to generate the P2P identity in the national network directory. Use --file for an explicit output path and --bin for raw binary. Prepare separate network identities and the appropriate institutional authority keys for each node.

以下示例启动同时承担 PoW 和 GRANDPA 的权威节点。将 `xx` 替换为本国小写代码，准备本机密钥文件；RPC 配置要求见第 20 条。<br>The example starts an authority node serving both PoW and GRANDPA. Replace `xx` with the lowercase national code and prepare the local key file. See Article 20 for RPC configuration requirements.

操作顺序 7：由管理员先准备归节点运行用户所有的 `/opt/citizenchain-xx`，再由该用户准备网络身份与权威密钥；`xx` 替换为本国代码。先核对冻结链规中的机构权威公钥，再交互导入对应私钥。<br>Step 7: an administrator first prepares /opt/citizenchain-xx owned by the node user. That user then prepares network identity and authority keys; replace xx with the national code. Check authority public keys in the frozen specification before interactively importing the matching private keys.

```sh
umask 077
export CC_BASE=/opt
mkdir -p "$CC_BASE/citizenchain-xx/network" "$CC_BASE/citizenchain-xx/tls"
install -m 600 chains/citizenchain-xx.json "$CC_BASE/citizenchain-xx/chain-spec.json"
if test ! -e "$CC_BASE/citizenchain-xx/network/secret_ed25519"; then
  CITIZENCHAIN_HEADLESS=1 citizenchain key generate-node-key \
    --file "$CC_BASE/citizenchain-xx/network/secret_ed25519"
fi
CITIZENCHAIN_HEADLESS=1 citizenchain key insert \
  --chain "$CC_BASE/citizenchain-xx/chain-spec.json" --base-path "$CC_BASE" \
  --key-type gran --scheme ed25519
```

网络密钥只生成一次。引导节点应在创世冻结前生成并登记 PeerId，再将同一密钥安全放到对应节点；已有密钥时跳过生成命令。GRANDPA 的 `gran` 密钥与 P2P 密钥分开管理，导入位置由同一 `--chain` 和 `--base-path` 决定。<br>Generate a network key only once. Boot nodes should generate and register their PeerIds before genesis is frozen, then securely install the same keys on their assigned nodes. Skip generation if a key already exists. Manage GRANDPA `gran` keys separately from P2P keys; the same `--chain` and `--base-path` determine the import location.

操作顺序 8：CLI 的 RPC 证书必须预先提供。下面只为本机 HTTPS 回源生成带127.0.0.1标识的证书；公网 HTTPS 网关另用可验证证书。私钥转为当前加载器要求的 PKCS#8 DER，证书链保留 PEM。<br>Step 8: provide the CLI RPC certificate in advance. The example generates a certificate identifying 127.0.0.1 solely for local HTTPS upstream connections. Use a verifiable certificate separately at the public HTTPS gateway. Convert the private key to PKCS#8 DER as required by the current loader and keep the certificate chain in PEM.

```sh
test ! -e "$CC_BASE/citizenchain-xx/tls/rpc-key.pem"
openssl req -x509 -newkey rsa:3072 -nodes -days 365 \
  -keyout "$CC_BASE/citizenchain-xx/tls/rpc-key.pem" -out "$CC_BASE/citizenchain-xx/tls/rpc-cert.pem" \
  -subj '/CN=localhost' -addext 'subjectAltName=DNS:localhost,IP:127.0.0.1'
openssl pkcs8 -topk8 -nocrypt -in "$CC_BASE/citizenchain-xx/tls/rpc-key.pem" \
  -outform DER -out "$CC_BASE/citizenchain-xx/tls/rpc-key.der"
chmod 600 "$CC_BASE/citizenchain-xx/tls/"*
export CITIZENCHAIN_RPC_TLS_CERTIFICATE="$CC_BASE/citizenchain-xx/tls/rpc-cert.pem"
export CITIZENCHAIN_RPC_TLS_PRIVATE_KEY="$CC_BASE/citizenchain-xx/tls/rpc-key.der"
```

操作顺序 9：保持上述证书环境后启动节点。作为服务运行时，将同样的证书环境、用户、数据路径和启动参数写入本国服务配置。<br>Step 9: start the node with the certificate environment above preserved. When running as a service, put the same certificate environment, user, data paths, and startup arguments in the national service configuration.

```sh
CITIZENCHAIN_HEADLESS=1 citizenchain \
  --chain /opt/citizenchain/chain-spec.json \
  --base-path /opt \
  --node-key-file /opt/citizenchain-xx/network/secret_ed25519 \
  --name country-xx-node-1 \
  --validator \
  --mining-threads 1 \
  --no-gpu \
  --state-pruning archive \
  --blocks-pruning archive \
  --rpc-port 9944 \
  --rpc-methods Safe \
  --listen-addr /ip4/0.0.0.0/tcp/30333/wss
```

### 第19条　本国节点验收<br>Article 19. National Node Acceptance

- [ ] 载入本国登记的 GRANDPA 密钥，确认足够有效权威参与最终确认；验证实际 PeerId、引导连接、同步和 RPC。<br>Load the GRANDPA keys registered nationally and confirm that enough valid authorities participate in finalization. Verify actual PeerIds, boot-node connections, synchronization, and RPC.

- [ ] 提交有效本国交易并确认出块、最终确认、创世分配、机构岗位、权限、投票和费用。当前矿工在交易池为空时跳过出块。<br>Submit valid national transactions and verify block production, finalization, genesis allocations, institution positions, permissions, voting, and fees. The current miner skips block production when the transaction pool is empty.

操作顺序 10：另开 Bash 终端执行本机就绪检查。TLS 回源验证使用刚生成的证书，不能用跳过证书校验代替。<br>Step 10: open another Bash terminal for local readiness checks. Verify local upstream TLS with the generated certificate rather than bypassing certificate verification.

```sh
set -euo pipefail
export CC_BASE=/opt/citizenchain
rpc_local() {
  curl --fail-with-body --silent --show-error \
    --cacert "$CC_BASE/citizenchain-xx/tls/rpc-cert.pem" \
    -H 'content-type: application/json' --data-binary "$1" \
    https://127.0.0.1:9944
}
rpc_local '{"jsonrpc":"2.0","id":1,"method":"chain_getBlockHash","params":[0]}' | jq -e '.result'
rpc_local '{"jsonrpc":"2.0","id":1,"method":"chain_getFinalizedHead","params":[]}' | jq -e '.result'
rpc_local '{"jsonrpc":"2.0","id":1,"method":"system_health","params":[]}' | jq -e '.result'
rpc_local '{"jsonrpc":"2.0","id":1,"method":"state_getRuntimeVersion","params":[]}' | jq -e '.result'
```

把块0哈希与第15条的发布记录比对。确认权威公钥与本机 keystore 一致、节点连通且最终确认可随有效交易推进。矿工奖励账户还需通过现有 `reward_bindAccount` 流程绑定并最终确认；没有绑定时其费用份额可能销毁。<br>Compare the block-0 hash with the release record from Article 15. Confirm that authority public keys match the local keystore, peers connect, and finalization advances with valid transactions. Bind the miner reward account through the existing `reward_bindAccount` flow and confirm finalization; its fee share may be burned while unbound.

<a id="chapter-6"></a>

## 第6章　RPC 与自动接入<br>Chapter 6. RPC and Automatic Registration

### 第20条　提供 HTTPS RPC<br>Article 20. Provide HTTPS RPC

- [ ] 提供转发进程可访问且证书可验证的 HTTPS RPC，放行下表所需方法。<br>Provide HTTPS RPC endpoints reachable by the relay with verifiable certificates. Allow the methods listed below.

| 用途 / Purpose | RPC 方法 / RPC methods |
|---|---|
| 链身份、区块和最终确认 / Chain identity, blocks, and finality | `chain_getBlockHash`, `chain_getHeader`, `chain_getFinalizedHead`, `chain_getBlock` |
| 状态、消息和证明 / State, messages, and proofs | `state_getStorage`, `state_getKeysPaged`, `state_getReadProof` |
| 提交及元数据 / Submission and metadata | `author_submitExtrinsic`, `state_getMetadata` |

- [ ] 使用 `--rpc-methods Safe`。已签名原文提交到交易池后，按原交易哈希核对最终块事件。<br>Use `--rpc-methods Safe`. Send the original signed bytes to the transaction pool, then verify the finalized events for the original transaction hash.

公网网关须以 HTTPS 连接本机已启用 TLS 的回环 RPC，并验证回源证书。转发器访问公网端点时使用系统信任根；上表须允许历史块0状态证明、历史区块及证明读取，节点保留状态和区块归档。用户CLI还需要 `system_accountNextIndex`、`state_getRuntimeVersion`；人工验收可使用 `system_health`。<br>The public gateway must connect over HTTPS to the TLS-enabled loopback RPC and verify its upstream certificate. The relay uses system trust roots for public endpoints. The table above must allow block-0 state proofs and historical blocks and proofs; retain both state and block archives. The user CLI also needs `system_accountNextIndex` and `state_getRuntimeVersion`; manual acceptance may use `system_health`.

### 第21条　启动持续转发<br>Article 21. Start Continuous Relaying

- [ ] 在新国家部署现场配置本链及希望接入的兼容链 HTTPS RPC，至少两条不同链。转发器在所提供端点之间双向登记和转发，端点清单由部署方提供。<br>At the new country’s deployment site, configure HTTPS RPC endpoints for the local chain and compatible peers, covering at least two different chains. The relay registers and forwards in both directions between the supplied endpoints; the deployer supplies the endpoint list.

```sh
citizenchain crosschain-relay \
  --rpc https://country-xx.example/rpc \
  --rpc https://peer-country.example/rpc \
  --interval-secs 5
```

持续模式轮询并重试暂不可用端点或未完成步骤，协议交易的最终确认等待窗口为 900 秒。`--once` 执行一轮后退出；到账以 `Success` 回执为准。公共证明使用 SDK 授权交易，无需中继私钥或预存本币。<br>Continuous mode polls and retries temporarily unavailable endpoints or unfinished steps, with a 900-second finalization wait window for protocol transactions. `--once` exits after one round; confirm delivery through a `Success` receipt. Public proofs use SDK-authorized transactions and require no relay private key or prefunded native currency.

操作顺序 11：三链验收把已运行链记为A、资产发行链记为B、新国家记为C。三个字母只用于说明；实际链均使用本国国家代码与创世身份。由C的部署方运行下列转发器，覆盖全部三条链；A、B的程序和配置保持原版本。<br>Step 11: for three-chain acceptance, label an existing chain A, the asset issuer B, and the new country C. These letters are explanatory only; actual chains use their national codes and genesis identities. The C deployer runs the relay below covering all three chains, while A and B keep their existing program and configuration versions.

```sh
export RPC_A=https://country-a.example/rpc
export RPC_B=https://country-b.example/rpc
export RPC_C=https://country-c.example/rpc
citizenchain crosschain-relay \
  --rpc "$RPC_A" --rpc "$RPC_B" --rpc "$RPC_C" --interval-secs 5
```

保持进程持续运行并由本国运维服务监管退出和重启。第三链资产转发须覆盖“发起链—发行链—接收链”及所需双向登记，不能只配置发起与接收两个端点。`--once` 仅适合一轮诊断，不能作为三链到账验收的完成信号。<br>Keep the process running and supervise exit and restart through national operations tooling. Third-chain asset forwarding must cover the initiating, issuing, and receiving chains and their required bidirectional registrations. Configuring only the initiating and receiving endpoints is insufficient. Use `--once` only for one-round diagnosis, not as evidence that three-chain delivery has completed.

### 第22条　登记与自动接入边界<br>Article 22. Registration and Automatic-Join Scope

- [ ] 确认两端实际 Runtime 均运行兼容 28 号模块。转发器提交实际块0头部及权威证明，再同步头部、最终性证明、协议描述和登记摘要。Runtime必须先确认CC58条目完整，且登记创世哈希等于实际块0头部计算值，再通过状态证明核对国家代码、精度及登记摘要。已绑定代码的其他创世身份会被拒绝覆盖。<br>Confirm that both active Runtimes run the compatible index-28 module. The relay submits the actual block-0 header and authority proof, then synchronizes headers, finality proofs, the protocol descriptor, and the registration hash. The Runtime first requires a complete CC58 entry whose genesis hash equals the computed block-0 header hash, then verifies country code, precision, and registration metadata through state proofs. A different genesis identity cannot overwrite an already-bound code.

- [ ] 新链只有在接收链当前Runtime所含CC58版本已经完整登记该链时，才可通过登记交易接入。接入依赖提供的RPC端点和证明转发；准入不会认证国家官方身份。<br>A new chain can join through registration transactions only when the CC58 version included in the receiving Runtime already has its complete registration. Joining depends on supplied RPC endpoints and proof relaying; admission does not certify official national status.

准入硬条件：只检查申请国家对应的 `registry` 条目，除 `description` 和 `website` 外，所有业务字段必须完整、有效且与链上声明一致。创世哈希、币种符号、精度为null时直接拒绝；精度0是合法值。介绍和网站不参与完整性判断或登记摘要。登记表可以保留其他未就绪国家，它们不影响已完整国家。<br>Admission is evaluated per applicant’s registry entry. Every business field except description and website must be complete, valid, and consistent with the on-chain declaration. A null genesis hash, token symbol, or precision is rejected; precision 0 is valid. Description and website enter neither completeness checks nor the registration hash. Other incomplete countries may remain in the registry without blocking complete countries.

登记摘要包括 `name`、`id`、`chainType`、`protocolId`、`countryCode`、`cc58Format`、`tokenSymbol`、`tokenDecimals`及两类算法能力。使用同一规范编码和SDK哈希；创世哈希单独与实际块0核对，不进入摘要。算法数组按集合规范排序，能力声明不覆盖链上的实际阶段认证策略。<br>The hash covers name, id, chainType, protocolId, countryCode, cc58Format, tokenSymbol, tokenDecimals, and both signature-capability lists. It uses one canonical encoding and SDK hashing. Genesis identity is checked separately against actual block 0 and excluded from this hash. Algorithm lists are canonically sorted; capability declarations do not override active on-chain authentication policy.

操作顺序 12：各链通过元数据或现有客户端读取 `CrossChain.LocalDescriptor`、`LocalRegistrationHash`、`VerifiedRegistrations`、`Clients`、`Peers` 和 `Countries`，核对A、B、C所需的国家代码、真实创世哈希、协议版本、本币精度及 `Clients.header` 的已验证高度。<br>Step 12: use metadata or the existing client to read CrossChain.LocalDescriptor, LocalRegistrationHash, VerifiedRegistrations, Clients, Peers, and Countries on each chain. Verify the required national codes, actual genesis hashes, protocol versions, native precision, and verified heights in Clients.header for A, B, and C.

同步从块0开始，在最多1024个连续头部内选择可验证检查点，并在权威变更生效高度截断。完成登记、状态证明和端点同步验收后，再发送有到期时间的资产交易。<br>Synchronize from block 0, select verifiable checkpoints within at most 1024 contiguous headers, and stop batches at authority activation boundaries. Complete registration, state-proof, and endpoint synchronization checks before sending expiring asset transactions.

<a id="chapter-7"></a>

## 第7章　收费与验收<br>Chapter 7. Fees and Acceptance

### 第23条　用户发送与资产结算<br>Article 23. User Sends and Asset Settlement

用户通过本国客户端或交易工具签名调用 `CrossChain.send` 或 `CrossChain.transfer_foreign`，准备发起链本币手续费。接收方按回执核对发行链身份、最小单位金额和到账资产。<br>Users sign `CrossChain.send` or `CrossChain.transfer_foreign` through the national client or transaction tool and provide the initiating chain’s native fee. Recipients verify the issuer-chain identity, smallest-unit amount, and credited asset against receipts.

本币发往对端时，在发行链锁定准备金、对端记入同源外来资产；发回发行链时销毁外来资产并解锁本金。外来资产可在持有链转手；发送至第三链时经发行链调整准备金并内部转发。<br>Sending native currency to a peer locks reserves on the issuer and credits the corresponding foreign asset on the peer. Returning it burns the foreign asset and unlocks the principal. Foreign assets can change hands locally; sending to a third chain adjusts reserves through the issuer and uses internal forwarding.

操作顺序 13：在本国客户端构造下表调用，参数均使用发行链或目标链真实创世哈希。每笔发送前记录发送链本币余额、发送及接收资产余额、`NextNonce` 和准备金，金额使用发行资产最小单位；到期时间为绝对毫秒时间戳。<br>Step 13: construct the calls below in the national client using actual genesis hashes for the issuer and destination. Before each send, record initiating-chain native balance, sender and recipient asset balances, `NextNonce`, and reserves. Amounts use the issuing asset’s smallest units; expiry is an absolute millisecond timestamp.

| 验收步骤 / Acceptance step | 调用参数 / Call arguments | 应观察结果 / Expected result |
|---|---|---|
| A本币发往B / A native to B | `send(destination=B, asset_origin=A, recipient=account_B, amount=q, expires_at=t)` | A锁定准备金；B增加A来源外来资产。 / A locks reserves; B credits foreign assets originating from A. |
| B本币发往A / B native to A | `send(destination=A, asset_origin=B, recipient=account_A, amount=q, expires_at=t)` | B锁定准备金；A增加B来源外来资产。 / B locks reserves; A credits foreign assets originating from B. |
| B持有A资产发回A / Return A assets from B | 在B执行 `send(destination=A, asset_origin=A, recipient=account_A, amount=q, expires_at=t)` / Execute on B | B销毁对应外来资产；A释放本金。 / B burns the foreign assets; A releases principal. |
| A持有B资产发往C / B assets held on A to C | 在A执行 `send(destination=C, asset_origin=B, recipient=account_C, amount=q, expires_at=t)` / Execute on A | 经B内部结算，C增加B来源资产，只有A收费。 / B settles internally; C credits B-origin assets and only A charges. |
| C本链转手外来资产 / Local foreign transfer on C | `transfer_foreign(asset_origin=B, to=account_C2, amount=q)` | 持仓转移；C按本国链上转账规则收取一次本币费。 / Holdings move; C charges one native fee under its own transfer policy. |

账户参数为32字节 `AccountId32`，各国 CC58 地址只用于展示。下列 Rust 片段说明现有库的集成入口，可用于本国钱包界面集成；现有通用 CLI 操作见下方，界面由各国自行接入。<br>Account arguments are 32-byte `AccountId32` values; national CC58 addresses are presentation formats. The Rust fragment below identifies the existing library integration entry points for national wallet integration. The common CLI steps appear below; each country wires its own interface.

```rust
// destination, issuer: H256; recipient: AccountId32; amount: u128; expires_at: u64.
let call = runtime::RuntimeCall::CrossChain(runtime::crosschain::Call::send {
    destination, asset_origin: issuer, recipient, amount, expires_at,
});
// genesis_hash, nonce, spec_version and transaction_version come from the sending chain.
let material = runtime::Transaction::build_signing_material_from_call(
    call, genesis_hash, nonce, spec_version, transaction_version,
);
// Use the existing national wallet signing flow and selected account algorithm.
let extrinsic = runtime::Transaction::assemble_account_signed_extrinsic(
    material, account_id, &wallet_signature, pq_registered,
)?;
let signed_hex = runtime::Transaction::signed_extrinsic_hex(&extrinsic);
```

通用 CLI 顺序：`prepare` 查询发送链版本、nonce、链上本币费用报价及登记信息，输出可审阅材料；`sign` 在离线机器读取用户指定的既有密钥文件，复用现有 sr25519 或 ML-DSA；`submit` 校验创世身份、版本、费用和签名，提交至交易池并按原交易哈希等待最终确认。`assemble` 可单独输出完整交易hex。文件输出使用新建模式，重复操作请换文件名。<br>Common CLI sequence: `prepare` reads the initiating chain’s versions, nonce, flat fee, and registrations and writes reviewable material. `sign` reads an existing user-specified key file offline and reuses sr25519 or ML-DSA. `submit` checks genesis identity, versions, fee, and signature, submits to the pool, and waits for finalization of the original hash. `assemble` can separately output the full transaction hex. Output files use create-new mode; choose new filenames for repeated operations.

```sh
# Step 11 endpoint variables must already be set.
read -r -p 'Sender AccountId32 (0x + 64 hex): ' ACCOUNT
read -r -p 'Recipient AccountId32 (0x + 64 hex): ' RECIPIENT
TARGET_GENESIS="$(curl --fail-with-body --silent --show-error \
  -H 'content-type: application/json' \
  --data-binary '{"jsonrpc":"2.0","id":1,"method":"chain_getBlockHash","params":[0]}' \
  "$RPC_B" | jq -er '.result')"
EXPIRY="$(python3 -c 'import time; print(int(time.time()*1000)+3600000)')"
citizenchain crosschain prepare --rpc "$RPC_A" --account "$ACCOUNT" \
  --destination "$TARGET_GENESIS" --recipient "$RECIPIENT" --amount 10000 \
  --expires-at "$EXPIRY" --output send.request.json
cat send.request.json
```

上例未指定 `--asset-origin` 时发送本币；发送持有的外来资产时加发行链创世哈希。外来资产本链转手时指定 `--asset-origin`，省略 `--destination` 和 `--expires-at`。账户均为原始32字节身份，金额均为最小单位整数；到期窗口须覆盖实测同步时间。<br>With no `--asset-origin`, the example sends native currency; add the issuer’s genesis hash to send a held foreign asset. For a local foreign transfer, specify `--asset-origin` and omit `--destination` and `--expires-at`. Accounts are raw 32-byte identities and amounts are integer smallest units. Choose expiry windows that cover measured synchronization time.

```sh
# On the offline signing machine, after reviewing send.request.json:
citizenchain crosschain sign --request send.request.json --scheme mldsa65 \
  --key-file /absolute/path/to/existing-account-child.hex --output send.signature.hex
# Or use --scheme sr25519 with an existing SDK secret-URI file where allowed by the chain.
# Return only the public request and signature to the online submission machine:
citizenchain crosschain submit --rpc "$RPC_A" \
  --request send.request.json --signature send.signature.hex
```

ML-DSA 密钥文件须为现有账户32字节child的hex，不能用公钥、钱包主种子或加密钱包文件代替；sr25519使用SDK已有密钥URI文件。本命令不创建新钱包、不保存密钥，签名材料必须与发送账户匹配。签名文件为0x前缀hex；sr25519为64字节签名，ML-DSA为现有 `encode_pq_signature` 输出的公钥与签名信封。签名也可由本国已有离线钱包完成，再通过 `assemble` 或 `submit` 使用。<br>The ML-DSA key file contains the existing account’s 32-byte child in hex; a public key, wallet master seed, or encrypted wallet file is not a substitute. sr25519 uses an existing SDK secret-URI file. The command creates no wallet and retains no keys; signing material must match the initiating account. The signature file is 0x-prefixed hex: a 64-byte sr25519 signature or the public-key/signature envelope produced by the existing `encode_pq_signature` for ML-DSA. An existing national offline wallet may also sign, with the result used by `assemble` or `submit`.

`submit` 成功返回 `txHash`、`finalizedBlock`、`finalizedNumber`、`extrinsicIndex`；跨链发送还返回 `packet.source` 和 `packet.nonce`。这表示发送执行已最终确认，接收到账和最终结算继续按回执核对。下方标准RPC方式作为替代提交路径；已经通过CLI提交的交易无需再次提交。<br>A successful `submit` returns `txHash`, `finalizedBlock`, `finalizedNumber`, and `extrinsicIndex`; cross-chain sends also return `packet.source` and `packet.nonce`. This establishes finalized send execution; verify delivery and final settlement through receipts. The standard RPC method below is an alternative submission path; a transaction already submitted through the CLI needs no second submission.

操作顺序 14：签名工具把完整交易hex写入 `signed-extrinsic.hex` 后，将签名原文提交到同一发送链的交易池。下面复用第11条的端点变量，示例发送链为A；由本国工具提供签名文件，不能填随机hex或使用未拨款的测试身份。<br>Step 14: after the signing tool writes the complete transaction hex to `signed-extrinsic.hex`, send the original signed bytes to the same initiating chain’s transaction pool. The example reuses the endpoints from Step 11 and initiates on A. Supply the signed file through national tooling; do not substitute arbitrary hex or unfunded test identities.

```sh
export SEND_RPC="$RPC_A"
export SIGNED_HEX_FILE=/absolute/path/to/signed-extrinsic.hex
TX_HEX="$(tr -d '\r\n' < "$SIGNED_HEX_FILE")"
[[ "$TX_HEX" =~ ^0x[0-9a-fA-F]+$ ]]
RPC_BODY="$(jq -nc --arg tx "$TX_HEX" '{jsonrpc:"2.0",id:1,method:"author_submitExtrinsic",params:[$tx]}')"
curl --fail-with-body --silent --show-error -H 'content-type: application/json' \
  --data-binary "$RPC_BODY" "$SEND_RPC" | jq -e '.result'
```

提交返回交易哈希只表示已提交。必须定位最终确认区块，在其父块元数据下解码事件，确认本笔 `System.ExtrinsicSuccess` 与 `CrossChain.Sent`，保存 `PacketId = {source, nonce}`。直达路径在接收链读取原消息回执，并在发送链看到 `CrossChain.Settled {refunded:false}` 后核对余额和准备金。第三链路径先在发行链读取原消息的 `Forwarded(child_id)`，再在最终接收链读取 `child_id` 的回执，等待发行链把原回执更新为 `Success`、原发送链完成结算。<br>A returned transaction hash establishes submission only. Locate the finalized block, decode events using its parent-block metadata, verify this transaction’s `System.ExtrinsicSuccess` and `CrossChain.Sent`, and retain `PacketId = {source, nonce}`. For a direct route, read the original receipt on the receiving chain and verify balances and reserves after `CrossChain.Settled {refunded:false}` on the initiating chain. For a third-chain route, first read `Forwarded(child_id)` for the original message on the issuer, then read the child_id receipt on the final receiver. Wait for the issuer to update the original receipt to `Success` and for the original initiating chain to settle.

验收工具读取存储时复用当前类型的键生成与 SCALE 解码。下面是集成样例，不是额外 RPC 方法；将生成的key用于已有 `state_getStorage`，用同一最终确认块快照读取。<br>Acceptance tooling should reuse current typed storage-key generation and SCALE decoding. The following integration example introduces no extra RPC methods. Pass generated keys to the existing `state_getStorage` and read at the same finalized snapshot.

```rust
let country_key = runtime::crosschain::Countries::<runtime::Runtime>::hashed_key_for(country_code);
let client_key = runtime::crosschain::Clients::<runtime::Runtime>::hashed_key_for(peer_genesis);
let peer_key = runtime::crosschain::Peers::<runtime::Runtime>::hashed_key_for(peer_genesis);
let receipt_key = runtime::crosschain::Pallet::<runtime::Runtime>::receipt_key(packet_id);
let outgoing_key = runtime::crosschain::Pallet::<runtime::Runtime>::outbound_key(packet_id.nonce);
let foreign_key = runtime::crosschain::ForeignAssets::<runtime::Runtime>::hashed_key_for(issuer_genesis);
// Decode returned bytes with the corresponding SCALE type: Descriptor, ClientState,
// Receipt, Outgoing, H256 or u32. A null result means the storage entry is absent.
```

用发送结果中的 PacketId 查询状态，可用 `--from-block` 指定保存的 `finalizedNumber`，在源链不再待结算时查询已结算或已退款事件；三链路径提供全部相关端点，命令会追踪发行链内部child消息。`NotPending`只表示源链无待结算消息，可能已结算或消息不存在，须结合保存的Sent、Settled事件判断。<br>Query status using the submitted PacketId. Use `--from-block` with the saved `finalizedNumber` to find settlement or refund events after the source message is no longer pending. Supply all involved endpoints on a third-chain route; the command follows the issuer’s internal child message. `NotPending` means only that no pending source message exists; it may have settled or never existed, so check saved Sent and Settled events.

```sh
read -r -p 'packet.source (0x + 64 hex): ' SOURCE_GENESIS
read -r -p 'packet.nonce: ' NONCE
read -r -p 'finalizedNumber from send submission: ' SEND_BLOCK
citizenchain crosschain status --rpc "$RPC_A" --rpc "$RPC_B" --rpc "$RPC_C" \
  --source "$SOURCE_GENESIS" --nonce "$NONCE" --from-block "$SEND_BLOCK"
```

| 状态 / State | 含义 / Meaning |
|---|---|
| `AwaitingDelivery` | 等待接收。 / Awaiting receipt execution. |
| `Forwarding` | 发行链正在内部转发，继续查看child。 / The issuer is forwarding; inspect the child. |
| `AwaitingSettlement` | 对端已有成功或拒绝回执，源链等待结算。 / The peer has a success or rejection receipt; source settlement is pending. |
| `AwaitingPeerFinality` | 本机时间已过期，对端最终确认时间尚未到期；不能据此退款。 / Local time has passed expiry but finalized peer time has not; this does not authorize a refund. |
| `AwaitingExpiryProof` | 对端已到期，源链验证的检查点尚未覆盖退款条件。 / The peer has reached expiry but the source’s verified checkpoint does not yet establish refund conditions. |
| `RefundReady` | 已验证检查点到期且无回执，转发器可提交退款证明。 / The verified checkpoint has reached expiry with no receipt; the relay can submit a refund proof. |
| `SettledSuccess`、`Refunded` | 在指定源链历史范围找到对应结算或退款事件。 / The matching settlement or refund event was found in the specified source history. |
| `PeerUnavailable`、`SourceUnavailable` | 所需端点缺失或不可用，资金状态不据此推断。 / A required endpoint is missing or unavailable; no fund outcome is inferred. |

兑换CLI验收：先在当前资产持有链准备本币／外来资产资金池；省略 `--asset-in` 或 `--asset-out` 中对应一项表示本币，另一项使用该链ForeignAssets映射的真实u32编号。金额和限额为各自资产最小单位。<br>Swap CLI acceptance: first fund a native/foreign pool on the holding chain. Omit the native side's --asset-in or --asset-out; use the actual ForeignAssets u32 ID for the other side. Amount and limit use their respective assets' smallest units.

```sh
# RPC_A is the verified HTTPS endpoint configured in Article 22.
read -r -p 'Swap sender AccountId32 (0x + 64 hex): ' SWAP_ACCOUNT
read -r -p 'ForeignAssets ID on the holding chain: ' FOREIGN_ASSET_ID
read -r -p 'Native input amount in smallest units: ' INPUT_AMOUNT
read -r -p 'Minimum foreign output in its smallest units: ' MINIMUM_OUTPUT
citizenchain exchange quote --rpc "$RPC_A" --asset-out "$FOREIGN_ASSET_ID" --amount "$INPUT_AMOUNT"
citizenchain exchange prepare --rpc "$RPC_A" --account "$SWAP_ACCOUNT" \
  --asset-out "$FOREIGN_ASSET_ID" --amount "$INPUT_AMOUNT" --limit "$MINIMUM_OUTPUT" \
  --output "$CITIZENCHAIN_WORK_DIR/swap.request.json"
```

按本清单现有crosschain sign、assemble、submit步骤对swap.request.json离线签名和提交，不创建第二套签名流程。核对最终执行成功、输入/输出与资金池余额变化、LP费包含在报价中且无额外本币FeePaid；不存在有效资金池时必须报告错误。桌面“跨链交易”页须显示实际链身份、币种精度和费用，Tab顺序为首页、挖矿、跨链交易、交易记录及其余入口。<br>Use this checklist's existing crosschain sign, assemble, and submit steps for swap.request.json, with no second signing flow. Verify finalized success, input/output and pool balance changes, LP-inclusive quotes, and no additional native FeePaid. Missing valid pools must produce an error. The desktop Cross-chain Transactions page must show actual chain identity, asset precision, and fees. Navigation is Home, Mining, Cross-chain Transactions, History, then the remaining entries.

### 第24条　仅由发起链收费<br>Article 24. Only the Initiating Chain Charges

跨链发送及外来资产本链转账调用本链既有 `calculate_transfer_fee` 和 `OnchainExecutionFeeCharger`，按本链费率、最低费及取整只收本链本币。外来金额按发行精度对齐本链计费单位，同面额不是市场币值折算。以本链费率0.1%、最低0.1本币为例，转出1000单位本币或外来币，均额外扣1本币；本金完整交付。<br>Cross-chain sends and local foreign-asset transfers call the local calculate_transfer_fee and OnchainExecutionFeeCharger and charge only local native currency under its rate, minimum, and rounding. Foreign amounts align issuer precision to local billing units; nominal billing is not market-value conversion. With a 0.1% local rate and 0.1 native minimum, sending 1,000 native or foreign units costs an additional 1 native unit, while the full principal is delivered.

源链发送执行失败时，本金和费用一并回滚。发送执行成功后，对端拒绝或超时仅退本金，原发送费保留。登记、头部证明更新、接收、回执、退款和内部转发免费，第三链路径同样只由用户最初发起链收费。<br>If source-chain send execution fails, both principal and fee roll back. After successful send execution, remote rejection or timeout refunds only principal; the original fee remains charged. Registration, header-proof updates, receiving, receipts, refunds, and internal forwarding are free. A third-chain route also charges only on the user’s original initiating chain.

费用兼容边界：费率、最低费及分账继续由本国唯一费用协议定义。公共证明调用保持免费，用户发送在业务执行期收费。通过 `CrossChainFeeApi_quote_fee` 查询发起链本币报价，成功发送必须只有一次实际 `FeePaid`，失败不得留下费用或分账。不得同时保留外层预扣或独立定额。<br>Fee compatibility: national rates, minimums, and allocation remain in the sole national fee policy. Public proofs stay free and user sends charge during execution. Query native fees through CrossChainFeeApi_quote_fee. Successful sends must have exactly one actual FeePaid; failures leave no fees or allocations. Do not retain an outer deduction or separate flat fee.

资金准备按本国账本的最低余额和建账规则执行。发送方应持有本金、发送链手续费及所需存续余额；准备金和赎回收款账户同样满足本国规则。持有外来资产的用户发起交易时，需准备持有链的本币手续费。<br>Fund accounts under national minimum-balance and account-creation rules. Senders need principal, the initiating-chain fee, and the required remaining balance; reserve and redemption accounts must meet the same national rules. Users sending foreign assets need native currency for fees on the holding chain.

退款边界：发送执行失败原子回滚本金和费用；发送成功后的拒绝或到期退款保留原发送费。到期依据对端最终确认状态中的 `Timestamp.Now` 及未接收证明，不能把转发器900秒等待窗口当作资金退款时间。对端停链或最终性不推进时，当前协议不能仅凭本机时钟完成退款。<br>Refund boundary: failed send execution atomically rolls back principal and fee. Rejection or expiry refunds after successful execution retain the original sending fee. Expiry depends on `Timestamp.Now` and a non-receipt proof in finalized peer state. The relay’s 900-second wait window is not a funds-refund deadline. If the peer stops or finality stalls, the current protocol cannot refund using only the local clock.

按本国配置的分账比例和收款账户核对费用事件。检查 `FeeShareBurnt` 等事件，确认未绑定奖励账户、无法接收的账户和无效比例按实际代码规定处理。<br>Verify fee events against national allocation percentages and recipient accounts. Check events such as FeeShareBurnt and confirm that unbound reward accounts, recipients unable to receive funds, and invalid percentages are handled as specified by the deployed code.

### 第25条　互通验收清单<br>Article 25. Interoperability Acceptance Checklist

- [ ] 双向发送：两条链的原生资产均可发至对端，发行链身份、最小单位金额与到账记录一致。<br>Bidirectional sends: each chain’s native asset reaches the peer with matching issuer identity, smallest-unit amount, and credit records.

- [ ] 转手与赎回：外来资产可在持有链转手，发回发行链后解锁对应本金。<br>Transfer and redemption: foreign assets can change hands on the holding chain and unlock matching principal when returned to the issuer.

- [ ] 新增国家：先使接收链采用包含第三国完整登记的CC58版本，再部署第三条链并自动提交证明；未知、不完整、实际哈希或元数据不一致者必须被拒。<br>New country: run compatible chains containing the third country’s complete CC58 registration, then deploy that chain and automatically submit proofs. Unknown, incomplete, or hash/metadata-mismatched entries must be rejected.

- [ ] 第三链转发：第二链持有的第一链资产经发行链结算，在第三链收到同额资产；内部转发期间按回执状态跟踪至 `Success`。<br>Third-chain forwarding: the first chain’s asset held on the second settles through its issuer and arrives on the third in the same amount. Track receipt states through internal forwarding until `Success`.

- [ ] 费用归属：每笔用户发送只由发起链扣一次本币费，接收链与内部结算链费用为零，本金全额结算。<br>Fee ownership: each user send charges one native fee on the initiating chain; receiving and internal settlement chains charge zero, and the full principal settles.

- [ ] 拒绝与超时：按拒绝回执或最终确认的到期未接收证明退还本金，保留原发送费；第三链退款恢复原持有链准备金与用户持仓。<br>Rejection and timeout: refund principal against a rejection receipt or finalized proof of non-receipt after expiry, retaining the original fee. Third-chain refunds restore the original holding chain’s reserves and the user’s holdings.

- [ ] 防重放与伪造：重复证明只入账一次，伪造金额、回执或最终性证明被拒绝。<br>Replay and forgery protection: repeated proofs credit only once; forged amounts, receipts, or finality proofs are rejected.

- [ ] 权威轮换：本国正常换钥及生效期间，验证状态可按真实头部与最终性资料持续推进。<br>Authority rotation: verification state advances using actual headers and finality data during normal national key changes and their activation.

- [ ] 身份冲突：已绑定国家代码的另一创世身份被拒绝覆盖，已有资产来源保持可验证。<br>Identity conflicts: a different genesis identity cannot overwrite a bound country code, and existing asset origins remain verifiable.

操作顺序 15：按第23条逐笔执行双向、赎回和三链转发，再执行第25条异常场景。每笔保存发起链、发行链、接收链、金额、收费链、实收费用、交易哈希、最终确认块、PacketId、回执、结算事件及前后余额；第三链内部消息一并保存。<br>Step 15: execute bilateral sends, redemption, and third-chain forwarding one transaction at a time under Article 23, then run the exceptional cases in Article 25. For each transaction retain the initiating, issuing, and receiving chains, amount, charging chain, actual fee, transaction hash, finalized block, PacketId, receipt, settlement event, and before/after balances. Include internal child messages on third-chain routes.

放行标准：第3—17条本国修改与构建通过，第18—22条节点和接入检查通过，第23—25条真实交易全部达到预期，第8章要求的本国适配和验收已完成并记录。源码单元测试通过不代替这一步真实节点验收。<br>Release gate: national changes and builds under Articles 3–17 pass; node and registration checks under Articles 18–22 pass; all real transactions under Articles 23–25 reach expected outcomes; and the national adaptations and acceptance requirements in Chapter 8 are completed and recorded. Passing source unit tests does not replace real-node acceptance.

### 第26条　上线前记录<br>Article 26. Pre-Launch Records

- [ ] 在本国实际硬件、公网 HTTPS、PoW 和 GRANDPA 运行环境完成真实节点间 RPC、出块、最终确认、持久化及三链交易验收，核对实际证明大小与权重预算，保存第17条发布资料和第25条交易结果。<br>Complete real-node RPC, block-production, finalization, persistence, and three-chain transaction acceptance on national hardware with public HTTPS and operational PoW and GRANDPA. Verify actual proof sizes and weight budgets, and retain release records under Article 17 and transaction results under Article 25.

产品说明参阅[公民链白皮书](CitizenChainWhitepaper.md)和[公民链节点](CitizenChainNode.md)。<br>For product descriptions, see the [CitizenChain Whitepaper](CitizenChainWhitepaper.md) and [CitizenChain Node](CitizenChainNode.md).

<a id="chapter-8"></a>

## 第8章　部署完成确认<br>Chapter 8. Deployment Completion

### 第27条　本国前置修改确认<br>Article 27. National Customization Completion

- [ ] 确认国家代码、地址、行政区、机构、岗位、席位、阈值、发行、销毁、费用和初始化资料均使用本国设置，宿主预设和守卫读取本国数据。<br>Confirm that national settings cover country code, addresses, regions, institutions, positions, seats, thresholds, issuance, destruction, fees, and initialization, with host presets and guards reading national data.

- [ ] 完成第14—15条创世构建及离线核验，确认本国 Runtime、链规、创世哈希和状态根一致。<br>Complete genesis construction and offline verification under Articles 14–15, confirming agreement among the national Runtime, specification, genesis hash, and state root.

### 第28条　互通部署确认<br>Article 28. Interoperability Deployment Completion

- [ ] 确认本国及目标链所用版本包含完整 CC58 登记，登记创世哈希与实际块0一致，国家及业务资料通过状态证明核对。<br>Confirm that national and peer chain versions contain complete CC58 registration, registered genesis hashes match actual block 0, and state proofs verify country and business metadata.

- [ ] 确认 HTTPS RPC、归档资料、最终性证明和持续转发可用，第25条双向、三链、收费、退款和异常场景验收全部通过。<br>Confirm usable HTTPS RPC, archives, finality proofs, and continuous relaying, with all bilateral, three-chain, fee, refund, and exceptional-case checks under Article 25 passing.

### 第29条　部署交付记录<br>Article 29. Deployment Handover Records

- [ ] 记录本国源码及依赖版本、节点安装包、冻结链规、创世哈希、状态根、公开节点与 RPC 端点、费用规则及验收结果；交付按第9条完成的本国双语白皮书和公民宪法。<br>Record national source and dependency versions, node packages, the frozen specification, genesis hash, state root, public nodes and RPC endpoints, fee rules, and acceptance results. Deliver the bilingual national whitepaper and Citizen Constitution completed under Article 9.

- [ ] 全部部署项通过后记录本国上线结论和维护负责人；未完成项列明负责人及处理结果，完成后再上线。<br>After all deployment items pass, record the national launch decision and maintenance owner. Assign owners and resolutions to incomplete items and launch after they are completed.


### 冷签部署验收边界<br>Cold-Signing Deployment Acceptance

必须验收节点生成请求、钱包完整审阅及签名、节点接收响应、最终链上事件／跨链回执，并核对该国实际部署的Runtime交易版本与钱包支持范围。组件单测或钱包绿色状态不代替端到端验收。源码中的占位版本不能直接当作已部署版本；当前完整冷签任务仍待继续验收。本机RPC客户端选择修复已实现并通过专用TLS回归，不再作为未解决项。<br>Verify node request creation, complete wallet review/signing, node response handling and final events/cross-chain receipts, including compatibility between the nationally deployed Runtime transaction version and wallet support. Component tests and a green wallet state do not establish end-to-end readiness. Placeholder source versions are not deployed versions. Full cold-signing acceptance remains pending. Local RPC client selection is implemented and passed dedicated TLS regression, so it is no longer an unresolved item.

#### 储备机构工作台验收<br>Reserve Institution Workspace Acceptance

在隔离链使用与候选节点和链上中国模块兼容的公民钱包。按机构权限办理普通转账、安全基金、两和基金、决议销毁、决议发行、验证密钥及协议升级，保存原请求编号、交易哈希和最终块事件；换钥另核对本节点候选公钥和最终生效权威。<br>Use a CitizenWallet compatible with the candidate node and OnState modules on an isolated chain. Exercise transfers, both funds, resolution destruction and issuance, authority key changes, and protocol upgrades according to institutional permissions. Record request IDs, transaction hashes, and finalized events. For key changes, also verify the local candidate public key and its final authority activation.

另核对无现任岗位的原冻结票据、已换绑钱包和不同机构凭证。对原请求分别复现提交前失败、已发送后断线、最终执行失败及重复查询，确保每个请求独立恢复。覆盖只有哈希的旧票、仍有效的旧签名和旧名目账户付款。桌面验收保留公开提案详情和委员／董事任职展示。<br>Check frozen ballots held by former role holders, changed wallet bindings, and credentials for a different institution. Exercise failure before submission, disconnection after sending, finalized execution failure, and repeated receipt queries. Verify independent recovery by request. Include hash-only exports, recoverable old signatures, and payments from legacy named accounts. Verify public proposal details and committee or board rosters on the desktop.


用本轮兼容的链上中国基础宿主与三个独立模块核对六项页签、右上角按钮清单、岗位禁用及页签切换后的待查回执。 在桌面及 360 px 窄屏分别检查按钮换行和右对齐。结合公民付模块已加载和不可用两种状态验证公民付页签。另核对模块声明的普通工作台和历史票据页面导出，使用历史会话只能打开同一机构的单提案表决页。<br>With the compatible OnState host and the three independent modules, verify the six tabs, top-right actions, disabled actions for ineligible role holders, and pending receipts after tab changes. Check wrapping and right alignment at both desktop and 360 px viewport widths. Exercise the CitizenPay tab with the module both available and unavailable. Verify both regular and historical workspace exports and confirm that a historical session opens only the original institution's single-proposal voting page.

使用合成升级文件验收上传边界。5 MiB 原文件经 Base64 封装后应通过宿主与模块的请求体读取限制，超过请求体上限时返回 HTTP 413。提案与付款的分页应互相独立。自动化合成回扫结果与实体钱包签署、链上最终确认及实际换钥分别记录。<br>Use a synthetic upgrade file to check request limits. A 5 MiB file wrapped in Base64 must pass the host and module body readers; requests above the declared limit receive HTTP 413. Verify that proposal and payment pagination are independent. Record synthetic signing tests separately from physical-wallet signatures, chain finality, and live key rotation.

CC58登记及所有完整链规中的 `properties.rpcUrl` 均紧接 `website`，用于本国公共HTTPS RPC；尚未部署时为 `null`。正式部署时填写本国实际端点并沿用链规中现有 `rpcUrl` 字段，不另建地址清单。登记资料不能替代连接后对实际块0哈希的核对。部署时使用包含该字段的CC58正式版本，依赖仍按正式版本锁定。<br>In the CC58 registry and every complete chain specification, `properties.rpcUrl` immediately follows `website` and holds the country’s public HTTPS RPC, or `null` until deployed. Fill in the actual endpoint for deployment and reuse the existing chain-spec `rpcUrl` field, without a separate address list. Registry information does not replace verification of the connected chain’s actual block 0 hash. Use a CC58 release containing the field for deployment and retain a pinned release dependency.


## 链上应用局域网入口 / OnApp LAN access

节点统一监听 HTTPS 443，链上中国宿主和链上应用模块各自取得回环端口并登记域名。macOS 塔塔安装器在验签后自动配置本机八个域名的回环解析。节点同时在 UDP 和 TCP 53 提供局域网 DNS，只回答链上中国和链上应用登记的八个域名。部署方可让网关只把这八个域名的查询转发到节点，终端继续使用网关下发的 DNS。签发和续期在节点完成，需要由域名所有方预先交付安全的 DNS-01 区域授权。节点的模块清单、安装包和独立模块候选使用同一网址合同。


链上中国业务模块可通过塔塔安装器生成独立 macOS 运行件。节点核对签名和宿主合同后切换目标模块；运行件必须保持当前路由、权限和接口合同。更新失败时恢复该模块上一份运行件。


### 储委会和省储行独立模块交付

国家储委会、省储委会、省储行的模块 ID 分别是 `nrc`、`prc`、`prb`。独立构建通过所选 ID 交付对应的 `onstate-<ID>` 程序及 `frontend/module.js`、`frontend/module.css`。安装清单和前端产物使用同一模块 ID 与版本。GitHub 模块工作流用所选 ID 分别构建 macOS、Windows、Linux ARM64、Linux AMD64 候选，节点按现有链上中国安装和就绪确认机制启用单个模块。
