# 公民链节点

公民链节点是运行公民链的全节点软件。它提供链同步、区块与交易查询、PoW出块、GRANDPA最终确认，以及桌面钱包、机构资料与提案查看、链上中国和链上应用入口。

桌面及服务器平台包括macOS、Windows、LinuxARM和LinuxAMD。节点软件与链上Runtime分别更新，各自承担节点运行与链上业务规则的职责。

节点统一监听 HTTPS 443，按域名分别转发至链上中国宿主或指定链上应用模块，各业务模块独立启动。局域网设备配置所在网络的应用域名解析后，可直接在浏览器打开网址。公民付由链上中国宿主随节点启动。

## 应用身份与国家数据目录 / Application Identity and National Data

四平台应用标识按同一规则生成：macOS.citizenchain、Windows.citizenchain、LinuxARM.citizenchain、LinuxAMD.citizenchain。安装器与桌面身份同步。<br>The four application identifiers follow one rule: macOS.citizenchain, Windows.citizenchain, LinuxARM.citizenchain, and LinuxAMD.citizenchain. Installer and desktop identities are aligned.

正式版使用系统用户数据目录下的 chains，开发版使用 chains.dev。每个国家目录 citizenchain-xx 内包含 full账本、keystore密钥、network网络身份及本国家配置。只对当前国家读写密钥。清库仅删除该国家full，保留密钥、P2P和配置；操作前须停止节点。旧目录由部署方停机后一次性调整，程序不自动迁移。<br>Production uses chains under the OS user-data directory; development uses chains.dev. Each citizenchain-xx directory contains the full ledger, keystore keys, network identity, and national settings. Keys are read and written only for the current country. Purging deletes only that country’s full directory and preserves keys, P2P data, and settings; stop the node first. Operators move legacy directories once while stopped; software does not migrate them automatically.

顶部胶囊读取实际本机节点的countryCode：中国显示公民链与CN，美国显示citizenchain与US；节点未就绪或身份未知时不冒用CN。<br>The title capsule reads countryCode from the actual local node: 公民链 with CN for China and citizenchain with US for the United States. Unready or unidentified nodes never assume CN.

国家目录内的.node.lock负责节点运行、初始化和清库互斥；占用期间拒绝清库，进程退出后由操作系统释放锁。国家目录及祖先链接会在创建和访问前拒绝，Windows包含junction。Node与独立链上中国使用同一默认目录规则，CLI P2P生钥与启动路径一致，文件输出不覆盖现有密钥。<br>The national .node.lock coordinates node operation, initialization, and purge. Purge refuses an occupied namespace; the OS releases the lock on exit. Reject linked national directories and ancestors before creation or access, including Windows junctions. Node and standalone onstate share default paths. CLI P2P generation and startup use the same path, and file output never overwrites keys.

根组件统一刷新国家身份，切换Tab后继续观察；停止、异常退出或身份查询失败时清除胶囊。Windows卸载器的清理项仅删除界面数据，保留国家链数据。<br>The root component refreshes national identity across tabs and clears the capsule after stop, abnormal exit, or identity-query failure. Windows uninstall cleanup removes only UI data and preserves national chain data.

停机等待真实阻塞任务结束，国家锁最后释放；启动panic同样保持这一销毁顺序。CLI普通节点锁保留到进程退出，清库不能绕过占用。实际密钥、P2P及链下子目录和文件均使用共享链接检查；Windows新密钥写入前设置仅当前用户可访问的ACL。<br>Shutdown waits for actual blocking work before releasing the country lock; startup panic follows the same destruction order. A normal CLI node keeps its lock until process exit, and purge cannot bypass occupancy. Actual key, P2P, and off-chain subdirectories and files use shared link checks. New Windows private keys receive a current-user-only ACL before writing.

根组件每类查询只保留一轮在途请求，状态和身份独立处理，截止时间15秒；慢响应不会因三秒心跳反复失效，超时及迟到结果不恢复旧胶囊。<br>The root keeps one in-flight request per query stream and handles status and identity independently with a 15-second deadline. Three-second heartbeats do not repeatedly invalidate slow replies; timeout and late replies cannot restore a stale capsule.

## 链运行与状态查看

- 启动、停止和重启本机节点，查看实际运行状态和错误信息。
- 查看同步进度、区块高度、最终确认状态、网络连接和节点身份。
- 查看区块、交易、执行结果及公开链信息。
- 为应用和获授权的调用方提供链查询与交易交互能力。

## 出块与最终确认

节点提供CPU/GPU挖矿及算力、硬件和网络状态展示入口，可用模式以设备和所用版本支持情况为准。用户可以管理相应的矿工运行及奖励账户设置。

普通节点同步并接收最终性结果。具备有效权威身份及相应本机密钥的节点参与GRANDPA最终性投票；权威资格以当前链上状态为准。

## 国家链互通

各国独立维护自己的公民链 Fork，通过国家代码选择链，通过创世哈希验证链身份。机构、发行、销毁、投票和费率由本国规则执行。新国家链首次创世即包含协议描述，历史链首次启用跨链模块时由 Runtime 升级初始化。

28 号 CrossChain 模块提供跨链发送、接收、赎回和第三国转发。兼容链通过普通交易自动登记已在CC58完整登记的对端。不完整条目，以及登记创世哈希与实际块0头部哈希不一致的链，均拒绝准入。到账结果读取资产回执，Success 表示接收成功，Forwarded 表示仍在转发，Rejected 表示接收执行被拒绝。

跨链发送及外来资产本链转账均复用发起链现有转账费率、最低费、取整和分账，只扣发起链本币。外来资产按同面额对齐精度计算本币费用，不采用市场汇率；转出1000单位外来资产，按发起链转1000本币的档位收费。所有链上转账共用同一收费规则。发送执行失败会回滚本金和费用；成功发送后的拒收或超时退款保留原发送费。<br>Cross-chain sends and local foreign-asset transfers reuse the initiating chain's transfer rate, minimum, rounding, and allocation and pay only its native currency. Foreign-asset amounts are aligned by nominal precision rather than market exchange rates: sending 1,000 foreign units uses the fee tier for 1,000 native units. All on-chain transfers share the same fee policy. Failed sending rolls back principal and fee; rejection or timeout after a successful send retains the original fee.

节点提供独立的 `crosschain-relay` 命令，在已配置的 HTTPS RPC 端点之间自动转发登记、证明、消息和回执。它复用 SDK 授权交易，提交免费证明无需中继私钥或预存本币。最终性证明保存周期为 1 块，转发进度取决于各链的最终确认、可用证明和 RPC 连通情况。

用户交易命令为 `crosschain prepare/sign/assemble/submit/status`。制备从发送链读取版本、nonce、登记和费用，签名复用既有 sr25519、ML-DSA，提交前检查签名材料和当前链状态，成功后返回发送消息标识。钱包界面由各国按自身需求接入。

转发器在最多1024个连续头部中选择最远可验证检查点，在权威变更生效边界截断，继续复用SDK最终性验证。状态查询区分等待接收、内部转发、等待结算、等待最终确认、等待到期证明、可退款和端点不可用。本机时间及900秒提交等待窗口均不能单独作为退款依据。

跨链准入使用CC58条目，排除介绍和网站，其余字段须完整有效。实际块0哈希必须匹配登记值，国家代码、精度及业务元数据摘要通过状态证明核对；历史链在启用后的声明被证明前不能收发跨链资金。资产始终按发行链创世哈希区分，准入不承担官方身份认证。

塔塔自动化核对声明与Cargo锁指定的CC58正式Release，构建时不自动切换版本。运行中的Runtime不会自行获得登记表新内容，需启用含该版本的Runtime后生效。

跨链能力的启用情况以各链实际运行的 Runtime 为准。新国家公链的修改项、部署命令和验收标准见仓库根目录的[公民链部署清单](CitizenChainDeployment.md)。

## 同钱包链上兑换 / Same-wallet On-chain Exchange

Runtime复用上游29号AssetConversion和独立37号PoolAssets，提供本币与已验收外来国家资产的直接兑换、建池、增减流动性及报价API。兑换在持有链资金池内完成，输入来自签名账户，输出回到同一账户；LP份额与24号外来资产独立记账。兑换不调用跨链发送、不改变发行链准备金或货币总发行量。<br>The Runtime reuses upstream AssetConversion at index 29 and independent PoolAssets at index 37 for direct native/verified-foreign swaps, pool creation, liquidity provision/withdrawal, and quote APIs. Swaps settle on the holding chain through liquidity pools, with inputs from and outputs to the signing account. LP shares are separate from foreign assets at index 24. Swaps do not send cross-chain messages or change issuer reserves or currency issuance.

换币只收上游0.1% LP费，费用包含在报价中并留在池内，不额外收转账费或通用交易费；建池费、撤资费均为零，增减流动性不收LP兑换费。池内资金由流动性提供者投入，兑换率随储备变化，须设置最小到账量或最大支出量。遵守上游最小余额及整数舍入规则；资金失败回滚，既有签名账户非零本币余额要求保留。<br>Swaps charge only the upstream 0.1% LP fee, included in the quote and retained in the pool, with no additional transfer or general transaction fee. Pool setup and withdrawal fees are zero; liquidity provision and withdrawal do not charge a swap LP fee. Liquidity providers fund pools, exchange rates vary with reserves, and users must set minimum output or maximum input. Upstream minimum balances and integer rounding apply. Failed operations roll back funds, and existing nonzero native-balance eligibility remains.

节点源码现以exchange包统一跨链转账、中继和兑换，桌面新增“跨链交易”页。顶部顺序为首页、挖矿、跨链交易、交易记录及其余机构和文档入口；交易状态统一在交易记录Tab查看，链身份失效时清除未签草稿。用户可选择已验收国家链、转出本币或外来资产，并在当前持有链办理同钱包兑换；输入、输出、最低到账量及费用在签名前明确展示。外来资产选择本链目标时办理本链转账，本币本链转账继续使用首页入口。<br>Node source now uses the exchange package for transfers, relays, and swaps, with a desktop Cross-chain Transactions page. Navigation is Home, Mining, Cross-chain Transactions, History, followed by institutions and documents. Transaction status is viewed in History; invalid chain identity clears unsigned drafts. Users can choose verified national peers, send native or foreign assets, and swap within the same wallet on the holding chain. Inputs, outputs, minimum receipt, and fees are shown before signing. Selecting the local target for a foreign asset performs a local transfer; local native transfers retain the Home entry.

签名复用现有矿工设备认证、一次性授权、SDK签名及冷签会话，不另建钱包或导出私钥。CLI提供exchange quote/prepare；生成的请求使用现有crosschain sign/assemble/submit通用交易流程。节点端沿用原冷签请求和响应验证入口；配套钱包源码已支持28.2、28.6、29.3、29.4的完整离线审阅及同账户校验。未登记或解析异常红色拒签，已登记、完整解析且账户匹配绿色可签。绿色不验证链上状态、实际费用或到账；资料不足显示创世哈希、编号和最小单位，29号外来编号不推定币名或精度。实际启用仍需匹配的Runtime、节点及钱包版本，并分别完成设备验收。<br>Signing reuses miner device authentication, one-time authorization, SDK signing, and cold-sign sessions without another wallet or private-key export. The CLI provides exchange quote/prepare; prepared requests use the common crosschain sign/assemble/submit flow. The existing node cold-request and response-verification interfaces are retained. Companion wallet source supports complete offline review and account checks for 28.2, 28.6, 29.3 and 29.4. Unregistered or malformed actions are rejected in red; registered, fully parsed requests with matching accounts are signable in green. Green does not verify on-chain state, actual fees or delivery. Missing data is displayed as genesis hashes, asset IDs and raw units; index-29 foreign IDs do not establish symbols or precision. Actual use requires matching Runtime, node and wallet versions and separate device acceptance.

## 本机密钥与安全设置

节点分别管理网络身份密钥、最终性投票密钥及其他需要用户授权的本机配置。设置页提供相应配置状态和操作入口，敏感操作沿设备认证流程办理。

GRANDPA密钥功能包括：

- 配置本机已有的权威密钥并核对其机构归属。
- 正常轮换：生成候选密钥和持钥证明，办理原有换钥确认。
- 紧急恢复：在原密钥不可用时发起相应机构治理流程。
- 查看待生效状态及交易回执。
- 等待链上新权威生效后完成本机切换和旧密钥清理。

设置失败时保留原有恢复和回滚行为。用户在相应确认界面完成签名，页面上的“已提交”不代替链上生效结果。

## 钱包、机构与治理

节点桌面端提供钱包账户选择、地址及资产查看、链上转账等入口。冷账户通过公民钱包完成扫码签名。

机构页面用于查看机构信息、账户、岗位与人员任职。获授权人员可以办理节点支持的提案、投票、资金操作、决议发行与销毁、协议升级及验证密钥相关业务，并查看执行进度和结果。

机构业务权限随有效岗位任职确定；个人多签账户使用自己的成员和审批规则。

机构内部投票、联合投票和立法投票在公告期内可从提案列表查看。节点按同一最终块读取提案和截止高度，到期后从提案列表、详情、展示号及机构反向查询中隐藏。旧任务仍在迁移时，查询沿用旧队列记录的截止高度。已打开的页面取得新最终高度后也会隐藏缓存中的到期提案。列表刷新失败会保留最近一页和游标，并在连接恢复后继续读取。清算行列表使用同一最终块查询，反向索引跨过所有存储页后再按提案编号分页。旧内部投票可查看链上保留的冻结钱包票据和转账明细，钱包票据仅供查阅。已移交公投的提案沿用原查询。

## 链上中国与公开阅读

用户可从节点入口启停和打开链上中国，进入自己获授权的机构工作台。节点提供白皮书、宪法等公开内容阅读入口；公开资料、机构业务和链运行各有明确的使用边界。

### 共用扫码登录

链上中国、个人应用、私权机构和五个途遇模块直接挂载节点的 `node/frontend/on/login.tsx`。浏览器扫码面板在 `node/frontend/on/qr.tsx`，二维码协议解析沿用 `node/frontend/client/qr.ts`。后端三条扫码路由和签名挑战归 `node/on/src/onauth.rs`。各宿主使用原 HTTPS 域名和权限规则，登录成功后进入原工作台。

## 日常使用

1. 安装对应平台的节点软件，确认本机设置和网络条件。
2. 启动节点，查看同步和最终确认状态。
3. 根据用途选择公开查询、钱包、挖矿或机构工作台。
4. 对需要签名的操作核对业务详情，在相应设备上确认。
5. 在交易或提案页面查看真实确认和执行结果。

节点更新、Runtime升级和链上交易是不同操作。节点软件更新不自动等于链上协议已经升级。

本文介绍节点产品功能；共识接线、RPC、存储、权限和安装交付实现另见技术文档。

## 技术文档

- [公民链与节点](../tataconsole/work/Citizen/公民链与节点.md)
- [节点运维](../tataconsole/work/Tata/节点运维.md)

[公民链白皮书](CitizenChainWhitepaper.md)

[许可证](LICENSE)


冷签验收状态 / Cold-signing acceptance status：本机RPC客户端选择已修复并通过独立TLS回归；完整节点—钱包—隔离链冷签验收仍待继续，不能只凭组件测试或绿色审阅确认上线。<br>Local RPC client selection is fixed and passed isolated TLS regression. Complete node–wallet–isolated-chain cold acceptance remains pending; component tests or green review alone do not establish readiness.

软件与国家链命名 / Software and national network naming：桌面默认简体中文，顶部右侧SVG语言按钮默认列出17种主要语言并记住选择；左侧产品名称与窗口标题随所选语言切换（英文为CitizenChain），国家胶囊保持实际节点国码，使用14px高度、原宽度和垂直居中文字。切换保留当前Tab、输入与签名会话。安装包及系统安装／卸载名仍为公民链。COUNTRY_CODE只选择本国，国家名称、链名称／ID／协议ID／链类型、地址前缀、币种符号、精度和官网统一读取CC58；算法登记仍须匹配实际支持，登记创世哈希仍须等于实际块0哈希。Runtime兼容标识保持citizenchain。<br>The desktop defaults to Simplified Chinese. The top-right SVG language selector offers 17 major languages and remembers the choice; the left product name and window title follow the selected language (CitizenChain in English), while the capsule retains the actual node country and width, with a 14px height and vertically centered text. Switching preserves the current tab, input and signing sessions. Installer and OS installation/uninstall names remain 公民链. COUNTRY_CODE only selects the country; national names, chain name/ID/protocol ID/type, address prefix, symbol, precision and website come from CC58. Registered algorithms must remain supported and the registered genesis hash must equal actual block 0. Runtime compatibility remains citizenchain.

跨链交易页顶部不再显示重复的“跨链交易”标题，改为原字号的“当前公民链”与180px交易钱包选择框同排显示；交易钱包、转出货币、接收链、支付货币、接收货币共用首页钱包管理按钮的32px固定高度；CN中文链名称明确为“中国公民链”。跨链转账的收款地址复用首页占位和二维码扫描组件，输入框与首页收款地址使用相同样式。扫码弹窗移除底部取消按钮，底部与两侧均为20px内边距；点击遮罩或按Escape关闭。兑换标题为“跨链兑换”，选择项为“支付货币”和“接收货币”，仅保留必要字段、数值与操作按钮。<br>The page omits the repeated Cross-chain Transactions heading and places the current-chain line, at its existing font size, beside the compact 180px wallet selector. All five selectors—wallet, currency to send, receiving chain, payment currency and receipt currency—share the Home wallet-management button’s fixed 32px height. CN is explicitly displayed as 中国公民链 in Simplified Chinese. The recipient field reuses the Home placeholder, QR scanner and input styling. The address scanner has no bottom Cancel button and uses equal 20px bottom and side padding; click outside or press Escape to close. The swap section is Cross-chain exchange, with Pay currency and Receive currency selectors; the forms retain necessary fields, values and actions.

跨链交易页固定显示交易钱包、跨链转账和跨链兑换，不再显示交易进度卡片或回执输入区，状态统一在交易记录Tab的每条记录中查看。协议尚未启用或资料读取失败时，页面仍完整显示，未知余额及报价显示“—／待报价”，制备、报价和签名入口禁用。未启用协议时不显示升级提示卡片；真实RPC故障仍显示错误。真实交易功能以链上协议为准，桌面安装不代替Runtime升级；机构读取另待配套Runtime升级及机构迁移完成后复核。<br>The Cross-chain Transactions page shows the trading wallet, transfer form and swap form. It has no progress card or receipt-input area; transaction status is viewed per record in History. Before protocol activation or while data is unavailable, the complete layout remains visible, unknown balances/quotes remain — or Awaiting quote, and preparation, quoting and signing are disabled. No upgrade notice card is shown before protocol activation; actual RPC errors remain visible. Actual transactions depend on the on-chain protocol; desktop installation does not replace a Runtime upgrade. Institution queries are verified separately after the corresponding Runtime upgrade and institution migration complete.

完整国家链规统一将 `properties.rpcUrl` 紧接在 `website` 后面；共享链规加载器沿用现有字段顺序校验。此调整仅移动字段，不修改公共RPC值、创世WASM、创世patch、启动节点或同步锚。<br>Every complete national chain specification places `properties.rpcUrl` immediately after `website`. The shared loader retains its existing field-order validation. Only the field position changes; RPC values, genesis WASM, genesis patch, boot nodes and sync anchors are preserved.


链上中国业务模块可通过塔塔安装器生成独立 macOS 运行件。节点核对签名和宿主合同后切换目标模块；运行件必须保持当前路由、权限和接口合同。更新失败时恢复该模块上一份运行件。


## 节点模块独立更新

`node` 和 `runtime` 分别是桌面节点与链上协议。链上应用、链上中国的业务模块及基础宿主使用各自的版本。一次模块正式发布在同一 GitHub Release 交付四个原生附件，桌面节点按当前平台下载并核对正式自动化、源码提交、附件大小及 SHA-256，再调用对应模块宿主切换。macOS 另核对 Apple 开发者签名。通过启动与健康检查才提交活动版本。

`node/desktop/installer/module.rs` 负责候选核验与下载。已安装包放在国家数据根的 `onapp/packages/<模块ID>/versions/` 或 `onstate/packages/<模块ID>/versions/`，同级 `current` 指向活动版本。软件目录与 PostgreSQL 数据目录分离。两个基础宿主及公民付跟随节点启停。

节点「链上中国」的总统府左侧依次是国家储委会、省储委会、省储行。两个储委会复用资源包的 `assets/icons/nrc-prc.svg`，省储行使用 `assets/icons/prb.svg`。点击卡片按对应模块 ID 启动并打开浏览器。「设置默认启动模块」弹窗中列从上到下为国储会、省储会、省储行、清算行。前三项使用 `nrc`、`prc`、`prb` 保存独立启动偏好，清算行沿用 `offbank`。旧配置中新模块默认关闭。

国家储委会、省储委会和省储行在节点桌面的提案列表和详情对所有能访问该节点桌面的用户开放查看。账户与现有委员、董事任职资料仍由桌面展示。提案详情从链上读取业务内容、状态、计票及原冻结人员的投票结果，办理入口位于链上中国。

Node 决议发行包为 `node/issuance`，Cargo 包名为 `nodeissuance`。它提供提案调用准备和历史详情解码，供公开提案读取与治理工作台共用；链上决议发行由 Runtime 自身的 pallet 执行。

节点在启动链上中国宿主时提供本轮专用的回环治理连接。国家储委会、省储委会及省储行通过共享工作台接口调用现有 Node 治理包。换钥仍使用本机 GRANDPA 密钥库、候选钥记录和最终生效监视。Node 决议发行包为 `node/issuance` 下的 `nodeissuance`。Runtime 的发行 pallet 继续使用 `runtime/issuance/resolutionissue` 和现有链上编码。宿主退出时，该轮治理连接随之关闭。部署治理入口时，节点、基础宿主及三个模块使用兼容产物。

回环执行入口和凭据验证位于 `node/on/src/governance.rs`。提案及付款读取、冷签准备、旧票核对、换钥联署和回执查询通过同文件的执行函数接入统一会话。链上中国由各储备模块登记治理路由和机构权限，签名准备、提交及回执调用携带该模块声明的原用途。Node 按固定机构、原调用及已验证的会话执行链上业务。Node 按运行中模块声明确认原签名用途的归属，仅对声明保留的会话保存终态。六项导航、各机构操作表单及历史表决页面由三个链上中国模块装配，链上中国宿主共用提案、付款和回执视图。浏览器中的原签名续办沿用既有存储键和请求编号。历史票据只开放原模块明确登记的准备、恢复和回执路径，链上原票据及当前钱包绑定继续由 Node 复核。

桌面总装在 `node/src/lib.rs` 的 `desktop` 分区，平台启停和节点侧接入在 `node/on/src/`。两产品共用的节点能力放在节点共享层，各产品公共能力和业务实现分别由产品 `src/` 与各业务模块维护。
