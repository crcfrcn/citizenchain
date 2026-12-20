# CC58<br>公民链国家与地址编号登记库<br>CitizenChain Country and Address Prefix Registry

CC58 由 crcfrcn 维护，为各国独立部署的公民链提供统一的国家登记与地址编号资料，供全节点、CitizenSDK、公民 App 和公民钱包使用。

CC58 is maintained by crcfrcn. It provides consistent country registrations and address prefixes for independently deployed national CitizenChain networks, serving full nodes, CitizenSDK, CitizenApp and CitizenWallet.

## 1. 国家登记<br>Country Registry

[cc58.json](cc58.json) 是国家登记的唯一根源，共有195条国家记录，每国一条。记录包含简介、链名称与标识、国家代码、本国语言及中英文的全称和简称、地址编号、原生币种参数、创世哈希、签名算法与官网。简介 `description` 位于每条记录首项。

[cc58.json](cc58.json) is the single root source for country registrations, containing 195 entries, one per country. Each entry includes a description, chain name and identifiers, country code, full and short names in the native language, Chinese and English, address prefix, native token parameters, genesis hash, signature algorithms, website and public RPC. The `description` field comes first in every entry.

国家链名称统一为 `CitizenChainXX`，链ID为 `citizenchain-xx`，`protocolId` 必须等于链ID；XX/xx是国家代码的大写／小写。所有国家使用同一规则，软件显示名独立保持“公民链”。已有ID唯一性同时保证协议ID唯一，不维护第二套国家名单。

National chain names use `CitizenChainXX`, IDs use `citizenchain-xx`, and `protocolId` must equal the ID, using uppercase/lowercase country codes. One rule applies to every country, independently of the software display name 公民链. Existing ID uniqueness also guarantees protocol-ID uniqueness without another country list.

每个国家在公民链仓库中只保留一份完整链规 JSON，创世二进制直接包含在该文件内。全节点、轻节点与手机软件共用这份完整文件；登记表与链规的共有字段保持相同名称、层级、顺序和值。各国静态机构设计与名称归本国常量库；动态机构名称归链上登记，均使用六个标准名称字段。

Each country has one complete chain specification JSON in the CitizenChain repository, with the genesis binary embedded in that file. Full nodes, light nodes and mobile software share this complete file. Fields shared by the registry and chain specification have identical names, nesting, order and values. Each country's constants library owns its static institution designs and names; dynamic institution names are registered on chain. Both use the six standard name fields.

中国公民链地址编号固定为 **2027**，原生币为 **GMB**，账本精度为 **2**。其它国家编号从 **1—2026** 依次分配，**0 禁用**，已注销编号永久占位。尚未确定的币种参数和创世哈希保留为 `null`。

China's CitizenChain address prefix is permanently **2027**, with **GMB** as its native token and **2** ledger decimal places. Other countries receive consecutive prefixes from **1–2026**. Prefix **0 is forbidden**, and retired prefixes remain permanently occupied. Undetermined token parameters and genesis hashes remain `null`.

`properties.rpcUrl` 紧接 `website`，表示国家链公开的HTTPS RPC地址；尚未部署或未提供地址时为 `null`，不得猜测或使用示例服务代替。中国登记为 `https://nrcrpc.crcfrcn.com/`。此字段提供连接信息，不证明服务可达或链身份；实际接入仍须核对块0哈希。

`properties.rpcUrl` follows `website` and holds the national chain’s public HTTPS RPC URL. Use `null` until deployed or an endpoint is provided; never invent or substitute example services. China registers `https://nrcrpc.crcfrcn.com/`. The field supplies connection information, not proof of reachability or chain identity; actual admission still checks block 0.

## 2. 使用入口<br>Usage

Rust 包名为 `cc58`。`REGISTRY` 提供完整登记，`Cc58AddressFormat` 表示地址前缀，`Cc58AddressFormatRegistry::entry()` 查询相应国家记录。启用 `serde` 特性后，公开记录可按登记表的字段名称、层级与顺序序列化。

The Rust crate is named `cc58`. `REGISTRY` exposes complete registrations, `Cc58AddressFormat` represents an address prefix, and `Cc58AddressFormatRegistry::entry()` retrieves the corresponding country entry. With the `serde` feature enabled, public entries serialize using the registry's field names, nesting and order.

```rust
let china = cc58::Cc58AddressFormatRegistry::CitizenchainCnAccount.entry();
assert_eq!(china.properties.country_code, "CN");
assert_eq!(china.properties.country_name.short_name_zh, "中华联邦");
assert_eq!(china.properties.cc58_format, 2027);
```

其他语言可直接读取 [cc58.json](cc58.json) 的 `registry` 数组。公民钱包随公民链链规记录同一份登记表的来源和哈希。

Other languages can read the `registry` array directly from [cc58.json](cc58.json). CitizenWallet records the provenance and hash of this registry alongside the CitizenChain specifications.

## 3. 工作区验证<br>Workspace Validation

在公民链根目录执行以下命令。公民链的产品流程从工作区锁定并构建该包。其他 Rust 产品通过公民链提交和各自的锁文件固定依赖版本。

Run the following commands from the CitizenChain root. CitizenChain product workflows build the crate using the workspace lockfile. Other Rust products pin the dependency through a CitizenChain commit and their own lockfiles.

```sh
cargo --config config.toml test --locked -p cc58 --all-features
cargo --config config.toml check --locked -p cc58 --no-default-features
```

## 4. 来源与许可<br>Origin and License

本项目源自 Parity Technologies 的地址注册库，源提交为 `57344a5258f1abff8fdb4689e91ff594ca54f02d`，保留原有版权声明，遵循 [Apache-2.0 许可证](LICENSE)。

This project derives from Parity Technologies' address registry at commit `57344a5258f1abff8fdb4689e91ff594ca54f02d`. Original copyright notices are retained. The project is licensed under [Apache-2.0](LICENSE).
