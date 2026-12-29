<!-- readme-language-menu:start -->
<div align="right">
<p>
<img src="../../readme/language.svg" width="18" height="18" alt="語言"> <a href="../../../README.md" lang="zh-CN" hreflang="zh-CN">简体中文</a> · <a href="../zh-TW/README.md" lang="zh-TW" hreflang="zh-TW"><strong>繁體中文 ✓</strong></a> · <a href="../en/README.md" lang="en" hreflang="en">English</a> · <a href="../de/README.md" lang="de" hreflang="de">Deutsch</a> · <a href="../fr/README.md" lang="fr" hreflang="fr">Français</a> · <a href="../ja/README.md" lang="ja" hreflang="ja">日本語</a> · <a href="../ko/README.md" lang="ko" hreflang="ko">한국어</a> · <a href="../hi/README.md" lang="hi" hreflang="hi">हिन्दी</a> · <a href="../th/README.md" lang="th" hreflang="th">ไทย</a> · <a href="../id/README.md" lang="id" hreflang="id">Bahasa Indonesia</a> · <a href="../ar/README.md" lang="ar" hreflang="ar">العربية</a> · <a href="../es/README.md" lang="es" hreflang="es">Español</a> · <a href="../it/README.md" lang="it" hreflang="it">Italiano</a> · <a href="../pt/README.md" lang="pt" hreflang="pt">Português</a> · <a href="../ru/README.md" lang="ru" hreflang="ru">Русский</a> · <a href="../tr/README.md" lang="tr" hreflang="tr">Türkçe</a> · <a href="../vi/README.md" lang="vi" hreflang="vi">Tiếng Việt</a>
</p>
</div>
<!-- readme-language-menu:end -->

<p align="center">
  <img src="../../../assets/readme/citizenchain.png" width="104" alt="公民鏈標誌">
</p>

# CitizenChain · 公民鏈

**公民參與治理，規則由協議執行，獨立國家鏈之間實現可驗證的資產互通。**

公民鏈是公民身分、數位貨幣和公共治理的開源主權區塊鏈專案。它將個人與機構身分、職位權限、提案投票、資產發行和交易規則寫入鏈上協議，並透過節點和機構工作台提供實際辦理入口。

中國鏈白皮書以「公民建立國家，公民治理國家」為理念，提出建立自由民主的中華民族聯邦共和國的目標。各國可獨立 Fork、維護並發布自己的公民鏈，依本國制度設定行政區、機構、投票、貨幣和費用規則，透過相容協議連接其他國家鏈。

[開始使用](#start) · [部署節點](#deploy) · [建立本國公民鏈](#national) · [技術架構](#architecture) · [文件導航](#docs)

> 本 README 介紹目前倉庫的源碼能力。實際可用業務取決於安裝包、運行中的 Runtime、配套錢包版本及鏈上啟用狀態。發佈節點軟體與升級鏈上協定分別進行。

![鏈上中國通過節點辦理業務，節點負責網絡與驗證，Runtime 執行鏈上規則; 配套移動端、冷錢包和 SDK 各自獨立](architecture.svg)

## 從你的用途開始

| 你想做什麼 | 從哪裡開始 |
|---|---|
| 使用錢包、轉帳、查詢資產和交易 | [下載安裝節點並開始使用](#start)；行動端另請參閱 [CitizenApp](https://github.com/crcfrcn/citizenapp) |
| 參與網路同步、保存歷史或挖礦 | [運行一個節點](#deploy) |
| 辦理登記、機構、職位或提案業務 | [進入鏈上中國](#onstate) |
| 發行部署本國的公民鏈 | [國家鏈部署流程](#national) |
| 了解理念、貨幣制度與治理規則 | [閱讀白皮書](../../../CitizenChainWhitepaper.md) |
| 開發節點、鏈上模組或機構業務 | [查看架構和原始碼分工](#architecture) |

## 公民鏈要實現什麼

| 目標 | 如何實現 |
|---|---|
| 讓公民有可驗證的鏈上身份 | 以 CID 識別人員和機構，維護身分資格與簽署帳戶的綁定關係 |
| 讓公共決策依公開規則執行 | 共用投票引擎處理提案、資格、人口快照、計票與階段推進，業務模組執行通過後的事項 |
| 讓機構有明確的授權邊界 | 以機構、職位、有效任職和現行簽名帳戶確定權限，分別管理公權機構、私權機構與個人多簽 |
| 讓貨幣發行和資金操作可核對 | Runtime 執行發行、銷毀、費用、準備與轉帳規則，使用者查詢鏈上結果 |
| 保留各國獨立性並實現資產互通 | 各國獨立帳本、獨立治理，透過 CC58 登記、最終性證明及狀態證明驗證跨鏈資產消息 |
| 保護身分識別資料與帳戶私鑰 | 註冊局保存完整實名檔案，鏈上記錄必要身分狀態；私鑰由對應簽章設備管理 |

中國鏈的本幣是 **GMB（公民幣）**，目前以元顯示、按分計算。創世、公民、全節點、省儲行及決議發行等路徑分別受協議約束；制度、發行明細及治理門檻見[白皮書](../../../CitizenChainWhitepaper.md)。其他國家鏈依本國規則設定本幣和制度。

每條國家公民鏈的原生發行業務僅發行本國原生貨幣，不提供用戶自訂代幣發行。跨鏈外來貨幣映射和 LP 份額繼續作為協議記帳；向外部鏈發行本國貨幣及合約發幣限制另行設計。

<a id="start"></a>

## 開始使用：下載、同步、選擇業務

### 1. 安裝與你的裝置相符的節點包

開啟[正式發布頁面](https://github.com/crcfrcn/citizenchain/releases)，依平台名稱及 CPU 架構選擇附件。節點安裝包包含節點程式、桌面端以及鏈上中國所需的配套元件。

| 平台 | CPU 架構 | 發布附件 |
|---|---|---|
| macOS | Apple Silicon / ARM64 | `citizenchain-macOS-v*.zip` |
| Windows | x86-64 | `citizenchain-Windows-v*.exe` |
| LinuxARM | ARM64 | `citizenchain-LinuxARM-v*.deb` |
| LinuxAMD | x86-64 | `citizenchain-LinuxAMD-v*.deb` |

macOS 解壓縮後執行包內安裝器；Windows 執行安裝程式；Linux 安裝對應 `.deb`。 `WASM` 發佈中的 `.wasm` 檔案用於鏈上 Runtime 交付，日常使用請選擇上表中的節點安裝套件。

### 2. 啟動節點並等待同步

開啟公民鏈，在 **首頁 → 啟動節點** 中確認啟動。查看連線情況、區塊高度和最終確認高度，等待節點同步。

頂部國家標識反映實際運行的鏈；右上角語言選單用於切換介面語言。中國鏈的軟體、鏈規和本幣資料對應 CN 網路。

### 3. 選擇帳戶並辦理業務

| 桌面入口 | 主要操作 |
|---|---|
| **首頁** | 選擇交易錢包、查看地址和餘額、發送本鏈本幣轉賬 |
| **跨鏈交易** | 選擇接收鏈辦理資產轉賬，或在目前持有鏈辦理同錢包兌換 |
| **交易记录** | 查看提交後的確認狀態與執行結果 |
| **挖礦** | 查看挖礦狀態及節點算力，依需求配置參與方式 |
| **國家儲委會 / 省儲委會 / 省儲行** | 獲授權人員辦理對應機構治理業務 |
| **鏈上中國** | 啟動並開啟機構業務平台 |
| **設定** | 查看節點模式、金鑰、獎勵帳戶及設備認證相關設置 |
| **白皮書 / 公民憲法** | 閱讀專案理念與公共規則 |

冷帳戶可在錢包管理中新增地址，由 **CitizenWallet（公民錢包）** 掃描簽章請求、離線審閱並回傳簽章；熱簽入口依現有設備認證流程授權。帳戶建立、匯入與簽名方式以所用錢包支援的功能和鏈上簽名階段為準。

**創造錢包與取得公民身分分別辦理。** 公民登記透過授權註冊局完成；投票資格還須滿足身分有效性、帳戶綁定、投票範圍和提案快照等規則。

### 4. 審閱、簽名、查看最終結果

辦理資金或治理業務時，核對鏈、帳戶、收款方、金額、費用和具體動作，再按提示完成簽名。提交後在交易記錄或提案頁面查看結果；「已提交」表示交易已送出，實際生效以鏈上執行和最終確認為準。

<a id="onstate"></a>

### 機構人員：進入鏈上中國

在節點 **鏈上中國 → 啟動鏈上中國**，依頁面入口在系統瀏覽器中開啟工作台。首次連線依介面提示完成可信任連線設置，使用錢包掃碼登錄，再選擇自己有有效任職的機構與職位。

| 模組 | 主要用途 |
|---|---|
| 註冊局 | 公民登記、電子護照、機構登記、職位與人員任職等已接取業務 |
| 立法院 | 法律文庫、立法提案、代表表決與階段結果 |
| 司法院 | 機構、職位、人員和帳戶工作台，以及按權限開放的業務入口 |
| 私權機構 | 本機構資料、職位、帳戶及已接取的專屬業務 |

平台按鏈上授權開放功能。完整实名档案保存在注册局本地，涉及链上变更的事项经钱包签名并由 Runtime 校验执行。详见[鏈上中國說明](../../../CitizenChainOnState.md)。

## 跨鏈轉帳和同錢包兌換

![各國獨立維護公民鏈，使用 CC58 定位對端並通過消息與證明連接; 轉帳和兌換分別執行](national-networks.svg)

| | 跨鏈轉帳 | 介面中的“跨鏈兌換” |
|---|---|---|
| 你要做的事 | 把一種資產轉到另一條鏈上的收款帳戶 | 用本人持有的一種貨幣換取另一種貨幣 |
| 例子 | 中國鏈的 100 GMB → 另一個國家鏈的收款錢包 | 本人在當前鏈用 GMB 兌換該鏈上已驗收的美元資產 |
| 到帳資產 | 維持原發行資產身份，100 GMB 仍是 GMB | 獲得不同貨幣，數量按池內報價和簽名限制確定 |
| 執行位置 | 發起鏈、接收鏈，必要時經過資產發行鏈 | 目前持有鏈的 AMM 資金池，輸出回到同一簽章帳戶 |
| 前提 | 相容協議、完整登記、可用 RPC、最終性和狀態證明 | 已驗收資產、資金池、流動性、餘額和有效數量限制 |

跨鏈轉帳在頁面選定接收鏈後，節點會按 **CC58 中該鏈的 RPC** 自動準備必要登記。用戶完成一次交易簽章後，由節點繼續遞送證明、確認到帳並結算；需要發行鏈參與時只加入該鏈。使用者透過現有簽章和查詢介面完成操作，無需另外執行中繼程式。

拒收或到期未接收的轉賬，依協議驗證的鏈上證明退回本金；成功發送後已收的發送費按原規則保留。網路中斷或目標鏈停止最終確認時，任務仍需等待可驗證資料，本機計時不能取代退款證明。保持節點運作可繼續處理，重啟後由本機持久性日誌恢復已簽任務。

兌換使用目前持有鏈的資金池與報價，需確認最低到帳量或最大支出量。貨幣精度和費用以對應鍊及資產讀取，兌換率隨儲備變化。

<a id="deploy"></a>

## 運行一個節點

接入已存在的國家鏈，使用該鏈發布的節點包和**同一份凍結鏈規**。創建新的國家鏈則先完成[下一節的本國適配和創世流程](#national)。

### 桌面運行

下載安裝包，在首頁啟動節點即可進入本機運作流程；桌面端準備本機 RPC 的 TLS 連線。初次同步需要下載並驗證鏈數據，耗時取決於歷史規模、網路和磁碟條件。

設定頁提供兩種節點模式，選擇會持續儲存，並在下次啟動節點時生效。

- **歸檔全節點（canon，預設）**：保留全部主鏈歷史，清理淘汰分叉。
- **剪裁全節點（pruned）**：保留最近64個最終區塊的資料，減少儲存占用。

提供完整歷史狀態證明的互通服務應使用歸檔全節點。

### Linux / 無介面運行

先安裝對應架構的正式 `.deb`，準備此網路的凍結鏈規和 RPC TLS 憑證。命令列 RPC 要求**絕對路徑的 PEM 憑證鏈與 PKCS#8 DER 私鑰**；具體憑證準備見[部署清單第 5 章](../../../CitizenChainDeployment.md#chapter-5)。

下方啟動一個歸檔同步節點，關閉 CPU 和 GPU 挖礦。先將三個 `/absolute/path/...` 替換為自己的檔案絕對路徑，並確保資料目錄可由目前使用者寫入：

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

此例的國家目錄為 `$CC_BASE/citizenchain-cn/`。 `--base-path` 指向國家目錄的父目錄，國家 ID 由鏈規決定。後台長期運作時，將已驗證的啟動參數、環境和運行使用者寫入系統服務，並由服務管理員監管退出和重新啟動。

| 介面 | 預設範例 | 用途 |
|---|---|---|
| P2P | `30333`，WSS 傳輸 | 節點發現、區塊和交易的網路傳播 |
| 本機 RPC | `https://127.0.0.1:9944` | 客戶端查詢與交易提交，使用節點的 TLS 連接 |
| 對外 HTTPS RPC | 由本國部署並登記 | 向相容鏈提供所需查詢、證明讀取和交易提交能力 |
| 鏈上中國 | 由平台頁面顯示 | 瀏覽器中的機構業務入口 |

P2P 與 RPC 各有用途。跨鏈後台按 CC58 定位對端 RPC，由兩端 Runtime 驗證證明；公開 RPC 的方法範圍、憑證和存取原則依部署文件配置。

啟動後核對 **實際創世雜湊、PeerId、同步狀態和最終確認高度**。參與 PoW 可依需求調整挖礦線程、獎勵帳戶及支援的 GPU 配置；承擔 GRANDPA 最終性投票的機構節點另須導入其獲授權金鑰，並完成鏈上任職和權威配置。普通節點接取網路不自動取得機構投票資格。

<a id="national"></a>

## 建立本國公民鏈

各國技術團隊獨立 Fork、開發、建置及發布安裝包。共用相容的互通協議，同時維護本國獨立創世、帳戶、帳本和制度。

1. **確定本國制度。** 設定行政區、機構類型、職位、任職、權限、投票門檻、發行、銷毀和費率，並編寫本國白皮書、憲法與機構平台內容。
2. **選擇國家身分並適配代碼。** 由国家代码选择 CC58 登记资料；在自己的 Fork 中完成业务规则、机构目录、平台和测试的本国适配。
3. **生成並凍結創世。** 準備本國初始帳戶、權威、公鑰和餘額，生成本國鏈規，核對創世哈希與狀態根，向所有節點分發同一份 `chains/citizenchain-xx.json`。
4. **部署節點與機構平台。** 使用獨立資料目錄、網路身分、連接埠和證書，完成同步、最終性、簽章與機構權限驗收。
5. **登記並驗收互通。** 在 CC58 中完整登記本國鍊和 RPC，確認互通各鏈實際運作的 Runtime 包含相容登記與協議，驗證跨鏈轉帳、到期退款及必要的發行鏈轉送。
6. **獨立發布和維護。** 保存對應原始碼、節點包、Runtime、鏈規及驗收記錄，依本國治理規則處理後續升級。

國家代碼負責選擇登記身分；行政區、機構、權限與貨幣制度仍由本國實現決定。 CC58 更新隨相應軟體和 Runtime 交付生效；連接現有鏈須完成協議和證明驗收。鏈登記是技術准入，國家的官方身分與公民權利另依本國制度確認。

完整修改路徑、創世生成、部署指令及驗收步驟請參考[公民鏈部署清單](../../../CitizenChainDeployment.md)。其中保留的 `crosschain-relay` CLI 可用於獨立運作和診斷；目前桌面轉帳的自動處理路徑請見上文。

<a id="architecture"></a>

## 技術架構與源碼分工

### 本倉庫的四個主體

| 目錄 | 主體 | 職責與主要技術 |
|---|---|---|
| [`node/`](../../../node/) | 節點程式 Node | Rust、libp2p、RocksDB；PoW 出塊、GRANDPA 最終性接線、憲法守衛與節點守衛；Tauri / React 桌面端 |
| [`runtime/`](../../../runtime/) | 公民協議 Runtime | 基於 Polkadot SDK / FRAME，以 WASM 執行身分、帳戶、資產、發行、機構、投票、立法與治理規則 |
| [`onstate/`](../../../onstate/) | 鏈上中國 OnState | Rust / Axum、PostgreSQL、React；模組化機構工作台、登入、業務辦理與本地資料管理 |
| [`onapp/`](../../../onapp/) | 鏈上應用 OnApp | 通用宿主、個人應用、私權機構工作台與途遇營運模組 |

PoW 負責出塊，GRANDPA 負責最終性確認。原生帳戶交易依鏈上階段採用簽章規則：創世期支援 sr25519 與 ML-DSA-65，運行期間採用 ML-DSA-65；錢包和節點須與目標鏈的階段規則相符。

專案同時接取 Ethereum 相容交易與 RPC，相關錢包、合約工具和呼叫方式須核對目前 Runtime 已支援的能力。

### 持續定位實現

```text
citizenchain/
├── node/
│   ├── exchange/               # 跨鏈轉帳、兌換與執行結果查詢
│   │   ├── transfer/           # 定向訊息、證明遞送、結算與退款
│   │   └── exchange/           # 當前鏈的同錢包兌換與報價
│   ├── frontend/               # 節點桌面介面
│   ├── guard/                  # 憲法和鏈狀態守衛
│   └── src/                    # 節點宿主、RPC、啟動與生命週期
├── runtime/
│   ├── genesis/             # 共享類型、國別資料、身分、費用等規則
│   ├── trade/crosschain/ # 轉帳協議與上游 AMM 薄適配
│   ├── vote/           # 共用投票引擎
│   ├── entity/                 # 公權與私權機關
│   ├── governance/             # 升級、銷毀及驗證金鑰治理
│   └── issuance/               # 各類發行模組
├── onstate/                    # 平台宿主與機構業務模組
├── onapp/                      # 應用宿主、個人應用、私權機構與途遇模組
├── assets/                     # readme/ 說明配圖與 icons/ 產品圖示
├── chains/                     # 各國的鏈規文件
├── crates/                     # 本倉庫共享元件
└── scripts/                    # 建置、Runtime 交付與機構平台資源組裝
```

### 配套產品

| 產品 | 定位 |
|---|---|
| [CitizenApp · 公民](https://github.com/crcfrcn/citizenapp) | iOS / Android 聯網輕節點、熱錢包、身分與投票交互 |
| [CitizenWallet · 公民錢包](https://github.com/crcfrcn/citizenwallet) | iOS / Android 離線帳號管理、審查與簽名 |
| [CitizenSDK · 公民軟體包](https://github.com/crcfrcn/citizensdk) | 共用帳戶、地址、簽名、輕客戶端與掃碼能力 |
| [CitizenServe · 公民服務端](https://github.com/crcfrcn/citizenserve) | 行動端使用的獨立鏈下服務 |
| [CC58](../../../cc58/) | 國家鏈名稱、地址前綴、幣種、精確度、創世身分及 RPC 等登記資料 |

### 從源碼構建

先選定原始碼提交並保留鎖定檔案。工具版本與平台矩陣以 [`scripts/config.mjs`](../../../scripts/config.mjs) 為準，原生依賴與正式建置步驟請參考 [GitHub Actions](../../../.github/workflows/)。目前聲明使用 Rust `1.97.1`、Node.js `25.2.1`、Protobuf `35.0`、PostgreSQL `19.0`；桌面建置還需要對應平台的原生依賴打包工具。

建構入口為：

```sh
node scripts/build.mjs macos
node scripts/build.mjs windows
node scripts/build.mjs linux-arm
node scripts/build.mjs linux-amd
```

**每次選擇與你的建置宿主及 CPU 架構相符的一條指令。** 這些是配好依賴後的建置入口。非本機專用建置需依對應工作流程準備 PostgreSQL 分發目錄 `CITIZENCHAIN_PG_DIST`、Protoc 路徑等環境；macOS 正式簽章、公證與各平台發佈使用工作流程配置。產物位於 `target/build/<平台>/artifact/`。

完整安裝包由腳本組裝節點、前端、OnState 模組及運行資源。開發和測試的具體指令可繼續查看 [Node 說明](../../../CitizenChainNode.md)、[Runtime 說明](../../../CitizenChainRuntime.md)及對應工作流程。

<a id="docs"></a>

## 文件導航

| 文件 | 閱讀內容 |
|---|---|
| [公民鏈白皮書](../../../CitizenChainWhitepaper.md) | 專案概念、主權鏈設計、貨幣發行、身分、治理與配套產品 |
| [公民鏈部署清單](../../../CitizenChainDeployment.md) | 本國 Fork 適配、創世、節點、RPC、互通及驗收 |
| [節點說明](../../../CitizenChainNode.md) | 節點、錢包、挖礦、機構及桌面功能 |
| [Runtime 說明](../../../CitizenChainRuntime.md) | 鏈上身分、資產、機構、投票與公共規則 |
| [鏈上中國說明](../../../CitizenChainOnState.md) | 機構工作台、登入、職位與業務辦理 |

## 參與開發與許可證

可透過 [Issues](https://github.com/crcfrcn/citizenchain/issues) 回報問題，透過 Pull Request 提交改進。涉及帳戶、權限、投票、創世、貨幣或跨鏈協議的變更，應同步相應文件和驗收，並明確其相容範圍。

本倉庫**獨立自有程式碼採用 MIT**。上游組件、衍生修改及組合分發保留各自適用條款，詳見[LICENSE](../../../LICENSE)、[Apache-2.0](../../../LICENSE-APACHE-2.0)和[GPL-3.0](../../../LICENSE-GPL-3.0)。感謝 Polkadot SDK 及各上游開源專案。

---

本譯文為機器翻譯稿；指令、路徑和介面名稱保持原樣，技術意義以簡體中文原文為準。 [简体中文](../../../README.md)
