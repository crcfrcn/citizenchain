//! 验证协议注册与跨端产物一致。 / Verify registry and generated client consistency.

#![allow(clippy::expect_used, clippy::unwrap_used)]

use qr_protocol::export::{
    export_qr_bodies_dart, export_qr_bodies_rust, export_qr_bodies_typescript,
    export_registry_dart, export_registry_json,
};
use qr_protocol::registry::{actions, fields, kinds, reject_reasons, SigningCategory};
use std::collections::HashSet;
use std::fs;
use std::path::Path;

/// 条件字段只允许豁免解码器实际输出的键。 / Exempt conditional fields only when the decoder emits them.
const DECODER_ONLY_FIELDS: &[&str] = &[
    "login_scope", // 银行专用，原有登录不要求此字段。
    "payer_cid",
    "block_hash",
    "issued_at",
    "transaction_hash",
    "transaction_signer",
    "authorization_expires_at",
    "birth_date",
    "executive_cid_number",
    "legislature_cid_number",
    "parent_cid_number",
    "personal_account_id",
    "spec_version",
    "transaction_version",
    "town_code", // 公民身份变更仍解码镇码。
    "institution_code", // 本地岗位授权从已签原文读取机构码。
];

const REMOVED_AMBIGUOUS_ACCOUNT_FIELDS: &[&str] = &[
    "wallet_account",
    "admin_account",
    "owner_account",
    "signer_pubkey",
    "credential_signer_pubkey",
    "actor_pubkey",
    "admin_pubkey",
    "operator_account",
    "target_account",
    "institution_account",
    "personal_account",
    "execution_account",
    "funding_account",
    "operation_fee_payer",
    "execution_fee_payer",
    "fee_payer",
    "beneficiary",
    "beneficiary_account_id",
    "from",
    "to",
    "who",
    "offbank_main",
    "new_offbank",
    "account",
    "address",
];

#[test]
fn actions_have_unique_keys_codes_and_chinese_labels() {
    let actions = actions().expect("actions.yaml 必须可解析");
    let mut keys = HashSet::new();
    let mut codes = HashSet::new();

    for action in actions {
        assert!(
            keys.insert(action.action_key.clone()),
            "action_key 重复: {}",
            action.action_key
        );
        assert!(
            codes.insert(action.action_code),
            "action_code 重复: 0x{:04x}",
            action.action_code
        );
        assert!(
            !action.action_label_zh.trim().is_empty(),
            "{} 缺少中文动作名",
            action.action_key
        );
        assert!(
            !action.decoder.trim().is_empty(),
            "{} 缺少 decoder",
            action.action_key
        );
        assert_eq!(
            action.qr_kind, "sign_request",
            "{} 不能新增登录专用或业务专用 QR kind",
            action.action_key
        );
    }
}

#[test]
fn retired_node_deployment_action_is_unregistered() {
    assert!(qr_protocol::registry::action_by_code(16).is_err());
    assert!(qr_protocol::registry::action_by_key("node_deploy").is_err());
}

/// 配置摘要只属于公民服务端专用冷签动作。 / Only the dedicated CitizenServe action carries the configuration digest.
#[test]
fn citizenserve_cloudflare_publish_requires_final_configuration_digest() {
    let entries = actions().expect("动作登记可解析");
    let dedicated = entries
        .iter()
        .find(|row| row.action_key == "citizenserve_cloudflare_publish")
        .expect("公民服务端发布动作已登记");
    let shared = entries
        .iter()
        .find(|row| row.action_key == "publish")
        .expect("共用发布动作已登记");
    assert_eq!(dedicated.action_code, 17);
    assert_eq!(dedicated.signing_category, SigningCategory::Publish);
    assert!(dedicated
        .required_fields
        .contains(&"config_sha256".to_string()));
    assert!(!shared
        .required_fields
        .contains(&"config_sha256".to_string()));
}

/// 自助占号登记唯一的 Runtime 调用 5。 / Register a single Runtime call-5 action for self-reservation.
#[test]
fn self_occupy_cid_is_a_full_chain_transaction() {
    let entries = actions().expect("动作登记可解析");
    let action = entries
        .iter()
        .find(|a| a.action_code == 0x0a05)
        .expect("自助占号已登记");
    assert_eq!(action.action_key, "self_occupy_cid");
    assert_eq!(action.call.as_deref(), Some("self_occupy_cid"));
    assert_eq!(action.kind, qr_protocol::registry::ActionKind::ChainCall);
    assert!(!action.hash_only_allowed);
    assert_eq!(action.required_fields, vec!["cid_number"]);
}

/// 操作确认沿用载荷中的 account_id。 / Confirmation uses the payload’s account_id.
#[test]
fn onstate_confirmation_exports_the_existing_account_id_field() {
    let generated: serde_json::Value =
        serde_json::from_str(&export_registry_json().expect("原注册表生成器可导出JSON"))
            .expect("生成JSON可解析");
    let action = generated["actions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|action| action["action_code"] == 3)
        .expect("原动作3存在");
    assert_eq!(action["action_key"], "onstate_confirm");
    assert_eq!(action["decoder"], "onstate_confirm");
    assert_eq!(action["hash_only_allowed"], false);
    assert_eq!(
        action["required_fields"],
        serde_json::json!([
            "action_type",
            "actor_cid_number",
            "actor_province_name",
            "account_id",
            "target",
            "before_hash",
            "after_hash",
        ])
    );
    let fields = generated["fields"].as_array().unwrap();
    assert!(fields
        .iter()
        .any(|field| field["field_key"] == "account_id"));
    assert!(!fields
        .iter()
        .any(|field| field["field_key"] == "actor_public_key"));
}

/// 自助换绑两阶段各有独立动作。 / The two self-rebinding stages have distinct actions.
#[test]
fn self_rebind_has_distinct_authorization_and_chain_transaction() {
    let entries = actions().expect("动作登记可解析");
    let authorization = entries
        .iter()
        .find(|row| row.action_key == "cid_rebind")
        .expect("原账户授权存在");
    assert_eq!(authorization.action_code, 19);
    assert_eq!(
        authorization.kind,
        qr_protocol::registry::ActionKind::OffbankSign
    );
    assert_eq!(
        authorization.signing_category,
        SigningCategory::OffbankAuth
    );
    assert!(!authorization.hash_only_allowed);
    assert_eq!(
        authorization.required_fields,
        vec![
            "genesis_hash",
            "cid_number",
            "current_account_id",
            "new_account_id",
            "slot",
            "expires_at",
        ]
    );
    let transaction = entries
        .iter()
        .find(|row| row.action_key == "self_rebind_cid_account_id")
        .expect("新账户交易存在");
    assert_eq!(transaction.action_code, 0x0a09);
    assert_eq!(
        transaction.kind,
        qr_protocol::registry::ActionKind::ChainCall
    );
    assert_eq!(transaction.pallet.as_deref(), Some("Identity"));
    assert_eq!(
        transaction.call.as_deref(),
        Some("self_rebind_cid_account_id")
    );
    assert_eq!(transaction.signing_category, SigningCategory::ChainTx);
    assert!(!transaction.hash_only_allowed);
    assert_eq!(
        transaction.required_fields,
        vec!["cid_number", "slot", "expires_at",]
    );
    assert_eq!(
        entries
            .iter()
            .find(|row| row.action_key == "citizen_rebind")
            .expect("注册局动作保留")
            .action_code,
        11
    );
    assert_eq!(
        entries
            .iter()
            .find(|row| row.action_key == "citizenserve_cloudflare_publish")
            .expect("发布动作保留")
            .action_code,
        17
    );
}

#[test]
fn required_fields_all_have_chinese_labels() {
    let actions = actions().expect("actions.yaml 必须可解析");
    let fields = fields().expect("fields.yaml 必须可解析");
    let field_keys: HashSet<_> = fields
        .iter()
        .map(|field| field.field_key.as_str())
        .collect();

    for action in actions {
        let mut seen = HashSet::new();
        for field_key in action.required_fields {
            assert!(seen.insert(field_key.clone()), "{} 重复审阅字段 {field_key}", action.action_key);
            assert!(
                field_keys.contains(field_key.as_str()),
                "{} required_fields 缺少中文字段登记: {}",
                action.action_key,
                field_key
            );
        }
    }
}

#[test]
fn review_fields_share_identity_and_recipient_labels() {
    let fields = fields().unwrap();
    for (key, label) in [
        ("cid_number", "身份CID号"),
        ("payer_cid", "付款方身份CID号"),
        ("recipient_kind", "收款主体类型"),
        ("recipient_account_id", "收款账户"),
    ] {
        let matches: Vec<_> = fields.iter().filter(|f| f.field_label_zh == label).collect();
        assert_eq!(matches.len(), 1, "{label} 只能有一个字段");
        assert_eq!(matches[0].field_key, key);
    }
    // 所有身份字段共用固定后缀，角色前缀不可省略或重复。
    for field in fields.iter().filter(|f| f.field_key.split('_').any(|part| part == "cid")) {
        let role = field.field_label_zh.strip_suffix("身份CID号").expect("身份字段缺少统一后缀");
        assert_eq!(role.is_empty(), field.field_key == "cid_number", "{}", field.field_key);
        assert!(!role.contains("CID") && !role.ends_with("身份") && !role.ends_with(' '));
    }
    assert!(!fields.iter().any(|f| f.field_key == "citizenpay_recipient_kind"));
}

#[test]
fn field_and_reject_reason_keys_are_unique_and_chinese() {
    let fields = fields().expect("fields.yaml 必须可解析");
    let mut field_keys = HashSet::new();
    for field in fields {
        assert!(
            field_keys.insert(field.field_key.clone()),
            "field_key 重复: {}",
            field.field_key
        );
        assert!(
            !field.field_label_zh.trim().is_empty(),
            "{} 缺少中文字段名",
            field.field_key
        );
    }

    let reasons = reject_reasons().expect("reject.yaml 必须可解析");
    let mut reason_keys = HashSet::new();
    for reason in reasons {
        assert!(
            reason_keys.insert(reason.reject_reason_key.clone()),
            "reject_reason_key 重复: {}",
            reason.reject_reason_key
        );
        assert!(
            !reason.reject_reason_zh.trim().is_empty(),
            "{} 缺少中文拒绝原因",
            reason.reject_reason_key
        );
    }
}

#[test]
fn removed_ambiguous_account_fields_cannot_return() {
    let actions = actions().expect("actions.yaml 必须可解析");
    for action in actions {
        for field_key in action.required_fields {
            assert!(
                !REMOVED_AMBIGUOUS_ACCOUNT_FIELDS.contains(&field_key.as_str()),
                "{} required_fields 恢复了已删除的含糊账户字段: {}",
                action.action_key,
                field_key
            );
        }
    }

    let fields = fields().expect("fields.yaml 必须可解析");
    for field in fields {
        assert!(
            !REMOVED_AMBIGUOUS_ACCOUNT_FIELDS.contains(&field.field_key.as_str()),
            "fields.yaml 恢复了已删除的含糊账户字段: {}",
            field.field_key
        );
    }
}

#[test]
fn hash_only_is_limited_to_runtime_upgrade() {
    let actions = actions().expect("actions.yaml 必须可解析");
    for action in actions {
        if action.hash_only_allowed {
            assert_eq!(
                action.signing_category,
                SigningCategory::RuntimeUpgrade,
                "{} 只有 Runtime 升级允许 hash-only",
                action.action_key
            );
            assert!(
                action.action_key.contains("runtime_upgrade")
                    || action.action_key == "developer_direct_upgrade",
                "{} 不是 Runtime 升级动作,不能 hash-only",
                action.action_key
            );
        }
    }
}

/// 拒绝没有动作或条件字段引用的中文标签。 / Reject labels unused by actions or conditional fields.
#[test]
fn fields_yaml_has_no_orphan_entries() {
    let actions = actions().expect("actions.yaml 必须可解析");
    let mut referenced = HashSet::new();
    for action in actions {
        for field_key in action.required_fields {
            referenced.insert(field_key);
        }
    }

    let fields = fields().expect("fields.yaml 必须可解析");
    for field in fields {
        assert!(
            referenced.contains(&field.field_key)
                || DECODER_ONLY_FIELDS.contains(&field.field_key.as_str()),
            "fields.yaml 存在孤儿字段中文名: {} — 没有任何 action 的 required_fields 引用它,\
             也不在 DECODER_ONLY_FIELDS 登记表内。删掉它,或先确认 decoder 确实发射后再登记。",
            field.field_key
        );
    }
}

// 用金标核对生成产物的完整字节。 / Compare complete generated bytes against golden digests.
fn generated_sha256(source: &str) -> Result<String, Box<dyn std::error::Error>> {
    use std::io::Write;
    use std::process::{Command, Stdio};
    let mut child = Command::new("node")
        .args(["-e", "const fs=require('node:fs'),crypto=require('node:crypto');process.stdout.write(crypto.createHash('sha256').update(fs.readFileSync(0)).digest('hex')); "])
        .stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::inherit()).spawn()?;
    child
        .stdin
        .take()
        .ok_or("金标输入通道缺失")?
        .write_all(source.as_bytes())?;
    let output = child.wait_with_output()?;
    let value = String::from_utf8(output.stdout)?;
    if !output.status.success()
        || value.len() != 64
        || !value.bytes().all(|b| b.is_ascii_hexdigit())
    {
        return Err("QR生成器金标摘要执行失败".into());
    }
    Ok(value)
}

#[test]
fn account_action_remains_registered() {
    let rows = actions().expect("actions.yaml");
    assert!(rows
        .iter()
        .any(|action| { action.action_code == 9 && action.action_key == "square_account_action" }));
}

#[test]
fn generated_dart_registries_are_current() {
    let expected = export_registry_dart().expect("Dart registry 必须可生成");
    assert_eq!(expected, include_str!("../lib/model.dart"));
    assert_eq!(
        generated_sha256(&expected).expect("Dart原消费者金标摘要"),
        "5d54fb65bee29b52253d580bbe9aa276641c422ec20cd599a1a37f869be59e32",
        "Dart 动作登记表必须与当前注册表一致"
    );
}

#[test]
fn voting_actions_use_current_coordinates_and_review_fields() {
    let rows = actions().expect("投票签名注册表可解析");
    assert!(rows.iter().all(|row| row.action_code != 0x1501));
    let decision = &["proposal_id", "approve"][..];
    let with_role = &["proposal_id", "voter_role_code", "approve"][..];
    for (code, pallet, call, fields) in [
        (0x1604, "CitizenVote", "cast_referendum", decision),
        (0x1a01, "LegislateVote", "cast_representative_vote", with_role),
        (0x1a02, "LegislateVote", "cast_referendum_vote", decision),
        (0x1a03, "LegislateVote", "executive_sign", decision),
        (0x1a04, "LegislateVote", "override_sign", decision),
        (0x1a05, "LegislateVote", "guard_vote", decision),
    ] {
        let action = rows.iter().find(|row| row.action_code == code).unwrap();
        assert_eq!(action.pallet.as_deref(), Some(pallet));
        assert_eq!(action.call.as_deref(), Some(call));
        assert_eq!(action.required_fields, fields, "{pallet}.{call}");
    }
}

#[test]
fn retired_address_actions_keep_their_codes_reserved() {
    let rows = actions().expect("registered actions");
    assert!(rows.iter().all(|row| !(0x2100..=0x2104).contains(&row.action_code)));
}

/// 名称更新仍须保持动作码、调用坐标和解码字段。 / Renaming preserves action codes, call coordinates, and decoded fields.
#[test]
fn role_and_registrar_names_preserve_action_coordinates() {
    let entries = actions().unwrap();
    for (code, key, label) in [
        (3, "onstate_confirm", "链上中国操作确认"),
        (5, "role_access", "本机岗位授权"),
    ] {
        let row = entries
            .iter()
            .find(|entry| entry.action_code == code)
            .unwrap();
        assert_eq!(row.action_key, key);
        assert_eq!(row.decoder, key);
        assert_eq!(row.action_label_zh, label);
    }
    for (code, pallet, call) in [
        (0x0a07, "Identity", "registrar_rebind_cid"),
        (0x1500, "JointVote", "cast_role_vote"),
    ] {
        let row = entries
            .iter()
            .find(|entry| entry.action_code == code)
            .unwrap();
        assert_eq!(row.pallet.as_deref(), Some(pallet));
        assert_eq!(row.call.as_deref(), Some(call));
    }
    assert!(entries
        .iter()
        .any(|entry| entry.pallet.as_deref() == Some("VoteEngine")));
}

/// GRANDPA 保留动作码和解码器。 / GRANDPA keeps its action codes and decoder.
#[test]
fn manage_registry_keeps_pallet_and_call_coordinates() {
    let actions = actions().unwrap();
    for (code, call) in [
        (0x0f00, "lr_administrators"),
        (0x0f01, "all_administrators"),
        (0x0f02, "grandpakey_change"),
        (0x0f03, "emergency_grandpakey_change"),
    ] {
        let actual = actions.iter().find(|row| row.action_code == code).unwrap();
        assert_eq!(actual.pallet.as_deref(), Some("Manage"));
        assert_eq!(actual.call.as_deref(), Some(call));
        assert_eq!(actual.decoder, call);
    }
}

/// 公私权实体调用按各自模块连续编号。 / Entity calls use consecutive coordinates within each pallet.
#[test]
fn institution_registry_uses_the_current_consecutive_coordinates() {
    let rows = actions().unwrap();
    for (pallet, index) in [("PublicEntity", 30u16), ("PrivateEntity", 31u16)] {
        let mut actual: Vec<_> = rows.iter()
            .filter(|row| row.pallet.as_deref() == Some(pallet))
            .map(|row| (row.action_code, row.call.as_deref().unwrap())).collect();
        actual.sort_unstable();
        let mut expected = vec!["register_institution", "update_institution", "appoint_institution",
            "configure_institution", "institution_governance", "add_institution_account",
            "close_institution_account"];
        expected.push(if index == 30 { "presidential_institution" } else { "self_registration" });
        assert_eq!(actual, expected.into_iter().enumerate()
            .map(|(call, name)| ((index << 8) | call as u16, name)).collect::<Vec<_>>());
    }
}

#[test]
fn self_registration_approval_is_full_offbank_authorization() {
    let rows = actions().unwrap();
    let proof = rows.iter().find(|action| action.action_code == 32).unwrap();
    assert_eq!(proof.action_key, "self_registration_approval");
    assert!(!rows.iter().any(|action| action.action_code == 31));
    assert!(proof.pallet.is_none() && proof.call.is_none() && !proof.hash_only_allowed);
    assert!(proof.required_fields.iter().any(|field| field == "signing_person_cid"));
    let tx = rows.iter().find(|action| action.action_code == 0x1f07).unwrap();
    assert_eq!(tx.pallet.as_deref(), Some("PrivateEntity"));
    assert_eq!(tx.call.as_deref(), Some("self_registration"));
    assert!(!tx.hash_only_allowed);
}

#[test]
fn citizenpay_personal_and_institution_outflows_have_independent_calls() {
    let entries = actions().unwrap();
    for (code, key) in [(0x1701, "citizenpay_perout"), (0x1702, "citizenpay_orgout"), (0x1703, "sign_org_payout")] {
        let row = entries.iter().find(|row| row.action_code == code).unwrap();
        assert_eq!(row.action_key, key);
        assert_eq!(row.call.as_deref(), Some(key));
        assert!(!row.hash_only_allowed);
    }
    assert!(!entries.iter().any(|r| matches!(r.action_code, 0x1704 | 0x1705)));
    let calls = ["open", "deposit", "withdraw", "close", "settle", "fee_rate",
        "max_fee", "register_offbank", "update_offbank", "unregister_offbank"];
    let offbank: Vec<_> = entries.iter().filter(|r| r.action_code >> 8 == 19).collect();
    assert_eq!(offbank.len(), 9);
    for row in offbank {
        let index = (row.action_code & 255) as usize;
        assert_ne!(index, 6, "Root 调用不接受普通签名");
        assert_eq!(row.call.as_deref(), Some(calls[index]));
        assert!(!row.hash_only_allowed);
    }
    let vote = entries.iter().find(|row| row.action_code == 0x1400).unwrap();
    assert_eq!(vote.call.as_deref(), Some("cast"));
}

#[test]
fn qr_kinds_are_unique_and_constraints_are_closed() {
    let kinds = kinds().expect("kinds.yaml 必须可解析");
    let actions = actions().expect("actions.yaml 必须可解析");
    let action_keys = actions
        .iter()
        .map(|action| action.action_key.as_str())
        .collect::<HashSet<_>>();
    let mut kind_keys = HashSet::new();
    let mut kind_codes = HashSet::new();
    for kind in kinds {
        assert!(kind_keys.insert(kind.kind_key.clone()), "kind_key 重复");
        assert!(kind_codes.insert(kind.kind_code), "kind_code 重复");
        let field_keys = kind
            .fields
            .iter()
            .map(|field| field.wire_key.as_str())
            .collect::<HashSet<_>>();
        assert_eq!(field_keys.len(), kind.fields.len(), "body wire_key 重复");
        for field in &kind.fields {
            for action_key in &field.empty_for_actions {
                assert!(
                    action_keys.contains(action_key.as_str()),
                    "{} 引用了未登记动作 {}",
                    field.wire_key,
                    action_key
                );
            }
        }
        for pair in kind.optional_pairs {
            assert!(field_keys.contains(pair[0].as_str()));
            assert!(field_keys.contains(pair[1].as_str()));
        }
    }
    assert_eq!(kind_codes, HashSet::from([1, 2, 3, 4, 5, 8]));
}

/// MLS 只登记动作 13 和同一公钥。 / MLS registers only action 13 and the shared public key.
#[test]
fn mls_device_bind_is_the_only_public_key_registration() {
    let entries = actions().expect("动作登记可解析");
    let action = entries
        .iter()
        .find(|entry| entry.action_code == 13)
        .expect("MLS登记动作已登记");
    assert_eq!(action.action_key, "mls_device_bind");
    assert_eq!(action.decoder, "mls_device_bind");
    assert_eq!(action.signing_category, SigningCategory::MlsDeviceBind);
    assert_eq!(
        action.required_fields,
        vec![
            "cid_number",
            "chain_id",
            "genesis_hash",
            "account_id",
            "public_key",
            "service_origin",
            "expires_at",
        ]
    );
    assert!(entries.iter().all(|entry| entry.action_code != 14));
    assert!(kinds()
        .expect("码型登记可解析")
        .iter()
        .all(|entry| entry.kind_code != 6));
}

#[test]
fn embedded_qr_generation_keeps_the_surrounding_source() {
    use qr_protocol::export::{qr_generated_section, replace_qr_generated_section};

    let source = "before\n// BEGIN GENERATED QR BODIES\nold\n// END GENERATED QR BODIES\nafter\n";
    let updated = replace_qr_generated_section(source, "new\n").unwrap();
    assert_eq!(qr_generated_section(&updated).unwrap(), "new\n");
    assert_eq!(updated, source.replace("old\n", "new\n"));
    assert_eq!(replace_qr_generated_section(&updated, "new\n").unwrap(), updated);
    assert!(replace_qr_generated_section("missing markers\n", "new\n").is_err());
    assert!(qr_generated_section(&format!("{source}{source}")).is_err());
}

#[test]
fn generated_qr_body_validators_are_current() {
    let repo_root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(Path::parent)
        .expect("qr-protocol 必须位于 citizenchain/crates/protocol");
    assert_eq!(
        generated_sha256(&export_qr_bodies_dart().expect("Dart body schema 必须可生成"))
            .expect("Dart body 原消费者金标摘要"),
        "2dc6c7203742df13b385ab1247f20ac520062cfadc42a6db4742545ef66a3bb0",
        "Dart body 与原消费者完整字节不一致"
    );
    let cases = [
        (
            "node/frontend/client/qrBodies.g.ts",
            export_qr_bodies_typescript().expect("TS body schema 必须可生成"),
        ),
    ];
    for (relative, expected) in cases {
        let path = repo_root.join(relative);
        let actual = fs::read_to_string(&path)
            .unwrap_or_else(|error| panic!("{} 读取失败: {error}", path.display()));
        assert_eq!(actual, expected, "{} 不是最新生成产物", path.display());
    }
    for (relative, expected) in [
        ("node/on/src/qr.rs", export_qr_bodies_rust().unwrap()),
    ] {
        let source = fs::read_to_string(repo_root.join(relative)).unwrap();
        assert_eq!(qr_protocol::export::qr_generated_section(&source).unwrap(), expected, "{relative}");
        assert_eq!(qr_protocol::export::replace_qr_generated_section(&source, &expected).unwrap(), source);
    }

}

#[test]
fn topup_is_registered_full_offbank_authorization() {
    let action = actions()
        .unwrap()
        .into_iter()
        .find(|row| row.action_key == "topup")
        .unwrap();
    assert_eq!(action.action_code, 18);
    assert_eq!(action.kind, qr_protocol::registry::ActionKind::OffbankSign);
    assert_eq!(action.signing_category, SigningCategory::OffbankAuth);
    assert!(!action.hash_only_allowed);
    assert_eq!(
        action.required_fields,
        [
            "service_origin",
            "genesis_hash",
            "account_id",
            "package_id",
            "token",
            "network",
            "asset",
            "recv_address",
            "pay_amount",
            "coin_fen",
            "config_hash",
            "recovery_hash"
        ]
    );
    assert!(action.pallet.is_none());
    assert!(action.call.is_none());
}

#[test]
fn registration_requires_initial_appointment_details() {
    let actions = actions().expect("registry");
    for key in [
        "register_public_institution",
        "register_private_institution",
    ] {
        let action = actions
            .iter()
            .find(|a| a.action_key == key)
            .expect("registration action");
        assert!(!action.hash_only_allowed);
        for required in [
            "cid_number",
            "governance_detail",
            "actor_cid_number",
            "actor_role_code",
            "fee_payer_description",
        ] {
            assert!(
                action.required_fields.iter().any(|field| field == required),
                "{key} missing {required}"
            );
        }
    }
}

/// 仅允许四个可完整审阅的资金动作。 / Allow only the four fully reviewable funds actions.
#[test]
fn exchange_review_actions_preserve_upstream_coordinates() {
    let entries = actions().unwrap();
    for (code, key) in [
        (0x1c02, "crosschain_send"),
        (0x1c06, "transfer_foreign"),
        (0x1d03, "swap_exact_in"),
        (0x1d04, "swap_exact_out"),
    ] {
        let row = entries
            .iter()
            .find(|entry| entry.action_code == code)
            .unwrap();
        assert_eq!(row.action_key, key);
        assert_eq!(row.decoder, key);
        assert_eq!(row.signing_category, SigningCategory::ChainTx);
        assert!(!row.hash_only_allowed);
        assert!(row.required_fields.iter().any(|field| field == "offline_scope"));
        assert_eq!(row.required_fields.iter().any(|field| field == "destination_genesis_hash"), code == 0x1c02);
        assert_eq!(row.required_fields.iter().any(|field| field == "asset_origin"), matches!(code, 0x1c02 | 0x1c06));
        assert!(!row.required_fields.iter().any(|field| matches!(field.as_str(), "execution_chain" | "destination_chain")));
    }
    assert!(entries.iter().all(|row| ![
        0x1c00, 0x1c01, 0x1c03, 0x1d00, 0x1d01, 0x1d02, 0x1d05, 0x2500
    ]
    .contains(&row.action_code)));
}

#[test]
fn mandate_actions_are_full_offbank_payloads() {
    use qr_protocol::sign::*;
    let rows = actions().unwrap();
    for (code, key, count) in [
        (QR_ACTION_CITIZENPAY_AUTHORIZE, "citizenpay_authorize", 13),
        (QR_ACTION_OFFBANK_PAY, "offbank_pay", 10),
        (QR_ACTION_CITIZENPAY_CANCEL, "citizenpay_cancel", 5),
    ] {
        let row=rows.iter().find(|a| a.action_code==code).unwrap();
        assert_eq!(row.action_key,key);
        assert!(!row.hash_only_allowed && row.call.is_none() && row.pallet.is_none());
        // 审阅将授权第 5 字段拆成主体类型和 CID 两行。
        assert_eq!(row.required_fields.len(),count);
    }
    assert_eq!((QR_ACTION_CITIZENPAY_AUTHORIZE, OP_SIGN_CITIZENPAY_AUTHORIZE),(33,0x27));
    assert_eq!((QR_ACTION_OFFBANK_PAY, OP_SIGN_OFFBANK_PAY),(35,0x29));
    assert_eq!((QR_ACTION_CITIZENPAY_CANCEL, OP_SIGN_CITIZENPAY_CANCEL),(34,0x28));
}
