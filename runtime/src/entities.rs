//! 机构、岗位、注册局和公民身份适配。 / Institution, role, registry and identity adapters.

use super::*;
#[cfg(feature = "runtime-benchmarks")]
use crate::benchmarks::direct_registration_benchmark_registry;

pub struct RuntimeRegistryAuthority;

pub(crate) fn cid_institution_code(
    cid_number: &[u8],
) -> Option<genesis::cid::code::InstitutionCode> {
    let text = core::str::from_utf8(cid_number).ok()?;
    genesis::cid::code::institution_code_from_cid_number(text.trim())
}

fn private_registration_name_matches(cid: &identity::CidNumberBound, family: &[u8], given: &[u8]) -> bool {
    identity::CandidateIdentityByCid::<Runtime>::get(cid)
        .filter(|candidate| entitybase::registration::valid_representative_names(
            &candidate.family_name, &candidate.given_name, false,
        ))
        .map_or_else(
            || family.is_empty() && given.is_empty(),
            |candidate| family == candidate.family_name.as_slice() && given == candidate.given_name.as_slice(),
        )
}

impl entitybase::RegistryAuthority<AccountId> for RuntimeRegistryAuthority {
    fn wallet_binding_state(signer: &AccountId) -> Option<[u8; 32]> {
        crate::Identity::wallet_binding_state(signer)
    }

    fn can_initialize_registration_roles(actor: &[u8]) -> bool {
        PublicEntity::federal_registration_can_initialize_roles(actor)
            || PublicEntity::city_registration_can_initialize_roles(actor)
    }

    fn can_change_registration(
        who: &AccountId, source: &[u8], role: &[u8], destination: &[u8], area: &[u8; 5],
    ) -> bool {
        let now = crate::System::block_number();
        if !Self::can_initialize_registration_roles(source)
            || !is_registry_business_officer(who, source, role)
            || institution_role_directory(destination) != Some(true)
            || entitybase::institution::closing::stopped(source, now)
            || entitybase::institution::closing::stopped(destination, now)
            || genesis::cid::country::area::city_area(area).is_none()
        {
            return false;
        }
        if destination == genesis::cid::country::country_zf::FEDERAL_REGISTRY_CID.as_bytes() {
            return true;
        }
        PublicEntity::city_registration_can_initialize_roles(destination)
            && genesis::cid::number::cid_scope_codes(destination)
                .is_ok_and(|(province, city)| province == area[..2] && city == area[2..])
    }

    fn registry_appointment_signers(
        who: &AccountId,
        actor: &[u8],
        role: &[u8],
        target: &[u8],
        target_code: genesis::cid::code::InstitutionCode,
        registrar: Option<&[u8]>,
    ) -> Option<Vec<entitybase::configuration::ConfigurationSigner>> {
        use entitybase::institution_governance::RegistryAppointmentAuthority;
        match RegistryAppointmentAuthority::for_actor(actor, target)? {
            RegistryAppointmentAuthority::Federal => PublicEntity::federal_appointment_signers(who, actor, role, registrar),
            RegistryAppointmentAuthority::City => {
                if institution_role_directory(target) == Some(false) {
                    let cid = privateentity::CidNumberOf::<Runtime>::try_from(target.to_vec()).ok()?;
                    let [p0, p1, c0, c1, c2] = PrivateEntity::registration_area(&cid)?;
                    PublicEntity::city_appointment_signers_at(
                        who, actor, role, target, target_code, registrar, ([p0, p1], [c0, c1, c2]),
                    )
                } else {
                    PublicEntity::city_appointment_signers(who, actor, role, target, target_code, registrar)
                }
            }
        }
    }

    fn registry_appointment_weight(actor: &[u8], target: &[u8]) -> Weight {
        PublicEntity::registry_appointment_weight(actor, target)
    }

    fn verify_role_signature(who: &AccountId, message: &[u8; 32], signature: &[u8]) -> bool {
        if signature.len() == crate::mldsa::SIGNATURE_ENVELOPE_BYTES {
            return crate::mldsa::decode_pq_signature(signature).is_ok_and(|(public, signature)| {
                crate::mldsa::verify_account_signature(who.as_ref(), &public, message, &signature)
            });
        }
        crate::extrinsic::verify_account(who, message, signature)
    }

    fn settle_registry_registration(
        registrar: &AccountId, cid: &[u8], actor: &[u8], role: &[u8],
        registration: &entitybase::registration::NewInstitutionRegistration, private: bool,
    ) -> frame_support::dispatch::DispatchResult {
        use entitybase::InstitutionMultisigQuery;
        use sp_runtime::DispatchError;
        use voteengine::CitizenIdentityReader;
        let invalid = DispatchError::Other("Invalid representative registration payment");
        let payment = registration.payment.as_ref().ok_or(invalid)?;
        let now = crate::Timestamp::get() / 1000;
        if payment.expires_at <= now || payment.expires_at > now.saturating_add(genesis::sign::QR_SIGN_REQUEST_LIFETIME_SECS) {
            return Err(invalid);
        }
        let payer = AccountId::new(payment.wallet);
        let payer_cid = RuntimeCitizenIdentityReader::person_cid(&payer).ok_or(invalid)?;
        let representative = &registration.representative;
        if payer_cid.as_slice() != representative.person_cid.as_slice() {
            return Err(invalid);
        }
        if private && !private_registration_name_matches(&payer_cid, &representative.family_name, &representative.given_name) {
            return Err(DispatchError::Other("Invalid representative registration name"));
        }
        let recipient = RuntimeInstitutionQuery::lookup_institution_account(actor, genesis::accounts::RESERVED_NAME_PAY)
            .ok_or(invalid)?;
        if recipient != AccountId::new(payment.recipient) {
            return Err(invalid);
        }
        let genesis = System::block_hash(0);
        let (_, payload) = entitybase::registration::RegistrationPaymentIntent {
            genesis: genesis.as_ref(), registrar_wallet: registrar.as_ref(),
            cid: core::str::from_utf8(cid).map_err(|_| invalid)?,
            registrar: core::str::from_utf8(actor).map_err(|_| invalid)?,
            role, registration, wallet: &payment.wallet, recipient: recipient.as_ref(), private,
            expires_at: payment.expires_at,
        }.payload().map_err(|_| invalid)?;
        let message = genesis::sign::signing_message(genesis::sign::OP_SIGN_ONSTATE_CONFIRM, &payload);
        if !Self::verify_role_signature(&payer, &message, &payment.signature) {
            return Err(invalid);
        }
        super::funds::settle_registration_payment(&payer, actor, private)
    }

    fn settle_self_registration(payer: &AccountId, registrar: &[u8], recipient: &[u8; 32]) -> frame_support::dispatch::DispatchResult {
        use entitybase::InstitutionMultisigQuery;
        if RuntimeInstitutionQuery::lookup_institution_account(registrar, genesis::accounts::RESERVED_NAME_PAY)
            != Some(AccountId::new(*recipient))
        {
            return Err(sp_runtime::DispatchError::Other("Registration recipient mismatch"));
        }
        super::funds::settle_registration_payment(payer, registrar, true)
    }

    fn can_register_institution_origin(
        registrar: &AccountId,
        actor_cid_number: &[u8],
        actor_role_code: &[u8],
        target_cid_number: &[u8],
        target_institution_code: genesis::cid::code::InstitutionCode,
    ) -> bool {
        if !Self::can_initialize_registration_roles(actor_cid_number)
            || !is_registry_business_officer(registrar, actor_cid_number, actor_role_code)
        {
            return false;
        }
        entitybase::roles::registry_role_in_scope(
            actor_cid_number,
            actor_role_code,
            target_cid_number,
            target_institution_code,
        )
    }
}

pub struct RuntimeSelfRegistrationIdentity;

impl privateentity::self_registration::Identity<
    privateentity::CidNumberOf<Runtime>,
    privateentity::AccountNameOf<Runtime>,
> for RuntimeSelfRegistrationIdentity {
    fn city_registry_exists(cid: &[u8]) -> bool {
        let Ok(cid) = publicentity::CidNumberOf::<Runtime>::try_from(cid.to_vec()) else {
            return false;
        };
        publicentity::Institutions::<Runtime>::get(cid)
            .is_some_and(|institution| institution.institution_code == *b"CREG")
    }

    fn eligible_name(
        representative: &entitybase::LegalRepresentative<
            privateentity::AccountNameOf<Runtime>,
            privateentity::CidNumberOf<Runtime>,
        >,
    ) -> bool {
        let Ok(cid) = identity::CidNumberBound::try_from(representative.person_cid.to_vec()) else {
            return false;
        };
        identity::CidRegistry::<Runtime>::get(&cid)
            .is_some_and(|record| record.status == identity::CidRecordStatus::Active)
            && private_registration_name_matches(&cid, &representative.family_name, &representative.given_name)
    }
}

/// 公民身份四个签名域共用的账户验签实现。 / The signature verification of the account shared by the four signature domains of citizenship is realized.
///
/// benchmark 与生产 runtime 必须执行同一函数；feature 只能改变 benchmark 夹具， / Benchmark and production runtime must execute the same function; feature can only change benchmark fixtures,
/// 绝不能改变密码学验证结果。 / The results of cryptographic verification must not be changed.
fn verify_citizen_identity_account_signature(
    account_id: &AccountId,
    payload: &[u8],
    signature: &identity::pallet::SignatureOf<Runtime>,
    op_tag: u8,
) -> bool {
    let message = genesis::sign::signing_message(op_tag, payload);
    crate::extrinsic::verify_account(account_id, &message, signature.as_slice())
}

fn verify_cid_binding_signature(
    account_id: &AccountId,
    payload: &[u8],
    signature: &identity::pallet::SignatureOf<Runtime>,
    op_tag: u8,
) -> bool {
    if signature.len() != crate::mldsa::SIGNATURE_ENVELOPE_BYTES {
        return verify_citizen_identity_account_signature(account_id, payload, signature, op_tag);
    }
    let Ok((public, signature)) = crate::mldsa::decode_pq_signature(signature.as_slice()) else {
        return false;
    };
    let message = genesis::sign::signing_message(op_tag, payload);
    crate::mldsa::verify_account_signature(account_id.as_ref(), &public, &message, &signature)
}

// 机构自定义账户关闭由签名账户提交明确 CID 与岗位码；业务 pallet 通过统一岗位授权 / The institutional custom account is closed by the signature account to submit a clear CID and job code; business pallet through unified post authorization
// 查询校验人员的有效任职及岗位的具体业务权限。 / Inquire about the valid position of the verification personnel and the specific business authority of the position.

/// 完整 CID 的顶层业务能力策略：固定机构、注册局与立法业务各走共享目录， / Complete CID's top-level business capability strategy: fixed institutions, registries and legislative services go through the shared catalog,
/// 普通机构开放自身治理、账户生命周期和原生转账；顶层允许不授予岗位权限。 / Ordinary institutions are open to self-governance, account lifecycle and native transfer; the top level is allowed not to grant post authority.
pub struct RuntimeInstitutionCapabilityPolicy;

impl entitybase::InstitutionCapabilityPolicy for RuntimeInstitutionCapabilityPolicy {
    fn allows(
        cid_number: &[u8],
        business_action_id: &entitybase::BusinessActionId<Vec<u8>>,
        operation: entitybase::RolePermissionOperation,
    ) -> bool {
        let Ok(parts) = genesis::cid::number::parse_cid_number_parts_bytes(cid_number) else {
            return false;
        };
        let public_cid =
            publicentity::pallet::CidNumberOf::<Runtime>::try_from(cid_number.to_vec()).ok();
        let private_cid =
            privateentity::pallet::CidNumberOf::<Runtime>::try_from(cid_number.to_vec()).ok();
        let in_public = public_cid
            .as_ref()
            .is_some_and(publicentity::Institutions::<Runtime>::contains_key);
        let in_private = private_cid
            .as_ref()
            .is_some_and(privateentity::Institutions::<Runtime>::contains_key);
        let expected_module = match (in_public, in_private) {
            (true, false) => publicentity::MODULE_TAG,
            (false, true) => privateentity::MODULE_TAG,
            _ => return false,
        };
        if business_action_id.module_tag.as_slice()
            == entitybase::business_action::MODULE_CITIZENPAY
        {
            return business_action_id.action_code
                == entitybase::business_action::ACTION_CITIZENPAY_OPERATE
                && operation == RolePermissionOperation::Propose;
        }
        if business_action_id.module_tag.as_slice() == entitybase::business_action::MODULE_MULTISIG
        {
            return false;
        }
        if entitybase::fixed_institution_capability_allows(
            parts.institution,
            cid_number,
            business_action_id.module_tag.as_slice(),
            business_action_id.action_code,
            operation,
        ) {
            return true;
        }
        if in_public
            && entitybase::business_action::registry_institution_capability_allows(
                parts.institution,
                cid_number,
                business_action_id.module_tag.as_slice(),
                business_action_id.action_code,
                operation,
            )
        {
            return true;
        }
        if in_public
            && entitybase::business_action::legislation_institution_capability_allows(
                parts.institution,
                business_action_id.module_tag.as_slice(),
                business_action_id.action_code,
                operation,
            )
        {
            return true;
        }
        business_action_id.module_tag.as_slice() == expected_module
            && matches!(
                business_action_id.action_code,
                entitybase::business_action::ACTION_INSTITUTION_CLOSE
                    | entitybase::business_action::ACTION_INSTITUTION_GOVERNANCE
            )
    }
}

fn is_registry_business_officer(who: &AccountId, cid_number: &[u8], role_code: &[u8]) -> bool {
    entitybase::roles::is_registry_business_role(cid_number, role_code)
        && institution_role_directory(cid_number) == Some(true)
        && PublicEntity::is_active_assignment(cid_number, who, role_code)
}

pub struct RuntimeCitizenIdentityAuthority;

impl identity::CitizenIdentityAuthority<AccountId, identity::pallet::SignatureOf<Runtime>>
    for RuntimeCitizenIdentityAuthority
{
    fn can_change_residence(
        who: &AccountId, source: &[u8], role: &[u8], destination: &[u8], area: &[u8; 5],
    ) -> bool {
        <RuntimeRegistryAuthority as entitybase::RegistryAuthority<AccountId>>::can_change_registration(
            who, source, role, destination, area,
        )
    }

    fn can_manage_voting_identity(
        registrar: &AccountId,
        actor_cid_number: &[u8],
        actor_role_code: &[u8],
        residence_province_code: &[u8],
        residence_city_code: &[u8],
        _level: identity::CitizenIdentityLevel,
        _action_code: u32,
    ) -> bool {
        if residence_province_code.is_empty()
            || residence_city_code.is_empty()
            || !is_registry_business_officer(registrar, actor_cid_number, actor_role_code)
        {
            return false;
        }
        let Some(actor_code) = cid_institution_code(actor_cid_number) else {
            return false;
        };
        if actor_code == genesis::cid::code::FRG {
            return true;
        }

        const CITY_REGISTRY_CODE: genesis::cid::code::InstitutionCode = *b"CREG";
        if actor_code != CITY_REGISTRY_CODE {
            return false;
        }
        let Ok((registry_province_code, registry_city_code)) =
            genesis::cid::number::cid_scope_codes(actor_cid_number)
        else {
            return false;
        };
        // CREG 管理员只能管理本市公民身份；出生地不参与居住地注册权限。 / CREG administrators can only manage the citizenship of the city; the place of birth does not participate in the registration authority of the place of residence.
        registry_province_code.as_ref() == residence_province_code
            && registry_city_code.as_ref() == residence_city_code
    }

    fn verify_citizen_signature(
        account_id: &AccountId,
        payload: &[u8],
        signature: &identity::pallet::SignatureOf<Runtime>,
    ) -> bool {
        verify_citizen_identity_account_signature(
            account_id,
            payload,
            signature,
            genesis::sign::OP_SIGN_CITIZEN_IDENTITY,
        )
    }

    fn verify_registration_signature(
        account_id: &AccountId,
        payload: &[u8],
        signature: &identity::pallet::SignatureOf<Runtime>,
    ) -> bool {
        verify_cid_binding_signature(
            account_id,
            payload,
            signature,
            genesis::sign::OP_SIGN_CITIZEN_IDENTITY,
        )
    }

    fn verify_rebind_signature(
        account_id: &AccountId,
        payload: &[u8],
        signature: &identity::pallet::SignatureOf<Runtime>,
    ) -> bool {
        verify_cid_binding_signature(
            account_id,
            payload,
            signature,
            genesis::sign::OP_SIGN_CID_REBIND,
        )
    }

    fn can_manage_anonymous_cid(
        registrar: &AccountId,
        actor_cid_number: &[u8],
        actor_role_code: &[u8],
        _action_code: u32,
    ) -> bool {
        is_registry_business_officer(registrar, actor_cid_number, actor_role_code)
    }

    fn verify_occupy_signature(
        account_id: &AccountId,
        payload: &[u8],
        signature: &identity::pallet::SignatureOf<Runtime>,
    ) -> bool {
        verify_cid_binding_signature(
            account_id,
            payload,
            signature,
            genesis::sign::OP_SIGN_CID_OCCUPY,
        )
    }

    fn verify_registrar_rebind_signature(
        account_id: &AccountId,
        payload: &[u8],
        signature: &identity::pallet::SignatureOf<Runtime>,
    ) -> bool {
        verify_cid_binding_signature(
            account_id,
            payload,
            signature,
            genesis::sign::OP_SIGN_CID_REGISTRAR_REBIND,
        )
    }

    #[cfg(feature = "runtime-benchmarks")]
    fn benchmark_registration_authority() -> Option<(
        AccountId,
        identity::CidNumberBound,
        identity::RoleCodeBound,
        identity::AreaCodeBound,
        identity::AreaCodeBound,
    )> {
        let registry = direct_registration_benchmark_registry(true);
        let cid: publicentity::pallet::CidNumberOf<Runtime> = registry.cid.try_into().ok()?;
        let role: publicentity::roles::RoleCodeOf = registry.role.try_into().ok()?;
        publicentity::pallet::InstitutionRolePermissions::<Runtime>::mutate(
            &cid,
            &role,
            |permissions| {
                let mut voting = permissions.first()?.clone();
                voting.business_action_id = entitybase::BusinessActionId {
                    module_tag: entitybase::business_action::MODULE_CITIZEN_IDENTITY
                        .to_vec()
                        .try_into()
                        .ok()?,
                    action_code: 0,
                };
                let mut candidate = voting.clone();
                candidate.business_action_id.action_code = 1;
                *permissions = alloc::vec![voting, candidate].try_into().ok()?;
                Some(())
            },
        )?;
        Some((
            registry.caller,
            cid,
            role,
            registry.province.try_into().ok()?,
            registry.city.try_into().ok()?,
        ))
    }

    #[cfg(feature = "runtime-benchmarks")]
    fn benchmark_authority() -> Option<(
        AccountId,
        identity::CidNumberBound,
        identity::RoleCodeBound,
        identity::AreaCodeBound,
        identity::AreaCodeBound,
    )> {
        let registry = direct_registration_benchmark_registry(false);
        Some((
            registry.caller,
            registry.cid.try_into().ok()?,
            registry.role.try_into().ok()?,
            registry.province.try_into().ok()?,
            registry.city.try_into().ok()?,
        ))
    }

    #[cfg(feature = "runtime-benchmarks")]
    fn benchmark_set_timestamp(timestamp_millis: u64) {
        pallet_timestamp::Pallet::<Runtime>::set_timestamp(timestamp_millis);
    }
}

/// 机构生命周期聚合查询。 / Institutional lifecycle aggregate query.
///
/// 下游交易模块只依赖本适配器；runtime 内部按公权、私权顺序查询两个生命周期 pallet。 / The downstream trading module only relies on this adapter; runtime internally queries two lifecycle pallets in the order of public and private rights.
pub struct RuntimeInstitutionQuery;

impl entitybase::InstitutionMultisigQuery<AccountId> for RuntimeInstitutionQuery {
    fn lookup_institution_account(cid_number: &[u8], account_name: &[u8]) -> Option<AccountId> {
        let public =
            publicentity::Pallet::<Runtime>::lookup_institution_account(cid_number, account_name);
        let private =
            privateentity::Pallet::<Runtime>::lookup_institution_account(cid_number, account_name);
        match (public, private) {
            (Some(account), None) | (None, Some(account)) => Some(account),
            _ => None,
        }
    }

    fn account_belongs_to(cid_number: &[u8], addr: &AccountId) -> bool {
        let public = publicentity::Pallet::<Runtime>::account_belongs_to(cid_number, addr);
        let private = privateentity::Pallet::<Runtime>::account_belongs_to(cid_number, addr);
        public ^ private
    }

    fn registration_version(cid: &[u8], addr: &AccountId) -> Option<[u8; 32]> {
        match (
            publicentity::Pallet::<Runtime>::registration_version(cid, addr),
            privateentity::Pallet::<Runtime>::registration_version(cid, addr),
        ) {
            (Some(version), None) | (None, Some(version)) => Some(version),
            _ => None,
        }
    }

    fn is_named_account(cid: &[u8], addr: &AccountId) -> bool {
        Self::registration_version(cid, addr).is_some()
            && (publicentity::Pallet::<Runtime>::is_named_account(cid, addr)
                || privateentity::Pallet::<Runtime>::is_named_account(cid, addr))
    }

    fn lookup_cid(addr: &AccountId) -> Option<Vec<u8>> {
        match (
            publicentity::Pallet::<Runtime>::lookup_cid(addr),
            privateentity::Pallet::<Runtime>::lookup_cid(addr),
        ) {
            (Some(cid), None) | (None, Some(cid)) => Some(cid),
            _ => None,
        }
    }

    fn lookup_org(addr: &AccountId) -> Option<voteengine::types::InstitutionCode> {
        match (
            publicentity::Pallet::<Runtime>::lookup_org(addr),
            privateentity::Pallet::<Runtime>::lookup_org(addr),
        ) {
            (Some(code), None) | (None, Some(code)) => Some(code),
            _ => None,
        }
    }

    fn account_exists(addr: &AccountId) -> bool {
        publicentity::Pallet::<Runtime>::account_exists(addr)
            ^ privateentity::Pallet::<Runtime>::account_exists(addr)
    }
}

/// 机构存在性统一按 CID 查询；公权、私权只是存储分区，不形成第二身份。 / The existence of the institution is uniformly queried according to CID; public power and private power are only stored in the subdivision and do not form a second identity.
pub struct RuntimeInstitutionCidQuery;

impl entitybase::InstitutionCidQuery<voteengine::types::CidNumber> for RuntimeInstitutionCidQuery {
    fn cid_exists(cid_number: &voteengine::types::CidNumber) -> bool {
        publicentity::Institutions::<Runtime>::contains_key(cid_number)
            || privateentity::Institutions::<Runtime>::contains_key(cid_number)
    }
}

/// 通用机构治理结果路由适配器。 / General institutional governance result routing adapter.
///
/// 已完成自身业务校验的任免/治理模块可用它按机构码选择 entity 模组； / The appointment and dismissal/governance module that has completed its own business verification can be used to select the entity module according to the institution code;
/// `citizenvote` 不使用本适配器，选举结果必须先回到创建提案的具体选举业务模块复核。 / `citizenvote` does not use this adapter, and the election results must first be reviewed back to the specific election business module that creates the proposal.
pub struct RuntimeInstitutionGovernanceResultHandler;

impl entitybase::InstitutionGovernanceResultHandler for RuntimeInstitutionGovernanceResultHandler {
    fn apply_institution_governance_result(
        result: entitybase::InstitutionGovernanceResult,
    ) -> DispatchResult {
        match institution_role_directory(&result.cid_number) {
            Some(true) => {
                publicentity::Pallet::<Runtime>::apply_institution_governance_result(result)
            }
            Some(false) => {
                privateentity::Pallet::<Runtime>::apply_institution_governance_result(result)
            }
            None => Err(sp_runtime::DispatchError::Other(
                "UnsupportedInstitutionGovernanceResultCode",
            )),
        }
    }
}

/// 法定代表人及其当前钱包只从所属实体和 identity 查询。 / The legal representative and his current wallet can only be inquired from the entity and identity to which he belongs.
pub struct RuntimeInstitutionLegalRepresentativeQuery;

impl entitybase::InstitutionLegalRepresentativeQuery<AccountId>
    for RuntimeInstitutionLegalRepresentativeQuery
{
    fn legal_representative(cid: &[u8]) -> Option<AccountId> {
        let person_cid = Self::legal_representative_cid(cid)?.try_into().ok()?;
        identity::Pallet::<Runtime>::person_account(&person_cid)
    }

    fn legal_representative_cid(cid: &[u8]) -> Option<Vec<u8>> {
        match institution_role_directory(cid) {
            Some(true) => PublicEntity::legal_representative_cid(cid),
            Some(false) => PrivateEntity::legal_representative_cid(cid),
            None => None,
        }
    }
}

/// 跨业务机构岗位授权路由；CID 必须只存在于公权或私权一个机构目录中。 / Cross-business agency post authorization routing; CID must only exist in an institutional directory of public or private rights.
pub struct RuntimeInstitutionRoleAuthorization;

impl InstitutionRoleAuthorizationQuery<AccountId> for RuntimeInstitutionRoleAuthorization {
    fn role_has_permission(
        role_subject: &entitybase::RoleSubject<Vec<u8>, Vec<u8>>,
        business_action_id: &entitybase::BusinessActionId<Vec<u8>>,
        operation: RolePermissionOperation,
    ) -> bool {
        match institution_role_directory(role_subject.cid_number.as_slice()) {
            Some(true) => <publicentity::Pallet<Runtime> as InstitutionRoleAuthorizationQuery<
                AccountId,
            >>::role_has_permission(
                role_subject, business_action_id, operation
            ),
            Some(false) => <privateentity::Pallet<Runtime> as InstitutionRoleAuthorizationQuery<
                AccountId,
            >>::role_has_permission(
                role_subject, business_action_id, operation
            ),
            None => false,
        }
    }

    fn is_authorized(
        who: &AccountId,
        role_subject: &entitybase::RoleSubject<Vec<u8>, Vec<u8>>,
        business_action_id: &entitybase::BusinessActionId<Vec<u8>>,
        operation: RolePermissionOperation,
    ) -> bool {
        match institution_role_directory(role_subject.cid_number.as_slice()) {
            Some(true) => <publicentity::Pallet<Runtime> as InstitutionRoleAuthorizationQuery<
                AccountId,
            >>::is_authorized(
                who, role_subject, business_action_id, operation
            ),
            Some(false) => <privateentity::Pallet<Runtime> as InstitutionRoleAuthorizationQuery<
                AccountId,
            >>::is_authorized(
                who, role_subject, business_action_id, operation
            ),
            None => false,
        }
    }

    fn role_subjects_with_permission(
        cid_number: &[u8],
        business_action_id: &entitybase::BusinessActionId<Vec<u8>>,
        operation: RolePermissionOperation,
    ) -> Vec<entitybase::RoleSubject<Vec<u8>, Vec<u8>>> {
        match institution_role_directory(cid_number) {
            Some(true) => <publicentity::Pallet<Runtime> as InstitutionRoleAuthorizationQuery<
                AccountId,
            >>::role_subjects_with_permission(
                cid_number, business_action_id, operation
            ),
            Some(false) => <privateentity::Pallet<Runtime> as InstitutionRoleAuthorizationQuery<
                AccountId,
            >>::role_subjects_with_permission(
                cid_number, business_action_id, operation
            ),
            None => Vec::new(),
        }
    }
}

/// 返回 `Some(true)` 表示公权、`Some(false)` 表示私权；不存在或双重登记均拒绝。 / Return `Some(true)` means public rights, `Some(false)` means private rights; non-existent or double registration is rejected.
pub(crate) fn institution_role_directory(cid_number: &[u8]) -> Option<bool> {
    let public_cid =
        publicentity::pallet::CidNumberOf::<Runtime>::try_from(cid_number.to_vec()).ok();
    let private_cid =
        privateentity::pallet::CidNumberOf::<Runtime>::try_from(cid_number.to_vec()).ok();
    let in_public = public_cid
        .as_ref()
        .is_some_and(publicentity::Institutions::<Runtime>::contains_key);
    let in_private = private_cid
        .as_ref()
        .is_some_and(privateentity::Institutions::<Runtime>::contains_key);
    match (in_public, in_private) {
        (true, false) => Some(true),
        (false, true) => Some(false),
        _ => None,
    }
}

/// 按登记所在的实体模块读取和写入系统岗位。 / Route system-role reads and writes to the registered entity.
pub struct RuntimeSystemInstitutions;
impl ::manage::Institutions<AccountId> for RuntimeSystemInstitutions {
    fn state(cid: &[u8]) -> Option<entitybase::configuration::ConfigurationState> {
        let public = institution_role_directory(cid)?;
        let cid = voteengine::types::CidNumber::try_from(cid.to_vec()).ok()?;
        if public { PublicEntity::system_management_state(&cid) }
        else { PrivateEntity::system_management_state(&cid) }
    }

    fn administrator_count(cid: &[u8]) -> u64 {
        let role = voteengine::types::RoleCode::truncate_from(
            entitybase::roles::ROLE_CODE_SYSTEM_ADMINISTRATOR.to_vec()
        );
        let public = institution_role_directory(cid);
        let Ok(cid) = voteengine::types::CidNumber::try_from(cid.to_vec()) else { return 0; };
        match public {
            Some(true) => publicentity::InstitutionRoleAssignments::<Runtime>::decode_len(cid, role),
            Some(false) => privateentity::InstitutionRoleAssignments::<Runtime>::decode_len(cid, role),
            None => None,
        }.unwrap_or(0) as u64
    }

    fn person(who: &AccountId) -> Option<Vec<u8>> {
        <RuntimeCitizenIdentityReader as voteengine::CitizenIdentityReader<AccountId>>::person_cid(who)
            .map(|cid| cid.to_vec())
    }

    fn verify(who: &AccountId, hash: &[u8; 32], signature: &[u8]) -> bool {
        <RuntimeRegistryAuthority as entitybase::RegistryAuthority<AccountId>>::verify_role_signature(who, hash, signature)
    }

    fn appoint(who: AccountId, cid: &[u8], change: entitybase::appointments::SystemAppointment) -> DispatchResult {
        let public = institution_role_directory(cid)
            .ok_or(sp_runtime::DispatchError::Other("机构登记不存在或重复"))?;
        let cid = voteengine::types::CidNumber::try_from(cid.to_vec())
            .map_err(|_| sp_runtime::DispatchError::Other("机构 CID 无效"))?;
        if public { PublicEntity::apply_system_appointment(who, cid, change) }
        else { PrivateEntity::apply_system_appointment(who, cid, change) }
    }
}

/// 内部投票与联合投票统一读取公权或私权机构的岗位任职快照。 / Internal voting and joint voting are unified to read snapshots of the positions of public or private institutions.
pub struct RuntimeInstitutionRoleProvider;

impl voteengine::InstitutionRoleProvider<AccountId> for RuntimeInstitutionRoleProvider {
    fn is_active_assignment(cid_number: &[u8], who: &AccountId, role_code: &[u8]) -> bool {
        match institution_role_directory(cid_number) {
            Some(true) => <publicentity::Pallet<Runtime> as InstitutionRoleQuery<
                AccountId,
            >>::is_active_assignment(cid_number, who, role_code),
            Some(false) => <privateentity::Pallet<Runtime> as InstitutionRoleQuery<
                AccountId,
            >>::is_active_assignment(cid_number, who, role_code),
            None => false,
        }
    }

    fn active_persons_for_role(cid_number: &[u8], role_code: &[u8]) -> Vec<Vec<u8>> {
        match institution_role_directory(cid_number) {
            Some(true) => {
                publicentity::Pallet::<Runtime>::snapshot_role_persons(cid_number, role_code)
            }
            Some(false) => {
                privateentity::Pallet::<Runtime>::snapshot_role_persons(cid_number, role_code)
            }
            None => Vec::new(),
        }
    }
}

/// 席位人口从公民注册身份读取，和选民资格快照独立。
pub struct RuntimeSeatPopulation;

impl entitybase::seats::Population for RuntimeSeatPopulation {
    fn city(province: &[u8; 2], city: &[u8; 3]) -> Option<u64> {
        crate::Identity::seat_city_population(*province, *city)
    }

    fn town(province: &[u8; 2], city: &[u8; 3], town: &[u8; 3]) -> Option<u64> {
        crate::Identity::seat_town_population(*province, *city, *town)
    }
}

pub struct RuntimeIdentityChange;

impl identity::OnIdentityChanged for RuntimeIdentityChange {
    fn changed(cid: &identity::CidNumberBound) {
        crate::CitizenVote::note_identity_changed(cid);
    }
}

impl citizenvote::population::PopulationIdentity for RuntimeIdentityChange {
    fn next(after: Option<&voteengine::types::CidNumber>) -> Option<voteengine::types::CidNumber> {
        crate::Identity::next_voting_cid(after)
    }

    fn fact(cid: &voteengine::types::CidNumber) -> Option<citizenvote::population::PopulationFact> {
        let (identity, candidate) = crate::Identity::voting_fact(cid)?;
        (identity.citizen_status == identity::CitizenStatus::Normal).then_some(
            citizenvote::population::PopulationFact {
                province: identity.residence_province_code,
                city: identity.residence_city_code,
                town: identity.residence_town_code,
                valid_from: identity.passport_valid_from,
                valid_until: identity.passport_valid_until,
                candidate,
            },
        )
    }

    fn snapshot_anchor() -> u64 {
        identity::NextEligibilityRevision::<Runtime>::get()
    }
}

pub struct RuntimeCitizenIdentityReader;

impl voteengine::CitizenIdentityReader<AccountId> for RuntimeCitizenIdentityReader {
    fn person_cid(who: &AccountId) -> Option<voteengine::types::CidNumber> {
        identity::Pallet::<Runtime>::person_cid(who)
    }

    fn person_account(person_cid: &voteengine::types::CidNumber) -> Option<AccountId> {
        identity::Pallet::<Runtime>::person_account(person_cid)
    }

    fn has_registered_candidate(cid: &voteengine::types::CidNumber) -> bool {
        identity::Pallet::<Runtime>::has_registered_candidate(cid)
    }

    fn citizen_subject(who: &AccountId) -> Option<identity::CitizenSubject<AccountId>> {
        <identity::Pallet<Runtime> as identity::CitizenIdentityProvider<AccountId>>::citizen_subject(
            who,
        )
    }

    fn voting_subject(
        who: &AccountId,
        scope: &identity::PopulationScope,
    ) -> Option<identity::CitizenSubject<AccountId>> {
        <identity::Pallet<Runtime> as identity::CitizenIdentityProvider<AccountId>>::voting_subject(
            who, scope,
        )
    }

    fn candidate_subject(
        who: &AccountId,
        scope: &identity::PopulationScope,
    ) -> Option<identity::CitizenSubject<AccountId>> {
        <identity::Pallet<Runtime> as identity::CitizenIdentityProvider<
            AccountId,
        >>::candidate_subject(who, scope)
    }

    fn voting_subject_at(
        who: &AccountId,
        population_data: &voteengine::PopulationData,
    ) -> Option<identity::CitizenSubject<AccountId>> {
        <identity::Pallet<Runtime> as identity::CitizenIdentityProvider<AccountId>>::voting_subject_at(
            who, &population_data.scope, population_data.eligibility_date, population_data.eligibility_revision,
        )
    }

    #[cfg(feature = "runtime-benchmarks")]
    fn benchmark_seed_identity(who: &AccountId, scope: &identity::PopulationScope) {
        use identity::{
            AccountIdByCid, CandidateIdentity, CandidateIdentityByCid, CidByAccountId, CidRecord,
            CidRecordStatus, CitizenStatus, NextEligibilityRevision,
            VotingEligibilityVersion, VotingEligibilityVersionCount,
            VotingEligibilityVersions, VotingIdentity, VotingIdentityByCid,
        };

        // identity 按 timestamp 校验护照窗口；benchmark externalities 的 / Identity check passport window by timestamp; benchmark externalities's
        // 创世时间为 0，先推进到稳定的 2027 年时间点。 / The creation time is 0, and it will advance to a stable time point of 2027.
        pallet_timestamp::Pallet::<Runtime>::set_timestamp(1_800_000_000_000);
        let now = frame_system::Pallet::<Runtime>::block_number();
        // 每个 benchmark 账户必须得到不同的公民 CID；固定哈希长度不会超过协议边界。 / Each benchmark account must receive a different citizen CID; the fixed hash length will not exceed the agreement boundary.
        let cid_number: identity::CidNumberBound = CidByAccountId::<Runtime>::get(who)
            .unwrap_or_else(|| {
                let public_key = alloc::format!("{:?}", who);
                let province = genesis::cid::code::PROVINCE_CODE_INFOS[0];
                genesis::cid::generator::generate_cid_number(
                    genesis::cid::generator::GenerateCidNumberInput {
                        public_key: &public_key,
                        p1: "1",
                        province_code: core::str::from_utf8(&province.province_code).unwrap(),
                        province_name: province.province_name,
                        city_code: genesis::cid::generator::RESERVED_PROVINCE_CITY_CODE,
                        city_name: "匿名",
                        year: 2026,
                        institution: "CTZN",
                    },
                )
                .expect("基准工厂必须使用所属CID生成协议")
                .into_bytes()
                .try_into()
                .expect("公民CID必须满足链上长度")
            });
        let identity = VotingIdentity {
            passport_valid_from: 19700101,
            passport_valid_until: 29991231,
            citizen_status: CitizenStatus::Normal,
            residence_province_code: Default::default(),
            residence_city_code: Default::default(),
            residence_town_code: Default::default(),
            updated_at: now,
        };
        let revision = NextEligibilityRevision::<Runtime>::get().saturating_add(1);
        let version_index = VotingEligibilityVersionCount::<Runtime>::get(&cid_number);
        if version_index > 0 {
            VotingEligibilityVersions::<Runtime>::mutate(
                &cid_number,
                version_index.saturating_sub(1),
                |version| {
                    if let Some(version) = version {
                        version.valid_until_revision = Some(revision);
                    }
                },
            );
        }
        VotingEligibilityVersions::<Runtime>::insert(
            &cid_number,
            version_index,
            VotingEligibilityVersion {
                identity: identity.clone(),
                valid_from_revision: revision,
                valid_until_revision: None,
            },
        );
        VotingEligibilityVersionCount::<Runtime>::insert(
            &cid_number,
            version_index.saturating_add(1),
        );
        NextEligibilityRevision::<Runtime>::put(revision);
        VotingIdentityByCid::<Runtime>::insert(&cid_number, identity);
        AccountIdByCid::<Runtime>::insert(&cid_number, who);
        CidByAccountId::<Runtime>::insert(who, &cid_number);
        identity::CidRegistry::<Runtime>::insert(
            &cid_number,
            CidRecord {
                registrar_cid_number: b"benchmark-registrar"
                    .to_vec()
                    .try_into()
                    .unwrap_or_else(|error| panic!("bounded registrar CID: {error:?}")),
                commitment: [0u8; 32],
                residence_province_code: Default::default(),
                residence_city_code: Default::default(),
                status: CidRecordStatus::Active,
                registered_at: now,
                revoked_at: None,
            },
        );
        CandidateIdentityByCid::<Runtime>::insert(
            &cid_number,
            CandidateIdentity {
                birth_province_code: Default::default(),
                birth_city_code: Default::default(),
                birth_town_code: Default::default(),
                family_name: b"benchmark"
                    .to_vec()
                    .try_into()
                    .unwrap_or_else(|error| panic!("bounded family name: {error:?}")),
                given_name: b"citizen"
                    .to_vec()
                    .try_into()
                    .unwrap_or_else(|error| panic!("bounded given name: {error:?}")),
                citizen_sex: identity::CitizenSex::Male,
                birth_date: 20000101,
                updated_at: now,
            },
        );
        crate::CitizenVote::note_identity_changed(&cid_number);
        crate::CitizenVote::maintain_population(frame_support::weights::Weight::MAX);
    }
}
