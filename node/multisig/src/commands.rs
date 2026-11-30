//! 多签转账 Tauri 命令。 / Sign more transfer Tauri orders.

// Tauri IPC 参数对应扫码多签协议字段，必须保持既有逐字段调用契约。 / The Tauri IPC parameter corresponds to the multi-sign agreement field, and the existing field-by-field call contract must be maintained.
#![allow(clippy::too_many_arguments)]
use tauri::AppHandle;

/// 构建多签转账提案签名请求 QR JSON（需要节点运行）。 / Build a multi-sign transfer proposal signature request QR JSON (requering node operation).
#[tauri::command]
pub async fn build_multisig_transfer_request(
    app: AppHandle,
    signer_public_key: String,
    actor_cid_number: String,
    proposer_role_code: String,
    institution_account_id: String,
    beneficiary_cc58_address: String,
    amount_yuan: f64,
    remark: String,
) -> Result<nodeclient::signing::VoteSignRequestResult, String> {
    let status = nodecontrol::identity::current_status(&app)?;
    if !status.running {
        return Err("节点未运行，无法构建签名请求".to_string());
    }
    tauri::async_runtime::spawn_blocking(move || {
        crate::signing::build_propose_transfer_sign_request(
            &signer_public_key,
            &actor_cid_number,
            &proposer_role_code,
            &institution_account_id,
            &beneficiary_cc58_address,
            amount_yuan,
            &remark,
        )
    })
    .await
    .map_err(|e| format!("build multisig transfer request task failed: {e}"))?
}

/// 验证签名响应并提交多签转账提案。 / Verify the signature response and submit the multi-signature transfer proposal.
#[tauri::command]
pub async fn submit_multisig_transfer(
    app: AppHandle,
    request_id: String,
    expected_public_key: String,
    expected_payload_hash: String,
    actor_cid_number: String,
    proposer_role_code: String,
    institution_account_id: String,
    beneficiary_cc58_address: String,
    amount_yuan: f64,
    remark: String,
    sign_nonce: u32,
    sign_block_number: u64,
    response_json: String,
) -> Result<nodeclient::signing::VoteSubmitResult, String> {
    let status = nodecontrol::identity::current_status(&app)?;
    if !status.running {
        return Err("节点未运行，无法提交提案".to_string());
    }
    tauri::async_runtime::spawn_blocking(move || {
        let amount_fen = (amount_yuan * 100.0).round() as u128;
        let beneficiary_bytes =
            nodeclient::signing::resolve_recipient_account_id(&beneficiary_cc58_address)?;
        let remark_bytes = remark.as_bytes();
        let institution_account_id =
            crate::account::institution_account_from_id(&institution_account_id)?;
        let call_data = crate::signing::build_transfer_call_data(
            &actor_cid_number,
            &proposer_role_code,
            &institution_account_id,
            &beneficiary_bytes,
            amount_fen,
            remark_bytes,
        )?;

        nodeclient::signing::verify_and_submit(
            &request_id,
            &expected_public_key,
            &expected_payload_hash,
            &call_data,
            sign_nonce,
            sign_block_number,
            &response_json,
        )
    })
    .await
    .map_err(|e| format!("submit multisig transfer task failed: {e}"))?
}

/// 构建安全基金转账提案签名请求 QR JSON（需要节点运行）。 / Build safety fund transfer proposal signature request QR JSON (requering node execution).
#[tauri::command]
pub async fn build_multisig_safety_fund_request(
    app: AppHandle,
    signer_public_key: String,
    actor_cid_number: String,
    proposer_role_code: String,
    institution_account_id: String,
    beneficiary_cc58_address: String,
    amount_yuan: f64,
    remark: String,
) -> Result<nodeclient::signing::VoteSignRequestResult, String> {
    let status = nodecontrol::identity::current_status(&app)?;
    if !status.running {
        return Err("节点未运行，无法构建签名请求".to_string());
    }
    tauri::async_runtime::spawn_blocking(move || {
        crate::signing::build_propose_safety_fund_sign_request(
            &signer_public_key,
            &actor_cid_number,
            &proposer_role_code,
            &institution_account_id,
            &beneficiary_cc58_address,
            amount_yuan,
            &remark,
        )
    })
    .await
    .map_err(|e| format!("build multisig safety fund request task failed: {e}"))?
}

/// 验证签名响应并提交安全基金转账提案。 / Verify the signature response and submit the safety fund transfer proposal.
#[tauri::command]
pub async fn submit_multisig_safety_fund(
    app: AppHandle,
    request_id: String,
    expected_public_key: String,
    expected_payload_hash: String,
    actor_cid_number: String,
    proposer_role_code: String,
    institution_account_id: String,
    beneficiary_cc58_address: String,
    amount_yuan: f64,
    remark: String,
    sign_nonce: u32,
    sign_block_number: u64,
    response_json: String,
) -> Result<nodeclient::signing::VoteSubmitResult, String> {
    let status = nodecontrol::identity::current_status(&app)?;
    if !status.running {
        return Err("节点未运行，无法提交提案".to_string());
    }
    tauri::async_runtime::spawn_blocking(move || {
        let call_data = crate::signing::build_safety_fund_call_data(
            &actor_cid_number,
            &proposer_role_code,
            &institution_account_id,
            &beneficiary_cc58_address,
            amount_yuan,
            &remark,
        )?;
        nodeclient::signing::verify_and_submit(
            &request_id,
            &expected_public_key,
            &expected_payload_hash,
            &call_data,
            sign_nonce,
            sign_block_number,
            &response_json,
        )
    })
    .await
    .map_err(|e| format!("submit multisig safety fund task failed: {e}"))?
}

/// 构建手续费划转提案签名请求。 / Construction fee transfer proposal signature request.
#[tauri::command]
pub async fn build_multisig_sweep_request(
    app: AppHandle,
    signer_public_key: String,
    actor_cid_number: String,
    proposer_role_code: String,
    institution_account_id: String,
    amount_yuan: f64,
) -> Result<nodeclient::signing::VoteSignRequestResult, String> {
    let status = nodecontrol::identity::current_status(&app)?;
    if !status.running {
        return Err("节点未运行".to_string());
    }
    tauri::async_runtime::spawn_blocking(move || {
        crate::signing::build_propose_sweep_sign_request(
            &signer_public_key,
            &actor_cid_number,
            &proposer_role_code,
            &institution_account_id,
            amount_yuan,
        )
    })
    .await
    .map_err(|e| format!("build multisig sweep failed: {e}"))?
}

/// 验证签名并提交手续费划转提案。 / Verify the signature and submit the transfer proposal for handling fees.
#[tauri::command]
pub async fn submit_multisig_sweep(
    app: AppHandle,
    request_id: String,
    expected_public_key: String,
    expected_payload_hash: String,
    actor_cid_number: String,
    proposer_role_code: String,
    institution_account_id: String,
    amount_yuan: f64,
    sign_nonce: u32,
    sign_block_number: u64,
    response_json: String,
) -> Result<nodeclient::signing::VoteSubmitResult, String> {
    let status = nodecontrol::identity::current_status(&app)?;
    if !status.running {
        return Err("节点未运行".to_string());
    }
    tauri::async_runtime::spawn_blocking(move || {
        let call_data = crate::signing::build_sweep_call_data(
            &actor_cid_number,
            &proposer_role_code,
            &institution_account_id,
            amount_yuan,
        )?;
        nodeclient::signing::verify_and_submit(
            &request_id,
            &expected_public_key,
            &expected_payload_hash,
            &call_data,
            sign_nonce,
            sign_block_number,
            &response_json,
        )
    })
    .await
    .map_err(|e| format!("submit multisig sweep failed: {e}"))?
}
