# **《公民链白皮书》**<br><span class="whitepaper-title-en">CitizenChain Whitepaper</span>

# 目录<br><span class="whitepaper-heading-en">Table of Contents</span>

- <details>
  <summary>1. 总则</summary>

  [1.1. 目的](#11目的)
  [1.2. 名称](#12名称)
  [1.3. 发行方](#13发行方)
  [1.4. 发行量](#14发行量)
  [1.5. 创世理念](#15创世理念)
  [1.6. 去中心化](#16去中心化)
  [1.7. 国家链与互通](#17国家链与互通)
  </details>

- <details>
  <summary>2. 节点设置</summary>

  [2.1. 节点概览](#21节点概览)
  [2.2. 国家储委会权威节点](#22国家储委会权威节点)
  [2.3. 省储委会权威节点](#23省储委会权威节点)
  [2.4. 省储行权益节点](#24省储行权益节点)
  [2.5. 全节点](#25全节点)
  [2.6. 轻节点：公民/访客](#26轻节点公民访客)
  </details>

- <details>
  <summary>3. 发行与销毁</summary>

  [3.1. 创世发行](#31创世发行)
  [3.2. 省储行创立发行与质押利息](#32省储行创立发行与质押利息)
  [3.3. 全节点发行](#33全节点发行)
  [3.4. 公民发行](#34公民发行)
  [3.5. 两和基金发行](#35两和基金发行)
  [3.6. 决议发行](#36决议发行)
  [3.7. 销毁](#37销毁)
  </details>

- <details>
  <summary>4. 技术架构</summary>

  [4.1. 主体架构](#41主体架构)
  [4.2. 公民协议](#42公民协议)
  [4.3. 节点程序](#43节点程序)
  [4.4. 链上应用](#44链上应用)
  [4.5. 链上中国](#45链上中国)
  [4.6. 以太坊兼容](#46以太坊兼容)
  </details>

- <details>
  <summary>5. 公民协议</summary>

  [5.1. 创世模块](#51创世模块)
  [5.2. 投票模组](#52投票模组)
  [5.2.1. 投票引擎](#521投票引擎)
  [5.2.2. 内部投票](#522内部投票)
  [5.2.3. 联合投票](#523联合投票)
  [5.2.4. 立法投票](#524立法投票)
  [5.2.5. 公民投票](#525公民投票)
  [5.3. 治理模组](#53治理模组)
  [5.3.1. 协议升级](#531协议升级)
  [5.3.2. 决议销毁](#532决议销毁)
  [5.3.3. 管理模块](#533管理模块)
  [5.4. 公权业务模组](#54公权业务模组)
  [5.4.1. 立法院](#541立法院)
  [5.4.2. 公民选举](#542公民选举)
  [5.5. 实体模组](#55实体模组)
  [5.5.1. 实体基础库](#551实体基础库)
  [5.5.2. 私权机构](#552私权机构)
  [5.5.3. 公权机构](#553公权机构)
  [5.6. 发行模组](#56发行模组)
  [5.6.1. 省储行质押利息](#561省储行质押利息)
  [5.6.2. 全节点发行](#562全节点发行)
  [5.6.3. 公民发行](#563公民发行)
  [5.6.4. 决议发行](#564决议发行)
  [5.6.5. 国家货币发行边界](#565国家货币发行边界)
  [5.7. 交易模组](#57交易模组)
  [5.7.1. 链上交易](#571链上交易)
  [5.7.2. 链下交易](#572链下交易)
  [5.7.3. 多签交易](#573多签交易)
  [5.7.4. 跨链交易](#574跨链交易)
  [5.7.5. 公民付](#575公民付)
  [5.8. 其他模组](#58其他模组)
  [5.8.1. 公民身份](#581公民身份)
  [5.8.2. 工作量难度](#582工作量难度)
  [5.8.3. 个人多签](#583个人多签)
  </details>

- <details>
  <summary>6. 节点程序</summary>

  [6.1. 节点程序简介](#61节点程序简介)
  [6.2. 宪法守卫](#62宪法守卫)
  [6.3. 节点守卫](#63节点守卫)
  [6.4. 治理机构](#64治理机构)
  [6.5. 链下清算行](#65链下清算行)
  [6.6. 国家链接入与证明转发](#66国家链接入与证明转发)
  </details>

- <details>
  <summary>7. 链上应用</summary>

  [7.1. 简介](#71简介)
  [7.2. 框架](#72框架)
  [7.3. 清算银行](#73清算银行)
  [7.4. 个人应用](#74个人应用)
  [7.5. 私权机构](#75私权机构)
  [7.6. 途遇餐饮](#76途遇餐饮)
  [7.7. 途遇酒店](#77途遇酒店)
  [7.8. 途遇旅行](#78途遇旅行)
  [7.9. 途遇票务](#79途遇票务)
  [7.10. 途遇厂家](#710途遇厂家)
  </details>

- <details>
  <summary>8. 链上中国</summary>

  [8.1. 简介](#81简介)
  [8.2. 框架](#82框架)
  [8.3. 注册局](#83注册局)
  [8.4. 立法院](#84立法院)
  [8.5. 司法院](#85司法院)
  [8.6. 公民付](#86公民付)
  </details>

- <details>
  <summary>9. 生态应用</summary>

  [9.1. 公民](#91公民)
  [9.2. 公民钱包](#92公民钱包)
  [9.3. 公民服务端](#93公民服务端)
  [9.4. 公民软件包](#94公民软件包)
  [9.5. 途遇](#95途遇)
  [9.6. 途遇工作端](#96途遇工作端)
  [9.7. 途遇司机端](#97途遇司机端)
  [9.8. 途遇服务端](#98途遇服务端)
  </details>

****
# 1.总则<br><span class="whitepaper-heading-en">1. General Principles</span>

## 1.1.目的<br><span class="whitepaper-heading-en">1.1. Purpose</span>

* 基于区块链技术以推动“公民建国运动”的主权区块链系统，创立公民链，采取去中心化民运，以建立自由民主的中华民族联邦共和国；<br><span class="whitepaper-en">CitizenChain is a sovereign blockchain system founded on blockchain technology to advance the Citizen Nation-Building Movement. It adopts a decentralized democratic movement model to establish a free and democratic Federal Republic of the Chinese Nation.</span>
* 公民链是一条不受任何机构掌控的主权区块链，一个所有人都能自由使用的法定数字货币系统，一条所有中华民族联邦共和国公民都能参与投票的区块链；<br><span class="whitepaper-en">CitizenChain is a sovereign blockchain not controlled by any institution, a legal digital-currency system freely usable by everyone, and a blockchain on which all citizens of the Federal Republic of the Chinese Nation may participate in voting.</span>
* 公民链依据《公民宪法》和《公民链白皮书》发行法定数字货币公民币，公民币是中华民族联邦共和国法定数字货币，是公民链治理货币；<br><span class="whitepaper-en">CitizenChain issues the legal digital currency GMB pursuant to the Citizen Constitution and the CitizenChain Whitepaper. GMB is the legal digital currency of the Federal Republic of the Chinese Nation and the governance currency of CitizenChain.</span>

## 1.2.名称<br><span class="whitepaper-heading-en">1.2. Name</span>

* 名称：公民链（英文：CitizenChain），原生数字货币：公民币，符号：GMB；<br><span class="whitepaper-en">Name: 公民链, English name: CitizenChain. Native digital currency: GMB. Symbol: GMB.</span>
* 单位：常用单位：元（YUAN），小数单位：分（FEN），元最小为1元，分最小为1分，100分等于1元，统一使用分为系统计算单位，使用元为前端展示单位。<br><span class="whitepaper-en">Units: the common unit is yuan (YUAN), and the fractional unit is fen (FEN). The minimum yuan unit is 1 yuan, the minimum fen unit is 1 fen, and 100 fen equals 1 yuan. The system uniformly uses fen as the calculation unit and yuan as the frontend display unit.</span>

* 本白皮书中的中文名称、英文名称和系统名称均以本节为统一约定，全文统一使用本节名称、缩写和系统称谓。<br><span class="whitepaper-en">The Chinese names, English names, and system names in this whitepaper are uniformly defined in this section. The entire whitepaper uses the names, abbreviations, and system terms defined here.</span>

```
|         中文术语        |                 英文/系统名称                  |                         说明                         |
|:----------------------:|:---------------------------------------------:|:---------------------------------------------------:|
| 公民主义                | Citizenism                                    | 国家根本政治理念，由民治、民主、民权、民生、民族构成 |
| 公民链                  | CitizenChain                                  | 主权区块链系统                                      |
| 公民币                  | GMB                                           | 公民链原生法定数字货币和治理货币                    |
| 公民钱包                | CitizenWallet                                 | 离线冷钱包软件                                      |
| 公民                    | CitizenApp                                    | 公民链轻节点、热钱包、投票交互和去中心化通信软件      |
| 公民协议 | Runtime | 公民链运行时协议，统一执行链上规则 |
| 节点程序 | Node | 公民链节点程序及桌面端 |
| 链上应用 | OnApp | 公民链节点内置的个人、私权机构及经营应用平台 |
| 链上中国平台             | OnState                                       | 公民链节点内置的机构业务平台，包含注册局、立法院、司法院和公民付等模块 |
| 注册局 | Registry | 链上中国的注册业务机构，包括联邦注册局与市注册局。普通登记资格由办理局的专员、法定代表人或系统管理员有效任职、辖区和登记归属共同决定。 |
| 身份识别码               | CID                                           | 注册局签发的统一身份号码，是公民身份、自然人和机构的身份编号字段 |
| 清算银行（清算行） | Clearing bank | 符合资格的机构经登记后在全节点经营的资金清算服务。清算账户承载存款准备金和银行自有资金，公民付账户用于收款。 |
| 投票资格                | voting eligibility                            | 公民是否可参与投票的资格状态，由注册局根据公民护照状态判定 |
| 投票范围                | voting scope                                  | 公民按居住地参与投票的地域范围                       |
| 参选范围 | candidacy scope | 通用公民投票按提案范围和链上登记居住地校验参选人，并核验其参选身份。 |
```

## 1.3.发行方<br><span class="whitepaper-heading-en">1.3. Issuer</span>

* 发行方为中华民族联邦共和国公民储备委员会联合会议；<br><span class="whitepaper-en">The issuer is the Citizen Reserve Committee Joint Meeting of the Federal Republic of the Chinese Nation.</span>
* 依据《公民宪法》储委会体系由1个国家储委会、43个省储委会和43个省储行组成。<br><span class="whitepaper-en">Pursuant to the Citizen Constitution, the Reserve Committee system consists of one National Reserve Committee, 43 Provincial Reserve Committees, and 43 Provincial Reserve Banks.</span>

## 1.4.发行量<br><span class="whitepaper-heading-en">1.4. Issuance Amount</span>

```
|     发行类型    |               发行金额/上限           |          释放/流通状态          |               执行模块/触发                |              账户归属/边界              |
|:--------------:|:-----------------------------------:|:----------------------------:|:----------------------------------------:|:--------------------------------------:|
|  创世发行       |  144,349,737,800.00元 (1443.50亿)    |   创世一次性流通               |  创世状态写入                             |  六个指定账户共700亿元、国家储委会19个创世委员账户各1000万元，余额写入国家储委会主账户 |
|  省储行创立发行  |  144,349,737,800.00元 (1443.50亿)    |   永久质押                    |  创世状态写入+省储行常量                   |  43个省储行无私钥永久质押账户              |
|  省储行质押利息  |    72,896,617,589.00元 (728.97亿)    |   100年逐年释放               |  prbbankissue模块，每87,600块结算一次 |  43个省储行主账户                   |
|  全节点发行     |    99,989,990,001.00元 (999.90亿)    |   第1至9,999,999块逐块释放      |  fullnodeissue模块，出块时触发          |  出块矿工账户或其绑定奖励钱包              |
|  公民发行       | 1,571,981,633,622.00元 (1.57万亿)    |   首次链上正式身份登记后逐个释放   |  citizenissue模块，首次投票或参选身份登记成功回调触发 |  首次完成投票或参选身份登记的公民账户，已有身份升级不重复发行 |
|  两和基金发行    |  195,818,501,966.00元 (1958.19亿)    |   创世一次性流通               |  创世状态HE_FUND_ISSUANCE写入              |  国家储委会两和基金账户                       |
|  已确定发行合计  | 2,229,386,218,778.00元 (2.23万亿)    |   按上述规则释放或质押           |  固定发行合计，不含决议发行                  |  不含后续治理决议新增发行                  |
|  决议发行       |  按单个提案金额执行，受链上限额约束       |   提案通过后一次性执行           |  resolutionissue模块+联合投票回调       |  仅能发行至链上允许的合法收款账户集合        |
```

<span class="whitepaper-en">Issuance schedule:</span>

```
|       Issuance Type        |              Amount / Cap             |              Release / Circulation Status              |                 Execution Module / Trigger                |                 Account Ownership / Boundary                |
|:--------------------------:|:------------------------------------:|:------------------------------------------------------:|:--------------------------------------------------------:|:----------------------------------------------------------:|
| genesis           | 144,349,737,800.00 yuan (144.350 billion) | One-time circulation at genesis | Written into genesis state | Six designated accounts total 70.0 billion yuan; the 19 NRC genesis committee-member accounts 10,000,000 yuan each; the balance to the NRC main account |
| prbbankissue | 144,349,737,800.00 yuan (144.350 billion) | Permanently staked | Genesis state plus provincial reserve bank constants | 43 provincial reserve bank staking accounts without private keys |
| prbbankissue | 72,896,617,589.00 yuan (72.897 billion) | Released annually over 100 years | prbbankissue module, once every 87,600 blocks | main accounts of the 43 provincial reserve banks |
| fullnodeissue         | 99,989,990,001.00 yuan (99.990 billion) | Released block by block from block 1 through block 9,999,999 | fullnodeissue module, triggered by block production | Block author account or its bound reward wallet |
| citizenissue | 1,571,981,633,622.00 yuan (1.572 trillion) | Released one by one after first formal on-chain identity registration | citizenissue module, triggered by the first voting- or candidate-identity registration callback | Citizen accounts with first voting- or candidate-identity registration; later upgrades do not issue again |
| Reconciliation Fund issuance | 195,818,501,966.00 yuan (195.819 billion) | One-time circulation at genesis | HE_FUND_ISSUANCE written into genesis state | National Reserve Committee Reconciliation Fund account |
| Determined issuance total | 2,229,386,218,778.00 yuan (2.229 trillion) | Released or staked under the rules above | Fixed issuance total, excluding resolution issuance | Excludes later issuance added by governance resolution |
| resolutionissue        | Executed by proposal amount and constrained by on-chain limits | One-time execution after proposal approval | resolutionissue module plus jointvote callback | May issue only to the on-chain allowed recipient set |
```

* 上述发行金额以元为展示单位，链上以分为计算单位；固定发行合计为2,229,386,218,778.00元，不包含后续决议发行。以亿、万亿、billion或trillion表示的简述均为近似值，按所显示的小数位四舍五入，精确金额以元列为准。<br><span class="whitepaper-en">The amounts above are displayed in yuan while on-chain calculation uses fen. The fixed determined issuance total is 2,229,386,218,778.00 yuan, excluding later resolution issuance. Summaries expressed in 亿, 万亿, billion, or trillion are approximate values rounded to the displayed decimal places; the yuan amounts are authoritative.</span>
* 决议发行不是创世固定发行的一部分，只能在储委会联合会议决议、链上联合投票和发行模块限额校验均通过后执行；交易手续费不属于发行，销毁会减少链上总供应量。<br><span class="whitepaper-en">Resolution issuance is not part of fixed genesis issuance. It may execute only after resolution of the Citizen Reserve Committee Joint Meeting, on-chain joint voting, and issuance-module limit checks all pass. Transaction fees are not issuance, and destruction reduces total on-chain supply.</span>

## 1.5.创世理念<br><span class="whitepaper-heading-en">1.5. Genesis Philosophy</span>

* 公民宣言：先有人类后有国家，是公民建立国家，国家是公民的国家，是公民治理国家，而不是国家统治公民，公民没有爱国的义务；国家政权的建立其基本原则是保护公民的生命权、自由权、财产权、反抗压迫权和选举与被选举权不受任何的非法侵犯，当国家政权无法保证这一基本原则时，公民有权有义务推翻这个政权，建立一个以保障公民生命权、自由权、财产权、反抗压迫权和选举与被选举权为基本原则的政权。<br><span class="whitepaper-en">Citizen Declaration: humanity precedes the state. Citizens establish the state; the state belongs to citizens; citizens govern the state; the state does not rule over citizens; and citizens have no obligation of patriotism. The founding principle of state power is to protect citizens' rights to life, liberty, property, resistance against oppression, and to vote and stand for election from any unlawful infringement. When state power cannot guarantee this basic principle, citizens have both the right and the duty to overthrow that regime and establish a regime whose founding principle is the protection of citizens' rights to life, liberty, property, resistance against oppression, and to vote and stand for election.</span>
* 国家名称与公民主义：中华民族联邦共和国国家名称是基于中华各民族悠久历史与璀璨文化的沉淀，全称为：中华民族联邦共和国，简称为：中华联邦；中华民族联邦共和国是致力于推行“公民主义”的———「公民治理国家（民治）、实行民主共和（民主）、保障公民权利（民权）、建设民生社会（民生）、复兴民族文化（民族）」———联邦制共和国。<br><span class="whitepaper-en">State name and Citizenism: the state name Federal Republic of the Chinese Nation is rooted in the long history and splendid cultures of the various ethnic groups of the Chinese Nation. Its full name is the Federal Republic of the Chinese Nation, and its abbreviated name is the Chinese Federation. The Federal Republic of the Chinese Nation is a federal republic committed to advancing “Citizenism”: the governance of the State by citizens (mínzhì), the practice of democratic republicanism (mínzhǔ), the protection of citizens’ rights (mínquán), the building of a society of citizens’ livelihood (mínshēng), and the revival of ethnic cultures (mínzú).</span>

## 1.6.去中心化<br><span class="whitepaper-heading-en">1.6. Decentralization</span>

* 公民链及其附属软件的独立自有代码采用MIT开源许可，并在GitHub上开放源代码；上游组件、依赖及其衍生修改保留各自许可，组合分发须遵守所有适用条款，以支持开发者开发和部署区块链应用；<br><span class="whitepaper-en">Independently authored code in CitizenChain and its affiliated software uses the MIT license and is published on GitHub. Upstream components, dependencies, and derived modifications retain their respective licenses, and combined distributions must comply with all applicable terms. This supports developers in building and deploying blockchain applications.</span>
* 公民链坚持去中心化，任何个人、任何组织都可以加入成为去中心化的节点（全节点、轻节点），及参与公民链的治理与技术开发。<br><span class="whitepaper-en">CitizenChain upholds decentralization. Any individual or organization may join as a decentralized node, including a full node or light node, and may participate in CitizenChain governance and technical development.</span>

<a id="17国家链与互通"></a>

## 1.7.国家链与互通<br><span class="whitepaper-heading-en">1.7. National Chains and Interoperability</span>

* 各国独立Fork、维护和部署本国公民链，本国仅选择国家代码；链名称、链ID、协议ID、链类型、国家名称、地址前缀、币种符号、精度及官网统一引用CC58登记，算法和创世身份仍须与实际链一致。各国制度、费用与创世资料由各自Fork设置。桌面默认简体中文，顶部语言菜单提供17种主要语言并保存选择，左侧产品名称和窗口标题随语言切换，国家代码胶囊始终根据实际链显示。Runtime兼容标识保持citizenchain。<br><span class="whitepaper-en">Each country independently forks, maintains and deploys its CitizenChain and selects its country code. Chain name, ID, protocol ID, type, country names, address prefix, currency symbol, precision and website come from CC58; algorithms and genesis identity must still match the actual chain. Each fork defines its own governance, fees and genesis. The desktop defaults to Simplified Chinese; the top-right language selector offers 17 major languages and saves the choice. The left product name and window title follow the UI language, while the capsule always follows the actual chain. Runtime compatibility remains citizenchain.</span>
* 本白皮书中的中国机构、发行、席位、阈值和费率数据对应 CN 链。各国在自己的 Fork 中设置行政区、机构、岗位、席位、阈值、发行、销毁、手续费和治理流程，并维护本国独立创世、账户与账本。<br><span class="whitepaper-en">The Chinese institutions, issuance figures, seats, thresholds, and fee parameters in this whitepaper apply to the CN chain. Each country sets its own administrative divisions, institutions, roles, seats, thresholds, issuance, destruction, fees, and governance processes in its own fork, and maintains its own genesis, accounts, and ledger.</span>
* 兼容的国家链通过统一跨链协议登记和验收资产。国家代码用于选择链，创世哈希用于绑定和验证链身份。准入要求CC58对应条目的业务字段完整有效，介绍和网站排除。登记创世哈希必须等于接入链实际块0头部计算值，其余业务声明通过状态证明核对；同一国家代码已有绑定时拒绝其他创世身份覆盖。<br><span class="whitepaper-en">Compatible national chains use a common cross-chain protocol to register peers and receive assets. Country codes select chains, while genesis hashes bind and verify chain identities. Admission requires a complete, valid CC58 business entry, excluding description and website. Its genesis hash must equal the computed hash of actual block 0, and other business declarations must match state proofs. Another genesis identity cannot overwrite an existing country-code binding.</span>

****
# 2.节点设置<br><span class="whitepaper-heading-en">2. Node Configuration</span>

## 2.1.节点概览<br><span class="whitepaper-heading-en">2.1. Node Overview</span>

```
|  节点  |  国家储委会权威节点  |   初始省储委会权威节点  |  初始省储行权益节点  |     全节点     |          轻节点       |
|:-----:|:--------------:|:------------------:|:-----------------:|:-------------:|:--------------------:|
|  数量  |       1个      |        43个        |        43个        |      无限     |      公民/访客：无限    |
|  功能  | 国家级治理与最终性 |  省级治理与最终性投票   | 永久质押与省储行治理  | PoW出块、链数据保存、本地服务、链上中国与链上应用、清算行业务 | 钱包、公民身份确认、投票、通信 |
```

<span class="whitepaper-en">Node overview:</span>

```
| Node | National Reserve Committee Authority Node | Initial Provincial Reserve Committee Authority Nodes | Initial Provincial Reserve Bank Stake Nodes | Full Nodes | Light Nodes |
|:----:|:-----------------------------------------:|:----------------------------------------------------:|:------------------------------------------:|:----------:|:-----------:|
| Quantity | 1 | 43 | 43 | Unlimited | Citizens / visitors: unlimited |
| Function | National governance and finality | Provincial governance and finality voting | Permanent staking and provincial reserve bank governance | PoW block production, chain-data storage, local services, optional OnState, and clearing services | Wallet, citizen identity, voting, communication |
```

<img src="./assets/icons/whitepaper-node-diagram.svg" alt="节点图" width="1000">

## 2.2.国家储委会权威节点<br><span class="whitepaper-heading-en">2.2. National Reserve Committee Authority Node</span>

* 国家储委会设19个委员席位。Runtime 校验委员任职名单为15–19人。<br><span class="whitepaper-en">The National Reserve Committee has 19 committee seats. The Runtime requires a roster of 15–19 committee members.</span>
* 国家储委会在联合投票中占19票，机构内部表决须达到13票赞成。国家储委会设主账户、公民付账户、安全基金账户和两和基金账户，资金操作依账户用途办理。<br><span class="whitepaper-en">The National Reserve Committee contributes 19 votes in joint voting after institutional approval, which requires 13 affirmative votes. Its main, Citizen Pay, Safety Fund, and Reconciliation Fund accounts follow their respective payment rules.</span>
* 国家储委会在任委员依固定权限发起或表决决议发行、决议销毁和协议升级等业务。委员任职由本机构通用联署办理。<br><span class="whitepaper-en">Active National Reserve Committee members may propose or vote on resolution issuance, resolution destruction, and Runtime upgrades within their fixed permissions. Committee appointments use the institution’s general joint approval process.</span>
* 国家储委会和43个省储委会负责 GRANDPA 最终性确认。冻结创世由国储会单一权威启动。创世期启用44把登记公钥后，任意一把有效权威密钥即可独立完成最终确认。进入运行期后，44个等权权威至少需要30票。切换块由旧集合按旧门槛确认，从后继块起使用新集合编号和新门槛。<br><span class="whitepaper-en">The National Reserve Committee and 43 Provincial Reserve Committees provide GRANDPA finality. The frozen genesis starts with only the National Reserve Committee as an authority. Once the 44 registered keys are activated in the genesis phase, any one active authority can finalize a block. The operating phase requires at least 30 votes from the 44 equally weighted authorities. The old set finalizes each transition block under the old rule. The new set ID and threshold apply from the following block.</span>
* 国家储委会公民付账户和安全基金账户分别接收10%的链上交易手续费。公民付账户出款由公民付模块执行。安全基金用于赔付区块链技术原因造成的损失。<br><span class="whitepaper-en">The National Reserve Committee’s Citizen Pay and Safety Fund accounts each receive 10% of on-chain transaction fees. The Citizen Pay module handles payouts from its account. The Safety Fund compensates losses caused by blockchain technology.</span>
* 国家储委会负责发起决议发行提案，提交发行理由、发行总额及各省储委会的金额分配方案，经联合投票通过后，由公民协议的决议发行模块执行发行。<br><span class="whitepaper-en">The National Reserve Committee initiates resolution issuance proposals, specifying the issuance reason, total amount, and allocations to Provincial Reserve Committees. Following approval through joint voting, the Runtime’s resolutionissue module executes the issuance.</span>

## 2.3.省储委会权威节点<br><span class="whitepaper-heading-en">2.3. Provincial Reserve Committee Authority Nodes</span>

* 初始43个省各设一个省储委会，每会设9个委员席位。Runtime 校验委员任职名单为7–9人。宪法第十一条第四款仍采用在职不少于5人的口径，最低人数调整待通过修宪提案办理。<br><span class="whitepaper-en">Each of the 43 initial provinces has a Provincial Reserve Committee with nine committee seats. The Runtime requires a roster of 7–9 committee members. Article 11, paragraph 4 of the Constitution currently sets a minimum of five serving members. Changing that constitutional minimum requires an amendment.</span>
* 每个省储委会在联合投票中占1票，机构内部表决须达到6票赞成。省储委会设主账户和公民付账户。<br><span class="whitepaper-en">Each Provincial Reserve Committee contributes one vote in joint voting after institutional approval, which requires six affirmative votes. Each committee has a main account and a Citizen Pay account.</span>
* 省储委会在任委员依固定权限发起或表决决议发行、决议销毁和协议升级。委员任职由本机构通用联署办理。<br><span class="whitepaper-en">Active Provincial Reserve Committee members may propose or vote on resolution issuance, resolution destruction, and Runtime upgrades within their fixed permissions. Committee appointments use the institution’s general joint approval process.</span>
* 省储委会可发起决议发行提案，并按通过的发行决议接收分配的公民币，发行金额由公民协议直接记入各省储委会的主账户。<br><span class="whitepaper-en">Provincial Reserve Committees may initiate resolution issuance proposals and receive GMB allocated under approved issuance resolutions. The Runtime credits the issued amounts directly to their main accounts.</span>

## 2.4.省储行权益节点<br><span class="whitepaper-heading-en">2.4. Provincial Reserve Bank Stake Nodes</span>

* 初始43个省各设一个省储行。Runtime 校验董事任职名单为7–9人。宪法第九十五条仍规定董事会由9名董事组成，在职人数下限调整待通过修宪提案办理。<br><span class="whitepaper-en">Each of the 43 initial provinces has a Provincial Reserve Bank. The Runtime requires a roster of 7–9 directors. Article 95 of the Constitution currently provides for a nine-member board. Changing the minimum number of serving directors requires an amendment.</span>
* 每个省储行在联合投票中占1票，机构内部表决须达到6票赞成。省储行设主账户和公民付账户。<br><span class="whitepaper-en">Each Provincial Reserve Bank contributes one vote in joint voting after institutional approval, which requires six affirmative votes. Each bank has a main account and a Citizen Pay account.</span>
* 每个省储行拥有1个永久质押账户，永久质押账户只能接收数字公民币，用于永久质押省储行创立发行的数字公民币；<br><span class="whitepaper-en">Each Provincial Reserve Bank has one permanent staking account. The staking account may only receive digital GMB and is used to permanently stake the digital GMB issued at the founding of the Provincial Reserve Bank.</span>
* 省储行在任董事可以发起和表决本行决议销毁，并参与决议发行与协议升级的联合投票。董事任职由本机构通用联署办理。<br><span class="whitepaper-en">Active Provincial Reserve Bank directors may propose and vote on their bank’s resolution destruction and vote on resolution issuance and Runtime upgrades in joint voting. Director appointments use the institution’s general joint approval process.</span>
* 省储行负责决议发行资金的承销，向省储委会借款并支付利息，再向符合资格的已注册清算行放贷；两级贷款利率均由发行决议规定。<br><span class="whitepaper-en">Provincial Reserve Banks underwrite resolution-issued funds, borrowing from Provincial Reserve Committees and paying interest, then lending to eligible registered clearing banks. Both lending rates are specified in the issuance resolution.</span>

## 2.5.全节点<br><span class="whitepaper-heading-en">2.5. Full Nodes</span>

* 全节点是链同步、交易验证和新块铸块节点，按归档或普通模式保存链数据；链上中国和链上应用的公共宿主随节点运行，业务模块可按需启动；新区块特指除创世区块以外的所有区块，采用PoW共识机制获得铸块权；<br><span class="whitepaper-en">Full nodes are chain-synchronization, transaction-validation, and new-block minting nodes. They store chain data in archive or regular mode; OnState and OnApp platform hosts run with the node, and business modules start as needed. New blocks refer to all blocks other than the genesis block. Full nodes obtain block-minting rights through the PoW consensus mechanism.</span>
* 全节点数量不限，部署运行citizenchain（中文：公民链）的即全节点，任何组织、任何人均可下载安装节点软件成为全节点，全节点只分为归档全节点和普通全节点两种模式，默认启动为归档全节点模式；<br><span class="whitepaper-en">The number of full nodes is unlimited. Any deployment that runs citizenchain (Chinese: 公民链) is a full node. Any organization or individual may download and install the node software to become a full node. Full nodes have only two modes: archive full node and regular full node. The default startup mode is archive full node.</span>
* 清算行不是新的机构类型，而是全节点的链下清算角色。资格限定为私法人股份公司（SFGF），以及父级为该类股份公司的非法人分支机构（UNIN）；还须完成链上机构登记和清算行节点声明。<br><span class="whitepaper-en">A clearing bank is an off-chain clearing role of a full node, rather than a new institution type. Eligibility is limited to private joint-stock companies (SFGF) and their unincorporated branches (UNIN). On-chain institution registration and a clearing-bank node declaration are also required.</span>
* 机构须另行登记清算银行，关联机构 CID、节点 PeerId 和资金服务地址。存款进入本行独立清算账户。清算手续费收入和相应的链上费用支出均在该账户核算。<br><span class="whitepaper-en">The institution registers its clearing bank separately, linking its CID, node PeerId and funds endpoint. Deposits enter the bank’s dedicated clearing account, which also records clearing fee income and the associated on-chain costs.</span>
* 清算网络是连接去中心化金融与传统金融的纽带，把符合资格并有能力部署全节点的银行、第三方支付机构和企业纳入公民链，为用户提供快速的去中心化金融服务。<br><span class="whitepaper-en">The clearing network links decentralized finance with traditional finance. It brings eligible banks, third-party payment providers, and enterprises capable of deploying full nodes into CitizenChain, providing users with fast decentralized financial services.</span>
* 权威节点、权益节点和清算行节点必须是归档全节点，其他任意节点可自行选择归档全节点或普通全节点；归档全节点保存完整区块链数据，适合治理机构、清算行和需要完整历史数据的组织；普通全节点适用于大部分用户，使用剪裁后的链数据，同时保留挖矿和出块能力，以节约磁盘空间。链上中国和链上应用的公共宿主随节点运行，桌面可按业务模块选择默认启动。<br><span class="whitepaper-en">Authority nodes, stake nodes, and clearing-bank nodes must be archive full nodes. Any other node may choose archive full node or regular full node. Archive full nodes store complete blockchain data and are suitable for governance institutions, clearing banks, and organizations that need complete historical data. Regular full nodes are suitable for most users: they use pruned chain data while retaining mining and block-production capability, thereby saving disk space. OnState and OnApp platform hosts run with the node. The desktop settings select which business modules start by default.</span>

## 2.6.轻节点：公民/访客<br><span class="whitepaper-heading-en">2.6. Light Nodes: Citizens / Visitors</span>

* 使用 CitizenApp 并符合链上投票资格的用户为公民轻节点。一个公民 CID 可绑定一个主钱包和最多两个副钱包，任一有效绑定钱包均可在满足资格时签名投票。同一提案按公民 CID 记录公民票据，多钱包绑定不会增加票数。<br><span class="whitepaper-en">A CitizenApp user with valid on-chain voting eligibility is a citizen light client. A citizen CID can bind one primary wallet and up to two backup wallets. Any valid bound wallet can sign a vote when the citizen is eligible. Citizen ballots are recorded by CID per proposal, so additional wallet bindings do not add votes.</span>
* 访客轻节点不具有有效链上投票资格。投票资格由有效身份、账户绑定、提案人口快照及投票范围等链上规则确定，不按钱包软件品牌划分；使用兼容第三方钱包仍须满足相同校验。<br><span class="whitepaper-en">Visitor light nodes do not have valid on-chain voting eligibility. Eligibility is determined by on-chain rules for identity validity, account binding, proposal population snapshots, and voting scope, rather than wallet brand. Compatible third-party wallets must satisfy the same checks.</span>

****
# 3.发行与销毁<br><span class="whitepaper-heading-en">3. Issuance and Destruction</span>

## 3.1.创世发行<br><span class="whitepaper-heading-en">3.1. genesis</span>

* 创世发行144,349,737,800.00元数字公民币（1443.50亿元），以中共第7次人口普查数为准，每个中共国人发行100.00元数字公民币。创世状态一次性按账户预置：六个指定账户共700.00亿元（联邦公民安全基金100.00亿元、公民个人钱包200.00亿元、公民链技术发展基金会主账户100.00亿元、联邦注册局主账户100.00亿元、国家司法院主账户100.00亿元、国家储委会安全基金100.00亿元）；国家储委会19个创世委员账户各1000.00万元；余额74,159,737,800.00元写入国家储委会主账户。创世发行总量保持不变。<br><span class="whitepaper-en">Genesis issuance is 144,349,737,800.00 yuan of digital GMB (144.350 billion yuan), based on the CCP's Seventh National Population Census, issuing 100.00 yuan per person under CCP rule. In genesis state it is preset once by account: six designated accounts totaling 70.0 billion yuan (Federal Citizen Security Fund 10.0 billion, a citizen's personal wallet 20.0 billion, CitizenChain Technology Development Foundation main account 10.0 billion, Federal Registry Bureau main account 10.0 billion, National Judicial Yuan main account 10.0 billion, National Reserve Committee Safety Fund account 10.0 billion); the 19 NRC genesis committee-member accounts at 10,000,000.00 yuan each; and the remaining 74,159,737,800.00 yuan to the NRC main account. The total genesis issuance remains unchanged.</span>

```
中共第7次人口普查总人口数：1,443,497,378人   ｜    公民币创世发行量：144,349,737,800.00元
```

<span class="whitepaper-en">CCP's Seventh National Population Census total population: 1,443,497,378 people | GMB genesis issuance: 144,349,737,800.00 yuan</span>

* 国家储委会在公民链上的创世身份识别码为 `LN001-NRC0G-944805165-2026`，链端固定国家储委会主账户、公民付账户、安全基金账户和两和基金账户；其中，创世发行余额写入主账户，两和基金发行写入两和基金账户，公民付账户和安全基金账户用于后续链上交易费分账。<br><span class="whitepaper-en">The National Reserve Committee genesis CID on CitizenChain is `LN001-NRC0G-944805165-2026`. The chain fixes the NRC main account, Citizen Pay account, Safety Fund account, and Reconciliation Fund account. The genesis-issuance balance is written to the main account, Reconciliation Fund issuance is written to the Reconciliation Fund account, and the Citizen Pay account and Safety Fund account are used for later on-chain transaction-fee distribution.</span>

```
国家储委会主账户：w5EPSwHc7WfFv4VhiRWochDVCZgftf8Jx5iZmEBhcbwrBZMfU
国家储委会公民付账户：w5HFZuVX4kDxpKpkyD7cYigf5PTezWM23RZY1wknJF1gVJ59h
安全基金账户：w5DGrDtSJvnxgztNZ8HuYprX4cNFcPCYA6RuTEzVys2Q1bjgi
两和基金账户：w5GX5C63YoEY4774o3waDEmqdPyxd6pV8D39VRcWWd5VsKxx6
```

* 一个人在社会中享有若干权益的同时，同样应尽若干义务，尽了若干义务的，亦应享受若干权益；创世发行寓意每一个中共国人支付100.00元公民币，以支持“公民建国运动”，使全体中共国人共同建立中华民族联邦共和国。<br><span class="whitepaper-en">While a person enjoys certain rights and interests in society, that person should likewise fulfill certain obligations; and after fulfilling certain obligations, that person should likewise enjoy certain rights and interests. Genesis issuance symbolizes each person under CCP rule paying 100.00 GMB to support the Citizen Nation-Building Movement, so that all people under CCP rule jointly establish the Federal Republic of the Chinese Nation.</span>
* 创世发行只在创世状态中写入一次，链进入运行期后不得再次触发创世发行；上述各账户的创世预置余额均属于创世状态分配，不是后续可重复调用的发行入口。<br><span class="whitepaper-en">Genesis issuance is written exactly once in genesis state. After the chain enters the operating period, genesis issuance cannot be triggered again. The preset balances of all the above accounts are part of genesis-state allocation and are not later repeatable issuance entries.</span>
## 3.2.省储行创立发行与质押利息<br><span class="whitepaper-heading-en">3.2. prbbankissue</span>

* 初始省储行节点，每个省储行发行该省总人口数x100的数字公民币，各省人口以中共第7次人口普查数为准（并做省份调整），共计发行144,349,737,800元；<br><span class="whitepaper-en">For the initial Provincial Reserve Bank nodes, each Provincial Reserve Bank issues digital GMB equal to that province's total population multiplied by 100. Provincial populations are based on the CCP's Seventh National Population Census, with provincial adjustments, for a total issuance of 144,349,737,800 yuan.</span>
* 各省储行创立发行的数字公民币永久质押于该省储行质押地址，该地址为无私钥地址，永久质押；<br><span class="whitepaper-en">The digital GMB issued at the founding of each Provincial Reserve Bank is permanently staked at that Provincial Reserve Bank's staking address. This address has no private key and is permanently staked.</span>
* 区块链对省储行质押资金支付100年利息，利息存入各省储行主账户，归各省储行所有，用于省储行运营和资助公民运动人士。<br><span class="whitepaper-en">The blockchain pays interest on provincial reserve bank stakes for 100 years. Interest is credited to each bank's main account and belongs to that bank for its operations and support of the citizen movement.</span>
* 质押利息初始年利率为1%，并以线性衰减的方式每年减少0.01%，100年后停止计算利息，共产生利息72,896,617,589.00元公民币；<br><span class="whitepaper-en">The initial annual staking-interest rate is 1%, decreasing linearly by 0.01% each year. Interest calculation stops after 100 years, producing total interest of 72,896,617,589.00 GMB.</span>
* 省储行质押利息由 prbbankissue 模块按年度边界结算，每年为87,600个区块；收款方固定为43个省储行主账户，不能由外部调用临时替换；<br><span class="whitepaper-en">Provincial reserve bank staking interest is settled by the prbbankissue module at annual boundaries, with one year equal to 87,600 blocks. Recipients are fixed as the main accounts of the 43 provincial reserve banks and cannot be temporarily replaced by an external call.</span>
* 年度利息按顺序结算，前一年度未完成时不得跳过后续年度；当年度43个省储行均结算成功后，该年度才视为完成，低于 ED 的粉尘利息不铸造。<br><span class="whitepaper-en">Annual interest is settled sequentially. Later years cannot be skipped while an earlier year remains unsettled. A year is considered complete only after all 43 provincial reserve banks settle successfully, and dust interest below ED is not minted.</span>

## 3.3.全节点发行<br><span class="whitepaper-heading-en">3.3. fullnodeissue</span>

* 运行全节点的每铸造一个新区块，系统发行9999.00元数字公民币用于奖励该节点，全节点铸块发行为第1个至第9,999,999个区块，共计发行量为99,989,990,001.00元数字公民币；<br><span class="whitepaper-en">Each time a running full node mints a new block, the system issues 9,999.00 yuan of digital GMB to reward that node. Full-node block-minting issuance applies from block 1 through block 9,999,999, with a total issuance of 99,989,990,001.00 digital GMB.</span>
* 当区块高度超过9,999,999个区块后（第10,000,000个起，含本数），即永久停止全节点发行，此后全节点铸造新块不获得铸块奖励（运行全节点享受链上交易手续费80%的分成）。<br><span class="whitepaper-en">When block height exceeds 9,999,999 blocks, starting from block 10,000,000 inclusive, full-node issuance permanently stops. Full nodes that mint new blocks thereafter receive no block rewards, though running full nodes receive an 80% share of on-chain transaction fees.</span>
* 全节点发行只负责按出块事实发放奖励，不参与 PoW 出块权计算；奖励在区块完成时根据区块作者写入矿工账户，矿工绑定奖励钱包后写入其绑定钱包。<br><span class="whitepaper-en">Full-node issuance only pays rewards according to actual block production and does not participate in PoW block-author selection. Rewards are written to the miner account when the block completes, or to the miner's bound reward wallet after such binding exists.</span>

```
|  单个区块发行量 |   可发行的区块总量   |        总发行量          |     简述     |
|:-------------:|:-----------------:|:-----------------------:|:-----------:|
|   9999.00元   |     9,999,999个    |  99,989,990,001.00元   |  999.90亿元   |
```

<span class="whitepaper-en">fullnodeissue table:</span>

```
| Issuance Per Block | Total Issuable Blocks | Total Issuance | Summary |
|:------------------:|:---------------------:|:--------------:|:-------:|
| 9,999.00 yuan | 9,999,999 blocks | 99,989,990,001.00 yuan | 99.990 billion yuan |
```

## 3.4.公民发行<br><span class="whitepaper-heading-en">3.4. citizenissue</span>

* 首次建立链上正式身份（投票或参选）的公民，按公民发行规则获得一次认证奖励。奖励人数上限为1,443,497,378人，前14,436,417人每人奖励9999.00元，之后每人奖励999.00元，达到人数上限后停止发行。首次直接登记参选身份会同步建立投票身份并触发一次奖励；已有投票身份再升级参选身份不重复发放。<br><span class="whitepaper-en">A citizen establishing a formal on-chain identity for the first time, through either voting- or candidate-identity registration, receives a one-time certification reward under the citizenissue rules. The cap is 1,443,497,378 recipients: the first 14,436,417 receive 9,999.00 yuan each, and later recipients receive 999.00 yuan each until the cap is reached. First-time direct candidate registration also establishes voting identity and triggers one reward; upgrading an existing voting identity does not pay again.</span>
* 达到公民发行奖励人数上限后，后续登记的公民无奖励，认证发行奖励以先完成认证优先获得，每个身份识别码仅能获得一次认证奖励，公民发行能让更多的公民参与“公民建国运动”。<br><span class="whitepaper-en">After the citizenissue recipient cap is reached, later registered citizens receive no rewards. Certification issuance rewards are obtained in priority order by those who complete certification first. Each CID may receive the certification reward only once. Citizen issuance enables more citizens to participate in the Citizen Nation-Building Movement.</span>
* 公民发行不提供人工补发入口，也不由用户直接调用发行接口；首次投票身份登记或首次直接参选身份登记成功后，由身份模块回调登记 citizenissue 待发奖励，在同一区块结束时发放；已有身份的更新或升级不重复触发奖励。<br><span class="whitepaper-en">Citizen issuance provides no manual reissue entry point and cannot be invoked directly by users. Successful first voting-identity registration or first-time direct candidate registration invokes the identity callback to queue a citizenissue reward, which is paid at the end of the same block. Updates or upgrades to an existing identity do not trigger another reward.</span>
* 同一身份识别码、同一账户均只能获得一次公民发行奖励；达到节点总量上限或重复绑定时，模块只记录跳过结果，不新增发行。<br><span class="whitepaper-en">The same CID and the same account may each receive the citizen issuance reward only once. When the node cap is reached or a repeated binding occurs, the module only records the skipped result and does not create new issuance.</span>

```
|   阶段    |     认证节点数     |   单节点发行金额   |         总发行量          |      简述       |
|:--------:|:-----------------:|:---------------:|:------------------------:|:--------------:|
|  未超过   |     14,436,417个  |    9,999.00元    |    144,349,733,583.00元  |   1443.50亿元   |
|  超过后   |  1,429,060,961个  |      999.00元    |  1,427,631,900,039.00元  |  14276.32亿元   |
|  总 计    |  1,443,497,378个  |        -        |  1,571,981,633,622.00元  |  15719.82亿元   |
```

<span class="whitepaper-en">citizenissue table:</span>

```
| Stage | Certified Nodes | Issuance Per Node | Total Issuance | Summary |
|:-----:|:---------------:|:-----------------:|:--------------:|:-------:|
| Up to the threshold | 14,436,417 | 9,999.00 yuan | 144,349,733,583.00 yuan | 144.350 billion yuan |
| After the threshold | 1,429,060,961 | 999.00 yuan | 1,427,631,900,039.00 yuan | 1.427632 trillion yuan |
| Total | 1,443,497,378 | - | 1,571,981,633,622.00 yuan | 1.571982 trillion yuan |
```

## 3.5.两和基金发行<br><span class="whitepaper-heading-en">3.5. Reconciliation Fund Issuance</span>

* 两和基金发行是指历史和解与和平建国基金发行，发行目的是为了历史和解与和平建立民主自由的中华民族联邦共和国；中华民族的历史包袱太重，几千年的同室操戈、相互攻伐致使历史血债累累，但是，如果我们不从历史中汲取教训，继续争斗，即使再过数千年，这片土地上也不会长出自由、博爱的花朵；所以，需要从我们这一代人开始，与历史和解，把所有的仇恨化为明鉴，放下仇恨，以和平的方式建立一个自由、民主、博爱的国家；<br><span class="whitepaper-en">Reconciliation Fund issuance refers to the issuance of the Historical Reconciliation and Peaceful Nation-Building Fund. Its purpose is to achieve historical reconciliation and peace and to build a democratic and free Federal Republic of the Chinese Nation. The Chinese Nation carries too heavy a historical burden: thousands of years of internecine strife and mutual slaughter have left a long trail of blood debts. Yet if we do not learn from history and keep fighting, then even after thousands more years no flowers of freedom and fraternity will grow on this land. Therefore, beginning with our generation, we must reconcile with history, turn all hatred into a clear mirror, lay down our hatred, and build a free, democratic, and fraternal nation by peaceful means.</span>
* 两和基金发行额为195,818,501,966.00元（1958.19亿元），其中，1958代表大跃进、1850代表太平天国战争、1966代表文革运动，整组数据分别表达中华大地上死亡人数最多的政治运动、死亡人数最多的战争和人文倒退最严重的文化大革命运动，以此警醒世人勿重蹈覆辙；<br><span class="whitepaper-en">The Reconciliation Fund issuance amount is 195,818,501,966.00 yuan (195.819 billion yuan). In this figure, 1958 stands for the Great Leap Forward, 1850 for the Taiping Rebellion war, and 1966 for the Cultural Revolution — respectively the political movement with the highest death toll, the war with the highest death toll, and the Cultural Revolution that caused the most severe humanistic regression on the Chinese land — as a warning to the world never to repeat these tragedies.</span>
* 两和基金仅用于赔偿因各类战争、运动或人祸中非正常死亡的同胞的后代，以及建设相关纪念警示场馆，由国家储委会两和基金账户持有，获授权支出按协议资金用途和机构账户逐笔审批规则办理。<br><span class="whitepaper-en">The Reconciliation Fund is used solely to compensate the descendants of compatriots who died abnormally in wars, political movements, or man-made disasters of all kinds, and to build related memorial and cautionary facilities. The National Reserve Committee's Reconciliation Fund account holds the funds. Authorized payments follow the account’s restricted purpose and the protocol’s per-payment approval rules.</span>
* 两和基金在创世状态中一次性写入国家储委会两和基金账户，计入链上总供应量，但独立于创世发行、公民发行和决议发行，不提供运行期重复发行入口。<br><span class="whitepaper-en">The Reconciliation Fund is written once into the National Reserve Committee Reconciliation Fund account at genesis and counts toward total on-chain supply. It is independent from genesis issuance, citizen issuance, and resolution issuance, and provides no repeatable operating-period issuance entry point.</span>

## 3.6.决议发行<br><span class="whitepaper-heading-en">3.6. resolutionissue</span>

* 国家储委会或省储委会的有权在任委员以绑定钱包签名发起决议发行提案。机构联合投票累计105票赞成时通过。任一机构内部表决否决，或机构阶段30天期满仍未全票通过，原提案移交公民投票模块开启联合公投。通过后由投票引擎回调决议发行模块执行。<br><span class="whitepaper-en">An authorized serving member of the National Reserve Committee or a Provincial Reserve Committee signs a resolution-issuance proposal with a bound wallet. The institutional stage passes with 105 affirmative votes. If an institution rejects the proposal or the 30-day institutional period ends without unanimity, the same proposal moves to CitizenVote for a joint referendum. Upon approval, the voting engine calls the resolution-issuance pallet to execute the issuance.</span>
* 决议发行子模块统一负责提案创建、联合投票结果接收、发行执行、执行幂等和暂停维护；发行只能由投票引擎回调触发，不能通过人工终结或绕过投票流程直接铸造；<br><span class="whitepaper-en">The resolutionissue module is uniformly responsible for proposal creation, receiving joint voting results, issuance execution, execution idempotency, and pause-based maintenance. Issuance may be triggered only by a voting-engine callback and cannot be minted directly through manual finalization or by bypassing the voting process.</span>
* 决议发行必须通过收款账户集合、金额合计、单次限额、累计限额、ED、暂停状态和防重放校验；提案收款账户必须与链上允许收款账户集合一致，不得在提案内临时指定任意私账。<br><span class="whitepaper-en">Resolution issuance must pass checks for recipient set, total allocation amount, single-issuance cap, cumulative cap, ED, pause state, and anti-replay. Proposal recipients must match the on-chain allowed recipient set and may not temporarily designate arbitrary private accounts inside the proposal.</span>
* 适时发行纸质公民币，纸质公民币用以替换人民币，数字公民币与纸质公民币按1:1兑换，公民币与人民币及其他货币自由兑换；<br><span class="whitepaper-en">Paper GMB will be issued at the proper time to replace the renminbi. Digital GMB and paper GMB are exchanged at a 1:1 ratio, and GMB is freely exchangeable with renminbi and other currencies.</span>
* 纸质公民币面额由1元、5元、10元、20元、50元、100元和500元共7种面额组成；另由国家铸币局统一铸造硬币，硬币面额由1分、5分、10分、20分和50分共5种面额组成。<br><span class="whitepaper-en">Paper GMB denominations consist of seven denominations: 1 yuan, 5 yuan, 10 yuan, 20 yuan, 50 yuan, 100 yuan, and 500 yuan. Coins are uniformly minted by the National Mint, with five denominations: 1 fen, 5 fen, 10 fen, 20 fen, and 50 fen.</span>

## 3.7.销毁<br><span class="whitepaper-heading-en">3.7. destroy</span>

* 国家储委会的有权在任委员可用绑定钱包发起本机构账户的决议销毁，由国家储委会内部投票表决。<br><span class="whitepaper-en">An authorized serving member of the National Reserve Committee can sign a proposal to destroy funds in that institution's account. The committee decides it by internal voting.</span>
* 省储委会的有权在任委员可用绑定钱包发起本机构账户的决议销毁，由该省储委会内部投票表决。<br><span class="whitepaper-en">An authorized serving member of a Provincial Reserve Committee can sign a proposal to destroy funds in that institution's account. That committee decides it by internal voting.</span>
* 省储行的有权在任董事可用绑定钱包发起本行账户的决议销毁，由该省储行内部投票表决。<br><span class="whitepaper-en">An authorized serving director of a Provincial Reserve Bank can sign a proposal to destroy funds in that bank's account. That bank decides it by internal voting.</span>
* 决议销毁只能销毁提案主体自身控制账户中的公民币，不能替其他主体销毁；销毁执行时必须保留 ED，不能把账户销毁到违反账户生命周期规则的状态；<br><span class="whitepaper-en">Resolution destruction may destroy only GMB in accounts controlled by the proposing subject itself and may not destroy funds for another subject. Execution must preserve ED and may not destroy an account into a state that violates account lifecycle rules.</span>
* 销毁通过链上余额扣减执行，销毁金额从总供应量中扣除；已通过但执行失败的销毁提案保留可重试状态，由投票引擎的已通过提案重试流程继续执行。<br><span class="whitepaper-en">Destruction is executed by reducing the on-chain balance, and the destroyed amount is deducted from total supply. A destruction proposal that has passed but failed during execution keeps a retryable passed state and continues through the voting engine's retry flow for passed proposals.</span>
* 链上账户余额低于1.11元的账户将被清理账户Existential Deposit (ED)，账户中的余额将被销毁。<br><span class="whitepaper-en">On-chain accounts with balances below 1.11 yuan will be reaped under the Existential Deposit (ED) rule, and the remaining balance in the account will be destroyed.</span>

****
# 4.技术架构<br><span class="whitepaper-heading-en">4. Technical Architecture</span>

* 感谢 Polkadot 团队的奉献！<br><span class="whitepaper-en">Thanks to the Polkadot team for its contributions.</span>

## 4.1.主体架构<br><span class="whitepaper-heading-en">4.1. Core Architecture</span>

* 主体使用 Rust 语言和 Substrate/Polkadot SDK 构建公民链，节点桌面端使用 Tauri 与 React，链上应用和链上中国使用 Rust Axum、PostgreSQL 与 React，移动端使用 Flutter；<br><span class="whitepaper-en">The core system uses Rust and Substrate/Polkadot SDK to build CitizenChain. The desktop node uses Tauri and React, OnApp and OnState use Rust Axum, PostgreSQL, and React, and the mobile clients use Flutter.</span>
* 公民链的公民协议负责链上规则执行，节点程序负责网络、出块、守卫检查和本地服务。节点内置链上应用与链上中国，分别提供个人及经营应用、公权业务及公民付服务。公民软件包提供共享开发能力，公民与公民钱包分别承担联网轻节点和离线签名职责，公民服务端提供移动端所需的链下服务。<br><span class="whitepaper-en">The CitizenChain Runtime executes on-chain rules. The node handles networking, block production, guard checks, and local services. Its embedded OnApp and OnState platforms provide personal and business applications, and public institutional and Citizen Pay services, respectively. CitizenSDK supplies shared development components. CitizenApp acts as a connected light client, CitizenWallet handles offline signing, and CitizenServe supplies off-chain mobile services.</span>
* 清算银行经营工作台用于管理银行。节点资金服务负责账本和清算，各产品的服务端自行处理订单、订阅和权益。<br><span class="whitepaper-en">Operators manage the bank through its workspace. The node maintains the ledger and settles payments. Each product manages its own orders, subscriptions and entitlements.</span>
* 主体架构图<br><span class="whitepaper-en">Core architecture diagram:</span>

```
crcfrcn/
├── citizenchain/       # 公民链 / CitizenChain
│   ├── node/           # 节点程序与桌面端 / Node and desktop application
│   ├── runtime/        # 公民协议 / Runtime
│   ├── onapp/          # 链上应用 / OnApp
│   └── onstate/        # 链上中国 / OnState
├── citizensdk/         # 公民软件包 / CitizenSDK
├── citizenapp/         # 公民移动端 / CitizenApp mobile application
├── citizenwallet/      # 离线冷钱包 / Offline cold wallet
├── citizenserve/       # 公民服务端 / CitizenServe
└── citizenweb/         # 官网与白皮书 / Official website and whitepaper

tuyutata/
├── tuyulove/           # 途遇：iOS、Android / TuyuLove: iOS and Android
├── tuyuwork/           # 途遇工作端：四平台 / TuyuWork: four platforms
├── tuyudriver/         # 途遇司机端：iOS、Android / TuyuDriver: iOS and Android
└── tuyuserve/          # 途遇服务端 / Tuyu Serve
```

****
## 4.2.公民协议<br><span class="whitepaper-heading-en">4.2. Runtime</span>

* 公民协议即公民链运行时协议，以 Runtime WASM 形式执行，是公民链的运行核心和链上规则真源，统一管理创世状态、发行、治理、投票、机构实体、个人多签、身份及交易清算。机构岗位、任职和权限由所属机构实体模块保存，个人多签账户及成员由 personal 模块保存。<br><span class="whitepaper-en">The Runtime is CitizenChain’s runtime protocol. Executed as Runtime WASM, it is the operational core and on-chain source of truth for genesis state, issuance, governance, voting, institutional entities, personal multisig accounts, identities, and transaction settlement. The relevant institution module stores institutional roles, assignments, and permissions; personal stores personal multisig accounts and members.</span>
* 投票流程只能由投票引擎处理，业务模块只负责提案语义、数据校验和通过后的执行动作，不得复刻投票、计票或人口快照逻辑；<br><span class="whitepaper-en">Voting flows may only be handled by the voting engine. Business modules are responsible only for proposal semantics, data validation, and post-approval execution actions; they may not duplicate voting, tallying, or population-snapshot logic.</span>
* `identity` 维护人员 CID 与当前钱包的绑定及换绑关系，保存身份核验、投票和参选所需的链上必要字段，供机构授权、公民投票、联合公投和人口快照读取。<br><span class="whitepaper-en">`identity` maintains bindings and rebinding between person CIDs and current wallets. It stores the on-chain fields necessary for identity verification, voting, and candidacy, for use by institutional authorization, citizen voting, joint referendums, and population snapshots.</span>

## 4.3.节点程序<br><span class="whitepaper-heading-en">4.3. Node</span>

* 节点程序采用 libp2p 网络、RocksDB 存储、Blake2 哈希和 Ed25519 网络密钥；原生账户交易在创世期支持 sr25519 经典签名与 ML-DSA-65 量子签名，运行期只接受 ML-DSA-65 量子签名。<br><span class="whitepaper-en">The Node uses libp2p networking, RocksDB storage, Blake2 hashing, and Ed25519 network keys. Native account transactions support classical sr25519 signatures and post-quantum ML-DSA-65 signatures during the genesis phase; the operation phase accepts only ML-DSA-65 signatures.</span>
* 全节点通过 PoW 获得出块权。GRANDPA 的44个权威席位由1个国家储委会和43个省储委会组成，创世期和运行期分别适用第2.2节的最终性规则。<br><span class="whitepaper-en">Full nodes use PoW to earn block-production rights. GRANDPA's 44 authority seats comprise the National Reserve Committee and 43 Provincial Reserve Committees. The finality rules for genesis and operation are described in section 2.2.</span>
* 桌面端负责启动、停止和观察本地节点，并管理链上应用及链上中国的模块入口、默认启动选项和本机节能设置；CitizenApp 私密聊天采用 OpenMLS、Cloudflare 瞬时信封/信令转发和 WebRTC 设备间通信，不由桌面区块链节点承载。<br><span class="whitepaper-en">The desktop application starts, stops, and observes the local node, and manages module entry points and startup preferences for OnApp and OnState, along with local energy-saving settings. CitizenApp private chat uses OpenMLS, transient Cloudflare envelope and signaling relay, and WebRTC device-to-device communication; it is not carried by desktop blockchain nodes.</span>

* 公民链接入以太坊兼容交易和RPC能力；支持以太坊地址的入口先解析为公民链账户，再进入相应的签名和提交流程。兼容入口仍遵守公民协议的权限、账户限制和费用规则，不代表任何以太坊应用均可直接运行。<br><span class="whitepaper-en">CitizenChain provides Ethereum-compatible transactions and RPC capabilities. Inputs that support Ethereum addresses resolve them to CitizenChain accounts before signing and submission. Compatible entry points remain subject to the Runtime’s authorization, account restrictions, and fee rules; this does not imply that every Ethereum application can run unchanged.</span>

<a id="44链上应用"></a>
## 4.4.链上应用<br><span class="whitepaper-heading-en">4.4. OnApp</span>

* 链上应用是公民链节点内置的应用平台，承载个人应用、私权机构和经营模块。各模块独立提供工作台并拥有固定 HTTPS 网址，节点提供统一入口、通用认证和运行管理。<br><span class="whitepaper-en">OnApp is an application platform embedded in the CitizenChain node. It hosts personal, private-institution, and commercial applications. Each module provides its own workspace and fixed HTTPS address. The node provides the shared entry point, authentication, and process management.</span>
* 链上应用和链上中国共用节点的 PostgreSQL 19.0 实例。onpsql 按机构 CID 分库，各业务模块通过已核验的机构身份访问对应数据。链上身份、签署权限及交易最终状态以公民协议为准。<br><span class="whitepaper-en">OnApp and OnState share the node’s PostgreSQL 19.0 instance. Onpsql isolates databases by institution CID, and business modules access the corresponding data using verified institutional identities. The Runtime governs on-chain identity, signing authority, and final transaction status.</span>

<a id="45链上中国"></a>
## 4.5.链上中国<br><span class="whitepaper-heading-en">4.5. OnState</span>

* 链上中国提供注册局、立法院、司法院和公民付模块。平台按人员钱包签名、链上机构岗位及有效任职授予工作台访问权限，具体业务还须满足对应岗位权限。<br><span class="whitepaper-en">OnState provides registry, legislation, judicial, and Citizen Pay modules. Workspace access is based on wallet signatures, on-chain institutional roles, and active assignments. Each business operation requires the permissions of the applicable role.</span>
* 注册局办理公民档案及各类机构登记，立法院提供法律文库和立法入口。链上投票引擎负责资格快照、计票和立法状态推进。公民付提供固定账户收款码、到账记录及个人和机构出款入口。<br><span class="whitepaper-en">The registry administers citizen records and institutional registration. The legislation module provides a legal library and legislative workflows. The on-chain voting engine manages eligibility snapshots, tallying, and legislative state transitions. Citizen Pay provides fixed account QR codes, receipts and authorized payouts for individuals and institutions.</span>

<a id="46以太坊兼容"></a>
## 4.6.以太坊兼容<br><span class="whitepaper-heading-en">4.6. Ethereum Compatibility</span>

* 公民链支持公民链 CC58 地址和以太坊 `0x` 地址。支持以太坊地址的转账入口按链上账户映射解析收款账户，签名与提交使用一致的解析结果。<br><span class="whitepaper-en">CitizenChain supports native CC58 addresses and Ethereum `0x` addresses. Compatible transfer interfaces resolve recipients through the on-chain account mapping and use the same resolved account for signing and submission.</span>
* 节点程序提供以太坊兼容 JSON-RPC，支持兼容钱包及开发工具连接公民链，查询余额、广播已签名交易、读取交易回执和合约日志。<br><span class="whitepaper-en">The Node provides Ethereum-compatible JSON-RPC for compatible wallets and development tools to connect to CitizenChain, query balances, broadcast signed transactions, and read transaction receipts and contract logs.</span>
* 公民协议通过 `pallet_revive` 接入 EVM 合约字节码执行，提供以太坊格式交易、合约部署和合约调用能力；具体应用按已支持的接口和执行规则接入。<br><span class="whitepaper-en">The Runtime integrates EVM bytecode execution through `pallet_revive`, supporting Ethereum-format transactions, contract deployment, and contract calls. Applications integrate according to the supported interfaces and execution rules.</span>
* 公民链的以太坊兼容链号为 **2027**，原生货币为 **GMB**。兼容接口以18位精度表达金额，原生账本仍以分为最小单位、采用2位小数；交易费用使用GMB支付，并遵守公民链费用规则。<br><span class="whitepaper-en">CitizenChain’s Ethereum-compatible chain ID is **2027**, and its native currency is **GMB**. Compatible interfaces represent amounts with 18 decimal places, while the native ledger retains fen as its smallest unit with two decimal places. Transaction fees are paid in GMB under CitizenChain’s fee rules.</span>
* 所有兼容交易均在公民链执行，继续遵守机构岗位授权、逐笔多签、永久质押、账户资金限制及节点守卫规则。<br><span class="whitepaper-en">All compatible transactions execute on CitizenChain and remain subject to institutional role authorization, per-payment signatures, permanent staking, account spending restrictions, and Node Guard rules.</span>

****
# 5.公民协议<br><span class="whitepaper-heading-en">5. Runtime</span>

* 公民协议即公民链运行时协议（Runtime），以 WASM 形式执行，统一管理创世状态、发行、治理、投票、机构实体、个人多签、身份及交易清算。机构岗位、任职和权限由所属机构实体模块保存，个人多签账户及成员由 personal 模块保存；运行期协议升级通过链上治理流程进行，并遵守宪法守卫和节点守卫已实施的保护规则。<br><span class="whitepaper-en">The Runtime executes as WASM and manages genesis state, issuance, governance, voting, institutional entities, personal multisig accounts, identities, and transaction settlement. The relevant institution module stores institutional roles, assignments, and permissions; personal stores personal multisig accounts and members. Runtime upgrades during the operating phase follow on-chain governance and comply with the implemented protections of the Constitution Guard and Node Guard.</span>

## 5.1.创世模块<br><span class="whitepaper-heading-en">5.1. Genesis</span>

* `Genesis` 是 Runtime 的 18 号 pallet，在 `genesis` 协议基础库的 `src/chain.rs` 定义。它维护创世期与运行期、开发者直升开关及创世预设。创世记录构建时，Runtime 依次调用公权和私权机构模块写入各自的机构、账户和岗位。<br><span class="whitepaper-en">Genesis is Runtime pallet 18 and is defined in src/chain.rs of the genesis protocol library. It maintains the genesis and operating phases, the developer upgrade switch, and genesis presets. When building genesis state, the Runtime calls the public- and private-entity pallets in order to write their institutions, accounts, and roles.</span>
* 创世期为区块链开发阶段，快速更新迭代、快速出块，开发者直接升级公民协议；创世期结束后进入运行期，公民协议升级通过联合投票进行。动态PoW难度追踪的长期平均出块目标为6分钟，不是固定等待时间或最晚出块期限，有效工作量证明找到后即可出块；<br><span class="whitepaper-en">The genesis period is the blockchain development stage, with rapid updates, iteration, and block production. Developers directly upgrade the Runtime during this period. During the operating period, Runtime upgrades follow joint voting. Dynamic PoW difficulty tracks a long-term average block-time target of six minutes, not a fixed waiting period or a latest-block deadline; a block may be produced as soon as a valid proof of work is found.</span>

* `runtime/genesis` 提供全链共用的协议类型和常量，包括币种精度、CC58 格式、CID、账户派生、创世与发行参数、投票阈值、费用规则和签名域。基金会的创世身份、固定账户和初始治理常量位于 `src/genesis.rs`。<br><span class="whitepaper-en">The runtime/genesis library provides shared protocol types and constants for currency precision, CC58 format, CIDs, account derivation, genesis and issuance parameters, voting thresholds, fees, and signature domains. The foundation’s genesis identity, fixed accounts, and initial governance constants are defined in src/genesis.rs.</span>
* `src/pow.rs` 提供共享的 PoW、发行和区块期限常量。`difficulty` 维护实际生效的难度参数。Runtime 与节点守卫复用协议基础库，具体状态、投票和资金执行由各自的业务模块负责。<br><span class="whitepaper-en">The src/pow.rs file provides shared PoW, issuance, and block-period constants. Difficulty maintains the active difficulty parameters. The Runtime and Node Guard use the shared library, while the respective business modules handle state changes, voting, and funds movements.</span>

****
<a id="52投票模组"></a>
## 5.2.投票模组<br><span class="whitepaper-heading-en">5.2. vote</span>

* 投票引擎是链上投票流程的统一归属，负责提案状态、投票快照、计票、防重放、结果确认、执行回调和失败处理；业务模块只提交业务数据、声明提案 owner，并接收投票引擎回调，不自行实现投票流程。<br><span class="whitepaper-en">The voting engine is the unified owner of on-chain voting flows. It manages proposal state, voting snapshots, tallying, replay protection, result confirmation, execution callbacks, and failure handling. Business modules submit business data, declare proposal ownership, and receive voting-engine callbacks; they do not implement voting flows themselves.</span>
* 投票引擎由内部投票、联合投票、立法投票和公民投票四个模块组成，负责链上投票。四个模块分别处理机构自治、治理决议、法律制定和公职选举，共用引擎核心的链上基础设施。<br><span class="whitepaper-en">The voting engine handles on-chain voting through four modules: internal voting, joint voting, legislative voting, and citizen voting. The modules cover institutional self-governance, governance resolutions, lawmaking, and public-office elections, using shared on-chain engine infrastructure.</span>

<a id="521投票引擎"></a>
### 5.2.1.投票引擎<br><span class="whitepaper-heading-en">5.2.1. voteengine</span>

* 投票引擎是四类投票共用的链上基础模块，Runtime 编号为 9，注册名与存储前缀同为 `VoteEngine`，源码位于 `runtime/vote/voteengine/src`。引擎统一管理提案编号、数据、状态、投票计划和资格快照，并提供防重复投票与提案互斥机制。<br><span class="whitepaper-en">The engine core is the shared on-chain foundation for the four voting types. It is registered at Runtime index 9 and uses `VoteEngine` as both its pallet name and storage prefix. Its source lives in `runtime/vote/voteengine/src`. It manages proposal identifiers, data, state, voting plans, and eligibility snapshots, and provides duplicate-vote prevention and proposal mutual exclusion.</span>
* 投票引擎统一调度提案超时、通过后的业务执行、失败重试和终态清理；具体表决规则由内部投票、联合投票、立法投票和公民投票模块分别实现。<br><span class="whitepaper-en">The engine core coordinates proposal timeouts, business execution after approval, failure retries, and terminal cleanup. The internalvote, jointvote, legislatevote, and citizenvote modules implement their respective voting rules.</span>
* 业务模块负责业务权限和执行动作，通过统一接口接入投票引擎；投票通过与业务执行成功分别记录，避免将通过误认为已执行。<br><span class="whitepaper-en">Business modules enforce business permissions and perform execution through unified voting-engine interfaces. Vote approval and successful business execution are recorded separately, so approval is not mistaken for completed execution.</span>

<a id="522内部投票"></a>
### 5.2.2.内部投票<br><span class="whitepaper-heading-en">5.2.2. internalvote</span>

* 内部投票用于决议销毁及明确交由投票引擎办理的机构事项。机构系统岗位和三类储备岗位的任职使用本机构联署。机构协议账户转账和自定义账户开户、注销分别走账户管理员逐笔审批。个人多签由 `personal` 独立收签和执行。<br><span class="whitepaper-en">Internal voting covers resolution destruction and institutional matters assigned to the voting engine. Appointments to institutional system roles and the three reserve-governance roles use institutional approvals. Transfers from institutional protocol accounts and the opening or closure of custom accounts require per-request approvals from account administrators. The personal pallet independently collects approvals for and executes personal multisig operations.</span>
* 机构内部投票由业务模块按准确的机构 CID、岗位码和业务动作校验发起权限，并由投票引擎冻结 `VotePlan` 指定岗位的有效任职账户；每个 `CID + 岗位码 + 钱包` 形成独立票据，阈值读取机构在 entity 中保存的治理阈值。<br><span class="whitepaper-en">For institutional internal voting, the business module verifies proposal authority against the exact institution CID, role code, and business action, while the voting engine freezes the active assignments of the roles specified by the VotePlan. Each CID, role code, and wallet combination forms an independent ticket, and the threshold comes from the institution's governance threshold stored by the entity module.</span>
* 内部投票不处理业务本身的生命周期写入；通过后由投票引擎回调对应 owner 模块执行，失败重试、取消和终态清理仍归投票引擎。<br><span class="whitepaper-en">Internal voting does not write the business lifecycle itself. After approval, the voting engine calls back the corresponding owner module for execution, while retries, cancellation, and terminal cleanup remain inside the voting engine.</span>

<a id="523联合投票"></a>
### 5.2.3.联合投票<br><span class="whitepaper-heading-en">5.2.3. jointvote</span>

* 联合投票处理国家储委会、省储委会和省储行之间的共同治理事项。<br><span class="whitepaper-en">Joint voting is used for common-governance matters among the National Reserve Committee, Provincial Reserve Committees, and Provincial Reserve Banks. It records the participating institutions’ votes.</span>
* 机构联合投票阶段由国家储委会19票、43个省储委会43票、43个省储行43票组成，共105票；全部机构内部投票通过、累计105票赞成时直接通过，任一机构内部投票否决，或30天期满仍未全票通过，则把同一提案交由公民投票模块开启下一阶段。<br><span class="whitepaper-en">The institutional joint voting stage consists of 19 National Reserve Committee votes, 43 Provincial Reserve Committee votes, and 43 Provincial Reserve Bank votes, totaling 105. It passes directly when every institution approves internally, producing all 105 approval votes. Rejection by any institution, or failure to reach unanimity within the 30-day stage, hands the same proposal to the CitizenVote module for the citizen voting stage.</span>

<img src="./assets/icons/whitepaper-reserve-architecture.svg" alt="储委会体系架构图" width="1000">

<a id="524立法投票"></a>
### 5.2.4.立法投票<br><span class="whitepaper-heading-en">5.2.4. legislatevote</span>

* 立法投票源码位于 `runtime/vote/legislatevote/src`。模块负责公民宪法和各级法律的制定、修改、废止流程，按公民宪法规定的主体、表决类型、阈值和阶段推进。<br><span class="whitepaper-en">The source for legislative voting lives in `runtime/vote/legislatevote/src`. The module handles enactment, amendment, and repeal of the Citizen Constitution and laws at each level, following the subjects, vote types, thresholds, and stages defined by the Citizen Constitution.</span>
* 两院顺序、行政签署、强制公投、教育类表决和重大表决等立法规则由立法投票模块统一承载；立法院模块只保存法律数据、版本和状态，不自行计票。<br><span class="whitepaper-en">Legislative rules such as bicameral ordering, executive signing, mandatory referendum, education-related votes, and major votes are carried uniformly by the legislatevote module. The legislation module stores only law data, versions, and status, and does not tally votes itself.</span>
* 立法投票通过后回调立法院模块写入新的法律版本；公民宪法不可修改条款由链端硬性保护。<br><span class="whitepaper-en">After legislative voting passes, it calls back the legislation module to write the new law version. Immutable clauses of the Citizen Constitution are protected by hard on-chain guards.</span>

<a id="525公民投票"></a>
### 5.2.5.公民投票<br><span class="whitepaper-heading-en">5.2.5. citizenvote</span>

* 联合公投由提案人口快照中的有资格选民参与；赞成票严格超过该快照全体有资格选民的50%即通过，反对票至少达到该快照选民人数的一半即否决；联合公投阶段30天期满仍未达到通过条件的则否决。上述30天均按公民协议的区块期限换算。<br><span class="whitepaper-en">A joint referendum is open to eligible voters in the proposal population snapshot. It passes when approval votes strictly exceed 50% of all eligible voters in that snapshot, and is rejected when opposition votes reach at least half of the eligible voters. If the 30-day referendum stage expires without meeting the approval threshold, it is rejected. Both 30-day stages use the Runtime’s block-based duration conversion.</span>
* 涉及公职人员选举时，公民投票模块按链上身份和投票计划冻结合资格选民快照。<br><span class="whitepaper-en">For public-office elections, the citizen voting module freezes the eligible voter snapshot according to on-chain identities and the voting plan.</span>
* 投票资格和人口范围由 `identity` 与投票引擎快照共同确认；公民投票引擎读取链上授权主体和规范化人口数据，不接收链下身份凭证。<br><span class="whitepaper-en">Eligibility and population scope are confirmed jointly by `identity` and voting-engine snapshots. The citizenvote engine reads only authorized on-chain subjects and normalized population data; it does not accept off-chain identity credentials.</span>
* 公民投票模块为公职选举保存候选快照、票据、计票和不可变结果快照，不解释具体候选资格、目标岗位、席位、任期或结果写回规则；这些规则必须由每一种独立的公权选举业务模块定义。<br><span class="whitepaper-en">For elections, CitizenVote stores candidate snapshots, vote tickets, tallies, and immutable results. It does not interpret candidate eligibility, target roles, seats, terms, or result write-back rules; each independent public-election business module must define those rules.</span>

* 投票模块边界：<br><span class="whitepaper-en">Voting module boundaries:</span>
```
| 模块 | 适用事项 | 规则重点 | 业务模块边界 |
|:---:|:-------:|:--------:|:-----------:|
| 引擎核心 | 四类投票共用基础设施 | 提案、快照、状态、超时、执行调度与清理 | 业务模块通过统一接口和回调接入 |
| 内部投票 | 决议销毁及经协议指定的机构事项 | 机构岗位票据与机构阈值 | 业务模块接收执行回调 |
| 联合投票 | 国家储委会、省储委会、省储行共同治理 | 105 票机构联合表决 | 触发公民投票时转交同一提案 |
| 立法投票 | 法律制定、修改、废止 | 宪法表决类型、两院顺序、行政签署、公投 | 立法院只保存法律数据和版本 |
| 公民投票 | 联合提案的公民表决与公职选举 | 选民资格快照 | 票据、计票及结果经原提案回调交给业务模块 |
```

<span class="whitepaper-en">English voting module boundary table:</span>
```
| Module | Applicable Matters | Rule Focus | Business-Module Boundary |
|:------:|:------------------:|:----------:|:------------------------:|
| voteengine | Shared infrastructure for the four voting types | Proposals, snapshots, state, timeouts, execution scheduling, and cleanup | Business modules connect through unified interfaces and callbacks |
| internalvote | Resolution destruction and institutional matters assigned by the protocol | Institutional role tickets and thresholds | Business modules receive execution callbacks |
| jointvote | Joint governance of NRC, PRCs, and PRBs | 105-vote institutional decision | Hands the original proposal to CitizenVote when required |
| legislatevote | Enacting, amending, and repealing laws | Constitutional vote types, bicameral order, executive signing, and referendum | The legislation module stores law data and versions only |
| citizenvote | Citizen voting on joint proposals and public-office elections | Voter eligibility snapshots | Ballots and tallies feed the original proposal’s result callback |
```

## 5.3.治理模组<br><span class="whitepaper-heading-en">5.3. govern</span>

* 治理模组 `govern` 包含协议升级 `upgrade`、决议销毁 `destroy` 和系统管理 `Manage`。投票引擎管理升级和销毁的投票流程、提案状态、回调、重试、取消和清理。系统管理按联署规则办理本机构系统岗位任职和 GRANDPA 换钥。<br><span class="whitepaper-en">The govern group contains upgrade, destroy, and Manage. The voting engine handles votes, proposal state, callbacks, retries, cancellation, and cleanup for upgrades and resolution destruction. The Manage pallet handles appointments to an institution's own system roles and GRANDPA key changes under the applicable signature rules.</span>
* 升级和销毁提案创建时写入 `ProposalOwner` 和对应 `MODULE_TAG`。投票引擎按提案归属校验写入与执行。<br><span class="whitepaper-en">Upgrade and destruction proposals record ProposalOwner and the corresponding MODULE_TAG at creation. The voting engine checks proposal ownership when updating or executing proposals.</span>

### 5.3.1.协议升级<br><span class="whitepaper-heading-en">5.3.1. upgrade</span>

* 协议升级，模块源码位于 citizenchain/runtime/govern/upgrade/src/lib.rs<br><span class="whitepaper-en">Runtime upgrade; module source: citizenchain/runtime/govern/upgrade/src/lib.rs.</span>
* 链的协议升级由国家储委会或省储委会有权委员发起提案，经联合投票决定，通过则升级，反之则否决。<br><span class="whitepaper-en">A chain protocol upgrade is proposed by an authorized committee member of the National Reserve Committee or a Provincial Reserve Committee and decided through joint voting. If approved, the upgrade is performed; otherwise, it is rejected.</span>
* 运行期公民协议升级不得由开发者直接替换；升级 wasm 作为提案对象由投票引擎对象层保存，联合投票通过后由 upgrade 模块执行升级。<br><span class="whitepaper-en">During the operating period, Runtime upgrades may not be directly replaced by developers. The upgrade wasm is stored as a proposal object by the voting-engine object layer, and the upgrade module executes the upgrade after joint voting approval.</span>

### 5.3.2.决议销毁<br><span class="whitepaper-heading-en">5.3.2. destroy</span>

* 国家储委会可提案销毁所持有治理账户内的公民币，由任意国家储委会委员提案，本提案为内部投票提案；<br><span class="whitepaper-en">The National Reserve Committee may propose destruction of GMB held in its governance accounts. The proposal may be initiated by any National Reserve Committee committee member and is an internal voting proposal.</span>
* 省储委会可提案销毁所持有治理账户内的公民币，由任意省储委会委员提案，本提案为内部投票提案；<br><span class="whitepaper-en">A Provincial Reserve Committee may propose destruction of GMB held in its governance accounts. The proposal may be initiated by any Provincial Reserve Committee committee member and is an internal voting proposal.</span>
* 省储行可提案销毁所持有治理账户内的公民币，由任意省储行董事提案，本提案为内部投票提案。<br><span class="whitepaper-en">A Provincial Reserve Bank may propose destruction of GMB held in its governance accounts. The proposal may be initiated by any Provincial Reserve Bank director and is an internal voting proposal.</span>
* 决议销毁只能销毁提案主体自身控制账户中的公民币，投票通过后由投票引擎 callback 调用 destroy 执行余额扣减和总供应量扣减；执行失败的已通过提案由投票引擎统一重试或转入执行失败终态。<br><span class="whitepaper-en">Resolution destruction may destroy only GMB in accounts controlled by the proposing subject itself. After approval, the voting-engine callback invokes destroy to reduce the balance and total supply. Passed proposals that fail execution are retried uniformly by the voting engine or moved to the execution-failed terminal state.</span>

### 5.3.3.管理模块<br><span class="whitepaper-heading-en">5.3.3. Manage</span>

* 系统管理 `Manage` 统一校验机构的两种系统管理联署，并办理本机构系统岗位的任职。两种联署均要求本机构至少有两名有效系统管理员。`15:0` 必须有法定代表人签署，签名数须严格超过有效法代与系统管理员名册的半数。`15:1` 由全体有效系统管理员签署。法定代表人、系统管理员和账户管理员的任职由所属实体模块写入。联邦注册局专员和市注册局专员分别由本局按上述规则联署任职，由公权机构模块写入。<br><span class="whitepaper-en">The Manage pallet verifies both institutional approval modes and authorizes appointments to an institution's own system roles. Both modes require at least two active system administrators. Call 15:0 requires the legal representative's signature and signatures from a strict majority of the eligible roster of legal representatives and system administrators. Call 15:1 requires all eligible system administrators to sign. The owning entity module records appointments of legal representatives, system administrators, and account administrators. Each registry approves appointments to its own Federal Registry Commissioner or City Registry Commissioner role under these rules, and the publicentity pallet records the appointments.</span>
* `15:2` 为 GRANDPA 密钥正常更换，`15:3` 为紧急更换。<br><span class="whitepaper-en">Call 15:2 handles routine GRANDPA key changes and call 15:3 handles emergency key changes.</span>
* 国家储委会与各省储委会通过本机构的系统管理联署更换各自的 GRANDPA 权威密钥。可以选择由法定代表人和管理员按规定人数联署，或由全体系统管理员签署。<br><span class="whitepaper-en">The National Reserve Committee and each Provincial Reserve Committee replace their own GRANDPA authority keys using institutional system-management approvals. Either the legal representative and the required number of administrators approve, or all system administrators approve.</span>
* 正常更换须证明同时持有旧钥和新钥，紧急恢复须证明持有新钥。两种更换均延迟生效。节点确认最终块中新权威已经生效、旧权威已经移除之后，才自动删除旧私钥。<br><span class="whitepaper-en">Routine rotation requires possession proofs for both the old and new keys. Emergency recovery requires proof for the new key. Both changes take effect after a delay. The node deletes the old private key only after the finalized state confirms the replacement.</span>


## 5.4.公权业务模组<br><span class="whitepaper-heading-en">5.4. public</span>

* 公权业务模组承载立法、选举等公权业务的业务壳和数据状态；凡涉及表决、计票、快照、通过或否决判定的流程，统一交由投票引擎处理。<br><span class="whitepaper-en">Public-business modules carry business shells and data state for public-authority affairs such as legislation and elections. Any flow involving voting, tallying, snapshots, or pass/reject judgment is handled uniformly by the voting engine.</span>

### 5.4.1.立法院<br><span class="whitepaper-heading-en">5.4.1. legislation</span>

* 立法院模块把公民宪法和各级法律作为链上结构化法律保存，维护 law、law_version、状态和提案入口；展示端从链上结构化法律重建可读文本。<br><span class="whitepaper-en">The legislation module stores the Citizen Constitution and laws at each level as structured on-chain laws, maintaining laws, law versions, status, and proposal entry points. Display clients reconstruct readable text from structured on-chain laws.</span>
* 立法院模块不复刻立法投票规则；修法、废止、新法制定等提案进入立法投票模块，由投票引擎完成阶段推进和结果确认。<br><span class="whitepaper-en">The legislation module does not replicate legislative voting rules. Proposals to amend, repeal, or enact laws enter the legislatevote module, where the voting engine handles stage progression and result confirmation.</span>
* 公民宪法不可修改条款在链端强制保护，任何立法入口都不能绕开该保护写入非法版本。<br><span class="whitepaper-en">Immutable clauses of the Citizen Constitution are protected by hard on-chain guards, and no legislative entry point may bypass that protection to write an invalid version.</span>

### 5.4.2.公民选举<br><span class="whitepaper-heading-en">5.4.2. election</span>

* election 当前保留公民选举业务模块的 Runtime 位置，尚未提供独立业务调用、业务存储或事件。公民投票由 citizenvote 承载，具体选举业务须具备相应业务规则和结果写回流程后接入。<br><span class="whitepaper-en">election currently reserves the Runtime position for public-election business and does not provide independent business calls, storage, or events. citizenvote handles citizen voting. Concrete election business requires its own rules and result write-back process before integration.</span>

## 5.5.实体模组<br><span class="whitepaper-heading-en">5.5. entity</span>

* 实体模组负责公权机构和私权机构的登记、机构资料、账户及生命周期管理，并保存各机构的岗位、岗位权限、人员任职和治理阈值。公权机构与私权机构分别保存自身状态，共用类型和查询接口由实体基础库提供；涉及投票的业务统一调用投票引擎。<br><span class="whitepaper-en">The entity modules manage registration, institutional information, accounts, and lifecycles for public and private institutions, together with their roles, role permissions, personnel assignments, and governance thresholds. Each institution module maintains its own state, while entitybase provides shared types and query interfaces. Business actions requiring votes use the voting engine.</span>
* 本机构岗位配置由法代参与且有效名册签名严格过半，或由全体有效系统管理员签署。联署要求至少两名有效系统管理员。储委会委员和省储行董事的任职变更使用同一门槛，签名绑定目标机构、完整名册和审阅状态。固定岗位定义及固定权限由系统维护。<br><span class="whitepaper-en">An institution approves its own configuration with a strict majority of its eligible roster including its legal representative, or with all eligible system administrators. At least two eligible system administrators are required. Appointments of reserve committee members and provincial reserve bank directors use the same quorum and bind the target institution, the complete roster, and the reviewed state. The system maintains fixed roles and permissions.</span>
* 三岗任免的 Runtime 校验范围为人数、在籍身份与联署，载荷记录完整人选。任期和连任限制仍由宪法规定。<br><span class="whitepaper-en">The Runtime checks roster size, registered identities, and joint approval. The payload records the full roster. The Constitution continues to prescribe term lengths and reelection limits.</span>
* 总统府法定代表人与总统联署，通过 `30:7` 配置联邦注册局及由该局登记的合格国家级、省级政府机构。岗位及权限配置与 `30:2` 的相应人员任免分别办理。固定协议账户由登记规则建立，自定义账户由账户管理员联署开户或注销。链上岗位配置与节点本地岗位共用机构联署门槛。<br><span class="whitepaper-en">The Presidential Office's legal representative and the President jointly authorize configuration of the Federal Registry Bureau and eligible national- and provincial-level government institutions registered with it through call 30:7. Role and permission configuration is handled separately from the relevant personnel appointments under call 30:2. Registration establishes fixed protocol accounts. Account administrators jointly approve opening or closing custom accounts. On-chain role configuration and node-local roles use the institutional approval quorum.</span>

### 5.5.1.实体基础库<br><span class="whitepaper-heading-en">5.5.1. entitybase</span>

* 实体基础库定义机构资料、机构账户、岗位、任职、业务权限及机构治理所需的共用类型和查询接口，供公权机构、私权机构及其他业务模块共同使用。<br><span class="whitepaper-en">entitybase defines shared types and query interfaces for institutional information, accounts, roles, assignments, business permissions, and institutional governance, for use by public institutions, private institutions, and other business modules.</span>
* 实体基础库不独立保存链上业务状态，也不提供独立交易入口。机构状态由所属机构模块保存，其他模块通过统一接口查询机构归属和业务权限。<br><span class="whitepaper-en">entitybase does not maintain independent on-chain business state or expose independent transaction entry points. Each institution module stores its own state, and other modules query institutional ownership and business permissions through the shared interfaces.</span>

### 5.5.2.私权机构<br><span class="whitepaper-heading-en">5.5.2. privateentity</span>

* 私权机构包括个体经营、合伙企业、股权公司、股份公司、公益组织、注册协会和非法人组织等，由有权注册局办理登记。<br><span class="whitepaper-en">Private institutions include sole proprietorships, partnerships, equity companies, corporations, welfare organizations, registered associations, and unincorporated organizations. Authorized registries register these institutions.</span>
* 私权机构模块保存机构身份、名称、法定代表人、机构账户、岗位、岗位权限、人员任职和治理阈值，处理机构登记、资料维护及自定义账户开户和注销。注销自定义账户时，可用余额与保留余额均须为零。<br><span class="whitepaper-en">The privateentity pallet stores institutional identities, names, legal representatives, accounts, roles, permissions, assignments, and governance thresholds. It handles institutional registration, record updates, and opening or closing custom accounts. Closing a custom account requires both free and reserved balances to be zero.</span>
* 人员任职以人员 CID 记录，执行机构业务时核验该人员当前绑定的签名钱包、有效任职及对应岗位权限。需要表决的事项由投票引擎处理。<br><span class="whitepaper-en">Assignments identify people by their person CID. Institutional business execution verifies the person’s currently bound signing wallet, active assignment, and permissions for the relevant role. Matters requiring votes are handled by the voting engine.</span>

### 5.5.3.公权机构<br><span class="whitepaper-heading-en">5.5.3. publicentity</span>

* 公权机构包括联邦注册局、市注册局、法院、立法机构、教育机构和其他政府类机构。创世机构由创世状态写入，运行期机构由有权注册局依法登记。<br><span class="whitepaper-en">Public institutions include the Federal Registry Bureau, City Registries, courts, legislatures, education institutions, and other government institutions. Genesis institutions are written into genesis state; authorized registries register institutions created during the operating phase.</span>
* 公权机构模块保存机构身份、名称、法定代表人、机构账户、岗位、岗位权限、人员任职和治理阈值，并负责机构生命周期及相关治理业务。<br><span class="whitepaper-en">publicentity stores institutional identity, names, legal representatives, accounts, roles, role permissions, personnel assignments, and governance thresholds. It manages institutional lifecycles and related governance business.</span>
* 联邦注册局和市注册局分别在自身岗位授权的地域及业务范围内办理登记。机构业务权限由机构 CID、岗位码、有效人员任职、人员当前绑定的签名钱包和具体业务权限共同确定；投票、计票和结果判定由投票引擎负责。<br><span class="whitepaper-en">The Federal Registry Bureau and City Registries perform registration within the geographic and business scope authorized for their respective roles. Institutional authority depends on the institution CID, role code, active personnel assignment, the person’s currently bound signing wallet, and the specific business permission. The voting engine handles voting, tallying, and result determination.</span>

## 5.6.发行模组<br><span class="whitepaper-heading-en">5.6. issuance</span>

### 5.6.1.省储行质押利息<br><span class="whitepaper-heading-en">5.6.1. prbbankissue</span>

* 初始省储行节点，每个省储行发行该省总人口数x100的数字公民币，各省人口以中共第7次人口普查数为准（并做省份调整），共计发行144,349,737,800元；<br><span class="whitepaper-en">For the initial Provincial Reserve Bank nodes, each Provincial Reserve Bank issues digital GMB equal to that province's total population multiplied by 100. Provincial populations are based on the CCP's Seventh National Population Census, with provincial adjustments, for a total issuance of 144,349,737,800 yuan.</span>
* 各省储行创立发行的数字公民币永久质押于该省储行质押账户（stake_account），该账户为无私钥账户，永久质押；<br><span class="whitepaper-en">The digital GMB issued at the founding of each Provincial Reserve Bank is permanently staked in that Provincial Reserve Bank's staking account (stake_account). This account has no private key and is permanently staked.</span>
* 各省储行质押的数字公民币，由区块链发行质押利息，质押利息存入各省储行治理账户（main_account），利息归各省储行所有，用于省储行运营和资助公民运动人士；<br><span class="whitepaper-en">For the digital GMB staked by each Provincial Reserve Bank, the blockchain issues staking interest. The staking interest is deposited into each Provincial Reserve Bank governance account (main_account), belongs to that Provincial Reserve Bank, and is used for Provincial Reserve Bank operations and to support citizen-movement activists.</span>
* 质押利息初始年利率为1%，并以线性衰减的方式每年减少0.01%，100年后停止计算利息，共产生利息72,896,617,589.00元公民币；<br><span class="whitepaper-en">The initial annual staking-interest rate is 1%, decreasing linearly by 0.01% each year. Interest calculation stops after 100 years, producing total interest of 72,896,617,589.00 GMB.</span>
* 省储行永久质押账户（stake_account）按机构 CID、质押账户类型和统一派生规则，经 Blake2b-256 哈希生成，不以人口数作为账户派生输入；人口数仅用于计算创立发行的质押金额。派生规则见 citizenchain/runtime/genesis/src/accounts.rs，固定账户和人口数见 citizenchain/runtime/genesis/country/country_ch.rs；<br><span class="whitepaper-en">Each Provincial Reserve Bank permanent staking account (stake_account) is generated with Blake2b-256 from its institution CID, the staking-account type, and the unified account-derivation rules. Population is not an account-derivation input; it determines only the founding staking amount. See citizenchain/runtime/genesis/src/accounts.rs for derivation and citizenchain/runtime/genesis/country/country_ch.rs for the fixed accounts and populations.</span>
* 每年=87600个区块，由pow.rs常量中的区块与时间参数定义，即每87600个区块执行一次利息发放及利率衰减，共执行100次后永久停止。<br><span class="whitepaper-en">One year equals 87,600 blocks, as defined by the block and time parameters in the pow.rs constants. Interest payment and rate decay execute once every 87,600 blocks and permanently stop after 100 executions.</span>
* 省储行质押利息按年度顺序结算，43个省储行均成功后才完成该年度；低于 ED 的粉尘利息不铸造，避免用零散余额污染账户状态。<br><span class="whitepaper-en">Provincial reserve bank staking interest is settled in annual order, and a year is complete only after all 43 provincial reserve banks settle successfully. Dust interest below ED is not minted, preventing tiny balances from polluting account state.</span>

### 5.6.2.全节点发行<br><span class="whitepaper-heading-en">5.6.2. fullnodeissue</span>

* 运行全节点的每铸造一个新区块，系统发行9999.00元数字公民币用于奖励该节点，全节点铸块发行为第1个至第9,999,999个区块，共计发行量为99,989,990,001.00元数字公民币；<br><span class="whitepaper-en">Each time a running full node mints a new block, the system issues 9,999.00 yuan of digital GMB to reward that node. Full-node block-minting issuance applies from block 1 through block 9,999,999, with a total issuance of 99,989,990,001.00 digital GMB.</span>
* 当区块高度超过9,999,999个区块后（即第10,000,000个起，含本数），即永久停止全节点发行，此后全节点铸造新块不获得铸块奖励；<br><span class="whitepaper-en">When block height exceeds 9,999,999 blocks, starting from block 10,000,000 inclusive, full-node issuance permanently stops. Full nodes that mint new blocks thereafter receive no block rewards.</span>
* 全节点发行子模块仅负责发行，不参与铸块，铸块用Substrate框架自带的PoW共识，全节点通过PoW工作量证明获得铸块权后，由全节点发行子模块发行公民币予以奖励。<br><span class="whitepaper-en">The fullnodeissue module is responsible only for issuance and does not participate in block minting. Block minting uses the PoW consensus built into the Substrate framework. After a full node obtains block-minting rights through Proof of Work, the fullnodeissue module issues GMB as its reward.</span>
* 全节点奖励按真实出块结果发放；矿工未绑定奖励钱包时发放至矿工账户，绑定奖励钱包后发放至绑定钱包。<br><span class="whitepaper-en">Full-node rewards are paid according to actual block-production results. If the miner has no bound reward wallet, the reward is paid to the miner account; after a reward wallet is bound, it is paid to the bound wallet.</span>

### 5.6.3.公民发行<br><span class="whitepaper-heading-en">5.6.3. citizenissue</span>

* 首次建立链上正式身份（投票或参选）的公民，按公民发行规则获得一次认证奖励。奖励人数上限为1,443,497,378人，前14,436,417人每人奖励9999.00元，之后每人奖励999.00元，达到人数上限后停止发行。首次直接登记参选身份会同步建立投票身份并触发一次奖励；已有投票身份再升级参选身份不重复发放。<br><span class="whitepaper-en">A citizen establishing a formal on-chain identity for the first time, through either voting- or candidate-identity registration, receives a one-time certification reward under the citizenissue rules. The cap is 1,443,497,378 recipients: the first 14,436,417 receive 9,999.00 yuan each, and later recipients receive 999.00 yuan each until the cap is reached. First-time direct candidate registration also establishes voting identity and triggers one reward; upgrading an existing voting identity does not pay again.</span>
* 达到公民发行奖励人数上限后，后续登记的公民无奖励，认证发行奖励以先完成认证优先获得，每个身份识别码仅能获得一次认证奖励；<br><span class="whitepaper-en">After the citizenissue recipient cap is reached, later registered citizens receive no rewards. Certification issuance rewards are obtained in priority order by those who complete certification first. Each CID may receive the certification reward only once.</span>
* 公民发行由首次投票或参选身份登记成功后的回调触发，并在同一区块结束时发放；同一CID、同一账户只能获得一次奖励，已有身份的更新或升级不重复发行，模块不提供人工补发或治理重写入口。<br><span class="whitepaper-en">Citizen issuance is triggered by the callback after first voting- or candidate-identity registration and paid at the end of the same block. The same CID and the same account may each receive only one reward. Updates or upgrades do not issue again, and the module provides no manual reissue or governance rewrite entry point.</span>

### 5.6.4.决议发行<br><span class="whitepaper-heading-en">5.6.4. resolutionissue</span>

* 国家储委会或省储委会的有权在任委员签名发起决议发行提案。提案按第3.6节表决，获准后由投票引擎回调执行。<br><span class="whitepaper-en">An authorized serving member of the National Reserve Committee or a Provincial Reserve Committee signs a resolution-issuance proposal. The proposal follows the voting process in section 3.6. After approval, the voting engine calls the pallet to execute it.</span>
* 决议发行子模块统一负责提案创建、联合投票结果接收、发行执行、执行幂等与暂停维护；<br><span class="whitepaper-en">The resolutionissue module is uniformly responsible for proposal creation, receiving joint voting results, issuance execution, execution idempotency, and pause-based maintenance.</span>
* 发行模组根据决议发行提案铸造新公民币，所铸造的新币只能进入链上允许收款账户集合；提案收款账户、金额合计、限额、ED、暂停状态和防重放校验全部通过后才能执行。<br><span class="whitepaper-en">The issuance module group mints new GMB according to the resolution issuance proposal, and the newly minted coins may enter only the on-chain allowed recipient set. Execution requires recipient, total amount, cap, ED, pause-state, and anti-replay checks to all pass.</span>

### 5.6.5.国家货币发行边界<br><span class="whitepaper-heading-en">5.6.5. Scope of National Currency Issuance</span>

* 每个国家独立运行自己的公民链，链级原生发行业务只发行本国原生货币，例如中国公民链发行公民币（GMB）。<br><span class="whitepaper-en">Each country independently operates its own CitizenChain. Native chain-level issuance creates only that country's native currency, such as GMB on China CitizenChain.</span>
* 本国原生货币的创世发行、公民发行、全节点发行、省储行质押利息及决议发行等机制继续按本国协议执行。跨链外来国家货币映射、资金池LP份额及同钱包兑换保留，作为相应协议的资产表示与记账。<br><span class="whitepaper-en">Genesis issuance, citizen issuance, full-node issuance, provincial reserve bank staking interest and resolution-based issuance of the national native currency continue under national protocol rules. Foreign national currency representations, liquidity-pool LP shares and same-wallet exchange remain as protocol asset representations and accounting.</span>
* 各国原生货币未来向Ethereum、Solana等外部链发行，由独立的对外发行及跨链机制设计和实现。合约发币限制另行设计，现有合约执行能力保持。<br><span class="whitepaper-en">Future issuance of national currencies on external chains such as Ethereum and Solana requires separately designed external-issuance and cross-chain mechanisms. Restrictions on contract-based token issuance are designed separately; existing contract execution remains available.</span>

## 5.7.交易模组<br><span class="whitepaper-heading-en">5.7. trade</span>

### 5.7.1.链上交易<br><span class="whitepaper-heading-en">5.7.1. onchain</span>

* 普通本币链上金额交易基础手续费为0.1%，按“分”四舍五入，单笔最低0.1元，不足0.1元的以0.1元计算，由付款方支付。普通链上转账携带非空备注时，无论备注长短，每笔在基础手续费上加收1元，与投票共用100分的 `FLAT_FEE`；空备注不加收。多签转账的非空备注在实际转账执行成功时加收一次同额备注费，执行失败回滚，建案费和投票费保持不变；<br><span class="whitepaper-en">For ordinary on-chain native-currency amount transactions, the base fee is 0.1%, rounded in fen, with a minimum of 0.1 yuan per transaction, paid by the payer. An ordinary on-chain transfer with a nonempty remark adds exactly 1 yuan to its base fee, regardless of remark length, using the same 100-fen FLAT_FEE as voting. Empty remarks add no fee. A multisig transfer with a nonempty remark adds the same remark fee once upon successful transfer execution; failed execution rolls it back, while proposal-creation and voting fees remain unchanged.</span>
* 投票引擎中按表决计费的调用，由签名者支付固定1元。登记及部分机构治理调用，由行权机构的公民付账户代付最低0.1元链上交易费。个人多签调用、机构多签及公民付出款的发起与收签、自定义账户开户与注销等调用，由提交人钱包支付最低0.1元链上交易费。资金执行手续费按各业务规则另行结算。小费固定为0，免费调用免收费用，未归类或付款关系不成立的调用直接拒绝。<br><span class="whitepaper-en">The signer pays a flat 1 yuan for voting-engine calls classified as votes. Registration and certain institutional governance calls are sponsored by the acting institution's Citizen Pay account at the minimum on-chain fee of 0.1 yuan. Personal multisig calls, initiation and approval of institutional multisig payments and Citizen Pay payouts, and opening or closing custom accounts charge the minimum on-chain fee of 0.1 yuan to the submitting wallet. Fees on funds movements are settled under the relevant business rules. Tips are fixed at zero, fee-free calls incur no fee, and unclassified calls or invalid payer relationships are rejected.</span>
* 链上交易费按80%:10%:10%分配：80%给当前区块作者绑定的奖励钱包，10%给国家储委会公民付账户，10%给安全基金账户；<br><span class="whitepaper-en">On-chain transaction fees are distributed at 80%:10%:10%: 80% to the reward wallet bound by the current block author, 10% to the National Reserve Committee Citizen Pay account, and 10% to the safety fund account.</span>
* 当区块作者缺失、奖励钱包未绑定、国家储委会公民付账户缺失或安全基金账户无法入账时，对应手续费份额销毁并留下链上事件，不会错误打入未知账户；<br><span class="whitepaper-en">If the block author is missing, the reward wallet is unbound, the National Reserve Committee Citizen Pay account is missing, or the safety fund account cannot receive funds, the corresponding fee share is destroyed with an on-chain event and is not misdirected to an unknown account.</span>
* 清算银行按批次汇总清算手续费，从清算账户支付这部分收入对应的链上交易费。结算本金不重复计收链上金额交易费。<br><span class="whitepaper-en">The bank aggregates clearing fees for each batch and pays the resulting on-chain fee from its clearing account. Settlement principal incurs no second amount-based on-chain fee.</span>

### 5.7.2.链下交易<br><span class="whitepaper-heading-en">5.7.2. offbank</span>

* 用户以钱包账户在选定的清算银行开户，可同时充值。同一钱包可在多家银行开户，每家银行限一个有效账户。<br><span class="whitepaper-en">Users open an account at a chosen clearing bank with their wallet and may fund it immediately. A wallet may hold one active account at each of several banks.</span>
* 充值从用户钱包转入该行清算账户。零钱包可用余额以该行账本为准，冻结金额不可重复支用。提现转回本人钱包。结清余额、冻结和未完成事务后方可销户，其他银行的账户不受影响。<br><span class="whitepaper-en">Deposits move funds from the wallet to the bank’s clearing account. The bank ledger determines the spendable balance and excludes frozen funds. Withdrawals return to the owner’s wallet. Closure requires clearing the balance, holds and pending operations and leaves accounts at other banks intact.</span>
* 付款人可签署一笔付款，也可签署持续授权。后续扣款须符合有效授权的收款主体、账户、金额及费用条件。付款人签署撤销后，该授权不能再用于新扣款。<br><span class="whitepaper-en">A payer can sign a single payment or grant a standing authorization. Subsequent debits must satisfy its recipient, account, amount and fee terms. A signed revocation prevents further debits under that authorization.</span>
* 开户、充值、提现、销户分别使用 19:0～3。提现及销户须由用户签名，并附银行确认。19:4 用于批次结算。<br><span class="whitepaper-en">Calls 19:0 through 19:3 open, fund, withdraw from and close an account. Withdrawals and closures require the user’s signature and the bank’s confirmation. Call 19:4 settles batches.</span>
* 清算银行核验付款依据并记账。结算时，有权岗位签署批次，链上按批次序号、清单承诺、收款账户和负债约束执行 Offbank.settle。银行的批次签名不能代替用户的付款授权。<br><span class="whitepaper-en">The bank verifies the payment authority and records the debit. Authorized officers sign the settlement batch. Offbank.settle checks the sequence, manifest commitment, destination accounts and liability constraints. A batch signature cannot replace the payer’s authorization.</span>
* 同行资金在本行账本记账。跨行结算在两行清算账户之间划转本金，并相应调整双方存款负债。结算给商户的本金直接进入登记的个人或机构公民付账户。<br><span class="whitepaper-en">The bank records internal payments on its ledger. Interbank settlement transfers principal between clearing accounts and adjusts both banks’ deposit liabilities. Merchant principal goes directly to the registered individual or institutional Citizen Pay account.</span>
* 清算手续费按银行适用费率和链上限额核算。结算时核减对应存款负债，手续费留在清算账户。公民付只按实际到账的商户本金记收款。<br><span class="whitepaper-en">Clearing fees follow the bank’s applicable rate and on-chain cap. Settlement releases the matching deposit liability while the fee stays in the clearing account. Citizen Pay records only the merchant principal actually received.</span>

### 5.7.3.多签交易<br><span class="whitepaper-heading-en">5.7.3. multisig</span>

* 机构多签负责普通及专项转账的独立发起、收签和结算。账户管理员按人员 CID 去重，至少有三名有效任职人员，签名须严格过半。自定义账户开户及注销由机构模组办理，各自适用账户管理员逐笔联署。有余额的自定义账户先转出全部余额，再单独联署注销。<br><span class="whitepaper-en">Institutional multisig independently starts, collects approvals for, and settles ordinary and designated-fund transfers. At least three active account administrators are required. Approvals are counted by person CID and must exceed half the roster. The entity module administers opening and closing custom accounts, each with separate per-operation approval. A funded custom account is swept before a separate closure is approved.</span>
* 链上多签转账按链上金额交易规则收取手续费，并进入全节点、国家储委会公民付账户和安全基金账户的80%:10%:10%分账。<br><span class="whitepaper-en">Multisignature on-chain transfers are charged under the on-chain amount-transaction fee rule and enter the 80%:10%:10% split among full nodes, the National Reserve Committee Citizen Pay account, and the safety fund account.</span>

* 支持以太坊地址的转账入口统一解析收款账户，并在签名和提交时使用同一账户结果。机构普通转账、两和基金及安全基金转账遵循各自链上授权。<br><span class="whitepaper-en">Transfer entry points that accept Ethereum addresses resolve the recipient consistently for both signing and submission. Ordinary institutional transfers and Reconciliation Fund and Safety Fund transfers retain their respective on-chain authorization rules.</span>

<a id="574跨链交易"></a>

### 5.7.4.跨链交易<br><span class="whitepaper-heading-en">5.7.4. crosschain</span>

* 本机账本占用锁在Runtime及阻塞任务真实结束后释放，启动失败和panic不得提前释放；实际子目录与私钥文件均拒绝链接访问。桌面状态和国家身份独立刷新，慢响应有界等待，超时不显示旧国家代码。<br><span class="whitepaper-en">Local ledger leases remain held until Runtime and blocking work truly finish; startup failures and panic must not release them early. Actual subdirectories and private-key files reject linked access. Desktop status and country identity refresh independently with bounded waits for slow replies, and timeouts do not display stale country codes.</span>
* 国家节点的本地目录拒绝链接逃逸；节点运行、初始化和清库共用跨进程文件锁，清库保留密钥和P2P身份，也不影响其他国家数据。桌面国家代码在所有页面持续刷新，节点不可用或身份未知时不显示过期代码。<br><span class="whitepaper-en">National node directories reject link-based escapes. Node operation, initialization, and purge share an interprocess file lock. Purging preserves keys and P2P identity without affecting other countries. The desktop refreshes the country code across all pages and does not retain stale codes when the node is unavailable or its identity is unknown.</span>
* 节点软件按国家隔离本地账本、密钥与P2P资料。正式数据位于chains/citizenchain-xx，开发数据位于chains.dev/citizenchain-xx；清库仅清除full账本目录，保留密钥及节点配置。桌面国家胶囊读取实际本机链规属性，目录及显示调整不改变中国原创世。<br><span class="whitepaper-en">Node software isolates local ledgers, keys, and P2P data by country. Production uses chains/citizenchain-xx and development uses chains.dev/citizenchain-xx. Purging removes only the full ledger directory, preserving keys and node settings. The desktop country capsule reads the actual local specification properties. Directory and display changes do not alter China’s original genesis.</span>
* 本仓库已实现 28 号 CrossChain 模块，覆盖各国原生资产及其在其他链上的持仓。现网启用以对应链实际运行的 Runtime 为准。各国机构、发行、销毁和投票规则由各自 Fork 维护。<br><span class="whitepaper-en">The repository implements the CrossChain module at pallet index 28, covering national native assets and their holdings on other chains. Live activation depends on the Runtime actually running on each chain. Each country maintains its institutional, issuance, destruction, and voting rules in its own fork.</span>
* 资产以发行链创世哈希识别，金额按发行链最小单位原样传递。A 链原生资产发送至 B 链时，A 锁定本金，B 验证 A 的 GRANDPA 最终性证明和发送记录的状态证明后记入等额外来资产。发送序号与接收回执共同防止重复入账。<br><span class="whitepaper-en">Assets are identified by their issuing chain’s genesis hash, and amounts are transmitted unchanged in that chain’s smallest units. When a native asset moves from chain A to chain B, A locks the principal. B records the same amount as a foreign asset after verifying A’s GRANDPA finality proof and the state proof of its sending record. Sending nonces and receiving receipts prevent duplicate credits.</span>
* 外来资产可在持有链内转手。发回发行链时，持有链销毁对应持仓，发行链验收证明后解锁本金。B 链持有的 A 链资产发送至 C 链时，B 销毁持仓，A 验收后把 B 对应的准备金转至 C 对应的准备金，并向 C 发出内部转发消息，C 验证后入账。<br><span class="whitepaper-en">Foreign assets can be transferred locally on the holding chain. On return to the issuing chain, the holding chain burns the corresponding balance and the issuer unlocks the principal after verifying the proof. When an A-issued asset held on B moves to C, B burns the holding. After verification, A moves the reserve allocated to B into the reserve allocated to C and emits an internal forwarding message. C credits the asset after verification.</span>
* 到账以资产执行回执为准。Success 表示接收成功，Forwarded 表示第三国转发仍在进行，Rejected 表示接收执行被拒绝并可据证明退款。已提交交易、已最终确认交易和已完成跨链到账分别对应不同状态。<br><span class="whitepaper-en">Asset execution receipts determine delivery. Success records successful receipt. Forwarded records an ongoing third-country forwarding operation. Rejected records a rejected receiving execution and permits a proof-based refund. Submission, transaction finalization, and completed cross-chain credit are distinct states.</span>
* 转出任何资产，仅由用户发起链按本链既有链上转账费率、最低费和取整规则收取一次本链原生币手续费，本金完整结算。外来资产采用同面额计费：先将发行链最小单位按已验收精度对齐为发送链本币计费单位，再调用同一收费公式；这不是市场汇率或币值等价关系，不依赖兑换池。外来资产的本链转账使用同一路径。各国在自己的Fork中设置本链费率、最低费和分账，接收链及内部转发不另收费。<br><span class="whitepaper-en">For any asset send, only the initiating chain charges once in its own native currency under its existing transfer rate, minimum, and rounding rules. The full principal is settled. Foreign assets use nominal-amount billing: align issuer smallest units to the sending chain's native billing precision, then apply the same fee formula. This is neither a market exchange rate nor a statement of equal currency value, and needs no liquidity pool. Local transfers of foreign assets use the same path. Each fork defines its local rate, minimum, and allocation. Receiving chains and internal forwarding charge nothing.</span>
* 中国当前分账沿用 80% 给出块者绑定奖励账户、10% 给国家储委会公民付账户、10% 给安全基金账户的规则，账户缺失或无法入账时沿用既有份额销毁处理。源链发送执行失败时本金和费用一并回滚。发送已执行后，对端拒绝或超时退还本金，原发送手续费保留。<br><span class="whitepaper-en">The current Chinese distribution assigns 80% to the block author’s bound reward account, 10% to the National Reserve Committee Citizen Pay account, and 10% to the safety fund account. Existing share-burning rules apply when accounts are missing or cannot receive their shares. Failure of the source sending execution rolls back both principal and fee. After the send has executed, destination rejection or timeout refunds the principal while retaining the original sending fee.</span>
* 登记、头部证明更新、接收、回执、退款和协议内部转发免手续费。免费证明调用复用 SDK AuthorizeCall 授权交易，由链上验证证明后授权，中继提交这些调用无需私钥或预存本币。用户发送资产仍按发送链的签名和收费规则执行。<br><span class="whitepaper-en">Registration, header-proof updates, receipt, acknowledgements, refunds, and internal protocol forwarding are fee-free. These proof calls use SDK AuthorizeCall transactions and are authorized after on-chain proof validation. Relayers need neither private keys nor prefunded native currency to submit them. User asset sends follow the sending chain’s signing and fee rules.</span>
* 对端拒绝回执经验证后可触发退款。超时退款须证明目标链已最终确认的时间达到到期时间，且对应接收回执不存在。第三国转发失败或超时时，发行链先恢复原持有链的准备金，再由原持有链根据拒绝回执恢复用户持仓。<br><span class="whitepaper-en">A verified rejection receipt can trigger a refund. A timeout refund requires proof that the destination’s finalized time has reached expiry and that no receiving receipt exists. If third-country forwarding fails or times out, the issuer first restores the original holding chain’s reserve. That chain then restores the user’s holding based on the rejection receipt.</span>

* 跨链交易也提供同一钱包在当前持有链兑换本币与已验收外来资产的入口。输入、输出和签名账户必须相同；兑换在当前链的资金池内完成，不产生跨链发送，也不改变发行链准备金或两种货币的总发行量。<br><span class="whitepaper-en">A wallet can exchange the holding chain's native currency and a verified foreign national asset on that chain. Input, output, and signing accounts must be identical. Settlement occurs in a local liquidity pool, without a cross-chain send or a change to issuer reserves or either currency's total issuance.</span>
* 兑换复用上游 AssetConversion（29号），LP份额由独立 PoolAssets（37号）记账。流动性提供者自愿存入两种资产并获得LP份额；兑换输入进入池，输出从池取出。价格由池内储备和上游算法决定，不保证固定汇率。<br><span class="whitepaper-en">Exchange reuses upstream AssetConversion at index 29, with LP shares in independent PoolAssets at index 37. Liquidity providers voluntarily deposit both assets and receive LP shares. Swap inputs enter the pool and outputs leave it. Pool reserves and the upstream algorithm determine prices; there is no guaranteed fixed exchange rate.</span>
* 换币只收输入资产的0.1% LP费，包含在上游报价内并留在池中归流动性提供者，不额外收转账费或通用交易费。建池费、撤资费均为零；价格影响和最小单位舍入不属于额外手续费。增减流动性不收LP兑换费；LP领取和撤资收款限同一签名账户。<br><span class="whitepaper-en">A swap charges only the upstream 0.1% LP fee on the input asset, included in the quote and retained in the pool for liquidity providers. There is no additional transfer or general transaction fee. Pool setup and withdrawal fees are zero. Price impact and smallest-unit rounding are not extra fees. Liquidity provision and withdrawal do not charge a swap LP fee; LP issuance and withdrawal proceeds must go to the signing account.</span>
* 数额按各币种最小单位计算，遵守上游最小余额、最小锁定LP份额和滑点限制；不满足条件则失败并回滚资金。免额外费用不取消既有签名账户非零本币余额要求。首期仅支持本币与一种外来资产直接兑换，不支持外币间路径或多跳兑换。<br><span class="whitepaper-en">Amounts use each asset's smallest units and follow upstream minimum balances, locked minimum LP shares, and slippage bounds. Failure rolls back funds. Fee exemption preserves the existing requirement for a signing account to hold a nonzero native balance. The initial scope supports direct native/foreign pairs, without foreign/foreign pairs or multihop swaps.</span>
* 节点以独立exchange包统一跨链转账、中继及资产兑换，桌面“跨链交易”入口提供交易制备和签名，交易状态统一在交易记录Tab逐条查看；所有报价和执行结果以链上API、最终事件及跨链回执为准。公民钱包源码复用现有二维码及SDK，支持28.2、28.6、29.3、29.4完整离线审阅；已登记、完整解析且账户匹配绿色可签，未登记或异常红色拒签。链身份及资产来源展示签入创世哈希；资料不足保留编号和最小单位。兑换展示签入的最少到账／最大支付，不凭空推定币名、精度或滑点百分比；费用规则是说明，实际费用、链上状态、最终性和到账不由冷钱包验证。未增加Runtime、证明、检查点或协议字段；启用及设备验收以实际部署版本为准。<br><span class="whitepaper-en">An independent node exchange package owns transfers, relay operations, and swaps. The desktop Cross-chain Transactions entry provides preparation and signing; transaction status is viewed per record in History. On-chain APIs, finalized events, and cross-chain receipts are authoritative. CitizenWallet source reuses existing QR and SDK interfaces for complete offline review of 28.2, 28.6, 29.3 and 29.4. Registered, fully parsed requests with matching accounts are signable in green; unregistered or malformed requests are rejected in red. Signed genesis hashes identify chains and issuers; missing data remains asset IDs and raw smallest units. Swaps show signed minimum output/maximum input without inventing symbols, precision or slippage percentages. Fee policies are explanatory; the wallet does not verify actual charges, on-chain state, finality or delivery. No Runtime changes, proofs, checkpoints or protocol fields are added. Availability and device acceptance depend on deployed versions.</span>

### 5.7.5.公民付<br><span class="whitepaper-heading-en">5.7.5. Citizen Pay</span>

* 23:0 为链上单笔付款，每次签名支付一笔。23:1 为个人公民付账户出款，须由当前三个绑定钱包中的任意两个签署。23:2 发起机构出款，23:3 审批。机构至少须有三名有效账户管理员，发起人计首票，按人员 CID 去重，严格过半后执行一次。<br><span class="whitepaper-en">Call 23:0 pays once per signed transaction. Personal payouts under 23:1 require two of the three currently bound wallets. Calls 23:2 and 23:3 initiate and approve institutional payouts. At least three active account administrators are required. The initiator casts the first vote. Each person’s CID counts once and a strict majority executes the payout once.</span>

## 5.8.其他模组<br><span class="whitepaper-heading-en">5.8. other</span>

### 5.8.1.公民身份<br><span class="whitepaper-heading-en">5.8.1. identity</span>

* 公民身份模块维护人员 CID 与主、副钱包的绑定及换绑关系，登记投票身份和参选身份，保存人口统计与快照。机构业务通过人员 CID 核验签名钱包是否仍为有效绑定钱包，并核对岗位任职。<br><span class="whitepaper-en">The identity pallet maintains bindings between person CIDs and primary or backup wallets, registers voting and candidate identities, and maintains population counts and snapshots. Institutional authorization verifies that the signing wallet is still bound to the person CID and that the person holds the required active assignment.</span>
* 模块只保存身份核验、投票和参选所需的链上必要字段，完整实名档案由注册局保存；具体投票流程由投票引擎负责。<br><span class="whitepaper-en">The module stores only on-chain fields necessary for identity verification, voting, and candidacy. Registries retain complete real-name records, and the voting engine handles the actual voting processes.</span>

### 5.8.2.工作量难度<br><span class="whitepaper-heading-en">5.8.2. difficulty</span>

* 动态调整pow工作量证明难度。<br><span class="whitepaper-en">Dynamically adjust Proof-of-Work difficulty.</span>

### 5.8.3.个人多签<br><span class="whitepaper-heading-en">5.8.3. personal</span>

* 个人多签是面向个人共同资产和共同事项管理的链上共同控制账户，不归属机构 CID，也不以取得公民 CID 为创建或参与条件。账户地址由创建钱包和账户名派生。<br><span class="whitepaper-en">Personal multisig is an on-chain jointly controlled account for shared assets and matters among individuals. It has no institutional CID affiliation, and neither creation nor participation requires a citizen CID. Its address is derived from the creator wallet and account name.</span>
* `personal` 独立处理个人多签的创建、成员变更、逐笔操作及注销。创建须初始成员全签，注销须当前成员全签。转账和成员变更按账户当前门槛确认。<br><span class="whitepaper-en">The personal pallet independently handles account creation, membership changes, individual operations, and closure. Creation requires all initial members to sign, and closure requires all current members to sign. Transfers and membership changes use the account's current approval threshold.</span>
* 个人多签转账的发起、确认及结算由 personal 模块执行。<br><span class="whitepaper-en">The personal module starts, collects confirmations for, and settles personal multisig transfers.</span>

# 6.节点程序<br><span class="whitepaper-heading-en">6. Node</span>

## 6.1.节点程序简介<br><span class="whitepaper-heading-en">6.1. Node Overview</span>

* 公民链节点由 `citizenchain` 原生节点和桌面端运维台组成；运行节点即成为全节点，承担区块同步、交易验证、PoW 出块、GRANDPA 最终性验证（普通全节点运行 observer，持有当前有效权威密钥的节点才运行 voter）、RPC 服务和本地服务管理。<br><span class="whitepaper-en">A CitizenChain node consists of the native `citizenchain` node and the desktop operations console. Running the node makes the deployment a full node responsible for block synchronization, transaction verification, PoW block production, GRANDPA finality verification (an observer for ordinary full nodes, and a voter only for nodes holding a currently active authority key), RPC service, and local service management.</span>
* 节点使用冻结的 plain chainspec 与安装包内置创世状态包启动主链状态，不提供运行期随意重建创世的入口；首次启动生成本机 `powr` 出块密钥，初始化完成后复用本机 keystore。<br><span class="whitepaper-en">The node starts from a frozen plain chainspec plus an installer-bundled genesis state package and does not provide an arbitrary operating-period entry for rebuilding genesis. On first startup it generates the local `powr` block-production key and reuses the local keystore after initialization.</span>
* 桌面端是矿工与节点运维工具，不内置钱包私钥，不托管用户资产；钱包职能由公民（CitizenApp）热钱包和公民钱包（CitizenWallet）冷钱包承担。<br><span class="whitepaper-en">The desktop client is a miner and node-operations tool. It does not embed wallet private keys or custody user assets. Wallet functions are performed by the CitizenApp hot wallet and the CitizenWallet cold wallet.</span>

## 6.2.宪法守卫<br><span class="whitepaper-heading-en">6.2. Constitution Guard</span>

* 宪法守卫是公民链节点程序中的宪法保护机制，以创世宪法为基准，独立检查链上宪法状态，防止公民协议升级绕过已实施的宪法保护规则。<br><span class="whitepaper-en">The Constitution Guard is a constitutional protection mechanism in the CitizenChain node. Using the genesis Constitution as its baseline, it independently checks the on-chain constitutional state to prevent Runtime upgrades from bypassing implemented constitutional protections.</span>
* 宪法第1、2、3、17、19、24、34、42条为不可修改条款。宪法守卫检查这些条款是否完整保留，拒绝修改、删除、改号或以其他版本隐藏替换不可修改条款的区块。<br><span class="whitepaper-en">Articles 1, 2, 3, 17, 19, 24, 34, and 42 are immutable. The Constitution Guard verifies that these articles remain intact and rejects blocks that modify, delete, renumber, or conceal their replacement through other versions.</span>
* 第一章总则中允许修改的条款发生变更时，必须记录为特别案，并保存符合规定的公投凭据：参与人数达到有资格选民的70%，且赞成票达到参与人数的70%。所有修宪版本还必须保存至少4名护宪大法官赞成的终审凭据。<br><span class="whitepaper-en">Amendments to amendable provisions in Chapter I, General Principles, must be recorded as special bills and retain referendum records meeting the required thresholds: participation of at least 70% of eligible voters and approval by at least 70% of participants. Every constitutional amendment version must also retain a final-review record showing approval by at least four Constitution-Guarding Grand Justices.</span>
* 宪法守卫检查宪法身份、有效状态、版本连续性、全文哈希和条文编号，并保护已经形成的历史版本及修宪凭据，防止事后篡改、删除或补写。普通区块导入和完整状态同步均须遵守这些检查。<br><span class="whitepaper-en">The Constitution Guard checks constitutional identity, validity, version continuity, content hashes, and provision numbering. It protects established historical versions and amendment records against later alteration, deletion, or retrospective insertion. These checks apply to both ordinary block imports and full-state synchronization.</span>
* 宪法守卫核对链上修宪记录及其阈值是否符合规则，不代替投票引擎组织投票和计票。当前修宪凭据保存的是链上计票记录，不是供节点逐票独立验签的完整签名集合。<br><span class="whitepaper-en">The Constitution Guard checks whether on-chain amendment records and their thresholds comply with the rules; it does not replace the voting engine’s voting and tallying functions. Current amendment records contain on-chain tallies rather than a complete collection of signatures for independent verification of every vote by the node.</span>

## 6.3.节点守卫<br><span class="whitepaper-heading-en">6.3. Node Guard</span>

* 节点守卫是公民链节点程序中的基础规则保护机制，与宪法守卫共同构成节点的验证防线。节点启动时核对固定的创世区块哈希和创世状态根，防止连接或装载错误的创世链。<br><span class="whitepaper-en">The Node Guard protects foundational rules within the CitizenChain node. Together with the Constitution Guard, it forms the node’s validation safeguards. At startup, it verifies the fixed genesis block hash and genesis state root to prevent the use of an incorrect genesis chain.</span>
* 节点守卫核对创世状态、全节点铸块发行、公民认证发行和省储行质押利息等已实施的永久规则，检查发行条件、金额、收款账户和总发行量变化，防止绕过规定新增发行。<br><span class="whitepaper-en">The Node Guard verifies implemented permanent rules governing genesis state, block-production issuance, citizen certification issuance, and provincial reserve bank staking interest. It checks issuance conditions, amounts, recipient accounts, and changes in total issuance to prevent unauthorized creation of currency.</span>
* 节点守卫还检查机构CID及生命周期、固定治理机构与岗位、国家机构组成、治理阈值和交易手续费规则，防止公民协议升级破坏已实施的机构与治理约束。<br><span class="whitepaper-en">The Node Guard also checks institutional CIDs and lifecycles, fixed governance institutions and roles, national institutional composition, governance thresholds, and transaction-fee rules. These checks prevent Runtime upgrades from violating implemented institutional and governance constraints.</span>
* 导入新区块前，节点守卫通过本节点执行区块并复核状态变化；涉及公民协议升级时，还对候选协议执行相关规则检查。导入方提供的预计算结果不能代替节点自身验证。<br><span class="whitepaper-en">Before importing a new block, the Node Guard executes it locally and verifies the resulting state changes. When a Runtime upgrade is involved, it also performs the relevant checks on the candidate protocol. Precomputed results supplied by the importing party cannot replace the node’s own verification.</span>
* 普通区块导入和快速同步取得的完整状态均须经过守卫检查。违反已实施规则或无法完成必要校验的区块与状态不予导入；即使升级提案已经投票通过，也不能自动绕过节点守卫。<br><span class="whitepaper-en">Both ordinary block imports and complete states obtained through fast synchronization must pass guard checks. Blocks and states that violate implemented rules or cannot complete required verification are rejected. Approval of an upgrade proposal does not automatically bypass the Node Guard.</span>

## 6.4.治理机构<br><span class="whitepaper-heading-en">6.4. Governance Institutions</span>

* 公权机构模组初始化国家储委会、省储委会和省储行的机构记录、协议账户及固定岗位。这三类岗位的创世名册为空。委员和董事的首批任职及后续变更走本机构联署。国家储委会和省储委会承担 GRANDPA 最终性投票，省储行承担永久质押与省级储备银行治理。<br><span class="whitepaper-en">The public-entity module initializes the institutional records, protocol accounts, and fixed roles of the National Reserve Committee, Provincial Reserve Committees, and Provincial Reserve Banks. Their member and director rosters start empty. First appointments and subsequent changes require approval from their own institution. The committees participate in GRANDPA finality voting, and the banks handle permanent staking and provincial reserve-bank governance.</span>
* 治理机构节点以归档全节点形态运行，保存完整链数据并参与节点引导。链上治理由有权任职人员的钱包签名发起。决议发行、销毁和升级走相应投票引擎，人员任职、GRANDPA 换钥和机构账户操作分别使用规定的联署流程。<br><span class="whitepaper-en">Governance institution nodes run as archive full nodes, retain full chain data, and help bootstrap peers. Authorized role holders initiate governance actions using bound wallets. Resolution issuance, destruction, and upgrades use the appropriate voting engines. Appointments, GRANDPA key changes, and institutional account operations use their prescribed approval procedures.</span>
* 国家储委会、省储委会和省储行分别使用链上中国工作台办理治理。节点桌面公开展示岗位、账户、提案列表及提案详情。仍有效的冻结票据可按原人员、机构和岗位限定到单一提案表决。<br><span class="whitepaper-en">The National Reserve Committee, Provincial Reserve Committees, and Provincial Reserve Banks conduct governance in their respective OnState workspaces. The node desktop displays roles, accounts, and public proposal lists and details. A valid frozen ballot authorizes voting on its original proposal for the recorded person, institution, and role.</span>

## 6.5.链下清算行<br><span class="whitepaper-heading-en">6.5. Offbank</span>

* 链下清算行是全节点的链下清算角色，符合资格的私法人股份公司及其非法人分支机构须完成链上注册和节点声明。<br><span class="whitepaper-en">Offbank nodes are full nodes that perform off-chain clearing. Eligible private joint-stock companies or their unincorporated branches must complete on-chain registration and node declaration.</span>
* 登记时须注入至少100万元自有资金。清算账户须覆盖本行存款负债。账户管理员按机构联署规则提款后，仍须在负债之外保留至少100万元。结算经营费用可动用自有资金，但不得侵占存款准备金。<br><span class="whitepaper-en">Registration requires at least one million yuan of the bank’s own funds. The clearing account must cover deposit liabilities. Authorized administrator withdrawals must leave at least one million yuan above liabilities. Settlement expenses may use bank capital while preserving deposit coverage.</span>
* 19:5 提议本行费率，19:6 由 Root 设置费率上限。19:7～9 分别办理清算银行登记、资金服务地址更新和注销。<br><span class="whitepaper-en">Call 19:5 proposes a bank rate. Root sets the cap through 19:6. Calls 19:7 through 19:9 register the bank, update its funds endpoint and deregister the bank, respectively.</span>
* 节点根据链上登记及岗位权限提供资金服务。银行核对账本、冻结和批次回执，用户支出须有本人签名或有效授权。用户销户与银行注销分别办理。银行注销须经联署，全部用户账户已关闭、存款负债清零且余额可全额转出后，清算账户余额转回本机构主账户。<br><span class="whitepaper-en">The node provides funds services according to on-chain registration and role permissions. The bank reconciles ledger entries, holds and batch receipts. Spending requires the payer’s signature or a valid authorization. Closing a user account is separate from deregistering a bank. Deregistration requires joint approval, no open accounts, zero deposit liabilities and a fully transferable balance. The remaining funds return to the institution’s main account.</span>

<a id="66国家链接入与证明转发"></a>

## 6.6.国家链接入与证明转发<br><span class="whitepaper-heading-en">6.6. National Chain Registration and Proof Relaying</span>

* 新国家链在创世时由本国常量生成链上协议描述。历史链首次启用模块时由 Runtime 升级初始化该描述。已启用兼容协议的链通过普通交易建立对端验证状态，接纳后续国家链时继续使用动态登记入口。<br><span class="whitepaper-en">New national chains generate an on-chain protocol descriptor from their own constants at genesis. Historical chains initialize it through a Runtime upgrade when enabling the module for the first time. Chains running a compatible protocol build peer verification state through ordinary transactions and use the same dynamic registration entry point for later national chains.</span>
* 节点提供 crosschain-relay 命令，在部署方配置的 HTTPS RPC 端点之间自动递交创世登记、最终性与状态证明、资产消息和回执。已运行链只接纳其当前Runtime所用CC58版本中已经完整登记的新对端，随后通过普通交易自动验收。转发进程依赖配置端点可达以及来源链的可用最终性资料，RPC 须支持状态证明查询、交易预执行与提交。<br><span class="whitepaper-en">The node provides the crosschain-relay command to relay genesis registrations, finality and state proofs, asset messages, and receipts between HTTPS RPC endpoints configured by the deployer. Running chains automatically admit peers through ordinary transactions only when their active Runtime’s CC58 version already contains complete peer registration. The relay process depends on reachable configured endpoints and available source-chain finality data. RPC endpoints must support state-proof queries, transaction dry-runs, and submission.</span>
* 通用用户命令为 crosschain prepare/sign/assemble/submit/status，复用既有签名和交易框架，提供可审阅材料、离线签名、组装提交及消息查询。转发器在最多1024个连续头部内选择最远可验证检查点，并在权威变化生效边界截断，验证继续使用SDK。国家链在CC58完整登记并通过创世与状态证明后自动接入，国家代码区分链，资产以发行链创世哈希识别。<br><span class="whitepaper-en">The common user commands crosschain prepare/sign/assemble/submit/status reuse existing signing and transaction frameworks for reviewable material, offline signing, assembly, submission, and message queries. The relay selects the farthest verifiable checkpoint within at most 1024 contiguous headers and stops at authority-change activation boundaries, retaining SDK verification. National chains join automatically after complete CC58 registration and genesis/state proof verification. Country codes distinguish chains and issuing-chain genesis hashes identify assets.</span>
* 状态查询区分等待接收、内部转发、等待结算、等待最终确认、等待到期证明、可退款和端点不可用。退款需要对端最终确认的到期未接收证明，对端停止最终确认时，本机等待时间不能代替该证明。<br><span class="whitepaper-en">Status queries distinguish awaiting delivery, forwarding, settlement, peer finality, expiry proofs, refund readiness, and unavailable endpoints. Refunds require finalized peer expiry and non-receipt proofs; local elapsed time cannot replace those proofs when peer finality stops.</span>
* 登记摘要排除介绍、网站及单独核对的创世哈希，覆盖链名称、id、链类型、protocolId、国家代码、地址前缀、币种符号、精度和签名能力。旧创世可先跟踪最终性，必须同步到启用后的登记声明及摘要并验证一致，才开放资金互通。塔塔自动化构建使用声明与Cargo锁指定的CC58正式Release；运行中的WASM所含登记表只有在启用新版Runtime后才更新。<br><span class="whitepaper-en">The registration hash excludes descriptions, websites, and separately checked genesis identity, covering chain name, id, type, protocolId, country code, address prefix, token symbol, precision, and signature capabilities. Historical genesis may bootstrap finality tracking; funds interoperability requires matching proven post-activation declarations and registration hashes. Tata automation uses the formal CC58 release fixed by the manifest and Cargo lock. Registry data in running WASM updates only when a new Runtime is activated.</span>
* 最终性证明保存周期设置为 1 块，转发进程读取已最终确认的区块及可用证明，按协议验证结果推进。发送交易本身的最终确认与接收链的资产到账由各自回执记录。各国 Fork 的修改、构建、部署和验收统一参照仓库根目录[《公民链部署清单》](CitizenChainDeployment.md)。<br><span class="whitepaper-en">The finality-proof persistence interval is set to 1 block. The relay process reads finalized blocks and available proofs and advances according to protocol verification results. Finalization of the send and asset credit on the receiving chain are recorded by their respective receipts. National forks use the [CitizenChain Deployment Checklist](CitizenChainDeployment.md) at the repository root for customization, building, deployment, and acceptance checks.</span>

桌面跨链交易页以本地化国家链名称显示当前链，钱包选择与标题同排；转账收款地址沿用首页二维码扫描。兑换入口名为“跨链兑换”，支付与接收选择项均为货币。页面文案精简不改变原有跨链费率、币种、金额及签名校验。<br>The desktop Cross-chain Transactions page identifies the current chain with a localized country chain name and places wallet selection beside the heading. Recipient entry reuses Home account QR scanning. The exchange section is Cross-chain exchange, with payment and receipt currency selectors. Shorter interface wording does not change existing cross-chain fees, fee currency, amount handling or signing checks.

****
# 7.链上应用<br><span class="whitepaper-heading-en">7. OnApp</span>

<a id="71简介"></a>
## 7.1.简介<br><span class="whitepaper-heading-en">7.1. Overview</span>

* 链上应用面向个人、私权机构、清算银行和经营者。用户在节点「链上应用」页签点击模块图标，节点启动对应主机，待模块就绪后用设备默认浏览器打开工作台。需要常驻的业务模块可在节点设置中按模块选择默认启动。<br><span class="whitepaper-en">OnApp serves individuals, private institutions, clearing banks, and operators. Selecting a module in the node’s OnApp tab starts its host and opens its workspace in the default browser when ready. Operators can select individual modules for automatic startup in node settings.</span>

* 链上应用也展示独立客户端的下载入口。私权机构右侧依次为「途遇」「公民」「公民钱包」；「途遇」对应 `tuyutata/tuyulove`，仅提供 iOS 和 Android 选项。途遇司机端位于途遇工作端右侧。途遇使用绿色 `#008255`，工作端使用橙色 `#E64A19`，均配白色品牌标识；司机端使用琥珀色 `#F59E0B` 与白色方向盘。这些入口不启动节点业务主机，未正式发布的平台显示未发布提示。<br><span class="whitepaper-en">OnApp also displays download entry points for independent clients. Immediately after Private Institutions are TuyuLove, CitizenApp, and CitizenWallet. TuyuLove corresponds to `tuyutata/tuyulove` and offers only iOS and Android. TuyuDriver appears immediately after TuyuWork. TuyuLove uses green `#008255` and TuyuWork uses orange `#E64A19`, both with a white brand mark; TuyuDriver uses amber `#F59E0B` with a white steering wheel. These entries do not start node business hosts. Platforms without a production release show an unpublished notice.</span>

<a id="72框架"></a>
## 7.2.框架<br><span class="whitepaper-heading-en">7.2. Framework</span>

* 应用宿主随节点启停，节点在统一的 HTTPS 443 入口按固定域名转发到独立模块。局域网中的其他设备配置所在网络的域名解析后，也可在各自浏览器中使用相同网址。<br><span class="whitepaper-en">The application host follows the node lifecycle and routes fixed domain names to separate module processes through a shared HTTPS listener on port 443. Other devices on the local network can use the same addresses in their browsers after the network’s name resolution is configured.</span>
* 模块管理各自的工作台、业务接口和上游适配，复用节点的扫码登录、会话和权限基础能力。每个模块有自己的版本号，同一版本为四个桌面目标交付各自的运行包。节点从模块图标更新该模块，验证就绪后打开工作台。onpsql 统一管理本机 PostgreSQL 19.0，并按机构 CID 隔离业务库。主机和员工端以该机构的数据为准。<br><span class="whitepaper-en">Modules own their workspaces, business interfaces, and upstream integration, and use the node’s shared QR sign-in, session, and authorization facilities. Each module has its own version, with a native package for each of the four desktop targets. From the module icon, the node can update that module and open its workspace once it is ready. Onpsql manages local PostgreSQL 19.0 and isolates business databases by institution CID. Hosts and staff clients use the institution’s authoritative records.</span>

<a id="73清算银行"></a>
## 7.3.清算银行<br><span class="whitepaper-heading-en">7.3. Clearing Bank</span>

* 清算银行经营工作台（offbank）从节点的「链上应用」打开，可在设置中选择默认启动。工作台可独立更新。资金服务随节点程序更新，关闭工作台不会停止资金服务。<br><span class="whitepaper-en">Open the clearing bank workspace (offbank) from OnApp or enable automatic startup in settings. The workspace updates independently. The funds service updates with the node and continues running when the workspace closes.</span>
* 符合条件的股份公司及其非法人分支机构完成机构登记后，须另行登记清算银行。经营人员按岗位权限管理节点地址、费率和资金，注册资金与提款条件见6.5。<br><span class="whitepaper-en">Eligible joint-stock companies and their unincorporated branches register the bank separately after institutional registration. Staff manage node addresses, fee rates and funds according to their roles. Section 6.5 covers capital and withdrawal requirements.</span>
* 银行按机构 CID 隔离账本，按钱包账户记录余额、冻结和流水。经营人员核对充值、提现、销户及结算记录。商户收款进入其公民付账户，清算手续费由银行在清算账户核算。<br><span class="whitepaper-en">Each bank isolates its ledger by institutional CID and tracks balances, holds and entries by wallet. Staff reconcile deposits, withdrawals, closures and settlements. Merchants receive principal in Citizen Pay accounts. Banks account for clearing fees in their clearing accounts.</span>
* 工作台与对外资金服务使用独立的 HTTPS 入口。产品服务端可在授权范围内发起扣款请求，不能直接改写银行账本。支付授权与跨行结算见5.7.2。<br><span class="whitepaper-en">The workspace and public funds service use separate HTTPS endpoints. A product server may request authorized debits but cannot edit the bank ledger. Section 5.7.2 covers payment authority and interbank settlement.</span>

<a id="74个人应用"></a>
## 7.4.个人应用<br><span class="whitepaper-heading-en">7.4. Personal App</span>

* 个人应用支持绑定钱包登录、查看公民付固定账户收款码和到账记录。<br><span class="whitepaper-en">Sign in with a bound wallet to view the fixed Citizen Pay account QR code and receipts.</span>
* 个人出款须由本人当前绑定的三个钱包中的两个签署。<br><span class="whitepaper-en">Personal payouts require signatures from two of the owner’s three currently bound wallets.</span>

<a id="75私权机构"></a>
## 7.5.私权机构<br><span class="whitepaper-heading-en">7.5. Private Institutions</span>

* 私权机构模块提供本机构资料、账户、法定代表人、岗位、任职及治理工作台。以最终确认的机构归属和有效任职确定访问范围，授权绑定到所选机构 CID。注册局继续办理机构登记档案。<br><span class="whitepaper-en">The private-institution module provides its own workspace for organizational details, accounts, legal representatives, roles, assignments, and governance. Finalized entity ownership and active assignments determine access, and authorization is bound to the selected institution CID. Registries continue to administer registration records within their authority.</span>
* 机构公民付账户出款由有效账户管理员联署，执行规则见5.7.5。<br><span class="whitepaper-en">Active account administrators jointly authorize institutional Citizen Pay payouts under section 5.7.5.</span>
* 首次开业的机构可从模块登录页进入自主注册。注册流程核验法定代表人的有效 CID 和本人绑定钱包，以及至少两名系统管理员的有效 CID。法定代表人和系统管理员只读显示完整链上姓名，缺少完整姓名时姓、名同时留空。法定代表人可以兼任本机构任何岗位，包括系统管理员。交易最终确认后，页面带机构 CID 返回原模块登录页，链上有效的法定代表人或系统管理员即可首次登录。<br><span class="whitepaper-en">A new institution can start self-registration from the module sign-in page. Registration verifies the legal representative's valid CID and bound wallet and requires at least two distinct system administrators with valid CIDs. The name fields for the representative and administrators are read-only. A complete on-chain name is displayed as recorded. Otherwise both name fields are left blank. The legal representative may also hold any position in the institution, including system administrator. Once the transaction is finalized, the page returns to the originating sign-in page.</span>

<a id="76途遇餐饮"></a>
## 7.6.途遇餐饮<br><span class="whitepaper-heading-en">7.6. Tuyu Food</span>

* 途遇餐饮复用 Frappe 与 URY 工作台，支持菜单、桌台、订单、收银和店铺官网。顾客可扫码打开店铺的堂食或自提点餐页。员工可从主机或途遇工作端处理门店启用的订单类型，按岗位权限办理收银。<br><span class="whitepaper-en">Tuyu Food uses Frappe and URY workspaces for menus, tables, orders, checkout, and store websites. Customers can scan a store QR code to place dine-in or pickup orders. Staff use the host or the TuyuWork app to process enabled order types and check out within their role permissions.</span>

<a id="77途遇酒店"></a>
## 7.7.途遇酒店<br><span class="whitepaper-heading-en">7.7. Tuyu Hotel</span>

* 途遇酒店复用 Kamra，管理门店、房型、房价、房态、预订和账务。酒店员工通过途遇工作端办理预订、入住、退房和保洁。<br><span class="whitepaper-en">Tuyu Hotel uses Kamra to manage properties, room types, rates, room availability, bookings, and billing. Hotel staff use TuyuWork for reservations, check-in, check-out, and housekeeping.</span>

<a id="78途遇旅行"></a>
## 7.8.途遇旅行<br><span class="whitepaper-heading-en">7.8. Tuyu Activities</span>

* 途遇旅行复用 Voyant，供旅行社和活动经营者管理产品、团期、预订和旅客。员工可查询团期和订单，也可按权限确认或取消预订。需要审批的业务以主机记录的状态为准。<br><span class="whitepaper-en">Tuyu Activities uses Voyant for tour and activity operators to manage products, departures, bookings, and travelers. Staff can view departures and orders and confirm or cancel bookings within their permissions. Operations that require approval follow the state recorded by the host.</span>

<a id="79途遇票务"></a>
## 7.9.途遇票务<br><span class="whitepaper-heading-en">7.9. Tuyu Ticketing</span>

* 途遇票务复用 Hi.Events 管理活动、票种、订单和验票名单。员工可在途遇工作端搜索持票人、扫票确认入场，或按权限撤销验票。<br><span class="whitepaper-en">Tuyu Ticketing uses Hi.Events to manage events, ticket types, orders, and check-in lists. Staff can search for ticket holders, scan tickets for admission, or undo check-in when authorized.</span>

<a id="710途遇厂家"></a>
## 7.10.途遇厂家<br><span class="whitepaper-heading-en">7.10. Tuyu Factory</span>

* 途遇厂家复用 ERPNext，管理商品、仓库、库存及销售单据。员工可在途遇工作端查看业务记录，按权限保存销售订单或入库草稿，再由有权人员在主机提交。<br><span class="whitepaper-en">Tuyu Factory uses ERPNext to manage products, warehouses, stock, and sales documents. Staff can view records and save sales orders or receipts as drafts within their permissions. Authorized staff submit those documents in the host workspace.</span>

****
# 8.链上中国<br><span class="whitepaper-heading-en">8. OnState</span>

<a id="81简介"></a>
## 8.1.简介<br><span class="whitepaper-heading-en">8.1. Overview</span>

* 链上中国（OnState）是公民链节点内置的机构业务平台，目前已接入注册局、立法院、司法院、公民付、总统府、国家储委会、省储委会和省储行，未来可按业务需要接入更多模块，统一使用平台登录与权限管理。在节点桌面端的「链上中国」页签点击模块入口，节点启动该业务模块并打开系统默认浏览器，通过钱包扫码登录，按机构身份和岗位权限进入对应工作台。<br><span class="whitepaper-en">OnState is an institutional business platform embedded in the CitizenChain node. Its modules include the Registry, Legislative Yuan, Judicial Yuan, CitizenPay, Presidential Office, National Reserve Committee, Provincial Reserve Committees, and Provincial Reserve Banks. More modules can be integrated as business needs evolve, sharing the platform’s login and permission management. Selecting a module on the desktop’s OnState tab starts that module and opens the system’s default browser. Users sign in by scanning with their wallet and enter the workspace permitted by their institution and roles.</span>

* 注册局虚假认证公民或虚假登记机构的，事发时任职于该局的法定代表人和注册局专员按责任规则永久不得再加入任何链上中国注册局或担任其公职。这项处分尚未由 Runtime 按事发时任职名册自动执行。<br><span class="whitepaper-en">If a registry fraudulently certifies a citizen or registers an institution, its legal representative and registry commissioners in office at the time are permanently barred from joining or holding office in any OnState registry under the accountability policy. Automatic enforcement against the historical appointment roster has yet to be implemented in the Runtime.</span>

<a id="82框架"></a>
## 8.2.框架<br><span class="whitepaper-heading-en">8.2. Framework</span>

* 链上中国采用统一平台框架和模块化业务设计。平台统一提供 HTTPS 服务、钱包扫码登录、权限校验、链上查询、交易签名流程、本地数据存储和审计日志，各业务模块负责自己的业务页面和业务规则。<br><span class="whitepaper-en">OnState uses a shared platform framework with modular business components. The platform provides HTTPS services, wallet QR-code sign-in, authorization checks, on-chain queries, transaction-signing flows, local data storage, and audit logs. Each business module provides its own interfaces and business rules.</span>
* 注册局、立法院、司法院和公民付分别运行各自的业务进程。每个业务模块可独立编译、发布和更新。更新时核对模块接口及权限，只切换目标业务进程。基础宿主和公民付随节点启停。基础宿主更新后恢复此前正在运行的子模块。<br><span class="whitepaper-en">Registry, legislation, judicial, and Citizen Pay each run in a separate business process. Each business module can be built, released, and updated independently. An update verifies the module interface and permissions before replacing the target process. The platform host and Citizen Pay follow the node lifecycle. After a host update, the host restores the modules that were running before the update.</span>
* 业务权限由机构 CID、岗位码、有效任职和签名账户共同确定。平台不托管钱包私钥；涉及链上变更的操作，由钱包签名后提交，执行结果以公民协议（Runtime）的链上状态为准。<br><span class="whitepaper-en">Business permissions are determined jointly by the institution CID, role code, active assignment, and signing account. The platform does not hold wallet private keys. Operations that change on-chain state require wallet signatures, and their execution results are determined by the Runtime’s on-chain state.</span>
* 人员身份与签名钱包的对应关系以 identity 为准，机构岗位、任职及业务权限以 publicentity 或 privateentity 为准。平台据此组织登录和业务入口。<br><span class="whitepaper-en">identity is the source of truth for the relationship between personnel identities and signing wallets. publicentity or privateentity is the source of truth for institutional roles, assignments, and business permissions. The platform uses these records for login and business entry points.</span>

<a id="83注册局"></a>
## 8.3.注册局<br><span class="whitepaper-heading-en">8.3. registry</span>

* 联邦注册局在全国按登记归属办理本局业务。市注册局办理本市行政区内且登记归属本局的机构业务。普通业务可由本局有效任职的专员、法定代表人或系统管理员办理。所有市注册局均登记归属联邦注册局。地址目录由注册局平台按辖区维护。<br><span class="whitepaper-en">The Federal Registry Bureau handles its own registrations nationwide. A City Registry serves institutions located in its city and registered with it. Ordinary operations may be handled by an active commissioner, legal representative, or system administrator of the responsible registry. All City Registries are registered with the Federal Registry Bureau. The registry platform maintains address directories by jurisdiction.</span>
* 首次机构登记由经办注册局一名有效任职的专员、法定代表人或系统管理员签署。机构资料、登记归属、首任人员和系统派生的固定账户在同一事务写入，机构归属经办注册局。对已登记机构的法定代表人、系统管理员、账户管理员办理任免，由归属注册局一名在任专员和本局另一名有效系统管理员双签，或由本局三名不同的在任专员三签。签署人按人员 CID 去重。<br><span class="whitepaper-en">One active commissioner, legal representative, or system administrator of the registering registry signs the initial institutional registration. The same transaction records the institution's details, its affiliation with that registry, initial appointments, and system-derived fixed accounts. Appointments and removals of a registered institution's legal representative, system administrators, and account administrators require signatures from one active commissioner and a different active system administrator of the responsible registry, or from three distinct active commissioners of that registry. Signers are counted by distinct person CIDs.</span>
* 完整实名档案保存在注册局本地，链上仅保存投票、参选及身份核验所需的必要字段。首次投票身份登记或首次直接参选身份登记按公民发行规则获得一次奖励；市注册局主账户达标前冻结支出，达标后自动解除限制。<br><span class="whitepaper-en">Complete real-name records remain in the Registry’s local storage. Only the fields required for voting, candidacy, and identity verification are recorded on chain. First voting-identity registration or first-time direct candidate registration receives one reward under the citizenissue rules. A City Registry’s main account is restricted from spending until its registration target is reached, after which the restriction is automatically lifted.</span>
* 市注册局按全国达标顺序确定累计登记人数门槛：第1～100个为至少1,001人，第101～1,000个为至少10,001人，第1,001个起为至少100,001人。人数只统计该市注册局成功完成首次链上投票或参选身份登记的公民，本地建档、占号及后续更新或升级不重复计数。链上记录达标后，其主账户解除支出限制；尚未达标的主账户余额计入全链临时冻结金额。<br><span class="whitepaper-en">A City Registry’s cumulative registration threshold depends on its national qualification order: at least 1,001 citizens for ranks 1–100, at least 10,001 for ranks 101–1,000, and at least 100,001 from rank 1,001 onward. Only citizens whose first on-chain voting- or candidate-identity registration succeeds through that City Registry are counted. Local records, CID occupancy, and later updates or upgrades do not add to the count. Once qualification is recorded on chain, its main-account spending restriction is lifted. Main-account balances of unqualified City Registries count toward the chain-wide temporarily frozen amount.</span>

<a id="84立法院"></a>
## 8.4.立法院<br><span class="whitepaper-heading-en">8.4. legislation</span>

* 立法院模块提供法律文库、立法提案、提案详情和表决情况展示，并按机构及岗位权限开放法律提案发起和代表表决功能。<br><span class="whitepaper-en">The legislation module provides a legal library, legislative proposals, proposal details, and voting information. Proposal creation and representative voting are available according to institutional and role permissions.</span>
* 法律版本和有效状态以链上记录为准；立法阶段推进、计票及通过或否决判定由公民协议中的立法投票模块执行。<br><span class="whitepaper-en">Law versions and validity are determined by on-chain records. Legislative stages, vote tallying, and approval or rejection are handled by the Runtime’s legislatevote module.</span>

<a id="85司法院"></a>
## 8.5.司法院<br><span class="whitepaper-heading-en">8.5. judicial</span>

* 司法院模块为司法院有权岗位任职人员提供本机构工作台，展示机构资料、岗位、任职人员及账户信息，并按岗位权限组织司法业务入口；国家司法院岗位包括首席大法官、次席大法官、大法官和护宪大法官。<br><span class="whitepaper-en">The judicial module provides institutional workspaces for authorized judicial role holders, displaying institutional information, roles, assigned personnel, and accounts, with business entry points governed by role permissions. National Judicial Yuan roles include Chief Justice, Deputy Chief Justice, Justice, and Constitution Guard Justice.</span>

<a id="86公民付"></a>
## 8.6.公民付<br><span class="whitepaper-heading-en">8.6. citizenpay</span>

* 公民付支持个人和机构查看固定账户收款码、到账记录及按权限出款。<br><span class="whitepaper-en">Citizen Pay supports fixed account QR codes, receipts and authorized payouts for individuals and institutions.</span>
* 普通转账只改变余额。工作台根据最终确认的单笔付款或清算到账凭据记录收款，不解析银行批次。管理员提款不计作商户收款。<br><span class="whitepaper-en">Ordinary transfers affect only the balance. The workspace records finalized single payments and merchant settlement credits without parsing bank batches. Administrator withdrawals do not count as merchant receipts.</span>
* 机构公民付出款由本机构有效账户管理员逐笔发起和签署，达到链上门槛后由 Runtime 结算。链上中国制备待签交易，提交已签交易，并查询状态、展示回执。<br><span class="whitepaper-en">An institution’s active account administrators initiate and sign each institutional Citizen Pay payout. The Runtime settles the payout once its on-chain quorum is met. OnState prepares transactions for signature, submits signed transactions, queries their status, and displays receipts.</span>

****
# 9. 生态应用<br><span class="whitepaper-heading-en">9. Ecosystem Applications</span>

<a id="91公民"></a>
## 9.1.公民<br><span class="whitepaper-heading-en">9.1. CitizenApp</span>

* 公民（CitizenApp）是公民链轻节点软件，iOS、Android端；公民承担热钱包、链上状态查询、交易提交、公民身份确认、投票交互、治理交互、去中心化通信和清算支付入口职责。<br><span class="whitepaper-en">CitizenApp is CitizenChain light-node software for iOS and Android. It serves as the entry point for the hot wallet, on-chain state queries, transaction submission, citizen identity confirmation, voting interaction, governance interaction, decentralized communication, and clearing payments.</span>
* CitizenApp 的产品边界只包含 iOS、Android 移动端和移动端所需的本地实现；Cloudflare Worker、数据库、对象存储、队列和服务端发布流程不属于 CitizenApp 产品目录。<br><span class="whitepaper-en">The CitizenApp product boundary contains only the iOS and Android mobile clients and their required local implementation. Cloudflare Workers, databases, object storage, queues, and server deployment workflows are not part of the CitizenApp product directory.</span>
* 用户可在零钱包选择清算银行，分别办理开户、充值、提现和销户，也可签署单笔付款、持续授权及撤销。产品自行管理订阅条件和扣款时间，资金路径见5.7.2。<br><span class="whitepaper-en">Users choose a clearing bank in their spending wallet to open, fund, withdraw from or close an account. They can sign a payment, grant a standing authorization or revoke it. Each product manages its subscription terms and billing schedule. Section 5.7.2 describes the funds flow.</span>
* 公民的热钱包负责联网广播、余额查询、银行账户管理、扫码支付和投票交互；任何涉及资产、公民身份确认、投票或治理的敏感动作，均必须经过账户签名授权。钱包私钥不得交给注册局、Cloudflare 边缘服务、清算行、网站前端或任何链下服务。<br><span class="whitepaper-en">The CitizenApp hot wallet is responsible for networked broadcasting, balance queries, bank account management, QR-code payment, and voting interaction. Any sensitive action involving assets, citizen identity confirmation, voting, or governance must be authorized by an account signature. Wallet private keys must never be handed to registries, Cloudflare edge services, clearing banks, web frontends, or any off-chain service.</span>
* 公民提供隐私优先的即时通信能力；永久 `cid_number` 是聊天、会话、设备池和投递的唯一身份键，CID 当前 finalized 绑定的 `account_id` 只负责签名鉴权与付款。消息使用 OpenMLS 端到端加密，消息、会话和联系人本地记录保存在用户设备的系统保护私有目录；通讯录另有经设备认证的R2备份，备份记录包括联系人公民号、用户备注和R2对象更新时间，不保存账户地址、聊天正文或钱包私钥；不超过 100MB 的附件通过 WebRTC DataChannel 设备直连，超过 100MB 的薪火会员附件才允许以客户端加密密文进入 R2 瞬时中转，并在领取确认或 24 小时后删除。Cloudflare 不取得聊天和附件的解密密钥或正文，聊天链路提供瞬时密文信封/信令转发、无内容推送、一次性 KeyPackage 和上述限时附件密文中转；通讯录CID及备注则作为可读元数据单独存储在R2，按属主认证限制访问。<br><span class="whitepaper-en">CitizenApp provides privacy-first instant messaging. The permanent `cid_number` is the sole identity key for chats, conversations, device pools, and delivery; the CID's currently finalized `account_id` is used only for signature authorization and payment. Messages use OpenMLS end-to-end encryption, and local message, conversation, and contact records are stored in system-protected private directories on user devices. A separate device-authenticated R2 contact backup contains contact CIDs, user remarks, and R2 object update times, but no account addresses, chat bodies, or wallet private keys. Attachments up to 100 MB travel directly between devices over WebRTC DataChannel; only Spark-plan attachments above 100 MB may enter R2 as client-encrypted transient relay ciphertext and are deleted after acknowledgment or 24 hours. Cloudflare does not obtain chat or attachment decryption keys or plaintext. The chat path provides transient ciphertext-envelope and signaling relay, content-free notifications, one-time KeyPackages, and the time-limited encrypted attachment relay described above. Contact CIDs and remarks are stored separately in R2 as readable metadata, with access restricted by owner authentication.</span>
* 钱包账户与MLS身份职责分离。公民 App 用户按完整 CID、登记链 ID 和创世哈希定位。设备首次登记或重新授权，由当前钱包对该设备的 MLS 公钥及服务端短期一次性挑战签署 0x1C 授权。日常会话和应用请求由同一 MLS 设备签署，依据服务端用户、设备与会话状态完成鉴权。聊天和附件使用MLS加密。通讯录备份以设备MLS身份认证，本地私有记录保存在系统保护目录。新设备须由有效MLS成员通过KeyPackage、Welcome和Commit加入；MLS历史状态全部丢失时，钱包签名不能恢复旧密文。接收设备不可达时，发送端保留本地待发送记录并按现有唤醒与重试规则处理。<br><span class="whitepaper-en">Wallet accounts and MLS identities have separate responsibilities. Each local device for a CID reuses one persistent MLS identity. Initial registration is authorized by the currently finalized wallet account signing that MLS public key under 0x1C; ordinary session and request authentication reuse the same MLS identity for bounded application proofs. Chats and attachments use MLS encryption. Contact backups authenticate with the device MLS identity, and private local records remain in system-protected directories. A new device joins through an authorized MLS member using KeyPackage, Welcome, and Commit. If all historical MLS state is lost, a wallet signature cannot recover old ciphertext. When a recipient is unavailable, the sender retains local pending records and follows the existing wake-up and retry rules.</span>
* 公民的安全和隐私边界为：注册局在本市自治节点保存完整实名档案，对外只提供可验证身份、资格、行政区代码和钱包绑定关系等凭证，链上只接收账户地址、签名、凭证、哈希和必要状态，不接收完整实名档案或明文通信内容。<br><span class="whitepaper-en">The security and privacy boundary of CitizenApp is as follows: the Registry stores complete real-name records on each city's self-governing node and externally provides only credentials such as verifiable identities, eligibility, administrative-region codes, and wallet-binding relationships; the chain accepts only account addresses, signatures, credentials, hashes, and necessary states, and shall not receive complete real-name records or plaintext communication content.</span>

<a id="92公民钱包"></a>
## 9.2.公民钱包<br><span class="whitepaper-heading-en">9.2. CitizenWallet</span>

* 公民钱包（CitizenWallet）是公民链离线冷钱包，iOS、Android端；公民钱包只负责账户创建、账户导入、助记词和私钥本地保存、离线签名、扫码识别签名请求和输出签名结果，不承担轻节点、链上查询、交易广播、治理浏览、即时通信、银行账户管理或投票交互职责。<br><span class="whitepaper-en">CitizenWallet is the offline cold wallet of CitizenChain for iOS and Android. It is responsible only for account creation, account import, local storage of mnemonics and private keys, offline signing, QR-code signing-request recognition, and signing-result output. It does not act as a light node and does not perform on-chain queries, transaction broadcasting, governance browsing, instant messaging, bank account management, or voting interaction.</span>
* 公民钱包的二维码签名请求必须展示可被用户理解的账户、收款方、金额、治理动作、登录动作或公民身份确认动作等语义；不得诱导用户签署无法解释的黑盒载荷。签名结果只证明账户私钥对特定载荷授权，不表示公民钱包接管链上执行、资格判断或链下清算流程。<br><span class="whitepaper-en">A CitizenWallet QR-code signing request must display user-understandable semantics such as the account, recipient, amount, governance action, login action, or citizen identity confirmation action. It must not induce the user to sign an opaque payload that cannot be explained. The signing result proves only that the account private key authorized a specific payload; it does not mean that CitizenWallet takes over on-chain execution, eligibility determination, or off-chain clearing flows.</span>
* 公民钱包的账户签名遵循公民链的阶段规则：创世期支持经典签名与量子签名，运行期原生账户交易采用量子签名。两类账户按各自规则确定账户标识，阶段切换不会自动转换账户或迁移余额。钱包负责离线签名，链上协议负责验签、业务权限判断和交易执行。<br><span class="whitepaper-en">CitizenWallet follows CitizenChain's phase-dependent account-signature rules: the genesis phase supports classical and post-quantum signatures, while native account transactions in the operation phase use post-quantum signatures. Each account type determines its identifier under its own derivation rules; a phase transition does not automatically convert accounts or migrate balances. The wallet performs offline signing, while the on-chain protocol verifies signatures, checks business permissions, and executes transactions.</span>

<a id="93公民服务端"></a>
## 9.3.公民服务端<br><span class="whitepaper-heading-en">9.3. CitizenServe</span>

* 公民服务端（CitizenServe）是与 CitizenApp 移动端完全分离的 Cloudflare 云服务产品，独立保存于 `citizenserve` 产品目录，负责瞬时密文信封与信令转发、无内容推送、受限附件中转、公开媒体、会员投影、链事件投影和其他明确登记的链下能力。<br><span class="whitepaper-en">CitizenServe is a Cloudflare cloud-service product fully separated from the CitizenApp mobile clients. It is maintained in the independent `citizenserve` product directory and provides transient ciphertext-envelope and signaling relay, content-free notifications, restricted attachment relay, public media, membership projections, chain-event projections, and other explicitly registered off-chain capabilities.</span>
* CitizenServe 转发聊天密文。经设备认证的通讯录备份在R2以属主CID和联系人CID定位对象，保存用户备注，并以R2对象更新时间返回 updated_at；不保存账户地址。钱包私钥、签名和链上授权仍由移动端及链上协议各自处理。CitizenApp 是服务调用方，CitizenServe 是独立服务提供方，两者通过公开且受测试的接口契约协作。<br><span class="whitepaper-en">CitizenServe relays encrypted chat. Device-authenticated contact backups identify R2 objects by owner CID and contact CID, store the user remark, and return the R2 object update time as updated_at; they do not store account addresses. Wallet key custody, signing, and on-chain authorization remain with their respective clients and protocols. CitizenApp is a service client and CitizenServe is an independent service provider; they cooperate through public, tested interface contracts.</span>
* 公民服务端通过注册门禁（logingate）核验链上身份、账户绑定、设备、会话及请求签名，防止冒用和重复请求；通过会员门禁（membergate）按会员资格、有效期及资源额度控制业务访问，未通过核验的受保护请求不予放行。<br><span class="whitepaper-en">CitizenServe uses logingate to verify on-chain identities, account bindings, devices, sessions, and request signatures, preventing impersonation and replay. It uses membergate to control service access according to membership eligibility, validity, and resource quotas. Protected requests are denied when verification fails.</span>

<a id="94公民软件包"></a>
## 9.4.公民软件包<br><span class="whitepaper-heading-en">9.4. CitizenSDK</span>

* 公民软件包（CitizenSDK）是公民链应用的公共开发组件，提供钱包创建与导入、助记词校验、账户派生与管理、地址编码和签名功能；热账户在本机授权签名，冷账户通过二维码交由公民钱包离线签名。账户派生与签名遵循公民链阶段规则：创世期支持经典与量子两种账户签名，运行期原生交易采用 ML-DSA-65 量子签名。<br><span class="whitepaper-en">CitizenSDK is a shared development component for CitizenChain applications. It supports wallet creation and import, mnemonic validation, account derivation and management, address encoding, and signing. Hot accounts sign locally; cold accounts obtain offline signatures from CitizenWallet through QR codes. Account derivation and signing follow CitizenChain's phase rules: both classical and post-quantum account signatures are supported during the genesis phase, while native transactions in the operation phase use ML-DSA-65 signatures.</span>
* CitizenSDK内置轻客户端，提供区块同步、账户余额、链上状态查询、交易构造、提交、执行结果确认及交易记录；交易已广播或已被区块收录，不等于执行成功。<br><span class="whitepaper-en">CitizenSDK includes a light client for block synchronization, balances, on-chain queries, transaction construction, submission, execution-result verification, and history. Broadcasting or block inclusion alone does not mean successful execution.</span>
* CitizenSDK提供二维码生成、图像识别和摄像头扫码能力，用于地址、登录、身份确认、转账和治理签名；采用统一Rust核心，提供公开C接口及Flutter接入，应用负责业务界面，公民协议负责链上规则与最终执行。<br><span class="whitepaper-en">CitizenSDK provides QR-code generation, image recognition, and camera scanning for addresses, login, identity confirmation, transfers, and governance signing. Its shared Rust core exposes public C interfaces and Flutter integration. Applications provide business interfaces; the Runtime governs on-chain rules and final execution.</span>

<a id="95途遇"></a>
## 9.5.途遇<br><span class="whitepaper-heading-en">9.5. TuyuLove</span>

* 途遇是 `tuyutata` 组织的独立产品，仓库为 `tuyutata/tuyulove`，与公民链分别维护源码及产品流程。应用仅支持 iOS 和 Android，面向顾客提供商家与服务发现、实时查询、预订入口、聊天和游记。商品价格、库存和履约状态由提供服务的商家确认。<br><span class="whitepaper-en">TuyuLove is an independent product of the `tuyutata` organization, maintained in `tuyutata/tuyulove` with source code and product workflows separate from CitizenChain. It supports only iOS and Android and provides customers with merchant and service discovery, availability queries, booking, chat, and travel journals. The merchant providing a service confirms pricing, inventory, and fulfillment status.</span>

<a id="96途遇工作端"></a>
## 9.6.途遇工作端<br><span class="whitepaper-heading-en">9.6. TuyuWork</span>

* 途遇工作端是独立产品，仓库为 `tuyutata/tuyuwork`，不属于公民链内部模块。它是餐饮、酒店、活动、票务和厂家的共用 Flutter 工作客户端，支持 iOS、Android、macOS 和 Windows，以唯一工作端产品身份交付。员工使用公民软件包完成设备签名，凭主机签发的配对码及本人的业务账号连接相应机构和模块。模块岗位决定可办理的业务，业务记录归机构主机。<br><span class="whitepaper-en">TuyuWork is an independent product in `tuyutata/tuyuwork`, separate from CitizenChain modules. It is the shared Flutter work client for food, hotel, activities, ticketing, and factory modules on iOS, Android, macOS, and Windows, delivered under one work-client product identity. Staff use CitizenSDK to sign from their device and connect to the institution and module with a host-issued pairing code and their own business account. Module roles determine available operations, and business records remain with the institution’s host.</span>

<a id="97途遇司机端"></a>
## 9.7.途遇司机端<br><span class="whitepaper-heading-en">9.7. TuyuDriver</span>

* 途遇司机端是 `tuyutata/tuyudriver` 独立产品，仅支持 iOS 和 Android。当前已建立独立 Flutter 工程、链上应用入口和控制台真实工程检查任务；履约配送业务仍处于规划阶段。商家接单后，由商家派发适用的外卖订单，司机接收配送任务并回传进度。商家主机保存订单和派送处理结果。该流程待与链上应用和途遇服务端联验。<br><span class="whitepaper-en">TuyuDriver is an independent product in `tuyutata/tuyudriver` supporting only iOS and Android. Its independent Flutter project, OnApp entry point, and executable console project-check tasks are in place; delivery business functionality remains planned. After accepting an order, the merchant dispatches applicable deliveries. Drivers receive assignments and report delivery progress. The merchant host keeps the order and dispatch outcome. Integration with OnApp and Tuyu Serve is pending verification.</span>

<a id="98途遇服务端"></a>
## 9.8.途遇服务端<br><span class="whitepaper-heading-en">9.8. Tuyu Serve</span>

* 途遇服务端提供途遇账户、公开商家及商品发现、游记和软件下载。公开目录承载经允许公开的摘要，价格、库存、订单与履约以商家主机记录为准。<br><span class="whitepaper-en">Tuyu Serve provides TuyuLove accounts, public merchant and product discovery, travel journals, and software downloads. Its catalog contains approved public summaries. The merchant host remains authoritative for pricing, stock, orders, and fulfillment.</span>
* 链上应用的订单桥接规划由途遇服务端接入商家公开商品，把顾客订单送到对应商家主机并返回受理结果。配送单由商家在接单后派给可用司机。当前餐饮门店的直连扫码点餐由餐饮主机提供。<br><span class="whitepaper-en">The planned OnApp order integration will use Tuyu Serve to surface merchant products, send customer orders to the corresponding host, and return the acceptance result. Merchants assign delivery orders to available drivers after acceptance. Direct store QR ordering is currently served by the Tuyu Food host.</span>
