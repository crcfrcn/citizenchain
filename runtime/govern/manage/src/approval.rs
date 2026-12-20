//! 机构联署名册、签名核验和门槛。 / Institutional approval rosters, verification and quorum.

use alloc::vec::Vec;
use codec::Encode;
use entitybase::{
    appointments::{appointment_message, AppointmentRequest, RegistryAppointmentAuthority},
    configuration::{configuration_message, ConfigurationRequest, ConfigurationSigner, GovernanceMode, RoleApproval},
    roles::{ROLE_CODE_LEGAL_REPRESENTATIVE, ROLE_CODE_SYSTEM_ADMINISTRATOR},
};

pub fn governance_quorum(
    mode: GovernanceMode,
    roster: &[ConfigurationSigner],
    signed: &alloc::collections::BTreeSet<ConfigurationSigner>,
) -> bool {
    let Some(threshold) = configuration_threshold(roster) else {
        return false;
    };
    match mode {
        GovernanceMode::LrAdministrators => {
            signed.len() >= threshold
                && signed.iter().any(|signer| signer.role == ROLE_CODE_LEGAL_REPRESENTATIVE)
        }
        GovernanceMode::AllAdministrators => {
            signed.iter().all(|signer| signer.role == ROLE_CODE_SYSTEM_ADMINISTRATOR)
                && roster.iter()
                    .filter(|signer| signer.role == ROLE_CODE_SYSTEM_ADMINISTRATOR)
                    .all(|signer| signed.contains(signer))
        }
    }
}

/// 最低有效行政名册。法代空缺时仍可采用管理员全员签署。
pub fn configuration_threshold(signers: &[ConfigurationSigner]) -> Option<usize> {
    use entitybase::roles::{
        MIN_CONFIGURATION_ADMINISTRATORS, ROLE_CODE_LEGAL_REPRESENTATIVE,
        ROLE_CODE_SYSTEM_ADMINISTRATOR,
    };
    let representatives = signers
        .iter()
        .filter(|s| s.role == ROLE_CODE_LEGAL_REPRESENTATIVE)
        .count();
    let administrators = signers
        .iter()
        .filter(|s| s.role == ROLE_CODE_SYSTEM_ADMINISTRATOR)
        .count();
    (representatives <= 1
        && administrators >= MIN_CONFIGURATION_ADMINISTRATORS
        && representatives + administrators == signers.len())
    .then_some(signers.len() / 2 + 1)
}

pub fn configuration_quorum(
    signers: &[ConfigurationSigner],
    signed: &alloc::collections::BTreeSet<ConfigurationSigner>,
) -> bool {
    governance_quorum(GovernanceMode::LrAdministrators, signers, signed)
        || governance_quorum(GovernanceMode::AllAdministrators, signers, signed)
}

pub fn approval_signers<AccountId: PartialEq>(
    signers: &[ConfigurationSigner],
    approvals: &[RoleApproval<AccountId>],
    submitter: &AccountId,
    submitter_role: &[u8],
    person_of: impl Fn(&AccountId) -> Option<Vec<u8>>,
    verify: impl Fn(&AccountId, &ConfigurationSigner, &[u8]) -> bool,
) -> Option<alloc::collections::BTreeSet<ConfigurationSigner>> {
    let mut signed = alloc::collections::BTreeSet::new();
    if approvals.len() > signers.len() {
        return None;
    }
    let mut has_submitter = false;
    for approval in approvals {
        let signer = ConfigurationSigner {
            role: approval.role.clone(),
            person: person_of(&approval.signer)?,
        };
        if !signers.contains(&signer)
            || approval.signature.len() > 8192
            || !verify(&approval.signer, &signer, &approval.signature)
            || !signed.insert(signer)
        {
            return None;
        }
        has_submitter |= &approval.signer == submitter && approval.role == submitter_role;
    }
    has_submitter.then_some(signed)
}

pub fn configuration_approved<AccountId: PartialEq, Hash: Encode>(
    genesis: &Hash,
    cid: &[u8],
    request: &ConfigurationRequest,
    signers: &[ConfigurationSigner],
    approvals: &[RoleApproval<AccountId>],
    submitter: &AccountId,
    submitter_role: &[u8],
    person_of: impl Fn(&AccountId) -> Option<Vec<u8>>,
    verify: impl Fn(&AccountId, &[u8; 32], &[u8]) -> bool,
) -> bool {
    approval_signers(
        signers,
        approvals,
        submitter,
        submitter_role,
        person_of,
        |wallet, signer, signature| {
            verify(
                wallet,
                &configuration_message(genesis, cid, request, signer),
                signature,
            )
        },
    )
    .is_some_and(|signed| configuration_quorum(signers, &signed))
}

/// 名册排序和去重决定签名摘要。 / The signed digest binds the sorted, deduplicated roster.
pub fn configuration_signers(
    representative: Option<&[u8]>,
    people: impl Fn(&[u8]) -> Vec<Vec<u8>>,
    bound: impl Fn(&[u8]) -> bool,
) -> Vec<ConfigurationSigner> {
    let mut signers = Vec::new();
    if let Some(lr) = representative {
        let members = people(ROLE_CODE_LEGAL_REPRESENTATIVE);
        if let [person] = members.as_slice() {
            if person == lr && bound(person) {
                signers.push(ConfigurationSigner {
                    role: ROLE_CODE_LEGAL_REPRESENTATIVE.to_vec(),
                    person: person.clone(),
                });
            }
        }
    }
    signers.extend(
        people(ROLE_CODE_SYSTEM_ADMINISTRATOR)
            .into_iter()
            .filter(|person| bound(person))
            .map(|person| ConfigurationSigner {
                role: ROLE_CODE_SYSTEM_ADMINISTRATOR.to_vec(),
                person,
            }),
    );
    signers.sort();
    signers.dedup();
    signers
}

pub fn appointment_quorum(
    signers: &[ConfigurationSigner],
    signed: &alloc::collections::BTreeSet<ConfigurationSigner>,
) -> bool {
    if signers
        .iter()
        .any(|s| s.role == entitybase::roles::ROLE_CODE_PRESIDENT)
    {
        signers.len() == 2 && signed.len() == 2
    } else {
        configuration_quorum(signers, signed)
    }
}

/// 校验每个岗位的签署载荷并应用任免门槛。 / Verify role-bound approvals and apply the appointment quorum.
pub fn appointment_approved<AccountId: PartialEq, Hash: Encode>(
    genesis: &Hash,
    cid: &[u8],
    request: &AppointmentRequest,
    signers: &[ConfigurationSigner],
    approvals: &[RoleApproval<AccountId>],
    submitter: &AccountId,
    role: &[u8],
    person: impl Fn(&AccountId) -> Option<Vec<u8>>,
    verify: impl Fn(&AccountId, &[u8; 32], &[u8]) -> bool,
    registry: Option<(RegistryAppointmentAuthority, &[u8])>,
    quorum: impl FnOnce(&[ConfigurationSigner], &alloc::collections::BTreeSet<ConfigurationSigner>) -> bool,
) -> bool {
    approval_signers(
        signers,
        approvals,
        submitter,
        role,
        person,
        |wallet, signer, signature| {
            let digest = if let Some((authority, actor)) = registry {
                authority.message(genesis, actor, cid, request, &signer.role, &signer.person)
            } else {
                appointment_message(genesis, cid, request, &signer.role, &signer.person)
            };
            verify(wallet, &digest, signature)
        },
    )
    .is_some_and(|signed| quorum(signers, &signed))
}

#[cfg(test)]
mod tests {
    use alloc::vec;
#[test]
fn configuration_counts_roles_independently_and_wallets_for_one_role_once() {
    use super::{configuration_approved, ConfigurationSigner, RoleApproval};
    use entitybase::configuration::{configuration_message, ConfigurationRequest, InstitutionConfiguration};
    use entitybase::roles::{
        ROLE_CODE_LEGAL_REPRESENTATIVE as LEGAL, ROLE_CODE_SYSTEM_ADMINISTRATOR as ADMIN,
    };

    let cid = b"institution";
    let genesis = [7u8; 32];
    let signer = |role: &[u8], person| ConfigurationSigner {
        role: role.to_vec(),
        person: vec![person],
    };
    let signers = [
        signer(LEGAL, 1),
        signer(ADMIN, 1),
        signer(ADMIN, 2),
        signer(ADMIN, 3),
        signer(ADMIN, 4),
    ];
    let request = ConfigurationRequest {
        change: InstitutionConfiguration {
            role_mutations: vec![],
            assignment_changes: vec![],
            policy: None,
        },
        expected: [8; 32],
        expires_at: 100,
    };
    fn person_of(wallet: &u8) -> Option<Vec<u8>> {
        match wallet {
            10 => Some(vec![1]),
            20 | 21 => Some(vec![2]),
            30 => Some(vec![3]),
            _ => None,
        }
    }
    let approve = |role: &[u8], wallet| RoleApproval {
        role: role.to_vec(),
        signer: wallet,
        signature: configuration_message(
            &genesis,
            cid,
            &request,
            &signer(role, person_of(&wallet).unwrap()[0]),
        )
        .to_vec(),
    };
    let check = |approvals: &[RoleApproval<u8>], person_of: fn(&u8) -> Option<Vec<u8>>| {
        configuration_approved(
            &genesis,
            cid,
            &request,
            &signers,
            approvals,
            &10,
            LEGAL,
            person_of,
            |_, digest, signature| digest == signature,
        )
    };
    assert!(check(
        &[approve(LEGAL, 10), approve(ADMIN, 10), approve(ADMIN, 20)],
        person_of
    ));
    assert!(!check(
        &[approve(LEGAL, 10), approve(ADMIN, 20), approve(ADMIN, 21)],
        person_of
    ));
    assert!(!check(
        &[approve(LEGAL, 10), approve(ADMIN, 10), approve(ADMIN, 20)],
        |wallet| {
            if *wallet == 20 {
                None
            } else {
                person_of(wallet)
            }
        }
    ));
}

#[test]
fn configuration_quorum_accepts_representative_majority_or_all_administrators() {
    use super::{configuration_quorum, configuration_threshold, ConfigurationSigner};
    use entitybase::roles::{
        ROLE_CODE_LEGAL_REPRESENTATIVE as LR, ROLE_CODE_SYSTEM_ADMINISTRATOR as ADMIN,
    };
    let make = |role: &[u8], person| ConfigurationSigner {
        role: role.to_vec(),
        person: vec![person],
    };
    let legal = make(LR, 9);
    let mut roster = vec![legal.clone(), make(ADMIN, 1)];
    assert_eq!(configuration_threshold(&roster), None);
    roster.push(make(ADMIN, 2));
    assert_eq!(configuration_threshold(&roster), Some(2));
    let signed = |entries: &[ConfigurationSigner]| entries.iter().cloned().collect();
    assert!(configuration_quorum(&roster, &signed(&roster[..2])));
    assert!(configuration_quorum(&roster, &signed(&roster[1..])));
    assert!(!configuration_quorum(&roster, &signed(&roster[..1])));
    assert!(configuration_quorum(&roster[1..], &signed(&roster[1..])));
    assert!(!configuration_quorum(&roster[1..], &signed(&roster[1..2])));
    roster.extend((3..=4).map(|person| make(ADMIN, person)));
    assert!(configuration_quorum(
        &roster,
        &[legal.clone(), make(ADMIN, 1), make(ADMIN, 2)]
            .into_iter()
            .collect()
    ));
    assert!(!configuration_quorum(
        &roster,
        &(1..=3).map(|person| make(ADMIN, person)).collect()
    ));
    assert!(configuration_quorum(
        &roster,
        &(1..=4).map(|person| make(ADMIN, person)).collect()
    ));
    roster.push(make(ADMIN, 5));
    assert!(!configuration_quorum(
        &roster,
        &[legal.clone(), make(ADMIN, 1), make(ADMIN, 2)]
            .into_iter()
            .collect()
    ));
    assert!(configuration_quorum(
        &roster,
        &[legal, make(ADMIN, 1), make(ADMIN, 2), make(ADMIN, 3)]
            .into_iter()
            .collect()
    ));
    roster.remove(0);
    assert!(!configuration_quorum(
        &roster,
        &(1..=4).map(|person| make(ADMIN, person)).collect()
    ));
    assert!(configuration_quorum(
        &roster,
        &(1..=5).map(|person| make(ADMIN, person)).collect()
    ));
}
use super::appointment_quorum;

use entitybase::roles::{ROLE_CODE_LEGAL_REPRESENTATIVE, ROLE_CODE_PRESIDENT};

#[test]
fn presidential_approval_requires_both_offices() {
    use super::ConfigurationSigner;

    let roster =
        [ROLE_CODE_LEGAL_REPRESENTATIVE, ROLE_CODE_PRESIDENT].map(|role| ConfigurationSigner {
            role: role.to_vec(),
            person: vec![1],
        });
    let mut signed = alloc::collections::BTreeSet::new();
    for office in &roster {
        assert!(!appointment_quorum(&roster, &signed));
        signed.insert(office.clone());
    }
    assert!(appointment_quorum(&roster, &signed));
}

}
