//! 提案分类、资格、状态读取和表决请求处理。

#[cfg(test)]
#[macro_use]
#[path = "../tests/proposals.rs"]
mod test_sources;

pub(crate) mod category {
    //! 按绑定机构确定立法角色及可发起提案候选。 / Determine the legislative role and can initiate proposal candidates according to the binding agency.

    use super::model::ProposalCategory;

    /// 立法角色（决定能否发起、能否参加代表机构表决）。 / Legislative role (decide whether to initiate and participate in the vote of the representative body).
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub(crate) enum LegislationRole {
        /// 发起机构：发起法律案并参加代表机构表决。 / Initiating agency: initiate legal cases and participate in the vote of the representative body.
        ProposerHouse,
        /// 复议/终审机构：只参加代表机构表决，无发起权。 / Reconsideration/final review body: only participate in the vote of the representative body, without the right to initiate.
        ReviewHouse,
        /// 仅提案不表决：向表决机构提案，自身不参加代表机构表决。 / Only the proposal does not vote: the proposal to the voting body does not participate in the vote of the representative body.
        ProposerOnly,
    }

    /// 机构码文本 → 立法角色;非立法机构返回 `None`。 / Institutional code text → legislative role; non-legislative body returns `None`.
    ///
    /// 机构码为各省/市共用文本码(N* 国家 / P* 省 / C* 市),实例按行政区区分, / The institutional code is the text code shared by each province/city (N* country / P* province / C* city), and the example is divided by administrative region,
    /// 与立法角色无关,故按文本码分类即可。 / It has nothing to do with the legislative role, so it can be classified by text code.
    pub(crate) fn legislation_role(institution_code: &str) -> Option<LegislationRole> {
        match institution_code {
            "NRP" | "PRP" | "CLEG" | "NED" => Some(LegislationRole::ProposerHouse),
            "NSN" | "PSN" => Some(LegislationRole::ReviewHouse),
            "CEDU" | "CSLF" => Some(LegislationRole::ProposerOnly),
            _ => None,
        }
    }

    /// 一条可发起候选:提案类型 + 层级 + 该类型下本机构可选的表决类型集合。 / A candidate that can be initiated: proposal type + hierarchy + a collection of voting types that can be selected by the institution under this type.
    ///
    /// 由发起菜单候选 API(`handler::list_proposable`)消费;当前 `category` 恒 `Law`。 / Consumed by the launch menu candidate API(`handler::list_proposable`); the current `category` constant `Law`.
    /// 任免案/预算案 schema 已于 Phase 4 锁定（`personnel`/`budget` 子域），但候选发起必须等 / The appointment and dismissal case/budget case schema has been pinned in Phase 4 (`personnel`/`budget` subdomain), but the candidate initiation must wait
    /// 对应业务模块和代表机构表决接线完成；无链上提交路径前不列候选，避免半桩入口。 / The corresponding business module and the representative agency vote to complete the wiring; no candidates are listed before the submission path on the chain, so as to avoid the half-pile entrance.
    pub(crate) struct ProposableCandidate {
        /// 提案类型(本轮仅 `Law`)。 / Proposal type (only `Law`) in this round).
        pub(crate) category: ProposalCategory,
        /// 层级(对齐链 `Tier::as_u8`:1 国家 / 2 省 / 3 市)。 / Hierarchy (alignment chain `Tier::as_u8`:1 country / 2 provinces / 3 cities).
        pub(crate) tier: u8,
        /// 可选表决类型(对齐链 `VoteType::as_u8`:0 常规 / 1 常规教育 / 2 重要 / 3 重要教育 / 4 特别)。 / Optional voting types (aligning chain `VoteType::as_u8`:0 regular / 1 regular education / 2 important / 3 important education / 4 special).
        pub(crate) vote_types: Vec<u8>,
    }

    /// 本节点机构码 → 可发起候选清单。 / This node institution code → can launch a candidate list.
    ///
    /// 参议会（NSN/PSN）无发起权返回空；政府任免/预算案候选待对应业务模块接入后增加， / The Senate (NSN/PSN) has no initiator right to return to the void; the government appointment and dismissal/budget candidates will be increased after the corresponding business module is connected.
    /// schema 已于 Phase 4 锁定，但无提交路径前不列候选。 / The schema has been pinned in Phase 4, but it is not listed as a candidate before the submission path.
    /// 最终合法性以链端 `ensure_routing` 为准。Phase 0 落地并单测;Phase 1 起由发起菜单候选 API 消费。 / The final legality shall be subject to the chain-end `ensure_routing`. Phase 0 lands and tests alone; Phase 1 starts from the launch menu candidate API consumption.
    pub(crate) fn proposable_candidates(institution_code: &str) -> Vec<ProposableCandidate> {
        // 非教育表决类型:常规/重要/特别(众议会、市立法会、市自治会)。 / Non-educational voting type: regular/important/special (Parliament of the House of Representatives, Municipal Legislative Council, Municipal Council).
        const NON_EDUCATION: [u8; 3] = [0, 2, 4];
        // 教育表决类型:常规教育/重要教育(教委会专属)。 / Education voting type: regular education/important education (exclusive to the education committee).
        const EDUCATION: [u8; 2] = [1, 3];
        match institution_code {
            "NRP" => vec![law(1, &NON_EDUCATION)], // 国家众议会:国家级非教育法案 / National Assembly: National Non-Education Act
            "NED" => vec![law(1, &EDUCATION)],     // 国家教委会:国家级教育法案 / National Education Commission: National Education Act
            "PRP" => vec![law(2, &NON_EDUCATION)], // 省众议会:省级非教育法案 / Provincial House of Representatives: Provincial Non-Education Act
            "CLEG" | "CSLF" => vec![law(3, &NON_EDUCATION)], // 市立法会委员/市自治会委员:市级非教育 / Members of the Municipal Legislative Council/Members of the Municipal Autonomous Committee: Municipal Non-education
            "CEDU" => vec![law(3, &EDUCATION)],    // 市教委会:市级教育法案 / Municipal Education Commission: Municipal Education Bill
            _ => Vec::new(),
        }
    }

    /// 构造一条法律案候选。 / Construct a legal case candidate.
    fn law(tier: u8, vote_types: &[u8]) -> ProposableCandidate {
        ProposableCandidate {
            category: ProposalCategory::Law,
            tier,
            vote_types: vote_types.to_vec(),
        }
    }

    #[cfg(test)]
    mod tests {
        legislation_proposals_tests!(proposals_category);
    }
}

pub(crate) mod chain_read_proposal {
    //! 读取并严格解码提案及投票元数据，投影链上阶段和计票事实。 / Read and strictly decode the proposal and voting metadata, and project the stages and counting facts on the chain.

    use crate::law::model::{house_ref, HouseRef};
    use codec::{Decode, DecodeAll};
    use nodeon::chain_url;
    use serde::Serialize;
    use subxt::dynamic;

    /// voteengine `Proposal<BlockNumber, AccountId>` 解码镜像(BlockNumber=u32 / AccountId=[u8;32])。 / VoteEngine `Proposal<BlockNumber, AccountId>` decoding mirror (BlockNumber=u32 / AccountId=[u8;32]).
    #[derive(Debug, Decode)]
    #[allow(dead_code)] // SCALE 解码镜像:未读字段只保序,删字段会破坏 Decode 对齐。 / SCALE decoding mirror image: Unread fields only maintain order, and deleting fields will destroy Decode alignment.
    pub struct OnChainProposal {
        /// 提案种类(2 = 立法,PROPOSAL_KIND_LEGISLATION)。 / Type of proposal (2 = legislation, PROPOSAL_KIND_LEGISLATION).
        pub kind: u8,
        /// 阶段(10 院内 / 11 公投 / 12 签署 / 13 会签 / 14 护宪)。 / Stage (10 in-house / 11 referendum / 12 signing / 13 signing / 14 constitutional protection).
        pub stage: u8,
        /// 状态(投票中 / 通过 / 否决)。 / Status (voting / pass / veto).
        pub status: u8,
        /// 机构码只用于提案分类/路由,不是机构归属真源。 / The agency code is only used for proposal classification/routing, not the agency belongs to the true source.
        pub internal_code: Option<[u8; 4]>,
        /// 发起机构唯一身份；个人多签、公民个人或系统提案为空。 / The only identity of the initiator; multiple signatures of individuals, citizens or system proposals are empty.
        pub actor_cid_number: Option<Vec<u8>>,
        /// 具体资产账户或个人多签执行账户，不得作为机构身份。 / A specific asset account or personal multisig execution account must not serve as an institution identity.
        pub execution_account_id: Option<[u8; 32]>,
        /// 受影响机构 CID 列表，不得替代发起机构 CID。 / The list of affected institution CIDs must not replace the initiating institution's CID.
        pub subject_cid_numbers: Vec<Vec<u8>>,
        pub start: u32,
        pub end: u32,
    }

    /// 代表机构身份完整保存机构CID和岗位码。 / The identity of the representative agency shall be completely preserved and the CID and post code of the institution.
    type RepresentativeBody = entitybase::RoleSubject<Vec<u8>, Vec<u8>>;

    /// RepresentativeRoute按实际RoleSubject编码。 / RepresentativeRoute is encoded according to the actual RoleSubject.
    #[derive(Debug, Decode)]
    pub enum OnChainRepresentativeRoute {
        Single(RepresentativeBody),
        Sequential(Vec<RepresentativeBody>),
    }

    impl OnChainRepresentativeRoute {
        fn bodies(&self) -> Vec<RepresentativeBody> {
            match self {
                Self::Single(body) => vec![body.clone()],
                Self::Sequential(bodies) => bodies.clone(),
            }
        }
    }

    /// `RepresentativeVoteRule` SCALE 镜像。 / `RepresentativeVoteRule` SCALE mirror image.
    #[derive(Debug, Decode, Clone, Copy)]
    pub enum OnChainRepresentativeRule {
        Regular,
        Major,
        Special,
    }

    impl OnChainRepresentativeRule {
        fn index(self) -> u8 {
            self as u8
        }
    }

    /// `VoteProcedure` SCALE 镜像。 / `VoteProcedure` SCALE mirror image.
    #[derive(Debug, Decode, Clone, Copy)]
    pub enum OnChainVoteProcedure {
        RepresentativeOnly,
        Legislation,
    }

    impl OnChainVoteProcedure {
        fn index(self) -> u8 {
            self as u8
        }
    }

    /// legislatevote `RepresentativeMeta<T>` 完整解码镜像。 / Legislatevote `RepresentativeMeta<T>` complete decoding mirror image.
    #[derive(Debug, Decode)]
    pub struct OnChainRepresentativeMeta {
        pub route: OnChainRepresentativeRoute,
        pub current_body: u32,
        pub rule: OnChainRepresentativeRule,
        pub procedure: OnChainVoteProcedure,
    }

    /// LegislationMeta完整布局，拒绝旧前缀和尾随字节。 / LegislationMeta complete layout, rejecting old prefixes and tailing bytes.
    #[derive(Debug, Decode)]
    #[allow(dead_code)] // SCALE 解码镜像:未读字段只保序,删字段会破坏 Decode 对齐。 / SCALE decoding mirror image: Unread fields only maintain order, and deleting fields will destroy Decode alignment.
    pub struct OnChainLegislationMeta {
        pub executive: Option<RepresentativeBody>,
        pub override_signers: Vec<RepresentativeBody>,
        pub needs_guard: bool,
        pub guard: Option<RepresentativeBody>,
    }

    /// `VoteCountU32` 解码镜像（代表机构计票）。 / `VoteCountU32` decoding mirror image (counting votes on behalf of the agency).
    #[derive(Debug, Decode, Default)]
    pub struct OnChainVoteCount32 {
        pub yes: u32,
        pub no: u32,
    }

    /// `VoteCountU64` 解码镜像(公投计票)。 / `VoteCountU64` decoding mirror image (public vote counting).
    #[derive(Debug, Decode, Default)]
    pub struct OnChainVoteCount64 {
        pub yes: u64,
        pub no: u64,
    }

    /// 计票只读投影(院内 u32 计数统一加宽为 u64 展示)。 / The counting of votes is read-only projection (the u32 count in the courtyard is uniformly widened to u64 display).
    #[derive(Debug, Clone, Serialize)]
    #[serde(rename_all = "camelCase")]
    pub struct VoteTally {
        pub yes: u64,
        pub no: u64,
    }

    /// 提案进度只读投影(供操作端进度页与大屏消费;不含计票判定,只搬运链上事实)。 / The progress of the proposal is read-only projection (for the operation terminal progress page and large-screen consumption; excluding ticket counting and judgment, only carrying the facts on the chain).
    #[derive(Debug, Clone, Serialize)]
    #[serde(rename_all = "camelCase")]
    pub struct LegProposalState {
        #[serde(serialize_with = "nodeon::response::serialize_decimal")]
        pub proposal_id: u128,
        /// 提案种类(2 = 立法)。 / Type of proposal (2 = legislation).
        pub kind: u8,
        /// 阶段(10 院内 / 11 公投 / 12 签署 / 13 会签 / 14 护宪)。 / Stage (10 in-house / 11 referendum / 12 signing / 13 signing / 14 constitutional protection).
        pub stage: u8,
        /// 状态(投票中 / 通过 / 否决)。 / Status (voting / pass / veto).
        pub status: u8,
        /// 常规、重要、特别三类数学规则索引。 / Index of three types of mathematical rules: regular, important and special.
        pub representative_rule: u8,
        /// 当前代表机构索引。 / The current index of the representative institution.
        pub current_body: u32,
        /// 0=代表表决终局，1=继续法律专属程序。 / 0 = represent the end of voting, 1 = continue the exclusive legal procedure.
        pub vote_procedure: u8,
        pub needs_guard: bool,
        /// 代表机构路线（机构 CID）。 / Representative agency route (institution CID).
        pub representative_bodies: Vec<HouseRef>,
        /// 阶段起止块。 / Stage start and end block.
        pub start_block: u32,
        pub end_block: u32,
        pub announcement_end: Option<u32>,
        /// 当前代表机构计票。 / At present, the representative agency counts votes.
        pub representative_tally: VoteTally,
        /// 公投计票(非特别案为 0/0)。 / Vote counting for the referendum (0/0 for non-special cases).
        pub referendum_tally: VoteTally,
    }

    /// 链上 Proposal + 分离元数据 + tally → 只读投影 `LegProposalState`。 / On-chain Proposal + Separate metadata + tally → Read-only projection `LegProposalState`.
    pub fn build_leg_proposal_state(
        proposal_id: u128,
        proposal: &OnChainProposal,
        representative_meta: &OnChainRepresentativeMeta,
        legislation_meta: &OnChainLegislationMeta,
        representative_tally: &OnChainVoteCount32,
        referendum_tally: &OnChainVoteCount64,
    ) -> LegProposalState {
        LegProposalState {
            proposal_id,
            kind: proposal.kind,
            stage: proposal.stage,
            status: proposal.status,
            representative_rule: representative_meta.rule.index(),
            current_body: representative_meta.current_body,
            vote_procedure: representative_meta.procedure.index(),
            needs_guard: legislation_meta.needs_guard,
            representative_bodies: representative_meta
                .route
                .bodies()
                .iter()
                .map(|body| house_ref(&body.cid_number))
                .collect(),
            start_block: proposal.start,
            end_block: proposal.end,
            announcement_end: None,
            representative_tally: VoteTally {
                yes: representative_tally.yes as u64,
                no: representative_tally.no as u64,
            },
            referendum_tally: VoteTally {
                yes: referendum_tally.yes,
                no: referendum_tally.no,
            },
        }
    }

    /// 按明确存储键点查并解码，双 Map 的代表计票同时传入提案 ID 和机构索引。 / Click the clear storage key to check and decode, and the representative votes of the double Map are passed into the proposal ID and the institutional index at the same time.
    async fn fetch_value<V: DecodeAll>(
        pallet: &str,
        item: &str,
        keys: Vec<dynamic::Value>,
        at: [u8; 32],
    ) -> Result<Option<V>, String> {
        let ws_url = chain_url::chain_ws_url()?;
        let client = chain_url::online_client(ws_url.as_str())
            .await
            .map_err(|e| format!("connect chain ws for {pallet}::{item} failed: {e}"))?;
        let storage = client.storage().at(subxt::utils::H256(at));
        let query = dynamic::storage(pallet, item, keys);
        let Some(value) = storage
            .fetch(&query)
            .await
            .map_err(|e| format!("fetch {pallet}::{item} failed: {e}"))?
        else {
            return Ok(None);
        };
        let mut raw = value.encoded();
        V::decode_all(&mut raw)
            .map(Some)
            .map_err(|e| format!("decode {pallet}::{item} failed: {e}"))
    }

    use nodeon::chain_runtime::FinalizedChainView;
    use voteengine::{ProposalPublication, ScheduledCleanup, has_institutional_announcement, institutional_announcement_end};

    pub(crate) const ANNOUNCEMENT_EXPIRED: &str = "提案公告期已结束";

    async fn publication_value<V: DecodeAll>(
        view: &FinalizedChainView, id: u128, item: &str,
    ) -> Result<Option<V>, String> {
        if !view.metadata().pallet_by_name("VoteEngine").is_some_and(|pallet| {
            pallet.storage().is_some_and(|storage| storage.entry_by_name(item).is_some())
        }) {
            // 旧最终块的元数据没有新增的公告存储。
            return Ok(None);
        }
        let address = dynamic::storage("VoteEngine", item, vec![dynamic::Value::u128(id)]);
        view.storage().fetch(&address).await.map_err(|error| error.to_string())?
            .map(|value| V::decode_all(&mut value.encoded())
                .map_err(|error| format!("decode VoteEngine::{item} failed: {error}")))
            .transpose()
    }

    fn visible_announcement_end(
        proposal: &OnChainProposal,
        height: u32,
        deadline: Option<u32>,
        publication: Option<ProposalPublication<u32>>,
    ) -> Result<Option<u32>, String> {
        let end = institutional_announcement_end(
            proposal.kind, proposal.stage, proposal.status,
            proposal.actor_cid_number.is_some(), deadline, publication,
        );
        if end.is_some_and(|end| height >= end) {
            return Err(ANNOUNCEMENT_EXPIRED.into());
        }
        Ok(end)
    }

    async fn legacy_deadline(view: &FinalizedChainView, proposal_id: u128) -> Result<Option<u32>, String> {
        let address = dynamic::storage("VoteEngine", "ScheduledCleanups", Vec::<dynamic::Value>::new());
        let mut tasks = view.storage().iter(address).await.map_err(|error| error.to_string())?;
        let mut deadline = None;
        while let Some(row) = tasks.next().await {
            let row = row.map_err(|error| error.to_string())?;
            let task = ScheduledCleanup::<u32>::decode_all(&mut row.value.encoded())
                .map_err(|error| format!("decode VoteEngine::ScheduledCleanups failed: {error}"))?;
            if task.proposal_id == proposal_id {
                deadline = Some(deadline.map_or(task.cleanup_at, |old: u32| old.min(task.cleanup_at)));
            }
        }
        Ok(deadline)
    }

    /// 单条进度和看板读取共用固定最终块；看板跳过已到期的机构提案。
    pub async fn fetch_proposal_state(proposal_id: u128) -> Result<Option<LegProposalState>, String> {
        read_proposal_state(proposal_id, &FinalizedChainView::connect().await?).await
    }

    pub async fn fetch_proposal_state_at(
        proposal_id: u128,
        at: [u8; 32],
    ) -> Result<Option<LegProposalState>, String> {
        match read_proposal_state(proposal_id, &FinalizedChainView::connect_at(Some(at)).await?).await {
            Err(error) if error == ANNOUNCEMENT_EXPIRED => Ok(None),
            result => result,
        }
    }

    async fn read_proposal_state(
        proposal_id: u128,
        view: &FinalizedChainView,
    ) -> Result<Option<LegProposalState>, String> {
        let at = view.hash();
        let proposal_key = || vec![dynamic::Value::u128(proposal_id)];
        let Some(proposal) =
            fetch_value::<OnChainProposal>("VoteEngine", "Proposals", proposal_key(), at).await?
        else {
            return Ok(None);
        };
        let announcement_end = if has_institutional_announcement::<u32>(
            proposal.kind, proposal.stage, proposal.status,
            proposal.actor_cid_number.is_some(), None,
        ) {
            let publication = publication_value::<ProposalPublication<u32>>(
                view, proposal_id, "ProposalPublications",
            ).await?;
            if matches!(publication, Some(ProposalPublication::CitizenReferendum)) {
                None
            } else {
                let deadline = publication_value::<u32>(
                    view, proposal_id, "InstitutionCleanupDeadline",
                ).await?;
                let mut end = visible_announcement_end(&proposal, view.block_height(), deadline, publication)?;
                if end.is_none() {
                    // 旧分块清理开始后，兼容查询也视为已到期。
                    let address = dynamic::storage(
                        "VoteEngine", "PendingProposalCleanups", proposal_key(),
                    );
                    if view.storage().fetch(&address).await.map_err(|error| error.to_string())?.is_some() {
                        return Err(ANNOUNCEMENT_EXPIRED.into());
                    }
                    let legacy = legacy_deadline(view, proposal_id).await?;
                    end = visible_announcement_end(&proposal, view.block_height(), legacy, publication)?;
                }
                end
            }
        } else {
            None
        };
        let Some(representative_meta) = fetch_value::<OnChainRepresentativeMeta>(
            "LegislateVote",
            "RepresentativeMetas",
            proposal_key(),
            at,
        )
        .await?
        else {
            return Ok(None);
        };
        // 本接口只投影法律提案；纯代表表决没有 LegislationMetas，直接跳过。 / This interface only projects legal proposals; there is no LegislationMetas for pure representative voting, skip directly.
        let Some(legislation_meta) = fetch_value::<OnChainLegislationMeta>(
            "LegislateVote",
            "LegislationMetas",
            proposal_key(),
            at,
        )
        .await?
        else {
            return Ok(None);
        };
        let representative_tally = fetch_value::<OnChainVoteCount32>(
            "LegislateVote",
            "RepresentativeTallies",
            vec![
                dynamic::Value::u128(proposal_id as u128),
                dynamic::Value::u128(representative_meta.current_body as u128),
            ],
            at,
        )
        .await?
        .unwrap_or_default();
        let referendum_tally = fetch_value::<OnChainVoteCount64>(
            "LegislateVote",
            "LegReferendumTally",
            proposal_key(),
            at,
        )
        .await?
        .unwrap_or_default();
        let mut result = build_leg_proposal_state(
            proposal_id,
            &proposal,
            &representative_meta,
            &legislation_meta,
            &representative_tally,
            &referendum_tally,
        );
        result.announcement_end = announcement_end;
        Ok(Some(result))
    }

    /// 代表路线以机构CID和岗位码表达，供冻结席位读取复用同一解码器。 / The representative route is expressed in the institutional CID and job code, so that the frozen seat can be read and reused by the same decoder.
    pub(crate) async fn representative_subjects_at(
        proposal_id: u128,
        at: [u8; 32],
    ) -> Result<Vec<RepresentativeBody>, String> {
        Ok(fetch_value::<OnChainRepresentativeMeta>(
            "LegislateVote",
            "RepresentativeMetas",
            vec![dynamic::Value::u128(proposal_id)],
            at,
        )
        .await?
        .ok_or("代表表决路线缺失")?
        .route
        .bodies())
    }

    /// 当前投票机构由冻结路线确定，法律与任免案共用。
    pub(crate) async fn active_representative_body_at(
        proposal_id: u128, at: [u8; 32],
    ) -> Result<Option<(u32, RepresentativeBody)>, String> {
        let proposal_key = || vec![dynamic::Value::u128(proposal_id)];
        let Some(proposal) =
            fetch_value::<OnChainProposal>("VoteEngine", "Proposals", proposal_key(), at).await?
        else { return Ok(None) };
        if proposal.stage != 10 || proposal.status != 0 {
            return Ok(None);
        }
        let Some(meta) = fetch_value::<OnChainRepresentativeMeta>(
            "LegislateVote", "RepresentativeMetas", proposal_key(), at,
        ).await? else { return Ok(None) };
        let index = u32::from(meta.current_body);
        Ok(meta.route.bodies().get(index as usize).cloned().map(|body| (index, body)))
    }

    #[cfg(test)]
    #[allow(clippy::expect_used, clippy::unwrap_used)]
    mod tests {
        legislation_proposals_tests!(proposals_chain_read_proposal);
    }
}

pub(crate) mod handler {
    //! 处理法律和提案查询，校验机构范围并准备发起和表决签名。 / Handle law and proposal queries, validate institution scope, and prepare initiation and voting signatures.

    use axum::{
        extract::{Path, Query, State},
        http::{HeaderMap, StatusCode},
        response::IntoResponse,
        Json,
    };
    use serde::Deserialize;

    use super::category::{legislation_role, proposable_candidates, LegislationRole};
    use super::chain_read_proposal;
    use crate::law::model::{institution_code_text, LawActionInput, LawView, ProposeLawInput};
    use crate::law::{action, chain_read, service};
    use super::model::ProposalCategory;
    use crate::{api_error, AppState};
    use nodeon::authentication::login::{require_admin_any, AdminAuthContext};
    use nodeon::cid::china::{city_code_by_name, province_code_by_name};
    use nodeon::response::ApiResponse;
    use genesis::cid::code::institution_code_from_str;

    /// 法律列表查询参数；地域由已验证会话派生。 / Legal list query parameters; the region is derived from the verified session.
    #[derive(Debug, Deserialize)]
    #[serde(deny_unknown_fields)]
    #[serde(rename_all = "camelCase")]
    pub(crate) struct LawListQuery {
        pub tier: u8,
    }

    /// 代表机构表决请求体。 / The representative body's voting request body.
    #[derive(Debug, Deserialize)]
    #[serde(deny_unknown_fields)]
    #[serde(rename_all = "camelCase")]
    pub(crate) struct CastRepresentativeVoteInput {
        #[serde(serialize_with = "nodeon::response::serialize_decimal", deserialize_with = "nodeon::response::deserialize_decimal")]
        pub proposal_id: u128,
        #[serde(default)]
        pub voter_role_code: String,
        pub approve: bool,
    }

    /// 管理员层级 → 立法层级(1 国家 / 2 省 / 3 市);非立法层级返回 None。 / Administrator level → Legislative level (1 country / 2 provinces / 3 cities); non-legislative level returns None.
    fn admin_tier(ctx: &AdminAuthContext) -> Option<u8> {
        match ctx.admin_level.as_deref() {
            Some("NATIONAL") => Some(1),
            Some("PROVINCE") => Some(2),
            Some("CITY") => Some(3),
            _ => None,
        }
    }

    /// 已验证会话的省、市名称按现行字典还原原码；法律侧继续按机构 CID 匹配。 / The name of the province and city of the verified session is restored to the original code according to the current dictionary; the legal side continues to match according to the institutional CID.
    fn law_scope(ctx: &AdminAuthContext, tier: u8) -> Result<chain_read::LawScope, String> {
        let own = admin_tier(ctx).ok_or("admin level missing")?;
        if !(own == tier || (own == 1 && tier == 0)) {
            return Err("law tier outside admin scope".into());
        }
        let province_code = if tier >= 2 {
            ctx.scope_province_name
                .as_deref()
                .and_then(province_code_by_name)
                .ok_or("admin province scope missing")?
                .to_string()
        } else {
            String::new()
        };
        let city_code = if tier == 3 {
            ctx.scope_province_name
                .as_deref()
                .zip(ctx.scope_city_name.as_deref())
                .and_then(|(province, city)| city_code_by_name(province, city))
                .ok_or("admin city scope missing")?
                .to_string()
        } else {
            String::new()
        };
        Ok(chain_read::LawScope {
            tier,
            province_code,
            city_code,
        })
    }

    /// 新法地域由原机构 CID 派生并核对会话；修法、废法继续核对目标法律。 / The new law region is derived from the original institution CID and check the conversation; the revision and abolition of the law continue to check the target law.
    fn proposal_scope(
        ctx: &AdminAuthContext,
        input: &ProposeLawInput,
        target_law: Option<&chain_read::OnChainLaw>,
    ) -> Result<chain_read::LawScope, String> {
        let scope = law_scope(ctx, input.tier)?;
        match input.law_action {
            LawActionInput::Enact => {
                let region = genesis::genesis::LawRegion::from_cid(
                    input.tier,
                    ctx.institution_cid_number.as_bytes(),
                )?;
                let expected = genesis::genesis::LawRegion::from_codes(
                    input.tier,
                    scope.province_code.as_bytes(),
                    scope.city_code.as_bytes(),
                )?;
                if region != expected {
                    return Err("law outside admin scope".into());
                }
            }
            LawActionInput::Amend | LawActionInput::Repeal => {
                let law_id = input
                    .law_id
                    .ok_or(service::LegislationError::MissingLawId.code())?;
                target_law
                    .filter(|law| law.law_id == law_id && chain_read::law_matches_scope(law, &scope))
                    .ok_or("law outside admin scope")?;
            }
        }
        Ok(scope)
    }

    /// GET /api/onstate/legislation/laws?tier= —— 本级已生效/在册法律列表。 / GET /api/onstate/legislation/laws? Tier= —— This level has taken effect/a list of registered laws.
    pub(crate) async fn list_laws(
        State(state): State<AppState>,
        headers: HeaderMap,
        Query(query): Query<LawListQuery>,
    ) -> impl IntoResponse {
        let ctx = match require_admin_any(&state, &headers) {
            Ok(ctx) => ctx,
            Err(response) => return response,
        };
        let scope = match law_scope(&ctx, query.tier) {
            Ok(scope) => scope,
            Err(error) => return api_error(StatusCode::FORBIDDEN, 1003, &error),
        };
        let laws = match chain_read::list_laws_by_scope(&scope).await {
            Ok(v) => v,
            Err(err) => return api_error(StatusCode::BAD_GATEWAY, 5002, err.as_str()),
        };
        Json(ApiResponse {
            code: 0,
            message: "ok".to_string(),
            data: build_law_views(laws).await,
        })
        .into_response()
    }

    /// 一条可发起候选(前端发起菜单渲染用)。 / A candidate that can be initiated (for front-end initiation menu rendering).
    #[derive(serde::Serialize)]
    #[serde(rename_all = "camelCase")]
    struct ProposableCandidateDto {
        category: ProposalCategory,
        tier: u8,
        vote_types: Vec<u8>,
    }

    /// GET /api/onstate/legislation/proposable —— 本机构可发起的提案候选(category×tier×voteTypes)。 / GET /api/onstate/legislation/proposable - Proposal candidates (category×tier×voteTypes) that can be launched by this institution.
    ///
    /// 发起菜单单源自后端 `category::proposable_candidates`(参议会/非立法机构返回空); / The initiation menu comes from the back-end `category::proposable_candidates` (senator/non-legislative body returns empty);
    /// 前端据此渲染可选立法动作与表决类型,不复刻分类逻辑。 / The front-end renders optional legislative actions and voting types according to this, and does not reproduce the classification logic.
    pub(crate) async fn list_proposable(
        State(state): State<AppState>,
        headers: HeaderMap,
    ) -> impl IntoResponse {
        let ctx = match require_admin_any(&state, &headers) {
            Ok(v) => v,
            Err(resp) => return resp,
        };
        let candidates: Vec<ProposableCandidateDto> = proposable_candidates(&ctx.institution_code)
            .into_iter()
            .map(|c| ProposableCandidateDto {
                category: c.category,
                tier: c.tier,
                vote_types: c.vote_types,
            })
            .collect();
        Json(ApiResponse {
            code: 0,
            message: "ok".to_string(),
            data: candidates,
        })
        .into_response()
    }

    /// GET /api/onstate/legislation/laws/mine —— 本节点绑定机构层级/辖区的全部法律(会话派生 scope,前端不传码)。 / GET /api/onstate/legislation/laws/mine - This node binds all the laws of the institutional hierarchy/jurisdiction (session derivation scope, front-end does not transmit code).
    ///
    /// 国家级并入宪法与国家法律；省/市用原省代码和省内市编号匹配机构 CID。 / The national level is merged into the constitution and the national law; the provincial/city uses the original provincial code and the provincial city number to match the agency CID.
    /// 范围始终取会话与机构 CID，不接受前端地域占位值。 / The scope always takes the session and institution CID, and does not accept the front-end geographical occupying value.
    pub(crate) async fn list_my_laws(
        State(state): State<AppState>,
        headers: HeaderMap,
    ) -> impl IntoResponse {
        let ctx = match require_admin_any(&state, &headers) {
            Ok(v) => v,
            Err(resp) => return resp,
        };
        let Some(admin_tier) = admin_tier(&ctx) else {
            return api_error(StatusCode::FORBIDDEN, 1003, "admin level missing");
        };
        let tiers: &[u8] = match admin_tier {
            1 => &[0, 1], // 宪法 + 国家法律 / Constitution + National Law
            2 => &[2],
            3 => &[3],
            _ => &[],
        };
        let mut laws: Vec<chain_read::OnChainLaw> = Vec::new();
        for &tier in tiers {
            let scope = match law_scope(&ctx, tier) {
                Ok(scope) => scope,
                Err(error) => return api_error(StatusCode::FORBIDDEN, 1003, &error),
            };
            match chain_read::list_laws_by_scope(&scope).await {
                Ok(v) => laws.extend(v),
                Err(err) => return api_error(StatusCode::BAD_GATEWAY, 5002, err.as_str()),
            }
        }
        Json(ApiResponse {
            code: 0,
            message: "ok".to_string(),
            data: build_law_views(laws).await,
        })
        .into_response()
    }

    /// 逐部法律取办理端展示版本 → `LawView` 列表(`list_laws` / `list_my_laws` 共用)。 / One by one, take the processing terminal display version → `LawView` list (`list_laws` / `list_my_laws` shared).
    async fn build_law_views(laws: Vec<chain_read::OnChainLaw>) -> Vec<LawView> {
        let mut views = Vec::with_capacity(laws.len());
        let immutable_article_numbers = if laws.iter().any(|law| law.tier == 0) {
            chain_read::fetch_immutable_article_numbers()
                .await
                .unwrap_or_default()
        } else {
            Vec::new()
        };
        for law in laws {
            let Some(version_id) = chain_read::operator_display_version(&law) else {
                continue;
            };
            if let Ok(Some(version)) = chain_read::fetch_law_version(law.law_id, version_id).await {
                let version_label = chain_read::fetch_law_version_label(law.law_id, version_id)
                    .await
                    .unwrap_or_default();
                views.push(chain_read::build_law_view(
                    &law,
                    &version,
                    version_label.as_ref(),
                    &immutable_article_numbers,
                ));
            }
        }
        views
    }

    /// GET /api/onstate/legislation/laws/{law_id} —— 单部法律办理端展示版本全文。 / GET /api/onstate/legislation/laws/{law_id} - The full text of the single legal processing terminal display version.
    pub(crate) async fn law(
        State(state): State<AppState>,
        headers: HeaderMap,
        Path(law_id): Path<u64>,
    ) -> impl IntoResponse {
        if let Err(resp) = require_admin_any(&state, &headers) {
            return resp;
        }
        let law = match chain_read::fetch_law(law_id).await {
            Ok(Some(v)) => v,
            Ok(None) => return api_error(StatusCode::NOT_FOUND, 1004, "law not found"),
            Err(err) => return api_error(StatusCode::BAD_GATEWAY, 5002, err.as_str()),
        };
        let Some(version_id) = chain_read::operator_display_version(&law) else {
            return api_error(StatusCode::NOT_FOUND, 1004, "law version not found");
        };
        let version = match chain_read::fetch_law_version(law.law_id, version_id).await {
            Ok(Some(v)) => v,
            Ok(None) => return api_error(StatusCode::NOT_FOUND, 1004, "law version not found"),
            Err(err) => return api_error(StatusCode::BAD_GATEWAY, 5002, err.as_str()),
        };
        let version_label = match chain_read::fetch_law_version_label(law.law_id, version_id).await {
            Ok(v) => v,
            Err(err) => return api_error(StatusCode::BAD_GATEWAY, 5002, err.as_str()),
        };
        let immutable_article_numbers = if law.tier == 0 {
            match chain_read::fetch_immutable_article_numbers().await {
                Ok(v) => v,
                Err(err) => return api_error(StatusCode::BAD_GATEWAY, 5002, err.as_str()),
            }
        } else {
            Vec::new()
        };
        Json(ApiResponse {
            code: 0,
            message: "ok".to_string(),
            data: chain_read::build_law_view(
                &law,
                &version,
                version_label.as_ref(),
                &immutable_article_numbers,
            ),
        })
        .into_response()
    }

    /// GET /api/onstate/legislation/proposals/{proposal_id} —— 提案进度只读投影。 / GET /api/onstate/legislation/proposals/{proposal_id} - Proposal progress read-only projection.
    pub(crate) async fn get_proposal_state(
        State(state): State<AppState>,
        headers: HeaderMap,
        Path(proposal_id): Path<u128>,
    ) -> impl IntoResponse {
        if let Err(resp) = require_admin_any(&state, &headers) {
            return resp;
        }
        match chain_read_proposal::fetch_proposal_state(proposal_id).await {
            Ok(Some(state)) => Json(ApiResponse {
                code: 0,
                message: "ok".to_string(),
                data: state,
            })
            .into_response(),
            Ok(None) => api_error(StatusCode::NOT_FOUND, 1004, "proposal not found"),
            Err(err) if err == chain_read_proposal::ANNOUNCEMENT_EXPIRED =>
                api_error(StatusCode::GONE, 1005, chain_read_proposal::ANNOUNCEMENT_EXPIRED),
            Err(err) => api_error(StatusCode::BAD_GATEWAY, 5002, err.as_str()),
        }
    }

    /// POST /api/onstate/legislation/propose —— 发起法律案，返回统一链签名准备结果。 / POST /api/onstate/legislation/propose: initiate a legislative proposal and return the unified chain-signing preparation result.
    pub(crate) async fn propose_legislation(
        State(state): State<AppState>,
        headers: HeaderMap,
        Json(mut input): Json<ProposeLawInput>,
    ) -> impl IntoResponse {
        let ctx = match require_admin_any(&state, &headers) {
            Ok(v) => v,
            Err(resp) => return resp,
        };
        let Some(proposer_code) = institution_code_from_str(&ctx.institution_code) else {
            return api_error(StatusCode::FORBIDDEN, 1003, "unknown institution code");
        };
        if admin_tier(&ctx).is_none() {
            return api_error(StatusCode::FORBIDDEN, 1003, "admin level missing");
        }
        // ② 本机构能否发起该表决类型；层级及目标法律地域由 proposal_scope 校验， / 2 Whether the institution can initiate the voting type; the hierarchy and target legal region shall be verified by proposal_scope,
        //    故此处只判 vote_type 成员,放行国家级修宪(tier 0)。 / Therefore, only vote_type members are sentenced here, and the national constitutional amendment (tier 0) is released.
        let can_propose = proposable_candidates(&ctx.institution_code)
            .iter()
            .any(|c| c.vote_types.contains(&input.vote_type));
        if !can_propose {
            return api_error(
                StatusCode::FORBIDDEN,
                1003,
                "institution cannot propose this legislation",
            );
        }
        let target_law = match input.law_action {
            LawActionInput::Enact => None,
            LawActionInput::Amend | LawActionInput::Repeal => {
                let Some(law_id) = input.law_id else {
                    return api_error(
                        StatusCode::UNPROCESSABLE_ENTITY,
                        2001,
                        service::LegislationError::MissingLawId.code(),
                    );
                };
                match chain_read::fetch_law(law_id).await {
                    Ok(law) => law,
                    Err(error) => return api_error(StatusCode::BAD_GATEWAY, 5002, &error),
                }
            }
        };
        let action_code = action::propose_action(input.law_action);
        let requested = input.proposer_role_code.trim();
        let ctx = match nodeon::authentication::login::select_permission_role(
            &state, &ctx, Some(entitybase::business_action::MODULE_LEGISLATION_YUAN),
            Some(action_code), (!requested.is_empty()).then_some(requested),
        ).await {
            Ok(ctx) => ctx,
            Err(response) => return response,
        };
        let Some(role) = ctx.role() else {
            return api_error(StatusCode::FORBIDDEN, 1003, "没有当前有效发起岗位");
        };
        input.proposer_role_code = role.code.clone();
        let scope = match proposal_scope(&ctx, &input, target_law.as_ref()) {
            Ok(scope) => scope,
            Err(error) => return api_error(StatusCode::FORBIDDEN, 1003, &error),
        };
        let chain_read::LawScope {
            province_code,
            city_code,
            ..
        } = scope;
        // 发起 CID 直接使用登录绑定；其他路由机构继续按原路由和省、市字符串唯一查询。 / Initiate CID directly using login binding; other routing institutions continue to query according to the original route and provincial and municipal strings.
        let db_state = state.clone();
        let resolve_cid_number = move |code: &[u8; 4]| {
            chain_read::resolve_institution_cid_number(
                &db_state.db,
                &institution_code_text(code),
                &province_code,
                &city_code,
            )
        };
        // 链上写(PasskeyColdSign 档):会话 + passkey + 钱包冷签,三者缺一不可。 / On-chain writing (PasskeyColdSign file): session + passkey + wallet cold signature, one of the three is indispensable.
        // passkey 凭证向下传给冷签会话创建入口,由类型保证这一步不会被跳过。 / The passkey credentials are sent down to the cold signature session creation entrance, and the type ensures that this step will not be skipped.
        let passkey = match nodeon::authentication::passkey::require_passkey_assertion(
            &state,
            &headers,
            ctx.account_id.as_str(),
        ) {
            Ok(proof) => proof,
            Err(resp) => return resp,
        };
        match action::prepare_propose_law_sign(
            &state,
            &input,
            proposer_code,
            ctx.account_id.as_str(),
            ctx.institution_cid_number.as_str(),
            resolve_cid_number,
            &passkey,
        )
        .await
        {
            Ok(output) => Json(ApiResponse {
                code: 0,
                message: "ok".to_string(),
                data: output,
            })
            .into_response(),
            Err(resp) => resp,
        }
    }

    /// POST /api/onstate/legislation/representative-vote —— 当前代表机构表决。 / POST /api/onstate/legislation/representative-vote - The current vote of the representative body.
    pub(crate) async fn cast_representative_vote(
        State(state): State<AppState>,
        headers: HeaderMap,
        Json(input): Json<CastRepresentativeVoteInput>,
    ) -> impl IntoResponse {
        let ctx = match require_admin_any(&state, &headers) {
            Ok(v) => v,
            Err(resp) => return resp,
        };
        // 只有当前制度允许参加代表表决的机构可投；仅提案机构不可投。 / Only the institutions that participate in the representative vote in the current system can vote; only the proposing body cannot vote.
        let can_vote = matches!(
            legislation_role(&ctx.institution_code),
            Some(LegislationRole::ProposerHouse | LegislationRole::ReviewHouse)
        );
        if !can_vote {
            return api_error(
                StatusCode::FORBIDDEN,
                1003,
                "institution cannot cast representative vote",
            );
        }
        let role = match action::representative_role(&ctx, input.proposal_id, &input.voter_role_code).await {
            Ok(role) => role,
            Err(response) => return response,
        };
        // 链上写(PasskeyColdSign 档):会话 + passkey + 钱包冷签,三者缺一不可。 / On-chain writing (PasskeyColdSign file): session + passkey + wallet cold signature, one of the three is indispensable.
        let passkey = match nodeon::authentication::passkey::require_passkey_assertion(
            &state,
            &headers,
            ctx.account_id.as_str(),
        ) {
            Ok(proof) => proof,
            Err(resp) => return resp,
        };
        match action::prepare_representative_vote_sign(
            &state,
            input.proposal_id,
            &role,
            input.approve,
            ctx.account_id.as_str(),
            ctx.institution_cid_number.as_str(),
            &passkey,
        )
        .await
        {
            Ok(output) => Json(ApiResponse {
                code: 0,
                message: "ok".to_string(),
                data: output,
            })
            .into_response(),
            Err(resp) => resp,
        }
    }

    #[cfg(test)]
    #[allow(clippy::unwrap_used)]
    mod scope_tests {
        legislation_proposals_tests!(proposals_handler_scope_tests);
    }
}

pub(crate) mod model {
    //! 定义立法提案分类和共用枚举。 / Define the classification and common enumeration of legislative proposals.

    use serde::{Deserialize, Serialize};

    /// 提案类型(可扩展维度)。 / Proposal type (extensible dimension).
    ///
    /// onstate 侧的提案分类维度,决定走哪条提案数据模板与提交链路。 / Onstate's proposal classification dimension, decide which proposal data template and submission link to follow.
    /// - `Law` 映射链端 `voteengine::PROPOSAL_KIND_LEGISLATION`(本轮实现); / - `Law` mapping chain end `voteengine::PROPOSAL_KIND_LEGISLATION` (this round of implementation);
    /// - `Personnel` / `Budget` 为未来链端新增提案种类预留,本轮只定义结构、不接链。 / - `Personnel` / `Budget` is reserved for the new proposal type of the future chain. This round only defines the structure and does not connect the chain.
    // Phase 0 落地并单测;Phase 1 起由 `category::proposable_candidates` 与 `onstate/legislation/laws/propose.rs` 消费。 / Phase 0 landing and single test; from Phase 1, it is consumed by `category::proposable_candidates` and `onstate/legislation/laws/propose.rs`.
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
    #[serde(rename_all = "snake_case")]
    pub(crate) enum ProposalCategory {
        /// 法律案:章>节>条>款;5 种表决;立法机关发起(本轮实现)。 / Legal case: chapter>section>article>section; 5 kinds of voting; initiated by the legislature (this round is realized).
        Law,
        /// 任免案:任免职书;常规案(默认)/重要案(升级);政府发起(预留)。 / Appointment and dismissal case: appointment and dismissal letter; regular case (default)/important case (escalation); government initiated (retended).
        Personnel,
        /// 预算案:类>款>项>目;常规案;政府发起(预留)。 / Budget: Category>Item>Item>Item; Regular Plan; Government Initiation (Reseration).
        Budget,
    }

    #[allow(dead_code)] // as_u8 预留:Phase 1+ 提交层映射链端 PROPOSAL_KIND_* 时消费。 / as_u8 Reserve: Phase 1+ Submission Layer Mapping Chain PROPOSAL_KIND_* Consumption.
    impl ProposalCategory {
        /// onstate 侧提案类型序号(0 法律 / 1 任免 / 2 预算)。 / Onstate-side proposal type serial number (0 law / 1 appointment and dismissal / 2 budget).
        ///
        /// 这是 onstate 维度序号,**非**链端 `PROPOSAL_KIND_*`;链端提案种类的映射 / This is the onstate dimension serial number, **non-** chain end `PROPOSAL_KIND_*`; mapping of chain end proposal types
        /// 在提交层(Phase 1+)处理,法律案对应 `PROPOSAL_KIND_LEGISLATION`。 / Handled at the submission layer (Phase 1+), the legal case corresponds to `PROPOSAL_KIND_LEGISLATION`.
        pub(crate) fn as_u8(&self) -> u8 {
            match self {
                ProposalCategory::Law => 0,
                ProposalCategory::Personnel => 1,
                ProposalCategory::Budget => 2,
            }
        }
    }

    #[cfg(test)]
    #[allow(clippy::expect_used, clippy::unwrap_used)]
    mod tests {
        legislation_proposals_tests!(proposals);
    }
}
