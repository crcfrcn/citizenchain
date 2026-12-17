//! 创世参数、法律地域和修宪规则。 / Genesis parameters, legal regions, and amendment rules.

pub const CITIZENS: &str = r#"先有人类后有国家，是公民建立国家，国家是公民的国家，是公民治理国家，而不是国家统治公民，公民没有爱国的义务；国家政权的建立其基本原则是保护公民的生命权、自由权、财产权、反抗压迫权和选举与被选举权不受任何的非法侵犯，当国家政权无法保证这一基本原则时，公民有权有义务推翻这个政权，建立一个以保障公民生命权、自由权、财产权、反抗压迫权和选举与被选举权为基本原则的政权。————《公民宪法》程伟"#;
pub const COUNTRY: &str = r#"中华民族联邦共和国国家名称是基于中华各民族悠久历史与璀璨文化的沉淀，全称为：中华民族联邦共和国，简称为：中华联邦；中华民族联邦共和国是致力于推行“公民主义”的———「公民治理国家（民治）、实行民主共和（民主）、保障公民权利（民权）、建设民生社会（民生）、复兴民族文化（民族）」———联邦制共和国。————《公民宪法》程伟"#;

/// 第七次人口普查总人口。 / Total population from the seventh census.
pub const GENESIS_CITIZEN_MAX: u64 = 1_443_497_378;

/// 按每人 100 元计算的创世发行额，单位为分。 / Genesis issuance at 100 yuan per person, in fen.
pub const GENESIS_ISSUANCE: u128 = 14_434_973_780_000;

/// 两和基金创世发行额，单位为分。 / Reconciliation Fund genesis issuance, in fen.
pub const HE_FUND_ISSUANCE: u128 = 19_581_850_196_600;

/// 创世法律版本标签。 / Genesis law version label.
pub struct GenesisLawVersionLabel {
    pub law_id: u64,
    pub version: u32,
    pub title: &'static str,
    pub title_en: &'static str,
}
/// 公民宪法创世版。 / Genesis edition of the Citizen Constitution.
pub const GENESIS_LAW_VERSION_LABELS: &[GenesisLawVersionLabel] = &[GenesisLawVersionLabel {
    law_id: 0,
    version: 1,
    title: "创世版",
    title_en: "Genesis Edition",
}];

use sp_std::vec::Vec;

/// SCALE 布局为两字节省码及小端市号。 / SCALE uses a two-byte province code and a little-endian city number.
/// 全国地域用四个零字节，只用于宪法和国家层级。 / Four zero bytes mark the national region for constitutional and national tiers.
#[derive(
    codec::Encode, codec::Decode, codec::DecodeWithMemTracking, Clone, Copy,
    PartialEq, Eq, Debug, scale_info::TypeInfo, codec::MaxEncodedLen,
)]
pub struct LawRegion {
    pub province_code: [u8; 2],
    pub city_number: u16,
}

impl LawRegion {
    pub const NATIONAL: Self = Self { province_code: [0; 2], city_number: 0 };

    /// 按法律层级校验并转换省市码。 / Validate and convert province and city codes for the legal tier.
    pub fn from_codes(tier: u8, province: &[u8], city: &[u8]) -> Result<Self, &'static str> {
        match tier {
            0 | 1 => Ok(Self::NATIONAL),
            2 | 3 => {
                let province_code: [u8; 2] = province.try_into().map_err(|_| "invalid law province")?;
                if !province_code.iter().all(u8::is_ascii_uppercase) {
                    return Err("invalid law province");
                }
                let city_number = if tier == 3 {
                    if city.len() != 3 || !city.iter().all(u8::is_ascii_digit) {
                        return Err("invalid law city");
                    }
                    city.iter().fold(0u16, |value, byte| value * 10 + u16::from(*byte - b'0'))
                } else { 0 };
                Ok(Self { province_code, city_number })
            }
            _ => Err("invalid law tier"),
        }
    }

    /// 从 CID 提取区划并生成法律地域。 / Derive the legal region from CID scope codes.
    pub fn from_cid(tier: u8, cid: &[u8]) -> Result<Self, &'static str> {
        let (province, city) = crate::cid::number::cid_scope_codes(cid)?;
        Self::from_codes(tier, &province, &city)
    }

    /// 检查解码后的地域形状，写入时仍须核对授权 CID。 / Check the decoded shape. Writes also require a matching authorized CID.
    pub fn matches_tier(self, tier: u8) -> bool {
        match tier {
            0 | 1 => self == Self::NATIONAL,
            2 => self.province_code.iter().all(u8::is_ascii_uppercase) && self.city_number == 0,
            3 => self.province_code.iter().all(u8::is_ascii_uppercase) && self.city_number <= 999,
            _ => false,
        }
    }
}

// 链上法律查询接口。 / On-chain law query interface.
sp_api::decl_runtime_apis! {
    #[api_version(2)]
    pub trait LegislationApi {
        /// 列出指定层级和地域的法律 ID。 / List law IDs for a tier and region.
        fn list_laws(tier: u8, region: LawRegion) -> Vec<u64>;

        /// 读取 SCALE 编码的法律。 / Read the SCALE-encoded law.
        fn law(law_id: u64) -> Option<Vec<u8>>;

        /// 读取 SCALE 编码的指定法律版本。 / Read a SCALE-encoded law version.
        fn law_version(law_id: u64, version: u32) -> Option<Vec<u8>>;

        /// 读取 SCALE 编码的版本标签。 / Read a SCALE-encoded version label.
        fn law_version_label(law_id: u64, version: u32) -> Option<Vec<u8>>;
    }
}

/// 节点守卫使用的冻结创世哈希。 / Genesis hash pinned by the node guard.
pub const GENESIS_HASH: [u8; 32] =
    hex_literal::hex!("18847a5dfd263272f2e7727836fe6582f8c4463ff48609df7b96d5e4d9dd24dd");

/// 冻结的创世状态根。 / Frozen genesis state root.
pub const GENESIS_STATE_ROOT: [u8; 32] =
    hex_literal::hex!("1f74a2ca094fc3ebb2143f504d807a6b4f4f9b0a3d13ac808ae84efc7cb12111");

// 链身份查询接口。 / Chain identity query interface.
sp_api::decl_runtime_apis! {
    #[api_version(1)]
    pub trait ChainIdentityApi {
        /// 返回与冻结创世哈希一致的链上值。 / Return the on-chain value after matching the pinned genesis hash.
        fn genesis_hash() -> [u8; 32];
    }
}

/// 修宪分档、公投和护宪审查。 / Amendment classification, referendums, and constitutional review.
pub mod constitution {
    pub const CONSTITUTION_CORE_CHAPTER_INDEX: usize = 0;

    /// 决定修宪所需表决档位。 / Determines the required amendment vote.
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum AmendmentScope {
        /// 无改动，拒绝。 / Reject empty amendments.
        NoChange,
        /// 涉及禁改条款，拒绝。 / Reject changes to immutable articles.
        ImmutableViolation,
        /// 涉及核心章，须特别案和公投。 / Core-chapter changes require a special proposal and referendum.
        CoreChapter,
        /// 只涉及一般条款，须重要案。 / General-only changes require a major proposal.
        GeneralOnly,
    }

    /// 优先判定禁改条款，再判定核心章。 / Check immutable articles before the core chapter.
    pub fn classify(changed: &[u32], core: &[u32], immutable: &[u32]) -> AmendmentScope {
        if changed.is_empty() {
            return AmendmentScope::NoChange;
        }
        if changed.iter().any(|n| immutable.contains(n)) {
            return AmendmentScope::ImmutableViolation;
        }
        if changed.iter().any(|n| core.contains(n)) {
            return AmendmentScope::CoreChapter;
        }
        AmendmentScope::GeneralOnly
    }

    /// 参与率和参与者赞成率均须达到 70%。零参与不通过。 / Require 70% turnout and 70% approval among votes cast. Zero turnout fails.
    pub fn referendum_passed(eligible: u64, yes: u64, no: u64) -> bool {
        let casted = yes.saturating_add(no);
        if eligible == 0 || casted == 0 {
            return false;
        }
        casted.saturating_mul(100) >= eligible.saturating_mul(70)
            && yes.saturating_mul(100) >= casted.saturating_mul(70)
    }

    /// 护宪终审至少须有七席中的四席赞成。 / Constitutional review requires approval from at least four of seven seats.
    pub const CONSTITUTION_GUARD_APPROVAL_THRESHOLD: u32 = 4;

    /// 按赞成票数判断终审结果。 / Determine the review result by approval count.
    pub fn guard_review_passed(approve: u32) -> bool {
        approve >= CONSTITUTION_GUARD_APPROVAL_THRESHOLD
    }
}

// 公民链创世机构。 / CitizenChain genesis institution.
use hex_literal::hex;

/// 创世法定代表人的公民 CID。 / Citizen CID of the genesis legal representative.
pub const LEGAL_REPRESENTATIVE_CITIZEN_CID_NUMBER: &str = "CN220-CTZN2-198805200-2026";
/// 法定代表人的姓。 / Legal representative’s family name.
pub const LEGAL_REPRESENTATIVE_FAMILY_NAME: &str = "程";
/// 法定代表人的名。 / Legal representative’s given name.
pub const LEGAL_REPRESENTATIVE_GIVEN_NAME: &str = "伟";

/// 基金会内置身份。 / Built-in foundation identity.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct CountryCitizenChain {
    pub full_name: &'static str,
    pub short_name: &'static str,
    pub full_name_zh: &'static str,
    pub short_name_zh: &'static str,
    pub full_name_en: &'static str,
    pub short_name_en: &'static str,
    pub cid_number: &'static str,
    pub main_account: [u8; 32],
    pub pay_account: [u8; 32],
}

/// 基金会创世登记。 / Foundation genesis registration.
pub const CITIZENCHAIN_FOUNDATION: CountryCitizenChain = CountryCitizenChain {
    full_name: "公民链技术发展基金会",
    short_name: "公民链基金会",
    full_name_zh: "公民链技术发展基金会",
    short_name_zh: "公民链基金会",
    full_name_en: "CitizenChain Technology Development Foundation",
    short_name_en: "CitizenChain Technology Foundation",
    cid_number: "GZ018-SFGYR-201206100-2026",
    main_account: hex!("aa23304c7b663ba25a9d3a2fb1efafdd650ecf2504a2caedc228fe81b46b4333"),
    pay_account: hex!("e4837d50cd5ef677c9b10ea49baf8c7d60cf11b422d748377e9e5f750640e927"),
};

/// 内部治理须三岗中的两岗赞成。 / Internal governance requires two approvals from three roles.
pub const CITIZENCHAIN_GOVERNANCE_THRESHOLD: u32 = 2;

/// 按机构码和创世 CID 识别基金会。 / Identify the foundation by institution code and genesis CID.
pub fn is_citizenchain_foundation_identity(code: [u8; 4], cid_number: &[u8]) -> bool {
    code == *b"SFGY" && cid_number == CITIZENCHAIN_FOUNDATION.cid_number.as_bytes()
}
