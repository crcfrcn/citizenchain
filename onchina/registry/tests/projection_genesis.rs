//! 验证创世机构省市解析及个人CID拒绝。 / Verify the provincial and municipal analysis of Genesis institutions and the rejection of personal CID.

use super::*;

#[test]
fn split_province_city_reads_foundation_scope() {
    // 基金会机构 CID → 贵州(GZ)/绥阳(018);创世公民程伟居住地即取此。 / Foundation institution CID → Guizhou (GZ)/Suiyang (018); the residence of Cheng Wei, a Genesis citizen, is taken here.
    let scope = match split_province_city(CITIZENCHAIN_FOUNDATION.cid_number) {
        Ok(value) => value,
        Err(error) => panic!("foundation scope should decode: {error}"),
    };
    assert_eq!(scope, ("GZ".to_string(), "018".to_string()));
}

#[test]
fn split_province_city_rejects_person_cid() {
    // 程伟为人主体 CN 号,去地域化、R5 不载省市 → fail-closed。 / Cheng Wei is the main CN number, de-regionalization, R5 does not carry provinces and cities → fail-closed.
    // 播种须改取基金会省市,绝不对程伟号调用本函数(否则误把号段读成区划)。 / Sowing must change the province and city of the foundation, and never call this function to Cheng Weihao (otherwise the number segment will be mistakenly read as zoning).
    assert!(split_province_city(LEGAL_REPRESENTATIVE_CITIZEN_CID_NUMBER).is_err());
}
