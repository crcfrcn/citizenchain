//! 验证机构账户名及机构信息更新的字段边界和原数据保留。 / Verify account names and institution information update boundaries and preservation.

use super::*;

#[test]
fn validate_account_name_basic() {
    assert!(validate_account_name("").is_err());
    assert!(validate_account_name("   ").is_err());
    assert!(validate_account_name("办案账户").is_ok());
    let too_long = "x".repeat(31);
    assert!(validate_account_name(&too_long).is_err());
}

#[test]
fn institution_information_input_excludes_representative_and_photo_writes() {
    let input: crate::institutions::UpdateInstitutionInput =
        serde_json::from_value(serde_json::json!({ "parentCidNumber": "fixture-parent" })).unwrap();
    assert_eq!(input.parent_cid_number.as_deref(), Some("fixture-parent"));
    assert!(serde_json::from_value::<crate::institutions::UpdateInstitutionInput>(serde_json::json!({})).is_ok());
    for field in ["familyName", "givenName", "representativeCid", "photoPath", "photoName", "photoMime", "photoSize"] {
        let value = serde_json::json!({field: "forbidden"});
        assert!(serde_json::from_value::<crate::institutions::UpdateInstitutionInput>(value).is_err(), "{field}");
    }
}

fn information_fixture(number: u32) -> Institution {
    let digits = format!("{number:09}");
    let check = primitives::cid::number::checksum_char_m1(&format!("GZ018UNIN{digits}2026"), false);
    serde_json::from_value(serde_json::json!({
        "status":"ACTIVE", "subjectProperty":"F", "chainStatus":"ACTIVE_ON_CHAIN",
        "cidNumber":format!("GZ018-UNIN{check}-{digits}-2026"),
        "fullName":"合成机构", "shortName":"合成", "fullNameZh":"合成中文全称",
        "shortNameZh":"合成中文简称", "fullNameEn":"Synthetic Full", "shortNameEn":"Synthetic",
        "category":"PRIVATE_INSTITUTION", "p1":"0", "provinceName":"贵州省",
        "cityName":"绥阳市", "provinceCode":"GZ", "cityCode":"018",
        "institutionCode":"UNIN", "createdAt":"2026-01-01T00:00:00Z"
    })).unwrap()
}

#[test]
#[ignore = "由控制台交付本轮独占临时PostgreSQL后执行"]
fn institution_information_parent_update_preserves_all_other_data() {
    let sandbox = crate::database::IsolatedTestDb::new();
    let db = &sandbox.db;
    let mut inst = information_fixture(1);
    inst.parent_cid_number = Some("fixture-old-parent".into());
    db.upsert_institution_row(&inst).unwrap();
    let cid = inst.cid_number.clone();
    db.with_client(move |conn| {
        conn.execute(
            "INSERT INTO account (cid_number, province_code, city_code, account_name, account_id, created_at)
             VALUES ($1, 'GZ', '018', '主账户', $2, '2026-01-01T00:00:00Z')",
            &[&cid, &format!("0x{}", "33".repeat(32))],
        ).map(|_| ()).map_err(|error| error.to_string())
    }).unwrap();
    let actor = format!("0x{}", "11".repeat(32));
    let photo = db.insert_legal_representative_photo(
        "fixture.png".into(), "image/png".into(), b"synthetic-photo".to_vec(), actor.clone(),
    ).unwrap();
    inst.photo_path = Some(photo.file_path.clone());
    let original = db.save_institution_with_photo(inst, actor).unwrap().unwrap();
    // 读取之后的法代及名称更新不能被机构信息旧快照覆盖。
    let mut latest = original.clone();
    latest.full_name_en = Some("New Synthetic Name".into());
    latest.legal_representative = Some(crate::institutions::LegalRepresentative {
        family_name: "合成".into(), given_name: "人员".into(), cid_number: "fixture-person".into(),
        account_id: Some(format!("0x{}", "22".repeat(32))),
    });
    db.upsert_institution_row(&latest).unwrap();
    let before = db.get_institution_with_accounts(&original.cid_number).unwrap().unwrap();
    let saved = db.update_institution_parent(&original, Some("fixture-new-parent")).unwrap().unwrap();
    let mut expected = serde_json::to_value(&before.0).unwrap();
    expected["parentCidNumber"] = serde_json::json!("fixture-new-parent");
    assert_eq!(serde_json::to_value(&saved).unwrap(), expected);
    let after = db.get_institution_with_accounts(&original.cid_number).unwrap().unwrap();
    let accounts = |rows: Vec<crate::institutions::InstitutionAccount>| rows.into_iter()
        .map(|row| (row.cid_number, row.account_name, row.account_id, row.creator_account_id, row.created_at))
        .collect::<Vec<_>>();
    assert_eq!(accounts(before.1), accounts(after.1));
    assert_eq!(db.read_legal_representative_photo(photo.file_path).unwrap().unwrap().content, b"synthetic-photo");
    assert!(db.update_institution_parent(&original, Some("fixture-stale-parent")).unwrap().is_none());
    assert_eq!(db.get_institution_with_accounts(&original.cid_number).unwrap().unwrap().0.parent_cid_number.as_deref(), Some("fixture-new-parent"));
}

#[test]
#[ignore = "由控制台交付本轮独占临时PostgreSQL后执行"]
fn institution_information_without_representative_or_photo_is_updatable() {
    let sandbox = crate::database::IsolatedTestDb::new();
    let db = &sandbox.db;
    let inst = information_fixture(2);
    db.upsert_institution_row(&inst).unwrap();
    let current = db.get_institution_with_accounts(&inst.cid_number).unwrap().unwrap().0;
    let unchanged = db.update_institution_parent(&current, None).unwrap().unwrap();
    assert_eq!(serde_json::to_value(&unchanged).unwrap(), serde_json::to_value(&current).unwrap());
    let saved = db.update_institution_parent(&current, Some("fixture-parent")).unwrap().unwrap();
    assert!(saved.legal_representative.is_none());
    assert!(saved.photo_path.is_none());
    assert_eq!(saved.parent_cid_number.as_deref(), Some("fixture-parent"));
    let mut moved = saved.clone();
    moved.city_code = "019".into();
    assert!(db.update_institution_parent(&moved, Some("fixture-denied")).unwrap().is_none());
}
