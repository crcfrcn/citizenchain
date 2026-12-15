//! 桌面只调用所属跨链业务，复用钱包事实、设备认证与通用签名会话。 / Desktop calls use exchange business with existing wallet facts, device authentication, and signing sessions.
use crate::{chain::*, transaction::Prepared};
use codec::{DecodeAll, Encode};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sp_core::H256;
use sp_runtime::{traits::Header as _, AccountId32};
use std::str::FromStr;
use std::time::Duration;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum Operation {
    Transfer {
        destination: String,
        issuer: String,
        recipient: String,
        amount: String,
        expires_at: u64,
    },
    Swap {
        input: Option<u32>,
        output: Option<u32>,
        amount: String,
        limit: String,
        exact_output: bool,
    },
}

pub fn prepare_operation(
    url: &str,
    account: H256,
    operation: Operation,
) -> Result<Prepared, String> {
    match operation {
        Operation::Transfer {
            destination,
            issuer,
            recipient,
            amount,
            expires_at,
        } => {
            let destination = hash(&destination)?;
            crate::transfer::commands::prepare(
                url,
                account,
                destination,
                hash(&issuer)?,
                recipient_account(url, destination, &recipient)?,
                number(&amount)?,
                expires_at,
            )
        }
        Operation::Swap {
            input,
            output,
            amount,
            limit,
            exact_output,
        } => crate::crosschain::commands::prepare(
            url,
            account,
            input,
            output,
            number(&amount)?,
            number(&limit)?,
            exact_output,
        ),
    }
}
fn number(raw: &str) -> Result<u128, String> {
    raw.parse::<u128>()
        .map_err(|_| "金额必须为最小单位非负整数".into())
}
fn hash(raw: &str) -> Result<H256, String> {
    H256::from_str(raw).map_err(|_| "链或账户身份须为32字节hex".into())
}
/// CC58 校验所选链前缀；以太坊映射只读与所选创世一致的目标端点。 / Validate the selected chain prefix and read Ethereum mappings only from its verified endpoint.
fn recipient_account(url: &str, destination: H256, raw: &str) -> Result<H256, String> {
    let mut target: Option<Endpoint> = None;
    nodeclient::signing::resolve_recipient_for_chain(
        raw,
        || {
            if hash_at(url, 0)? == destination {
                return Ok(nodedesktop::constants::CC58_PREFIX);
            }
            cc58::REGISTRY
                .iter()
                .find(|entry| runtime::crosschain::RegisteredNetwork::from_entry(entry)
                    .is_some_and(|network| network.genesis == destination))
                .map(|entry| entry.properties.cc58_format)
                .ok_or_else(|| "目标链缺少已登记的 CC58 前缀".into())
        },
        |method, params| {
            if target.is_none() {
                let target_url = if hash_at(url, 0)? == destination {
                    url.to_owned()
                } else {
                    registered_rpc(destination)?
                };
                target = Some(Endpoint::expected(&target_url, destination)?);
            }
            rpc(&target.as_ref().expect("已验证目标端点").url, method, params)
        },
    )
    .map(H256::from)
}
fn wallet(
    app: &tauri::AppHandle,
    account: H256,
    mode: Option<nodeonchain::wallet::SignMode>,
) -> Result<nodeonchain::wallet::Wallet, String> {
    let store = nodeonchain::commands::get_wallets(app.clone())?;
    store
        .wallets
        .into_iter()
        .find(|w| {
            hash(&w.account_id).ok() == Some(account) && mode.is_none_or(|m| w.sign_mode == m)
        })
        .ok_or_else(|| "账户不在当前国家钱包目录中，或签名方式不符".into())
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Asset {
    pub origin: H256,
    pub id: Option<u32>,
    pub country: String,
    pub symbol: String,
    pub decimals: u8,
    pub balance: String,
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Peer {
    pub genesis: H256,
    pub country: String,
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct State {
    pub genesis: H256,
    pub country: String,
    pub assets: Vec<Asset>,
    pub peers: Vec<Peer>,
    pub timestamp: u64,
}

fn keys(url: &str, prefix: &[u8], at: H256) -> Result<Vec<Vec<u8>>, String> {
    let mut result = Vec::new();
    let mut start: Option<String> = None;
    loop {
        let page: Vec<String> = serde_json::from_value(rpc(
            url,
            "state_getKeysPaged",
            json!([format!("0x{}", hex::encode(prefix)), 256, start, at]),
        )?)
        .map_err(|e| e.to_string())?;
        if page.is_empty() {
            break;
        }
        if start
            .as_ref()
            .is_some_and(|s| page.first().is_some_and(|key| key <= s))
        {
            return Err("存储分页未前进".into());
        }
        start = page.last().cloned();
        let last = page.len() < 256;
        for key in page {
            let raw = unhex(&json!(key))?;
            if !raw.starts_with(prefix) {
                return Err("存储分页前缀不符".into());
            }
            result.push(raw);
        }
        if last {
            break;
        }
    }
    Ok(result)
}
fn prefix(pallet: &str, item: &str) -> Vec<u8> {
    [
        sp_crypto_hashing::twox_128(pallet.as_bytes()),
        sp_crypto_hashing::twox_128(item.as_bytes()),
    ]
    .concat()
}
fn symbol(country: &str) -> Result<String, String> {
    cc58::REGISTRY
        .iter()
        .find(|e| e.properties.country_code == country)
        .and_then(|e| e.properties.token_symbol)
        .map(str::to_owned)
        .ok_or_else(|| "登记表缺少货币符号".into())
}

pub fn state(url: &str, account: H256) -> Result<State, String> {
    let endpoint = Endpoint::new(url)?;
    let at = finalized(url)?;
    let descriptor = read::<runtime::crosschain::Descriptor>(
        url,
        &runtime::crosschain::LocalDescriptor::<runtime::Runtime>::hashed_key(),
        at,
    )?
    .ok_or("本链尚未启用跨链模块")?;
    let country = String::from_utf8(descriptor.country.to_vec()).map_err(|e| e.to_string())?;
    let who = AccountId32::new(*account.as_fixed_bytes());
    let info = read::<frame_system::AccountInfo<u32, pallet_balances::AccountData<u128>>>(
        url,
        &frame_system::Account::<runtime::Runtime>::hashed_key_for(&who),
        at,
    )?;
    let mut assets = vec![Asset {
        origin: endpoint.genesis,
        id: None,
        country: country.clone(),
        symbol: symbol(&country)?,
        decimals: descriptor.decimals,
        balance: info.map_or(0, |i| i.data.free).to_string(),
    }];
    let mut peers = Vec::new();
    for key in keys(url, &prefix("CrossChain", "Peers"), at)? {
        let genesis = H256::decode_all(&mut key.get(48..).ok_or("链登记键无效")?)
            .map_err(|e| e.to_string())?;
        if read::<H256>(
            url,
            &runtime::crosschain::VerifiedRegistrations::<runtime::Runtime>::hashed_key_for(
                genesis,
            ),
            at,
        )?
        .is_none()
        {
            continue;
        }
        let Some(peer) = read::<runtime::crosschain::Descriptor>(url, &key, at)? else {
            continue;
        };
        let code = String::from_utf8(peer.country.to_vec()).map_err(|e| e.to_string())?;
        peers.push(Peer {
            genesis,
            country: code.clone(),
        });
        if let Some(id) = read::<u32>(
            url,
            &runtime::crosschain::ForeignAssets::<runtime::Runtime>::hashed_key_for(genesis),
            at,
        )? {
            let holding = read::<pallet_assets::AssetAccount<u128, u128, (), AccountId32>>(
                url,
                &pallet_assets::Account::<runtime::Runtime>::hashed_key_for(id, &who),
                at,
            )?;
            assets.push(Asset {
                origin: genesis,
                id: Some(id),
                country: code.clone(),
                symbol: symbol(&code)?,
                decimals: peer.decimals,
                balance: holding.map_or(0, |a| a.balance).to_string(),
            });
        }
    }
    // 候选国家来自本地完整登记；只在用户实际选中后联网验真，不探测国家组合。
    peers = cc58::REGISTRY
        .iter()
        .filter_map(|entry| {
            let network = runtime::crosschain::RegisteredNetwork::from_entry(entry)?;
            if network.genesis == endpoint.genesis
                || !entry
                    .properties
                    .rpc_url
                    .is_some_and(|u| u.starts_with("https://"))
            {
                return None;
            }
            Some(Peer {
                genesis: network.genesis,
                country: entry.properties.country_code.to_string(),
            })
        })
        .collect();
    let timestamp = read::<u64>(url, &prefix("Timestamp", "Now"), at)?.ok_or("缺少链上时间")?;
    peers.sort_by(|a, b| a.country.cmp(&b.country));
    Ok(State {
        genesis: endpoint.genesis,
        country,
        assets,
        peers,
        timestamp,
    })
}

#[tauri::command]
pub async fn exchange_state(account_id: String) -> Result<State, String> {
    tauri::async_runtime::spawn_blocking(move || {
        state(&nodedesktop::rpc::local_rpc_http_url()?, hash(&account_id)?)
    })
    .await
    .map_err(|_| "链状态查询任务失败")?
}
#[tauri::command]
pub async fn exchange_quote(
    input: Option<u32>,
    output: Option<u32>,
    amount: String,
    exact_output: bool,
) -> Result<crate::crosschain::Quote, String> {
    tauri::async_runtime::spawn_blocking(move || {
        crate::crosschain::quote(
            &nodedesktop::rpc::local_rpc_http_url()?,
            input,
            output,
            number(&amount)?,
            exact_output,
        )
    })
    .await
    .map_err(|_| "兑换报价任务失败")?
}
#[tauri::command]
pub async fn exchange_prepare(
    app: tauri::AppHandle,
    account_id: String,
    operation: Operation,
) -> Result<Prepared, String> {
    let account = hash(&account_id)?;
    wallet(&app, account, None)?;
    let url = nodedesktop::rpc::local_rpc_http_url()?;
    let read_url = url.clone();
    let genesis =
        tauri::async_runtime::spawn_blocking(move || Endpoint::new(&read_url).map(|e| e.genesis))
            .await
            .map_err(|e| e.to_string())??;
    let service = crate::transaction::Service::get(genesis)?;
    if let Operation::Transfer {
        destination,
        issuer,
        ..
    } = &operation
    {
        service
            .prepare_routes(hash(destination)?, hash(issuer)?)
            .await?;
    }
    tauri::async_runtime::spawn_blocking(move || prepare_operation(&url, account, operation))
        .await
        .map_err(|_| "交易制备任务失败")?
}

/// 桌面冷签在阻塞任务核对本机RPC快照；热签宿主使用签名锁内快照。 / Desktop cold signing checks local RPC in blocking tasks; hot hosts validate inside the signing lock.
fn validate_local(request: &Prepared) -> Result<runtime::RuntimeCall, String> {
    crate::transaction::validate_request(&nodedesktop::rpc::local_rpc_http_url()?, request)
}

#[tauri::command]
pub async fn exchange_submit_hot(
    app: tauri::AppHandle,
    request: Prepared,
    unlock_password: String,
) -> Result<Value, String> {
    wallet(
        &app,
        request.account,
        Some(nodeonchain::wallet::SignMode::Hot),
    )?;
    let unlock = nodedesktop::security::ensure_unlock_password(&unlock_password)?;
    nodecontrol::password::verify_device_login_password(&app, unlock)?;
    drop(unlock_password);
    let service = crate::transaction::Service::get(request.genesis)?;
    if let Some(hash) = service.existing(&request)? {
        return service.wait(&hash).await;
    }
    let saved_service = service.clone();
    let saved_request = request.clone();
    let submitted = tauri::async_runtime::spawn_blocking(move || {
        let token = nodedesktop::security::issue_miner_transfer_token()?;
        let result = nodedesktop::rpc::rpc_post(
            "exchange_submitMiner",
            json!([request, token]),
            Duration::from_secs(60),
            nodedesktop::constants::RPC_RESPONSE_LIMIT_SMALL,
        );
        nodedesktop::security::revoke_miner_transfer_token(&token);
        // 广播应答丢失不代表资金失败；持久日志保留了确切交易。
        match saved_service.existing(&saved_request)? {
            Some(hash) => Ok::<String, String>(hash),
            None => {
                let value = result?;
                value["txHash"]
                    .as_str()
                    .map(str::to_string)
                    .ok_or_else(|| "热签提交没有交易身份".into())
            }
        }
    })
    .await
    .map_err(|_| "热签提交任务失败")??;
    service.wait(&submitted).await
}

#[tauri::command]
pub async fn exchange_cold_request(
    app: tauri::AppHandle,
    request: Prepared,
) -> Result<nodeclient::signing::VoteSignRequestResult, String> {
    let wallet = wallet(
        &app,
        request.account,
        Some(nodeonchain::wallet::SignMode::Cold),
    )?;
    tauri::async_runtime::spawn_blocking(move || {
        let call = validate_local(&request)?;
        let bytes =
            hex::decode(wallet.account_id.trim_start_matches("0x")).map_err(|e| e.to_string())?;
        let session = nodeclient::signing::build_sign_request_from_call_data(
            &wallet.account_id,
            &bytes,
            &call.encode(),
        )?;
        crate::transaction::validate_cold_context(
            &request,
            session.sign_nonce,
            &session.expected_payload_hash,
        )?;
        Ok(session)
    })
    .await
    .map_err(|_| "冷签请求任务失败")?
}
#[tauri::command]
pub async fn exchange_submit_cold(
    app: tauri::AppHandle,
    request: Prepared,
    request_id: String,
    expected_payload_hash: String,
    call_data_hex: String,
    sign_nonce: u32,
    sign_block_number: u64,
    response_json: String,
) -> Result<Value, String> {
    let wallet = wallet(
        &app,
        request.account,
        Some(nodeonchain::wallet::SignMode::Cold),
    )?;
    let service = crate::transaction::Service::get(request.genesis)?;
    if let Some(hash) = service.existing(&request)? {
        return service.wait(&hash).await;
    }
    let saved_service = service.clone();
    let submitted = tauri::async_runtime::spawn_blocking(move || {
        crate::transaction::validate_cold_context(&request, sign_nonce, &expected_payload_hash)?;
        let call = validate_local(&request)?;
        if hex::decode(call_data_hex.trim_start_matches("0x")).map_err(|e| e.to_string())?
            != call.encode()
        {
            return Err("冷签调用与制备交易不一致".into());
        }
        let at = finalized(&saved_service.local_url)?;
        let from = *header(&saved_service.local_url, at)?.number();
        let mut saved = None;
        let result = nodeclient::signing::verify_and_submit_with_handoff(
            &request_id,
            &wallet.account_id,
            &expected_payload_hash,
            &call.encode(),
            sign_nonce,
            sign_block_number,
            &response_json,
            |encoded| {
                saved = Some(saved_service.track(&request, encoded, from)?);
                Ok(())
            },
        );
        if let Some(hash) = saved {
            return Ok(hash);
        }
        if let Some(hash) = saved_service.existing(&request)? {
            return Ok(hash);
        }
        result.map(|r| r.tx_hash)
    })
    .await
    .map_err(|_| "冷签提交任务失败")??;
    service.wait(&submitted).await
}

#[tauri::command]
pub async fn exchange_status(
    urls: Vec<String>,
    source: H256,
    nonce: String,
) -> Result<Value, String> {
    let _ = urls; // 保留旧参数形状，但不接受界面指定的网络入口。
    let service = crate::transaction::Service::get(source)?;
    tauri::async_runtime::spawn_blocking(move || {
        crate::transfer::tasks::selected_status(
            &service,
            nonce.parse::<u64>().map_err(|_| "消息序号无效")?,
        )
    })
    .await
    .map_err(|_| "跨链状态查询任务失败")?
}
#[tauri::command]
pub async fn exchange_result(tx_hash: String) -> Result<Value, String> {
    tauri::async_runtime::spawn_blocking(move||{
        let url=nodedesktop::rpc::local_rpc_http_url()?;let transaction=hash(&tx_hash)?;
        let genesis=Endpoint::new(&url)?.genesis;
        if let Ok(service)=crate::transaction::Service::get(genesis) {
            if let Some(result)=service.result(&tx_hash)? {return Ok(result);}
        }
        let mut at=finalized(&url)?;
        // 只读有界最终块扫描，不重发。 / Bounded finalized scanning never resubmits transactions.
        for _ in 0..256 {
            let block=rpc(&url,"chain_getBlock",json!([at]))?;
            let body=block["block"]["extrinsics"].as_array().ok_or("区块交易列表无效")?;
            for (index,raw) in body.iter().enumerate(){let bytes=unhex(raw)?;let ext=sp_runtime::OpaqueExtrinsic::decode_all(&mut bytes.as_slice()).map_err(|e|e.to_string())?;if sp_crypto_hashing::blake2_256(&ext.encode())==*transaction.as_fixed_bytes(){
                let succeeded=execution_succeeded(&url,at,index as u32)?;
                let packet=sent_at(&url,at,index as u32)?;
                return Ok(json!({"state":if !succeeded{"failed"}else if packet.is_some(){"pending"}else{"finalized"},"error":if succeeded{None}else{Some("链上执行失败")},"packet":packet.map(|id|json!({"source":id.source,"nonce":id.nonce.to_string()})),"finalizedBlock":at}));
            }}
            let head=header(&url,at)?;if *head.number()==0{break;}at=*head.parent_hash();
        }
        Ok(json!({"state":"pending"}))
    }).await.map_err(|_|"交易结果查询任务失败")?
}

#[cfg(test)]
#[test]
fn ethereum_recipient_never_reads_source_mapping_when_target_is_unavailable() {
    let source = H256::repeat_byte(1);
    let target = H256::repeat_byte(2);
    crate::chain::testing::with_networks(vec![(target, "https://isolated-target".into())], || {
        crate::chain::testing::with_rpc(
            move |url, method, _| {
                assert_eq!(method, "chain_getBlockHash");
                match url {
                    "https://isolated-source" => Ok(json!(source)),
                    "https://isolated-target" => Err("隔离目标不可用".into()),
                    _ => panic!("未选择的链"),
                }
            },
            || {
                assert_eq!(
                    recipient_account("https://isolated-source", target, "0xde709f2102306220921060314715629080e2fb77"),
                    Err("隔离目标不可用".into())
                );
            },
        );
    });
}

#[cfg(test)]
#[test]
fn ethereum_recipient_reads_the_selected_chain_at_one_finalized_block() {
    let source = H256::repeat_byte(1);
    let header = runtime::crosschain::proof::ChainHeader::new(
        0, H256::repeat_byte(2), H256::repeat_byte(3), H256::zero(), Default::default(),
    );
    let target = header.hash();
    let finalized = H256::repeat_byte(4);
    let account = H256::repeat_byte(5);
    let address = "0xde709f2102306220921060314715629080e2fb77";
    let mut key = nodedesktop::storage::prefix(b"Revive", b"OriginalAccount");
    key.extend(hex::decode(&address[2..]).unwrap());
    crate::chain::testing::with_networks(vec![(target, "https://isolated-target".into())], || {
        crate::chain::testing::with_rpc(
            move |url, method, params| match (url, method) {
                ("https://isolated-source", "chain_getBlockHash") => Ok(json!(source)),
                ("https://isolated-target", "chain_getBlockHash") => Ok(json!(target)),
                ("https://isolated-target", "chain_getHeader") => {
                    assert_eq!(params, json!([target]));
                    Ok(json!(header))
                }
                ("https://isolated-target", "chain_getFinalizedHead") => Ok(json!(finalized)),
                ("https://isolated-target", "state_getMetadata") => {
                    assert_eq!(params, json!([finalized]));
                    Ok(json!(format!("0x{}", hex::encode(runtime::Runtime::metadata().encode()))))
                }
                ("https://isolated-target", "state_getStorage") => {
                    assert_eq!(params, json!([format!("0x{}", hex::encode(&key)), finalized]));
                    Ok(json!(account))
                }
                _ => panic!("未选择的端点或方法: {url} {method}"),
            },
            || assert_eq!(recipient_account("https://isolated-source", target, address), Ok(account)),
        );
    });
}
