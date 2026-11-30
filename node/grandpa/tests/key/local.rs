//! 验证GRANDPA目录使用规范CID简称并拒绝重复名称字段。 / Verify that the GRANDPA directory uses the standard CID abbreviation and rejects duplicate name fields.

use crate::key::local::cid_short_name_for_cid;
use crate::key::local::load_institution_catalog;
use crate::key::local::StoredGrandpaMeta;
use crate::key::local::CHAIN_SPEC_SRC;
use primitives::cid::country::country_cb::COUNTRY_CB;
use std::collections::HashSet;

#[test]
fn every_grandpa_cid_uses_runtime_cid_short_name_without_duplicate_catalog_name() {
    let document: serde_json::Value = serde_json::from_str(CHAIN_SPEC_SRC).unwrap();
    let catalog = document["properties"]["institutionCatalog"].to_string();
    assert!(!catalog.contains(concat!("authority", "NodeLabel")));
    assert!(!catalog.contains("cidShortName"));
    let cid_short_names = COUNTRY_CB
        .iter()
        .map(|entry| {
            let actual = cid_short_name_for_cid(entry.cid_number)
                .expect("每个 NRC/PRC CID 都必须匹配一个权威节点");
            assert_eq!(actual, entry.cid_short_name);
            actual
        })
        .collect::<HashSet<_>>();
    assert_eq!(cid_short_names.len(), COUNTRY_CB.len());
    assert_eq!(load_institution_catalog().unwrap().len(), COUNTRY_CB.len());
}

#[test]
fn old_duplicate_name_field_is_rejected_instead_of_silently_accepted() {
    let old_field = concat!("authority", "NodeLabel");
    let raw = format!(r#"{{"{old_field}":"旧名称","public_key":null}}"#);
    assert!(serde_json::from_str::<StoredGrandpaMeta>(&raw).is_err());
}

#[test]
fn catalog_uses_cids_without_any_static_public_key_copy() {
    let rows: serde_json::Value = serde_json::from_str(CHAIN_SPEC_SRC).unwrap();
    let rows = rows.pointer("/properties/institutionCatalog").unwrap().as_array().unwrap();
    assert_eq!(rows.len(), 44);
    for row in rows {
        assert!(row.get("grandpa_public_key").is_none());
        assert!(row.get("cidNumber").and_then(|v| v.as_str()).is_some());
    }
}
#[test]
fn registered_public_key_requires_exact_chain_forward_and_reverse_indices() {
    use codec::Encode;
    use std::collections::BTreeMap;
    let public = [7u8; 32];
    let cid = COUNTRY_CB[0].cid_number;
    let reverse = nodedesktop::storage::to_hex(&nodedesktop::storage::blake2_map(
        b"GrandpaKey",
        b"GrandpaKeyOwnerByKey",
        &public.encode(),
    ));
    let forward = nodedesktop::storage::to_hex(&nodedesktop::storage::blake2_map(
        b"GrandpaKey",
        b"CurrentGrandpaKeys",
        &cid.as_bytes().to_vec().encode(),
    ));
    let mut rows = BTreeMap::from([
        (
            reverse.clone(),
            format!("0x{}", hex::encode(cid.as_bytes().to_vec().encode())),
        ),
        (
            forward.clone(),
            format!("0x{}", hex::encode(public.encode())),
        ),
    ]);
    let key = format!("0x{}", hex::encode(public));
    assert_eq!(
        super::registered_owner(&key, |k| Ok(rows.get(k).cloned())).unwrap(),
        Some(cid.into())
    );
    rows.insert(forward.clone(), format!("0x{}", hex::encode([8u8; 32])));
    assert!(super::registered_owner(&key, |k| Ok(rows.get(k).cloned())).is_err());
    rows.remove(&forward);
    assert!(super::registered_owner(&key, |k| Ok(rows.get(k).cloned())).is_err());
    rows.clear();
    assert_eq!(
        super::registered_owner(&key, |k| Ok(rows.get(k).cloned())).unwrap(),
        None
    );
}

#[test]
fn national_catalog_rejects_disabled_missing_duplicate_or_invalid_entries() {
    use crate::key::local::parse_institution_catalog_from_spec;
    let original: serde_json::Value = serde_json::from_str(CHAIN_SPEC_SRC).unwrap();
    assert!(parse_institution_catalog_from_spec("{broken").is_err());
    for (path, value) in [
        ("/id", serde_json::json!("citizenchain-ad")),
        ("/properties/enabled", serde_json::json!(false)),
        ("/properties/countryCode", serde_json::json!("AD")),
        ("/properties/institutionCatalog", serde_json::Value::Null),
        ("/properties/institutionCatalog", serde_json::json!([])),
        ("/properties/institutionCatalog/0/peerId", serde_json::json!("bad-peer")),
        ("/properties/institutionCatalog/0/role", serde_json::json!("invalid")),
    ] {
        let mut changed = original.clone();
        *changed.pointer_mut(path).unwrap() = value;
        assert!(parse_institution_catalog_from_spec(&changed.to_string()).is_err(), "{path}");
    }
    let mut duplicate = original.clone();
    let rows = duplicate["properties"]["institutionCatalog"].as_array_mut().unwrap();
    rows.push(rows[0].clone());
    assert!(parse_institution_catalog_from_spec(&duplicate.to_string()).is_err());
    let mut extra = original;
    extra["properties"]["institutionCatalog"][0]["unknown"] = true.into();
    assert!(parse_institution_catalog_from_spec(&extra.to_string()).is_err());
}
