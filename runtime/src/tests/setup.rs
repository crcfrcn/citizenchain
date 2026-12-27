//! 隔离链环境与共用测试数据 / Isolated state and shared fixtures

use super::*;

pub(super) fn new_test_ext() -> sp_io::TestExternalities {
    // 每个测试克隆同一份只读创世存储，再使用各自的外部执行环境。
    static GENESIS: std::sync::OnceLock<sp_core::storage::Storage> = std::sync::OnceLock::new();
    let storage = GENESIS
        .get_or_init(|| {
            crate::RuntimeGenesisConfig::default()
                .build_storage()
                .expect("runtime test storage should build")
        })
        .clone();
    let mut ext = sp_io::TestExternalities::new(storage);
    ext.execute_with(|| {
        System::set_block_number(1);
        // 链上时间 = 2026-07-02 00:00 UTC,使公民身份夹具护照(20260630-20360630) / On-chain time = 2026-07-02 00:00 UTC, so that citizenship fixtures passport (20260630-20360630)
        // 落在投票资格的护照有效期窗口内。 / Within the validity window of the passport of the voting qualification.
        pallet_timestamp::Pallet::<crate::Runtime>::set_timestamp(1_782_950_400_000);
        identity::PopulationReadyDate::<crate::Runtime>::put(20260702);
    });
    ext
}

pub(super) fn test_area_code(bytes: &[u8]) -> identity::AreaCodeBound {
    bytes.to_vec().try_into().expect("area code fits")
}

pub(super) fn test_cid_number(bytes: &[u8]) -> identity::CidNumberBound {
    bytes.to_vec().try_into().expect("cid number fits")
}

/// 按 tag 生成真实规则 CID 号(格式/校验和/机构码全合规)。 / Generate the real rule CID number by tag (format/checksum/institution code fully compliant).
pub(super) fn real_cid_number(tag: &str, institution: &str, p1: &str) -> Vec<u8> {
    genesis::cid::generator::generate_cid_number(
        genesis::cid::generator::GenerateCidNumberInput {
            public_key: tag,
            p1,
            province_code: "GD",
            province_name: "广东省",
            city_code: "001",
            city_name: "荔湾市",
            year: 2026,
            institution,
        },
    )
    .expect("cid should generate")
    .into_bytes()
}

pub(super) fn build_voting_identity_payload(
    account_id: AccountId,
    cid_number: &[u8],
    province_code: &[u8],
    city_code: &[u8],
    town_code: &[u8],
) -> identity::VotingIdentityPayload<AccountId> {
    identity::VotingIdentityPayload {
        cid_number: test_cid_number(cid_number),
        account_id,
        passport_valid_from: 20260630,
        passport_valid_until: 20360630,
        citizen_status: identity::CitizenStatus::Normal,
        residence_province_code: test_area_code(province_code),
        residence_city_code: test_area_code(city_code),
        residence_town_code: test_area_code(town_code),
    }
}

/// 按链端授权结构构造身份写入授权并签名。 / According to the chain-end authorization structure, the identity is written to authorize and signed.
///
/// 返回 `(身份版本, 授权有效期, 签名)`，三者必须与 extrinsic 入参完全一致； / Return `(identity version, authorization validity period, signature)`, all three must be completely consistent with the extrinsic entry;
/// 版本读链上当前值、有效期按链上时间推算，与生产端取值方式相同。 / The current value and validity period on the version reading chain are extraporated according to the time on the chain, which is the same as the value method at the production end.
pub(super) fn sign_citizen_identity_authorization<P: codec::Encode + Clone>(
    signer_pair: &sr25519::Pair,
    cid_number: &identity::CidNumberBound,
    payload: &P,
) -> (u64, u64, identity::pallet::SignatureOf<Runtime>) {
    use frame_support::traits::UnixTime;

    let expected_identity_version =
        identity::VotingEligibilityVersionCount::<Runtime>::get(cid_number);
    let expires_at = <Timestamp as UnixTime>::now().as_secs().saturating_add(identity::MAX_CID_AUTHORIZATION_LIFETIME_SECS);
    let authorization = identity::CitizenIdentityAuthorization {
        genesis_hash: frame_system::Pallet::<Runtime>::block_hash(0u32),
        payload: payload.clone(),
        expected_identity_version,
        expires_at,
    };
    let signature = sign_citizen_identity_payload(signer_pair, &authorization);
    (expected_identity_version, expires_at, signature)
}

pub(super) fn sign_citizen_identity_payload(
    signer_pair: &sr25519::Pair,
    payload: &impl codec::Encode,
) -> identity::pallet::SignatureOf<Runtime> {
    let msg = genesis::sign::signing_message(
        genesis::sign::OP_SIGN_CITIZEN_IDENTITY,
        &payload.encode(),
    );
    signer_pair
        .sign(&msg)
        .0
        .to_vec()
        .try_into()
        .expect("citizen identity signature fits")
}

pub(super) fn sign_citizen_identity_message(
    signer_pair: &sr25519::Pair,
    op_tag: u8,
    payload: &[u8],
) -> identity::pallet::SignatureOf<Runtime> {
    signer_pair
        .sign(&genesis::sign::signing_message(op_tag, payload))
        .0
        .to_vec()
        .try_into()
        .expect("citizen identity signature fits")
}

pub(super) fn cid_backup_pairs(main: &AccountId) -> [sr25519::Pair; 2] {
    [1u8, 2].map(|slot| {
        let mut seed = codec::Encode::encode(main);
        seed.push(slot);
        sr25519::Pair::from_seed(&sp_io::hashing::blake2_256(&seed))
    })
}

pub(super) fn cid_accounts(main: &AccountId) -> [AccountId; 3] {
    let [first, second] = cid_backup_pairs(main);
    [
        main.clone(),
        AccountId::new(first.public().0),
        AccountId::new(second.public().0),
    ]
}

pub(super) fn sign_cid_occupy(
    signer: &sr25519::Pair,
    cid_number: &identity::CidNumberBound,
    account_id: &AccountId,
    expires_at: u64,
) -> [identity::pallet::SignatureOf<Runtime>; 3] {
    let payload = cid_occupy_payload(cid_number, account_id, expires_at);
    let [first, second] = cid_backup_pairs(account_id);
    [signer, &first, &second].map(|pair| {
        sign_citizen_identity_message(pair, genesis::sign::OP_SIGN_CID_OCCUPY, &payload)
    })
}

pub(super) fn cid_occupy_payload(
    cid: &identity::CidNumberBound,
    main: &AccountId,
    expires_at: u64,
) -> Vec<u8> {
    codec::Encode::encode(&identity::CidOccupyAuthorization {
        genesis_hash: System::block_hash(0),
        cid_number: cid.clone(),
        accounts: cid_accounts(main),
        add_backups: false,
        expires_at,
    })
}

pub(super) fn self_occupy(
    main: AccountId,
    cid: identity::CidNumberBound,
) -> frame_support::dispatch::DispatchResult {
    let expires_at = cid_authorization_expires_at();
    let payload = cid_occupy_payload(&cid, &main, expires_at);
    let signatures = cid_backup_pairs(&main).map(|pair| {
        sign_citizen_identity_message(&pair, genesis::sign::OP_SIGN_CID_OCCUPY, &payload)
    });
    let [_, first, second] = cid_accounts(&main);
    Identity::self_occupy_cid(
        RuntimeOrigin::signed(main),
        cid,
        [first, second],
        expires_at,
        signatures,
    )
}

/// 注册局换绑时，新账户签署完整绑定快照；当前账户不参与本入口签名。 / When the registry changes the binding, the new account signs the complete binding snapshot; the current account does not participate in this entry signature.
pub(super) fn sign_cid_registrar_rebind(
    signer_pair: &sr25519::Pair,
    cid_number: &identity::CidNumberBound,
    current_account_id: &AccountId,
    new_account_id: &AccountId,
    expires_at: u64,
) -> identity::pallet::SignatureOf<Runtime> {
    let payload = codec::Encode::encode(&identity::CidRebindAuthorization {
        genesis_hash: System::block_hash(0),
        cid_number: cid_number.clone(),
        slot: identity::CidSlot::Main,
        current_account_id: current_account_id.clone(),
        new_account_id: new_account_id.clone(),
        accounts: Identity::binding_accounts(cid_number)
            .map(|wallets| wallets.map(Some))
            .unwrap_or_else(|| [Some(current_account_id.clone()), None, None]),
        expires_at,
    });
    sign_citizen_identity_message(
        signer_pair,
        genesis::sign::OP_SIGN_CID_REGISTRAR_REBIND,
        &payload,
    )
}

/// runtime 集成夹具按链上 Timestamp.Now 按协议签发 600 秒首次绑定授权。 / Runtime integrated fixtures issues the first binding authorization for 600 seconds according to Timestamp.Now on the chain.
pub(super) fn cid_authorization_expires_at() -> u64 {
    Timestamp::get().saturating_div(1_000).saturating_add(identity::MAX_CID_AUTHORIZATION_LIFETIME_SECS)
}

/// 仅在测试外部执行环境为钱包准备符合协议的人员身份。 / Only test the external execution environment to prepare the identity of the person who complies with the agreement for the wallet.
pub(super) fn fixture_person(wallet: &AccountId, kind: &str) -> identity::CidNumberBound {
    if let Some(person_cid) = identity::Pallet::<Runtime>::person_cid(wallet) {
        return person_cid;
    }
    let raw = real_cid_number(&alloc::format!("fixture-person-{wallet:?}"), kind, "1");
    let cid_number = test_cid_number(&raw);
    identity::AccountIdByCid::<Runtime>::insert(&cid_number, wallet);
    identity::CidByAccountId::<Runtime>::insert(wallet, &cid_number);
    identity::CidRegistry::<Runtime>::insert(
        &cid_number,
        identity::CidRecord {
            registrar_cid_number: Default::default(),
            commitment: [0u8; 32],
            residence_province_code: Default::default(),
            residence_city_code: Default::default(),
            status: identity::CidRecordStatus::Active,
            registered_at: 1,
            revoked_at: None,
        },
    );
    cid_number
}

pub(super) fn fixture_candidate(wallet: &AccountId) -> identity::CidNumberBound {
    let cid = fixture_person(wallet, "CTZN");
    let now = System::block_number();
    if !identity::VotingIdentityByCid::<Runtime>::contains_key(&cid) {
        identity::VotingIdentityByCid::<Runtime>::insert(
            &cid,
            identity::VotingIdentity {
                passport_valid_from: 19700101,
                passport_valid_until: 29991231,
                citizen_status: identity::CitizenStatus::Normal,
                residence_province_code: Default::default(),
                residence_city_code: Default::default(),
                residence_town_code: Default::default(),
                updated_at: now,
            },
        );
    }
    identity::CandidateIdentityByCid::<Runtime>::insert(
        &cid,
        identity::CandidateIdentity {
            birth_province_code: Default::default(),
            birth_city_code: Default::default(),
            birth_town_code: Default::default(),
            family_name: b"Fixture".to_vec().try_into().unwrap(),
            given_name: b"Candidate".to_vec().try_into().unwrap(),
            citizen_sex: identity::CitizenSex::Male,
            birth_date: 20000101,
            updated_at: now,
        },
    );
    cid
}

pub(super) fn fixture_private_registration_people(wallets: &[AccountId; 6]) -> [identity::CidNumberBound; 6] {
    // 匿名居民、实名居民、匿名公民、实名公民、投票公民、竞选公民。
    core::array::from_fn(|index| {
        let wallet = &wallets[index];
        let cid = match index {
            0 | 1 => fixture_person(wallet, "NATP"),
            2 | 3 => fixture_person(wallet, "CTZN"),
            _ => fixture_candidate(wallet),
        };
        if matches!(index, 1 | 3 | 4 | 5) {
            identity::RealNameIdentityByCid::<Runtime>::insert(&cid, [7; 32]);
        }
        if index == 4 {
            identity::CandidateIdentityByCid::<Runtime>::remove(&cid);
        }
        cid
    })
}

pub(super) fn fixture_public_role_people(
    cid: &publicentity::CidNumberOf<Runtime>,
    role: &[u8],
    wallets: &[AccountId],
) {
    let role = publicentity::RoleCodeOf::try_from(role.to_vec()).unwrap();
    let rows: publicentity::roles::RoleAssignmentsOf<Runtime> = wallets
        .iter()
        .map(|wallet| entitybase::InstitutionAssignment {
            cid_number: cid.clone(),
            person_cid: fixture_candidate(wallet),
            role_code: role.clone(),
            term_start: 0,
            term_end: 0,
            assignment_source: entitybase::InstitutionAssignmentSource::Genesis,
            assignment_source_ref: Default::default(),
            assignment_status: entitybase::InstitutionAssignmentStatus::Active,
        })
        .collect::<Vec<_>>()
        .try_into()
        .unwrap();
    PublicEntity::put_role_assignments(cid, role, rows);
}

/// 用固定机构账户夹具建立指定岗位的人员身份与任职。 / Use fixed institutional account fixtures to establish the identity and position of the designated position.
// 合成钱包按机构 CID 与席位编号生成，岗位权限仍由测试中的真实绑定与任职装配校验。 / The synthetic wallet is generated according to the institutional CID and seat number, and the position authority is still verified by the real binding and job assembly in the test.
pub(super) fn fixture_seat_wallets(cid: &str) -> Vec<[u8; 32]> {
    let seats = entitybase::institution::fixed_institution_by_cid(cid.as_bytes())
        .expect("测试机构存在固定席位")
        .expected_len;
    (0..seats)
        .map(|index| {
            sp_io::hashing::blake2_256(&codec::Encode::encode(&(b"test-seat", cid, index)))
        })
        .collect()
}

pub(super) fn foundation_fixture_wallet() -> [u8; 32] {
    sp_io::hashing::blake2_256(b"foundation-person-fixture")
}

pub(super) fn fixture_fixed_role_wallets(cid: &str, role: &[u8], wallets: &[[u8; 32]]) {
    let cid = cid
        .as_bytes()
        .to_vec()
        .try_into()
        .expect("institution CID fits");
    let wallets: Vec<_> = wallets.iter().copied().map(AccountId::new).collect();
    fixture_public_role_people(&cid, role, &wallets);
}

pub(super) fn setup_frg_citizen_identity_admin() -> (
    sr25519::Pair,
    AccountId,
    publicentity::pallet::CidNumberOf<Runtime>,
    publicentity::RoleCodeOf,
) {
    let registrar_pair =
        sr25519::Pair::from_string("//frg-citizen-identity-admin", None).expect("registrar pair");
    let registrar = AccountId::new(registrar_pair.public().0);
    let federal_registry = entitybase::institution::federal_registry_institution();
    let main_account = AccountId::new(federal_registry.main_account);
    // 测试仅在隔离状态中建立有效联邦专员任职。
    let cid_number: publicentity::pallet::CidNumberOf<Runtime> = federal_registry
        .cid_number
        .as_bytes()
        .to_vec()
        .try_into()
        .expect("FRG CID fits");
    let account_name: publicentity::pallet::AccountNameOf<Runtime> =
        genesis::accounts::RESERVED_NAME_MAIN
            .to_vec()
            .try_into()
            .expect("account name fits");
    let person_cid = fixture_candidate(&registrar);
    publicentity::AccountRegisteredCid::<Runtime>::insert(
        main_account.clone(),
        entitybase::RegisteredInstitution {
            cid_number: cid_number.clone(),
            account_name: account_name.clone(),
        },
    );
    publicentity::InstitutionAccounts::<Runtime>::insert(
        &cid_number,
        account_name,
        entitybase::InstitutionAccountInfo {
            account_id: main_account,
            initial_balance: 0,
            created_at: 0,
        },
    );
    publicentity::Institutions::<Runtime>::insert(
        &cid_number,
        entitybase::InstitutionInfo {
            full_name: "联邦注册局测试机构"
                .as_bytes()
                .to_vec()
                .try_into()
                .expect("full name fits"),
            short_name: "注册局测试"
                .as_bytes()
                .to_vec()
                .try_into()
                .expect("short name fits"),
            full_name_zh: "联邦注册局测试机构".as_bytes().to_vec().try_into().unwrap(),
            short_name_zh: "注册局测试".as_bytes().to_vec().try_into().unwrap(),
            full_name_en: "Federal Registry Test Institution"
                .as_bytes()
                .to_vec()
                .try_into()
                .unwrap(),
            short_name_en: "Registry Test".as_bytes().to_vec().try_into().unwrap(),
            town_code: Default::default(),
            legal_representative: None,
            institution_code: genesis::cid::code::FRG,
            created_at: 0,
        },
    );
    let role_code: publicentity::RoleCodeOf =
        entitybase::roles::ROLE_CODE_FEDERAL_REGISTRY_COMMISSIONER
            .to_vec()
            .try_into()
            .expect("role code fits");
    publicentity::InstitutionRoles::<Runtime>::insert(
        &cid_number,
        &role_code,
        entitybase::InstitutionRole {
            cid_number: cid_number.clone(),
            role_code: role_code.clone(),
            role_name: entitybase::roles::FEDERAL_REGISTRY_COMMISSIONER
                .role_name
                .as_bytes()
                .to_vec()
                .try_into()
                .expect("role name fits"),
            term_required: false,
            role_status: entitybase::InstitutionRoleStatus::Active,
            seats: entitybase::roles::capacity(
                &entitybase::roles::FEDERAL_REGISTRY_COMMISSIONER,
                <Runtime as publicentity::Config>::MaxRoleEntries::get(),
            ),
        },
    );
    let assignments: publicentity::roles::RoleAssignmentsOf<Runtime> =
        vec![entitybase::InstitutionAssignment {
            cid_number: cid_number.clone(),
            person_cid,
            role_code: role_code.clone(),
            term_start: 0,
            term_end: 0,
            assignment_source: entitybase::InstitutionAssignmentSource::Genesis,
            assignment_source_ref: Default::default(),
            assignment_status: entitybase::InstitutionAssignmentStatus::Active,
        }]
        .try_into()
        .expect("assignment fits");
    PublicEntity::put_role_assignments(
        cid_number.clone(),
        role_code.clone(),
        assignments,
    );
    let permission_specs = entitybase::fixed_role_permission_specs(
        genesis::cid::code::FRG,
        cid_number.as_slice(),
        role_code.as_slice(),
    );
    let permissions: publicentity::RolePermissionsOf<Runtime> = permission_specs
        .into_iter()
        .map(|spec| entitybase::RoleBusinessPermission {
            role_subject: entitybase::RoleSubject {
                cid_number: cid_number.clone(),
                role_code: role_code.clone(),
            },
            business_action_id: entitybase::BusinessActionId {
                module_tag: spec
                    .module_tag
                    .to_vec()
                    .try_into()
                    .expect("module tag fits"),
                action_code: spec.action_code,
            },
            operation: spec.operation,
        })
        .collect::<Vec<_>>()
        .try_into()
        .expect("fixed permissions fit");
    publicentity::InstitutionRolePermissions::<Runtime>::insert(
        cid_number.clone(),
        role_code.clone(),
        permissions,
    );
    assert!(
        <publicentity::Pallet<Runtime> as entitybase::InstitutionRoleQuery<AccountId>>::is_active_assignment(
            cid_number.as_slice(),
            &registrar,
            role_code.as_slice(),
        ),
        "联邦注册局专员测试任职必须在测试链日期有效"
    );
    let role_subject = entitybase::RoleSubject {
        cid_number: cid_number.to_vec(),
        role_code: role_code.to_vec(),
    };
    let business_action = entitybase::BusinessActionId {
        module_tag: entitybase::business_action::MODULE_CITIZEN_IDENTITY.to_vec(),
        action_code: entitybase::business_action::ACTION_OCCUPY_CID,
    };
    let stored_permissions =
        publicentity::InstitutionRolePermissions::<Runtime>::get(&cid_number, &role_code);
    assert!(
        stored_permissions.iter().any(|permission| {
            permission.role_subject.cid_number.as_slice() == cid_number.as_slice()
                && permission.role_subject.role_code.as_slice() == role_code.as_slice()
                && permission.business_action_id.module_tag.as_slice()
                    == entitybase::business_action::MODULE_CITIZEN_IDENTITY
                && permission.business_action_id.action_code
                    == entitybase::business_action::ACTION_OCCUPY_CID
                && permission.operation == entitybase::RolePermissionOperation::Propose
        }),
        "联邦注册局专员测试权限存储必须包含公民 CID 占号提案权限"
    );
    assert!(
        <RuntimeInstitutionCapabilityPolicy as entitybase::InstitutionCapabilityPolicy>::allows(
            cid_number.as_slice(),
            &business_action,
            entitybase::RolePermissionOperation::Propose,
        ),
        "FRG 必须拥有公民 CID 占号顶层能力"
    );
    assert!(
        <publicentity::Pallet<Runtime> as entitybase::InstitutionRoleAuthorizationQuery<
            AccountId,
        >>::role_has_permission(
            &role_subject,
            &business_action,
            entitybase::RolePermissionOperation::Propose,
        ),
        "联邦注册局专员岗位必须登记公民 CID 占号权限"
    );
    assert!(
        RuntimeInstitutionRoleAuthorization::is_authorized(
            &registrar,
            &role_subject,
            &business_action,
            entitybase::RolePermissionOperation::Propose,
        ),
        "联邦注册局专员测试主体必须拥有公民 CID 占号权限"
    );
    (registrar_pair, registrar, cid_number, role_code)
}

pub(super) fn stake_account() -> AccountId {
    AccountId::new(genesis::cid::country::country_ch::COUNTRY_CH[0].stake_account)
}

pub(super) fn reserved_main_account() -> AccountId {
    AccountId::new(genesis::cid::country::country_cb::COUNTRY_CB[1].main_account)
}

pub(super) fn reserved_pay_account() -> AccountId {
    AccountId::new(genesis::cid::country::country_ch::COUNTRY_CH[0].pay_account)
}

pub(super) fn ordinary_account() -> AccountId {
    AccountId::new([99u8; 32])
}

/// L2 清算账户 fixture 地址(资金白名单 / 防占号用例)。 / L2 Clearing account fixture address (fund white list / anti-occupy number use case).
pub(super) fn clearing_account() -> AccountId {
    AccountId::new([0xC1u8; 32])
}

/// 在 `privateentity` 反向索引把 `clearing_account()` 登记为某 SFGF 的「清算账户」。 / In the reverse index of `privateentity`, register `clearing_account()` as the "clearing account" of an SFGF.
/// 读写 storage,必须在 `execute_with` 内调用。 / Read and write storage, which must be called in `execute_with`.
pub(super) fn register_clearing_account() {
    let cid_number: privateentity::CidNumberOf<Runtime> = b"GD001-SCB05-000000002-2026"
        .to_vec()
        .try_into()
        .expect("测试 CID 长度合法");
    let account_name: privateentity::AccountNameOf<Runtime> = "清算账户"
        .as_bytes()
        .to_vec()
        .try_into()
        .expect("清算账户名长度合法");
    privateentity::AccountRegisteredCid::<Runtime>::insert(
        clearing_account(),
        entitybase::RegisteredInstitution {
            cid_number,
            account_name,
        },
    );
}

// 原独立金标从cases迁为共享测试常量，数值保持，不按生产实现推导。 / The original independent golden fixtures was moved from cases to a shared test constant, the numerical value was maintained, and it was not derived according to the production implementation.
pub(super) const EXPECTED_PUBLIC_INSTITUTIONS: usize = 49_593;
