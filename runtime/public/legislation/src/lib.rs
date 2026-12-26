//! 维护链上法律及版本，发起立法投票并按结果和时间执行生效。 / Maintain the laws and versions on the chain, initiate legislative votes and implement them according to the results and time.

#![cfg_attr(not(feature = "std"), no_std)]

#[cfg(feature = "runtime-benchmarks")]
#[path = "../tests/benchmarks.rs"]
pub mod benchmarks;
pub mod types;
pub mod weights;

pub use pallet::*;
use genesis::genesis::LawRegion;
pub use types::{LawAction, LawStatus, Tier, VoteType};

/// 模块标识前缀,用于在 voteengine `ProposalData` 中区分本模块提案,防止跨模块误解码。 / The module identification prefix is used to distinguish the module proposal in voteengine `ProposalData` to prevent cross-module misunderstanding code.
pub const MODULE_TAG: &[u8] = b"leg-yuan";

/// 法律全文大对象类型标记(写入 voteengine `ProposalObject`)。 / Legal full text large object type tag (write to voteengine `ProposalObject`).
pub const PROPOSAL_OBJECT_KIND_LAW_TEXT: u8 = 2;

/// 内置公民宪法(章>节>条>款)SCALE 创世种子。 / Built-in citizen's constitution (chapter>section>article>section) SCALE creation seed.
/// 宪法运行态唯一真源 = 本模块链上法律(创世注入为 law_id=0);旧 HTML 真源和解析脚本已删除。 / The unique source of the constitutional operation state = the law on the chain of this module (the creation injection is law_id=0); the old HTML source and parsing script have been deleted.
pub const CONSTITUTION_SCALE: &[u8] = include_bytes!("constitution.scale");

/// 国家立法院机构码(立法权最高机构,宪法 houses[0])。 / The institutional code of the National Legislative Yuan (the highest legislative body, constitutional houses[0]).
pub const NATIONAL_LEGISLATURE_CODE: genesis::cid::code::InstitutionCode = *b"NLG\0";

/// 不可修改条款 manifest 的最大容量(清单现 8 条,留余量)。 / The maximum capacity of the clause manifest cannot be modified (the list is now 8, leaving the margin).
pub const MAX_IMMUTABLE_ARTICLES: u32 = 32;

#[frame_support::pallet]
pub mod pallet {
    // FRAME 宏在本模块层生成 Call 分发代码,其参数数由 extrinsic 载荷决定; / The FRAME macro generates a Call distribution code at this module layer, and the number of parameters is determined by the extrinsic load;
    // per-fn 与 call 块级 allow 都够不到那段生成代码,故放宽范围收敛到本 pallet 模块, / Both per-fn and call block-level allow can't reach the generated code, so the range of relaxation converges to this pallet module.
    // 不扩到整个 crate —— 模块外的辅助函数参数过多仍会被 lint 抓出。 / Do not expand to the whole crate - too many auxiliary function parameters outside the module will still be caught by lint.
    #![allow(clippy::too_many_arguments)]
    use super::*;
    use crate::weights::WeightInfo;
    use entitybase::{
        BusinessActionId, InstitutionCidQuery, InstitutionRoleAuthorizationQuery,
        RolePermissionOperation, RoleSubject,
    };
    use frame_support::pallet_prelude::*;
    use frame_support::traits::Time;
    use frame_system::pallet_prelude::*;
    use legislatevote::{
        types::RepresentativeBody, LegislationProcedureConfig, LegislateVoteEngine,
        RepresentativeBodies, RepresentativeRoute,
    };
    use genesis::cid::country::{country_lf::COUNTRY_LF, country_sf::COUNTRY_SF};
    use genesis::cid::code::InstitutionCode;
    use genesis::constitution::{self, AmendmentScope, CONSTITUTION_CORE_CHAPTER_INDEX};
    use genesis::core_const::IMMUTABLE_CONSTITUTION_ARTICLES;
    use genesis::genesis::GENESIS_LAW_VERSION_LABELS;
    use sp_runtime::sp_std::{collections::btree_set::BTreeSet, vec::Vec};
    use sp_runtime::DispatchError;
    use voteengine::{ProposalExecutionOutcome, VotePlanOf, VotingEngineKind};

    // 受 Config 常量约束的有界字符串别名。 / A bounded string alias constrained by the Config constant.
    pub type TitleOf<T> = BoundedVec<u8, <T as Config>::MaxTitleLen>;
    pub type TextOf<T> = BoundedVec<u8, <T as Config>::MaxTextLen>;

    /// 院序列只保存机构 CID；机构码由 CID 解析，账户不得充当立法机构身份。 / The institution sequence only saves the institutional CID; the institutional code is parsed by the CID, and the account shall not act as the status of the legislative body.
    /// 单院(市立法会)= 1 项;两院(国家/省立法院)= `[众议会, 参议会]`;教委会模式 = `[教委会, 参议会]`。 / Single House (Municipal Legislative Council) = 1; Two Houses (National/Provincial Legislative Court) = `[House of Representatives, Senate]`; Education Committee Model = `[Eaching Committee, Senate]`.
    pub type Houses = BoundedVec<
        voteengine::types::CidNumber,
        ConstU32<{ legislatevote::MAX_REPRESENTATIVE_BODIES }>,
    >;

    /// 法律内容统一结构:章 > 节 > 条 > 款(立法与宪法协议)。 / Unified structure of legal content: Chapter > Section > Article > Paragraph (Legislation and Constitutional Agreement).
    /// 章/节/条做目录,条款做正文;所有法律统一此结构(章/节/条必有,款可空)。 / Chapters/sections/articles are the contents, and clauses are the text; all laws unify this structure (chapters/sections/articles must be available, and the paragraphs can be empty).
    /// 宪法双语(`_en` 全填),其他法律单语(`_en` 为 None)。 / Constitutional bilingual (`_en` full), other legal single language (`_en` is None).
    /// 条文款(第 N 款,正文)。 / Article (Article N, Text).
    #[derive(
        Encode,
        Decode,
        DecodeWithMemTracking,
        CloneNoBound,
        PartialEqNoBound,
        EqNoBound,
        DebugNoBound,
        TypeInfo,
        MaxEncodedLen,
    )]
    #[scale_info(skip_type_params(T))]
    pub struct Clause<T: Config> {
        /// 款序号(数字) / Item serial number (number)
        pub number: u32,
        /// 款正文(中文) / Text (Chinese)
        pub text: TextOf<T>,
        /// 款正文(英文;宪法填,普通法律 None) / The text of the paragraph (English; fill in the Constitution, Ordinary Law None)
        pub text_en: Option<TextOf<T>>,
    }

    /// 法律条文(第 N 条,目录叶 + 正文)。宪法的 `number` 在全文中全局唯一。 / Legal provisions (Article N, table of contents + text). The "number" of the Constitution is the only one in the whole text.
    #[derive(
        Encode,
        Decode,
        DecodeWithMemTracking,
        CloneNoBound,
        PartialEqNoBound,
        EqNoBound,
        DebugNoBound,
        TypeInfo,
        MaxEncodedLen,
    )]
    #[scale_info(skip_type_params(T))]
    pub struct Article<T: Config> {
        /// 条序号(数字；宪法内全局唯一),如第一条 → 1 / Article serial number (number; the only one in the whole constitution), such as Article 1 → 1
        pub number: u32,
        /// 条标题(中文,如「第一条」) / Title (Chinese, such as "Article 1))
        pub title: TitleOf<T>,
        /// 条标题(英文) / Title (English)
        pub title_en: Option<TitleOf<T>>,
        /// 条正文(中文,必填;无款的条放此,有款的条作总述) / The text of the article (Chinese, required; the article without money is here, and the article with money is a general description)
        pub body: TextOf<T>,
        /// 条正文(英文) / The text of the article (English)
        pub body_en: Option<TextOf<T>>,
        /// 条下属各款(可空,不是每条都有款) / Each paragraph under the article (can be empty, not every article has a paragraph)
        pub clauses: BoundedVec<Clause<T>, <T as Config>::MaxClausesPerArticle>,
    }

    /// 法律节(第 N 节,目录)。 / Law Festival (Section N, Table of Contents).
    #[derive(
        Encode,
        Decode,
        DecodeWithMemTracking,
        CloneNoBound,
        PartialEqNoBound,
        EqNoBound,
        DebugNoBound,
        TypeInfo,
        MaxEncodedLen,
    )]
    #[scale_info(skip_type_params(T))]
    pub struct Section<T: Config> {
        /// 节序号(数字；宪法内同一章唯一，不同章允许复用) / Section serial number (number; the same chapter is unique in the Constitution, and reuse is allowed in different chapters)
        pub number: u32,
        /// 节标题(中文) / Section title (Chinese)
        pub title: TitleOf<T>,
        /// 节标题(英文) / Section title (English)
        pub title_en: Option<TitleOf<T>>,
        /// 节下属各条 / All articles under the section
        pub articles: BoundedVec<Article<T>, <T as Config>::MaxArticlesPerSection>,
    }

    /// 法律章(第 N 章,目录)。 / Legal Chapter (Chapter N, Table of Contents).
    #[derive(
        Encode,
        Decode,
        DecodeWithMemTracking,
        CloneNoBound,
        PartialEqNoBound,
        EqNoBound,
        DebugNoBound,
        TypeInfo,
        MaxEncodedLen,
    )]
    #[scale_info(skip_type_params(T))]
    pub struct Chapter<T: Config> {
        /// 章序号(数字；宪法内全局唯一) / Chapter serial number (number; the only one in the constitution)
        pub number: u32,
        /// 章标题(中文) / Chapter title (Chinese)
        pub title: TitleOf<T>,
        /// 章标题(英文) / Chapter title (English)
        pub title_en: Option<TitleOf<T>>,
        /// 章下属各节 / Chapter subordinate sections
        pub sections: BoundedVec<Section<T>, <T as Config>::MaxSectionsPerChapter>,
    }

    /// 法律全文章节别名:章 > 节 > 条 > 款。 / The full text of the law is also known as: Chapter > Section > Article > Section.
    pub type ChaptersOf<T> = BoundedVec<Chapter<T>, <T as Config>::MaxChaptersPerLaw>;

    /// 法律主体记录(状态 + 版本指针 + 归属立法机构)。 / Records of legal subjects (status + version pointer + belonging to the legislature).
    #[derive(
        Encode, Decode, DecodeWithMemTracking, Clone, PartialEq, Eq, Debug, TypeInfo, MaxEncodedLen,
    )]
    pub struct Law {
        pub law_id: u64,
        pub tier: Tier,
        /// 原两字母省码与省内市号；宪法/全国四零字节保持冻结布局。 / The original two-letter provincial code and provincial city code; the constitution/national 40-bytes maintain a frozen layout.
        pub region: LawRegion,
        /// 法律归属机构序列；创世宪法固定归属国家立法院，不等于修宪发起院。 / The legal belongs to the institutional sequence; the Genesis Constitution is fixed attribution to the National Legislative Yuan, which is not equivalent to the Constitutional Amendment Initiator.
        /// 普通法律保留原院序列；实际发起机构和表决路由另按既有规则校验。 / Ordinary law retains the original court sequence; the actual initiator and voting route are verified according to the existing rules.
        pub houses: Houses,
        /// 当前真正生效的版本。新法通过但未到生效时间时为 None。 / The current version that is really effective. When the new law is passed but it does not take effect, it is None.
        pub effective_version: Option<u32>,
        /// 已写入链上的最新版本。 / The latest version has been written on the chain.
        pub latest_version: u32,
        /// 已通过但未到生效时间的版本。同一法律同一时间只允许一个待生效版本。 / The version that has been approved but has not reached the effective time. Only one version to take effect is allowed at the same time in the same law.
        pub pending_version: Option<u32>,
        pub status: LawStatus,
    }

    /// 法律单版本(整部全文快照)。 / Legal list version (full-text snapshot).
    #[derive(
        Encode,
        Decode,
        DecodeWithMemTracking,
        CloneNoBound,
        PartialEqNoBound,
        EqNoBound,
        DebugNoBound,
        TypeInfo,
        MaxEncodedLen,
    )]
    #[scale_info(skip_type_params(T))]
    pub struct LawVersion<T: Config> {
        pub law_id: u64,
        pub version: u32,
        pub title: TitleOf<T>,
        pub title_en: Option<TitleOf<T>>,
        /// 法律全文:章 > 节 > 条 > 款 / Full text of the law: Chapter > Section > Article > Paragraph
        pub chapters: ChaptersOf<T>,
        /// blake2_256(规范化 SCALE 全文),完整性 + 公投/签名绑定 / blake2_256 (standardized SCALE full text), integrity + referendum/signature binding
        pub content_hash: [u8; 32],
        pub vote_type: VoteType,
        pub proposal_id: u128,
        /// 发布时间戳(毫秒)。投票通过写入版本时记录链上时间。 / Release time stamp (mliseconds). Record the time on the chain when voting passes and writing to the version.
        pub published_at: u64,
        /// 生效时间戳(毫秒)。未到时间的新版本进入待生效队列。 / Effective time stamp (miseconds). The new version that has not arrived will enter the pending queue.
        pub effective_at: u64,
    }

    /// 法律版本展示标签。版本号仍以 `LawVersion.version` 为排序真源;本表只承载特定版本的语义名称。 / The legal version displays the label. The version number is still ranked with `LawVersion.version`; this table only carries the semantic name of a specific version.
    #[derive(
        Encode,
        Decode,
        DecodeWithMemTracking,
        CloneNoBound,
        PartialEqNoBound,
        EqNoBound,
        DebugNoBound,
        TypeInfo,
        MaxEncodedLen,
    )]
    #[scale_info(skip_type_params(T))]
    pub struct LawVersionLabel<T: Config> {
        pub title: TitleOf<T>,
        pub title_en: Option<TitleOf<T>>,
    }

    /// 提案摘要:序列化后(带 MODULE_TAG 前缀)存入 voteengine `ProposalData`; / Proposal Summary: After serialization (with MODULE_TAG prefix), deposit it in voteengine `ProposalData`;
    /// 法律全文条文单独写入 `ProposalObject`,通过回调读回组装新版本。 / The full text of the law is written separately into `ProposalObject`, and the new version is assembled by callback.
    #[derive(
        Encode,
        Decode,
        DecodeWithMemTracking,
        CloneNoBound,
        PartialEqNoBound,
        EqNoBound,
        DebugNoBound,
        TypeInfo,
        MaxEncodedLen,
    )]
    #[scale_info(skip_type_params(T))]
    pub struct LawProposalSummary<T: Config> {
        pub action: LawAction,
        /// Enact 时为 0(执行时分配);Amend/Repeal 为目标 law_id / Enact is 0 (assigned at runtime); Amend/Repeal is the target law_id
        pub law_id: u64,
        pub tier: Tier,
        pub region: LawRegion,
        /// 原法律院序列；实际发起机构单独保存在 actor_cid_number。 / The original court sequence; the actual initiating institution is stored separately in actor_cid_number.
        pub houses: Houses,
        /// 实际发起机构。与表决院分离，市教育案等场景不一定等于 houses[0]。 / The actual initiator. Separated from the voting house, the city education plan and other scenes are not necessarily equal to houses [0].
        pub actor_cid_number: voteengine::types::CidNumber,
        /// 发起账户在发起机构内实际任职的岗位码；管理员身份本身不产生权限。 / The position code of the initiating account that actually serves in the initiating institution; the administrator status itself does not generate authority.
        pub proposer_role_code: voteengine::types::RoleCode,
        /// 行政签署机构。 / Administrative signatory.
        pub executive_cid_number: voteengine::types::CidNumber,
        /// 两院级三人会签归口立法机构；市级单院必须为空。 / Three people at the level of the two houses will sign the legislature; a single court at the municipal level must be empty.
        pub legislature_cid_number: Option<voteengine::types::CidNumber>,
        pub vote_type: VoteType,
        pub title: TitleOf<T>,
        pub title_en: Option<TitleOf<T>>,
        pub content_hash: [u8; 32],
        pub effective_at: u64,
    }

    #[pallet::config]
    pub trait Config:
        frame_system::Config + voteengine::Config + pallet_timestamp::Config<Moment = u64>
    {
        #[allow(deprecated)]
        type RuntimeEvent: From<Event<Self>> + IsType<<Self as frame_system::Config>::RuntimeEvent>;

        /// 立法投票引擎(runtime 装配为 `LegislateVote`),业务壳通过它创建立法投票提案。 / The legislative voting engine (runtime assembly is `LegislateVote`), and the business shell creates legislative voting proposals through it.
        type LegislateVoteEngine: LegislateVoteEngine<Self::AccountId>;

        /// 机构存在性只按 CID 查询，不允许通过某个账户反推机构身份。 / The existence of the institution can only be queried by CID, and it is not allowed to reverse the identity of the institution through an account.
        type InstitutionCidQuery: entitybase::InstitutionCidQuery<voteengine::types::CidNumber>;

        /// 机构岗位权限、有效任职与 CID 顶层能力的统一查询入口。 / Unified query entrance for institutional position authority, effective position and CID top-level ability.
        type InstitutionRoleAuthorization: InstitutionRoleAuthorizationQuery<Self::AccountId>;

        #[pallet::constant]
        type MaxTitleLen: Get<u32>;
        /// 条/款正文最大字节(body 与 clause text 共用)。 / The maximum byte of the body of the clause (body is shared with clause text).
        #[pallet::constant]
        type MaxTextLen: Get<u32>;
        #[pallet::constant]
        type MaxClausesPerArticle: Get<u32>;
        #[pallet::constant]
        type MaxArticlesPerSection: Get<u32>;
        #[pallet::constant]
        type MaxSectionsPerChapter: Get<u32>;
        #[pallet::constant]
        type MaxChaptersPerLaw: Get<u32>;
        #[pallet::constant]
        type MaxPendingActivations: Get<u32>;

        /// 待生效队列的单块独立权重预算。 / The independent weight budget of the single block of the queue to take effect.
        type ActivationWeightBudget: Get<Weight>;
        type WeightInfo: crate::weights::WeightInfo;
    }

    #[pallet::pallet]
    pub struct Pallet<T>(_);

    /// 不可修改条款 manifest(立法与宪法协议,L3 创世锚)。 / The clause manifest cannot be modified (Legislative and Constitutional Agreement, L3 Genesis Anchor).
    /// `article_numbers` 与 `article_hashes` 平行:条号 + 该条规范 SCALE 的 blake2_256 摘要。 / `article_numbers` is parallel to `article_hashes`: bar number + the blake2_256 summary of the specification SCALE.
    /// 仅 `genesis_build` 写入,创世后永不可变;节点启动据此与二进制清单/创世条文交叉校验。 / Only `genesis_build` is written, and it will never change after creation; node startup is cross-checked with the binary list/genesis article accordingly.
    #[derive(Clone, PartialEq, Eq, Encode, Decode, MaxEncodedLen, TypeInfo, Debug)]
    pub struct ImmutableManifest {
        pub article_numbers: BoundedVec<u32, ConstU32<{ MAX_IMMUTABLE_ARTICLES }>>,
        pub article_hashes: BoundedVec<[u8; 32], ConstU32<{ MAX_IMMUTABLE_ARTICLES }>>,
    }

    /// 法律自增 ID。 / Legal self-increase ID.
    #[pallet::storage]
    pub type NextLawId<T> = StorageValue<_, u64, ValueQuery>;

    /// 法律主表:law_id → Law。 / Legal main table: law_id → Law.
    #[pallet::storage]
    pub type Laws<T: Config> = StorageMap<_, Blake2_128Concat, u64, Law, OptionQuery>;

    /// 法律全版本历史:(law_id, version) → LawVersion。 / Law full version history: (law_id, version) → LawVersion.
    #[pallet::storage]
    pub type LawVersions<T: Config> = StorageDoubleMap<
        _,
        Blake2_128Concat,
        u64,
        Blake2_128Concat,
        u32,
        LawVersion<T>,
        OptionQuery,
    >;

    /// 法律版本语义标签:(law_id, version) → 标签。无标签时展示层继续显示 `v{version}`。 / Legal version semantic label: (law_id, version) → label. When there is no label, the display layer continues to display `v{version}`.
    #[pallet::storage]
    pub type LawVersionLabels<T: Config> = StorageDoubleMap<
        _,
        Blake2_128Concat,
        u64,
        Blake2_128Concat,
        u32,
        LawVersionLabel<T>,
        OptionQuery,
    >;

    /// 列表索引:(tier, region) → [law_id]，不设每范围法律总量上限。 / List index: (tier, region) → [law_id], there is no upper limit on the total amount of laws for each range.
    /// 前缀、哈希及列表编码保持；宪法地域键仍为原四零字节。 / The prefix, hash and list code are maintained; the constitutional region key is still the original 40 bytes.
    #[pallet::storage]
    #[pallet::unbounded]
    pub type LawsByScope<T: Config> = StorageDoubleMap<
        _,
        Blake2_128Concat,
        Tier,
        Blake2_128Concat,
        LawRegion,
        Vec<u64>,
        ValueQuery,
    >;

    /// 待生效版本队列。每个区块用链上时间戳扫描,到时间即翻为 Effective。 / Version queue to take effect. Each block is scanned with a time stamp on the chain, and it will be turned into Effective when the time comes.
    #[pallet::storage]
    pub type PendingActivations<T: Config> = StorageValue<
        _,
        BoundedVec<(u64, u32, u64), <T as Config>::MaxPendingActivations>,
        ValueQuery,
    >;

    /// 不可修改条款 manifest(创世冻结,无 setter,见 [`ImmutableManifest`])。 / Non-modification clause manifest (creation freeze, no setter, see [`ImmutableManifest`]).
    #[pallet::storage]
    pub type ConstitutionImmutableManifest<T: Config> =
        StorageValue<_, ImmutableManifest, OptionQuery>;

    /// 核心修宪(第一章总则核心条款,走特别案)的**永久公投凭据**:`version → (eligible, yes, no)`。 / **Permanent referendum credentials** of the core constitutional amendment (Chapter I General Provisions, go to the special case) **:`version → (eligible, yes, no)`.
    /// 宪法(law_id=0)专用;`write_law_version` 对核心章改动版本写入(需过公投口径 / Dedicated to the Constitution (law_id=0); `write_law_version` to write the modified version of the core chapter (need to pass the referendum caliber
    /// `genesis::constitution::referendum_passed`),供节点守卫逐块背书(第十九条,立法与宪法协议)。 / `genesis::constitution::referendum_passed`), for node guards to endorse by piece (Article 19, Legislation and Constitutional Agreement).
    /// 永久保留(voteengine 90 天清理不涉及本表),故节点可对生效/待生效版本随时校验。 / Permanent retention (voteengine 90-day cleaning does not involve this table), so the node can check the effective/to-effective version at any time.
    #[pallet::storage]
    pub type ConstitutionAmendmentProof<T: Config> =
        StorageMap<_, Blake2_128Concat, u32, (u64, u64, u64), OptionQuery>;

    /// 修宪的**永久护宪终审凭据**:`version → 护宪大法官赞成票数`。 / The constitutional amendment's **permanent constitutional protection final trial credentials**:`version → the number of votes in favor of the constitutional protection judge`.
    /// **所有** tier=宪法 的 Amend 版本(含一般章重要案)写入(需过 4/7 口径 / **All** tier=Amend version of the Constitution (including important cases of the general chapter) is written in (requires to pass 4/7 caliber
    /// `genesis::constitution::guard_review_passed`),供节点守卫逐块背书(第21条,立法与宪法协议)。 / `genesis::constitution::guard_review_passed`), for node guard endorsement piece by piece (Article 21, Legislative and Constitutional Agreement).
    /// 永久保留(voteengine 90 天清理不涉及本表)。 / Permanent retention (voteengine 90-day cleaning does not involve this table).
    #[pallet::storage]
    pub type ConstitutionGuardVoteProof<T: Config> =
        StorageMap<_, Blake2_128Concat, u32, u32, OptionQuery>;

    /// 创世配置:注入内置公民宪法作为 `tier=宪法`、`law_id=0` 的链上法律(宪法唯一真源)。 / Creation configuration: inject the built-in citizen constitution as a chain law of `tier=constitution` and `law_id=0` (the only true source of the constitution).
    #[pallet::genesis_config]
    pub struct GenesisConfig<T: Config> {
        /// 宪法归属立法机构院序列(默认 [国家立法院]);为空则不注入宪法。 / The constitution belongs to the order of the legislature (default [National Legislative Yuan]); if it is empty, the constitution will not be injected.
        pub constitution_houses: Houses,
        pub _phantom: core::marker::PhantomData<T>,
    }

    impl<T: Config> Default for GenesisConfig<T> {
        fn default() -> Self {
            let nlg_cid_number = COUNTRY_LF[0]
                .cid_number
                .as_bytes()
                .to_vec()
                .try_into()
                .expect("国家立法院 CID 必须满足协议长度");
            let constitution_houses =
                BoundedVec::try_from(sp_runtime::sp_std::vec![nlg_cid_number,])
                    .expect("constitution houses within bound");
            Self {
                constitution_houses,
                _phantom: Default::default(),
            }
        }
    }

    #[pallet::genesis_build]
    impl<T: Config> BuildGenesisConfig for GenesisConfig<T> {
        fn build(&self) {
            if self.constitution_houses.is_empty() {
                return;
            }
            let chapters = ChaptersOf::<T>::decode(&mut &CONSTITUTION_SCALE[..])
                .expect("内置 constitution.scale 必须解码为 ChaptersOf");
            Pallet::<T>::ensure_unique_constitution_numbers(&chapters)
                .expect("内置 constitution.scale 的章号、同章节号、条号必须唯一");

            // L3 创世锚:逐条断言不可修改条款存在(缺即 panic,烤不出非法创世), / L3 Genesis Anchor: One by one, assertions that cannot be modified, the existence of clauses (lack is panic, can't bake illegal creation),
            // 并把条号 + 内容摘要冻结进链上 manifest,供节点启动期交叉校验(立法与宪法协议)。 / And freeze the bar number + content summary into the manifest on the chain for cross-checking during the node start-up period (legislation and constitutional agreement).
            let mut article_numbers =
                BoundedVec::<u32, ConstU32<{ MAX_IMMUTABLE_ARTICLES }>>::new();
            let mut article_hashes =
                BoundedVec::<[u8; 32], ConstU32<{ MAX_IMMUTABLE_ARTICLES }>>::new();
            for &n in IMMUTABLE_CONSTITUTION_ARTICLES.iter() {
                let article = Pallet::<T>::find_article(&chapters, n)
                    .unwrap_or_else(|| panic!("不可修改条款第 {n} 条必须存在于创世宪法"));
                article_numbers
                    .try_push(n)
                    .expect("MAX_IMMUTABLE_ARTICLES 必须 >= 不可修改条款数");
                article_hashes
                    .try_push(sp_io::hashing::blake2_256(&article.encode()))
                    .expect("MAX_IMMUTABLE_ARTICLES 必须 >= 不可修改条款数");
            }
            ConstitutionImmutableManifest::<T>::put(ImmutableManifest {
                article_numbers,
                article_hashes,
            });

            let title = BoundedVec::try_from("公民宪法".as_bytes().to_vec())
                .expect("constitution title within bound");
            let title_en = BoundedVec::try_from("Citizen Constitution".as_bytes().to_vec())
                .expect("constitution title_en within bound");
            let now = 0u64;
            let law_id = NextLawId::<T>::mutate(|n| {
                let id = *n;
                *n = n.saturating_add(1);
                id
            });
            let version = 1u32;
            let lv = LawVersion::<T> {
                law_id,
                version,
                title,
                title_en: Some(title_en),
                content_hash: Pallet::<T>::hash_chapters(&chapters),
                chapters,
                vote_type: VoteType::Special,
                proposal_id: 0,
                published_at: now,
                effective_at: now,
            };
            LawVersions::<T>::insert(law_id, version, lv);
            for label in GENESIS_LAW_VERSION_LABELS.iter() {
                assert_eq!(
                    label.law_id, law_id,
                    "创世法律版本标签 law_id 必须匹配创世宪法"
                );
                assert_eq!(
                    label.version, version,
                    "创世法律版本标签 version 必须匹配创世宪法"
                );
                let label_title: TitleOf<T> = BoundedVec::try_from(label.title.as_bytes().to_vec())
                    .expect("genesis law version label title within bound");
                let label_title_en: TitleOf<T> =
                    BoundedVec::try_from(label.title_en.as_bytes().to_vec())
                        .expect("genesis law version label title_en within bound");
                LawVersionLabels::<T>::insert(
                    label.law_id,
                    label.version,
                    LawVersionLabel::<T> {
                        title: label_title,
                        title_en: Some(label_title_en),
                    },
                );
            }
            let law = Law {
                law_id,
                tier: Tier::Constitution,
                region: LawRegion::NATIONAL,
                houses: self.constitution_houses.clone(),
                effective_version: Some(version),
                latest_version: version,
                pending_version: None,
                status: LawStatus::Effective,
            };
            Laws::<T>::insert(law_id, law);
            LawsByScope::<T>::append(Tier::Constitution, LawRegion::NATIONAL, law_id);
        }
    }

    #[pallet::event]
    #[pallet::generate_deposit(pub(super) fn deposit_event)]
    pub enum Event<T: Config> {
        /// 立法/修法/废法提案已创建并进入投票。 / The proposal for legislation/law revision/repeal has been created and entered into voting.
        LawProposalCreated {
            proposal_id: u128,
            action: LawAction,
            law_id: Option<u64>,
            proposer_account_id: T::AccountId,
        },
        /// 提案被否决。 / The proposal was rejected.
        LawProposalRejected { proposal_id: u128 },
        /// 新法已立(待生效)。 / The new law has been established (to take effect).
        LawEnacted { law_id: u64, version: u32 },
        /// 法律已修订(新版本待生效)。 / The law has been revised (the new version will take effect).
        LawAmended { law_id: u64, version: u32 },
        /// 法律已废止。 / The law has been abolished.
        LawRepealed { law_id: u64 },
        /// 法律版本已生效。 / The legal version has taken effect.
        LawEffective { law_id: u64, version: u32 },
    }

    #[pallet::error]
    pub enum Error<T> {
        /// 标题为空 / The title is empty
        EmptyTitle,
        /// 法律全文(章节)为空 / The full text (chapter) of the law is empty
        EmptyChapters,
        /// 院序列为空 / The sequence of the hospital is empty.
        EmptyHouses,
        /// 发起人不是该立法机构的现任议员/委员(admins) / The initiator is not the current member/admins of the legislature.
        NotLegislator,
        /// 表决、签署或护宪阶段没有唯一合法岗位权限主体。 / There is no only legal subject in the voting, signing or constitutional protection stage.
        InvalidLegislationRole,
        /// 提案机构/表决类型/院结构/签署机构不符合宪法路由(第45/46/75/79/100/106条) / Proposal Body/Volting Type/House Structure/Signatory Unconstitutional Routing (Article 45/46/75/79/100/106)
        RoutingMismatch,
        /// 宪法修改的表决类型不合法(只能特别案或重要案) / The voting type of constitutional amendment is illegal (only special cases or important cases)
        InvalidVoteTypeForConstitution,
        /// 同一宪法版本中出现重复章号。 / There are duplicate chapters in the same version of the Constitution.
        DuplicateChapterNumber,
        /// 同一章中出现重复节号；不同章允许使用相同节号。 / There are duplicate section numbers in the same chapter; the same section number is allowed in different chapters.
        DuplicateSectionNumber,
        /// 同一宪法版本中出现重复条号。 / There are duplicate bars in the same constitutional version.
        DuplicateArticleNumber,
        /// 命中宪法不可修改条款(第 1/2/3/17/19/24/34/42 条) / Unammodable provisions of the Constitution (Article 1/2/3/17/19/24/34/42)
        ImmutableArticleViolation,
        /// 修改第一章总则核心条款必须走特别案表决(宪法第十九条) / The revision of the core provisions of the General Provisions of Chapter I must be voted on in a special case (Article 19 of the Constitution)
        CoreClauseRequiresSpecial,
        /// 修改第一章以外的一般条款必须走重要案表决(宪法第十九条) / Amendments to general provisions other than Chapter 1 must be voted on in important cases (Article 19 of the Constitution)
        GeneralClauseRequiresMajor,
        /// 修宪提案未改动任何条文(空提案) / The constitutional amendment proposal has not changed any provisions (empty proposal)
        EmptyAmendment,
        /// 核心修宪写入时取不到该提案的强制公投结果(第十九条:核心章改动须经公投) / The result of the compulsory referendum of the proposal cannot be retrieved when the core constitutional amendment is written (Article 19: The change of the core chapter must go through a referendum)
        ReferendumProofMissing,
        /// 核心修宪的公投未达通过口径(≥70% 参与 + ≥70% 赞成) / The core referendum on constitutional amendment has not reached the caliber of approval (≥70% participation + ≥70% approval)
        ReferendumNotPassed,
        /// 修宪写入时取不到该提案的护宪大法官终审结果(第21条:一切修宪须经护宪终审) / The final judgment result of the constitutional protection judge who could not get the proposal when the constitutional amendment was written (Article 21: All constitutional amendments shall be finalised by the constitutional protection)
        GuardReviewProofMissing,
        /// 修宪的护宪大法官终审未达通过口径(4 名及以上赞成) / The constitutional justice of the constitutional amendment failed to pass the final judgment (4 or more in favor)
        GuardReviewNotPassed,
        /// 宪法不可整体废止 / The Constitution cannot be abolished as a whole.
        CannotRepealConstitution,
        /// 宪法唯一真源 = 创世 law_id=0,不可经立法入口新立第二部宪法 / The only true source of the constitution = creation law_id=0, and the second constitution cannot be established through legislation.
        CannotEnactConstitution,
        /// 该法律已有未生效(Pending)修订,生效前不得再次提交修订 / The law has been revised pending, and it shall not be submitted for revision again before it takes effect.
        AmendmentAlreadyPending,
        /// 法律不存在 / The law does not exist.
        LawNotFound,
        /// 法律版本不存在 / The legal version does not exist.
        LawVersionNotFound,
        /// 法律已废止,不能再修改 / The law has been abolished and cannot be amended.
        LawAlreadyRepealed,
        /// 立法投票引擎建提案失败 / The proposal to build the legislative voting engine failed
        VoteEngineCreateFailed,
        /// voteengine 提案载荷缺失或解码失败 / VoteEngine proposal load is missing or decoding failure
        ProposalPayloadInvalid,
        /// 待生效版本队列超上限 / The queue of the version to be effective exceeds the upper limit.
        // 保留原错误编码；已删除的法律数量限制不导致其余错误重新编号。 / Keep the original error code; the deleted legal quantity limit will not lead to the renumbering of the remaining errors.
        #[codec(index = 27)]
        TooManyActivations,
    }

    #[pallet::hooks]
    impl<T: Config> Hooks<BlockNumberFor<T>> for Pallet<T> {
        /// 用链上时间戳扫描待生效队列,到时间后自动切换生效版本。 / Scan the queue to take effect with the time stamp on the chain, and automatically switch the effective version after the time.
        fn on_initialize(_now: BlockNumberFor<T>) -> Weight {
            let now_ms = Self::now_ms();
            let pending = PendingActivations::<T>::get();
            let mut used = <T as Config>::WeightInfo::on_initialize_base();
            if pending.is_empty() {
                return used;
            }
            let per = <T as Config>::WeightInfo::process_activation()
                .max(<T as Config>::WeightInfo::retain_activation());
            let budget = T::ActivationWeightBudget::get();
            let mut rest = sp_runtime::sp_std::vec::Vec::new();
            let mut retained = sp_runtime::sp_std::vec::Vec::new();
            let mut processed = 0usize;
            for (law_id, version, effective_at) in pending.into_iter() {
                if used.saturating_add(per).any_gt(budget) {
                    rest.push((law_id, version, effective_at));
                    continue;
                }
                used = used.saturating_add(per);
                processed += 1;
                if !Self::activate_version_if_due(law_id, version, effective_at, now_ms) {
                    retained.push((law_id, version, effective_at));
                }
            }
            // 未处理项优先，下轮再看已检查但未到期项，避免队首未来日期阻塞后方到期记录。 / Unprocessed items will be given priority, and the items that have been checked but not expired will be checked in the next round, so as to avoid the future date of the team head blocking the back expiration record.
            if processed > 0 {
                rest.extend(retained);
                let rest: BoundedVec<_, T::MaxPendingActivations> =
                    rest.try_into().expect("队列只保留原有项");
                PendingActivations::<T>::put(rest);
            }
            used
        }
    }

    #[pallet::call]
    impl<T: Config> Pallet<T> {
        /// 立法(新法):立法机构议员/委员发起,走立法投票。 / Legislation (new law): Initiated by members/members of the legislature, go through the legislative vote.
        #[pallet::call_index(0)]
        #[pallet::weight(<T as Config>::WeightInfo::propose_enact_law().max(<T as Config>::WeightInfo::enact_text()).saturating_add(Weight::from_parts(0, chapters.encoded_size() as u64)).saturating_add(voteengine::Pallet::<T>::proposal_publication_weight()))]
        pub fn propose_enact_law(
            origin: OriginFor<T>,
            tier: Tier,
            region: LawRegion,
            houses: Houses,
            actor_cid_number: voteengine::types::CidNumber,
            proposer_role_code: voteengine::types::RoleCode,
            executive_cid_number: voteengine::types::CidNumber,
            legislature_cid_number: Option<voteengine::types::CidNumber>,
            vote_type: VoteType,
            title: TitleOf<T>,
            title_en: Option<TitleOf<T>>,
            chapters: ChaptersOf<T>,
            effective_at: u64,
        ) -> DispatchResult {
            let who = ensure_signed(origin)?;
            // 宪法唯一真源 = 创世注入的 law_id=0,立法入口永不能新立第二部宪法(立法与宪法协议)。 / The only true source of the constitution = the law_id injected by the creation = 0, and the legislative entrance can never create a new second constitution (legislation and constitutional agreement).
            ensure!(
                tier != Tier::Constitution,
                Error::<T>::CannotEnactConstitution
            );
            ensure!(!title.is_empty(), Error::<T>::EmptyTitle);
            ensure!(!chapters.is_empty(), Error::<T>::EmptyChapters);
            Self::ensure_legislator(
                &actor_cid_number,
                &proposer_role_code,
                &who,
                entitybase::business_action::ACTION_ENACT_LAW,
            )?;
            Self::ensure_tier_vote_type(tier, vote_type)?;
            Self::ensure_routing(
                tier,
                region,
                &actor_cid_number,
                &houses,
                &executive_cid_number,
                vote_type,
                &legislature_cid_number,
            )?;

            let summary = LawProposalSummary::<T> {
                action: LawAction::Enact,
                law_id: 0,
                tier,
                region,
                houses: houses.clone(),
                actor_cid_number,
                proposer_role_code,
                executive_cid_number,
                legislature_cid_number,
                vote_type,
                title,
                title_en,
                content_hash: Self::hash_chapters(&chapters),
                effective_at,
            };
            let proposal_id =
                Self::dispatch_to_engine(&who, &houses, vote_type, &summary, &chapters)?;
            Self::deposit_event(Event::<T>::LawProposalCreated {
                proposal_id,
                action: LawAction::Enact,
                law_id: None,
                proposer_account_id: who,
            });
            Ok(())
        }

        /// 修法:针对既有法律提交新版本(整部全文快照),走立法投票。 / Law revision: Submit a new version of the existing law (full text snapshot) and vote on the legislation.
        #[pallet::call_index(1)]
        #[pallet::weight(<T as Config>::WeightInfo::propose_amend_law().max(<T as Config>::WeightInfo::amend_text()).saturating_add(Weight::from_parts(0, chapters.encoded_size() as u64)).saturating_add(voteengine::Pallet::<T>::proposal_publication_weight()))]
        pub fn propose_amend_law(
            origin: OriginFor<T>,
            law_id: u64,
            actor_cid_number: voteengine::types::CidNumber,
            proposer_role_code: voteengine::types::RoleCode,
            executive_cid_number: voteengine::types::CidNumber,
            legislature_cid_number: Option<voteengine::types::CidNumber>,
            vote_type: VoteType,
            title: TitleOf<T>,
            title_en: Option<TitleOf<T>>,
            chapters: ChaptersOf<T>,
            effective_at: u64,
        ) -> DispatchResult {
            let who = ensure_signed(origin)?;
            ensure!(!title.is_empty(), Error::<T>::EmptyTitle);
            ensure!(!chapters.is_empty(), Error::<T>::EmptyChapters);
            let law = Laws::<T>::get(law_id).ok_or(Error::<T>::LawNotFound)?;
            ensure!(
                law.status != LawStatus::Repealed,
                Error::<T>::LawAlreadyRepealed
            );
            // 至多一个待生效版本:有未生效版本时不得再修,避免新版本互相覆盖。 / At most one version to take effect: If there is a version that has not taken effect, it shall not be repaired again to avoid the new versions from overwriting each other.
            ensure!(
                law.pending_version.is_none(),
                Error::<T>::AmendmentAlreadyPending
            );
            Self::ensure_legislator(
                &actor_cid_number,
                &proposer_role_code,
                &who,
                entitybase::business_action::ACTION_AMEND_LAW,
            )?;
            Self::ensure_tier_vote_type(law.tier, vote_type)?;
            Self::ensure_routing(
                law.tier,
                law.region,
                &actor_cid_number,
                &law.houses,
                &executive_cid_number,
                vote_type,
                &legislature_cid_number,
            )?;
            if law.tier == Tier::Constitution {
                // 宪法目录身份先按章/节/条三层唯一性校验，避免后续按条号查找时 / The identity of the constitutional catalog should first be verified according to the three-layer uniqueness of chapter/section/article, so as to avoid subsequent search by article number.
                // `.find()` 或集合去重掩盖重复条文。 / `.find()` or collection to cover up duplicate articles.
                Self::ensure_unique_constitution_numbers(&chapters)?;
                let effective_version = law
                    .effective_version
                    .ok_or(Error::<T>::LawVersionNotFound)?;
                // 第十九条章→档位强制 + 不可修改条款冻结(提案入口)。 / Article 19 → Forced Gear + Unmodified Clause Freeze (Proposal Entrance).
                Self::ensure_constitution_amend_ok(
                    law_id,
                    effective_version,
                    vote_type,
                    &chapters,
                )?;
            }

            let summary = LawProposalSummary::<T> {
                action: LawAction::Amend,
                law_id,
                tier: law.tier,
                region: law.region,
                houses: law.houses.clone(),
                actor_cid_number,
                proposer_role_code,
                executive_cid_number,
                legislature_cid_number,
                vote_type,
                title,
                title_en,
                content_hash: Self::hash_chapters(&chapters),
                effective_at,
            };
            let proposal_id =
                Self::dispatch_to_engine(&who, &law.houses, vote_type, &summary, &chapters)?;
            Self::deposit_event(Event::<T>::LawProposalCreated {
                proposal_id,
                action: LawAction::Amend,
                law_id: Some(law_id),
                proposer_account_id: who,
            });
            Ok(())
        }

        /// 废法:废止既有法律,走立法投票。宪法不可整体废止。 / Abolition of the law: abolish the existing law and vote through legislation. The Constitution cannot be abolished as a whole.
        #[pallet::call_index(2)]
        #[pallet::weight(<T as Config>::WeightInfo::propose_repeal_law().saturating_add(voteengine::Pallet::<T>::proposal_publication_weight()))]
        pub fn propose_repeal_law(
            origin: OriginFor<T>,
            law_id: u64,
            actor_cid_number: voteengine::types::CidNumber,
            proposer_role_code: voteengine::types::RoleCode,
            executive_cid_number: voteengine::types::CidNumber,
            legislature_cid_number: Option<voteengine::types::CidNumber>,
            vote_type: VoteType,
        ) -> DispatchResult {
            let who = ensure_signed(origin)?;
            let law = Laws::<T>::get(law_id).ok_or(Error::<T>::LawNotFound)?;
            ensure!(
                law.status != LawStatus::Repealed,
                Error::<T>::LawAlreadyRepealed
            );
            ensure!(
                law.tier != Tier::Constitution,
                Error::<T>::CannotRepealConstitution
            );
            Self::ensure_legislator(
                &actor_cid_number,
                &proposer_role_code,
                &who,
                entitybase::business_action::ACTION_REPEAL_LAW,
            )?;
            Self::ensure_tier_vote_type(law.tier, vote_type)?;
            Self::ensure_routing(
                law.tier,
                law.region,
                &actor_cid_number,
                &law.houses,
                &executive_cid_number,
                vote_type,
                &legislature_cid_number,
            )?;

            let summary = LawProposalSummary::<T> {
                action: LawAction::Repeal,
                law_id,
                tier: law.tier,
                region: law.region,
                houses: law.houses.clone(),
                actor_cid_number,
                proposer_role_code,
                executive_cid_number,
                legislature_cid_number,
                vote_type,
                title: Default::default(),
                title_en: None,
                content_hash: [0u8; 32],
                effective_at: Default::default(),
            };
            let empty: ChaptersOf<T> = Default::default();
            let proposal_id =
                Self::dispatch_to_engine(&who, &law.houses, vote_type, &summary, &empty)?;
            Self::deposit_event(Event::<T>::LawProposalCreated {
                proposal_id,
                action: LawAction::Repeal,
                law_id: Some(law_id),
                proposer_account_id: who,
            });
            Ok(())
        }
    }

    // ──────────────── 内部 helper:校验 / 编排 / 执行器 / 查询 ──────────────── / ────────────── Internal helper: verification / arrangement / executor / query ──────────────
    impl<T: Config> Pallet<T> {
        /// 检查原定生效时间；预算不足时由待生效队列留待后续区块处理。 / Check the original effective time; when the budget is insufficient, the pending queue will be left for subsequent block processing.
        pub(crate) fn activate_version_if_due(
            law_id: u64,
            version: u32,
            effective_at: u64,
            now_ms: u64,
        ) -> bool {
            if effective_at > now_ms {
                return false;
            }
            Self::set_effective(law_id, version);
            true
        }

        /// 校验发起人是提案机构(proposer_body)的现任管理员(议员/委员)。 / The verification initiator is the current administrator (member/member) of the proposer_body.
        /// 立法与宪法协议 修订:提案方与表决院解耦——市行政区 市自治会/市教委会 委员可提案, / Legislative and Constitutional Agreement Revision: Decoupling between the proposer and the voting house - Municipal administrative district, municipal self-government association/municipal education committee members can propose,
        /// 但表决院恒为 houses[0]=市立法会,故 auth 校验对 proposer_body 而非 houses[0]。 / However, the voting house is always houses[0] = the municipal legislature, so auth checks the proposer_body instead of houses[0].
        fn ensure_legislator(
            actor_cid_number: &voteengine::types::CidNumber,
            proposer_role_code: &voteengine::types::RoleCode,
            who: &T::AccountId,
            action_code: u32,
        ) -> DispatchResult {
            let _ = Self::institution_code_for_cid(actor_cid_number)?;
            let business_action_id = BusinessActionId {
                module_tag: MODULE_TAG.to_vec(),
                action_code,
            };
            ensure!(
                T::InstitutionRoleAuthorization::is_authorized(
                    who,
                    &RoleSubject {
                        cid_number: actor_cid_number.to_vec(),
                        role_code: proposer_role_code.to_vec(),
                    },
                    &business_action_id,
                    RolePermissionOperation::Propose,
                ),
                Error::<T>::NotLegislator
            );
            Ok(())
        }

        fn institution_code_for_cid(
            cid_number: &voteengine::types::CidNumber,
        ) -> Result<InstitutionCode, DispatchError> {
            let text = core::str::from_utf8(cid_number.as_slice())
                .map_err(|_| Error::<T>::RoutingMismatch)?;
            voteengine::types::institution_code_from_cid_number(text)
                .ok_or_else(|| Error::<T>::RoutingMismatch.into())
        }

        /// 校验一项路由机构 CID 确实存在，且 CID 中的机构码符合该法律路线。 / Verify that a routing agency CID does exist, and the institution code in CID conforms to the legal route.
        /// 返回 CID 的 R5 行政区段，供省/市级整条路由做同域绑定。 / Return the R5 administrative section of CID for the whole provincial/municipal route to bind in the same domain.
        fn ensure_route_institution(
            cid_number: &voteengine::types::CidNumber,
            expected_code: InstitutionCode,
        ) -> Result<Vec<u8>, DispatchError> {
            ensure!(
                T::InstitutionCidQuery::cid_exists(cid_number),
                Error::<T>::RoutingMismatch
            );
            ensure!(
                Self::institution_code_for_cid(cid_number)? == expected_code,
                Error::<T>::RoutingMismatch
            );
            let parts =
                genesis::cid::number::parse_cid_number_parts_bytes(cid_number.as_slice())
                    .map_err(|_| Error::<T>::RoutingMismatch)?;
            ensure!(
                parts.institution == expected_code,
                Error::<T>::RoutingMismatch
            );
            Ok(parts.r5.into_bytes())
        }

        /// 校验机构属于允许的发起机构码之一，并返回行政区段。 / The verification agency is one of the allowed initiating agency codes and returns to the administrative section.
        fn ensure_route_institution_one_of(
            cid_number: &voteengine::types::CidNumber,
            expected_codes: &[InstitutionCode],
        ) -> Result<Vec<u8>, DispatchError> {
            ensure!(
                T::InstitutionCidQuery::cid_exists(cid_number),
                Error::<T>::RoutingMismatch
            );
            let actual = Self::institution_code_for_cid(cid_number)?;
            ensure!(
                expected_codes.contains(&actual),
                Error::<T>::RoutingMismatch
            );
            let parts =
                genesis::cid::number::parse_cid_number_parts_bytes(cid_number.as_slice())
                    .map_err(|_| Error::<T>::RoutingMismatch)?;
            ensure!(parts.institution == actual, Error::<T>::RoutingMismatch);
            Ok(parts.r5.into_bytes())
        }

        /// 路由校验(立法与宪法协议,宪法第45/46/75/79/100/106条)。 / Routing verification (Legislation and Constitutional Agreement, Article 45/46/75/79/100/106 of the Constitution).
        ///
        /// 调用方仍传原有字段，但链端只接受固定的层级×表决类型路由；所有机构账户 / The caller still transmits the original field, but the chain end only accepts fixed hierarchical × voting type routing; all institutional accounts
        /// 必须由 entity 真源解析为预期机构码。省、市路由还必须共享同一 CID R5， / It must be parsed from the entity true source to the expected institutional code. Provincial and municipal routes must also share the same CID R5,
        /// 防止把不同省市的院、政府或提案机构拼进同一法律案。 / Prevent the courts, governments or proposal agencies of different provinces and cities from being put into the same legal case.
        fn ensure_routing(
            tier: Tier,
            region: LawRegion,
            actor_cid_number: &voteengine::types::CidNumber,
            houses: &Houses,
            executive_cid_number: &voteengine::types::CidNumber,
            vote_type: VoteType,
            legislature_cid_number: &Option<voteengine::types::CidNumber>,
        ) -> DispatchResult {
            let education = vote_type.is_education();
            let (expected_proposers, expected_houses, expected_executive, expected_legislature): (
                &[InstitutionCode],
                &[InstitutionCode],
                InstitutionCode,
                Option<InstitutionCode>,
            ) = match (tier, education) {
                (Tier::Constitution, false) | (Tier::National, false) => (
                    &[*b"NRP\0"],
                    &[*b"NRP\0", *b"NSN\0"],
                    *b"PRS\0",
                    Some(*b"NLG\0"),
                ),
                (Tier::National, true) => (
                    &[*b"NED\0"],
                    &[*b"NED\0", *b"NSN\0"],
                    *b"PRS\0",
                    Some(*b"NLG\0"),
                ),
                (Tier::Provincial, false) => (
                    &[*b"PRP\0"],
                    &[*b"PRP\0", *b"PSN\0"],
                    *b"PGV\0",
                    Some(*b"PLG\0"),
                ),
                (Tier::Municipal, false) => (&[*b"CSLF", *b"CLEG"], &[*b"CLEG"], *b"CGOV", None),
                (Tier::Municipal, true) => (&[*b"CEDU", *b"CLEG"], &[*b"CLEG"], *b"CGOV", None),
                // 省没有省教委会，宪法也不存在教育案路由。 / There is no provincial education committee in the province, and there is no education case route in the constitution.
                _ => return Err(Error::<T>::RoutingMismatch.into()),
            };

            ensure!(
                houses.len() == expected_houses.len(),
                Error::<T>::RoutingMismatch
            );
            let regional = matches!(tier, Tier::Provincial | Tier::Municipal);
            // 授权与机构路由规则不变；地域必须等于原机构 CID 的唯一派生值。 / The authorization and institutional routing rules remain unchanged; the region must be equal to the unique derived value of the original institutional CID.
            let expected_region = LawRegion::from_cid(tier as u8, actor_cid_number)
                .map_err(|_| Error::<T>::RoutingMismatch)?;
            ensure!(region == expected_region, Error::<T>::RoutingMismatch);

            let route_scope =
                Self::ensure_route_institution_one_of(actor_cid_number, expected_proposers)?;
            for (house, expected_code) in houses.iter().zip(expected_houses.iter()) {
                let scope = Self::ensure_route_institution(house, *expected_code)?;
                ensure!(
                    !regional || scope == route_scope,
                    Error::<T>::RoutingMismatch
                );
            }
            let executive_scope =
                Self::ensure_route_institution(executive_cid_number, expected_executive)?;
            ensure!(
                !regional || executive_scope == route_scope,
                Error::<T>::RoutingMismatch
            );
            match (legislature_cid_number.as_ref(), expected_legislature) {
                (Some(actual), Some(expected_code)) => {
                    let scope = Self::ensure_route_institution(actual, expected_code)?;
                    ensure!(
                        !regional || scope == route_scope,
                        Error::<T>::RoutingMismatch
                    );
                }
                (None, None) => {}
                _ => return Err(Error::<T>::RoutingMismatch.into()),
            }
            Ok(())
        }

        /// 宪法修改只能走特别案或重要案(宪法第十九条);教育变体不适用于宪法。 / The revision of the Constitution can only be done in special cases or important cases (Article 19 of the Constitution); educational variants are not applicable to the Constitution.
        fn ensure_tier_vote_type(tier: Tier, vt: VoteType) -> DispatchResult {
            if tier == Tier::Constitution {
                ensure!(
                    matches!(vt, VoteType::Special | VoteType::Major),
                    Error::<T>::InvalidVoteTypeForConstitution
                );
            }
            Ok(())
        }

        /// 在章>节>条嵌套结构里按条号查找条文。 / Find the article by bar number in the chapter>section>bar nested structure.
        fn find_article(chapters: &ChaptersOf<T>, number: u32) -> Option<&Article<T>> {
            chapters
                .iter()
                .flat_map(|c| c.sections.iter())
                .flat_map(|s| s.articles.iter())
                .find(|a| a.number == number)
        }

        /// 校验单一宪法版本的三层编号唯一性。 / Check the uniqueness of the three-layer number of the single constitutional version.
        ///
        /// - 章号在全文中全局唯一； / - The chapter number is the only one in the whole text;
        /// - 节号只在所属章内唯一，不同章允许复用； / - The section number is only unique in the chapter to which it belongs, and it is allowed to be reused in different chapters;
        /// - 条号在全文中全局唯一。 / - The bar number is the only one in the whole text.
        ///
        /// 本规则只约束唯一性，不要求编号连续，也不要求从 1 开始。 / This rule only restricts uniqueness and does not require continuity of numbers, nor does it require starting from 1.
        pub(crate) fn ensure_unique_constitution_numbers(
            chapters: &ChaptersOf<T>,
        ) -> DispatchResult {
            let mut chapter_numbers = BTreeSet::new();
            let mut article_numbers = BTreeSet::new();
            for chapter in chapters {
                ensure!(
                    chapter_numbers.insert(chapter.number),
                    Error::<T>::DuplicateChapterNumber
                );
                let mut section_numbers = BTreeSet::new();
                for section in &chapter.sections {
                    ensure!(
                        section_numbers.insert(section.number),
                        Error::<T>::DuplicateSectionNumber
                    );
                    for article in &section.articles {
                        ensure!(
                            article_numbers.insert(article.number),
                            Error::<T>::DuplicateArticleNumber
                        );
                    }
                }
            }
            Ok(())
        }

        /// 宪法不可修改条款必须逐字保持一致(增/改/删任一即违规)。 / The non-modification clauses of the Constitution must be consistent word by word (it is illegal to add/change/delete any).
        /// 遍历 章>节>条 按条号比对当前生效全文与提案全文。 / Traverse Chapter > Section > Article Compare the full text of the current effective with the full text of the proposal according to the bar number.
        fn ensure_immutable_articles_unchanged(
            current_chapters: &ChaptersOf<T>,
            new_chapters: &ChaptersOf<T>,
        ) -> DispatchResult {
            for &n in IMMUTABLE_CONSTITUTION_ARTICLES.iter() {
                ensure!(
                    Self::find_article(current_chapters, n) == Self::find_article(new_chapters, n),
                    Error::<T>::ImmutableArticleViolation
                );
            }
            Ok(())
        }

        /// 收集「章>节>条」结构里全部条号(升序去重)。 / Collect all the bar numbers in the "Chapter> Section> Article" structure (ascending order).
        fn all_article_numbers(chapters: &ChaptersOf<T>) -> Vec<u32> {
            let mut ns: Vec<u32> = chapters
                .iter()
                .flat_map(|c| c.sections.iter())
                .flat_map(|s| s.articles.iter())
                .map(|a| a.number)
                .collect();
            ns.sort_unstable();
            ns.dedup();
            ns
        }

        /// 收集核心章(第一章总则,`chapters[CONSTITUTION_CORE_CHAPTER_INDEX]`)的全部条号。 / Collect all the bar numbers of the core chapter (Chapter 1 General Rules, `chapters[CONSTITUTION_CORE_CHAPTER_INDEX]`).
        fn core_chapter_article_numbers(chapters: &ChaptersOf<T>) -> Vec<u32> {
            chapters
                .get(CONSTITUTION_CORE_CHAPTER_INDEX)
                .into_iter()
                .flat_map(|c| c.sections.iter())
                .flat_map(|s| s.articles.iter())
                .map(|a| a.number)
                .collect()
        }

        /// 判定宪法修改的改动范围(第十九条章→档位):对新旧全文逐条 diff 得变更条号, / Determine the scope of changes in the revision of the Constitution (Article 19 → Gear): Change the article number of the old and new full texts one by one,
        /// 取核心章条号(旧∪新,覆盖增/删/改核心条),交 / Take the core chapter number (old ∪ new, cover add/delete/change the core article), hand in
        /// [`genesis::constitution::classify`] 判定。runtime 与节点守卫共用该判定单源。 / [`genesis::constitution::classify`] judgment. Runtime shares the judgment single source with the node guard.
        pub(crate) fn constitution_amendment_scope(
            current_chapters: &ChaptersOf<T>,
            new_chapters: &ChaptersOf<T>,
        ) -> AmendmentScope {
            // 变更条号 = 新旧全部条号并集里,find_article 结果不等者(条内容含 clauses 变化亦算)。 / Change bar number = in the combined set of all new and old bar numbers, the find_article results are not equal (the content of the clauses is also counted).
            let mut all = Self::all_article_numbers(current_chapters);
            all.extend(Self::all_article_numbers(new_chapters));
            all.sort_unstable();
            all.dedup();
            let changed: Vec<u32> = all
                .into_iter()
                .filter(|&n| {
                    Self::find_article(current_chapters, n) != Self::find_article(new_chapters, n)
                })
                .collect();
            // 核心章条号 = 第一章总则(旧∪新):新增条落入首章亦视为触碰核心章。 / Core chapter number = Chapter 1 General Provisions (old / new): New articles falling into the first chapter are also considered to touch the core chapter.
            let mut core = Self::core_chapter_article_numbers(current_chapters);
            core.extend(Self::core_chapter_article_numbers(new_chapters));
            let article_scope =
                constitution::classify(&changed, &core, &IMMUTABLE_CONSTITUTION_ARTICLES);
            let title_scope = Self::title_amendment_scope(current_chapters, new_chapters);
            Self::stricter_scope(article_scope, title_scope)
        }

        /// 章/节标题变更单独判定的档位。 / Chapter/section title changes the gear determined separately.
        ///
        /// 章节标题是承载条文的目录结构,本身没有条号,故不能并入逐条 diff 的 `changed` / The chapter title is a directory structure that carries the article. There is no bar number itself, so it cannot be integrated into the `changed` of each diff.
        /// 交由 [`constitution::classify`] 判定——那样会因所辖条号命中禁改清单而误判为 / It is handed over to [`constitution::classify`] for judgment - then it will be misjudged as
        /// [`AmendmentScope::ImmutableViolation`]。第十九条禁改保护的对象是**条**本身, / [`AmendmentScope::ImmutableViolation`]. Article 19 The object of prohibition and protection is **Article** itself,
        /// 不是它所在的标题:只要禁改条内容逐字未变(由 / It's not the title where it is: as long as the content of the forbidden article does not change word by word (by
        /// [`Self::ensure_immutable_articles_unchanged`] 在档位判定之前独立守卫),改动其 / [`Self::ensure_immutable_articles_unchanged`] Guard independently before the gear is determined), change its
        /// 所在章节标题只按所属章走档位。 / The title of the chapter is only according to the chapter it belongs to.
        ///
        /// 判定:核心章(第一章总则)的章标题或其下任一节标题变更 → `CoreChapter`; / Judgment: Change in the title of the core chapter (General Provisions of Chapter I) or any of its next section title → `CoreChapter`;
        /// 第二章及以后 → `GeneralOnly`;均未变更 → `NoChange`。 / Chapter II and beyond → `GeneralOnly`; None has been changed → `NoChange`.
        /// 章、节按 `number` 对齐而非下标,避免增删章节导致错位比对。 / Chapters and sections are aligned according to `number` instead of subscripts, so as to avoid adding and deleting chapters leading to misalignment.
        fn title_amendment_scope(
            current_chapters: &ChaptersOf<T>,
            new_chapters: &ChaptersOf<T>,
        ) -> AmendmentScope {
            let core_number = current_chapters
                .get(CONSTITUTION_CORE_CHAPTER_INDEX)
                .or_else(|| new_chapters.get(CONSTITUTION_CORE_CHAPTER_INDEX))
                .map(|c| c.number);
            let mut general = false;
            let mut numbers: Vec<u32> = current_chapters.iter().map(|c| c.number).collect();
            numbers.extend(new_chapters.iter().map(|c| c.number));
            numbers.sort_unstable();
            numbers.dedup();
            for n in numbers {
                let old = current_chapters.iter().find(|c| c.number == n);
                let new = new_chapters.iter().find(|c| c.number == n);
                let changed = match (old, new) {
                    // 章新增或删除:目录结构变更,按该章位置计入。 / Chapter addition or deletion: change the structure of the table of contents, and count according to the position of the chapter.
                    (None, Some(_)) | (Some(_), None) => true,
                    (Some(o), Some(w)) => {
                        o.title != w.title
                            || o.title_en != w.title_en
                            || Self::section_titles_changed(o, w)
                    }
                    (None, None) => false,
                };
                if !changed {
                    continue;
                }
                if Some(n) == core_number {
                    return AmendmentScope::CoreChapter;
                }
                general = true;
            }
            if general {
                AmendmentScope::GeneralOnly
            } else {
                AmendmentScope::NoChange
            }
        }

        /// 同一章内节标题(含英文)是否变更;节按 `number` 对齐,增删节亦记为变更。 / Whether the title of the section (including English) in the same chapter is changed; the section is aligned according to `number', and the addition and deletion of the section is also recorded as a change.
        fn section_titles_changed(old: &Chapter<T>, new: &Chapter<T>) -> bool {
            let mut numbers: Vec<u32> = old.sections.iter().map(|s| s.number).collect();
            numbers.extend(new.sections.iter().map(|s| s.number));
            numbers.sort_unstable();
            numbers.dedup();
            numbers.into_iter().any(|n| {
                let o = old.sections.iter().find(|s| s.number == n);
                let w = new.sections.iter().find(|s| s.number == n);
                match (o, w) {
                    (None, Some(_)) | (Some(_), None) => true,
                    (Some(a), Some(b)) => a.title != b.title || a.title_en != b.title_en,
                    (None, None) => false,
                }
            })
        }

        /// 取两个档位中更严的一档。严格性: / Take the stricter gear of the two gears. Strictness:
        /// `ImmutableViolation` > `CoreChapter` > `GeneralOnly` > `NoChange`。
        /// 同批改动只要触及更严的一档即按更严处理,与 / As long as the same batch of changes touches a more severe gear, it will be dealt with more strictly, and
        /// [`constitution::classify`] 内部的优先级语义一致。 / [`constitution::classify`] The internal priority semantics are consistent.
        fn stricter_scope(a: AmendmentScope, b: AmendmentScope) -> AmendmentScope {
            fn rank(s: AmendmentScope) -> u8 {
                match s {
                    AmendmentScope::NoChange => 0,
                    AmendmentScope::GeneralOnly => 1,
                    AmendmentScope::CoreChapter => 2,
                    AmendmentScope::ImmutableViolation => 3,
                }
            }
            if rank(a) >= rank(b) {
                a
            } else {
                b
            }
        }

        /// 宪法修改专用校验(第十九条章→档位强制),供提案入口与提交层复校验共用, / Special verification for constitutional amendment (Chapter 19 → gear compulsory), for the entrance of the proposal and the re-checking of the submission layer,
        /// 防回调/内部路径绕过。语义: / Anti-back callback/internal path bypass. Semantic:
        ///   ① 不可修改条款逐字冻结(权威 byte-for-byte); / 1 Unmodifying clauses are frozen word by word (authoritative byte-for-byte);
        ///   ② 核心章条款改动 → 必须特别案 Special;一般章改动 → 必须重要案 Major;空改动 → 拒。 / 2 Core chapter clause change → must be special case Special; general chapter change → must be important case Major; empty change → reject.
        fn ensure_constitution_amend_ok(
            law_id: u64,
            effective_version: u32,
            vote_type: VoteType,
            new_chapters: &ChaptersOf<T>,
        ) -> DispatchResult {
            let current = LawVersions::<T>::get(law_id, effective_version)
                .ok_or(Error::<T>::LawVersionNotFound)?;
            Self::ensure_immutable_articles_unchanged(&current.chapters, new_chapters)?;
            match Self::constitution_amendment_scope(&current.chapters, new_chapters) {
                AmendmentScope::NoChange => Err(Error::<T>::EmptyAmendment.into()),
                // 已被 ensure_immutable_articles_unchanged 拦截,此处双保险。 / It has been intercepted by ensure_immutable_articles_unchanged, and there is a double insurance here.
                AmendmentScope::ImmutableViolation => {
                    Err(Error::<T>::ImmutableArticleViolation.into())
                }
                AmendmentScope::CoreChapter => {
                    ensure!(
                        vote_type == VoteType::Special,
                        Error::<T>::CoreClauseRequiresSpecial
                    );
                    Ok(())
                }
                AmendmentScope::GeneralOnly => {
                    ensure!(
                        vote_type == VoteType::Major,
                        Error::<T>::GeneralClauseRequiresMajor
                    );
                    Ok(())
                }
            }
        }

        /// 核心修宪(tier=宪法 且改动落第一章总则核心条款)写入**永久公投凭据**。 / The core constitutional amendment (tier = the constitution and the core provisions of the general provisions of Chapter 1) are written into the **permanent referendum credentials**.
        /// 取投票引擎的公投结果 `(eligible, yes, no)`、过通过口径 `referendum_passed`, / Take the referendum results `(eligible, yes, no)` of the voting engine, pass the caliber `referendum_passed`,
        /// 存 `ConstitutionAmendmentProof[new_version]`,供节点守卫逐块背书(第十九条,立法与宪法协议)。 / Save `ConstitutionAmendmentProof[new_version]` for node guards to endorse piece by piece (Article 19, Legislative and Constitutional Agreement).
        /// 非宪法 / 非核心章改动(一般章走重要案、无公投)→ 无操作。由 `write_law_version` Amend 分支调用。 / Non-constitutional / non-core chapter changes (general chapters go to important cases, no referendum) → no operation. Called by the `write_law_version` Amend branch.
        fn record_constitution_amendment_proof(
            tier: Tier,
            law_id: u64,
            current_effective_version: Option<u32>,
            new_version: u32,
            new_chapters: &ChaptersOf<T>,
            proposal_id: u128,
        ) -> DispatchResult {
            if tier != Tier::Constitution {
                return Ok(());
            }
            let eff = current_effective_version.ok_or(Error::<T>::LawVersionNotFound)?;
            let current =
                LawVersions::<T>::get(law_id, eff).ok_or(Error::<T>::LawVersionNotFound)?;
            if Self::constitution_amendment_scope(&current.chapters, new_chapters)
                == AmendmentScope::CoreChapter
            {
                let (eligible, yes, no) = T::LegislateVoteEngine::referendum_result(proposal_id)
                    .ok_or(Error::<T>::ReferendumProofMissing)?;
                ensure!(
                    constitution::referendum_passed(eligible, yes, no),
                    Error::<T>::ReferendumNotPassed
                );
                ConstitutionAmendmentProof::<T>::insert(new_version, (eligible, yes, no));
            }
            Ok(())
        }

        /// 修宪(tier=宪法,**任意章**)写入**永久护宪终审凭据**(第21条:一切修宪须经护宪大法官 4/7 终审)。 / Constitutional amendment (tier=constitution, **arbitrary chapter**) is written into **permanent constitutional protection final trial credentials** (Article 21: All constitutional amendments shall be finally tried by the constitutional protection judge 4/7).
        /// 取护宪大法官赞成票数、过口径 `guard_review_passed`,存 `ConstitutionGuardVoteProof[new_version]`, / Take the votes in favor of the constitutional justice, pass the caliber `guard_review_passed`, save `ConstitutionGuardVoteProof[new_version]`,
        /// 供节点守卫逐块背书(立法与宪法协议)。非宪法 → 无操作。由 `write_law_version` Amend 分支调用。 / For node guards to be endorsed piece by piece (legislation and constitutional agreement). Non-constitutional → No operation. Called by the `write_law_version` Amend branch.
        fn record_constitution_guard_proof(
            tier: Tier,
            new_version: u32,
            proposal_id: u128,
        ) -> DispatchResult {
            if tier != Tier::Constitution {
                return Ok(());
            }
            let approve = T::LegislateVoteEngine::guard_review_result(proposal_id)
                .ok_or(Error::<T>::GuardReviewProofMissing)?;
            ensure!(
                constitution::guard_review_passed(approve),
                Error::<T>::GuardReviewNotPassed
            );
            ConstitutionGuardVoteProof::<T>::insert(new_version, approve);
            Ok(())
        }

        /// 规范化全文哈希(blake2_256(章节条款 SCALE))。 / Standardized full-text hash (blake2_256 (chapter clause SCALE)).
        pub fn hash_chapters(chapters: &ChaptersOf<T>) -> [u8; 32] {
            sp_io::hashing::blake2_256(&chapters.encode())
        }

        fn action_code(action: LawAction) -> u32 {
            match action {
                LawAction::Enact => entitybase::business_action::ACTION_ENACT_LAW,
                LawAction::Amend => entitybase::business_action::ACTION_AMEND_LAW,
                LawAction::Repeal => entitybase::business_action::ACTION_REPEAL_LAW,
            }
        }

        fn bounded_role_subject(
            cid_number: &[u8],
            role_code: &[u8],
        ) -> Result<RepresentativeBody, DispatchError> {
            Ok(RoleSubject {
                cid_number: cid_number
                    .to_vec()
                    .try_into()
                    .map_err(|_| Error::<T>::InvalidLegislationRole)?,
                role_code: role_code
                    .to_vec()
                    .try_into()
                    .map_err(|_| Error::<T>::InvalidLegislationRole)?,
            })
        }

        fn business_action(action_code: u32) -> BusinessActionId<Vec<u8>> {
            BusinessActionId {
                module_tag: MODULE_TAG.to_vec(),
                action_code,
            }
        }

        /// 每个代表机构阶段必须解析为一个非 LR 表决岗位。岗位码来自 entity 权限真源， / Each stage of the representative body must be analyzed as a non-LR voting position. The job code comes from the true source of entity authority,
        /// 不是客户端或投票引擎硬编码；LR 的同动作 Vote 仅用于后续签署阶段。 / It is not a client or voting engine hard coding; LR's same-action Vote is only used in the subsequent signing stage.
        fn representative_vote_subject(
            cid_number: &voteengine::types::CidNumber,
            action_code: u32,
        ) -> Result<RepresentativeBody, DispatchError> {
            let action = Self::business_action(action_code);
            let mut subjects = T::InstitutionRoleAuthorization::role_subjects_with_permission(
                cid_number.as_slice(),
                &action,
                RolePermissionOperation::Vote,
            );
            subjects.retain(|subject| {
                subject.role_code.as_slice()
                    != entitybase::roles::ROLE_CODE_LEGAL_REPRESENTATIVE
            });
            ensure!(subjects.len() == 1, Error::<T>::InvalidLegislationRole);
            let subject = subjects.pop().ok_or(Error::<T>::InvalidLegislationRole)?;
            Self::bounded_role_subject(&subject.cid_number, &subject.role_code)
        }

        /// 固定岗位签署主体也必须真实持有 underlying action 的 Vote 权限。 / The signing subject of the fixed position must also truly hold the Vote authority of underlying action.
        fn fixed_vote_subject(
            cid_number: &[u8],
            role_code: &[u8],
            action_code: u32,
        ) -> Result<RepresentativeBody, DispatchError> {
            let subject = RoleSubject {
                cid_number: cid_number.to_vec(),
                role_code: role_code.to_vec(),
            };
            ensure!(
                T::InstitutionRoleAuthorization::role_has_permission(
                    &subject,
                    &Self::business_action(action_code),
                    RolePermissionOperation::Vote,
                ),
                Error::<T>::InvalidLegislationRole
            );
            Self::bounded_role_subject(cid_number, role_code)
        }

        /// 编码载荷并调立法投票引擎建提案,返回真实提案 ID。 / Code the load and adjust the legislative voting engine to build the proposal, and return the real proposal ID.
        /// 代表机构序列由提案携带；单机构与顺序多机构路由均由立法投票引擎执行。 / The representative agency sequence is carried by the proposal; single-institution and sequential multi-institutional routing are executed by the legislative voting engine.
        fn dispatch_to_engine(
            who: &T::AccountId,
            houses: &Houses,
            vote_type: VoteType,
            summary: &LawProposalSummary<T>,
            chapters: &ChaptersOf<T>,
        ) -> Result<u128, DispatchError> {
            let mut data = sp_runtime::sp_std::vec::Vec::from(MODULE_TAG);
            data.extend_from_slice(&summary.encode());
            let object = chapters.encode();
            let action_code = Self::action_code(summary.action);
            // 修宪(tier=宪法)走护宪大法官终审(宪法第21条)。 / The constitutional amendment (tier = constitution) shall be judged by the constitutional justice (Article 21 of the Constitution).
            let needs_guard = summary.tier == Tier::Constitution;
            let bodies: RepresentativeBodies = houses
                .iter()
                .map(|cid| Self::representative_vote_subject(cid, action_code))
                .collect::<Result<Vec<_>, _>>()?
                .try_into()
                .map_err(|_| Error::<T>::VoteEngineCreateFailed)?;
            let route = if bodies.len() == 1 {
                RepresentativeRoute::Single(
                    bodies
                        .first()
                        .cloned()
                        .ok_or(Error::<T>::VoteEngineCreateFailed)?,
                )
            } else {
                RepresentativeRoute::Sequential(bodies)
            };
            // 特别案代表阶段后直接进入公投，再进入护宪终审；不进入行政签署或否决救济。 / After the representative stage of the special case, it will directly enter the referendum, and then enter the final judgment of the constitutional protection; it will not enter the administrative signature or veto relief.
            let executive = if vote_type == VoteType::Special {
                None
            } else {
                let cid = summary.executive_cid_number.as_slice();
                let role = if cid == entitybase::institution::presidential_office_cid() {
                    entitybase::roles::ROLE_CODE_PRESIDENT
                } else {
                    entitybase::roles::ROLE_CODE_LEGAL_REPRESENTATIVE
                };
                Some(Self::fixed_vote_subject(cid, role, action_code)?)
            };
            let mut override_signers = Vec::new();
            if vote_type != VoteType::Special {
                if let Some(legislature) = summary.legislature_cid_number.as_ref() {
                    override_signers.push(Self::fixed_vote_subject(
                        legislature.as_slice(),
                        entitybase::roles::ROLE_CODE_LEGAL_REPRESENTATIVE,
                        action_code,
                    )?);
                    for house in houses {
                        override_signers.push(Self::fixed_vote_subject(
                            house.as_slice(),
                            entitybase::roles::ROLE_CODE_LEGAL_REPRESENTATIVE,
                            action_code,
                        )?);
                    }
                }
            }
            let override_signers: BoundedVec<RepresentativeBody, ConstU32<3>> = override_signers
                .try_into()
                .map_err(|_| Error::<T>::InvalidLegislationRole)?;
            let guard = if needs_guard {
                let njd = COUNTRY_SF
                    .iter()
                    .find(|entry| {
                        voteengine::types::institution_code_from_cid_number(entry.cid_number)
                            == Some(voteengine::types::NJD)
                    })
                    .ok_or(Error::<T>::InvalidLegislationRole)?;
                Some(Self::fixed_vote_subject(
                    njd.cid_number.as_bytes(),
                    entitybase::roles::ROLE_CODE_CONSTITUTION_GUARD,
                    action_code,
                )?)
            } else {
                None
            };
            let procedure = LegislationProcedureConfig {
                executive: executive.clone(),
                override_signers: override_signers.clone(),
                needs_guard,
                guard: guard.clone(),
            };

            let proposer_subject = Self::bounded_role_subject(
                summary.actor_cid_number.as_slice(),
                summary.proposer_role_code.as_slice(),
            )?;
            let mut voter_subjects = route
                .bodies()
                .into_iter()
                .map(voteengine::types::AuthorizationSubject::Institution)
                .collect::<Vec<_>>();
            voter_subjects.extend(
                executive
                    .into_iter()
                    .filter(|role| role.cid_number.as_slice()
                        != entitybase::institution::presidential_office_cid())
                    .chain(override_signers)
                    .chain(guard)
                    .map(voteengine::types::AuthorizationSubject::Institution),
            );
            let owner: BoundedVec<u8, ConstU32<{ entitybase::BUSINESS_MODULE_TAG_MAX_BYTES }>> =
                MODULE_TAG
                    .to_vec()
                    .try_into()
                    .map_err(|_| Error::<T>::VoteEngineCreateFailed)?;
            let vote_plan = VotePlanOf::<T::AccountId>::try_new(
                BusinessActionId {
                    module_tag: owner.clone(),
                    action_code,
                },
                owner,
                voteengine::types::AuthorizationSubject::Institution(proposer_subject),
                voter_subjects,
                VotingEngineKind::Legislate,
                sp_io::hashing::blake2_256(&(data.clone(), object.clone()).encode()),
            )
            .map_err(|_| Error::<T>::VoteEngineCreateFailed)?;
            let proposal_id = T::LegislateVoteEngine::create_legislation_vote(
                who.clone(),
                summary.actor_cid_number.clone(),
                vote_plan,
                route,
                vote_type.representative_rule(),
                procedure,
                MODULE_TAG,
                data,
                object,
            )
            .map_err(|_| Error::<T>::VoteEngineCreateFailed)?;
            Ok(proposal_id)
        }

        /// 当前链上时间戳(毫秒)。法律生效时间统一使用时间戳,不再暴露区块号给业务端。 / The time stamp (milliseconds) on the current chain. The effective time of the law uses the time stamp uniformly, and the block number will no longer be exposed to the business end.
        fn now_ms() -> u64 {
            pallet_timestamp::Pallet::<T>::now()
        }

        /// 把某法律版本置为生效;若不是待生效版本则忽略。 / Put a legal version as effective; if it is not the version to take effect, ignore it.
        fn set_effective(law_id: u64, version: u32) {
            Laws::<T>::mutate(law_id, |maybe| {
                if let Some(law) = maybe {
                    if law.pending_version == Some(version) {
                        law.effective_version = Some(version);
                        law.pending_version = None;
                        law.status = LawStatus::Effective;
                        Self::deposit_event(Event::<T>::LawEffective { law_id, version });
                    }
                }
            });
        }

        /// 到时间即生效,否则排入待生效队列。 / It will take effect when the time comes, otherwise it will be put in the queue to take effect.
        fn activate_or_schedule(law_id: u64, version: u32, effective_at: u64) -> DispatchResult {
            if effective_at <= Self::now_ms() {
                Self::set_effective(law_id, version);
            } else {
                PendingActivations::<T>::try_mutate(|v| {
                    v.try_push((law_id, version, effective_at))
                })
                .map_err(|_| Error::<T>::TooManyActivations)?;
            }
            Ok(())
        }

        /// 最终写入层复校验:回调载荷来自投票引擎,这里在任何 storage 写入前再次校验 / Final write layer re-check: the callback load comes from the voting engine, which is checked again before any storage is written.
        /// 宪法唯一性、不可废止、不可修改条款与 Pending 单飞规则,防未来内部入口绕过 `propose_*`。 / Constitutional uniqueness, non-repeal, non-modification clauses and Pending single-flying rules, to prevent future internal entrances from bypassing `propose_*`.
        fn ensure_write_law_version_allowed(
            summary: &LawProposalSummary<T>,
            chapters: &ChaptersOf<T>,
        ) -> DispatchResult {
            match summary.action {
                LawAction::Enact => {
                    ensure!(
                        summary.tier != Tier::Constitution,
                        Error::<T>::CannotEnactConstitution
                    );
                    ensure!(!summary.title.is_empty(), Error::<T>::EmptyTitle);
                    ensure!(!chapters.is_empty(), Error::<T>::EmptyChapters);
                    ensure!(!summary.houses.is_empty(), Error::<T>::EmptyHouses);
                    Self::ensure_tier_vote_type(summary.tier, summary.vote_type)?;
                    Self::ensure_routing(
                        summary.tier,
                        summary.region,
                        &summary.actor_cid_number,
                        &summary.houses,
                        &summary.executive_cid_number,
                        summary.vote_type,
                        &summary.legislature_cid_number,
                    )?;
                }
                LawAction::Amend => {
                    ensure!(!summary.title.is_empty(), Error::<T>::EmptyTitle);
                    ensure!(!chapters.is_empty(), Error::<T>::EmptyChapters);
                    let law = Laws::<T>::get(summary.law_id).ok_or(Error::<T>::LawNotFound)?;
                    ensure!(
                        law.status != LawStatus::Repealed,
                        Error::<T>::LawAlreadyRepealed
                    );
                    ensure!(
                        law.pending_version.is_none(),
                        Error::<T>::AmendmentAlreadyPending
                    );
                    ensure!(
                        summary.tier == law.tier
                            && summary.region == law.region
                            && summary.houses == law.houses,
                        Error::<T>::RoutingMismatch
                    );
                    Self::ensure_tier_vote_type(law.tier, summary.vote_type)?;
                    Self::ensure_routing(
                        summary.tier,
                        summary.region,
                        &summary.actor_cid_number,
                        &summary.houses,
                        &summary.executive_cid_number,
                        summary.vote_type,
                        &summary.legislature_cid_number,
                    )?;
                    if law.tier == Tier::Constitution {
                        // 最终写入层独立复核三层编号唯一性，禁止异常回调载荷绕过提案入口。 / Finally, the writing layer independently reviews the uniqueness of the three-layer number, and prohibits the abnormal callback load from bypassing the proposal entrance.
                        Self::ensure_unique_constitution_numbers(chapters)?;
                        let effective_version = law
                            .effective_version
                            .ok_or(Error::<T>::LawVersionNotFound)?;
                        // 第十九条章→档位强制 + 不可修改条款冻结(提交层复校验,防回调绕过)。 / Article 19 → Gear compulsory + unmodified clause freeze (submit layer re-check, prevent callback bypass).
                        Self::ensure_constitution_amend_ok(
                            summary.law_id,
                            effective_version,
                            summary.vote_type,
                            chapters,
                        )?;
                    }
                }
                LawAction::Repeal => {
                    let law = Laws::<T>::get(summary.law_id).ok_or(Error::<T>::LawNotFound)?;
                    ensure!(
                        law.status != LawStatus::Repealed,
                        Error::<T>::LawAlreadyRepealed
                    );
                    ensure!(
                        law.tier != Tier::Constitution,
                        Error::<T>::CannotRepealConstitution
                    );
                    ensure!(
                        summary.tier == law.tier
                            && summary.region == law.region
                            && summary.houses == law.houses,
                        Error::<T>::RoutingMismatch
                    );
                    Self::ensure_tier_vote_type(law.tier, summary.vote_type)?;
                    Self::ensure_routing(
                        summary.tier,
                        summary.region,
                        &summary.actor_cid_number,
                        &summary.houses,
                        &summary.executive_cid_number,
                        summary.vote_type,
                        &summary.legislature_cid_number,
                    )?;
                }
            }
            Ok(())
        }

        /// 投票通过/否决回调的内部写入逻辑(由 legislatevote 投票终态经核心回调触发)。 / The internal write logic of the vote pass/veto callback (triggered by the final state of legislatevote by the core callback).
        pub fn apply_legislation_vote_result(
            proposal_id: u128,
            approved: bool,
        ) -> Result<ProposalExecutionOutcome, DispatchError> {
            if !voteengine::Pallet::<T>::is_proposal_owner(proposal_id, MODULE_TAG) {
                return Ok(ProposalExecutionOutcome::Ignored);
            }
            if !approved {
                Self::deposit_event(Event::<T>::LawProposalRejected { proposal_id });
                return Ok(ProposalExecutionOutcome::Executed);
            }
            let summary = Self::load_summary(proposal_id)?;
            let chapters = Self::load_chapters(proposal_id)?;
            let now = Self::now_ms();
            Self::write_law_version(proposal_id, summary, chapters, now)?;
            Ok(ProposalExecutionOutcome::Executed)
        }

        /// 从 voteengine ProposalData 读回并解码本模块提案摘要(先校验 MODULE_TAG 前缀)。 / Read back from voteengine ProposalData and decode the proposal summary of this module (check the MODULE_TAG prefix first).
        fn load_summary(proposal_id: u128) -> Result<LawProposalSummary<T>, DispatchError> {
            let raw = voteengine::Pallet::<T>::get_proposal_data(proposal_id)
                .ok_or(Error::<T>::ProposalPayloadInvalid)?;
            let tag = MODULE_TAG;
            if raw.len() < tag.len() || &raw[..tag.len()] != tag {
                return Err(Error::<T>::ProposalPayloadInvalid.into());
            }
            LawProposalSummary::<T>::decode(&mut &raw[tag.len()..])
                .map_err(|_| Error::<T>::ProposalPayloadInvalid.into())
        }

        /// 从 voteengine ProposalObject 读回并解码法律全文(章>节>条>款)。 / Read back and decode the full text of the law from voteengine ProposalObject (chapter>section>section).
        fn load_chapters(proposal_id: u128) -> Result<ChaptersOf<T>, DispatchError> {
            let raw = voteengine::Pallet::<T>::get_proposal_object(proposal_id)
                .ok_or(Error::<T>::ProposalPayloadInvalid)?;
            ChaptersOf::<T>::decode(&mut &raw[..])
                .map_err(|_| Error::<T>::ProposalPayloadInvalid.into())
        }

        /// 把通过的提案写入法律存储(立法新增 / 修法升版 / 废法置废)。 / Write the approved proposal into the legal storage (legislation and addition / revision of the law / abolition of the law).
        pub fn write_law_version(
            proposal_id: u128,
            summary: LawProposalSummary<T>,
            chapters: ChaptersOf<T>,
            now: u64,
        ) -> DispatchResult {
            Self::ensure_write_law_version_allowed(&summary, &chapters)?;
            match summary.action {
                LawAction::Enact => {
                    let law_id = NextLawId::<T>::mutate(|n| {
                        let id = *n;
                        *n = n.saturating_add(1);
                        id
                    });
                    let version = 1u32;
                    let lv = LawVersion::<T> {
                        law_id,
                        version,
                        title: summary.title,
                        title_en: summary.title_en,
                        chapters,
                        content_hash: summary.content_hash,
                        vote_type: summary.vote_type,
                        proposal_id,
                        published_at: now,
                        effective_at: summary.effective_at,
                    };
                    LawVersions::<T>::insert(law_id, version, lv);
                    let law = Law {
                        law_id,
                        tier: summary.tier,
                        region: summary.region,
                        houses: summary.houses,
                        effective_version: None,
                        latest_version: version,
                        pending_version: Some(version),
                        status: LawStatus::Pending,
                    };
                    Laws::<T>::insert(law_id, law);
                    LawsByScope::<T>::append(summary.tier, summary.region, law_id);
                    Self::deposit_event(Event::<T>::LawEnacted { law_id, version });
                    Self::activate_or_schedule(law_id, version, summary.effective_at)?;
                }
                LawAction::Amend => {
                    let mut law = Laws::<T>::get(summary.law_id).ok_or(Error::<T>::LawNotFound)?;
                    let version = law.latest_version.saturating_add(1);
                    // 核心修宪(第一章总则核心条款)落永久公投凭据 —— 须在 chapters 被移动前算。 / The core constitutional amendment (Chapter I General Provisions Core Provisions) Permanent referendum credentials - must be calculated before the chapters are moved.
                    Self::record_constitution_amendment_proof(
                        summary.tier,
                        summary.law_id,
                        law.effective_version,
                        version,
                        &chapters,
                        proposal_id,
                    )?;
                    // 一切修宪(任意章)落永久护宪大法官终审凭据(第21条)。 / All constitutional amendments (arbitrary chapters) shall be permanently reviewed by the credentials of the Supreme Court for the Protection of the Constitution (Article 21).
                    Self::record_constitution_guard_proof(summary.tier, version, proposal_id)?;
                    let lv = LawVersion::<T> {
                        law_id: summary.law_id,
                        version,
                        title: summary.title,
                        title_en: summary.title_en,
                        chapters,
                        content_hash: summary.content_hash,
                        vote_type: summary.vote_type,
                        proposal_id,
                        published_at: now,
                        effective_at: summary.effective_at,
                    };
                    LawVersions::<T>::insert(summary.law_id, version, lv);
                    law.latest_version = version;
                    law.pending_version = Some(version);
                    law.status = LawStatus::Pending;
                    Laws::<T>::insert(summary.law_id, law);
                    Self::deposit_event(Event::<T>::LawAmended {
                        law_id: summary.law_id,
                        version,
                    });
                    Self::activate_or_schedule(summary.law_id, version, summary.effective_at)?;
                }
                LawAction::Repeal => {
                    Laws::<T>::mutate(summary.law_id, |maybe| {
                        if let Some(law) = maybe {
                            law.status = LawStatus::Repealed;
                        }
                    });
                    Self::deposit_event(Event::<T>::LawRepealed {
                        law_id: summary.law_id,
                    });
                }
            }
            Ok(())
        }

        // ───────── 查询(供 runtime API 调用)───────── / ───────── Query (for runtime API call) ─────────
        /// 读取法律主体。 / Read the legal subject.
        pub fn law(law_id: u64) -> Option<Law> {
            Laws::<T>::get(law_id)
        }

        /// 读取法律指定版本。 / Read the version specified by law.
        pub fn law_version(law_id: u64, version: u32) -> Option<LawVersion<T>> {
            LawVersions::<T>::get(law_id, version)
        }

        /// 读取法律版本展示标签。 / Read the legal version display label.
        pub fn law_version_label(law_id: u64, version: u32) -> Option<LawVersionLabel<T>> {
            LawVersionLabels::<T>::get(law_id, version)
        }

        /// 列出某层级 + 行政区下的法律 ID。 / List the legal IDs under a certain level + administrative region.
        pub fn list_laws(tier: Tier, region: LawRegion) -> sp_runtime::sp_std::vec::Vec<u64> {
            LawsByScope::<T>::get(tier, region)
        }
    }
}

/// 立法投票终态回调接入:投票引擎在立法提案达终态时按 kind 广播到此, / Legislative voting final state callback access: The voting engine broadcasts here according to kind when the legislative proposal reaches the final state,
/// 由本业务壳认领并写入法律(runtime 装配 `voteengine::Config::LegislateVoteResultCallback = Legislation`)。 / Claimed by this business shell and written into the law (runtime assembly `voteengine::Config::LegislateVoteResultCallback = Legislation`).
impl<T: pallet::Config> voteengine::LegislateVoteResultCallback for pallet::Pallet<T> {
    fn execution_weight() -> frame_support::weights::Weight {
        use crate::weights::WeightInfo;
        let value = <T as pallet::Config>::WeightInfo::propose_enact_law()
            .max(<T as pallet::Config>::WeightInfo::enact_text())
            .max(<T as pallet::Config>::WeightInfo::propose_amend_law())
            .max(<T as pallet::Config>::WeightInfo::amend_text());
        frame_support::weights::Weight::from_parts(value.ref_time(), 0)
    }
    fn on_legislation_vote_finalized(
        vote_proposal_id: u128,
        approved: bool,
    ) -> Result<voteengine::ProposalExecutionOutcome, sp_runtime::DispatchError> {
        pallet::Pallet::<T>::apply_legislation_vote_result(vote_proposal_id, approved)
    }
}

#[cfg(test)]
#[path = "../tests/mod.rs"]
mod tests;
