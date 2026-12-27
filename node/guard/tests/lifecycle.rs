//! 验证机构和CID生命周期的合法状态、固定身份及异常记录。 / Verify the legal status, fixed identity and abnormal records of the institution and CID lifecycle.

use super::*;

use crate::guard::cid_lifecycle::check_transition;
use crate::guard::cid_lifecycle::checksum_acc;
use crate::guard::cid_lifecycle::decode_exact;
use crate::guard::cid_lifecycle::parse_cid;
use crate::guard::cid_lifecycle::validate_candidate_identity;
use crate::guard::cid_lifecycle::CitizenCandidateIdentity;
use crate::guard::cid_lifecycle::CitizenCidRecord;
use crate::guard::cid_lifecycle::CitizenVotingIdentity;
use crate::guard::cid_lifecycle::GenesisInstitutionIdentity;
use crate::guard::cid_lifecycle::GenesisReference;
use crate::guard::cid_lifecycle::InstitutionRecord;
use std::collections::BTreeMap;

fn cid_with_unchecked_tail(r5: &[u8], code: &[u8], profit: u8, n9: &[u8], year: &[u8]) -> Vec<u8> {
    let total = checksum_acc(&[r5, code, &[profit], n9, year]);
    let checksum = b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZ"[total % 36];
    [r5, b"-", code, &[profit, checksum], b"-", n9, b"-", year].concat()
}

fn private_record() -> InstitutionRecord {
    InstitutionRecord {
        full_name: b"ordinary company".to_vec(),
        short_name: b"company".to_vec(),
        full_name_zh: b"ordinary company".to_vec(),
        short_name_zh: b"company".to_vec(),
        full_name_en: b"Test Institution".to_vec(),
        short_name_en: b"Test Institution".to_vec(),
        town_code: Vec::new(),
        legal_representative: None,
        institution_code: *b"SFGQ",
        created_at: 10,
    }
}

#[test]
fn legal_representative_names_follow_the_institution_namespace() {
    let cid = |seed, institution, p1| genesis::cid::generator::generate_cid_number(
        genesis::cid::generator::GenerateCidNumberInput {
            public_key: seed,
            p1,
            province_code: "GD",
            province_name: "广东省",
            city_code: "001",
            city_name: "荔湾市",
            year: 2026,
            institution,
        },
    ).unwrap().into_bytes();
    let citizen = citizen_cid_number("guard-representative-citizen");
    let resident = cid("guard-representative-resident", "NATP", "1");
    let invalid = || Err(GuardError::InstitutionLegalRepresentativeInvalid);
    for (namespace, code, kind, p1) in [
        (Namespace::Private, *b"SFGQ", "SFGQ", "1"),
        (Namespace::Public, *b"CGOV", "CGOV", "0"),
    ] {
        let institution = cid("guard-representative-institution", kind, p1);
        let mut record = InstitutionRecord { institution_code: code, ..private_record() };
        assert_eq!(validate_institution_record(namespace, &institution, &record), Ok(()));
        for (family, given, valid) in [
            (&b"Family"[..], &b"Given"[..], true),
            (&[][..], &[][..], namespace == Namespace::Private),
            (&b"Family"[..], &[][..], false),
            (&[][..], &b"Given"[..], false),
        ] {
            record.legal_representative = Some(entitybase::LegalRepresentative {
                family_name: family.to_vec(),
                given_name: given.to_vec(),
                person_cid: citizen.clone(),
            });
            assert_eq!(validate_institution_record(namespace, &institution, &record),
                if valid { Ok(()) } else { invalid() });
        }
        for (person_cid, valid) in [
            (resident.clone(), namespace == Namespace::Private),
            (b"invalid-cid".to_vec(), false),
        ] {
            record.legal_representative = Some(entitybase::LegalRepresentative {
                family_name: b"Family".to_vec(),
                given_name: b"Given".to_vec(),
                person_cid,
            });
            assert_eq!(validate_institution_record(namespace, &institution, &record),
                if valid { Ok(()) } else { invalid() });
        }
    }
}

#[test]
fn guard_accepts_same_pay_address_with_updated_indexes_and_rejects_deletion() {
    let cid = genesis::cid::generator::generate_cid_number(
        genesis::cid::generator::GenerateCidNumberInput {
            public_key: "guard-pay-account-rename",
            p1: "1",
            province_code: "GD",
            province_name: "广东省",
            city_code: "001",
            city_name: "荔湾市",
            year: 2026,
            institution: "SFGQ",
        },
    )
    .unwrap()
    .into_bytes();
    let namespace = Namespace::Private;
    let old_name = "费用账户".as_bytes();
    let new_name = genesis::accounts::RESERVED_NAME_PAY;
    let address =
        genesis::accounts::AccountKind::InstitutionPay { cid_number: &cid }.derive(CC58_FORMAT);
    let old_key = storage_key::institution_account_id(namespace, &cid, old_name);
    let new_key = storage_key::institution_account_id(namespace, &cid, new_name);
    let reverse_key = storage_key::account_registered(namespace, &address);
    let account = InstitutionAccountRecord {
        address,
        initial_balance: 10,
        created_at: 4,
    };
    let reverse = |name: &[u8]| {
        RegisteredInstitution {
            cid_number: cid.clone(),
            account_name: name.to_vec(),
        }
        .encode()
    };
    let institution = private_record();
    let mut before = BTreeMap::from([
        (
            storage_key::institution(namespace, &cid),
            institution.encode(),
        ),
        (old_key.clone(), account.encode()),
        (reverse_key.clone(), reverse(old_name)),
    ]);
    for kind in entitybase::accounts::required_protocol_account_kinds(
        institution.institution_code,
        &cid,
        None,
    )
    .unwrap()
    {
        let name = institution_protocol_account_name(*kind);
        if name == new_name {
            continue;
        }
        let address = institution_kind_by_name(&cid, name)
            .unwrap()
            .derive(CC58_FORMAT);
        before.insert(
            storage_key::institution_account_id(namespace, &cid, name),
            InstitutionAccountRecord {
                address,
                initial_balance: 0,
                created_at: 4,
            }
            .encode(),
        );
        before.insert(
            storage_key::account_registered(namespace, &address),
            reverse(name),
        );
    }
    let check = |delta: BTreeMap<Vec<u8>, Option<Vec<u8>>>| {
        check_transition(
            11,
            &delta,
            |key| before.get(key).cloned(),
            |key| {
                delta
                    .get(key)
                    .cloned()
                    .unwrap_or_else(|| before.get(key).cloned())
            },
            &GenesisReference::default(),
        )
    };
    let renamed = BTreeMap::from([
        (old_key.clone(), None),
        (new_key.clone(), Some(account.encode())),
        (reverse_key.clone(), Some(reverse(new_name))),
    ]);
    assert_eq!(check(renamed.clone()), Ok(()));
    assert_eq!(
        check(BTreeMap::from([
            (old_key.clone(), None),
            (reverse_key.clone(), None)
        ])),
        Err(GuardError::ProtocolAccountDeleted)
    );
    assert_eq!(
        check(BTreeMap::from([(reverse_key.clone(), None)])),
        Err(GuardError::ProtocolAccountDeleted)
    );
    let mut duplicate = renamed.clone();
    duplicate.remove(&old_key);
    assert_eq!(
        check(duplicate),
        Err(GuardError::AccountReverseIndexMismatch)
    );
    let mut stale_reverse = renamed.clone();
    stale_reverse.remove(&reverse_key);
    assert_eq!(
        check(stale_reverse),
        Err(GuardError::AccountReverseIndexMismatch)
    );
    let mut changed_account = renamed;
    changed_account.insert(
        new_key,
        Some(
            InstitutionAccountRecord {
                initial_balance: 11,
                ..account
            }
            .encode(),
        ),
    );
    assert_eq!(
        check(changed_account),
        Err(GuardError::ProtocolAccountDeleted)
    );
}

fn citizen_cid_number(tag: &str) -> Vec<u8> {
    genesis::cid::generator::generate_cid_number(genesis::cid::generator::GenerateCidNumberInput {
        public_key: tag,
        p1: "1",
        province_code: "GD",
        province_name: "广东省",
        city_code: "001",
        city_name: "荔湾市",
        year: 2026,
        institution: "CTZN",
    })
    .expect("valid citizen CID")
    .into_bytes()
}

fn citizen_state(cid: &[u8]) -> BTreeMap<Vec<u8>, Vec<u8>> {
    BTreeMap::from([
        (
            storage_key::citizen_registry(cid),
            CitizenCidRecord {
                registrar_cid_number: b"registrar".to_vec(),
                commitment: [3; 32],
                residence_province_code: b"GD".to_vec(),
                residence_city_code: b"001".to_vec(),
                status: CitizenCidStatus::Active,
                registered_at: 1,
                revoked_at: None,
            }
            .encode(),
        ),
        (
            storage_key::voting_identity(cid),
            (
                20260101u32,
                20360101u32,
                CitizenStatus::Normal,
                b"GD".to_vec(),
                b"001".to_vec(),
                Vec::<u8>::new(),
                1u32,
            )
                .encode(),
        ),
    ])
}

fn candidate_identity(updated_at: u32) -> CitizenCandidateIdentity {
    CitizenCandidateIdentity {
        birth_province_code: b"GD".to_vec(),
        birth_city_code: b"001".to_vec(),
        birth_town_code: b"001001".to_vec(),
        family_name: b"Guard".to_vec(),
        given_name: b"Candidate".to_vec(),
        citizen_sex: crate::guard::cid_lifecycle::CitizenSex::Female,
        birth_date: 20000101,
        updated_at,
    }
}

#[test]
fn cid_guard_checks_only_province_city_code_profit_and_checksum() {
    // 随机段和年份段故意使用非数字、非标准长度；只要四项受保护规则及由原始 / Random segments and year segments deliberately use non-numeric and non-standard lengths; as long as the four protected rules and the original
    // 载荷计算出的校验位正确，NodeGuard 就不额外背书 N9/年份派生规则。 / If the check bit calculated by the load is correct, NodeGuard will not additionally endorse the N9/year derived rule.
    let cid = cid_with_unchecked_tail(b"GD001", b"NRC", b'0', b"X", b"");
    assert_eq!(parse_cid(&cid), Ok(*b"NRC\0"));

    let bad_city = cid_with_unchecked_tail(b"GD999", b"NRC", b'0', b"X", b"");
    assert_eq!(
        parse_cid(&bad_city),
        Err(crate::guard::cid_lifecycle::GuardError::InvalidCid)
    );

    let mut bad_checksum = cid;
    bad_checksum[10] = if bad_checksum[10] == b'Z' { b'Y' } else { b'Z' };
    assert_eq!(
        parse_cid(&bad_checksum),
        Err(crate::guard::cid_lifecycle::GuardError::InvalidCid)
    );
}

#[test]
fn ordinary_institution_can_be_deleted_but_genesis_institution_cannot() {
    let cid = genesis::cid::generator::generate_cid_number(
        genesis::cid::generator::GenerateCidNumberInput {
            public_key: "ordinary",
            p1: "1",
            province_code: "GD",
            province_name: "广东省",
            city_code: "001",
            city_name: "荔湾市",
            year: 2026,
            institution: "SFGQ",
        },
    )
    .expect("valid private CID")
    .into_bytes();
    let key = crate::guard::cid_lifecycle::storage_key::institution(
        crate::guard::cid_lifecycle::Namespace::Private,
        &cid,
    );
    let before = private_record().encode();
    let delta = BTreeMap::from([(key.clone(), None)]);
    let parent = BTreeMap::from([(key.clone(), before)]);
    let post = BTreeMap::<Vec<u8>, Vec<u8>>::new();

    assert_eq!(
        check_transition(
            11,
            &delta,
            |raw| parent.get(raw).cloned(),
            |raw| post.get(raw).cloned(),
            &crate::guard::cid_lifecycle::GenesisReference::default(),
        ),
        Ok(())
    );

    let reference = GenesisReference {
        institutions: BTreeMap::from([(
            (crate::guard::cid_lifecycle::Namespace::Private.id(), cid),
            GenesisInstitutionIdentity {
                institution_code: *b"SFGQ",
                town_code: Vec::new(),
                created_at: 10,
            },
        )]),
    };
    assert_eq!(
        check_transition(
            11,
            &delta,
            |raw| parent.get(raw).cloned(),
            |raw| post.get(raw).cloned(),
            &reference,
        ),
        Err(crate::guard::cid_lifecycle::GuardError::GenesisInstitutionDeleted)
    );
}

#[test]
fn candidate_identity_requires_active_normal_voter_and_locks_identity_fields() {
    let cid = citizen_cid_number("candidate-guard");
    let parent = citizen_state(&cid);
    let candidate_key = crate::guard::cid_lifecycle::storage_key::candidate_identity(&cid);
    let mut created = parent.clone();
    created.insert(candidate_key.clone(), candidate_identity(2).encode());
    let creation_delta =
        BTreeMap::from([(candidate_key.clone(), created.get(&candidate_key).cloned())]);
    assert_eq!(
        check_transition(
            2,
            &creation_delta,
            |key| parent.get(key).cloned(),
            |key| created.get(key).cloned(),
            &crate::guard::cid_lifecycle::GenesisReference::default(),
        ),
        Ok(())
    );
    assert!(
        crate::guard::cid_lifecycle::storage_key::enumerated_prefixes()
            .contains(&crate::guard::cid_lifecycle::storage_key::candidate_identity_prefix())
    );
    assert_eq!(
        validate_candidate_identity(&cid, &|key| created.get(key).cloned()),
        Ok(())
    );

    // 没有投票身份时不能生成竞选身份。 / If you don't have a voting status, you can't generate a campaign identity.
    let mut without_voting = citizen_state(&cid);
    without_voting.remove(&storage_key::voting_identity(&cid));
    without_voting.insert(candidate_key.clone(), candidate_identity(2).encode());
    assert_eq!(
        validate_candidate_identity(&cid, &|key| without_voting.get(key).cloned()),
        Err(crate::guard::cid_lifecycle::GuardError::CitizenCandidateIdentityWithoutVotingIdentity)
    );

    // 候选人的出生区划、性别和出生日期一经写入不得改变。 / The candidate's birth zoning, gender and date of birth shall not be changed once it is written.
    let mut changed_locked = created.clone();
    let mut changed = candidate_identity(3);
    changed.birth_date = 20010101;
    changed_locked.insert(candidate_key.clone(), changed.encode());
    let locked_delta = BTreeMap::from([(
        candidate_key.clone(),
        changed_locked.get(&candidate_key).cloned(),
    )]);
    assert_eq!(
        check_transition(
            3,
            &locked_delta,
            |key| created.get(key).cloned(),
            |key| changed_locked.get(key).cloned(),
            &crate::guard::cid_lifecycle::GenesisReference::default(),
        ),
        Err(crate::guard::cid_lifecycle::GuardError::CitizenCandidateIdentityLockedFieldChanged)
    );

    // 姓名可更新，但 updated_at 必须等于发生变化的当前区块。 / The name can be updated, but the updated_at must be equal to the current block that has changed.
    let mut renamed = created.clone();
    let mut renamed_identity = candidate_identity(3);
    renamed_identity.family_name = b"Updated".to_vec();
    renamed.insert(candidate_key.clone(), renamed_identity.encode());
    let rename_delta =
        BTreeMap::from([(candidate_key.clone(), renamed.get(&candidate_key).cloned())]);
    assert_eq!(
        check_transition(
            3,
            &rename_delta,
            |key| created.get(key).cloned(),
            |key| renamed.get(key).cloned(),
            &crate::guard::cid_lifecycle::GenesisReference::default(),
        ),
        Ok(())
    );
    assert_eq!(
        check_transition(
            4,
            &rename_delta,
            |key| created.get(key).cloned(),
            |key| renamed.get(key).cloned(),
            &crate::guard::cid_lifecycle::GenesisReference::default(),
        ),
        Err(crate::guard::cid_lifecycle::GuardError::CitizenCandidateIdentityUpdateHeightInvalid)
    );

    // SCALE 值必须精确消费，尾随字节同样拒绝。 / THE SCALE VALUE MUST BE ACCURATELY CONSUMED, AND THE TAILING BYTE IS ALSO REJECTED.
    let mut malformed = created.clone();
    malformed
        .get_mut(&candidate_key)
        .expect("candidate identity")
        .push(0xff);
    assert_eq!(
        validate_candidate_identity(&cid, &|key| malformed.get(key).cloned()),
        Err(
            crate::guard::cid_lifecycle::GuardError::StorageValueDecodeFailed(
                "CandidateIdentityByCid"
            )
        )
    );
}

#[test]
fn candidate_identity_can_only_be_deleted_with_cid_and_voting_revocation() {
    let cid = citizen_cid_number("candidate-revoke");
    let candidate_key = crate::guard::cid_lifecycle::storage_key::candidate_identity(&cid);
    let mut parent = citizen_state(&cid);
    parent.insert(candidate_key.clone(), candidate_identity(2).encode());

    let mut illegal = parent.clone();
    illegal.remove(&candidate_key);
    let illegal_delta = BTreeMap::from([(candidate_key.clone(), None)]);
    assert_eq!(
        check_transition(
            3,
            &illegal_delta,
            |key| parent.get(key).cloned(),
            |key| illegal.get(key).cloned(),
            &crate::guard::cid_lifecycle::GenesisReference::default(),
        ),
        Err(crate::guard::cid_lifecycle::GuardError::CitizenCandidateIdentityDeleted)
    );

    let registry_key = crate::guard::cid_lifecycle::storage_key::citizen_registry(&cid);
    let voting_key = crate::guard::cid_lifecycle::storage_key::voting_identity(&cid);
    let mut revoked = illegal;
    let mut registry: CitizenCidRecord = decode_exact(
        revoked.get(&registry_key).expect("cid registry"),
        "CidRegistry",
    )
    .expect("registry decodes");
    registry.status = crate::guard::cid_lifecycle::CitizenCidStatus::Revoked;
    registry.revoked_at = Some(3);
    revoked.insert(registry_key.clone(), registry.encode());
    let mut voting: CitizenVotingIdentity = decode_exact(
        revoked.get(&voting_key).expect("voting identity"),
        "VotingIdentityByCid",
    )
    .expect("voting identity decodes");
    voting.citizen_status = crate::guard::cid_lifecycle::CitizenStatus::Revoked;
    voting.updated_at = 3;
    revoked.insert(voting_key.clone(), voting.encode());
    let lawful_delta = BTreeMap::from([
        (
            registry_key,
            revoked
                .get(&crate::guard::cid_lifecycle::storage_key::citizen_registry(
                    &cid,
                ))
                .cloned(),
        ),
        (
            voting_key,
            revoked
                .get(&crate::guard::cid_lifecycle::storage_key::voting_identity(
                    &cid,
                ))
                .cloned(),
        ),
        (candidate_key, None),
    ]);
    assert_eq!(
        check_transition(
            3,
            &lawful_delta,
            |key| parent.get(key).cloned(),
            |key| revoked.get(key).cloned(),
            &crate::guard::cid_lifecycle::GenesisReference::default(),
        ),
        Ok(())
    );
}

#[test]
fn person_cid_country_guard_uses_the_single_national_selector() {
    let own = citizen_cid_number("country-guard");
    let parsed = genesis::cid::number::parse_cid_number_parts_bytes(&own).unwrap();
    assert_eq!(parse_cid(&own).unwrap(), parsed.institution);
    let country = genesis::cid::code::COUNTRY_CODE;
    let other = if country == *b"CN" { *b"US" } else { *b"CN" };
    let r5 = format!(
        "{}{}",
        std::str::from_utf8(&other).unwrap(),
        &parsed.r5[2..]
    );
    let year = std::str::from_utf8(&own)
        .unwrap()
        .split('-')
        .last()
        .unwrap();
    let payload = format!(
        "{}{}{}{}",
        r5, parsed.institution_code_text, parsed.n9, year
    );
    let check = genesis::cid::number::checksum_char_m1(&payload, parsed.profit);
    let foreign = format!(
        "{}-{}{}-{}-{}",
        r5, parsed.institution_code_text, check, parsed.n9, year
    )
    .into_bytes();
    assert!(
        genesis::cid::number::parse_cid_number_parts_bytes(&foreign).is_ok(),
        "外来CID夹具必须结构及校验和有效"
    );
    assert!(
        parse_cid(&foreign).is_err(),
        "有效的其它国家人主体CID也不能写入本国身份命名空间"
    );
}

#[test]
fn cid_guard_keeps_its_existing_rules_for_u32_year_cids() {
    for institution in ["CTZN", "NATP", "CGOV", "NRC"] {
        for year in [2026u32, 10000, u32::MAX] {
            let cid = genesis::cid::generator::generate_cid_number(
                genesis::cid::generator::GenerateCidNumberInput {
                    public_key: "node-cid-year",
                    p1: "1",
                    province_code: "GD",
                    province_name: "广东省",
                    city_code: "001",
                    city_name: "荔湾市",
                    year,
                    institution,
                },
            )
            .unwrap();
            assert_eq!(
                parse_cid(cid.as_bytes()).unwrap(),
                genesis::cid::code::institution_code_from_str(institution).unwrap()
            );
        }
    }
}

#[test]
fn frozen_institution_identity_is_read_from_original_records_and_cannot_be_deleted() {
    use sc_service::ChainSpec;
    let spec = node::chain::ChainSpec::from_json_bytes(
        include_bytes!("../../../chains/citizenchain-cn.json").to_vec(),
    )
    .unwrap();
    let storage = spec.as_storage_builder().build_storage().unwrap();
    let executor = sc_executor::WasmExecutor::<sp_io::SubstrateHostFunctions>::default();
    let version =
        sc_service::resolve_state_version_from_wasm::<_, sp_runtime::traits::BlakeTwo256>(
            &storage, &executor,
        )
        .unwrap();
    let state = crate::guard::GenesisState::new(storage, version).unwrap();
    let reference = GenesisReference::from_frozen(&state).unwrap();
    let state = std::sync::Arc::new(state);
    let prepared = crate::guard::PreparedGenesis::new(state.clone());
    assert_eq!(
        prepared.cid.as_ref().unwrap().institutions,
        reference.institutions,
        "冻结创世机构身份金标不得因精简丢失或改写"
    );
    assert!(!reference.institutions.is_empty());
    let ((namespace, cid), identity) = reference.institutions.iter().next().unwrap();
    let namespace = if *namespace == Namespace::Public.id() {
        Namespace::Public
    } else {
        Namespace::Private
    };
    let record = InstitutionRecord {
        full_name: b"fixture".to_vec(),
        short_name: b"fixture".to_vec(),
        full_name_zh: b"fixture".to_vec(),
        short_name_zh: b"fixture".to_vec(),
        full_name_en: b"Test Institution".to_vec(),
        short_name_en: b"Test Institution".to_vec(),
        town_code: identity.town_code.clone(),
        legal_representative: None,
        institution_code: identity.institution_code,
        created_at: identity.created_at,
    };
    let key = storage_key::institution(namespace, cid);
    assert!(state.read(&key).is_none(), "冻结原始命名空间没有被改写");
    let parent = BTreeMap::from([(key.clone(), record.encode())]);
    let deleted = BTreeMap::from([(key, None)]);
    assert_eq!(
        check_transition(
            1,
            &deleted,
            |k| parent.get(k).cloned(),
            |_| None,
            &reference
        ),
        Err(GuardError::GenesisInstitutionDeleted)
    );
}

#[test]
fn institution_layout_conversion_keeps_genesis_identity_rules() {
    let cid = genesis::cid::generator::generate_cid_number(
        genesis::cid::generator::GenerateCidNumberInput {
            public_key: "guard-layout-identity",
            p1: "1",
            province_code: "GD",
            province_name: "广东省",
            city_code: "001",
            city_name: "荔湾市",
            year: 2026,
            institution: "SFGQ",
        },
    )
    .unwrap()
    .into_bytes();
    let mut record = private_record();
    record.created_at = 0;
    record.legal_representative = Some(entitybase::LegalRepresentative {
        family_name: b"fixture".to_vec(),
        given_name: b"person".to_vec(),
        person_cid: citizen_cid_number("layout-identity"),
    });
    let representative = record.legal_representative.as_ref().unwrap();
    // 夹具准确保留旧账户字段，但节点生产代码只调用Runtime所属解码器。 / Fixtures accurately retains the old account field, but the node production code only calls the decoder belonging to Runtime.
    let legacy = (
        &record.full_name,
        &record.short_name,
        &record.town_code,
        Some((
            &representative.family_name,
            &representative.given_name,
            &representative.person_cid,
            [77u8; 32],
        )),
        record.institution_code,
        record.created_at,
    )
        .encode();
    let before = runtime::guard_institution(&legacy, runtime::InstitutionLayout::Legacy).unwrap();
    // 历史字节没有译名字段，不用当前夹具译名冒充旧事实。 / Legacy bytes contain no translation fields; current fixture translations cannot stand in for old facts.
    let mut historical = record.clone();
    historical.full_name_zh.clear();
    historical.short_name_zh.clear();
    historical.full_name_en.clear();
    historical.short_name_en.clear();
    assert_eq!(before, historical);
    let key = storage_key::institution(Namespace::Private, &cid);
    let mut accounts = BTreeMap::new();
    for kind in
        entitybase::accounts::required_protocol_account_kinds(record.institution_code, &cid, None)
            .unwrap()
    {
        let name = institution_protocol_account_name(*kind);
        let address = institution_kind_by_name(&cid, name)
            .unwrap()
            .derive(CC58_FORMAT);
        accounts.insert(
            storage_key::institution_account_id(Namespace::Private, &cid, name),
            InstitutionAccountRecord {
                address,
                initial_balance: 0,
                created_at: 0,
            }
            .encode(),
        );
        accounts.insert(
            storage_key::account_registered(Namespace::Private, &address),
            RegisteredInstitution {
                cid_number: cid.clone(),
                account_name: name.to_vec(),
            }
            .encode(),
        );
    }
    let reference = GenesisReference {
        institutions: BTreeMap::from([(
            (Namespace::Private.id(), cid),
            GenesisInstitutionIdentity {
                institution_code: record.institution_code,
                town_code: record.town_code.clone(),
                created_at: record.created_at,
            },
        )]),
    };
    let check = |after: Option<Vec<u8>>| {
        check_transition(
            8,
            &BTreeMap::from([(key.clone(), after.clone())]),
            |k| {
                if k == key {
                    Some(before.encode())
                } else {
                    accounts.get(k).cloned()
                }
            },
            |k| {
                if k == key {
                    after.clone()
                } else {
                    accounts.get(k).cloned()
                }
            },
            &reference,
        )
    };
    assert_eq!(check(Some(record.encode())), Ok(()));
    record.town_code = b"changed".to_vec();
    assert_eq!(
        check(Some(record.encode())),
        Err(GuardError::GenesisInstitutionChanged)
    );
    assert_eq!(check(None), Err(GuardError::GenesisInstitutionDeleted));
    let mut corrupt = legacy;
    corrupt.push(0);
    assert!(runtime::guard_institution(&corrupt, runtime::InstitutionLayout::Legacy).is_err());
}

#[test]
fn indexed_province_city_check_matches_every_city_in_the_single_area_source() {
    use genesis::cid::country::area::{for_each_area, AreaItem};
    let mut cities = 0;
    for_each_area(|item| {
        if let AreaItem::City(city) = item {
            let r5 = [city.province_code.as_bytes(), city.city_code.as_bytes()].concat();
            let cid = cid_with_unchecked_tail(&r5, b"NRC", b'0', b"X", b"");
            assert_eq!(parse_cid(&cid), Ok(*b"NRC\0"), "索引不得漏掉真实省市组合");
            cities += 1;
        }
    });
    assert_eq!(
        cities, 2872,
        "沿用既有地区真源金标，不能通过减少地区绕过检查"
    );
    for r5 in [b"GDZZZ", b"ZZ001"] {
        assert!(parse_cid(&cid_with_unchecked_tail(r5, b"NRC", b'0', b"X", b"")).is_err());
    }
}
