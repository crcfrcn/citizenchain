// 立法回归测试，在原模块作用域中展开。

macro_rules! legislation_display_tests {
    (display_chain_read) => {
        // 验证活跃提案编号、主体键和逐席投票的SCALE解码。 / Verify the active proposal number, the main key and the SCALE decoding of the one-by-seat voting.

        use super::*;
        use codec::Encode;

        /// 活跃提案 ID 列表:`BoundedVec<u128>` 与 `Vec<u128>` 同编码,镜像 decode 一致。 / Active proposal ID list: `BoundedVec<u128>` and `Vec<u128>` are the same coding, and the mirror decode is the same.
        #[test]
        fn active_proposal_ids_decode_from_vec_u128_golden() {
            let ids: Vec<u128> = vec![7, u64::MAX as u128 + 1, u128::MAX];
            let encoded = ids.encode();
            let decoded = decode_active_proposal_ids(&encoded).expect("decode Vec<u128>");
            assert_eq!(decoded, ids);
        }

        /// 空列表(点查缺省)解码为空。 / Empty list (clice to check the default) is decoded as empty.
        #[test]
        fn active_proposal_ids_decode_empty() {
            let encoded = Vec::<u128>::new().encode();
            let decoded = decode_active_proposal_ids(&encoded).expect("decode empty");
            assert!(decoded.is_empty());
        }

        #[test]
        fn active_proposal_ids_reject_trailing_and_truncated_bytes() {
            let encoded = vec![u128::MAX].encode();
            let mut trailing = encoded.clone();
            trailing.push(0);
            assert!(decode_active_proposal_ids(&trailing).is_err());
            assert!(decode_active_proposal_ids(&encoded[..encoded.len() - 1]).is_err());
            assert!(decode_active_proposal_ids(&[]).is_err());
        }

        /// 活跃提案键必须是 ProposalSubject::InstitutionCid(CID),不是机构主账户。 / The active proposal key must be ProposalSubject::InstitutionCid(CID), not the main account of the institution.
        #[test]
        fn proposal_subject_institution_cid_key_encodes_scale_enum() {
            let key = proposal_subject_institution_cid_key("LN001-NRP0G-000000001-2026")
                .expect("encode subject key");
            match key.value {
                subxt::ext::scale_value::ValueDef::Variant(v) => {
                    assert_eq!(v.name, "InstitutionCid");
                    assert_eq!(v.values.len(), 1);
                }
                _ => panic!("storage key must encode the actual proposal-subject variant"),
            };
            assert!(proposal_subject_institution_cid_key("").is_err());
        }

        /// 逐席投票值 bool 解码(赞成/反对)。 / Vote-by-seat value bool decoding (pros/appose).
        #[test]
        fn ballot_value_decodes_bool() {
            assert!(bool::decode(&mut &true.encode()[..]).expect("decode true"));
            assert!(!bool::decode(&mut &false.encode()[..]).expect("decode false"));
        }

        #[test]
        fn representative_ticket_key_decodes_complete_role_identity() {
            let encoded_ticket = (
                2_u32,
                InstitutionVoteTicketMirror {
                    role_subject: RoleSubjectMirror {
                        cid_number: b"LN001-NRP0G-000000001-2026".to_vec(),
                        role_code: b"HOUSE_MEMBER".to_vec(),
                    },
                    person_cid: nodeon::testing::person_cid().into_bytes(),
                },
            )
                .encode();
            // 独立金标：真实 pallet/item 前缀、Blake2_128Concat(1u128)、第二键哈希。 / Independent golden fixtures: real pallet/item prefix, Blake2_128Concat(1u128), second key hash.
            let mut storage_key = hex::decode(concat!(
                "a5cba9989141c780c7f6d6d7614e72a159c12635b4bcb711dcf8e56871ead02f",
                "3ba80a3778f04ebf45e806d19a052025",
                "01000000000000000000000000000000",
                "00bd1a00af752c998a90ace91effb50c",
            ))
            .expect("real u128 ticket key prefix");
            assert_eq!(storage_key.len(), 80);
            storage_key.extend(encoded_ticket);
            for length in [0, 31, 63, 79, 80, storage_key.len() - 1] {
                assert!(decode_representative_ticket_storage_key(&storage_key[..length]).is_err());
            }
            let (body_index, ticket) =
                decode_representative_ticket_storage_key(&storage_key).expect("decode ticket key");
            assert_eq!(body_index, 2);
            assert_eq!(ticket.role_subject.role_code, b"HOUSE_MEMBER");
            assert_eq!(
                ticket.person_cid,
                nodeon::testing::person_cid().into_bytes()
            );

            storage_key.push(0);
            assert!(decode_representative_ticket_storage_key(&storage_key).is_err());
        }
    };

    (display_handler) => {
        // 验证立法大屏国家、省、市范围标签的组合。 / Verify the combination of national, provincial and municipal labels on the big screen of legislation.

        use super::scope_label;

        #[test]
        fn scope_label_joins_province_and_city() {
            assert_eq!(
                scope_label(Some("广东省"), Some("深圳市")),
                "广东省 · 深圳市"
            );
        }

        #[test]
        fn scope_label_national_when_empty() {
            assert_eq!(scope_label(None, None), "全国");
            assert_eq!(scope_label(Some(" "), Some("")), "全国");
        }

        #[test]
        fn scope_label_province_only() {
            assert_eq!(scope_label(Some("广东省"), None), "广东省");
        }
    };

    (display_service) => {
        // 验证名册与提案投票装配及同账户多岗位的独立席位。 / Verify the roster and proposal voting assembly and independent seats for multiple positions in the same account.

        use super::*;
        use crate::chain_read_proposal::VoteTally;

        fn profile(seed: &str, name: &str) -> FrozenSeat {
            FrozenSeat {
                body_index: 0,
                person_cid: nodeon::testing::person_for("CTZN", seed),
                account_id: Some(format!("0x{}", seed.repeat(64))),
                role_code: "MEMBER".into(),
                role_name: "委员".into(),
                name: name.into(),
            }
        }

        fn sample_state() -> LegProposalState {
            LegProposalState {
                proposal_id: 7,
                kind: 2,
                stage: 10,
                status: 0,
                representative_rule: 1,
                current_body: 0,
                vote_procedure: 1,
                needs_guard: false,
                representative_bodies: vec![],
                start_block: 100,
                end_block: 200,
                announcement_end: None,
                representative_tally: VoteTally { yes: 1, no: 1 },
                referendum_tally: VoteTally { yes: 0, no: 0 },
            }
        }

        fn ballot_key(digit: &str, role: &str) -> BallotKey {
            BallotKey {
                proposal_id: 7,
                body_index: 0,
                institution_cid_number: "institution-a".into(),
                role_code: role.into(),
                person_cid: nodeon::testing::person_for("CTZN", digit),
            }
        }
        #[test]
        fn one_wallet_multiple_roles_and_foreign_tickets_remain_independent() {
            let first = profile("a", "甲");
            let mut second = first.clone();
            second.role_code = "OTHER_ROLE".into();
            let ballots = HashMap::from([
                (ballot_key("a", "MEMBER"), true),
                (
                    BallotKey {
                        institution_cid_number: "institution-b".into(),
                        ..ballot_key("a", "OTHER_ROLE")
                    },
                    false,
                ),
                (
                    BallotKey {
                        body_index: 1,
                        ..ballot_key("a", "OTHER_ROLE")
                    },
                    false,
                ),
                (
                    BallotKey {
                        proposal_id: 8,
                        ..ballot_key("a", "OTHER_ROLE")
                    },
                    false,
                ),
            ]);
            let view = build_active_proposal_view(
                sample_state(),
                "institution-a",
                &[first.clone(), second, first],
                &ballots,
            );
            assert_eq!(view.seats.len(), 2);
            assert_eq!(view.seats[0].vote, Some(true));
            assert_eq!(view.seats[1].vote, None);
            assert_ne!(view.seats[0].ticket_id, view.seats[1].ticket_id);
            assert_eq!(view.approved_count, 1);
            assert_eq!(view.pending_count, 1);
        }

        #[test]
        fn seats_left_join_ballots_and_count_by_vote() {
            let roster = vec![profile("a", "甲"), profile("b", "乙"), profile("c", "丙")];
            let mut ballots = HashMap::new();
            ballots.insert(ballot_key("a", "MEMBER"), true);
            ballots.insert(ballot_key("b", "MEMBER"), false);
            // 丙(0xcc)未投。 / C (0xcc) did not cast.

            let view = build_active_proposal_view(sample_state(), "institution-a", &roster, &ballots);

            assert_eq!(view.seats.len(), 3);
            assert_eq!(view.seats[0].vote, Some(true));
            assert_eq!(view.seats[1].vote, Some(false));
            assert_eq!(view.seats[2].vote, None);
            assert_eq!(view.approved_count, 1);
            assert_eq!(view.rejected_count, 1);
            assert_eq!(view.pending_count, 1);
            assert_eq!(view.state.proposal_id, 7);
        }

        #[test]
        fn empty_roster_yields_no_seats() {
            let view = build_active_proposal_view(sample_state(), "institution-a", &[], &HashMap::new());
            assert!(view.seats.is_empty());
            assert_eq!(view.approved_count, 0);
            assert_eq!(view.pending_count, 0);
        }

        #[test]
        fn current_wallet_changes_or_unbinding_do_not_change_frozen_vote_identity() {
            let mut seat = profile("a", "甲");
            let ballots = HashMap::from([(ballot_key("a", "MEMBER"), true)]);
            let original =
                build_active_proposal_view(sample_state(), "institution-a", &[seat.clone()], &ballots);
            seat.account_id = None;
            let unbound = build_active_proposal_view(sample_state(), "institution-a", &[seat], &ballots);
            assert_eq!(original.seats[0].ticket_id, unbound.seats[0].ticket_id);
            assert_eq!(unbound.seats[0].vote, Some(true));
            assert!(unbound.seats[0].account_id.is_none());
        }
    };
}
