//! 各软件共用的完整国家链规、校验和原文交付。 / Complete national chain specifications shared by all consumers.
use blake2::{
    digest::{Update, VariableOutput},
    Blake2bVar,
};
use serde_json::Value;
use std::path::Path;

include!(concat!(env!("OUT_DIR"), "/files.rs"));

pub const ROOT_FIELDS: &[&str] = &[
    "description",
    "name",
    "id",
    "chainType",
    "protocolId",
    "properties",
    "bootNodes",
    "telemetryEndpoints",
    "codeSubstitutes",
    "genesis",
    "lightSyncState",
];
pub const PROPERTY_FIELDS: &[&str] = &[
    "countryCode",
    "countryName",
    "cc58Format",
    "tokenSymbol",
    "tokenDecimals",
    "genesisHash",
    "signatureAlgorithms",
    "website",
    "rpcUrl",
    "enabled",
    "status",
    "ethereumChainId",
    "evmDecimals",
    "institutionCatalog",
    "sdkMinVersion",
    "bootstrapUrl",
    "apiUrl",
    "mediaUrl",
];
const NAME_FIELDS: &[&str] = &[
    "full_name",
    "short_name",
    "full_name_zh",
    "short_name_zh",
    "full_name_en",
    "short_name_en",
];

fn ordered(value: &Value, fields: &[&str]) -> Result<(), String> {
    let object = value.as_object().ok_or("链规对象缺失")?;
    if object.keys().map(String::as_str).ne(fields.iter().copied()) {
        return Err(format!("链规字段或顺序不一致：{}", fields.join(",")));
    }
    Ok(())
}

/// 返回唯一源文件原字节，包含创世二进制。 / Return the original document including genesis code.
pub fn country_bytes(country: &str) -> Result<&'static [u8], String> {
    FILES
        .iter()
        .find(|(c, _)| *c == country)
        .map(|(_, bytes)| *bytes)
        .ok_or_else(|| "国家代码不在发行目录中".into())
}

/// 发行原文的不可变校验结果；仍只由唯一文件建立。 / Cache validation of the exact immutable source, never another configuration.
pub fn validated(country: &str) -> Result<&'static Value, String> {
    static DOCUMENTS: std::sync::LazyLock<Vec<(&'static str, Result<Value, String>)>> =
        std::sync::LazyLock::new(|| {
            FILES
                .iter()
                .map(|(country, bytes)| (*country, parse(country, bytes)))
                .collect()
        });
    DOCUMENTS
        .iter()
        .find(|(code, _)| *code == country)
        .ok_or("国家代码不在发行目录中")?
        .1
        .as_ref()
        .map_err(Clone::clone)
}

/// 从登记锚选择同一份国家链规。 / Select a national document by its registered genesis identity.
pub fn by_genesis(hash: &str) -> Result<Value, String> {
    let entry = cc58::REGISTRY
        .iter()
        .find(|e| e.properties.genesis_hash == Some(hash))
        .ok_or("创世身份未登记")?;
    let document = parse(
        entry.properties.country_code,
        country_bytes(entry.properties.country_code)?,
    )?;
    if document["properties"]["enabled"] != true {
        return Err("国家链规尚未启用".into());
    }
    Ok(document)
}

/// 校验字段、原始顺序及CC58国家登记；不重写文件。 / Validate field order and registration without rewriting the source.
pub fn parse(country: &str, bytes: &[u8]) -> Result<Value, String> {
    let value: Value = serde_json::from_slice(bytes).map_err(|e| e.to_string())?;
    ordered(&value, ROOT_FIELDS)?;
    ordered(&value["properties"], PROPERTY_FIELDS)?;
    ordered(&value["properties"]["countryName"], NAME_FIELDS)?;
    ordered(
        &value["properties"]["signatureAlgorithms"],
        &["transaction", "finality"],
    )?;
    let entry = cc58::REGISTRY
        .iter()
        .find(|e| e.properties.country_code == country)
        .ok_or("国家没有CC58登记")?;
    let expected = serde_json::to_value(entry).map_err(|e| e.to_string())?;
    for key in ["description", "name", "id", "chainType", "protocolId"] {
        if value[key] != expected[key] {
            return Err(format!("链规{key}与登记不一致"));
        }
    }
    for (key, expected) in expected["properties"].as_object().ok_or("登记属性无效")? {
        if value["properties"][key] != *expected {
            return Err(format!("链规properties.{key}与登记不一致"));
        }
    }
    for key in ["website", "rpcUrl", "bootstrapUrl", "apiUrl", "mediaUrl"] {
        let item = &value["properties"][key];
        if !item.is_null() {
            let url = url::Url::parse(item.as_str().ok_or("服务地址不是字符串")?)
                .map_err(|_| "服务地址无效")?;
            if url.scheme() != "https"
                || !url.username().is_empty()
                || url.password().is_some()
                || url.query().is_some()
                || url.fragment().is_some()
            {
                return Err("服务地址必须为无凭据的HTTPS".into());
            }
        }
    }
    let enabled = value["properties"]["enabled"]
        .as_bool()
        .ok_or("国家启用标记无效")?;
    if !value["bootNodes"].is_array() || !value["codeSubstitutes"].is_object() {
        return Err("启动配置无效".into());
    }
    if enabled {
        ordered(&value["genesis"], &["runtimeGenesis"])?;
        ordered(&value["genesis"]["runtimeGenesis"], &["code", "patch"])?;
        let code = value["genesis"]["runtimeGenesis"]["code"]
            .as_str()
            .and_then(|s| s.strip_prefix("0x"))
            .ok_or("完整创世二进制缺失")?;
        if code.is_empty()
            || hex::decode(code).is_err()
            || !value["genesis"]["runtimeGenesis"]["patch"].is_object()
        {
            return Err("完整创世配置无效".into());
        }
        let header = genesis_header(&value)?;
        let mut hash = Blake2bVar::new(32).map_err(|e| e.to_string())?;
        hash.update(&header);
        let mut out = [0; 32];
        hash.finalize_variable(&mut out)
            .map_err(|e| e.to_string())?;
        if value["properties"]["genesisHash"] != format!("0x{}", hex::encode(out)) {
            return Err("创世头与登记锚不一致".into());
        }
        let set = value["lightSyncState"]["grandpaAuthoritySet"]
            .as_str()
            .and_then(|s| s.strip_prefix("0x"))
            .ok_or("GRANDPA集合缺失")?;
        if set.is_empty() || hex::decode(set).is_err() {
            return Err("GRANDPA集合无效".into());
        }
    } else if !value["genesis"].is_null()
        || !value["lightSyncState"].is_null()
        || !value["bootNodes"].as_array().unwrap().is_empty()
    {
        return Err("未部署国家不能伪造创世或同步锚".into());
    }
    Ok(value)
}

fn genesis_header(value: &Value) -> Result<Vec<u8>, String> {
    let encoded = value["lightSyncState"]["finalizedBlockHeader"]
        .as_str()
        .and_then(|s| s.strip_prefix("0x"))
        .ok_or("创世头缺失")?;
    let header = hex::decode(encoded).map_err(|_| "创世头编码无效")?;
    if header.len() < 98 || header[..32] != [0; 32] || header[32] != 0 {
        return Err("同步锚必须为完整块0头".into());
    }
    Ok(header)
}

/// 状态根直接读取同一文件中的创世头，不维护第二个创世格式。 / Read the state root from the same genesis header.
pub fn state_root(value: &Value) -> Result<String, String> {
    Ok(format!(
        "0x{}",
        hex::encode(&genesis_header(value)?[33..65])
    ))
}

/// 仅向交付目录输出源文件原字节。 / Export original bytes into a distribution directory.
pub fn export(directory: &Path) -> Result<(), String> {
    // 交付不能覆盖权威源或任何已有资源现场。 / Never overwrite the authoritative source or an existing delivery.
    if directory.exists()
        && std::fs::read_dir(directory)
            .map_err(|e| e.to_string())?
            .next()
            .is_some()
    {
        return Err("完整链规交付目录必须为空".into());
    }
    for (country, bytes) in FILES {
        parse(country, bytes)?;
    }
    std::fs::create_dir_all(directory).map_err(|e| e.to_string())?;
    for (country, bytes) in FILES {
        std::fs::write(
            directory.join(format!(
                "citizenchain-{}.json",
                country.to_ascii_lowercase()
            )),
            bytes,
        )
        .map_err(|e| e.to_string())?;
    }
    Ok(())
}

#[cfg(test)]
#[path = "../tests.rs"]
mod tests;
