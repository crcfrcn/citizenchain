//! 构造链配置和新鲜创世状态，并校验节点守卫创世资料。 / Construct chain configuration and fresh creation state, and verify the node to guard the creation data.

use genesis::cid::code::COUNTRY_ENTRY;
use genesis::core_const::{
    CC58_FORMAT, CHAIN_ID, CHAIN_NAME, ETHEREUM_CHAIN_ID, EVM_DECIMALS, TOKEN_DECIMALS,
    TOKEN_SYMBOL, WEBSITE,
};
use sc_chain_spec::ChainSpec as _;
use sc_chain_spec::ChainType;

use sc_chain_spec::Properties;
use sc_network::config::MultiaddrWithPeerId;
use std::str::FromStr;

#[derive(
    Default, Clone, serde::Serialize, serde::Deserialize, sc_chain_spec::ChainSpecExtension,
)]
#[serde(rename_all = "camelCase")]
pub struct Extensions {
    #[serde(default)]
    pub description: String,
    pub light_sync_state: Option<serde_json::Value>,
}

pub type ChainSpec = sc_service::GenericChainSpec<Extensions>;

// 主网冻结 chainspec(plain)。文件路径相对本文件: / The main network freezes chainspec(plain). The file path is relative to this file:
// citizenchain/node/src/chain.rs → ../../chains/citizenchain-cn.json
const CHAIN_SPEC_PLAIN: &[u8] = include_bytes!("../../chains/citizenchain-cn.json");

pub(crate) fn chain_config() -> Result<ChainSpec, String> {
    chain_config_from_bytes(CHAIN_SPEC_PLAIN)
}

/// 核对国家链规、登记派生身份及本国协议参数，原始创世资料保持不变。 / Check the national specification against registered identity and national protocol parameters without changing genesis.
pub(crate) fn chain_config_from_bytes(bytes: &[u8]) -> Result<ChainSpec, String> {
    let country = genesis::cid::code::country_code_text(&genesis::cid::code::COUNTRY_CODE)
        .ok_or("编译国家代码无效")?;
    chains::parse(country, bytes)?;
    // 登记声明仍须由当前互通实现支持，不能只凭登记宣称算法可用。 / Registration must be supported by the actual interoperability implementation.
    crosschain::RegisteredNetwork::from_entry(COUNTRY_ENTRY)
        .ok_or("本国CC58登记不完整或超出当前互通能力")?;
    let document: std::collections::BTreeMap<String, Box<serde_json::value::RawValue>> =
        serde_json::from_slice(bytes).map_err(|e| format!("解析 chainspec 失败: {e}"))?;
    let properties: serde_json::Value = serde_json::from_str(
        document
            .get("properties")
            .ok_or("链规缺少properties")?
            .get(),
    )
    .map_err(|e| e.to_string())?;
    if properties["enabled"] != serde_json::json!(true) {
        return Err("国家链规未启用或待完善".into());
    }
    if properties["countryCode"] != serde_json::json!(country) {
        return Err("国家链规与本国编译身份不一致".into());
    }
    let names = properties["countryName"]
        .as_object()
        .ok_or("国家名称六字段缺失")?;
    let country_name = genesis::cid::code::COUNTRY_INFO;
    if names.len() != 6 {
        return Err("国家名称必须恰好包含六字段".into());
    }
    for (field, expected) in [
        ("full_name", country_name.full_name),
        ("short_name", country_name.short_name),
        ("full_name_zh", country_name.full_name_zh),
        ("short_name_zh", country_name.short_name_zh),
        ("full_name_en", country_name.full_name_en),
        ("short_name_en", country_name.short_name_en),
    ] {
        if names
            .get(field)
            .and_then(serde_json::Value::as_str)
            .map(str::as_bytes)
            != Some(expected.as_bytes())
        {
            return Err(format!("国家名称{field}与本国CC58登记不一致"));
        }
    }
    for (key, expected) in [
        ("name", CHAIN_NAME),
        ("id", CHAIN_ID),
        ("protocolId", COUNTRY_ENTRY.protocol_id),
    ] {
        let actual: String = serde_json::from_str(
            document
                .get(key)
                .ok_or_else(|| format!("链规缺少{key}"))?
                .get(),
        )
        .map_err(|error| format!("链规{key}无效: {error}"))?;
        if actual != expected {
            return Err(format!("链规{key}与本国编译身份不一致"));
        }
    }
    if properties["cc58Format"] != serde_json::json!(CC58_FORMAT)
        || properties["tokenDecimals"] != serde_json::json!(TOKEN_DECIMALS)
        || properties["tokenSymbol"] != serde_json::json!(TOKEN_SYMBOL)
        || properties["ethereumChainId"] != serde_json::json!(ETHEREUM_CHAIN_ID)
        || properties["evmDecimals"] != serde_json::json!(EVM_DECIMALS)
        || properties["website"] != serde_json::json!(WEBSITE)
    {
        return Err("链规地址或币种参数与本国Runtime常量不一致".into());
    }
    for key in ["rpcUrl", "website"] {
        let value = properties[key]
            .as_str()
            .ok_or_else(|| format!("链规缺少{key}"))?;
        let url = reqwest::Url::parse(value).map_err(|_| format!("链规{key}无效"))?;
        if url.scheme() != "https"
            || !url.username().is_empty()
            || url.password().is_some()
            || url.query().is_some()
            || url.fragment().is_some()
            || url.path() != "/"
        {
            return Err(format!("链规{key}必须为HTTPS根地址"));
        }
    }
    let chain_type: String =
        serde_json::from_str(document.get("chainType").ok_or("链规缺少chainType")?.get())
            .map_err(|e| e.to_string())?;
    if chain_type != "Live" {
        return Err("国家公链链规必须使用Live类型".into());
    }
    ChainSpec::from_json_bytes(bytes.to_vec()).map_err(|e| format!("加载 chainspec 失败: {e}"))
}

/// 使用当前编译进 node 的 `WASM_BINARY` 生成 fresh genesis chain spec。 / Use the `WASM_BINARY` currently compiled into the node to generate fresh genesis chain spec.
///
/// 该入口只给明确授权的冻结链规生成流程使用。默认启动 / This entrance is only used for the clearly authorized freeze chain regulation generation process. Start by default
/// 仍走 `chain_config()` 的冻结主网 JSON,避免误改线上 genesis。 / Still go to `chain_config()` to freeze the main network JSON to avoid mistakenly changing the online genesis.
pub fn fresh_genesis_config() -> Result<ChainSpec, String> {
    let wasm = runtime::WASM_BINARY.ok_or_else(|| {
        "fresh genesis 需要 WASM_BINARY；请通过 WASM_FILE 指向最新 CI WASM 后再构建".to_string()
    })?;
    let frozen: serde_json::Value = serde_json::from_slice(CHAIN_SPEC_PLAIN)
        .map_err(|error| format!("解析冻结链规失败: {error}"))?;
    let mut properties: Properties = serde_json::from_value(frozen["properties"].clone())
        .map_err(|error| format!("国家元数据无效: {error}"))?;
    // 登记字段整体取自CC58；链规只保留启动、机构等非登记配置。 / Copy registered metadata from CC58, retaining deployment-specific settings in the specification.
    let registered = serde_json::to_value(COUNTRY_ENTRY.properties)
        .map_err(|error| format!("CC58登记序列化失败: {error}"))?;
    properties.extend(registered.as_object().ok_or("CC58登记属性无效")?.clone());
    let chain_type: ChainType = serde_json::from_value(serde_json::json!(COUNTRY_ENTRY.chain_type))
        .map_err(|error| format!("CC58链类型无效: {error}"))?;

    // 从冻结主网 chainspec 原样复用已部署的 bootnode 地址(数量以该文件为准,不在此写死: / From the frozen main network chainspec, reuse the deployed bootnode address as it is (the number is subject to the file, not written here:
    // 节点逐台上线时 bootNodes 会增删,注释里记数字必然漂), / When the nodes are online one by one, bootNodes will be added or deleted, and the numbers in the comments will inevitably drift),
    // 让所有清链后的节点继续通过同一组 DNS/PeerId 互联组网,避免变成孤岛。 / Let all cleared-chain nodes continue to connect through the same set of DNS/PeerId networks to avoid becoming isolated.
    let boot_nodes = frozen
        .get("bootNodes")
        .and_then(|v| v.as_array())
        .ok_or_else(|| "冻结 chainspec 缺少 bootNodes 数组".to_string())?
        .iter()
        .map(|v| {
            let s = v
                .as_str()
                .ok_or_else(|| "bootNodes 元素非字符串".to_string())?;
            MultiaddrWithPeerId::from_str(s).map_err(|e| format!("解析 bootnode {s} 失败: {e}"))
        })
        .collect::<Result<Vec<_>, _>>()?;

    // WASM runtime 在 no_std 下 `get_preset` 永远返回 None, / WASM runtime `get_preset` under no_std always returns None,
    // 不能走 `with_genesis_config_preset_name`。由 genesis crate 接收主 Runtime 的实际 / Can't go `with_genesis_config_preset_name`. Receive the actual of the main Runtime by genesis crate
    // 汇总配置类型，在 host 构出完整 JSON，再 `with_genesis_config_patch` 注入。 / Summarize the configuration type, construct the complete JSON in host, and then inject `with_genesis_config_patch`.
    let genesis_patch = genesis::chain::genesis_config::<runtime::RuntimeGenesisConfig>();

    Ok(crate::chain::ChainSpec::builder(
        wasm,
        Extensions {
            description: COUNTRY_ENTRY.description.into(),
            ..Extensions::default()
        },
    )
    .with_name(CHAIN_NAME)
    .with_id(CHAIN_ID)
    .with_chain_type(chain_type)
    .with_protocol_id(COUNTRY_ENTRY.protocol_id)
    .with_properties(properties)
    .with_boot_nodes(boot_nodes)
    .with_genesis_config_patch(genesis_patch)
    .build())
}

/// 正式守卫唯一基准：冻结chainspec在内存构建并验证，不读取链库块0或生成新创世。 / The only benchmark for official guard: freeze chainspec in memory construction and verification, do not read chain library block 0 or generate new creation.
pub(crate) fn guard_genesis() -> Result<std::sync::Arc<nodeguard::guard::PreparedGenesis>, String> {
    static GENESIS: std::sync::OnceLock<
        Result<std::sync::Arc<nodeguard::guard::PreparedGenesis>, String>,
    > = std::sync::OnceLock::new();
    GENESIS
        .get_or_init(|| {
            let started = std::time::Instant::now();
            let storage = chain_config()?.as_storage_builder().build_storage()?;
            eprintln!(
                "[节点守卫] 冻结创世存储构建耗时{}毫秒",
                started.elapsed().as_millis()
            );
            let verified = std::time::Instant::now();
            let executor = sc_service::new_wasm_executor::<sp_io::SubstrateHostFunctions>(
                &sc_service::config::ExecutorConfiguration::default(),
            );
            let version = sc_service::resolve_state_version_from_wasm::<
                _,
                sp_runtime::traits::BlakeTwo256,
            >(&storage, &executor)
            .map_err(|error| format!("读取冻结创世状态版本失败:{error}"))?;
            nodeguard::guard::GenesisState::new(storage, version).map(|state| {
                eprintln!(
                    "[节点守卫] 冻结创世根及块0身份核验耗时{}毫秒",
                    verified.elapsed().as_millis()
                );
                std::sync::Arc::new(nodeguard::guard::PreparedGenesis::new(std::sync::Arc::new(
                    state,
                )))
            })
        })
        .clone()
}
