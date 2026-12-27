//! 验证多签提案的摘要及详情变体保持一致。 / Verify that the summary and detailed variants of the multi-sign proposal are consistent.

// 合成finalized状态只经注入读取器验证，不连接运行链。 / The synthetic finalized state is only verified by the injection reader and is not connected to the running chain.
fn person(index: u8) -> String {
    genesis::cid::generator::generate_cid_number(
        genesis::cid::generator::GenerateCidNumberInput {
            public_key: &format!("proposal-person-{index}"),
            p1: "1",
            province_code: "GD",
            province_name: "广东省",
            city_code: "001",
            city_name: "荔湾市",
            year: 2026,
            institution: "CTZN",
        },
    )
    .unwrap()
}
fn fixture_map(
    kind: u8,
    bound: bool,
    historical: bool,
) -> (
    std::collections::BTreeMap<String, String>,
    crate::types::FrozenVoteBinding,
) {
    use codec::{DecodeAll, Encode};
    let fixture: serde_json::Value = serde_json::from_str(include_str!(
        "../../../runtime/genesis/gold/permission.json"
    ))
    .unwrap();
    let frozen = &fixture["role_voters"];
    let cid = frozen["cid_number"].as_str().unwrap();
    let role = frozen["role_code"].as_str().unwrap();
    let plan_hex = fixture["cases"]
        .as_array()
        .unwrap()
        .iter()
        .find(|v| v["name"] == "vote_plan_resolution_issuance_joint")
        .unwrap()["encoded_hex"]
        .as_str()
        .unwrap();
    let mut plan = voteengine::types::VotePlanOf::<sp_runtime::AccountId32>::decode_all(
        &mut hex::decode(plan_hex).unwrap().as_slice(),
    )
    .unwrap();
    let subject = plan.voter_subjects[0].clone();
    plan.voter_subjects = vec![subject.clone()].try_into().unwrap();
    let proposal = voteengine::types::Proposal::<u32, sp_runtime::AccountId32> {
        kind,
        stage: kind,
        status: if historical { 3 } else { 0 },
        internal_code: None,
        actor_cid_number: Some(cid.as_bytes().to_vec().try_into().unwrap()),
        execution_account_id: None,
        subject_cid_numbers: vec![cid.as_bytes().to_vec().try_into().unwrap()]
            .try_into()
            .unwrap(),
        start: 1,
        end: 100,
    };
    let mut map = std::collections::BTreeMap::new();
    let hex = |bytes: Vec<u8>| format!("0x{}", hex::encode(bytes));
    map.insert(
        nodeclient::query::map_key("VoteEngine", "Proposals", &7u128.encode()),
        hex(proposal.encode()),
    );
    map.insert(
        nodeclient::query::map_key("VoteEngine", "ProposalVotePlans", &7u128.encode()),
        hex(plan.encode()),
    );
    let first = person(1);
    let mut persons = vec![first.clone().into_bytes(), person(2).into_bytes()];
    persons.sort();
    let entitybase::AuthorizationSubject::Institution(role_subject) = subject.clone() else {
        panic!("institution fixture")
    };
    if !historical {
        map.insert(
            nodeclient::query::double_map_key(
                "VoteEngine",
                "RoleVoters",
                &7u128.encode(),
                &role_subject.encode(),
            ),
            hex(persons.encode()),
        );
        for (index, p) in [first.clone(), person(2)].iter().enumerate() {
            let record = identity::CidRecord::<u32> {
                registrar_cid_number: b"registry".to_vec().try_into().unwrap(),
                commitment: [1; 32],
                residence_province_code: b"GD".to_vec().try_into().unwrap(),
                residence_city_code: b"001".to_vec().try_into().unwrap(),
                status: identity::CidRecordStatus::Active,
                registered_at: 1,
                revoked_at: None,
            };
            let wallet = if index == 0 {
                [0x11u8; 32]
            } else {
                [0x22u8; 32]
            };
            map.insert(
                nodeclient::query::map_key(
                    "Identity",
                    "CidRegistry",
                    &p.as_bytes().to_vec().encode(),
                ),
                hex(record.encode()),
            );
            if bound || index != 0 {
                for (item, key, value) in [
                    (
                        "AccountIdByCid",
                        p.as_bytes().to_vec().encode(),
                        wallet.encode(),
                    ),
                        (
                        "CidByAccountId",
                        wallet.encode(),
                        p.as_bytes().to_vec().encode(),
                    ),
                ] {
                    map.insert(
                        nodeclient::query::map_key("Identity", item, &key),
                        hex(value),
                    );
                }
            }
        }
        map.insert(
            crate::tally::institution_vote_key(7, kind, cid, role, first.as_bytes()).unwrap(),
            "0x00".into(),
        );
    }
    (
        map,
        crate::types::FrozenVoteBinding {
            genesis_hash: "0xgenesis".into(),
            proposal_id: "7".into(),
            cid_number: cid.into(),
            role_code: role.into(),
            account_id: format!("0x{}", "11".repeat(32)),
            person_cid: first,
        },
    )
}
fn frozen_fixture(
    kind: u8,
    bound: bool,
) -> (
    crate::types::FrozenVoteView,
    crate::types::FrozenVoteBinding,
) {
    let (map, binding) = fixture_map(kind, bound, false);
    let view = crate::query::read_frozen_vote_view(7, "0xfinalized", 5, "0xgenesis", |key| {
        Ok(map.get(key).cloned())
    })
    .unwrap();
    (view, binding)
}
#[test]
fn frozen_person_and_false_vote_survive_current_binding_changes() {
    for kind in [0, 1] {
        let (mut view, mut binding) = frozen_fixture(kind, true);
        assert_eq!(view.block_hash, "0xfinalized");
        assert_eq!(view.roles[0].voters.len(), 2);
        assert_eq!(
            crate::vote::frozen_ticket(&view, &binding).unwrap().vote,
            Some(false)
        );
        let a = view.roles[0]
            .voters
            .iter_mut()
            .find(|v| v.person_cid.as_deref() == Some(&binding.person_cid))
            .unwrap();
        a.account_id = Some(format!("0x{}", "33".repeat(32)));
        assert!(crate::vote::current_binding(a, &binding).is_err());
        binding.account_id = a.account_id.clone().unwrap();
        assert!(crate::vote::current_binding(a, &binding).is_ok());
        assert_eq!(
            crate::vote::frozen_ticket(&view, &binding).unwrap().vote,
            Some(false)
        );
    }
}
#[test]
fn missing_current_binding_does_not_erase_frozen_person() {
    let (view, binding) = frozen_fixture(0, false);
    let voter = crate::vote::frozen_ticket(&view, &binding).unwrap();
    assert_eq!(voter.vote, Some(false));
    assert!(voter.account_id.is_none());
    assert!(crate::vote::current_binding(voter, &binding).is_err());
}
#[test]
fn frozen_identity_requires_original_person_role_cid_and_chain() {
    let (view, binding) = frozen_fixture(0, true);
    for dimension in ["proposal", "person", "role", "institution", "chain"] {
        let mut bad = binding.clone();
        match dimension {
            "proposal" => bad.proposal_id = "8".into(),
            "person" => bad.person_cid = person(3),
            "role" => bad.role_code = "OTHER".into(),
            "institution" => bad.cid_number = "OTHER".into(),
            _ => bad.genesis_hash = "OTHER".into(),
        };
        assert!(
            crate::vote::frozen_ticket(&view, &bad).is_err(),
            "{dimension}"
        );
    }
}
#[test]
fn terminal_proposal_without_current_voters_keeps_its_status_and_no_voting_eligibility() {
    let (map, _) = fixture_map(0, true, true);
    let view = crate::query::read_frozen_vote_view(7, "0xfinalized", 5, "0xgenesis", |key| {
        Ok(map.get(key).cloned())
    })
    .unwrap();
    assert_eq!(view.status, 3);
    assert!(view.roles[0].voters.is_empty());
    assert_eq!(
        view.roles[0].error.as_deref(),
        Some("终态提案的冻结人员快照缺失或已清理")
    );
    assert!(crate::vote::ensure_open(&view).is_err());
}
#[test]
fn current_ticket_key_uses_exact_shared_person_ticket_and_institution_variant_two() {
    use codec::Encode;
    let (_, binding) = fixture_map(0, true, false);
    let ticket = voteengine::types::InstitutionVoteTicket {
        role_subject: voteengine::types::RoleSubject {
            cid_number: binding.cid_number.as_bytes().to_vec().try_into().unwrap(),
            role_code: binding.role_code.as_bytes().to_vec().try_into().unwrap(),
        },
        person_cid: binding.person_cid.as_bytes().to_vec().try_into().unwrap(),
    };
    let mut bytes = vec![2];
    bytes.extend(ticket.encode());
    assert_eq!(
        crate::tally::institution_vote_key(
            7,
            0,
            &binding.cid_number,
            &binding.role_code,
            binding.person_cid.as_bytes()
        )
        .unwrap(),
        nodeclient::query::double_map_key(
            "InternalVote",
            "InternalVotesByTicket",
            &7u128.encode(),
            &bytes
        )
    );
}
#[test]
fn malformed_votes_are_errors_not_unvoted_or_opposition() {
    assert_eq!(crate::tally::decode_option_vote(None).unwrap(), None);
    assert_eq!(
        crate::tally::decode_option_vote(Some("0x00")).unwrap(),
        Some(false)
    );
    assert_eq!(
        crate::tally::decode_option_vote(Some("0x01")).unwrap(),
        Some(true)
    );
    for raw in ["0x", "0x02", "0x0001", "nothex"] {
        assert!(crate::tally::decode_option_vote(Some(raw)).is_err());
    }
}
#[test]
fn new_signature_requires_original_stage_deadline_and_status() {
    let (mut view, _) = frozen_fixture(0, true);
    assert!(crate::vote::ensure_open(&view).is_ok());
    view.status = 3;
    assert!(crate::vote::ensure_open(&view).is_err());
    view.status = 0;
    view.block_number = "101".into();
    assert!(crate::vote::ensure_open(&view).is_err());
    view.block_number = "100".into();
    assert!(crate::vote::ensure_open(&view).is_ok());
    view.stage = 1;
    assert!(crate::vote::ensure_open(&view).is_err());
}
#[test]
fn vote_entry_accepts_only_exact_original_vote_call() {
    use codec::Encode;
    let mut call = vec![20, 0];
    call.extend(7u128.to_le_bytes());
    call.push(1);
    call.extend(b"COMMITTEE_MEMBER".to_vec().encode());
    call.push(0);
    let decoded = crate::vote::decode_vote_call(&call).unwrap();
    assert_eq!(decoded.0, 7);
    assert!(!decoded.3);
    call.push(0);
    assert!(crate::vote::decode_vote_call(&call).is_err());
    call[0] = 30;
    assert!(crate::vote::decode_vote_call(&call).is_err());
    assert!(crate::vote::decode_vote_call(&[]).is_err());
}

fn legacy_publication_gold() -> serde_json::Value {
    serde_json::from_str(include_str!("legacy_publication.json")).unwrap()
}

#[test]
fn reverse_index_reads_past_the_first_thousand_raw_keys() {
    let gold = legacy_publication_gold();
    let first_count = gold["reverse_index_first_page"].as_u64().unwrap();
    let later_id = gold["reverse_index_later_id"].as_str().unwrap().parse::<u128>().unwrap();
    let raw_key = |order: u128, id: u128| {
        format!("0x{}{}", hex::encode(order.to_be_bytes()), hex::encode(id.to_le_bytes()))
    };
    let first: Vec<_> = (1..=first_count)
        .map(|order| raw_key(u128::from(order), u128::from(order)))
        .collect();
    let last = first.last().unwrap().clone();
    let later = raw_key(u128::from(first_count) + 1, later_id);
    let zero = raw_key(u128::from(first_count) + 2, 0);
    let ids = crate::query::read_proposal_index(|cursor| match cursor {
        None => Ok(first.clone()),
        Some(key) if key == last => Ok(vec![later.clone(), zero.clone()]),
        Some(key) if key == zero => Ok(Vec::new()),
        _ => panic!("unexpected storage cursor {cursor:?}"),
    }).unwrap();
    assert_eq!(ids.len(), first_count as usize + 2);
    assert_eq!(&ids[ids.len() - 2..], &[later_id, 0]);
    assert!(crate::query::read_proposal_index(|_| Ok(vec![later.clone()])).is_err());
}

#[test]
fn finalized_list_filters_at_effective_cutoff_and_keeps_civic_handoffs() {
    use codec::Encode;
    use voteengine::{ProposalPublication, PROPOSAL_KIND_INTERNAL, PROPOSAL_KIND_JOINT, STAGE_REFERENDUM};
    use crate::query::read_proposal_list_snapshot;

    let gold = legacy_publication_gold();
    let end = gold["effective_end"].as_u64().unwrap() as u32;
    let payload = hex::decode(gold["payload_hex"].as_str().unwrap()).unwrap();
    let mut map = std::collections::BTreeMap::new();
    let insert = |map: &mut std::collections::BTreeMap<String, String>, id: u128, name, bytes: Vec<u8>| {
        map.insert(nodeclient::query::map_key("VoteEngine", name, &id.to_le_bytes()), format!("0x{}", hex::encode(bytes)));
    };
    let cid: voteengine::CidNumber = gold["institution_cid"].as_str().unwrap().as_bytes().to_vec().try_into().unwrap();
    for (id, kind, stage) in [(0u128, PROPOSAL_KIND_INTERNAL, 0), (1, PROPOSAL_KIND_JOINT, STAGE_REFERENDUM), (2, PROPOSAL_KIND_INTERNAL, 0)] {
        let proposal = voteengine::Proposal::<u32, sp_runtime::AccountId32> {
            kind, stage, status: 3, internal_code: None,
            actor_cid_number: Some(cid.clone()), execution_account_id: None,
            subject_cid_numbers: vec![cid.clone()].try_into().unwrap(),
            start: 88, end: 7288,
        };
        insert(&mut map, id, "Proposals", proposal.encode());
        insert(&mut map, id, "InstitutionCleanupDeadline", end.encode());
    }
    insert(&mut map, 0, "ProposalDisplayId", (2026u32, 0u64).encode());
    insert(&mut map, 0, "ProposalData", payload.encode());
    insert(&mut map, 0, "ProposalPublications", ProposalPublication::<u32>::Institution {
        last_vote_end: 7288, announcement_end: Some(gold["provisional_end"].as_u64().unwrap() as u32),
    }.encode());
    insert(&mut map, 1, "ProposalPublications", ProposalPublication::<u32>::CitizenReferendum.encode());

    let read = |key: &str| Ok(map.get(key).cloned());
    let before = read_proposal_list_snapshot([1, 0], None, end - 1, read, |_| Ok(None)).unwrap();
    let row = &before.items[1];
    assert_eq!(row.display_id, gold["display_id"].as_str().unwrap());
    assert_eq!(row.announcement_end, Some(end));
    assert_eq!(row.card.as_ref().unwrap().amount_fen.as_deref(), gold["amount_fen"].as_str());
    assert_eq!(row.card.as_ref().unwrap().remark.as_deref(), gold["remark"].as_str());

    let after = read_proposal_list_snapshot([1, 0], None, end, read, |_| Ok(None)).unwrap();
    assert_eq!(after.items.iter().map(|item| item.proposal_id).collect::<Vec<_>>(), [1]);
    assert_eq!(after.items[0].announcement_end, None);

    let skipped = read_proposal_list_snapshot([2], Some(1), end, read, |_| Ok(None)).unwrap();
    assert!(skipped.items.is_empty());
    assert!(skipped.has_more);
    assert_eq!(skipped.next_start_id.as_deref(), Some("1"));
    let deleted = read_proposal_list_snapshot([3], None, end + 1, read, |_| Ok(None)).unwrap();
    assert!(deleted.items.is_empty());

    let legacy = |key: &str| {
        let storage_key = |table| nodeclient::query::map_key("VoteEngine", table, &0u128.to_le_bytes());
        if key == storage_key("PendingProposalCleanups") {
            Ok(Some("0x00".into()))
        } else if key == storage_key("InstitutionCleanupDeadline")
            || key == storage_key("ProposalPublications")
        {
            Ok(None)
        } else {
            read(key)
        }
    };
    let legacy_cleanup = read_proposal_list_snapshot([0], None, end, legacy, |_| Ok(None)).unwrap();
    assert!(legacy_cleanup.items.is_empty());

    let raw_task = hex::decode(gold["legacy_schedule_value_hex"].as_str().unwrap()).unwrap();
    let task = <voteengine::ScheduledCleanup<u32> as codec::DecodeAll>::decode_all(&mut raw_task.as_slice()).unwrap();
    assert_eq!(task.proposal_id, 0);
    assert_eq!(task.cleanup_at, end);
    let unmigrated = |key: &str| {
        if key == nodeclient::query::map_key("VoteEngine", "PendingProposalCleanups", &0u128.to_le_bytes()) {
            Ok(None)
        } else {
            legacy(key)
        }
    };
    let queued = |id| {
        assert_eq!(id, task.proposal_id, "公投须绕过旧机构截止读取");
        Ok(Some(task.cleanup_at))
    };
    let before = read_proposal_list_snapshot([1, 0], None, end - 1, unmigrated, queued).unwrap();
    assert_eq!(before.items[1].announcement_end, Some(end));
    let after = read_proposal_list_snapshot([1, 0], None, end, unmigrated, queued).unwrap();
    assert_eq!(after.items.iter().map(|row| row.proposal_id).collect::<Vec<_>>(), [1]);
}

#[test]
fn archived_wallet_tickets_show_history_without_granting_voting_eligibility() {
    use codec::Encode;
    let gold = legacy_publication_gold();
    let (mut fixture, binding) = fixture_map(0, false, true);
    let role = voteengine::RoleSubject {
        cid_number: binding.cid_number.as_bytes().to_vec().try_into().unwrap(),
        role_code: binding.role_code.as_bytes().to_vec().try_into().unwrap(),
    };
    let count = gold["wallet_count"].as_u64().unwrap() as u8;
    let yes = gold["yes"].as_u64().unwrap() as u8;
    let no = gold["no"].as_u64().unwrap() as u8;
    let accounts = (1..=count).map(|n| [n; 32]).collect::<Vec<_>>();
    fixture.insert(
        crate::query::historical_wallet_snapshot_key(7, &role),
        format!("0x{}", hex::encode(accounts.encode())),
    );
    for n in 1..=yes + no {
        fixture.insert(crate::tally::historical_internal_vote_key(7, &role, &[n; 32]),
            if n <= yes { "0x01".into() } else { "0x00".into() });
    }
    fixture.insert(
        nodeclient::query::map_key("InternalVote", "InternalTallies", &7u128.to_le_bytes()),
        format!("0x{}", hex::encode((u32::from(yes), u32::from(no)).encode())),
    );
    let at = crate::query::read_frozen_vote_view(7, "finalized", 20, &binding.genesis_hash, |key| Ok(fixture.get(key).cloned())).unwrap();
    let archived = &at.roles[0];
    assert!(archived.error.is_none() && archived.historical_wallets);
    assert!(archived.voters.iter().all(|voter| voter.person_cid.is_none()));
    assert_eq!(archived.voters.iter().filter(|v| v.vote == Some(true)).count(), usize::from(yes));
    assert_eq!(archived.voters.iter().filter(|v| v.vote == Some(false)).count(), usize::from(no));
    assert_eq!(archived.voters.iter().filter(|v| v.vote.is_none()).count(), usize::from(count - yes - no));
    assert!(crate::vote::frozen_ticket(&at, &binding).is_err());

    fixture.remove(&crate::tally::historical_internal_vote_key(7, &role, &[1; 32]));
    let partial = crate::query::read_frozen_vote_view(7, "finalized", 20, &binding.genesis_hash, |key| Ok(fixture.get(key).cloned())).unwrap();
    assert!(partial.roles[0].voters.iter().filter(|v| v.vote.is_none()).all(|v| v.vote_error.is_some()));

    let key = nodeclient::query::map_key("VoteEngine", "Proposals", &7u128.to_le_bytes());
    let mut open = hex::decode(fixture[&key].trim_start_matches("0x")).unwrap();
    open[2] = 0;
    fixture.insert(key, format!("0x{}", hex::encode(open)));
    let live = crate::query::read_frozen_vote_view(7, "finalized", 20, &binding.genesis_hash, |key| Ok(fixture.get(key).cloned())).unwrap();
    assert!(live.roles[0].voters.is_empty());
    assert!(live.roles[0].error.is_some());
}

#[test]
#[ignore = "只读核对本机现有节点，需要公开 RPC 证书"]
fn live_finalized_2026000000_restores_wallet_votes_and_transfer() {
    let cert_file = std::env::var_os("PROPOSAL_TEST_RPC_CERT").expect("提供本机节点的公开证书");
    let cert = hex::decode(std::fs::read_to_string(cert_file).unwrap().trim()).unwrap();
    nodedesktop::rpc::bind_host_rpc("wss://127.0.0.1:9944", &cert).unwrap();

    let gold = legacy_publication_gold();
    let cid = gold["institution_cid"].as_str().unwrap();
    let id = gold["proposal_id"].as_str().unwrap().parse().unwrap();
    let list = crate::query::fetch_institution_proposal_page(cid, u128::MAX, 10).unwrap();
    let row = list.items.iter().find(|row| row.proposal_id == id).expect("该历史提案仍在公告期");
    assert_eq!(row.display_id, gold["display_id"].as_str().unwrap());
    assert_eq!(row.announcement_end.map(u64::from), gold["effective_end"].as_u64());
    assert!(crate::query::fetch_proposal_display_id(id).unwrap().is_some());
    assert!(crate::query::fetch_proposals_by_cid(cid).unwrap().contains(&id));

    let detail = crate::query::fetch_proposal_full(id).unwrap();
    assert_eq!(detail.announcement_end, row.announcement_end);
    assert_eq!(detail.meta.status, 3);
    let transfer = detail.business_details.transfer_detail.unwrap();
    assert_eq!(transfer.amount_fen, gold["amount_fen"].as_str().unwrap());
    assert_eq!(transfer.remark, gold["remark"].as_str().unwrap());
    let view = detail.frozen_vote_view.unwrap();
    let role = view.roles.iter().find(|role| role.cid_number == cid && Some(role.role_code.as_str()) == gold["role_code"].as_str()).unwrap();
    assert!(role.error.is_none() && role.historical_wallets);
    assert_eq!(role.voters.len() as u64, gold["wallet_count"].as_u64().unwrap());
    assert_eq!(role.voters.iter().filter(|v| v.vote == Some(true)).count() as u64, gold["yes"].as_u64().unwrap());
    assert_eq!(role.voters.iter().filter(|v| v.vote == Some(false)).count() as u64, gold["no"].as_u64().unwrap());
    assert!(role.voters.iter().all(|v| v.person_cid.is_none() && v.vote_error.is_none()));
    println!("{} finalized_at={} wallets={} transfer_fen={}", row.display_id, view.block_number, role.voters.len(), transfer.amount_fen);
}

#[test]
fn legacy_governance_recovery_keeps_original_ticket_and_never_rebroadcasts_known_hash() {
    use crate::{
        legacy_vote::{check_record, Recovery},
        types::{FrozenRoleSnapshot, FrozenVoteBinding, FrozenVoter, FrozenVoteView},
    };
    let gold: serde_json::Value = serde_json::from_str(include_str!("legacy_vote.json")).unwrap();
    let binding: FrozenVoteBinding = serde_json::from_value(gold["binding"].clone()).unwrap();
    let mut view = FrozenVoteView {
        proposal_id: binding.proposal_id.clone(), genesis_hash: binding.genesis_hash.clone(), block_hash: "finalized".into(),
        block_number: "10".into(), end_block: "20".into(), kind: 0, stage: 0, status: 0, scope_error: None,
        actor_cid_number: Some(binding.cid_number.clone()),
        roles: vec![FrozenRoleSnapshot { historical_wallets: false, cid_number: binding.cid_number.clone(),
            role_code: binding.role_code.clone(), error: None, voters: vec![FrozenVoter { person_cid: Some(binding.person_cid.clone()),
                account_id: Some(binding.account_id.clone()), vote: None, vote_error: None }] }],
    };
    assert!(check_record(&view, &binding, true, None).unwrap().is_none());
    let hash_only = check_record(&view, &binding, true, gold["txHash"].as_str()).unwrap().unwrap();
    assert!(matches!(hash_only, Recovery::Unverified { .. }));
    assert_eq!(serde_json::to_value(hash_only).unwrap()["status"], gold["expectedHashOnlyStatus"]);
    assert!(check_record(&view, &binding, true, Some("garbled")).is_err());
    view.roles[0].voters[0].vote = Some(true);
    assert!(matches!(check_record(&view, &binding, true, gold["txHash"].as_str()).unwrap(), Some(Recovery::Recorded { .. })));
    assert!(check_record(&view, &binding, false, None).is_err());
    view.roles[0].voters[0].vote = None;
    view.block_number = "21".into();
    assert!(check_record(&view, &binding, true, None).is_err());
    view.block_number = "10".into();
    view.roles[0].voters[0].account_id = Some(format!("0x{}", "aa".repeat(32)));
    assert!(check_record(&view, &binding, true, None).is_err());
}
