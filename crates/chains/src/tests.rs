use super::*;

#[test]
fn every_country_uses_one_complete_canonical_document() {
    assert_eq!(FILES.len(), 195);
    for (country, bytes) in FILES {
        let value = parse(country, bytes).unwrap();
        let fields = value["properties"]
            .as_object()
            .unwrap()
            .keys()
            .map(String::as_str)
            .collect::<Vec<_>>();
        assert_eq!(
            fields.iter().position(|key| *key == "rpcUrl"),
            fields.iter().position(|key| *key == "website").map(|index| index + 1)
        );
        if value["properties"]["enabled"] == true {
            assert!(
                value["genesis"]["runtimeGenesis"]["code"]
                    .as_str()
                    .unwrap()
                    .len()
                    > 2
            );
            assert_eq!(
                value["genesis"]["runtimeGenesis"]["patch"]
                    .as_object()
                    .unwrap()
                    .len(),
                19
            );
        }
    }
}

#[test]
fn missing_code_old_format_reordered_fields_and_changed_registration_fail() {
    let source: Value = serde_json::from_slice(country_bytes("CN").unwrap()).unwrap();
    for mutation in 0..5 {
        let mut value = source.clone();
        match mutation {
            0 => {
                value["genesis"]["runtimeGenesis"]
                    .as_object_mut()
                    .unwrap()
                    .remove("code");
            }
            1 => value["genesis"] = serde_json::json!({"stateRootHash": "0x00"}),
            2 => {
                let map = value.as_object_mut().unwrap();
                let id = map.remove("id").unwrap();
                map.insert("id".into(), id);
            }
            3 => value["properties"]["countryName"]["short_name_en"] = "wrong".into(),
            _ => {
                let map = value["properties"].as_object_mut().unwrap();
                let rpc = map.shift_remove("rpcUrl").unwrap();
                map.insert("rpcUrl".into(), rpc);
            }
        }
        assert!(parse("CN", &serde_json::to_vec(&value).unwrap()).is_err());
    }
}

#[test]
fn registered_46_and_47_are_ordinary_valid_country_numbers() {
    for country in ["CO", "CR"] {
        assert!(parse(country, country_bytes(country).unwrap()).is_ok());
    }
    assert!(country_bytes("TW").is_err());
    assert!(country_bytes("ZZ").is_err());
}

#[test]
fn delivery_is_verbatim_and_cannot_overwrite_source() {
    let directory = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(format!(
        "../../target/test/chains-export-{}",
        std::process::id()
    ));
    export(&directory).unwrap();
    let result = (|| {
        for (country, bytes) in FILES {
            assert_eq!(
                std::fs::read(directory.join(format!(
                    "citizenchain-{}.json",
                    country.to_ascii_lowercase()
                )))
                .unwrap(),
                *bytes
            );
        }
        assert!(export(&directory).is_err());
        assert!(
            export(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../chains")).is_err()
        );
    })();
    std::fs::remove_dir_all(directory).unwrap();
    result
}
