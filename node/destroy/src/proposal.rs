//! 决议销毁的链调用。只使用发起机构的创世主账户。

use codec::Encode;

pub fn prepare(cid: &str, role: &str, amount: u128) -> Result<Vec<u8>, String> {
    use genesis::cid::code::{NRC, PRB, PRC};
    let code = genesis::cid::code::institution_code_from_cid_number(cid)
        .filter(|value| matches!(*value, NRC | PRC | PRB))
        .ok_or("销毁机构无效")?;
    let fixed = entitybase::institution::fixed_institution_by_identity(code, cid.as_bytes())
        .ok_or("销毁机构 CID 无效")?;
    let expected_role = if code == PRB {
        entitybase::roles::ROLE_CODE_DIRECTOR
    } else {
        entitybase::roles::ROLE_CODE_COMMITTEE_MEMBER
    };
    if role.as_bytes() != expected_role || amount == 0 {
        return Err("销毁岗位或金额无效".into());
    }
    let mut call = vec![13, 0];
    call.extend((cid.as_bytes(), role.as_bytes(), fixed.main_account, amount).encode());
    Ok(call)
}
