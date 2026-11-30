//! 提供个人多签账户查询及节点升级守卫使用的公开Runtime API。 / Provide public Runtime API for personal multi-signature account inquiries and node upgrade guards.

use primitives::multisig::MultisigConfigSnapshot;

/// 个人多签账户管理员配置查询。 / Personal multi-sign account administrator configuration query.
pub trait PersonalMultisigQuery<AccountId> {
    /// 输入个人多签账户,返回 admin 配置快照(管理员列表 + threshold + admins_len)。 / Enter the personal multi-sign account and return to the admin configuration snapshot (administrator list + threshold + admins_len).
    /// 地址不属于个人多签时返回 None;multisig-transfer 据此 union 跳到机构查询。 / When the address does not belong to the individual's multiple signatures, it returns None;multisig-transfer and jumps to the institution query according to this union.
    fn lookup_admin_config(addr: &AccountId) -> Option<MultisigConfigSnapshot<AccountId>>;

    /// 判断地址是否为已激活(Active)的个人多签账户。 / Determine whether the address is an active personal multi-sign account.
    fn is_active(addr: &AccountId) -> bool;
}

/// 默认空实现(测试 mock 与 publicentity/privateentity 配置零依赖时使用)。 / Default empty implementation (used when testing mock and publicentity/privateentity configuration zero dependency).
impl<AccountId> PersonalMultisigQuery<AccountId> for () {
    fn lookup_admin_config(_addr: &AccountId) -> Option<MultisigConfigSnapshot<AccountId>> {
        None
    }
    fn is_active(_addr: &AccountId) -> bool {
        false
    }
}

// 节点守卫的API名称及方法名保持原合同，定义归个人模块。 / The API name and method name of the node guard keep the original contract, and the definition belongs to the personal module.
sp_api::decl_runtime_apis! {
    pub trait AdminPolicyApi {
        /// 个人多签成员不使用CID；Runtime必须返回false，节点据此拒绝违规升级。 / Individual multi-sign members do not use CID; Runtime must return false, and the node refuses to upgrade in violation of the law.
        fn personal_multisig_cid_mandated() -> bool;
    }
}
