<!-- readme-language-menu:start -->
<div align="right">
<p>
<img src="../../readme/language.svg" width="18" height="18" alt="Language"> <a href="../../../README.md" lang="zh-CN" hreflang="zh-CN">简体中文</a> · <a href="../zh-TW/README.md" lang="zh-TW" hreflang="zh-TW">繁體中文</a> · <a href="../en/README.md" lang="en" hreflang="en"><strong>English ✓</strong></a> · <a href="../de/README.md" lang="de" hreflang="de">Deutsch</a> · <a href="../fr/README.md" lang="fr" hreflang="fr">Français</a> · <a href="../ja/README.md" lang="ja" hreflang="ja">日本語</a> · <a href="../ko/README.md" lang="ko" hreflang="ko">한국어</a> · <a href="../hi/README.md" lang="hi" hreflang="hi">हिन्दी</a> · <a href="../th/README.md" lang="th" hreflang="th">ไทย</a> · <a href="../id/README.md" lang="id" hreflang="id">Bahasa Indonesia</a> · <a href="../ar/README.md" lang="ar" hreflang="ar">العربية</a> · <a href="../es/README.md" lang="es" hreflang="es">Español</a> · <a href="../it/README.md" lang="it" hreflang="it">Italiano</a> · <a href="../pt/README.md" lang="pt" hreflang="pt">Português</a> · <a href="../ru/README.md" lang="ru" hreflang="ru">Русский</a> · <a href="../tr/README.md" lang="tr" hreflang="tr">Türkçe</a> · <a href="../vi/README.md" lang="vi" hreflang="vi">Tiếng Việt</a>
</p>
</div>
<!-- readme-language-menu:end -->

<p align="center">
  <img src="../../../assets/readme/citizenchain.png" width="104" alt="CitizenChain logo">
</p>

# CitizenChain

**citizens participate in governance, rules are implemented by protocols, and verifiable asset interoperability is achieved between independent national chains.**

CitizenChain is an open source sovereign blockchain project for citizenship, digital currency and public governance. It writes personal and institutional identities, job permissions, proposal voting, asset issuance and transaction rules into the on-chain protocol, and provides actual processing entrances through nodes and institutional workbench.

Based on the concept of "citizens build the country and citizens govern the country", the China Chain white paper proposes the goal of building a free and democratic Federal Republic of the Chinese Nation. Countries can independently fork, maintain and publish their own CitizenChain, set administrative areas, institutions, voting, currency and fee rules according to their own national systems, and connect other national chains through compatible protocols.

[Get started](#start) · [Deploy a node](#deploy) · [Create your own country CitizenChain](#national) · [Technical architecture](#architecture) · [Document navigation](#docs)

> This README introduces the source code capabilities of the current repository. The actual available services depend on the installation package, running Runtime, supporting wallet version and on-chain activation status. The release of node software and the upgrade of on-chain protocols are carried out separately.

![OnState submits business operations through the node, which handles networking and verification; Runtime executes chain rules. Mobile apps, offline wallets and the SDK have separate responsibilities](architecture.svg)

## Start with your purpose

| what do you want to do | where to start |
|---|---|
| Use your wallet, transfer, check assets and trade | [Download a node and get started](#start); for the mobile terminal, see also [CitizenApp](https://github.com/crcfrcn/citizenapp) |
| Participate in network synchronization, saving history or mining | [Run a node](#deploy) |
| Handle registration, organization, position or proposal business | [Open OnState](#onstate) |
| Issuing and deploying the country’s CitizenChain | [National chain deployment](#national) |
| Understand the philosophy, monetary system and governance rules | [Read the whitepaper](../../../CitizenChainWhitepaper.md) |
| Develop nodes, on-chain modules or institutional business | [Architecture and source layout](#architecture) |

## What does CitizenChain want to achieve?

| target | How to achieve |
|---|---|
| Give citizens a verifiable on-chain identity | Use CID to identify people and institutions and maintain the binding relationship between identity qualifications and signature accounts. |
| Let public decisions be carried out according to open rules | The shared voting engine handles proposals, qualifications, population snapshots, vote counting and stage advancement, and the business module executes matters after passing |
| Let the organization have clear authorization boundaries | Determine the authority based on the institution, position, valid position and current signature account, and manage multiple signatures of public institutions, private institutions and individuals respectively. |
| Make currency issuance and funding operations verifiable | Runtime executes issuance, destruction, fees, reserves and transfer rules, and users query the results on the chain |
| Retain the independence of each country and achieve asset interoperability | Each country has independent ledgers and independent governance, and cross-chain asset messages are verified through CC58 registration, finality certification and status certification. |
| Protect identity information and account private keys | The registration bureau keeps complete real-name files and records necessary identity status on the chain; the private key is managed by the corresponding signature device |

The native currency of China CitizenChain is **GMB**, displayed in yuan and calculated in fen (1/100 yuan). Genesis, citizen, full-node, provincial reserve bank and resolution-based issuance are governed by their respective protocol rules. See the [Whitepaper](../../../CitizenChainWhitepaper.md) for monetary policy, issuance details and governance thresholds. Other national chains set their own currencies and institutions under their national rules.

Each national CitizenChain issues only its own native currency through its native issuance mechanisms; user-defined token issuance is not provided. Foreign-currency representations and LP shares remain protocol accounting. Issuance of the national currency on external chains and restrictions on contract-based token issuance will be designed separately.

<a id="start"></a>

## Get started: download, sync, select business

### 1. Install the node package that matches your device

Open the [Official releases](https://github.com/crcfrcn/citizenchain/releases) and select the attachment according to the platform name and CPU architecture. The node installation package includes the node program, desktop terminal and supporting components required by OnState.

| Platform | CPU architecture | Post attachment |
|---|---|---|
| macOS | Apple Silicon / ARM64 | `citizenchain-macOS-v*.zip` |
| Windows | x86-64 | `citizenchain-Windows-v*.exe` |
| LinuxARM | ARM64 | `citizenchain-LinuxARM-v*.deb` |
| LinuxAMD | x86-64 | `citizenchain-LinuxAMD-v*.deb` |

Run the installer in the package after decompression on macOS; run the installer on Windows; the Linux installation corresponds to `.deb`. The `.wasm` file in the `WASM` release is used for on-chain runtime delivery. For daily use, please select the node installation package in the table above.

### 2. Start the node and wait for synchronization

Open CitizenChain and confirm startup in **home page → Start node**. Check the connection status, block height and final confirmation height, and wait for node synchronization.

The country logo at the top reflects the actual running chain; the language menu in the upper right corner is used to switch the interface language. The software, chain specifications and local currency information of China Chain correspond to the CN network.

### 3. Select an account and handle business

| desktop portal | Main operations |
|---|---|
| **Home** | Select the transaction wallet, view the address and balance, and send local currency transfers on this chain |
| **Cross-chain transaction** | Select the receiving chain to handle asset transfer, or handle the same wallet exchange in the current holding chain. |
| **transaction record** | Check the confirmation status and execution results after submission |
| **mining** | Check the mining status and node computing power, and configure the participation method as needed |
| **National Reserve Committee/Provincial Reserve Committee/Provincial Reserve Bank** | Authorized personnel handle corresponding organizational governance services |
| **OnState** | Start and open the institutional business platform |
| **Set** | View node mode, key, reward account and device authentication related settings |
| **White Paper / Civil Constitution** | Read the project philosophy and public rules |

The cold account can add the address in the wallet management, and **CitizenWallet (CitizenWallet)** scans the signature request, reviews it offline and returns the signature; the hot signature entrance is authorized according to the existing device certification process. Account creation, import and signature methods are subject to the functions supported by the wallet used and the on-chain signature stage.

**Creating a wallet and obtaining citizenship are handled separately.** Citizen registration is completed through an authorized registration bureau; voting qualifications must also meet rules such as identity validity, account binding, voting scope, and proposal snapshots.

### 4. Review, sign, and view the final result

When handling funds or management business, check the chain, account, payee, amount, fee and specific action, and then follow the prompts to complete the signature. After submission, check the results on the transaction record or proposal page; "Submitted" means that the transaction has been sent, and the actual effectiveness is subject to on-chain execution and final confirmation.

<a id="onstate"></a>

### Institutional staff: Enter OnState

On the node **OnState → start OnState**, click the page entry to open the workbench in the system browser. When connecting for the first time, follow the interface prompts to complete the trusted connection settings, use your wallet to scan the QR code to log in, and then select the organization and position for which you have a valid position.

| module | Main purpose |
|---|---|
| Registry | Citizen registration, electronic passport, organization registration, job and personnel appointment, etc. have been connected to the business |
| Legislative Yuan | Legal library, legislative proposals, representative voting and stage results |
| Judicial Yuan | Organization, position, personnel and account workbench, as well as business entrances opened according to permissions |
| Private institutions | This organization’s information, positions, accounts and accessed exclusive services |

The platform opens functions according to the authorization on the chain. The complete real-name file is stored locally in the registry, and matters involving changes on the chain are signed by the wallet and verified by Runtime. For details, see [OnState guide](../../../CitizenChainOnState.md).

## Cross-chain transfer and same-wallet exchange

![Countries maintain independent CitizenChains, use CC58 to locate peers and exchange messages and proofs; transfers and swaps run separately](national-networks.svg)

| | Cross-chain transfer | "Cross-chain exchange" in the interface |
|---|---|---|
| what you want to do | Transfer an asset to a receiving account on another chain | Exchange one currency you hold for another currency |
| Example | 100 GMB of Chinese chain → payment wallet of another country chain | I use GMB in the current chain to exchange for USD assets that have been accepted on the chain. |
| Assets received | Maintain the identity of the original issued asset, 100 GMB is still GMB | Get different currencies, the amount is determined by the quotation and signature limit in the pool |
| Execution location | Initiating chain, receiving chain, through asset issuance chain when necessary | The AMM fund pool of the current holding chain, output back to the same signature account |
| Premise | Compatible protocols, full registration, available RPCs, finality and status certificates | Accepted assets, fund pools, liquidity, balances and effective quantity limits |

After selecting the receiving chain on the page for cross-chain transfer, the node automatically prepares the necessary registration according to the RPC**of the chain in**CC58. After the user completes a transaction signature, the node continues to deliver the certificate, confirm the arrival and settle the account; only join the issuance chain when participation in the issuance chain is required. Users complete the operation through the existing signature and query interface without running additional relay programs.

For transfers that are rejected or not received upon expiration, the principal will be refunded according to the on-chain proof verified by the protocol; the delivery fee collected after successful transmission will be retained according to the original rules. When the network is interrupted or the target chain stops final confirmation, the task still needs to wait for verifiable data, and local timing cannot replace the refund certificate. Keep the node running to continue processing, and after restarting, the signed tasks will be restored from the local persistent log.

To exchange, use the capital pool and quotation of the current holding chain, and you need to confirm the minimum amount received or the maximum amount spent. Currency accuracy and fees are read according to the corresponding chain and asset, and the exchange rate changes with the reserve.

<a id="deploy"></a>

## Run a node

Connect to the existing national chain, and use the node package published by this chain to have the same frozen chain regulation **as**. To create a new national chain, first complete the national adaptation and creation process ](#national) in the next section of [.

### desktop run

Download the installation package and start the node on the home page to enter the local running process; prepare the local RPC TLS connection on the desktop. The initial synchronization requires downloading and verifying the chain data, and the time required depends on the historical scale, network and disk conditions.

Settings offers two node modes. Your selection is saved and takes effect the next time the node starts.

- **Archive full node (canon, default)**: Keep all canonical history and discard abandoned forks.
- **Pruned full node (pruned)**: Keep data for the latest 64 finalized blocks to reduce disk usage.

Interoperability services that provide complete historical state proofs should use archive full nodes.

### Linux / Run without interface

First install the official `.deb` corresponding to the architecture, and prepare the frozen chain policy and RPC TLS certificate of the network. Command line RPC requires the PEM certificate chain with the absolute path of **and the PKCS#8 DER private key**; for specific certificate preparation, see [Deployment checklist, chapter 5](../../../CitizenChainDeployment.md#chapter-5).

Next, start an archive synchronization node and turn off CPU and GPU mining. First replace the three `/absolute/path/...` with your own absolute file paths, and ensure that the data directory is writable by the current user:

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

The country directory for this example is `$CC_BASE/citizenchain-cn/`. `--base-path` points to the parent directory of the country directory, and the country ID is determined by the chain rule. When running in the background for a long time, the verified startup parameters, environment and running user are written into the system service, and the service manager supervises the exit and restart.

| interface | Default example | Purpose |
|---|---|---|
| P2P | `30333`, WSS transmission | Node discovery, network propagation of blocks and transactions |
| Native RPC | `https://127.0.0.1:9944` | Client query and transaction submission, using node’s TLS connection |
| External HTTPS RPC | Deployed and registered by the country | Provide required query, proof reading and transaction submission capabilities to compatible chains |
| OnState | Displayed by the platform page | Institutional business portal in browser |

P2P and RPC each have their uses. The cross-chain backend locates the peer RPC according to CC58, which is verified by runtime verification at both ends; the method scope, certificate and access policy of the public RPC are configured according to the deployment document.

Check after startup**Actual genesis hash, PeerId, sync status and final confirmation height**. Participating in PoW can adjust the mining thread, reward account and supported GPU configuration as needed; the institutional node responsible for GRANDPA finality voting must also import its authorized key and complete the on-chain service and authority configuration. Ordinary nodes connected to the network do not automatically obtain institutional voting qualifications.

<a id="national"></a>

## Create your own country CitizenChain

Technical teams in each country independently fork, develop, build and release installation packages. Share compatible interoperability protocols while maintaining the country’s independent creation, accounts, ledgers and systems.

1. **determines the national system.** Set administrative areas, organization types, positions, positions, authorities, voting thresholds, issuance, destruction and rates, and prepare the country's white paper, constitution and organization platform content.
2. **Select the national identity and adapt the code.** Select CC58 registration information by country code; complete the national adaptation of business rules, organization directory, platform and testing in your own Fork.
3. **generates and freezes creation.** prepares the country's initial account, authority, public key and balance, generates the country's chain specifications, checks the creation hash and state root, and distributes the same `chains/citizenchain-xx.json` to all nodes.
4. **deployment node and organization platform.** uses independent data directories, network identities, ports and certificates to complete synchronization, finality, signature and institutional authority acceptance.
5. **registration and acceptance interoperability.** Completely register the domestic chain and RPC in CC58, confirm that the runtime actually running on each interoperable chain includes compatible registration and protocols, and verify cross-chain transfers, refunds upon expiration, and necessary issuance chain forwarding.
6. **is independently released and maintained.** saves the corresponding source code, node package, runtime, chain specification and acceptance record, and handles subsequent upgrades according to national governance rules.

The country code is responsible for selecting the registration status; administrative regions, institutions, authorities and currency systems are still determined by the national implementation. CC58 updates take effect with the delivery of corresponding software and runtime; access to existing chains requires completion of the protocol and proof of acceptance. Chain registration is technical access, and the country’s official identity and civil rights are confirmed according to the national system.

For the complete modification path, creation generation, deployment command and acceptance steps, see [CitizenChain deployment checklist](../../../CitizenChainDeployment.md). The reserved `crosschain-relay` CLI can be used for independent operation, maintenance and diagnosis; the automatic processing path of current desktop transfers is shown above.

<a id="architecture"></a>

## Technical architecture and source code division of labor

### The four main components of this repository

| Directory | Subject | Responsibilities and main technologies |
|---|---|---|
| [`node/`](../../../node/) | Node program Node | Rust, libp2p, RocksDB; PoW block generation, GRANDPA finality wiring, constitution guard and node guard; Tauri / React desktop |
| [`runtime/`](../../../runtime/) | Runtime Runtime | Based on Polkadot SDK / FRAME, using WASM to implement identity, account, asset, issuance, institution, voting, legislation and governance rules |
| [`onstate/`](../../../onstate/) | OnState OnState | Rust/Axum, PostgreSQL, React; modular organizational workbench, login, business management and local data management |
| [`onapp/`](../../../onapp/) | On-chain applications OnApp | Shared host, personal app, workbench for private institutions, and Tuyu business modules |

PoW is responsible for generating blocks, and GRANDPA is responsible for final confirmation. Native account transactions adopt signature rules according to the on-chain stage: sr25519 and ML-DSA-65 are supported in the genesis stage, and ML-DSA-65 is used in the runtime; wallets and nodes must match the stage rules of the target chain.

The project is also connected to Ethereum-compatible transactions and RPC. The relevant wallets, contract tools and calling methods must check the capabilities supported by the current runtime.

### Continue to position and achieve

```text
citizenchain/
├── node/
│   ├── exchange/               # Cross-chain transfers, swaps, and execution result queries
│   │   ├── transfer/           # Targeted messaging, proof of delivery, billing and refunds
│   │   └── exchange/           # Same wallet exchange and quotation of the current chain
│   ├── frontend/               # Node desktop interface
│   ├── guard/                  # Constitution and chain state guards
│   └── src/                    # Node hosting, RPC, startup and lifecycle
├── runtime/
│   ├── genesis/             # Sharing type, country data, identity, fees and other rules
│   ├── trade/crosschain/ # Transfer protocol and upstream AMM thin adaptation
│   ├── vote/           # Shared voting engine
│   ├── entity/                 # Public and private institutions
│   ├── governance/             # Upgrade, destroy and verify key management
│   └── issuance/               # Various distribution modules
├── onstate/                    # Platform host and institutional business module
├── onapp/                      # Application host, personal app, private institutions, and Tuyu modules
├── assets/                     # readme/ illustrations and icons/ product icons
├── chains/                     # Chain regulations documents of each country
├── crates/                     # Shared components in this repository
└── scripts/                    # Build, runtime delivery and organization platform resource assembly
```

### supporting products

| Products | Positioning |
|---|---|
| [CitizenApp](https://github.com/crcfrcn/citizenapp) | iOS / Android networked light nodes, hot wallets, identity and voting interaction |
| [CitizenWallet](https://github.com/crcfrcn/citizenwallet) | iOS / Android offline account management, review and signing |
| [CitizenSDK](https://github.com/crcfrcn/citizensdk) | Shared accounts, addresses, signatures, light clients and QR code scanning capabilities |
| [CitizenServe](https://github.com/crcfrcn/citizenserve) | Independent off-chain service for mobile terminals |
| [CC58](../../../cc58/) | National chain name, address prefix, currency, accuracy, creation identity, RPC and other registration information |

### Build from source

First select the source code to submit and retain the lock file. The tool version and platform matrix are based on [`scripts/config.mjs`](../../../scripts/config.mjs). For native dependencies and formal build steps, see [GitHub Actions](../../../.github/workflows/). The current declaration uses Rust `1.97.1`, Node.js `25.2.1`, Protobuf `35.0`, and PostgreSQL `19.0`; desktop builds also require the compiler of the corresponding platform, Tauri native dependencies, and packaging tools.

The build entry is:

```sh
node scripts/build.mjs macos
node scripts/build.mjs windows
node scripts/build.mjs linux-arm
node scripts/build.mjs linux-amd
```

**Select one command at a time that matches your build host and CPU architecture.** These are the build entries after configuring dependencies. Non-native dedicated builds need to prepare the PostgreSQL distribution directory `CITIZENCHAIN_PG_DIST`, Protoc path and other environments according to the corresponding workflow; macOS formal signature, notarization and release on each platform use workflow configuration. The product is located at `target/build/<平台>/artifact/`.

The complete installation package consists of scripts to assemble nodes, front-ends, OnState modules and running resources. For specific commands for development and testing, you can continue to view [Node guide](../../../CitizenChainNode.md), [Runtime guide](../../../CitizenChainRuntime.md) and the corresponding workflow.

<a id="docs"></a>

## Document navigation

| Documentation | Read content |
|---|---|
| [CitizenChain whitepaper](../../../CitizenChainWhitepaper.md) | Project concept, sovereign chain design, currency issuance, identity, governance and supporting products |
| [CitizenChain deployment checklist](../../../CitizenChainDeployment.md) | National Fork adaptation, creation, node, RPC, interoperability and acceptance |
| [Node guide](../../../CitizenChainNode.md) | Nodes, wallets, mining, institutions and desktop functions |
| [Runtime guide](../../../CitizenChainRuntime.md) | On-chain identity, assets, institutions, voting and public rules |
| [OnState guide](../../../CitizenChainOnState.md) | Organization workbench, login, position and business processing |

## Participate in development and licensing

Issues can be reported via [Issues](https://github.com/crcfrcn/citizenchain/issues) and improvements submitted via Pull Request. Changes involving accounts, permissions, voting, creation, currency or cross-chain protocols should be synchronized with corresponding documents and acceptance, and their compatibility scope should be clarified.

The independent code of **in this repository adopts MIT**. Upstream components, derivative modifications and combined distributions retain their respective applicable terms, see [LICENSE](../../../LICENSE), [Apache-2.0](../../../LICENSE-APACHE-2.0) and [GPL-3.0](../../../LICENSE-GPL-3.0). Thanks to Polkadot SDK and various upstream open source projects.

---

Machine-translated draft. Commands, paths and API identifiers are preserved. Refer to the Simplified Chinese source for technical meaning. [简体中文](../../../README.md)
