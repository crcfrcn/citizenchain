// Regression tests, expanded in their original module scopes.

macro_rules! registry_orgs_tests {
    (registration_approval) => {
        use super::*;
        use sp_core::Pair;

        #[cfg(unix)]
        #[test]
        fn institution_archive_cleanup_rejects_links_and_directories() {
            let root = std::env::temp_dir().canonicalize().unwrap()
                .join(format!("institution-file-{}", uuid::Uuid::new_v4()));
            let cid = "fixture-institution";
            let dir = root.join(cid);
            std::fs::create_dir_all(dir.join("directory")).unwrap();
            let target = root.join("outside");
            let link = dir.join("link");
            std::fs::write(&target, b"outside attachment").unwrap();
            std::os::unix::fs::symlink(&target, &link).unwrap();
            assert!(crate::documents::remove_archive(&root, cid, &link).is_err());
            assert!(crate::documents::remove_archive(&root, cid, &dir.join("directory")).is_err());
            let linked = root.join("linked");
            std::os::unix::fs::symlink(&dir, &linked).unwrap();
            assert!(crate::documents::remove_archive(&root, "linked", &linked.join("link")).is_err());
            assert_eq!(std::fs::read(target).unwrap(), b"outside attachment");
            assert!(link.is_symlink());
            std::fs::remove_dir_all(root).unwrap();
        }

        #[test]
        fn private_registration_names_preserve_only_complete_chain_names() {
            let surname = "欧阳".as_bytes();
            let given = "明 安".as_bytes();
            assert_eq!(
                registration_names(surname, given, true),
                (Some("欧阳".into()), Some("明 安".into())),
            );
            for (surname, given) in [
                (surname, &[][..]),
                (&[][..], given),
                (&[][..], &[][..]),
                (&[0xff][..], given),
                (surname, " 明".as_bytes()),
            ] {
                assert_eq!(registration_names(surname, given, true), (None, None));
            }
            assert_eq!(
                registration_names(" 欧阳 ".as_bytes(), b"", false),
                (Some("欧阳".into()), None),
            );
        }

        #[test]
        fn registry_receipt_rejects_a_different_wallet_draft_request_or_expiry() {
            let pair = sp_core::sr25519::Pair::from_seed(&[42; 32]);
            let signer = format!("0x{}", hex::encode(pair.public().0));
            let payload = b"fixture registry registration confirmation";
            let expires = 1_800_000_000;
            let id = "fixture-approval";
            let digest = genesis::sign::signing_message(genesis::sign::OP_SIGN_ONSTATE_CONFIRM, payload);
            let sig = pair.sign(&digest);
            let envelope: serde_json::Value = serde_json::from_str(
                &nodeon::qr::build_sign_request_bytes(
                    id, expires - 60, expires, &signer, &sig.0, genesis::sign::QR_ACTION_ONSTATE_CONFIRM,
                ).unwrap(),
            ).unwrap();
            let response = serde_json::json!({
                "p": "QR_V1", "k": 2, "i": id, "e": expires,
                "b": {"u": envelope["b"]["u"], "s": envelope["b"]["d"]},
            }).to_string();
            assert!(verify_registration_reply(id, &signer, expires, payload, &response).is_ok());
            assert!(require_representative_approval(id, &signer, expires, payload, None).is_err());
            assert!(require_representative_approval(id, &signer, expires, payload, Some("")).is_err());
            assert!(require_representative_approval(id, &signer, expires, payload, Some(&response)).is_ok());
            assert!(require_representative_approval("administrator-seat", &signer, expires, payload, Some(&response)).is_err());
            assert!(require_representative_approval(id, &signer, expires, b"another registration", Some(&response)).is_err());

            assert!(verify_registration_reply("different-request", &signer, expires, payload, &response).is_err());
            assert!(verify_registration_reply(id, &signer, expires + 1, payload, &response).is_err());
            assert!(verify_registration_reply(id, &signer, expires, b"another registration", &response).is_err());
            assert!(verify_registration_reply(id, &format!("0x{}", "01".repeat(32)), expires, payload, &response).is_err());
        }
    };

    (institutions_private_common) => {
        // 验证注册协会实例营利属性及其他机构固定属性。 / Verify the profit-tor-profit attributes of the registered association instance and the fixed attributes of other institutions.

        use super::*;

        #[test]
        fn association_keeps_instance_p1_while_fixed_types_define_p1() {
            let association = resolve_private_type_rule("ASSOCIATION", None).expect("association");
            assert_eq!(association.institution_code, "SFAS");
            assert_eq!(association.p1, None);

            let company = resolve_private_type_rule("COMPANY", None).expect("company");
            assert_eq!(company.p1, Some("1"));
            let welfare = resolve_private_type_rule("WELFARE", None).expect("welfare");
            assert_eq!(welfare.p1, Some("0"));
        }
    };

    (institutions_registration_naming_tests) => {
        // 验证机构登记范围预检使用机构辖区且拒绝退役名单字段。 / Verify the registration scope of the institution, pre-check the jurisdiction of the institution and refuse to retire the list field.

        use super::*;

        #[test]
        fn church_schools_keep_their_distinct_private_education_codes() {
            for institution in ["JUN", "JSCH"] {
                let (code, is_private) = registration_kind(institution, None).unwrap();
                assert!(is_private);
                assert!(genesis::cid::code::is_education_institution_code(&code));
                assert_eq!(genesis::cid::code::institution_code_text(&code), Some(institution));
                assert_eq!(nodeon::institutions::Institution::subject_property_for_code(institution).unwrap(), "S");
            }
        }

        #[test]
        fn scope_precheck_keeps_location_and_rejects_retired_admin_fields() {
            let ctx = AdminAuthContext {
                private_application: false,
                wallet_epoch: "1".into(),
                person_cid: nodeon::testing::person_cid(),
                roles: vec![nodeon::authentication::login::AdminRole { code: "CITY_REGISTRY_COMMISSIONER".into(), province: Some("贵州省".into()), city: Some("绥阳市".into()), town: None }],
                account_id: format!("0x{}", "11".repeat(32)),
                institution_cid_number: format!(
                    "GZ018-CREG{}-000000001-2026",
                    genesis::cid::number::checksum_char_m1("GZ018CREG0000000012026", false)
                ),
                institution_code: "CREG".into(),
                admin_level: None,
                family_name: "测".into(),
                given_name: "试".into(),
                scope_province_name: Some("贵州省".into()),
                scope_city_name: Some("绥阳市".into()),
                scope_town_name: None,
                short_name: None,
            };
            let a = format!("0x{}", "22".repeat(32));
            let b = format!("0x{}", "33".repeat(32));
            let input = serde_json::json!({"provinceName":"贵州省","cityName":"绥阳市"});
            assert!(precheck_institution_create_scope(&ctx, &input).is_ok());
            let outside = serde_json::json!({"provinceName":"广东省","cityName":"绥阳市"});
            assert!(precheck_institution_create_scope(&ctx, &outside).is_err());
            let retired = serde_json::json!({"provinceName":"贵州省","cityName":"绥阳市","admins":[{"accountId":a},{"accountId":b}]});
            assert!(precheck_institution_create_scope(&ctx, &retired).is_err());
            let legacy = serde_json::json!({"provinceName":"贵州省", "cityName":"绥阳市",
                    "admins":[{"account_id":a},{"account_id":b}]});
            assert!(precheck_institution_create_scope(&ctx, &legacy).is_err());
            let duplicate = serde_json::json!({"provinceName":"贵州省", "cityName":"绥阳市",
                    "admins":[{"accountId":a},{"accountId":a}]});
            assert!(precheck_institution_create_scope(&ctx, &duplicate).is_err());
        }
    };

    (institution_registration_records) => {
        use super::*;
        use nodeon::institutions::IsolatedTestDb;
        use onpsql::postgres_error_text;

        #[test]
        fn first_registration_checks_both_seat_limits() {
            let people = |count| (100000001..100000001 + count).map(|number| {
                let code = genesis::cid::number::checksum_char_m1(&format!("CN220CTZN{number}2026"), true);
                format!("CN220-CTZN{code}-{number}-2026")
            }).collect();
            let build = |system, accounts| initial_institution_roles(people(system), people(accounts), vec![]);
            let roles = build(20, 99).unwrap();
            assert_eq!(roles.system_administrators.len(), 20);
            assert_eq!(roles.account_administrators.len(), 99);
            assert!(build(2, 3).is_ok());
            assert!(build(1, 3).is_err());
            assert!(build(2, 2).is_err());
            assert_eq!(build(21, 99).err().unwrap(), "首任系统管理员最多20名");
            assert_eq!(build(20, 100).err().unwrap(), "首任账户管理员最多99名");
        }

        #[test]
        fn registration_deduplicates_each_administrator_role() {
            let person = |number: u32| {
                let code = genesis::cid::number::checksum_char_m1(&format!("CN220CTZN{number}2026"), true);
                format!("CN220-CTZN{code}-{number}-2026")
            };
            let a = person(100000001);
            let b = person(100000002);
            let build = |system| initial_institution_roles(
                system, vec![a.clone(), b.clone(), person(100000003)], vec![]);
            assert!(build(vec![]).is_err());
            assert!(build(vec![a.clone()]).is_err());
            assert!(build(vec![a.clone(), a.to_lowercase().replace('-', "")]).is_err());
            assert!(build(vec![a.clone(), String::new()]).is_err());
            let roles = build(vec![a.clone(), b.clone()]).unwrap();
            assert_eq!(roles.system_administrators.as_slice(), &roles.account_administrators[..2]);
            assert!(initial_institution_roles(
                vec![a.clone(), b.clone()],
                vec![a.clone(), a.to_lowercase().replace('-', ""), person(100000003)],
                vec![],
            ).is_err());
        }

        #[test]
        #[ignore = "由控制台交付本机 onpsql_test 数据库后执行隔离 PostgreSQL 集成回归"]
        fn registry_db_decodes_lists_and_details_by_column_name() {

            let sandbox = IsolatedTestDb::new();
            let db = &sandbox.db;
            db.with_client(|conn| {
                conn.batch_execute("
                    INSERT INTO subject (cid_number,record_kind,subject_kind,profit_kind,
                        province_code,city_code,institution_code,private_type,full_name,
                        registrar_cid,state_code,created_at,updated_at)
                    SELECT cid,kind,category,profit,province,'018',code,private_type,
                        cid,'city-one','ACTIVE',now(),now()
                    FROM (VALUES
                        ('city-one','PUBLIC','GOV_INSTITUTION','0','GZ','CREG',NULL),
                        ('city-two','PUBLIC','GOV_INSTITUTION','0','GZ','CREG',NULL),
                        ('federal','PUBLIC','GOV_INSTITUTION','0','ZS','FRG',NULL),
                        ('public','PUBLIC','GOV_INSTITUTION','0','GZ','PJD',NULL),
                        ('school','PUBLIC','GOV_INSTITUTION','0','GZ','CEDU',NULL),
                        ('sole','PRIVATE','PRIVATE_INSTITUTION','0','GZ','SFGT','SOLE'),
                        ('partnership','PRIVATE','PRIVATE_INSTITUTION','1','GZ','SFGP','PARTNERSHIP'),
                        ('company','PRIVATE','PRIVATE_INSTITUTION','1','GZ','SFGQ','COMPANY'),
                        ('corporation','PRIVATE','PRIVATE_INSTITUTION','1','GZ','SFGF','CORPORATION'),
                        ('welfare','PRIVATE','PRIVATE_INSTITUTION','0','GZ','SFGY','WELFARE'),
                        ('association','PRIVATE','PRIVATE_INSTITUTION','0','GZ','SFAS','ASSOCIATION')
                    ) AS fixture(cid,kind,category,profit,province,code,private_type);
                    INSERT INTO government (cid_number,province_code,city_code,institution_code)
                    VALUES ('city-one','GZ','018','CREG'),('city-two','GZ','018','CREG'),
                           ('federal','ZS','018','FRG'),('public','GZ','018','PJD');
                    INSERT INTO account (cid_number,province_code,city_code,account_name,created_at)
                    VALUES ('federal','ZS','018','fixture',now());
                ").map_err(|error| postgres_error_text(&error))
            }).unwrap();

            let city = |offset| {
                db.list_official_institutions_scope(&["GZ"], Some("018"), None, "", Some("CREG"), offset, 1)
            };
            let first = city(0).unwrap();
            let next = first.next_cursor.as_deref().unwrap().parse().unwrap();
            assert_eq!(first.items[0].cid_number, "city-one");
            assert_eq!(first.items[0].registrar_cid_number.as_deref(), Some("city-one"));
            assert_eq!(city(next).unwrap().items[0].cid_number, "city-two");
            assert_eq!(db.chain_public_institution_cid_by_code("FRG").unwrap().as_deref(), Some("federal"));
            let (federal, accounts) = db.get_institution_with_accounts("federal").unwrap().unwrap();
            assert_eq!(federal.status, "ACTIVE");
            assert_eq!(federal.photo_size, None);
            assert_eq!(accounts.len(), 1);
            assert_eq!(accounts[0].account_name, "fixture");

            for (filter, kind, cid) in [
                (InstitutionListFilter::Gov, None, "public"),
                (InstitutionListFilter::Education, None, "school"),
                (InstitutionListFilter::Private, Some("SOLE"), "sole"),
                (InstitutionListFilter::Private, Some("PARTNERSHIP"), "partnership"),
                (InstitutionListFilter::Private, Some("COMPANY"), "company"),
                (InstitutionListFilter::Private, Some("CORPORATION"), "corporation"),
                (InstitutionListFilter::Private, Some("WELFARE"), "welfare"),
                (InstitutionListFilter::Private, Some("ASSOCIATION"), "association"),
            ] {
                let page = list_institutions_exact(db, filter, kind, &["GZ"], Some("018"), "", "city-one", &[], None, 20).unwrap();
                assert_eq!(page.items.len(), 1, "{filter:?} {kind:?}");
                assert_eq!(page.items[0].cid_number, cid);
                assert_eq!(page.items[0].registrar_cid_number.as_deref(), Some("city-one"));
                assert!(list_institutions_exact(db, filter, kind, &["GZ"], Some("001"), "", "city-one", &[], None, 20)
                    .unwrap().items.is_empty());
            }

            let union = list_institutions_exact(db,
                InstitutionListFilter::Gov, None, &["GZ", "ZS"], None, "", "city-one", &[], None, 20,
            ).unwrap();
            let mut institutions: Vec<_> = union.items.iter().map(|row| row.cid_number.as_str()).collect();
            institutions.sort_unstable();
            assert_eq!(institutions, ["federal", "public"]);

            db.with_client(|conn| {
                conn.batch_execute("UPDATE subject SET state_code=NULL WHERE cid_number='city-one'")
                    .map_err(|error| postgres_error_text(&error))
            }).unwrap();
            assert!(city(0).err().unwrap().contains("institution column state_code"));
            assert_eq!(city(1).unwrap().items[0].cid_number, "city-two");
            assert!(db.get_institution_with_accounts("city-one").unwrap_err()
                .contains("institution column state_code"));
            assert!(db.with_client(|conn| conn.simple_query("SELECT 1").map(|_| ()).map_err(|e| e.to_string())).is_ok());
        }

        #[test]
        #[ignore = "由控制台交付本机 onpsql_test 数据库后执行隔离 PostgreSQL 集成回归"]
        fn institution_search_normalizes_full_cids_and_preserves_name_queries() {
            use genesis::cid::number::checksum_char_m1;

            let company = format!("GZ018-SFGQ{}-000000001-2026",
                checksum_char_m1("GZ018SFGQ0000000012026", true));
            let registrar = format!("GZ018-CREG{}-000000002-2026",
                checksum_char_m1("GZ018CREG0000000022026", false));
            assert_eq!(canonical_search_cid(&company).as_deref(), Some(company.as_str()));
            assert_eq!(canonical_search_cid(&registrar).as_deref(), Some(registrar.as_str()));
            let sandbox = IsolatedTestDb::new();
            let db = &sandbox.db;
            db.with_client(|conn| {
                conn.execute(
                    "INSERT INTO subject (cid_number,record_kind,subject_kind,profit_kind,
                        province_code,city_code,institution_code,private_type,full_name,full_name_en,
                        registrar_cid,state_code,created_at,updated_at)
                     VALUES ($1,'PRIVATE','PRIVATE_INSTITUTION','1','GZ','018','SFGQ','COMPANY',
                             '示例股权公司','Ex-Ample Holdings',$2,'ACTIVE',now(),now()),
                            ($2,'PUBLIC','GOV_INSTITUTION','0','GZ','018','CREG',NULL,
                             '贵阳登记窗口',NULL,NULL,'ACTIVE',now(),now())",
                    &[&company, &registrar],
                ).map_err(|error| postgres_error_text(&error))?;
                conn.execute(
                    "INSERT INTO government (cid_number,province_code,city_code,institution_code)
                     VALUES ($1,'GZ','018','CREG')", &[&registrar],
                ).map_err(|error| postgres_error_text(&error))?;
                Ok(())
            }).unwrap();

            let exact = |word: &str, city: &str| list_institutions_exact(db,
                InstitutionListFilter::Private, Some("COMPANY"), &["GZ"], Some(city), word, &registrar, &[], None, 10,
            ).unwrap();
            let official = |word: &str, city: &str| db.list_official_institutions_scope(
                &["GZ"], Some(city), None, word, Some("CREG"), 0, 10,
            ).unwrap();
            let forms = |cid: &str| [
                cid.to_owned(),
                format!("{}{}", &cid[..5], cid[5..].to_ascii_lowercase()),
                format!(" {} ", cid.replace('-', "").to_ascii_lowercase()),
            ];
            for word in forms(&company) {
                let page = exact(&word, "018");
                assert_eq!(page.items.len(), 1);
                assert_eq!(page.items[0].cid_number, company);
                assert!(exact(&word, "001").items.is_empty());
            }
            for word in forms(&registrar) {
                let page = official(&word, "018");
                assert_eq!(page.items.len(), 1);
                assert_eq!(page.items[0].cid_number, registrar);
                assert!(official(&word, "001").items.is_empty());
            }
            let mut invalid = company.clone();
            invalid.replace_range(10..11, if &company[10..11] == "0" { "1" } else { "0" });
            assert!(exact(&invalid, "018").items.is_empty());
            assert!(canonical_search_cid(&invalid.replace('-', "")).is_none());
            assert!(canonical_search_cid(company.rsplit_once('-').unwrap().0).is_none());
            assert!(canonical_search_cid("贵阳市").is_none());
            assert_eq!(exact("ex-ample holdings", "018").items[0].cid_number, company);
            assert!(exact("Ex-Ample", "018").items.is_empty());
            assert_eq!(official("登记窗口", "018").items[0].cid_number, registrar);
            assert_eq!(official("GZ018-CREG", "018").items[0].cid_number, registrar);
        }
    };

    (institution_registration_information) => {
        use super::*;
        use nodeon::institutions::Institution;


        #[tokio::test]
        async fn city_sessions_get_403_from_federal_registry_detail_for_every_role() {
            use axum::{Router, body::Body, http::Request, routing::get};
            use nodeon::authentication::login::{AdminAuthContext, AdminRole};
            use tower::ServiceExt;

            let state = nodeon::testing::host_state(nodeon::Db::empty_for_route_test());
            for codes in [vec!["LR"], vec!["SYSTEM_ADINISTRATOR"], vec!["CITY_REGISTRY_COMMISSIONER"],
                vec!["LR", "SYSTEM_ADINISTRATOR", "CITY_REGISTRY_COMMISSIONER"]] {
                let ctx = AdminAuthContext {
                    private_application: false,
                    wallet_epoch: "1".into(),
                    person_cid: nodeon::testing::person_cid(),
                    roles: codes.into_iter().map(|code| AdminRole {
                        code: code.into(), province: None, city: None, town: None,
                    }).collect(),
                    account_id: format!("0x{}", "11".repeat(32)),
                    institution_cid_number: "NX013-CREGN-937676656-2026".into(),
                    institution_code: "CREG".into(),
                    admin_level: None,
                    family_name: String::new(),
                    given_name: String::new(),
                    scope_province_name: None,
                    scope_city_name: None,
                    scope_town_name: None,
                    short_name: None,
                };
                let state = state.clone();
                let path = "/api/onstate/registry/institutions/federal-registry";
                // Inject an already authenticated session to exercise the HTTP response without PostgreSQL.
                let response = Router::new().route(path, get(move || async move { federal_registry_detail(&state, &ctx).await }))
                    .oneshot(Request::builder().uri(path).body(Body::empty()).unwrap()).await.unwrap();
                assert_eq!(response.status(), StatusCode::FORBIDDEN);
                let body = axum::body::to_bytes(response.into_body(), 4096).await.unwrap();
                assert_eq!(serde_json::from_slice::<serde_json::Value>(&body).unwrap()["message"],
                    "仅联邦注册局会话可访问本入口");
            }
        }

        #[tokio::test]
        #[ignore = "需要独立 onpsql_test PostgreSQL"]
        async fn signed_in_city_sessions_cannot_read_federal_registry_detail() {
            use axum::{Router, body::Body, http::Request, routing::get};
            use nodeon::authentication::{
                login::{AdminAuthContext, AdminRole, NodeInstitutionBinding, with_test_admin},
                repo,
            };
            use sha2::{Digest, Sha256};
            use tower::ServiceExt;

            let sandbox = nodeon::institutions::IsolatedTestDb::new();
            let state = nodeon::testing::host_state(sandbox.db.clone());
            let cid = "NX013-CREGN-937676656-2026";
            let account = format!("0x{}", "11".repeat(32));
            let person = nodeon::testing::person_cid();
            let token = "city-registry-legacy-capability-fixture";
            let now = chrono::Utc::now();
            let binding = NodeInstitutionBinding {
                binding_id: "city-registry-fixture".into(), candidate_id: "city-registry-fixture".into(),
                institution_code: "CREG".into(), institution_cid_number: cid.into(),
                bound_account_id: account.clone(), bound_at: now, status: "ACTIVE".into(),
            };
            let mut capabilities = nodeon::modules::capability::EMPTY;
            capabilities.view_federal_registry = true;
            let payload = serde_json::json!({
                "walletEpoch":"1", "personCid":person, "accountId":account,
                "institutionCidNumber":cid, "institutionCode":"CREG", "adminLevel":"CITY",
                "familyName":"测试", "givenName":"人员", "capabilities": capabilities,
                "workspace":{"workspace_kind":"registry","workspace_title":"fixture","workspace_sections":[],"workspace_modules":[]},
                "setupRequired":false, "expiresAt":(now+chrono::Duration::hours(1)).timestamp_millis(),
                "lastActiveAt":now.timestamp_millis()
            });
            sandbox.db.with_client(|conn| {
                repo::upsert_active_node_binding_conn(conn, &binding)?;
                onpsql::institution::authentication::save_session(conn,
                    &hex::encode(Sha256::digest(token.as_bytes())), &payload)
            }).unwrap();
            let path = "/api/onstate/registry/institutions/federal-registry";
            let router = Router::new().route(path, get(get_federal_registry)).with_state(state);
            for code in ["LR", "SYSTEM_ADINISTRATOR", "CITY_REGISTRY_COMMISSIONER"] {
                let ctx = AdminAuthContext {
                    private_application: false, wallet_epoch: "1".into(), person_cid: person.clone(),
                    account_id: account.clone(), institution_cid_number: cid.into(), institution_code: "CREG".into(),
                    roles: vec![AdminRole { code: code.into(), province: None, city: None, town: None }],
                    admin_level: Some("CITY".into()), family_name: "测试".into(), given_name: "人员".into(),
                    scope_province_name: None, scope_city_name: None, scope_town_name: None, short_name: None,
                };
                let request = Request::builder().uri(path).header("authorization", format!("Bearer {token}"))
                    .body(Body::empty()).unwrap();
                let response = with_test_admin(token, ctx, router.clone().oneshot(request)).await.unwrap();
                assert_eq!(response.status(), StatusCode::FORBIDDEN, "{code}");
                let body = axum::body::to_bytes(response.into_body(), 4096).await.unwrap();
                assert_eq!(serde_json::from_slice::<serde_json::Value>(&body).unwrap()["message"],
                    "仅联邦注册局会话可访问本入口");
            }
        }

        #[test]
        fn institution_information_input_excludes_representative_and_photo_writes() {
            let input: UpdateInstitutionInput =
                serde_json::from_value(serde_json::json!({ "parentCidNumber": "fixture-parent" })).unwrap();
            assert_eq!(input.parent_cid_number.as_deref(), Some("fixture-parent"));
            let clear: UpdateInstitutionInput =
                serde_json::from_value(serde_json::json!({ "clearParent": true })).unwrap();
            assert!(clear.clear_parent);
            assert!(clear.parent_cid_number.is_none());
            assert!(serde_json::from_value::<UpdateInstitutionInput>(serde_json::json!({})).is_ok());
            for field in ["fullName", "familyName", "givenName", "representativeCid", "photoPath", "photoName", "photoMime", "photoSize"] {
                let value = serde_json::json!({field: "forbidden"});
                assert!(serde_json::from_value::<UpdateInstitutionInput>(value).is_err(), "{field}");
            }
        }

        #[test]
        #[ignore = "由控制台交付本机 onpsql_test 隔离数据库后执行"]
        fn institution_photo_uses_one_record_and_checks_ownership() {
            let sandbox = nodeon::institutions::IsolatedTestDb::new();
            let db = &sandbox.db;
            let actor = format!("0x{}", "11".repeat(32));
            let cid = format!(
                "GZ018-CREG{}-000000001-2026",
                genesis::cid::number::checksum_char_m1("GZ018CREG0000000012026", false)
            );
            let mut inst: Institution = serde_json::from_value(serde_json::json!({
                "status":"ACTIVE", "subjectProperty":"G", "chainStatus":"ACTIVE_ON_CHAIN",
                "cidNumber":cid, "fullName":"测试机构", "shortName":"测试",
                "category":"GOV_INSTITUTION", "p1":"0", "provinceName":"贵州省",
                "cityName":"绥阳市", "provinceCode":"GZ", "cityCode":"018",
                "institutionCode":"CREG", "createdAt":chrono::Utc::now()
            }))
            .unwrap();
            db.upsert_institution_row(&inst).unwrap();
            let photo = insert_legal_representative_photo(db,
                    "test.png".into(),
                    "image/png".into(),
                    b"synthetic-image".to_vec(),
                    actor.clone(),
                )
                .unwrap();
            inst.photo_path = Some(photo.file_path.clone());
            inst.photo_name = Some("forged-name".into());
            inst.photo_mime = Some("image/jpeg".into());
            inst.photo_size = Some(999);
            assert!(db
                .save_institution_with_photo(inst.clone(), "other-owner".into())
                .unwrap()
                .is_none());
            let saved = db
                .save_institution_with_photo(inst, actor.clone())
                .unwrap()
                .unwrap();
            assert_eq!(saved.photo_name.as_deref(), Some("test.png"));
            assert_eq!(saved.photo_mime.as_deref(), Some("image/png"));
            assert_eq!(saved.photo_size, Some(15));
            let actual = db.get_institution_with_accounts(&cid).unwrap().unwrap().0;
            assert_eq!(actual.photo_path, saved.photo_path);
            assert_eq!(actual.photo_size, saved.photo_size);
            let replacement = insert_legal_representative_photo(db,
                    "next.webp".into(),
                    "image/webp".into(),
                    vec![1, 2],
                    actor.clone(),
                )
                .unwrap();
            let mut next = actual;
            next.photo_path = Some(replacement.file_path.clone());
            let saved = db
                .save_institution_with_photo(next, actor)
                .unwrap()
                .unwrap();
            assert_eq!(saved.photo_size, Some(2));
            assert!(db
                .read_legal_representative_photo_for_test(photo.file_path)
                .unwrap()
                .is_none());
            let stored = db
                .read_legal_representative_photo_for_test(replacement.file_path)
                .unwrap()
                .unwrap();
            assert_eq!(stored.institution_cid_number.as_deref(), Some(cid.as_str()));
            assert_eq!(stored.content, vec![1, 2]);
        }

        fn information_fixture(number: u32) -> Institution {
            let digits = format!("{number:09}");
            let check = genesis::cid::number::checksum_char_m1(&format!("GZ018UNIN{digits}2026"), false);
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
            let sandbox = nodeon::institutions::IsolatedTestDb::new();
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
            let photo = insert_legal_representative_photo(db,
                "fixture.png".into(), "image/png".into(), b"synthetic-photo".to_vec(), actor.clone(),
            ).unwrap();
            inst.photo_path = Some(photo.file_path.clone());
            let original = db.save_institution_with_photo(inst, actor).unwrap().unwrap();
            // 读取之后的法代及名称更新不能被机构信息旧快照覆盖。
            let mut latest = original.clone();
            latest.full_name_en = Some("New Synthetic Name".into());
            latest.legal_representative = Some(nodeon::institutions::LegalRepresentative {
                family_name: "合成".into(), given_name: "人员".into(), cid_number: "fixture-person".into(),
                account_id: Some(format!("0x{}", "22".repeat(32))),
            });
            db.upsert_institution_row(&latest).unwrap();
            let before = db.get_institution_with_accounts(&original.cid_number).unwrap().unwrap();
            let saved = update_institution_parent(db, &original, Some(Some("fixture-new-parent"))).unwrap().unwrap();
            let mut expected = serde_json::to_value(&before.0).unwrap();
            expected["parentCidNumber"] = serde_json::json!("fixture-new-parent");
            assert_eq!(serde_json::to_value(&saved).unwrap(), expected);
            let after = db.get_institution_with_accounts(&original.cid_number).unwrap().unwrap();
            let accounts = |rows: Vec<nodeon::institutions::InstitutionAccount>| rows.into_iter()
                .map(|row| (row.cid_number, row.account_name, row.account_id, row.creator_account_id, row.created_at))
                .collect::<Vec<_>>();
            assert_eq!(accounts(before.1), accounts(after.1));
            assert_eq!(db.read_legal_representative_photo_for_test(photo.file_path).unwrap().unwrap().content, b"synthetic-photo");
            assert!(update_institution_parent(db, &original, Some(Some("fixture-stale-parent"))).unwrap().is_none());
            assert_eq!(db.get_institution_with_accounts(&original.cid_number).unwrap().unwrap().0.parent_cid_number.as_deref(), Some("fixture-new-parent"));
        }

        #[test]
        #[ignore = "由控制台交付本轮独占临时PostgreSQL后执行"]
        fn institution_information_without_representative_or_photo_is_updatable() {
            let sandbox = nodeon::institutions::IsolatedTestDb::new();
            let db = &sandbox.db;
            let inst = information_fixture(2);
            db.upsert_institution_row(&inst).unwrap();
            let current = db.get_institution_with_accounts(&inst.cid_number).unwrap().unwrap().0;
            let unchanged = update_institution_parent(db, &current, None).unwrap().unwrap();
            assert_eq!(serde_json::to_value(&unchanged).unwrap(), serde_json::to_value(&current).unwrap());
            let saved = update_institution_parent(db, &current, Some(Some("fixture-parent"))).unwrap().unwrap();
            assert!(saved.legal_representative.is_none());
            assert!(saved.photo_path.is_none());
            assert_eq!(saved.parent_cid_number.as_deref(), Some("fixture-parent"));
            let mut moved = saved.clone();
            moved.city_code = "019".into();
            assert!(update_institution_parent(db, &moved, Some(Some("fixture-denied"))).unwrap().is_none());
        }
    };
}


#[cfg(test)]
macro_rules! registry_org_scope_tests {
    (names) => {
        #[test]
        fn detail_change_matches_runtime_call_and_approval_fixtures() {
            use codec::Decode;
            use std::convert::TryInto;

            let gold: serde_json::Value = serde_json::from_str(
                include_str!("../../../runtime/genesis/gold/call.json"),
            ).unwrap();
            let hex_field = |row: &serde_json::Value, field: &str| {
                hex::decode(row[field].as_str().unwrap().trim_start_matches("0x")).unwrap()
            };
            let private_approval = &gold["institution_registration_approval"];
            let genesis: [u8; 32] = hex_field(private_approval, "genesis_hash").try_into().unwrap();
            for (institution, row) in [(false, &gold["change_residence"]), (true, &gold["institution_names"][1])] {
                let call = hex_field(row, "expected_call_data_hex");
                let input = &mut &call[2..];
                let cid = institution.then(|| identity::CidNumberBound::decode(input).unwrap());
                let source = identity::CidNumberBound::decode(input).unwrap();
                let role = identity::RoleCodeBound::decode(input).unwrap();
                let (cid, change) = if let Some(cid) = cid {
                    (cid, DetailsChange::Institution(PrivateChange::decode(input).unwrap()))
                } else {
                    let person = identity::ResidenceChange::decode(input).unwrap();
                    (person.cid.clone(), DetailsChange::Person(person))
                };
                let signature = Vec::<u8>::decode(input).unwrap();
                let (action, encoded) = change.call(&cid, &source, &role, &signature);
                assert!(input.is_empty());
                assert_eq!(action, u16::from_be_bytes([call[0], call[1]]));
                assert_eq!(encoded, call);
                let (action, approval, digest) = change.approval(&genesis, &cid, &source);
                if institution {
                    assert_eq!(action, 41);
                    assert_eq!(digest.as_slice(), hex_field(private_approval, "expected_digest_hex"));
                } else {
                    assert_eq!(action, 40);
                    assert_eq!(approval, hex_field(row, "expected_payload_hex"));
                }
            }
        }

        #[cfg(test)]
        #[test]
        fn all_six_chain_names_must_fit_the_runtime_bound() {
            let mut names = [b"Fixture".to_vec(), b"Short".to_vec(), "机构全称".as_bytes().to_vec(),
                "简称".as_bytes().to_vec(), b"Fixture English".to_vec(), b"FE".to_vec()];
            assert!(valid_institution_names(&names));
            names[5] = vec![b'a'; entitybase::registration::INSTITUTION_NAME_MAX_BYTES as usize + 1];
            assert!(!valid_institution_names(&names));
            names[5].clear();
            assert!(!valid_institution_names(&names));
        }
    };

    (listing) => {
        use super::*;
        use nodeon::chain_runtime::InstitutionDirectoryEntry;

        fn entry(code: &str, place: (&str, &str), serial: u32, registrar: Option<&str>) -> InstitutionDirectoryEntry {
            let (province, city) = place;
            let serial = format!("{serial:09}");
            let stem = format!("{province}{city}{code}{serial}2026");
            let private = matches!(code, "SFGY" | "SFGQ");
            let check = genesis::cid::number::checksum_char_m1(&stem, code == "SFGQ");
            InstitutionDirectoryEntry {
                cid: format!("{province}{city}-{code}{check}-{serial}-2026"),
                code: code.into(),
                is_private: private,
                names: ["目录机构", "机构", "目录机构", "机构", "Directory Institution", "DI"].map(str::to_owned),
                registrar: registrar.map(str::to_owned),
                registration_area: private.then(|| format!("{province}{city}").as_bytes().try_into().unwrap()),
            }
        }

        #[test]
        fn default_pages_select_owner_jurisdiction_and_category_before_counting_rows() {
            let records = [
                entry("CREG", ("GZ", "018"), 1, Some("own")),
                entry("SFGY", ("GZ", "018"), 2, Some("other")),
                entry("SFGY", ("GZ", "018"), 3, Some("own")),
                entry("SFGY", ("GZ", "018"), 4, None),
                entry("SFGY", ("GZ", "018"), 5, Some("own")),
                entry("SFGY", ("GZ", "019"), 6, Some("own")),
                entry("SFGY", ("GD", "018"), 7, Some("own")),
                entry("SFGQ", ("GZ", "018"), 8, Some("own")),
            ];
            let page = |filter, kind, cursor| chain_list_page(
                records.iter(), "own", filter, kind, &["GZ"], Some("018"), cursor, 1,
            );

            let (first, more, cursor) = combined_list_page(
                page(InstitutionListFilter::Private, Some("WELFARE"), None), 1,
            );
            assert_eq!(first[0]["cidNumber"].as_str(), Some(records[2].cid.as_str()));
            assert_eq!(first[0]["hasLocalRecord"], false);
            assert_eq!(first[0]["canManageRegistration"], true);
            assert_eq!(first[0]["hasLegalPersonality"], true);
            for field in ["legalRepresentative", "accounts", "photoPath", "creatorAccountId"] {
                assert!(first[0].get(field).is_none());
            }
            assert!(more);
            let (second, more, last) = combined_list_page(
                page(InstitutionListFilter::Private, Some("WELFARE"), cursor.as_deref()), 1,
            );
            assert_eq!(second[0]["cidNumber"].as_str(), Some(records[4].cid.as_str()));
            assert!(!more);
            assert!(last.is_none());

            assert_eq!(page(InstitutionListFilter::CityRegistries, None, None).len(), 1);
            assert_eq!(page(InstitutionListFilter::Private, Some("COMPANY"), None).len(), 1);
            assert!(page(InstitutionListFilter::Education, None, None).is_empty());
        }

        #[test]
        fn chain_detail_requires_the_existing_registrar_and_jurisdiction_for_each_kind() {
            use nodeon::authorization::rules::VisibleScope;
            for (serial, code) in [(1, "SFGY"), (2, "SFGQ"), (3, "CREG")] {
                let record = entry(code, ("GZ", "018"), serial, Some("own"));
                let summary = public_institution(&record).unwrap();
                let city = VisibleScope::city(
                    summary["provinceName"].as_str().unwrap().to_owned(),
                    summary["cityName"].as_str().unwrap().to_owned(),
                );
                let other_city = VisibleScope::city(
                    summary["provinceName"].as_str().unwrap().to_owned(), "其他市".into(),
                );
                assert!(scoped_chain_summary("own", None, &record, &city).is_ok());
                for result in [
                    scoped_chain_summary("other", Some("other"), &record, &city),
                    scoped_chain_summary("own", None, &record, &other_city),
                    scoped_chain_summary("own", None, &record, &VisibleScope::empty()),
                ] {
                    assert_eq!(result.unwrap_err().status(), axum::http::StatusCode::FORBIDDEN);
                }
            }
        }

        #[test]
        fn moved_private_registration_uses_current_area_and_preserves_original_cid() {
            let mut record = entry("SFGY", ("GZ", "018"), 3, Some("receiving"));
            let cid = record.cid.clone();
            record.registration_area = Some(*b"GD001");
            let page = |registrar, province, city| chain_list_page(
                [&record].into_iter(), registrar, InstitutionListFilter::Private,
                Some("WELFARE"), &[province], Some(city), None, 1,
            );
            assert!(page("sending", "GZ", "018").is_empty());
            assert!(page("receiving", "GZ", "018").is_empty());
            assert_eq!(page("receiving", "GD", "001")[&cid]["cidNumber"], cid);
            assert_eq!(page("receiving", "GD", "001")[&cid]["registrarCidNumber"], "receiving");
        }

        #[test]
        fn local_archive_wins_for_the_same_cid_and_never_inherits_a_foreign_owner() {
            let record = entry("SFGY", ("GZ", "018"), 3, Some("own"));
            let mut rows = chain_list_page(
                [&record].into_iter(), "own", InstitutionListFilter::Private, Some("WELFARE"),
                &["GZ"], Some("018"), None, 1,
            );
            rows.insert(record.cid.clone(), serde_json::json!({
                "cidNumber": record.cid, "hasLocalRecord": true,
            }));
            let (rows, more, _) = combined_list_page(rows, 1);
            assert_eq!(rows.len(), 1);
            assert_eq!(rows[0]["hasLocalRecord"], true);
            assert!(!more);
            assert!(local_listing_owner(Some("own"), None, "own"));
            assert!(local_listing_owner(None, Some("own"), "own"));
            assert!(!local_listing_owner(Some("foreign"), Some("own"), "own"));
            assert!(!local_listing_owner(Some("own"), Some("foreign"), "own"));
            assert!(!local_listing_owner(None, None, "own"));
        }
    };

    (directory) => {
        #[test]
        fn updated_directory_replaces_old_owner_and_name_without_regressing_head() {
            let cid = "fixture-private".to_owned();
            let entry = InstitutionDirectoryEntry {
                cid: cid.clone(), code: "SFGY".into(), is_private: true,
                names: ["原名称", "", "", "", "", ""].map(str::to_owned),
                registrar: Some("sender".into()), registration_area: Some(*b"GZ018"),
            };
            let stale = Arc::new(Directory::new(vec![entry.clone()]));
            let mut directory = stale.as_ref().clone();
            let mut moved = entry;
            moved.registrar = Some("recipient".into());
            moved.names[0] = "新名称".into();
            directory.replace(&cid, Some(moved));
            assert!(directory.lookup("原名称").is_empty());
            assert_eq!(directory.lookup("新名称")[0].registrar.as_deref(), Some("recipient"));
            assert_eq!(directory.entry(&cid).unwrap().registration_area, Some(*b"GZ018"));
            let old = DirectoryHead { genesis: [7; 32], hash: [8; 32], height: 8 };
            let current = DirectoryHead { genesis: [7; 32], hash: [9; 32], height: 9 };
            let mut published = Snapshot { directory: Arc::new(directory), head: Some(current) };
            published.publish_warm(old, stale);
            assert_eq!(published.head, Some(current));
            assert_eq!(published.directory.entry(&cid).unwrap().registrar.as_deref(), Some("recipient"));
            assert!(published.directory.lookup("原名称").is_empty());
            assert!(current.check_after(old).is_ok());
            assert!(DirectoryHead { hash: [10; 32], ..current }.check_after(current).is_err());
        }

        use super::*;

        #[test]
        fn index_matches_all_names_exactly_without_repeating_an_institution() {
            let names = [
                "测试机构甲",
                "同名简称",
                "测试机构甲",
                "同名简称",
                "Example A",
                "EXA",
            ]
            .map(str::to_owned);
            let other_names = [
                "测试机构乙",
                "同名简称",
                "测试机构乙",
                "同名简称",
                "Example B",
                "EXB",
            ]
            .map(str::to_owned);
            let directory = Directory::new(vec![
                InstitutionDirectoryEntry {
                    cid: "CID-A".into(),
                    code: "CGOV".into(),
                    names,
                    is_private: false,
                    registrar: Some("REGISTRY".into()),
                    registration_area: None,
                },
                InstitutionDirectoryEntry {
                    cid: "CID-B".into(),
                    code: "CGOV".into(),
                    names: other_names,
                    is_private: false,
                    registrar: None,
                    registration_area: None,
                },
            ]);
            assert_eq!(directory.lookup("同名简称").len(), 2);
            assert_eq!(directory.lookup("EXample a")[0].cid, "CID-A");
            assert_eq!(
                directory.lookup("CID-A")[0].registrar.as_deref(),
                Some("REGISTRY")
            );
            assert!(directory.lookup("测试机构").is_empty());
        }

        #[test]
        fn registration_names_match_only_the_selected_field_and_scope() {
            let cid = genesis::cid::generator::generate_cid_number(
                genesis::cid::generator::GenerateCidNumberInput {
                    public_key: "registration-name-test",
                    p1: "0",
                    province_code: "GD",
                    province_name: "广东省",
                    city_code: "001",
                    city_name: "测试市",
                    year: 2026,
                    institution: "CGOV",
                },
            )
            .unwrap();
            let scope = Scope::for_cid(cid.as_bytes()).unwrap();
            let entry = InstitutionDirectoryEntry {
                cid,
                code: "CGOV".into(),
                is_private: false,
                registrar: None,
                registration_area: None,
                names: [
                    "机构全称",
                    "简称",
                    "中文全称",
                    "中简",
                    "Example Full",
                    "Example",
                ]
                .map(str::to_owned),
            };
            let entries = [&entry];
            assert!(name_exists(entries, Field::English, "eXamPle FULL", scope));
            assert!(!name_exists(entries, Field::Chinese, "机构全称", scope));
            assert!(!name_exists(entries, Field::English, "Example", scope));
            assert!(name_exists(
                entries,
                Field::Chinese,
                "中文全称",
                Scope::Nationwide
            ));
            assert!(!name_exists(
                entries,
                Field::Chinese,
                "中文全称",
                Scope::City(*b"XX", *b"001")
            ));
        }
    };

    (parentage) => {
        // 验证非法人组织的父主体资格与省市范围约束。 / Verify the parent qualification of the unincorporated organization and the constraints of provinces and cities.

        use super::*;

        #[test]
        fn education_school_parent_requires_same_city() {
            // 公立学校(GSCH)和私立学校(SFSC)父级都锁同市(分校与本部同市) / Public schools (GSCH) and private schools (SFSC) are both locked in the same city (the branch school and the headquarters are in the same city)
            assert_eq!(parent_locality_rule("GSCH"), ParentLocalityRule::SameCity);
            assert_eq!(parent_locality_rule("SFSC"), ParentLocalityRule::SameCity);
        }

        #[test]
        fn private_parent_is_nationwide() {
            assert_eq!(parent_locality_rule("SFGQ"), ParentLocalityRule::Nationwide);
        }

        #[test]
        fn gov_parent_locality_follows_institution_code_level() {
            // 市级机构码 → 同市 / Municipal institution code → the same city
            assert_eq!(parent_locality_rule("CGOV"), ParentLocalityRule::SameCity);
            // 镇级机构码 → 同市 / Town-level institution code → the same city
            assert_eq!(parent_locality_rule("TGOV"), ParentLocalityRule::SameCity);
            // 监管本体(公民教育委员会 CEDU)是市级公权机构,不是学校 / Supervision Ontology (Citizen Education Commission CEDU) is a municipal public authority, not a school.
            assert_eq!(parent_locality_rule("CEDU"), ParentLocalityRule::SameCity);
            // 省级机构码 → 同省 / Provincial institution code → same province
            assert_eq!(
                parent_locality_rule("PGV"),
                ParentLocalityRule::SameProvince
            );
            // 国家级机构码 → 全国 / National Institution Code → Nationwide
            for code in ["NLG", "MFA", "FRG"] {
                assert_eq!(parent_locality_rule(code), ParentLocalityRule::Nationwide);
            }
        }

        #[test]
        fn locality_violation_checks_province_and_city() {
            assert!(locality_violation(
                ParentLocalityRule::Nationwide,
                "广东",
                "广州",
                "安徽",
                "合肥"
            )
            .is_none());
            assert!(locality_violation(
                ParentLocalityRule::SameProvince,
                "广东",
                "广州",
                "广东",
                "深圳"
            )
            .is_none());
            assert!(locality_violation(
                ParentLocalityRule::SameProvince,
                "广东",
                "广州",
                "安徽",
                "合肥"
            )
            .is_some());
            assert!(
                locality_violation(ParentLocalityRule::SameCity, "广东", "广州", "广东", "广州").is_none()
            );
            assert!(
                locality_violation(ParentLocalityRule::SameCity, "广东", "广州", "广东", "深圳").is_some()
            );
        }

        #[test]
        fn unincorporated_org_attaches_to_any_legal_parent() {
            // UNIN 通用从属:挂学校/政府/公司都不报机构码错(父级合法性另由 can_attach_to_parent 校验) / UNIN general subordinate: hang school/government/company do not report the error of the institution code (parent legality is verified by can_attach_to_parent)
            assert!(code_consistency_violation("UNIN", "GSCH").is_none());
            assert!(code_consistency_violation("UNIN", "CGOV").is_none());
            assert!(code_consistency_violation("UNIN", "SFGQ").is_none());
        }

        #[test]
        fn schools_recognized_committees_are_not() {
            // 学校/大学码 → 学校;教育委员会(CEDU)不是学校 / School/University Code → School; Board of Education (CEDU) is not a school
            assert!(parent_is_education_school("GSCH"));
            assert!(parent_is_education_school("SFSC"));
            assert!(parent_is_education_school("GUN"));
            assert!(!parent_is_education_school("CEDU"));
        }

        #[test]
        fn p1_inherits_from_parent() {
            // 公法人父级(PGV)恒非盈利;私法人父级(SFGQ)继承其 p1。 / The public legal person (PGV) is always non-profitable; the private legal person (SFGQ) inherits its p1.
            assert_eq!(inherited_p1("PGV", "0"), "0");
            assert_eq!(inherited_p1("PGV", "1"), "0"); // 公法人恒非盈利,容错 / Public and legal persons are always non-profitable, tolerate mistakes
            assert_eq!(inherited_p1("SFGQ", "1"), "1");
            assert_eq!(inherited_p1("SFGQ", "0"), "0");
        }
    };
}
