//! 登记基准并准备身份和机构数据。 / Register benchmarks and prepare identity and institution data.

// This is free and unencumbered software released into the public domain.
//
// Anyone is free to copy, modify, publish, use, compile, sell, or
// distribute this software, either in source code form or as a compiled
// binary, for any purpose, commercial or non-commercial, and by any
// means.
//
// In jurisdictions that recognize copyright laws, the author or authors
// of this software dedicate any and all copyright interest in the
// software to the public domain. We make this dedication for the benefit
// of the public at large and to the detriment of our heirs and
// successors. We intend this dedication to be an overt act of
// relinquishment in perpetuity of all present and future rights to this
// software under copyright law.
//
// THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND,
// EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF
// MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT.
// IN NO EVENT SHALL THE AUTHORS BE LIABLE FOR ANY CLAIM, DAMAGES OR
// OTHER LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE,
// ARISING FROM, OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR
// OTHER DEALINGS IN THE SOFTWARE.
//
// For more information, please refer to <http://unlicense.org>

frame_benchmarking::define_benchmarks!(
    [frame_benchmarking, BaselineBench::<Runtime>]
    [frame_system, SystemBench::<Runtime>]
    [frame_system_extensions, SystemExtensionsBench::<Runtime>]
    [pallet_asset_conversion, AssetConversion]
    [pallet_balances, Balances]
    [pallet_utility, Utility]
    [pallet_revive, Revive]
    [pallet_timestamp, Timestamp]
    [prbbankissue, PrbBankIssue]
    [fullnodeissue, FullnodeIssue]
    [citizenissue, CitizenIssue]
    [resolutionissue, ResolutionIssue]
    [identity, Identity]
    [difficulty, Difficulty]
    [onchain, Onchain]
    [citizenpay, CitizenPay]
    [crosschain, CrossChain]
    [legislation, Legislation]
    // 公私实体分别登记岗位、任职和业务权限。 / Public and private entities register positions, positions and business powers respectively.
    [destroy, Destroy]
    [manage, crate::Manage]
    [publicentity, PublicEntity]
    [privateentity, PrivateEntity]
    [personal, Personal]
    [multisig, Multisig]
    [internalvote, InternalVote]
    [jointvote, JointVote]
    [voteengine, VoteEngine]
    [legislatevote, LegislateVote]
    [citizenvote, CitizenVote]
    [upgrade, Upgrade]
);

/// 机构付款的真实 Runtime 基准夹具。 / Real Runtime fixtures for institutional payments.
pub struct InstitutionPaymentBenchmark;

use alloc::vec::Vec;
use entitybase::payment::{InstitutionPayment, InstitutionPaymentKind, PaymentCid};
use frame_support::traits::Currency;
use genesis::cid::country::country_cb::COUNTRY_CB;

use crate::{AccountId, Balances, Runtime};

impl InstitutionPaymentBenchmark {
    pub(crate) fn account_administrator_fixture() -> (Vec<AccountId>, PaymentCid) {
        let nrc = &COUNTRY_CB[0];
        let institution = PaymentCid::try_from(nrc.cid_number.as_bytes().to_vec()).unwrap();
        if !publicentity::Institutions::<Runtime>::contains_key(&institution) {
            crate::configs::RuntimeGenesisSeeder::seed_institutions();
        }
        let mut wallets = (0..1989)
            .map(|index| frame_benchmarking::account("payment-admin", index, 0))
            .collect::<Vec<_>>();
        wallets[0] = AccountId::new(crate::mldsa::account_id(&crate::mldsa::public_key(&[0x4a; 32])));
        drop(Balances::make_free_balance_be(&wallets[0], 10_000));
        seed_benchmark_identities(&wallets);
        let role: publicentity::RoleCodeOf = entitybase::roles::ROLE_CODE_ACCOUNT_ADMINISTRATOR
            .to_vec()
            .try_into()
            .unwrap();
        publicentity::InstitutionRoles::<Runtime>::insert(
            &institution,
            &role,
            entitybase::InstitutionRole {
                cid_number: institution.clone(),
                role_code: role.clone(),
                role_name: entitybase::roles::ACCOUNT_ADMINISTRATOR
                    .role_name
                    .as_bytes()
                    .to_vec()
                    .try_into()
                    .unwrap(),
                term_required: false,
                role_status: entitybase::InstitutionRoleStatus::Active,
                seats: 1989,
            },
        );
        publicentity::Pallet::<Runtime>::benchmark_seed_role_assignments(
            &institution,
            &role,
            wallets.clone(),
        )
        .unwrap();
        (wallets, institution)
    }
}

impl multisig::BenchmarkSetup<AccountId> for InstitutionPaymentBenchmark {
    fn payment() -> (Vec<AccountId>, InstitutionPayment<AccountId>) {
        let (wallets, institution) = Self::account_administrator_fixture();
        let source = AccountId::new(COUNTRY_CB[0].main_account);
        drop(Balances::make_free_balance_be(&source, 10_000_000));
        (wallets, InstitutionPayment {
            kind: InstitutionPaymentKind::Native,
            institution, source, recipient: AccountId::new([0xc8; 32]),
            amount: 10_000, remark: Default::default(),
        })
    }
}

use crate::configs::*;
use crate::{PublicEntity, RuntimeOrigin, System};
use entitybase::RolePermissionOperation;
use sp_core::sr25519;
use sp_runtime::{traits::IdentifyAccount, MultiSigner};

/// FRAME benchmark 的临时 sr25519 签名夹具。 / Temporary sr25519 signature fixtures of FRAME benchmark.
///
/// 使用 Polkadot SDK host crypto 把私钥只放在 benchmark externalities keystore； / Use Polkadot SDK host crypto to put the private key only in the benchmark externalities keystore;
/// runtime 代码和链上 Storage 均不保存 benchmark 私钥。 / The runtime code and on-chain Storage do not save the benchmark private key.
#[cfg(feature = "runtime-benchmarks")]
pub struct RuntimeCitizenIdentityBenchmarkHelper;

#[cfg(feature = "runtime-benchmarks")]
impl identity::BenchmarkHelper<AccountId, identity::pallet::SignatureOf<Runtime>>
    for RuntimeCitizenIdentityBenchmarkHelper
{
    fn signer() -> (sr25519::Public, AccountId) {
        let public = sp_io::crypto::sr25519_generate(0.into(), None);
        let account_id = MultiSigner::Sr25519(public).into_account();
        (public, account_id)
    }

    #[allow(clippy::expect_used)]
    fn sign(signer: &sr25519::Public, message: &[u8]) -> identity::pallet::SignatureOf<Runtime> {
        // BenchmarkHelper trait 不返回 Result；夹具缺失或越界属于基准环境配置错误，必须停止。 / BenchmarkHelper trait does not return Result; fixtures missing or crossing the boundary is a reference environment configuration error and must be stopped.
        let signature = sp_io::crypto::sr25519_sign(0.into(), signer, message)
            .expect("benchmark keystore must contain the generated sr25519 signer");
        signature
            .0
            .to_vec()
            .try_into()
            .expect("sr25519 signature must fit the runtime signature bound")
    }

    fn registration_wallet(seed: u8) -> AccountId {
        let public = crate::mldsa::public_key(&[seed; 32]);
        let account = AccountId::new(crate::mldsa::account_id(&public));
        crate::extrinsic::PqPublicKey::insert(&account, public);
        account
    }

    fn registration_sign(
        seed: u8,
        message: &[u8],
        envelope: bool,
    ) -> identity::pallet::SignatureOf<Runtime> {
        let (public, signature) =
            crate::mldsa::sign_with_public(&[seed; 32], message).expect("benchmark ML-DSA signature");
        let bytes = if envelope {
            crate::mldsa::encode_pq_signature(&public, &signature)
        } else {
            signature.0.to_vec()
        };
        bytes.try_into().expect("registration signature fits")
    }
}

#[cfg(feature = "runtime-benchmarks")]
pub(crate) fn seed_benchmark_identities(wallets: &[AccountId]) {
    for who in wallets {
        <RuntimeCitizenIdentityReader as voteengine::CitizenIdentityReader<AccountId>>::benchmark_seed_identity(who, &voteengine::PopulationScope::Country);
    }
}

#[cfg(feature = "runtime-benchmarks")]
pub(crate) fn seed_benchmark_public_seats(
    cid_number: &'static str,
    institution_code: genesis::cid::code::InstitutionCode,
) -> Result<AccountId, ()> {
    let mut offset = 0;
    for role in entitybase::roles::fixed_role_specs(institution_code) {
        if role.role_code == entitybase::roles::ROLE_CODE_LEGAL_REPRESENTATIVE {
            continue;
        }
        let end = offset + role.seats;
        let wallets: Vec<AccountId> = (offset..end)
            .map(|index| frame_benchmarking::account(cid_number, index, 0))
            .collect();
        seed_benchmark_identities(&wallets);
        PublicEntity::benchmark_seed_role_assignments(
            cid_number.as_bytes(),
            role.role_code,
            wallets,
        )
        .map_err(|_| ())?;
        offset = end;
    }
    Ok(frame_benchmarking::account(cid_number, 0, 0))
}

#[cfg(feature = "runtime-benchmarks")]
pub(crate) fn seed_benchmark_joint_members_origin() -> Result<RuntimeOrigin, ()> {
    use genesis::cid::{
        code::{NRC, PRB, PRC},
        country::{country_cb::COUNTRY_CB, country_ch::COUNTRY_CH},
    };

    let nrc = COUNTRY_CB.first().ok_or(())?;
    let cid = publicentity::CidNumberOf::<Runtime>::try_from(nrc.cid_number.as_bytes().to_vec())
        .map_err(|_| ())?;
    if !publicentity::Institutions::<Runtime>::contains_key(&cid) {
        crate::configs::RuntimeGenesisSeeder::seed_institutions();
    }
    // 各机构的合成钱包进入真实的身份和任职校验路径。 / The synthetic wallets of each institution enter the real identity and job verification path.
    let proposer = seed_benchmark_public_seats(nrc.cid_number, NRC)?;
    for entry in COUNTRY_CB.iter().skip(1) {
        seed_benchmark_public_seats(entry.cid_number, PRC)?;
    }
    for entry in COUNTRY_CH {
        seed_benchmark_public_seats(entry.cid_number, PRB)?;
    }
    Ok(RuntimeOrigin::from(frame_system::RawOrigin::Signed(
        proposer,
    )))
}

#[cfg(feature = "runtime-benchmarks")]
pub(crate) fn direct_registration_benchmark_registry(
    city_registry: bool,
) -> publicentity::benchmarks::Registry<AccountId> {
    let size = if city_registry {
        MaxSnapshotVoters::get()
    } else {
        1
    };
    registry_fixture(city_registry, size)
}

fn registry_fixture(
    city_registry: bool,
    size: u32,
) -> publicentity::benchmarks::Registry<AccountId> {
    use voteengine::CitizenIdentityReader as _;
    use entitybase::{
        InstitutionAssignment, InstitutionAssignmentSource, InstitutionAssignmentStatus,
        InstitutionRole, InstitutionRoleStatus, RoleBusinessPermission,
    };
    use publicentity::pallet::{
        InstitutionRoleAssignments, InstitutionRolePermissions, InstitutionRoles, Institutions,
        UsedRoleCodes,
    };

    let province = *b"GZ";
    let city = *b"018";
    let number = if city_registry {
        genesis::cid::generator::generate_cid_number(
            genesis::cid::generator::GenerateCidNumberInput {
                public_key: "direct-registration-benchmark-city-registry",
                p1: "0",
                province_code: "GZ",
                province_name: "贵州省",
                city_code: "018",
                city_name: "基准市",
                year: 2026,
                institution: "CREG",
            },
        )
        .unwrap()
    } else {
        entitybase::institution::federal_registry_institution()
            .cid_number
            .into()
    };
    let city_cid: publicentity::pallet::CidNumberOf<Runtime> =
        number.into_bytes().try_into().unwrap();
    let role_code = if city_registry {
        entitybase::roles::ROLE_CODE_CITY_REGISTRY_COMMISSIONER
    } else {
        entitybase::roles::ROLE_CODE_FEDERAL_REGISTRY_COMMISSIONER
    };
    let role: publicentity::roles::RoleCodeOf = role_code.to_vec().try_into().unwrap();
    let caller = frame_benchmarking::account("direct-registration-city-registrar", size - 1, 0);
    let registry = publicentity::benchmarks::Registry {
        caller,
        cid: city_cid.to_vec(),
        role: role.to_vec(),
        province: province.to_vec(),
        city: city.to_vec(),
    };
    if city_registry && size == 1 && Institutions::<Runtime>::contains_key(&city_cid) {
        return registry;
    }
    let inst_name: publicentity::pallet::AccountNameOf<Runtime> =
        b"Benchmark City Registry".to_vec().try_into().unwrap();
    Institutions::<Runtime>::insert(
        &city_cid,
        publicentity::InstitutionInfo {
            full_name: inst_name.clone(),
            short_name: inst_name.clone(),
            full_name_zh: inst_name.clone(),
            short_name_zh: inst_name.clone(),
            full_name_en: inst_name.clone(),
            short_name_en: inst_name,
            town_code: Default::default(),
            legal_representative: None,
            institution_code: if city_registry { *b"CREG" } else { *b"FRG\0" },
            created_at: 1,
        },
    );
    let assignments: publicentity::roles::RoleAssignmentsOf<Runtime> = (0..size)
        .map(|index| {
            let wallet =
                frame_benchmarking::account("direct-registration-city-registrar", index, 0);
            RuntimeCitizenIdentityReader::benchmark_seed_identity(
                &wallet,
                &voteengine::PopulationScope::Country,
            );
            let person_cid = RuntimeCitizenIdentityReader::person_cid(&wallet).unwrap();
            InstitutionAssignment {
                cid_number: city_cid.clone(),
                person_cid: person_cid.to_vec().try_into().unwrap(),
                role_code: role.clone(),
                term_start: 0,
                term_end: 0,
                assignment_source: InstitutionAssignmentSource::Registry,
                assignment_source_ref:
                    alloc::vec![b'r'; entitybase::roles::ASSIGNMENT_SOURCE_REF_MAX_BYTES as usize]
                        .try_into()
                        .unwrap(),
                assignment_status: InstitutionAssignmentStatus::Active,
            }
        })
        .collect::<Vec<_>>()
        .try_into()
        .unwrap();
    InstitutionRoles::<Runtime>::insert(
        &city_cid,
        &role,
        InstitutionRole {
            cid_number: city_cid.clone(),
            role_code: role.clone(),
            role_name: b"Registration".to_vec().try_into().unwrap(),
            term_required: false,
            role_status: InstitutionRoleStatus::Active,
            seats: size,
        },
    );
    InstitutionRoleAssignments::<Runtime>::insert(&city_cid, &role, assignments);
    let permissions: publicentity::roles::RolePermissionsOf<Runtime> =
        alloc::vec![RoleBusinessPermission {
            role_subject: entitybase::RoleSubject {
                cid_number: city_cid.clone(),
                role_code: role.clone()
            },
            business_action_id: entitybase::BusinessActionId {
                module_tag: entitybase::business_action::MODULE_INSTITUTION_REGISTRATION
                    .to_vec()
                    .try_into()
                    .unwrap(),
                action_code: entitybase::business_action::ACTION_REGISTER_INSTITUTION,
            },
            operation: RolePermissionOperation::Propose,
        }]
        .try_into()
        .unwrap();
    InstitutionRolePermissions::<Runtime>::insert(&city_cid, &role, permissions);
    UsedRoleCodes::<Runtime>::insert(&city_cid, &role, true);
    ::genesis::chain::Phase::<Runtime>::put(::genesis::chain::pallet::ChainPhase::Operation);

    registry
}

#[cfg(feature = "runtime-benchmarks")]
fn benchmark_registration_recipient(actor: &[u8]) -> [u8; 32] {
    use entitybase::{InstitutionMultisigQuery, accounts::AccountRegistry};
    if let Some(account) = RuntimeInstitutionQuery::lookup_institution_account(actor, genesis::accounts::RESERVED_NAME_PAY) {
        return *account.as_ref();
    }
    let cid = publicentity::CidNumberOf::<Runtime>::try_from(actor.to_vec()).unwrap();
    let code = genesis::cid::number::parse_cid_number_parts_bytes(actor).unwrap().institution;
    PublicEntity::seed_protocol_accounts(&cid, code, None, System::block_number());
    *RuntimeInstitutionQuery::lookup_institution_account(actor, genesis::accounts::RESERVED_NAME_PAY).unwrap().as_ref()
}

#[cfg(feature = "runtime-benchmarks")]
fn benchmark_registration_payer() -> AccountId {
    use frame_support::traits::Currency;
    let seed = [0x97; 32];
    let who = AccountId::new(crate::mldsa::account_id(&crate::mldsa::public_key(&seed)));
    let _ = Balances::deposit_creating(&who, 2_000_000 + crate::EXISTENTIAL_DEPOSIT);
    who
}

#[cfg(feature = "runtime-benchmarks")]
fn benchmark_registration_payment(
    caller: &AccountId, actor: &[u8], role: &[u8], cid: &[u8],
    registration: &entitybase::registration::NewInstitutionRegistration, private: bool,
) -> entitybase::registration::RegistrationPayment {
    use entitybase::registration::{RegistrationPayment, RegistrationPaymentIntent};
    let seed = [0x97; 32];
    let public = crate::mldsa::public_key(&seed);
    let wallet = crate::mldsa::account_id(&public);
    let recipient = benchmark_registration_recipient(actor);
    let expires_at = crate::Timestamp::get() / 1000 + 60;
    let (_, payload) = RegistrationPaymentIntent {
        genesis: System::block_hash(0).as_ref(), registrar_wallet: caller.as_ref(),
        cid: core::str::from_utf8(cid).unwrap(), registrar: core::str::from_utf8(actor).unwrap(),
        role, registration, wallet: &wallet, recipient: &recipient, private, expires_at,
    }.payload().unwrap();
    let message = genesis::sign::signing_message(genesis::sign::OP_SIGN_ONSTATE_CONFIRM, &payload);
    let signature = crate::mldsa::encode_pq_signature(&public, &crate::mldsa::sign(&seed, &message).unwrap())
        .try_into().unwrap();
    RegistrationPayment { wallet, recipient, expires_at, signature }
}

#[cfg(feature = "runtime-benchmarks")]
impl publicentity::benchmarks::BenchmarkSetup for Runtime {
    fn registration_payer() -> AccountId { benchmark_registration_payer() }

    fn registration_payment(
        registry: &publicentity::benchmarks::Registry<AccountId>, cid: &[u8],
        registration: &entitybase::registration::NewInstitutionRegistration,
    ) -> entitybase::registration::RegistrationPayment {
        benchmark_registration_payment(&registry.caller, &registry.cid, &registry.role, cid, registration, false)
    }

    fn prepare_name_index() {
        let ready = entitybase::institution_name::IndexProgress {
            cursor: None,
            ready: true,
        };
        publicentity::PublicRegistrationIndex::<Runtime>::put(&ready);
        publicentity::InstitutionNameIndex::<Runtime>::put(&ready);
        privateentity::InstitutionNameIndex::<Runtime>::put(ready);
    }

    fn registry() -> publicentity::benchmarks::Registry<AccountId> {
        <Self as publicentity::benchmarks::BenchmarkSetup>::federal_registry_for_direct_registration(
        )
    }
    fn federal_registry_for_direct_registration() -> publicentity::benchmarks::Registry<AccountId> {
        direct_registration_benchmark_registry(false)
    }

    fn city_registry_for_direct_registration() -> publicentity::benchmarks::Registry<AccountId> {
        direct_registration_benchmark_registry(true)
    }
}

#[cfg(feature = "runtime-benchmarks")]
impl privateentity::benchmarks::BenchmarkSetup for Runtime {
    fn registration_payer() -> AccountId { benchmark_registration_payer() }

    fn registration_payment(
        registry: &privateentity::benchmarks::Registry<AccountId>, cid: &[u8],
        registration: &entitybase::registration::NewInstitutionRegistration,
    ) -> entitybase::registration::RegistrationPayment {
        let representative = &registration.representative;
        let person_cid = identity::CidNumberBound::try_from(representative.person_cid.clone())
            .expect("benchmark representative CID fits");
        identity::CandidateIdentityByCid::<Runtime>::mutate(person_cid, |candidate| {
            let candidate = candidate.as_mut().expect("benchmark representative has a candidate record");
            candidate.family_name = representative.family_name.clone().try_into()
                .expect("benchmark representative family name fits");
            candidate.given_name = representative.given_name.clone().try_into()
                .expect("benchmark representative given name fits");
        });
        benchmark_registration_payment(&registry.caller, &registry.cid, &registry.role, cid, registration, true)
    }

    fn registration_recipient(registrar: &[u8]) -> [u8; 32] { benchmark_registration_recipient(registrar) }

    fn registration_wallet(index: u32) -> AccountId {
        let seed = sp_io::hashing::blake2_256(&[b"registration-admin" as &[u8], &index.to_le_bytes()].concat());
        AccountId::new(crate::mldsa::account_id(&crate::mldsa::public_key(&seed)))
    }

    fn registration_signature(index: u32, message: &[u8; 32]) -> Vec<u8> {
        let seed = sp_io::hashing::blake2_256(&[b"registration-admin" as &[u8], &index.to_le_bytes()].concat());
        crate::mldsa::encode_pq_signature(&crate::mldsa::public_key(&seed), &crate::mldsa::sign(&seed, message).unwrap())
    }

    fn prepare_name_index() {
        let ready = entitybase::institution_name::IndexProgress {
            cursor: None,
            ready: true,
        };
        publicentity::InstitutionNameIndex::<Runtime>::put(&ready);
        privateentity::InstitutionNameIndex::<Runtime>::put(ready);
    }

    fn self_registration_registry() -> privateentity::benchmarks::Registry<AccountId> {
        let mut registry = <Self as privateentity::benchmarks::BenchmarkSetup>::city_registry_for_direct_registration();
        let synthetic = publicentity::CidNumberOf::<Runtime>::try_from(registry.cid.clone()).unwrap();
        let canonical = genesis::cid::official::city_registry_cid(
            &[registry.province.as_slice(), registry.city.as_slice()].concat(),
        ).unwrap();
        registry.cid = canonical.into_bytes();
        let canonical = publicentity::CidNumberOf::<Runtime>::try_from(registry.cid.clone()).unwrap();
        let institution = publicentity::Institutions::<Runtime>::get(synthetic).unwrap();
        publicentity::Institutions::<Runtime>::insert(canonical, institution);
        registry
    }

    fn registry() -> privateentity::benchmarks::Registry<AccountId> {
        <Self as privateentity::benchmarks::BenchmarkSetup>::federal_registry_for_direct_registration()
    }
    fn federal_registry_for_direct_registration() -> privateentity::benchmarks::Registry<AccountId>
    {
        let registry = direct_registration_benchmark_registry(false);
        privateentity::benchmarks::Registry {
            caller: registry.caller,
            cid: registry.cid,
            role: registry.role,
            province: registry.province,
            city: registry.city,
        }
    }

    fn city_registry_for_direct_registration() -> privateentity::benchmarks::Registry<AccountId> {
        let registry = direct_registration_benchmark_registry(true);
        privateentity::benchmarks::Registry {
            caller: registry.caller,
            cid: registry.cid,
            role: registry.role,
            province: registry.province,
            city: registry.city,
        }
    }
}

#[cfg(feature = "runtime-benchmarks")]
impl legislation::benchmarks::BenchmarkSetup for Runtime {
    fn authority(action: u32) -> legislation::benchmarks::Authority<AccountId> {
        use entitybase::InstitutionRoleAuthorizationQuery;
        System::set_block_number(1);
        super::Timestamp::set_timestamp(1800000000000);
        let find = |code| {
            genesis::cid::country::country_lf::COUNTRY_LF
                .iter()
                .find(|entry| {
                    genesis::cid::code::institution_code_from_cid_number(entry.cid_number)
                        == Some(code)
                })
                .expect("真实立法机构必须存在")
        };
        let house = find(*b"NRP\0");
        let senate = find(*b"NSN\0");
        let legislature = find(*b"NLG\0");
        let house_cid: publicentity::CidNumberOf<Runtime> =
            house.cid_number.as_bytes().to_vec().try_into().unwrap();
        if !publicentity::Institutions::<Runtime>::contains_key(&house_cid) {
            crate::configs::RuntimeGenesisSeeder::seed_institutions();
        }
        let mut proposer = None;
        for (index, entry) in [house, senate].into_iter().enumerate() {
            let cid: publicentity::CidNumberOf<Runtime> =
                entry.cid_number.as_bytes().to_vec().try_into().unwrap();
            let role = entitybase::roles::member_composition_by_identity(
                genesis::cid::code::institution_code_from_cid_number(entry.cid_number).unwrap(),
                cid.as_slice(),
            )
            .expect("立法基准机构必须有成员岗位规格")
            .role_code
            .to_vec();
            let code =
                genesis::cid::code::institution_code_from_cid_number(entry.cid_number).unwrap();
            let seats = entitybase::roles::member_composition_by_identity(code, cid.as_slice())
                .map(|spec| spec.max_members)
                .or_else(|| {
                    entitybase::roles::fixed_role_seats_by_identity(
                        code,
                        cid.as_slice(),
                        role.as_slice(),
                    )
                })
                .unwrap_or(MaxSnapshotVoters::get());
            let accounts = (0..seats)
                .map(|i| frame_benchmarking::account::<AccountId>("law-member", i, index as u32))
                .collect::<Vec<_>>();
            seed_benchmark_identities(&accounts);
            PublicEntity::benchmark_seed_role(
                cid.as_slice(),
                role.as_slice(),
                action,
                accounts.clone(),
            )
            .unwrap();
            if index == 0 {
                proposer = Some((accounts[0].clone(), role.to_vec()));
            }
        }
        let (caller, role) = proposer.unwrap();
        assert!(RuntimeInstitutionRoleAuthorization::is_authorized(
            &caller,
            &entitybase::RoleSubject {
                cid_number: house_cid.to_vec(),
                role_code: role.clone()
            },
            &entitybase::BusinessActionId {
                module_tag: legislation::MODULE_TAG.to_vec(),
                action_code: action
            },
            entitybase::RolePermissionOperation::Propose
        ));
        <RuntimeCitizenIdentityReader as voteengine::CitizenIdentityReader<AccountId>>::benchmark_seed_identity(&caller,&voteengine::PopulationScope::Country);
        legislation::benchmarks::Authority {
            caller,
            actor: house_cid.to_vec(),
            role,
            houses: sp_runtime::sp_std::vec![
                house.cid_number.as_bytes().to_vec(),
                senate.cid_number.as_bytes().to_vec(),
            ],
            executive: genesis::cid::country::country_zf::COUNTRY_ZF[0]
                .cid_number
                .as_bytes()
                .to_vec(),
            legislature: legislature.cid_number.as_bytes().to_vec(),
        }
    }
}

/// 基准用决议销毁保留投票引擎的真实执行业务链。 / Use resolution destruction to measure real vote-engine execution.
impl voteengine::benchmarks::BenchmarkSetup for Runtime {
    fn recovery(cancel: bool) -> (u128, AccountId) {
        use frame_support::traits::Currency;
        use frame_system::RawOrigin;
        let entry = &genesis::cid::country::country_cb::COUNTRY_CB[0];
        let cid: voteengine::CidNumber = entry.cid_number.as_bytes().to_vec().try_into().unwrap();
        if !publicentity::Institutions::<Runtime>::contains_key(&cid) {
            crate::configs::RuntimeGenesisSeeder::seed_institutions();
        }
        let wallet = AccountId::new(entry.main_account);
        drop(Balances::make_free_balance_be(&wallet, 5_000_000_000));
        let roster = (0..entitybase::roles::NRC_COMMITTEE_SEATS)
            .map(|index| frame_benchmarking::account(entry.cid_number, index, 0))
            .collect::<Vec<AccountId>>();
        seed_benchmark_identities(&roster);
        PublicEntity::benchmark_seed_role_assignments(&cid, entitybase::roles::ROLE_CODE_COMMITTEE_MEMBER, roster.clone()).unwrap();
        System::set_block_number(1);
        super::Timestamp::set_timestamp(1800000000000);
        let proposal = voteengine::Pallet::<Runtime>::next_proposal_id();
        let proposer = roster[0].clone();
        crate::Destroy::propose_destroy(
            RawOrigin::Signed(proposer.clone()).into(), cid,
            entitybase::roles::ROLE_CODE_COMMITTEE_MEMBER.to_vec().try_into().unwrap(),
            wallet, 100_000,
        ).unwrap();
        if cancel {
            BenchmarkCancellation::put(proposal);
        }
        (proposal, proposer)
    }
}

struct BenchmarkCancellationPrefix;
impl frame_support::traits::StorageInstance for BenchmarkCancellationPrefix {
    fn pallet_prefix() -> &'static str { "RuntimeBenchmark" }
    const STORAGE_PREFIX: &'static str = "VoteCancellation";
}
type BenchmarkCancellation = frame_support::storage::types::StorageValue<BenchmarkCancellationPrefix, u128, frame_support::pallet_prelude::OptionQuery>;

/// 只在基准构建中授权当前夹具的已通过提案取消。 / Authorize cancellation of the active fixture only in benchmark builds.
pub struct BenchmarkVote;
impl voteengine::InternalVoteResultCallback for BenchmarkVote {
    fn on_internal_vote_finalized(_: u128, _: bool) -> Result<voteengine::ProposalExecutionOutcome, sp_runtime::DispatchError> {
        Ok(voteengine::ProposalExecutionOutcome::Ignored)
    }
    fn can_cancel_passed_proposal(id: u128) -> Result<voteengine::ProposalCancelDecision, sp_runtime::DispatchError> {
        if BenchmarkCancellation::get() == Some(id) {
            Ok(voteengine::ProposalCancelDecision::Allow)
        } else {
            Ok(voteengine::ProposalCancelDecision::Ignored)
        }
    }
}

impl ::manage::grandpakey::BenchmarkInput for Runtime {
    fn change(
        kind: ::manage::GrandpaKeyChangeKind,
        mode: entitybase::configuration::GovernanceMode,
        seats: u32,
        full_quorum: bool,
    ) -> ::manage::grandpakey::BenchmarkChange<Self> {
        use ::manage::grandpakey::{approval_signing_digest, proof_signing_digest};
        use entitybase::configuration::{ConfigurationSigner, GovernanceMode, RoleApproval};
        use entitybase::roles::{ROLE_CODE_LEGAL_REPRESENTATIVE, ROLE_CODE_SYSTEM_ADMINISTRATOR};
        use sp_core::ed25519;

        // 快照基准在计时前迁移旧换钥记录。 / Migrate legacy key records before timing a snapshot benchmark.
        ::manage::grandpakey::migrate_grandpa_keys::<Runtime>(
            frame_support::weights::Weight::MAX,
        )
        .expect("benchmark GRANDPA state must migrate");
        let cid = ::manage::GrandpaCid::try_from(COUNTRY_CB[0].cid_number.as_bytes().to_vec())
            .unwrap();
        if !publicentity::Institutions::<Runtime>::contains_key(&cid) {
            crate::configs::RuntimeGenesisSeeder::seed_institutions();
        }
        let legal =
            ::manage::GrandpaRole::truncate_from(ROLE_CODE_LEGAL_REPRESENTATIVE.to_vec());
        let admin =
            ::manage::GrandpaRole::truncate_from(ROLE_CODE_SYSTEM_ADMINISTRATOR.to_vec());
        for (role, spec) in [
            (&legal, entitybase::roles::LEGAL_REPRESENTATIVE),
            (&admin, entitybase::roles::SYSTEM_ADMINISTRATOR),
        ] {
            if !publicentity::InstitutionRoles::<Runtime>::contains_key(&cid, role) {
                publicentity::InstitutionRoles::<Runtime>::insert(
                    &cid,
                    role,
                    entitybase::InstitutionRole {
                        cid_number: cid.clone(),
                        role_code: role.clone(),
                        role_name: spec.role_name.as_bytes().to_vec().try_into().unwrap(),
                        term_required: false,
                        role_status: entitybase::InstitutionRoleStatus::Active,
                        seats: if role == &admin {
                            seats
                        } else {
                            1
                        },
                    },
                );
            }
        }
        let seeds: Vec<[u8; 32]> = (0..=seats)
            .map(|index| sp_io::hashing::blake2_256(&index.to_le_bytes()))
            .collect();
        let wallets: Vec<_> = seeds
            .iter()
            .map(|seed| AccountId::new(crate::mldsa::account_id(&crate::mldsa::public_key(seed))))
            .collect();
        seed_benchmark_identities(&wallets);
        PublicEntity::benchmark_seed_role_assignments(&cid, &legal, wallets[..1].to_vec()).unwrap();
        let representative = <crate::configs::RuntimeSystemInstitutions as ::manage::Institutions<AccountId>>::person(&wallets[0]).unwrap();
        publicentity::Institutions::<Runtime>::mutate(&cid, |record| {
            record.as_mut().unwrap().legal_representative = Some(entitybase::LegalRepresentative {
                family_name: b"Fixture".to_vec().try_into().unwrap(),
                given_name: b"Representative".to_vec().try_into().unwrap(),
                person_cid: representative.try_into().unwrap(),
            });
        });
        let seats = seats as usize;
        PublicEntity::benchmark_seed_role_assignments(&cid, &admin, wallets[1..=seats].to_vec())
            .unwrap();

        let key_type = sp_core::crypto::KeyTypeId(*b"gran");
        let old = sp_io::crypto::ed25519_generate(key_type, None);
        let new = sp_io::crypto::ed25519_generate(key_type, None);
        let mut authorities = pallet_grandpa::Pallet::<Runtime>::grandpa_authorities();
        if authorities.is_empty() {
            // 空白基准状态也使用与创世相同的权威规模。 / Match the genesis authority count in an empty benchmark state.
            for _ in 1..COUNTRY_CB.len() {
                let public = sp_io::crypto::ed25519_generate(key_type, None);
                authorities.push((sp_consensus_grandpa::AuthorityId::from(public), 1));
            }
        }
        let previous = ::manage::CurrentGrandpaKeys::<Runtime>::get(&cid);
        if let Some(previous) = previous {
            ::manage::GrandpaKeyOwnerByKey::<Runtime>::remove(previous);
        }
        let old_authority = sp_consensus_grandpa::AuthorityId::from(old);
        if let Some(authority) = authorities.iter_mut().find(|(key, _)| {
            previous.is_some_and(|previous| {
                *key == sp_consensus_grandpa::AuthorityId::from(ed25519::Public::from_raw(previous))
            })
        }) {
            authority.0 = old_authority;
        } else {
            authorities.push((old_authority, 1));
        }
        pallet_grandpa::Authorities::<Runtime>::put(
            pallet_grandpa::BoundedAuthorityList::try_from(authorities).unwrap(),
        );
        ::manage::CurrentGrandpaKeys::<Runtime>::insert(&cid, old.0);
        ::manage::GrandpaKeyOwnerByKey::<Runtime>::insert(old.0, &cid);

        let include_lr = mode == GovernanceMode::LrAdministrators;
        let start = if include_lr { 0 } else { 1 };
        let who = wallets[start].clone();
        let role = if include_lr {
            legal.clone()
        } else {
            admin.clone()
        };
        let expected = crate::Manage::governance_state(&cid).unwrap().hash;
        let change = ::manage::GrandpaKeyChange {
            mode,
            expected,
            new_public_key: new.0,
            proof_nonce: ::manage::NextGrandpaKeyProofNonce::<Runtime>::get(&cid),
            proof_expires_at: crate::System::block_number() + 30,
        };
        let proof = ::manage::GrandpaKeyProofPayload {
            genesis_hash: crate::System::block_hash(0u32),
            actor_cid_number: cid.clone(),
            actor_role_code: role.clone(),
            initiator_account_id: who.clone(),
            old_public_key: old.0,
            new_public_key: new.0,
            current_set_id: pallet_grandpa::Pallet::<Runtime>::current_set_id(),
            proof_nonce: change.proof_nonce,
            proof_expires_at: change.proof_expires_at,
            change_kind: kind,
        };
        let digest = proof_signing_digest(&proof);
        let old_signature = sp_io::crypto::ed25519_sign(key_type, &old, &digest)
            .unwrap()
            .0;
        let new_signature = sp_io::crypto::ed25519_sign(key_type, &new, &digest)
            .unwrap()
            .0;
        let end = if include_lr && !full_quorum { (seats + 1) / 2 } else { seats };
        let approvals = (start..=end)
            .map(|index| {
                let signer = wallets[index].clone();
                let role = if index == 0 {
                    legal.to_vec()
                } else {
                    admin.to_vec()
                };
                let person =
                    <crate::configs::RuntimeSystemInstitutions as ::manage::Institutions<
                        AccountId,
                    >>::person(&signer)
                    .unwrap();
                let digest = approval_signing_digest(
                    &proof,
                    &mode,
                    &expected,
                    &ConfigurationSigner {
                        role: role.clone(),
                        person,
                    },
                );
                let public = crate::mldsa::public_key(&seeds[index]);
                let signature = crate::mldsa::sign(&seeds[index], &digest).unwrap();
                RoleApproval {
                    role,
                    signer,
                    signature: crate::mldsa::encode_pq_signature(&public, &signature),
                }
            })
            .collect();
        ::manage::grandpakey::BenchmarkChange {
            who,
            cid,
            role,
            change,
            old_signature,
            new_signature,
            approvals,
        }
    }
}
