//! 协议账户与资产规则。 / Protocol accounts and spending rules.

use crate::accounts::*;
use genesis::accounts::InstitutionProtocolAccountKind;
use genesis::cid::code::*;

fn assert_main_and_fee_first(kinds: &[InstitutionProtocolAccountKind]) {
    assert!(
        kinds.starts_with(&[
            InstitutionProtocolAccountKind::Main,
            InstitutionProtocolAccountKind::Pay,
        ]),
        "机构协议账户必须以主账户、公民付账户开头"
    );
}

#[test]
fn required_protocol_accounts_follow_institution_design() {
    let nrc = genesis::cid::country::country_cb::COUNTRY_CB
        .iter()
        .find(|item| institution_code_from_cid_number(item.cid_number) == Some(NRC))
        .expect("NRC genesis institution");
    assert_eq!(
        required_protocol_account_kinds(NRC, nrc.cid_number.as_bytes(), None),
        Some(NRC_PROTOCOL_ACCOUNT_KINDS)
    );

    let prb = genesis::cid::country::country_ch::COUNTRY_CH
        .iter()
        .find(|item| institution_code_from_cid_number(item.cid_number) == Some(PRB))
        .expect("PRB genesis institution");
    assert_eq!(
        required_protocol_account_kinds(PRB, prb.cid_number.as_bytes(), None),
        Some(PRB_PROTOCOL_ACCOUNT_KINDS)
    );

    let fsc = genesis::cid::country::country_zf::COUNTRY_ZF
        .iter()
        .find(|item| institution_code_from_cid_number(item.cid_number) == Some(FSC))
        .expect("联邦安全局必须在创世机构清单内");
    for (code, cid_number) in [
        (NRC, nrc.cid_number),
        (PRB, prb.cid_number),
        (FSC, fsc.cid_number),
    ] {
        let kinds = required_protocol_account_kinds(code, cid_number.as_bytes(), None)
            .expect("机构码与创世 CID 必须一致");
        assert_main_and_fee_first(kinds);
    }

    assert_eq!(
        required_protocol_account_kinds(NRC, prb.cid_number.as_bytes(), None),
        None
    );
}

/// 仅股份公司及其非法人分支有清算账户。 / Only joint-stock companies and their unincorporated branches have clearing accounts.
#[test]
fn clearing_account_only_for_joint_stock_and_its_unincorporated_branch() {
    const SFGF_CID: &[u8] = b"GD001-SFGF0-123456789-2026";
    const UNIN_CID: &[u8] = b"GD001-UNIN0-123456789-2026";
    const SFLP_CID: &[u8] = b"GD001-SFLP0-123456789-2026";
    const SFGT_CID: &[u8] = b"GD001-SFGT0-123456789-2026";
    const SFGP_CID: &[u8] = b"GD001-SFGP0-123456789-2026";

    let has_clearing = |kinds: Option<&'static [InstitutionProtocolAccountKind]>| {
        let kinds = kinds.expect("CID 与机构码一致");
        assert_main_and_fee_first(kinds);
        kinds.contains(&InstitutionProtocolAccountKind::Clearing)
    };

    // 股份公司。 / Joint-stock company.
    assert!(has_clearing(required_protocol_account_kinds(
        SFGF, SFGF_CID, None
    )));
    // 股份公司的非法人分支。 / Unincorporated branch of a joint-stock company.
    assert!(has_clearing(required_protocol_account_kinds(
        UNIN,
        UNIN_CID,
        Some(SFGF_CID)
    )));

    // 非股份公司的分支无清算账户。 / Other branches have no clearing account.
    assert!(!has_clearing(required_protocol_account_kinds(
        UNIN,
        UNIN_CID,
        Some(SFLP_CID)
    )));
    // 无父级的非法人组织无清算账户。 / An unincorporated entity without a parent has no clearing account.
    assert!(!has_clearing(required_protocol_account_kinds(
        UNIN, UNIN_CID, None
    )));
    // 个体和合伙独立经营，无清算账户。 / Sole proprietors and partnerships have no clearing account.
    assert!(!has_clearing(required_protocol_account_kinds(
        *b"SFGT", SFGT_CID, None
    )));
    assert!(!has_clearing(required_protocol_account_kinds(
        *b"SFGP", SFGP_CID, None
    )));
    // 其他私法人无清算账户。 / Other private legal entities have no clearing account.
    assert!(!has_clearing(required_protocol_account_kinds(
        *b"SFLP", SFLP_CID, None
    )));
}

mod institution_asset {

    use crate::accounts::*;

    #[test]
    fn default_asset_allows_all_actions() {
        let account = [7u8; 32];
        for action in [
            InstitutionAssetAction::InstitutionCreateFunding,
            InstitutionAssetAction::MultisigTransferExecute,
            InstitutionAssetAction::MultisigCloseExecute,
            InstitutionAssetAction::NrcSafetyFundTransfer,
            InstitutionAssetAction::L3DepositIn,
            InstitutionAssetAction::L3WithdrawOut,
            InstitutionAssetAction::L2ClearingDebit,
        ] {
            assert!(<() as InstitutionAsset<[u8; 32]>>::can_spend(
                &account, action
            ));
        }
    }
}
