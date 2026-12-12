//! 组织法律提案、表决、签署及链上法律读取。 / Organize legal proposals, voting, signing and on-chain legal reading.

#[cfg(test)]
#[macro_use]
#[path = "tests/laws.rs"]
mod test_sources;

pub(crate) mod action {
    //! 为法律提案和代表表决构造统一冷签会话并复核提交权限。 / Construct a unified cold signature session and review the submission authority for legal proposals and representative voting.

    use super::model::{LawActionInput, ProposeLawInput};
    use super::service::{build_propose_law_call, build_representative_vote_call};
    use crate::{api_error, AppState};
    use axum::http::StatusCode;
    use axum::response::Response;
    use chrono::{Duration, Utc};
    use onchina::authentication::passkey::PasskeyProof;
    use onchina::institutions::ChainCall;
    use onchina::transactions::session::{ChainSignSession, SESSION_TTL_SECS};
    use serde::Serialize;
    use serde_json::{json, Value};
    use uuid::Uuid;

    pub(crate) const PURPOSE_LEGISLATION_PROPOSE: &str = "LEGISLATION_PROPOSE";
    pub(crate) const PURPOSE_LEGISLATION_REPRESENTATIVE_VOTE: &str = "LEGISLATION_REPRESENTATIVE_VOTE";

    /// 一次立法链签名会话的完整描述。 / A complete description of a legislative chain signature session.
    ///
    /// 把「请求前缀 / 用途 / 发起管理员 / 归属机构 / 待签链调用 / 操作上下文」收成一体, / Combine the "request prefix / purpose / initiating administrator / affiliation agency / pending chain call / operation context" into one,
    /// 避免 `prepare_legislation_sign` 变成长参数列表——那样既容易在调用点串位, / Avoid `prepare_legislation_sign` becoming a long parameter list - so that it is easy to string at the call point,
    /// 也会触发 `clippy::too_many_arguments`(手写函数不走 FRAME ABI 豁免)。 / It will also trigger `clippy::too_many_arguments` (handwritten functions do not follow FRAME ABI exemption).
    struct LegislationSignRequest<'a> {
        /// request_id 前缀,区分提案与表决两类会话。 / The prefix request_id distinguishes between proposals and voting sessions.
        request_prefix: &'a str,
        /// 会话用途常量,落库后决定 submit 阶段的投影分支。 / The projection branch of the submit stage is decided after the session use constant.
        purpose: &'a str,
        /// 发起管理员的钱包账户 account_id。 / Initiate the administrator's wallet account account_id.
        account_id: &'a str,
        /// 发起机构 CID。 / The initiator CID.
        institution_cid_number: &'a str,
        /// 待冷签的链调用(call_data + 动作码)。 / Chain call to be cold signed (call_data + action code).
        chain: ChainCall,
        /// 落库的业务上下文,供 submit 阶段还原操作语义。 / The business context of the library is for the submission stage to restore the operation semantics.
        operation_context: Value,
    }

    /// 所有立法链交易 prepare 接口统一返回请求编号和请求二维码载荷。 / All legislative chain transaction prepare interfaces uniformly return the request number and request QR code load.
    #[derive(Debug, Serialize)]
    #[serde(rename_all = "camelCase")]
    pub(crate) struct LegislationSignOutput {
        request_id: String,
        sign_request: String,
    }

    pub(crate) fn propose_action(action: LawActionInput) -> u32 {
        use entitybase::business_action::*;
        match action {
            LawActionInput::Enact => ACTION_ENACT_LAW,
            LawActionInput::Amend => ACTION_AMEND_LAW,
            LawActionInput::Repeal => ACTION_REPEAL_LAW,
        }
    }

    /// 代表表决沿用提案当前院次的冻结席位及当前钱包绑定。 / Read the proposal's current frozen representative seat and current wallet binding.
    pub(crate) async fn representative_role(
        ctx: &onchina::authentication::login::AdminAuthContext,
        proposal_id: u128,
        requested: &str,
    ) -> Result<String, Response> {
        use crate::display::chain_read::{BallotKey, fetch_frozen_seats, fetch_representative_ballots};
        use crate::chain_read_proposal::{fetch_proposal_state_at, representative_subjects_at};
        let unavailable = |error: String| {
            tracing::warn!(%error, "legislative vote read failed");
            api_error(StatusCode::BAD_GATEWAY, 5002, "表决链状态读取失败")
        };
        let forbidden = || api_error(StatusCode::FORBIDDEN, 1003, "没有当前院次的有效冻结席位");
        let view = onchina::chain_runtime::FinalizedChainView::connect().await.map_err(unavailable)?;
        let at = view.hash();
        let state = fetch_proposal_state_at(proposal_id, at).await.map_err(unavailable)?
            // 立法代表表决阶段为 10，投票中状态为 0。 / Legislative representative voting is stage 10 with voting status 0.
            .filter(|state| state.stage == 10 && state.status == 0).ok_or_else(forbidden)?;
        let subjects = representative_subjects_at(proposal_id, at).await.map_err(unavailable)?;
        let subject = subjects.get(state.current_body as usize)
            .filter(|subject| subject.cid_number == ctx.institution_cid_number.as_bytes())
            .ok_or_else(forbidden)?;
        let role = std::str::from_utf8(&subject.role_code).map_err(|err| unavailable(err.to_string()))?;
        if !requested.trim().is_empty() && requested.trim() != role {
            return Err(forbidden());
        }
        let wallet = onchina::parse_account_id_bytes(&ctx.account_id).ok_or_else(forbidden)?;
        let bound = onchina::chain_identity::read_personal_wallet_at(&view.storage(), wallet)
            .await.map_err(unavailable)?;
        if bound.is_none_or(|(cid, _)| cid != ctx.person_cid) {
            return Err(forbidden());
        }
        let body = u32::from(state.current_body);
        let seats = fetch_frozen_seats(proposal_id, body, &ctx.institution_cid_number, role, at)
            .await.map_err(unavailable)?;
        if !seats.iter().any(|seat| seat.person_cid == ctx.person_cid) {
            return Err(forbidden());
        }
        let ballots = fetch_representative_ballots(proposal_id, body, at).await.map_err(unavailable)?;
        if ballots.contains_key(&BallotKey {
            proposal_id, body_index: body, role_code: role.to_owned(),
            institution_cid_number: ctx.institution_cid_number.clone(), person_cid: ctx.person_cid.clone(),
        }) {
            return Err(api_error(StatusCode::CONFLICT, 1007, "该席位已表决"));
        }
        Ok(role.to_owned())
    }

    /// 登录绑定 CID 同时用于链调用发起机构和签名会话归属；其他路由机构沿用唯一查询。 / The login-bound CID identifies both the institution initiating a chain call and the owner of its signing session; other routed institutions use the single authoritative query.
    pub(crate) async fn prepare_propose_law_sign(
        state: &AppState,
        input: &ProposeLawInput,
        proposer_code: [u8; 4],
        account_id: &str,
        institution_cid_number: &str,
        resolve_cid_number: impl Fn(&[u8; 4]) -> Option<String>,
        passkey: &PasskeyProof,
    ) -> Result<LegislationSignOutput, Response> {
        let chain = build_propose_law_call(
            input,
            proposer_code,
            institution_cid_number,
            resolve_cid_number,
        )
        .map_err(|error| api_error(StatusCode::UNPROCESSABLE_ENTITY, 2001, error.code()))?;
        prepare_legislation_sign(
            state,
            LegislationSignRequest {
                request_prefix: "leg-propose",
                purpose: PURPOSE_LEGISLATION_PROPOSE,
                account_id,
                institution_cid_number,
                chain,
                operation_context: json!({
                    "tier": input.tier,
                    "vote_type": input.vote_type,
                    "proposer_role_code": input.proposer_role_code,
                    "action_code": propose_action(input.law_action),
                }),
            },
            passkey,
        )
        .await
    }

    /// 准备代表机构表决签名会话。 / Prepare the signature session for the vote of the representative institution.
    pub(crate) async fn prepare_representative_vote_sign(
        state: &AppState,
        proposal_id: u128,
        voter_role_code: &str,
        approve: bool,
        account_id: &str,
        institution_cid_number: &str,
        passkey: &PasskeyProof,
    ) -> Result<LegislationSignOutput, Response> {
        prepare_legislation_sign(
            state,
            LegislationSignRequest {
                request_prefix: "leg-representative-vote",
                purpose: PURPOSE_LEGISLATION_REPRESENTATIVE_VOTE,
                account_id,
                institution_cid_number,
                chain: build_representative_vote_call(proposal_id, voter_role_code, approve),
                operation_context: json!({
                    "proposal_id": proposal_id.to_string(),
                    "voter_role_code": voter_role_code,
                    "approve": approve,
                }),
            },
            passkey,
        )
        .await
    }

    /// 统一读取实时 nonce/runtime/创世哈希，保存短期会话并生成完整审阅载荷。 / Read the real-time nonce/runtime/Genesis hash uniformly, save the short-term session and generate a complete review load.
    async fn prepare_legislation_sign(
        state: &AppState,
        request: LegislationSignRequest<'_>,
        passkey: &PasskeyProof,
    ) -> Result<LegislationSignOutput, Response> {
        let LegislationSignRequest {
            request_prefix,
            purpose,
            account_id,
            institution_cid_number,
            chain,
            operation_context,
        } = request;
        let prepared = onchina::chain_submit::prepare_signing(&chain.call_data, account_id)
            .await
            .map_err(|error| {
                tracing::error!(error = %error, purpose, "prepare legislation signing failed");
                api_error(
                    StatusCode::BAD_GATEWAY,
                    5002,
                    "链签名载荷准备失败(链不可用)",
                )
            })?;
        let issued_at = Utc::now();
        let expires_at = issued_at + Duration::seconds(SESSION_TTL_SECS);
        let request_id = format!("{request_prefix}-{}", Uuid::new_v4());
        let sign_request = onchina::qr::build_sign_request_bytes(
            request_id.as_str(),
            issued_at.timestamp(),
            expires_at.timestamp(),
            account_id,
            &prepared.payload,
            chain.action,
        )?;
        let mut context = json!({"cid_number": institution_cid_number, "operation": operation_context});
        if let Some(role) = context["operation"]["proposer_role_code"].as_str().map(str::to_owned) {
            context["actor_role_code"] = json!(role);
        }
        let session = ChainSignSession {
            request_id: request_id.clone(),
            purpose: purpose.to_string(),
            account_id: account_id.to_string(),
            call_data: chain.call_data,
            nonce: prepared.nonce,
            signing_hash: prepared.signing_hash_hex,
            context,
            expires_at,
            consumed_at: None,
        };
        state
            .db
            .insert_chain_sign_session(&session, passkey, institution_cid_number)
            .map_err(|error| {
                tracing::error!(error = %error, purpose, "insert legislation chain sign session failed");
                api_error(
                    StatusCode::INTERNAL_SERVER_ERROR,
                    5001,
                    "立法链签名会话保存失败",
                )
            })?;
        Ok(LegislationSignOutput {
            request_id,
            sign_request,
        })
    }

    /// 共用提交管道调用原立法授权复核，未改变发起或代表机构表决规则。 / The shared submission pipeline calls the original legislative authorization review, and does not change the voting rules of the initiator or representative body.
    pub(crate) async fn recheck_module_submit(
        state: &AppState,
        ctx: &onchina::authentication::login::AdminAuthContext,
        session: &onchina::transactions::session::ChainSignSession,
    ) -> Result<(), Response> {
        let session_cid_number = session
            .context
            .get("cid_number")
            .and_then(|value| value.as_str())
            .unwrap_or_default();
        let authorized = session_cid_number == ctx.institution_cid_number
            && match session.purpose.as_str() {
                crate::law::action::PURPOSE_LEGISLATION_PROPOSE => {
                    let vote_type = session
                        .context
                        .get("operation")
                        .and_then(|value| value.get("vote_type"))
                        .and_then(|value| value.as_u64())
                        .and_then(|value| u8::try_from(value).ok());
                    vote_type.is_some_and(|vote_type| {
                        crate::category::proposable_candidates(&ctx.institution_code)
                            .iter()
                            .any(|candidate| candidate.vote_types.contains(&vote_type))
                    })
                }
                crate::law::action::PURPOSE_LEGISLATION_REPRESENTATIVE_VOTE => {
                    matches!(
                        crate::category::legislation_role(&ctx.institution_code),
                        Some(
                            crate::category::LegislationRole::ProposerHouse
                                | crate::category::LegislationRole::ReviewHouse
                        )
                    )
                }
                _ => false,
            };
        if !authorized {
            return Err(api_error(
                StatusCode::FORBIDDEN,
                1003,
                "当前机构无权提交该立法链交易",
            ));
        }
        let operation = &session.context["operation"];
        if session.purpose == PURPOSE_LEGISLATION_PROPOSE {
            let role = operation["proposer_role_code"].as_str().ok_or_else(|| {
                api_error(StatusCode::FORBIDDEN, 1003, "原发起岗位缺失")
            })?;
            let action = operation["action_code"].as_u64().and_then(|code| u32::try_from(code).ok())
                .ok_or_else(|| api_error(StatusCode::FORBIDDEN, 1003, "原提案动作缺失"))?;
            onchina::authentication::login::select_permission_role(
                state, ctx, Some(entitybase::business_action::MODULE_LEGISLATION_YUAN),
                Some(action), Some(role),
            ).await?;
        } else {
            let proposal = operation["proposal_id"].as_str().and_then(|id| id.parse::<u128>().ok())
                .ok_or_else(|| api_error(StatusCode::FORBIDDEN, 1003, "原表决提案缺失"))?;
            let role = operation["voter_role_code"].as_str()
                .ok_or_else(|| api_error(StatusCode::FORBIDDEN, 1003, "原表决席位缺失"))?;
            representative_role(ctx, proposal, role).await?;
        }
        Ok(())
    }
}
pub(crate) mod chain_propose {
    //! 编码制定、修改和废止法律提案的裸SCALE调用。 / CODE THE BARE SCALE CALL FOR FORMULATING, MODIFYING AND ABOLINING LEGAL PROPOSALS.

    use codec::{Compact, Decode, Encode};
    use onchina::institutions::{chain_action_code, ChainCall};
    use primitives::genesis::LawRegion;

    /// Legislation pallet 在 construct_runtime 的索引。 / The index of Legislation pallet in construct_runtime.
    pub const LEGISLATION_YUAN_PALLET_INDEX: u8 = 25;
    /// propose_enact_law 的调用索引。 / `propose_enact_law` call index。
    pub const PROPOSE_ENACT_LAW_CALL_INDEX: u8 = 0;
    /// propose_amend_law 的调用索引。 / `propose_amend_law` call index。
    pub const PROPOSE_AMEND_LAW_CALL_INDEX: u8 = 1;
    /// propose_repeal_law 的调用索引。 / `propose_repeal_law` call index。
    pub const PROPOSE_REPEAL_LAW_CALL_INDEX: u8 = 2;

    // 章>节>条>款 SCALE 镜像:`Vec` 与链端 `BoundedVec` SCALE 同布局,字段顺序锁死链端 / Chapter>Section>Article>Scodem SCALE Mirror Image: `Vec` is the same layout as the chain end `BoundedVec` SCALE, and the field order is locked at the chain end
    // `legislation` 的 `Chapter/Section/Article/Clause`（定义见 runtime/public/legislation/src/lib.rs）。 / the legislation Chapter/Section/Article/Clause types defined in runtime/public/legislation/src/lib.rs.
    /// 款(最末层正文)。 / (The last text).
    #[derive(Debug, Clone, PartialEq, Eq, Encode, Decode)]
    pub struct ClauseArg {
        pub number: u32,
        pub text: Vec<u8>,
        pub text_en: Option<Vec<u8>>,
    }
    /// 条(目录 + 正文 + 款列表)。 / Article (table of contents + text + list of paragraphs).
    #[derive(Debug, Clone, PartialEq, Eq, Encode, Decode)]
    pub struct ArticleArg {
        pub number: u32,
        pub title: Vec<u8>,
        pub title_en: Option<Vec<u8>>,
        pub body: Vec<u8>,
        pub body_en: Option<Vec<u8>>,
        pub clauses: Vec<ClauseArg>,
    }
    /// 节(目录 + 条列表)。 / Section (table of contents + list of bars).
    #[derive(Debug, Clone, PartialEq, Eq, Encode, Decode)]
    pub struct SectionArg {
        pub number: u32,
        pub title: Vec<u8>,
        pub title_en: Option<Vec<u8>>,
        pub articles: Vec<ArticleArg>,
    }
    /// 章(目录 + 节列表)。 / Chapter (Table of Contents + Section List).
    #[derive(Debug, Clone, PartialEq, Eq, Encode, Decode)]
    pub struct ChapterArg {
        pub number: u32,
        pub title: Vec<u8>,
        pub title_en: Option<Vec<u8>>,
        pub sections: Vec<SectionArg>,
    }

    /// `Vec<u8>`:`Compact<u32>` 长度前缀 + 原始字节。 / `Vec<u8>`:`Compact<u32>` Length prefix + original byte.
    fn encode_bytes(out: &mut Vec<u8>, bytes: &[u8]) {
        out.extend(Compact(bytes.len() as u32).encode());
        out.extend_from_slice(bytes);
    }

    /// `Option<Vec<u8>>`:0x00 None / 0x01 + `Vec<u8>`。
    fn encode_opt_bytes(out: &mut Vec<u8>, bytes: Option<&[u8]>) {
        match bytes {
            None => out.push(0x00),
            Some(b) => {
                out.push(0x01);
                encode_bytes(out, b);
            }
        }
    }

    /// `houses: Vec<CidNumber>`:`Compact<u32>` 数量前缀 + 各 CID 字节向量。 / `houses: Vec<CidNumber>`:`Compact<u32>` quantity prefix + each CID byte vector.
    fn encode_houses(out: &mut Vec<u8>, houses: &[Vec<u8>]) {
        out.extend(Compact(houses.len() as u32).encode());
        for cid_number in houses {
            encode_bytes(out, cid_number);
        }
    }

    /// `chapters: Vec<Chapter>`:`Compact<u32>` 数量前缀 + 各 Chapter(派生 `Encode`)。 / `chapters: Vec<Chapter>`:`Compact<u32>` Quantity Prefix + Each Chapter (derived `Encode`).
    fn encode_chapters(out: &mut Vec<u8>, chapters: &[ChapterArg]) {
        out.extend(Compact(chapters.len() as u32).encode());
        for chapter in chapters {
            out.extend(chapter.encode());
        }
    }

    /// 立法(新法):pallet 25 call 0。 / Legislation (new law): pallet 25 call 0.
    #[allow(clippy::too_many_arguments)]
    pub fn encode_propose_enact_law(
        tier: u8,
        region: LawRegion,
        houses: &[Vec<u8>],
        actor_cid_number: &[u8],
        proposer_role_code: &[u8],
        executive_cid_number: &[u8],
        legislature_cid_number: Option<&[u8]>,
        vote_type: u8,
        title: &[u8],
        title_en: Option<&[u8]>,
        chapters: &[ChapterArg],
        effective_at: u64,
    ) -> ChainCall {
        let mut out = vec![LEGISLATION_YUAN_PALLET_INDEX, PROPOSE_ENACT_LAW_CALL_INDEX];
        out.push(tier);
        out.extend(region.encode());
        encode_houses(&mut out, houses);
        encode_bytes(&mut out, actor_cid_number);
        encode_bytes(&mut out, proposer_role_code);
        encode_bytes(&mut out, executive_cid_number);
        encode_opt_bytes(&mut out, legislature_cid_number);
        out.push(vote_type);
        encode_bytes(&mut out, title);
        encode_opt_bytes(&mut out, title_en);
        encode_chapters(&mut out, chapters);
        out.extend(effective_at.to_le_bytes());
        ChainCall {
            action: chain_action_code(LEGISLATION_YUAN_PALLET_INDEX, PROPOSE_ENACT_LAW_CALL_INDEX),
            call_data: out,
        }
    }

    /// 修法:pallet 25 call 1(`law_id` 取代 `tier`/`region`)。 / Method: pallet 25 call 1 (`law_id` replaces `tier`/`region`).
    #[allow(clippy::too_many_arguments)]
    pub fn encode_propose_amend_law(
        law_id: u64,
        actor_cid_number: &[u8],
        proposer_role_code: &[u8],
        executive_cid_number: &[u8],
        legislature_cid_number: Option<&[u8]>,
        vote_type: u8,
        title: &[u8],
        title_en: Option<&[u8]>,
        chapters: &[ChapterArg],
        effective_at: u64,
    ) -> ChainCall {
        let mut out = vec![LEGISLATION_YUAN_PALLET_INDEX, PROPOSE_AMEND_LAW_CALL_INDEX];
        out.extend(law_id.to_le_bytes());
        encode_bytes(&mut out, actor_cid_number);
        encode_bytes(&mut out, proposer_role_code);
        encode_bytes(&mut out, executive_cid_number);
        encode_opt_bytes(&mut out, legislature_cid_number);
        out.push(vote_type);
        encode_bytes(&mut out, title);
        encode_opt_bytes(&mut out, title_en);
        encode_chapters(&mut out, chapters);
        out.extend(effective_at.to_le_bytes());
        ChainCall {
            action: chain_action_code(LEGISLATION_YUAN_PALLET_INDEX, PROPOSE_AMEND_LAW_CALL_INDEX),
            call_data: out,
        }
    }

    /// 废法:pallet 25 call 2(无 `title`/`chapters`/`effective_at`)。 / Abolition: pallet 25 call 2 (no `title`/`chapters`/`effective_at`).
    pub fn encode_propose_repeal_law(
        law_id: u64,
        actor_cid_number: &[u8],
        proposer_role_code: &[u8],
        executive_cid_number: &[u8],
        legislature_cid_number: Option<&[u8]>,
        vote_type: u8,
    ) -> ChainCall {
        let mut out = vec![LEGISLATION_YUAN_PALLET_INDEX, PROPOSE_REPEAL_LAW_CALL_INDEX];
        out.extend(law_id.to_le_bytes());
        encode_bytes(&mut out, actor_cid_number);
        encode_bytes(&mut out, proposer_role_code);
        encode_bytes(&mut out, executive_cid_number);
        encode_opt_bytes(&mut out, legislature_cid_number);
        out.push(vote_type);
        ChainCall {
            action: chain_action_code(LEGISLATION_YUAN_PALLET_INDEX, PROPOSE_REPEAL_LAW_CALL_INDEX),
            call_data: out,
        }
    }

    #[cfg(test)]
    mod tests {
        legislation_laws_tests!(laws_propose);
    }
}
/// 法律链读——链上 Law/LawVersion SCALE 解码镜像 + → 展示 DTO。 / Legal chain reading - on-chain Law/LawVersion SCALE decoding mirror + → display DTO.
pub(crate) mod chain_read {
    //! 严格解码链上法律及版本，并转换为展示模型。 / Strictly decode the law and version on the chain, and convert it into a display model.

    use super::chain_propose::ChapterArg;
    use super::model::{house_ref, to_law_chapters, LawView};
    use codec::Decode;
    use onchina::chain_url;
    use onchina::database::Db;
    use primitives::genesis::LawRegion;
    use subxt::dynamic;

    const TIER_CONSTITUTION: u8 = 0;

    /// 链上 `Law<T>` 解码镜像(字段顺序锁死 legislation::Law)。 / On-chain `Law<T>` decoding mirror (field order lock legislation::Law).
    #[derive(Debug, Decode)]
    pub struct OnChainLaw {
        pub law_id: u64,
        /// Tier 单字节枚举(0 宪法 / 1 国家 / 2 省 / 3 市)。 / Tier single-byte enumeration (0 constitution / 1 country / 2 provinces / 3 cities).
        pub tier: u8,
        pub region: LawRegion,
        /// `BoundedVec<CidNumber>`；账户不得充当立法机构身份。 / BoundedVec<CidNumber>; an account must not stand in for a legislative institution's identity.
        pub houses: Vec<Vec<u8>>,
        /// 当前真正生效的版本。新法待生效时为 None。 / The current version that is really effective. When the new law takes effect, it is None.
        pub effective_version: Option<u32>,
        /// 已写入链上的最新版本。 / The latest version has been written on the chain.
        pub latest_version: u32,
        /// 已通过但未到生效时间的版本。 / The version that has been approved but has not reached the effective time.
        pub pending_version: Option<u32>,
        /// LawStatus 单字节枚举(0 待生效 / 1 生效 / 2 废止)。 / LawStatus single-byte enumeration (0 to take effect / 1 to take effect / 2 to be abolished).
        pub status: u8,
    }

    /// 链上 `LawVersion<T>` 解码镜像(字段顺序锁死 legislation::LawVersion)。 / On-chain `LawVersion<T>` decoding mirror (field order lock legislation::LawVersion).
    #[derive(Debug, Decode)]
    pub struct OnChainLawVersion {
        pub law_id: u64,
        pub version: u32,
        pub title: Vec<u8>,
        pub title_en: Option<Vec<u8>>,
        pub chapters: Vec<ChapterArg>,
        pub content_hash: [u8; 32],
        /// VoteType 单字节枚举。 / VoteType single-byte enumeration.
        pub vote_type: u8,
        pub proposal_id: u128,
        pub published_at: u64,
        pub effective_at: u64,
    }

    /// 链上 `LawVersionLabel<T>` 解码镜像。 / On-chain `LawVersionLabel<T>` decoding mirror.
    #[derive(Debug, Decode)]
    pub struct OnChainLawVersionLabel {
        pub title: Vec<u8>,
        pub title_en: Option<Vec<u8>>,
    }

    /// 链上 `ConstitutionImmutableManifest` 解码镜像。 / On-chain `ConstitutionImmutableManifest` decoding mirror.
    #[derive(Debug, Decode)]
    struct OnChainImmutableManifest {
        article_numbers: Vec<u32>,
        #[allow(dead_code)] // 展示端只需要条号,摘要仍由链端和节点守卫校验。 / The display end only needs the bar number, and the summary is still verified by the chain end and the node guard.
        article_hashes: Vec<[u8; 32]>,
    }

    /// 解码链上 `Law` 原始字节。 / Decode the original byte of `Law` on the chain.
    pub fn decode_law(bytes: &[u8]) -> Result<OnChainLaw, String> {
        let mut input = bytes;
        let law = OnChainLaw::decode(&mut input).map_err(|e| format!("decode Law failed: {e}"))?;
        if !input.is_empty() || !law.region.matches_tier(law.tier) {
            return Err("invalid law region or trailing bytes".into());
        }
        Ok(law)
    }

    /// 解码链上 `LawVersion` 原始字节。 / Decode the original byte of `LawVersion` on the chain.
    pub fn decode_law_version(bytes: &[u8]) -> Result<OnChainLawVersion, String> {
        OnChainLawVersion::decode(&mut &bytes[..]).map_err(|e| format!("decode LawVersion failed: {e}"))
    }

    /// 解码链上 `LawVersionLabel` 原始字节。 / Decode the original byte of `LawVersionLabel` on the chain.
    pub fn decode_law_version_label(bytes: &[u8]) -> Result<OnChainLawVersionLabel, String> {
        OnChainLawVersionLabel::decode(&mut &bytes[..])
            .map_err(|e| format!("decode LawVersionLabel failed: {e}"))
    }

    /// 链上 `Law` + 办理端展示版本 → 展示用 `LawView`(字节→String、账户→0x hex、章节→可读)。 / On-chain `Law` + processing terminal display version → display `LawView` (byte → String, account → 0x hex, chapter → readable).
    pub fn build_law_view(
        law: &OnChainLaw,
        version: &OnChainLawVersion,
        version_label: Option<&OnChainLawVersionLabel>,
        immutable_article_numbers: &[u32],
    ) -> LawView {
        LawView {
            law_id: law.law_id,
            version: version.version,
            version_title: version_label
                .map(|label| String::from_utf8_lossy(&label.title).into_owned()),
            version_title_en: version_label.and_then(|label| {
                label
                    .title_en
                    .as_ref()
                    .map(|b| String::from_utf8_lossy(b).into_owned())
            }),
            effective_version: law.effective_version,
            latest_version: law.latest_version,
            pending_version: law.pending_version,
            tier: law.tier,
            region: law.region.into(),
            status: law.status,
            vote_type: version.vote_type,
            title: String::from_utf8_lossy(&version.title).into_owned(),
            title_en: version
                .title_en
                .as_ref()
                .map(|b| String::from_utf8_lossy(b).into_owned()),
            content_hash: format!("0x{}", hex::encode(version.content_hash)),
            proposal_id: version.proposal_id,
            published_at: version.published_at,
            effective_at: version.effective_at,
            houses: law
                .houses
                .iter()
                .map(|cid_number| house_ref(cid_number))
                .collect(),
            immutable_article_numbers: if law.tier == TIER_CONSTITUTION {
                immutable_article_numbers.to_vec()
            } else {
                Vec::new()
            },
            chapters: to_law_chapters(&version.chapters),
        }
    }

    /// 办理端默认展示版本:有待生效版时优先展示待生效全文,否则展示当前生效版。 / The default display version of the processing terminal: when there is an effective version, the full text to be effective will be displayed first, otherwise the current effective version will be displayed.
    pub fn operator_display_version(law: &OnChainLaw) -> Option<u32> {
        law.pending_version
            .or(law.effective_version)
            .or_else(|| (law.latest_version > 0).then_some(law.latest_version))
    }

    // ──────────────── 机构 CID 解析 + subxt 链取数 ──────────────── / ────────────── Institutional CID Analysis + subxt Chain Number ──────────────

    /// 机构码 + 行政区(china code)→ 唯一机构 CID。 / Organization code + administrative region (china code) → the only institution CID.
    ///
    /// `institution_code` = 文本码(如 `NRP`);`province_code`/`city_code` = china.sqlite 码 / `institution_code` = text code (such as `NRP`);`province_code`/`city_code` = china.sqlite code
    /// (国家机构两者空,省机构仅省码,市机构省+市)。解不出或结果不唯一时返回 None,发起层 fail-closed。 / (The two state institutions are empty, the provincial institutions only have the provincial code, and the municipal institutions are provincial + city). Return None when it cannot be solved or the result is not unique, and the initiator layer fails-closed.
    /// 自开连接,故可作 `Fn` 闭包在提案组织里按院逐个解析。 / Self-opening connection, so it can be used as `Fn` closure and analyzed one by one according to the court in the proposal organization.
    pub(crate) fn resolve_institution_cid_number(
        db: &Db,
        institution_code: &str,
        province_code: &str,
        city_code: &str,
    ) -> Option<String> {
        let institution_code = institution_code.to_string();
        let province_code = province_code.to_string();
        let city_code = city_code.to_string();
        let cid_number = db
            .with_client(move |conn| {
                let rows = conn
                    .query(
                        "SELECT cid_number FROM subject \
                     WHERE institution_code = $1 AND province_code = $2 AND city_code = $3 \
                     ORDER BY cid_number LIMIT 2",
                        &[&institution_code, &province_code, &city_code],
                    )
                    .map_err(|e| format!("query institution cid_number failed: {e}"))?;
                if rows.len() != 1 {
                    return Ok(None);
                }
                Ok(Some(rows[0].get::<_, String>(0)))
            })
            .ok()
            .flatten()?;
        (!cid_number.is_empty()
            && cid_number.len() <= primitives::core_const::CID_NUMBER_MAX_BYTES as usize)
            .then_some(cid_number)
    }

    /// 读取链上全部 `Law`(iterate + 镜像 decode,复用 chain_runtime 读链范式)。 / Read all `Law` on the chain (iterate + mirror decode, reuse chain_runtime read chain paradigm).
    ///
    /// 批量读取与快照——整表扫描一次 + 客户端按已解码字段过滤(law_id/tier/region 均在 value 内, / Batch reading and snapshot - scan the whole table once + the client filters by decoded fields (law_id/tier/region are all in value,
    /// 无需 storage key 反解)。网络读取失败必须向调用方返回错误。 / No storage key reverse solution is required). If the network reading fails, the error must be returned to the caller.
    async fn fetch_all_laws() -> Result<Vec<OnChainLaw>, String> {
        let ws_url = chain_url::chain_ws_url()?;
        let client = chain_url::online_client(ws_url.as_str())
            .await
            .map_err(|e| format!("connect chain ws for laws failed: {e}"))?;
        let storage = client
            .storage()
            .at_latest()
            .await
            .map_err(|e| format!("get latest chain storage failed: {e}"))?;
        let query = dynamic::storage("Legislation", "Laws", Vec::<dynamic::Value>::new());
        let mut iter = storage
            .iter(query)
            .await
            .map_err(|e| format!("iterate Laws failed: {e}"))?;
        let mut laws = Vec::new();
        while let Some(item) = iter.next().await {
            let kv = item.map_err(|e| format!("read Law failed: {e}"))?;
            laws.push(decode_law(kv.value.encoded())?);
        }
        Ok(laws)
    }

    /// 读取链上全部 `LawVersion`(iterate + 镜像 decode)。 / Read all `LawVersion`(iterate + mirror decode) on the chain.
    async fn fetch_all_law_versions() -> Result<Vec<OnChainLawVersion>, String> {
        let ws_url = chain_url::chain_ws_url()?;
        let client = chain_url::online_client(ws_url.as_str())
            .await
            .map_err(|e| format!("connect chain ws for law versions failed: {e}"))?;
        let storage = client
            .storage()
            .at_latest()
            .await
            .map_err(|e| format!("get latest chain storage failed: {e}"))?;
        let query = dynamic::storage("Legislation", "LawVersions", Vec::<dynamic::Value>::new());
        let mut iter = storage
            .iter(query)
            .await
            .map_err(|e| format!("iterate LawVersions failed: {e}"))?;
        let mut versions = Vec::new();
        while let Some(item) = iter.next().await {
            let kv = item.map_err(|e| format!("read LawVersion failed: {e}"))?;
            versions.push(decode_law_version(kv.value.encoded())?);
        }
        Ok(versions)
    }

    /// 读取宪法不可修改条款号清单。缺失时返回空,由展示层降级为不显示徽章。 / Read the list of articles that cannot be modified in the Constitution. When missing, it returns to empty, and downgrades from the display layer to not displaying the badge.
    pub async fn fetch_immutable_article_numbers() -> Result<Vec<u32>, String> {
        let ws_url = chain_url::chain_ws_url()?;
        let client = chain_url::online_client(ws_url.as_str())
            .await
            .map_err(|e| format!("connect chain ws for immutable manifest failed: {e}"))?;
        let storage = client
            .storage()
            .at_latest()
            .await
            .map_err(|e| format!("get latest chain storage failed: {e}"))?;
        let address = dynamic::storage(
            "Legislation",
            "ConstitutionImmutableManifest",
            Vec::<dynamic::Value>::new(),
        );
        let Some(thunk) = storage
            .fetch(&address)
            .await
            .map_err(|e| format!("fetch ConstitutionImmutableManifest failed: {e}"))?
        else {
            return Ok(Vec::new());
        };
        let mut raw = thunk.encoded();
        let manifest = OnChainImmutableManifest::decode(&mut raw)
            .map_err(|e| format!("decode ConstitutionImmutableManifest failed: {e}"))?;
        Ok(manifest.article_numbers)
    }

    /// 按 law_id 取单部法律主体记录。 / Take a single legal subject record according to law_id.
    pub async fn fetch_law(law_id: u64) -> Result<Option<OnChainLaw>, String> {
        Ok(fetch_all_laws()
            .await?
            .into_iter()
            .find(|law| law.law_id == law_id))
    }

    /// 读取地域保留既有省代码和省内市编号，不将省码转数字或另编合成编码。 / Reading the region retains the existing provincial code and the city number in the province, and does not convert the provincial code into numbers or compile it into another code.
    #[derive(Debug, Clone, PartialEq, Eq)]
    pub(crate) struct LawScope {
        pub(crate) tier: u8,
        pub(crate) province_code: String,
        pub(crate) city_code: String,
    }

    pub(crate) fn law_matches_scope(law: &OnChainLaw, scope: &LawScope) -> bool {
        if law.tier != scope.tier {
            return false;
        }
        let Ok(region) = LawRegion::from_codes(
            scope.tier,
            scope.province_code.as_bytes(),
            scope.city_code.as_bytes(),
        ) else {
            return false;
        };
        if law.region != region {
            return false;
        }
        if scope.tier <= 1 {
            return true;
        }
        if scope.province_code.is_empty()
            || (scope.tier == 3 && scope.city_code.is_empty())
            || law.houses.is_empty()
        {
            return false;
        }
        // 市号在省内唯一；按法律已有机构 CID 的原省码与市号共同匹配。 / The city number is the only one in the province; according to the law, the original province code of the existing institution CID matches the city number.
        law.houses.iter().all(|cid| {
            primitives::cid::number::cid_scope_codes(cid).is_ok_and(|(province, city)| {
                province.as_slice() == scope.province_code.as_bytes()
                    && (scope.tier == 2 || city.as_slice() == scope.city_code.as_bytes())
            })
        })
    }

    pub(crate) async fn list_laws_by_scope(scope: &LawScope) -> Result<Vec<OnChainLaw>, String> {
        Ok(fetch_all_laws()
            .await?
            .into_iter()
            .filter(|law| law_matches_scope(law, scope))
            .collect())
    }

    /// 按 (law_id, version) 取单个法律版本全文。 / Press (law_id, version) to get the full text of a single legal version.
    pub async fn fetch_law_version(
        law_id: u64,
        version: u32,
    ) -> Result<Option<OnChainLawVersion>, String> {
        Ok(fetch_all_law_versions()
            .await?
            .into_iter()
            .find(|v| v.law_id == law_id && v.version == version))
    }

    /// 按 (law_id, version) 取单个法律版本标签。 / Press (law_id, version) to take a single legal version label.
    pub async fn fetch_law_version_label(
        law_id: u64,
        version: u32,
    ) -> Result<Option<OnChainLawVersionLabel>, String> {
        let ws_url = chain_url::chain_ws_url()?;
        let client = chain_url::online_client(ws_url.as_str())
            .await
            .map_err(|e| format!("connect chain ws for law version label failed: {e}"))?;
        let storage = client
            .storage()
            .at_latest()
            .await
            .map_err(|e| format!("get latest chain storage failed: {e}"))?;
        let address = dynamic::storage(
            "Legislation",
            "LawVersionLabels",
            vec![
                dynamic::Value::u128(law_id as u128),
                dynamic::Value::u128(version as u128),
            ],
        );
        let Some(thunk) = storage
            .fetch(&address)
            .await
            .map_err(|e| format!("fetch LawVersionLabels failed: {e}"))?
        else {
            return Ok(None);
        };
        Ok(Some(decode_law_version_label(thunk.encoded())?))
    }

    #[cfg(test)]
    #[allow(clippy::expect_used, clippy::unwrap_used)]
    mod tests {
        legislation_laws_tests!(laws_read);
    }
}
pub(crate) mod chain_vote {
    //! 编码代表投票、公投及行政签署的SCALE调用。 / CODE THE SCALE CALL OF VOTE, REFERENDUM AND ADMINISTRATIVE SIGNATURE.

    #![allow(dead_code)]

    use codec::Encode;
    use onchina::institutions::{chain_action_code, ChainCall};

    /// LegislationVote pallet 在 construct_runtime 的索引。 / The index of LegislationVote pallet in construct_runtime.
    pub const LEGISLATION_VOTE_PALLET_INDEX: u8 = 26;
    /// `cast_representative_vote` call index（代表机构表决）。 / `cast_representative_vote` call index (representative body vote).
    pub const CAST_REPRESENTATIVE_VOTE_CALL_INDEX: u8 = 1;
    /// `cast_referendum_vote` call index(特别案公投)。 / `cast_referendum_vote` call index (special case referendum).
    pub const CAST_REFERENDUM_VOTE_CALL_INDEX: u8 = 2;
    /// `executive_sign` call index(行政签署/否决)。 / `executive_sign` call index (administrative signature/veto).
    pub const EXECUTIVE_SIGN_CALL_INDEX: u8 = 3;
    /// `override_sign` call index(三人会签救济)。 / `override_sign` call index (three people will sign relief).
    pub const OVERRIDE_SIGN_CALL_INDEX: u8 = 4;
    /// `guard_vote` call index(护宪大法官终审)。 / `guard_vote` call index (final judgment of the constitutional protection judge).
    pub const GUARD_VOTE_CALL_INDEX: u8 = 5;

    /// 编码 `(proposal_id: u128 小端, approve: bool 0x01/0x00)` + `[26, call_index]` 前缀。 / Code `(proposal_id: u128 small end, approve: bool 0x01/0x00)` + `[26, call_index]` prefix.
    fn encode_vote(call_index: u8, proposal_id: u128, approve: bool) -> ChainCall {
        let mut out = vec![LEGISLATION_VOTE_PALLET_INDEX, call_index];
        out.extend(proposal_id.to_le_bytes());
        out.push(if approve { 0x01 } else { 0x00 });
        ChainCall {
            action: chain_action_code(LEGISLATION_VOTE_PALLET_INDEX, call_index),
            call_data: out,
        }
    }

    /// 当前代表机构的管理员按其机构席位投票。 / The administrators of the current representative institution vote according to their institutional seats.
    pub fn encode_cast_representative_vote(
        proposal_id: u128,
        voter_role_code: &str,
        approve: bool,
    ) -> ChainCall {
        let role_code = voter_role_code.trim().as_bytes();
        assert!(!role_code.is_empty() && role_code.len() <= 64);
        let mut out = vec![
            LEGISLATION_VOTE_PALLET_INDEX,
            CAST_REPRESENTATIVE_VOTE_CALL_INDEX,
        ];
        out.extend(proposal_id.to_le_bytes());
        out.extend(role_code.to_vec().encode());
        out.push(if approve { 0x01 } else { 0x00 });
        ChainCall {
            action: chain_action_code(
                LEGISLATION_VOTE_PALLET_INDEX,
                CAST_REPRESENTATIVE_VOTE_CALL_INDEX,
            ),
            call_data: out,
        }
    }

    /// 特别案立法公投。 / Legislative referendum on special cases.
    pub fn encode_cast_referendum_vote(proposal_id: u128, approve: bool) -> ChainCall {
        encode_vote(CAST_REFERENDUM_VOTE_CALL_INDEX, proposal_id, approve)
    }

    /// 行政签署/否决(法定代表人:市长/省长/总统)。 / Administrative signature/veto (legal representative: mayor/governor/president).
    pub fn encode_executive_sign(proposal_id: u128, approve: bool) -> ChainCall {
        encode_vote(EXECUTIVE_SIGN_CALL_INDEX, proposal_id, approve)
    }

    /// 三人会签救济(院长 + 参议长 + 众议长)。 / Three people will sign the relief (President + Speaker of the House + Speaker of Representatives).
    pub fn encode_override_sign(proposal_id: u128, approve: bool) -> ChainCall {
        encode_vote(OVERRIDE_SIGN_CALL_INDEX, proposal_id, approve)
    }

    /// 护宪大法官终审(修宪)。 / The final judgment of the Supreme Court of the Constitution (amendment of the Constitution).
    pub fn encode_guard_vote(proposal_id: u128, approve: bool) -> ChainCall {
        encode_vote(GUARD_VOTE_CALL_INDEX, proposal_id, approve)
    }

    #[cfg(test)]
    // 投票调用编码夹具为固定输入，断言式解包仅用于测试回归定位。 / The voting call coding fixtures is a fixed input, and assertions unpacking is only used to test regression testing positioning.
    #[allow(clippy::expect_used, clippy::unwrap_used)]
    mod tests {
        legislation_laws_tests!(voting);
    }
}
/// 法律案 HTTP DTO + 章节条款 ↔ 链编码器入参转换 + 读模型。 / Legal case HTTP DTO + chapter terms ↔ chain encoder input parameter conversion + reading model.
pub(crate) mod model {
    //! 定义法律案请求及章节条款结构，转换为链调用编码入参。 / Define the structure of legal case requests and chapter clauses, and convert them into chain call coding parameters.

    use super::chain_propose::{ArticleArg, ChapterArg, ClauseArg, SectionArg};
    use serde::{Deserialize, Serialize};

    /// 立法动作(对应 propose_enact/amend/repeal_law 三个 extrinsic)。 / Legislative action (corresponding to the three extrinsic of propose_enact/amend/repeal_law).
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
    #[serde(rename_all = "snake_case")]
    pub enum LawActionInput {
        /// 立法(新法)。 / Legislation (new law).
        Enact,
        /// 修法(针对既有 law_id 提交新版本全文)。 / Amord the law (submit the full text of the new version for the existing law_id).
        Amend,
        /// 废法(废止既有 law_id)。 / Abolition of the law (repeal the existing law_id).
        Repeal,
    }

    /// 款(最末层正文)。 / (The last text).
    #[derive(Debug, Clone, Serialize, Deserialize)]
    #[serde(deny_unknown_fields)]
    #[serde(rename_all = "camelCase")]
    pub struct LawClause {
        pub number: u32,
        pub text: String,
        pub text_en: Option<String>,
    }

    /// 条(目录 + 正文 + 款列表)。 / Article (table of contents + text + list of paragraphs).
    #[derive(Debug, Clone, Serialize, Deserialize)]
    #[serde(deny_unknown_fields)]
    #[serde(rename_all = "camelCase")]
    pub struct LawArticle {
        pub number: u32,
        pub title: String,
        pub title_en: Option<String>,
        pub body: String,
        pub body_en: Option<String>,
        pub clauses: Vec<LawClause>,
    }

    /// 节(目录 + 条列表)。 / Section (table of contents + list of bars).
    #[derive(Debug, Clone, Serialize, Deserialize)]
    #[serde(deny_unknown_fields)]
    #[serde(rename_all = "camelCase")]
    pub struct LawSection {
        pub number: u32,
        pub title: String,
        pub title_en: Option<String>,
        pub articles: Vec<LawArticle>,
    }

    /// 章(目录 + 节列表)。 / Chapter (Table of Contents + Section List).
    #[derive(Debug, Clone, Serialize, Deserialize)]
    #[serde(deny_unknown_fields)]
    #[serde(rename_all = "camelCase")]
    pub struct LawChapter {
        pub number: u32,
        pub title: String,
        pub title_en: Option<String>,
        pub sections: Vec<LawSection>,
    }

    /// 发起法律案请求体(houses/executive/legislature 后端解析,不收前端)。 / Initiate the legal case request body (houses/executive/legislature back-end analysis, do not accept the front-end).
    #[derive(Debug, Clone, Deserialize)]
    #[serde(deny_unknown_fields)]
    #[serde(rename_all = "camelCase")]
    pub struct ProposeLawInput {
        /// 立法动作。 / Legislative action.
        pub law_action: LawActionInput,
        /// 发起账户在当前机构内实际任职的岗位码。 / The position code of the initiation account that actually serves in the current institution.
        #[serde(default)]
        pub proposer_role_code: String,
        /// 层级(0 宪法 / 1 国家 / 2 省 / 3 市,对齐链 Tier 枚举序号)。 / Level (0 Constitution / 1 Country / 2 Province / 3 Cities, Align Chain Tier Enumeration Serial Number).
        pub tier: u8,
        /// 表决类型(0 常规 / 1 常规教育 / 2 重要 / 3 重要教育 / 4 特别)。 / Type of voting (0 regular / 1 regular education / 2 important / 3 important education / 4 special).
        pub vote_type: u8,
        /// 法律标题(中文)。 / Legal title (Chinese).
        pub title: String,
        /// 法律标题(英文;宪法必填,普通法可空)。 / Legal title (English; the Constitution is required, the common law can be blank).
        pub title_en: Option<String>,
        /// 正文:章>节>条>款(立法/修法携带;废法为空)。 / Text: Chapter> Section> Article> Paragraph (Legislation/Law Amemment Carrying; Abolition of the Law is Empty).
        pub chapters: Vec<LawChapter>,
        /// 生效时间戳(毫秒,立法/修法)。 / Effective time stamp (miseconds, legislation/law revision).
        pub effective_at: u64,
        /// 修法/废法目标法律 ID;立法(Enact)为 None。 / The target law ID of law revision/repealation; Enact is None.
        pub law_id: Option<u64>,
    }

    /// `Option<String>` → `Option<Vec<u8>>`(UTF-8 字节)。 / `Option<String>` → `Option<Vec<u8>>`(UTF-8 bytes).
    fn opt_bytes(value: &Option<String>) -> Option<Vec<u8>> {
        value.as_ref().map(|s| s.clone().into_bytes())
    }

    /// 章节条款 DTO → 链编码器入参(String→Vec<u8>,逐层下沉)。 / Chapter clause DTO → chain encoder entry (String→Vec<u8>, sinking layer by layer).
    pub fn to_chapter_args(chapters: &[LawChapter]) -> Vec<ChapterArg> {
        chapters
            .iter()
            .map(|chapter| ChapterArg {
                number: chapter.number,
                title: chapter.title.clone().into_bytes(),
                title_en: opt_bytes(&chapter.title_en),
                sections: chapter
                    .sections
                    .iter()
                    .map(|section| SectionArg {
                        number: section.number,
                        title: section.title.clone().into_bytes(),
                        title_en: opt_bytes(&section.title_en),
                        articles: section
                            .articles
                            .iter()
                            .map(|article| ArticleArg {
                                number: article.number,
                                title: article.title.clone().into_bytes(),
                                title_en: opt_bytes(&article.title_en),
                                body: article.body.clone().into_bytes(),
                                body_en: opt_bytes(&article.body_en),
                                clauses: article
                                    .clauses
                                    .iter()
                                    .map(|clause| ClauseArg {
                                        number: clause.number,
                                        text: clause.text.clone().into_bytes(),
                                        text_en: opt_bytes(&clause.text_en),
                                    })
                                    .collect(),
                            })
                            .collect(),
                    })
                    .collect(),
            })
            .collect()
    }

    // ──────────────── 读模型 DTO(链上 Law/LawVersion → 前端展示)──────────────── / ────────────── Read model DTO (on-chain Law/LawVersion → front-end display)────────────────

    /// 立法代表机构引用；机构身份只保存 CID。 / Cited by legislative representative bodies; the identity of the institution is only kept in CID.
    #[derive(Debug, Clone, Serialize)]
    #[serde(rename_all = "camelCase")]
    pub struct HouseRef {
        /// 机构唯一 CID。 / The only CID of the institution.
        pub cid_number: String,
    }

    /// 共享 LawRegion 的 HTTP 展示投影；省码直接显示原字母，省级/全国不携市号。 / Share the HTTP display projection of LawRegion; the provincial code directly displays the original letter, and the provincial/national city number is not carried.
    #[derive(Debug, Clone, Serialize)]
    #[serde(rename_all = "camelCase")]
    pub struct LawRegionView {
        pub province_code: String,
        pub city_number: u16,
    }

    impl From<primitives::genesis::LawRegion> for LawRegionView {
        fn from(region: primitives::genesis::LawRegion) -> Self {
            Self {
                province_code: if region == primitives::genesis::LawRegion::NATIONAL {
                    String::new()
                } else {
                    String::from_utf8_lossy(&region.province_code).into_owned()
                },
                city_number: region.city_number,
            }
        }
    }

    /// 法律只读视图(Law 主体 + 办理端展示版本全文,供操作端列表/详情与大屏展示)。 / Legal read-only view (Law subject + processing terminal display version full text, for operation terminal list/details and large screen display).
    #[derive(Debug, Clone, Serialize)]
    #[serde(rename_all = "camelCase")]
    pub struct LawView {
        pub law_id: u64,
        pub version: u32,
        /// 链上版本标签中文名;无标签时前端显示 `v{version}`。 / The Chinese name of the on-chain version label; when there is no label, the front-end displays `v{version}`.
        pub version_title: Option<String>,
        /// 链上版本标签英文名;英文展示无标签时前端显示 `v{version}`。 / The English name of the on-chain version label; when there is no label in English, the front-end displays `v{version}`.
        pub version_title_en: Option<String>,
        /// 当前已生效版本;新法通过但未到生效时间时为空。 / The current effective version; it is empty when the new law is passed but has not reached the effective time.
        pub effective_version: Option<u32>,
        /// 已写入链上的最新版本。 / The latest version has been written on the chain.
        pub latest_version: u32,
        /// 已通过但未到生效时间的版本。 / The version that has been approved but has not reached the effective time.
        pub pending_version: Option<u32>,
        /// 层级(0 宪法 / 1 国家 / 2 省 / 3 市)。 / Level (0 Constitution / 1 Country / 2 Province / 3 Cities).
        pub tier: u8,
        pub region: LawRegionView,
        /// 法律状态(0 待生效 / 1 生效 / 2 废止)。 / Legal status (0 to take effect / 1 to take effect / 2 to be abolished).
        pub status: u8,
        /// 表决类型(0 常规 / 1 常规教育 / 2 重要 / 3 重要教育 / 4 特别)。 / Type of voting (0 regular / 1 regular education / 2 important / 3 important education / 4 special).
        pub vote_type: u8,
        pub title: String,
        pub title_en: Option<String>,
        /// 正文哈希(0x hex)。 / Body hash (0x hex).
        pub content_hash: String,
        #[serde(serialize_with = "onchina::response::serialize_decimal", deserialize_with = "onchina::response::deserialize_decimal")]
        pub proposal_id: u128,
        pub published_at: u64,
        pub effective_at: u64,
        /// 表决院序列(机构 CID)。 / Sequence of voting houses (institution CID).
        pub houses: Vec<HouseRef>,
        /// 宪法不可修改条款号;普通法律为空。 / The constitution may not modify the clause number; the ordinary law is empty.
        pub immutable_article_numbers: Vec<u32>,
        /// 正文:章>节>条>款。 / Text: Chapter> Section> Article> Section.
        pub chapters: Vec<LawChapter>,
    }

    /// 4 字节机构码 → 去尾 `\0` 的可读字符串。 / 4-byte institutional code → a readable string with the end `\0`.
    pub fn institution_code_text(code: &[u8; 4]) -> String {
        let end = code.iter().position(|&b| b == 0).unwrap_or(code.len());
        String::from_utf8_lossy(&code[..end]).into_owned()
    }

    /// CID 原始字节 → 代表机构读模型。 / CID original byte → represents the institutional reading model.
    pub fn house_ref(cid_number: &[u8]) -> HouseRef {
        HouseRef {
            cid_number: String::from_utf8_lossy(cid_number).into_owned(),
        }
    }

    /// `Option<Vec<u8>>` → `Option<String>`(非法 UTF-8 以 lossy 兜底,仅展示用)。 / Convert Option<Vec<u8>> to Option<String>, using lossy decoding for invalid UTF-8 as a display-only fallback.
    fn opt_string(value: &Option<Vec<u8>>) -> Option<String> {
        value
            .as_ref()
            .map(|b| String::from_utf8_lossy(b).into_owned())
    }

    /// 链编码器章节(字节)→ 显示用章节(String);`to_chapter_args` 的逆向。 / Chain encoder chapter (byte) → Display the reverse of the chapter (String); `to_chapter_args`.
    pub fn to_law_chapters(chapters: &[ChapterArg]) -> Vec<LawChapter> {
        chapters
            .iter()
            .map(|chapter| LawChapter {
                number: chapter.number,
                title: String::from_utf8_lossy(&chapter.title).into_owned(),
                title_en: opt_string(&chapter.title_en),
                sections: chapter
                    .sections
                    .iter()
                    .map(|section| LawSection {
                        number: section.number,
                        title: String::from_utf8_lossy(&section.title).into_owned(),
                        title_en: opt_string(&section.title_en),
                        articles: section
                            .articles
                            .iter()
                            .map(|article| LawArticle {
                                number: article.number,
                                title: String::from_utf8_lossy(&article.title).into_owned(),
                                title_en: opt_string(&article.title_en),
                                body: String::from_utf8_lossy(&article.body).into_owned(),
                                body_en: opt_string(&article.body_en),
                                clauses: article
                                    .clauses
                                    .iter()
                                    .map(|clause| LawClause {
                                        number: clause.number,
                                        text: String::from_utf8_lossy(&clause.text).into_owned(),
                                        text_en: opt_string(&clause.text_en),
                                    })
                                    .collect(),
                            })
                            .collect(),
                    })
                    .collect(),
            })
            .collect()
    }

    #[cfg(test)]
    #[allow(clippy::expect_used, clippy::unwrap_used)]
    mod tests {
        legislation_laws_tests!(laws_model);
    }
}
/// 法律案宪法路由(层级×是否教育 → houses/executive/legislature 机构码)。 / Constitutional routing of legal cases (level × whether education → houses/executive/legislature institution code).
pub(crate) mod routing {
    //! 按法律层级和教育表决类型确定两院及执行机构路由。 / Determine the route of the two houses and the executive body according to the legal level and the type of educational voting.

    /// 一条法律案路由(机构码层级；CID 在运行时解析)。 / A legal case routing (institutional code hierarchy; CID is parsed at runtime).

    pub struct LawRouting {
        /// 表决院序列(发起院在前、终审院在后;市级单院)。 / The order of the voting court (the initiating court is in the front, the final court is in the back; the municipal single court).
        pub houses: Vec<[u8; 4]>,
        /// 行政签署机构(总统府 / 省政府 / 市政府)。 / Administrative signing agency (Presidential Office/Provincial Government/Municipal Government).
        pub executive: [u8; 4],
        /// 三人会签归口院(国家/省立法院;市级无会签 = None)。 / Three people will sign and return to the court (national/provincial court; no sign at the municipal level = None).
        pub legislature: Option<[u8; 4]>,
    }

    /// 表决类型是否教育类(1 常规教育 / 3 重要教育,对齐链 VoteType::is_education)。 / Whether the voting type is education (1 regular education / 3 important education, alignment chain VoteType::is_education).
    pub fn vote_type_is_education(vote_type: u8) -> bool {
        vote_type == 1 || vote_type == 3
    }

    /// 层级(0 宪法 / 1 国家 / 2 省 / 3 市)+ 是否教育 → 路由。 / Level (0 Constitution / 1 Country / 2 Province / 3 Cities) + Whether Education → Routing.
    ///
    /// 宪法案(0)按国家立法院处理(修宪走国家众议会→参议会,非教育); / Constitutional law (0) shall be handled by the National Legislative Yuan (constitution amendment will go to the National Assembly of the House of Representatives → the House of Representatives, non-education);
    /// 省级无教委会,故 (2, true) 返回 None(省教育案不存在);非法组合返回 None。 / There is no provincial education committee, so (2, true) returns None (the provincial education case does not exist); the illegal combination returns None.
    pub fn routing_for(tier: u8, is_education: bool) -> Option<LawRouting> {
        match (tier, is_education) {
            // 国家·非教育 与 宪法(修宪):众议会发起 → 参议会终审;总统签署;国家立法院会签。 / National · Non-education and Constitution (Constitutional Amendment): Initiated by the House of Representatives → Finalized by the Senate; Signed by the President; Signed by the National Legislative Yuan.
            (1, false) | (0, false) => Some(LawRouting {
                houses: vec![*b"NRP\0", *b"NSN\0"],
                executive: *b"PRS\0",
                legislature: Some(*b"NLG\0"),
            }),
            // 国家·教育:教委会本会先表决 → 参议会终审。 / Country · Education: The Education Committee will vote first → the final judgment of the Senate.
            (1, true) => Some(LawRouting {
                houses: vec![*b"NED\0", *b"NSN\0"],
                executive: *b"PRS\0",
                legislature: Some(*b"NLG\0"),
            }),
            // 省·非教育:省众议会发起 → 省参议会终审;省长签署;省立法院会签。 / Provincial · Non-Education: Initiated by the Provincial Council → Final Trial of the Provincial Council; Signed by the Governor; Signed by the Provincial Legislative Council.
            (2, false) => Some(LawRouting {
                houses: vec![*b"PRP\0", *b"PSN\0"],
                executive: *b"PGV\0",
                legislature: Some(*b"PLG\0"),
            }),
            // 市(非教育/教育):单院市立法会表决;市长签署;无三人会签。 / City (non-education/education): voted by the Municipal Legislative Council; signed by the mayor; not signed by three people.
            (3, _) => Some(LawRouting {
                houses: vec![*b"CLEG"],
                executive: *b"CGOV",
                legislature: None,
            }),
            // 省教育案不存在(省无教委会);宪法教育、其它组合非法。 / The provincial education case does not exist (there is no provincial education committee); constitutional education and other combinations are illegal.
            _ => None,
        }
    }

    #[cfg(test)]
    #[allow(clippy::expect_used, clippy::unwrap_used)]
    mod tests {
        legislation_laws_tests!(laws_routing);
    }
}
/// 法律案提案组织(请求 + 路由 + 账户解析 → call-data)+ 写入边界 scope 前置。 / Legal case proposal organization (request + routing + account resolution → call-data) + write to the boundary scope prefix.
pub(crate) mod service {
    //! 结合请求、机构绑定、宪法路由和链账户构造法律提案调用。 / Combine requests, institutional bindings, constitutional routing and chain accounts to construct legal proposal calls.

    use super::chain_propose::{
        encode_propose_amend_law, encode_propose_enact_law, encode_propose_repeal_law,
    };
    use super::chain_vote::encode_cast_representative_vote;
    use super::model::{to_chapter_args, LawActionInput, ProposeLawInput};
    use super::routing::{routing_for, vote_type_is_education};
    use onchina::institutions::ChainCall;

    /// 法律案组织错误(fail-closed:任一不满足即拒,不退化)。 / The organization of the legal case is wrong (fail-closed: any unsatisfied is rejected, not degraded).
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum LegislationError {
        /// 该层级×类型无合法宪法路由(如省教育案)。 / There is no legal constitutional route for this level × type (such as the provincial education plan).
        UnknownRouting,
        /// 路由机构无法解析唯一 CID(本节点尚未对账 / 机构未上链)。 / The routing agency cannot parse the unique CID (this node has not been reconciled / the institution has not been on the chain).
        InstitutionCidUnresolved,
        /// 立法/修法标题为空。 / The title of legislation/amm law is empty.
        EmptyTitle,
        /// 立法/修法正文为空。 / The text of legislation/ambulment is empty.
        EmptyChapters,
        /// 修法/废法缺 law_id。 / Law revision/repeal of law is missing law_id.
        MissingLawId,
        /// 发起岗位码为空或超过链上岗位码上限。 / The initiating post code is empty or exceeds the upper limit of the on-chain post code.
        InvalidProposerRoleCode,
        /// 机构 CID 不能派生合法法律地域。 / The institution CID cannot derive a valid legal region.
        ScopeMismatch,
    }

    impl LegislationError {
        /// 稳定错误码文本(供 HTTP 层映射,handler 接入时使用)。 / Stable error code text (for HTTP layer mapping, handler access).
        pub fn code(&self) -> &'static str {
            match self {
                Self::UnknownRouting => "LEGISLATION_UNKNOWN_ROUTING",
                Self::InstitutionCidUnresolved => "LEGISLATION_INSTITUTION_CID_UNRESOLVED",
                Self::EmptyTitle => "LEGISLATION_EMPTY_TITLE",
                Self::EmptyChapters => "LEGISLATION_EMPTY_CHAPTERS",
                Self::MissingLawId => "LEGISLATION_MISSING_LAW_ID",
                Self::InvalidProposerRoleCode => "LEGISLATION_INVALID_PROPOSER_ROLE_CODE",
                Self::ScopeMismatch => "LEGISLATION_SCOPE_MISMATCH",
            }
        }
    }

    /// 校验现有机构 CID 与预期机构码一致，保留原 CID 字节。 / Check that the existing institutional CID is consistent with the expected institutional code, and retain the original CID byte.
    fn institution_cid_number(code: [u8; 4], cid_number: &str) -> Result<Vec<u8>, LegislationError> {
        if cid_number.is_empty()
            || cid_number.len() > primitives::core_const::CID_NUMBER_MAX_BYTES as usize
            || cid_number.trim() != cid_number
            || !primitives::cid::number::parse_cid_number_parts_bytes(cid_number.as_bytes())
                .is_ok_and(|parts| parts.institution == code)
        {
            return Err(LegislationError::InstitutionCidUnresolved);
        }
        Ok(cid_number.as_bytes().to_vec())
    }

    /// 其他路由机构仍经原唯一查询入口取得现有 CID。 / Other routing agencies still obtain the existing CID through the original only query entrance.
    fn resolve_institution_cid_number(
        code: [u8; 4],
        resolve_cid_number: &impl Fn(&[u8; 4]) -> Option<String>,
    ) -> Result<Vec<u8>, LegislationError> {
        let cid_number = resolve_cid_number(&code).ok_or(LegislationError::InstitutionCidUnresolved)?;
        institution_cid_number(code, &cid_number)
    }

    /// 组织一次法律案发起 → 裸 SCALE call-data。 / Organize a legal case launch → naked SCALE call-data.
    ///
    /// `proposer_code` = 本节点绑定机构码(发起院 / 教委会 / 自治会);签名人(origin)= 管理员本人 / `proposer_code` = This node binds the institution code (initiating institute / education committee / self-government association); signer (origin) = administrator himself
    /// 在冷签层提供。`actor_cid_number` 是登录绑定的原 CID，前端不传； / It is provided on the cold sign layer. `actor_cid_number` is the original CID of the login binding, and the front-end is not transmitted;
    /// 同一机构作为表决院时复用该 CID，其他路由机构继续唯一查询。 / When the same institution acts as a voting house, the CID is reused, and other routing institutions continue to uniquely query.
    pub fn build_propose_law_call(
        input: &ProposeLawInput,
        proposer_code: [u8; 4],
        actor_cid_number: &str,
        resolve_cid_number: impl Fn(&[u8; 4]) -> Option<String>,
    ) -> Result<ChainCall, LegislationError> {
        let routing = routing_for(input.tier, vote_type_is_education(input.vote_type))
            .ok_or(LegislationError::UnknownRouting)?;
        let proposer_role_code = input.proposer_role_code.trim().as_bytes();
        if proposer_role_code.is_empty()
            || proposer_role_code.len() > entitybase::INSTITUTION_ROLE_CODE_MAX_BYTES as usize
        {
            return Err(LegislationError::InvalidProposerRoleCode);
        }

        let actor_cid_number = institution_cid_number(proposer_code, actor_cid_number)?;
        let mut houses = Vec::with_capacity(routing.houses.len());
        for code in &routing.houses {
            houses.push(if *code == proposer_code {
                actor_cid_number.clone()
            } else {
                resolve_institution_cid_number(*code, &resolve_cid_number)?
            });
        }
        let executive_cid_number =
            resolve_institution_cid_number(routing.executive, &resolve_cid_number)?;
        let legislature = match routing.legislature {
            Some(code) => Some(resolve_institution_cid_number(code, &resolve_cid_number)?),
            None => None,
        };
        let legislature_ref = legislature.as_ref();

        match input.law_action {
            LawActionInput::Enact => {
                ensure_title_and_chapters(input)?;
                let chapters = to_chapter_args(&input.chapters);
                Ok(encode_propose_enact_law(
                    input.tier,
                    primitives::genesis::LawRegion::from_cid(input.tier, &actor_cid_number)
                        .map_err(|_| LegislationError::ScopeMismatch)?,
                    &houses,
                    &actor_cid_number,
                    proposer_role_code,
                    &executive_cid_number,
                    legislature_ref.map(Vec::as_slice),
                    input.vote_type,
                    input.title.as_bytes(),
                    input.title_en.as_deref().map(str::as_bytes),
                    &chapters,
                    input.effective_at,
                ))
            }
            LawActionInput::Amend => {
                let law_id = input.law_id.ok_or(LegislationError::MissingLawId)?;
                ensure_title_and_chapters(input)?;
                let chapters = to_chapter_args(&input.chapters);
                Ok(encode_propose_amend_law(
                    law_id,
                    &actor_cid_number,
                    proposer_role_code,
                    &executive_cid_number,
                    legislature_ref.map(Vec::as_slice),
                    input.vote_type,
                    input.title.as_bytes(),
                    input.title_en.as_deref().map(str::as_bytes),
                    &chapters,
                    input.effective_at,
                ))
            }
            LawActionInput::Repeal => {
                let law_id = input.law_id.ok_or(LegislationError::MissingLawId)?;
                Ok(encode_propose_repeal_law(
                    law_id,
                    &actor_cid_number,
                    proposer_role_code,
                    &executive_cid_number,
                    legislature_ref.map(Vec::as_slice),
                    input.vote_type,
                ))
            }
        }
    }

    /// 立法/修法必须有非空标题与正文。 / Legislation/law revision must have a non-empty title and body.
    fn ensure_title_and_chapters(input: &ProposeLawInput) -> Result<(), LegislationError> {
        if input.title.trim().is_empty() {
            return Err(LegislationError::EmptyTitle);
        }
        if input.chapters.is_empty() {
            return Err(LegislationError::EmptyChapters);
        }
        Ok(())
    }

    /// 组织一次代表机构表决 → 裸 SCALE call-data。 / Organize a representative voting → naked SCALE call-data.
    pub fn build_representative_vote_call(
        proposal_id: u128,
        voter_role_code: &str,
        approve: bool,
    ) -> ChainCall {
        encode_cast_representative_vote(proposal_id, voter_role_code, approve)
    }

    #[cfg(test)]
    #[allow(clippy::expect_used, clippy::unwrap_used)]
    mod tests {
        legislation_laws_tests!(laws_service);
    }
}
