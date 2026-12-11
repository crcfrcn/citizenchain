//! 组织只读立法大屏的链数据、看板装配和公开接口。 / Organize read-only legislative large-screen chain data, board assembly and public interface.

#[cfg(test)]
#[macro_use]
#[path = "tests/display.rs"]
mod test_sources;

pub(crate) mod chain_read {
    //! 读取本机构活跃立法提案、代表席位和逐席投票映射。 / Read the active legislative proposals, representative seats and seat-by-seat voting mapping of the institution.

    use std::collections::HashMap;

    use codec::{Decode, DecodeAll, Encode};
    use subxt::dynamic;

    use onchina::chain_url;

    #[derive(Decode, Encode)]
    struct RoleSubjectMirror {
        cid_number: Vec<u8>,
        role_code: Vec<u8>,
    }

    #[derive(Decode, Encode)]
    struct InstitutionVoteTicketMirror {
        role_subject: RoleSubjectMirror,
        person_cid: Vec<u8>,
    }

    fn decode_representative_ticket_storage_key(
        key_bytes: &[u8],
    ) -> Result<(u32, InstitutionVoteTicketMirror), String> {
        // StorageDoubleMap 固定前缀 32；第一键 Blake2_128Concat 为 16+16(u128)； / StorageDoubleMap fixed prefix 32; the first key Blake2_128Concat is 16+16(u128);
        // 第二键哈希 16，之后才是 `(body_index, ticket)` 原始 SCALE 编码。 / The second key hash 16, and then `(body_index, ticket)` original SCALE code.
        let mut input = key_bytes
            .get(80..)
            .ok_or_else(|| "representative ticket storage key is too short".to_string())?;
        let decoded = <(u32, InstitutionVoteTicketMirror)>::decode(&mut input)
            .map_err(|e| format!("decode RepresentativeVotesByTicket key failed: {e}"))?;
        if !input.is_empty() {
            return Err("RepresentativeVotesByTicket key has trailing bytes".to_string());
        }
        Ok(decoded)
    }

    /// 读取某机构的活跃提案 ID 列表(点查 `ActiveProposalsBySubject`;键不存在=空)。 / Read the active proposal ID list of an institution (click `ActiveProposalsBySubject`; the key does not exist = empty).
    ///
    /// 值为 `BoundedVec<u128, MaxActiveProposals>`(ValueQuery),点查缺省返回空。 / The value is `BoundedVec<u128, MaxActiveProposals>`(ValueQuery), and the default return is empty.
    /// 该列表混合该机构所有种类活跃提案,是否为立法案由上层按 `LegProposalState.kind` 过滤。 / The list mixes all kinds of active proposals of the agency. Whether it is a legislative bill is filtered by `LegProposalState.kind` by the upper layer.
    pub(crate) async fn fetch_active_proposal_ids(
        cid_number: &str,
        at: [u8; 32],
    ) -> Result<Vec<u128>, String> {
        let subject_key = proposal_subject_institution_cid_key(cid_number)?;
        let ws_url = chain_url::chain_ws_url()?;
        let client = chain_url::online_client(ws_url.as_str())
            .await
            .map_err(|e| format!("connect chain ws for active proposals failed: {e}"))?;
        let storage = client.storage().at(subxt::utils::H256(at));
        let address = dynamic::storage(
            "VotingEngine",
            "ActiveProposalsBySubject",
            vec![subject_key],
        );
        let Some(thunk) = storage
            .fetch(&address)
            .await
            .map_err(|e| format!("fetch ActiveProposalsBySubject failed: {e}"))?
        else {
            return Ok(Vec::new());
        };
        decode_active_proposal_ids(thunk.encoded())
    }

    fn decode_active_proposal_ids(bytes: &[u8]) -> Result<Vec<u128>, String> {
        Vec::<u128>::decode_all(&mut &bytes[..])
            .map_err(|e| format!("decode ActiveProposalsBySubject failed: {e}"))
    }

    /// `ProposalSubject::InstitutionCid(CidNumber)` 的 SCALE 键编码。 / The SCALE key encoding of `ProposalSubject::InstitutionCid(CidNumber)`.
    ///
    /// 链端 enum 变体 0 = InstitutionCid,其后是 `BoundedVec<u8>` 的 / The chain end enum variant 0 = InstitutionCid, and then `BoundedVec<u8>`
    /// Compact 长度 + UTF-8 CID 字节。不要把主账户 AccountId 当作提案归属键。 / Compact length + UTF-8 CID byte. Don't use the main account AccountId as the proposal attribution key.
    fn proposal_subject_institution_cid_key(cid_number: &str) -> Result<dynamic::Value, String> {
        if cid_number.is_empty() || cid_number.trim() != cid_number {
            return Err("institution CID is required".into());
        }
        Ok(dynamic::Value::unnamed_variant(
            "InstitutionCid",
            vec![dynamic::Value::from_bytes(cid_number.as_bytes())],
        ))
    }

    /// 一张票的完整身份；同钱包不同岗位、机构、提案或院次绝不相互覆盖。 / The full identity of a ticket; different positions, institutions, proposals or courts with the same wallet will never cover each other.
    #[derive(Debug, Clone, Hash, PartialEq, Eq)]
    pub(crate) struct BallotKey {
        pub(crate) proposal_id: u128,
        pub(crate) body_index: u32,
        pub(crate) institution_cid_number: String,
        pub(crate) role_code: String,
        pub(crate) person_cid: String,
    }

    impl BallotKey {
        pub(crate) fn seat_id(&self) -> String {
            // JSON 数组避免分隔符碰撞，仅用于 React 内部身份，不改变席位展示。 / The JSON array avoids the collision of separators and is only used for React internal identity without changing the seat display.
            serde_json::json!([
                self.proposal_id,
                self.body_index,
                self.institution_cid_number,
                self.role_code,
                self.person_cid
            ])
            .to_string()
        }
    }

    /// 读取某提案当前代表机构的逐席投票。 / Read the seat-by-seat voting of the current representative body of a proposal.
    ///
    /// 二级键是 `(body_index, InstitutionVoteTicket)`；同一钱包的多个岗位票据独立保留。 / The secondary key is `(body_index, InstitutionVoteTicket)`; multiple post bills in the same wallet are kept independently.
    pub(crate) async fn fetch_representative_ballots(
        proposal_id: u128,
        current_body: u32,
        at: [u8; 32],
    ) -> Result<HashMap<BallotKey, bool>, String> {
        let ws_url = chain_url::chain_ws_url()?;
        let client = chain_url::online_client(ws_url.as_str())
            .await
            .map_err(|e| format!("connect chain ws for representative ballots failed: {e}"))?;
        let storage = client.storage().at(subxt::utils::H256(at));
        // 部分键为 proposal_id，二级键保留院次与完整机构岗位票据。 / Part of the key is proposal_id, and the second key is reserved for the position of the institute and the complete institutional position.
        let query = dynamic::storage(
            "LegislationVote",
            "RepresentativeVotesByTicket",
            vec![dynamic::Value::u128(proposal_id as u128)],
        );
        let mut iter = storage
            .iter(query)
            .await
            .map_err(|e| format!("iterate RepresentativeVotesByTicket failed: {e}"))?;
        let mut ballots = HashMap::new();
        while let Some(entry) = iter.next().await {
            let kv = entry.map_err(|e| format!("read RepresentativeVotesByTicket failed: {e}"))?;
            let (body_index, ticket) = decode_representative_ticket_storage_key(&kv.key_bytes)?;
            if body_index != current_body {
                continue;
            }
            let mut raw = kv.value.encoded();
            let approve = bool::decode(&mut raw)
                .map_err(|e| format!("decode RepresentativeVotesByTicket value failed: {e}"))?;
            if !raw.is_empty() {
                return Err("representative ballot value has trailing bytes".into());
            }
            let key = BallotKey {
                proposal_id,
                body_index,
                institution_cid_number: String::from_utf8(ticket.role_subject.cid_number)
                    .map_err(|_| "ballot CID is not UTF-8")?,
                role_code: String::from_utf8(ticket.role_subject.role_code)
                    .map_err(|_| "ballot role is not UTF-8")?,
                person_cid: String::from_utf8(ticket.person_cid).map_err(|_| "投票人员CID非UTF-8")?,
            };
            if ballots.insert(key, approve).is_some() {
                return Err("duplicate representative ballot ticket".into());
            }
        }
        Ok(ballots)
    }

    #[derive(Debug, Clone)]
    pub(crate) struct FrozenSeat {
        pub body_index: u32,
        pub person_cid: String,
        pub role_code: String,
        pub role_name: String,
        pub account_id: Option<String>,
        pub name: String,
    }
    /// 一张提案的指定代表岗位冻结人员；人员失去现任或当前绑定不删除其原票据。 / The designated representative position of a proposal freezes the personnel; the original bill will not be deleted if the person loses the current or current binding.
    pub(crate) async fn fetch_frozen_seats(
        pid: u128,
        body: u32,
        cid: &str,
        role: &str,
        at: [u8; 32],
    ) -> Result<Vec<FrozenSeat>, String> {
        let client = chain_url::online_client(&chain_url::chain_ws_url()?)
            .await
            .map_err(|e| e.to_string())?;
        let storage = client.storage().at(subxt::utils::H256(at));
        let subject = entitybase::RoleSubject {
            cid_number: cid.as_bytes().to_vec(),
            role_code: role.as_bytes().to_vec(),
        };
        let raw = storage
            .fetch(&dynamic::storage(
                "VotingEngine",
                "RoleVoters",
                vec![
                    dynamic::Value::u128(pid),
                    dynamic::Value::named_composite([
                        (
                            "cid_number",
                            dynamic::Value::from_bytes(&subject.cid_number),
                        ),
                        ("role_code", dynamic::Value::from_bytes(&subject.role_code)),
                    ]),
                ],
            ))
            .await
            .map_err(|e| e.to_string())?
            .ok_or("立法代表岗位冻结人员缺失")?;
        let persons = Vec::<Vec<u8>>::decode_all(&mut raw.encoded()).map_err(|e| e.to_string())?;
        if persons.is_empty() || persons.windows(2).any(|p| p[0] >= p[1]) {
            return Err("冻结人员为空、重复或未排序".into());
        }
        let role_name = storage
            .fetch(&dynamic::storage(
                "PublicEntity",
                "InstitutionRoles",
                vec![
                    dynamic::Value::from_bytes(cid.as_bytes()),
                    dynamic::Value::from_bytes(role.as_bytes()),
                ],
            ))
            .await
            .map_err(|e| e.to_string())?
            .map(|v| {
                entitybase::InstitutionRole::<Vec<u8>, Vec<u8>, Vec<u8>>::decode_all(&mut v.encoded())
                    .map(|r| String::from_utf8_lossy(&r.role_name).into_owned())
                    .map_err(|e| e.to_string())
            })
            .transpose()?
            .unwrap_or_else(|| role.to_string());
        let mut seats = Vec::new();
        for person in persons {
            if !primitives::cid::number::parse_cid_number_parts_bytes(&person)
                .is_ok_and(|p| p.institution == *b"CTZN")
            {
                return Err("代表冻结人员不是规范公民CID".into());
            }
            let person = String::from_utf8(person).map_err(|_| "冻结人员CID非UTF-8")?;
            let identity = onchina::chain_identity::read_citizen_identity_at(&person, Some(at)).await?;
            let account_id = identity
                .active_binding()
                .map(|(a, _)| format!("0x{}", hex::encode(a)));
            let name = identity
                .candidate
                .map(|p| {
                    format!(
                        "{}{}",
                        String::from_utf8_lossy(&p.family_name),
                        String::from_utf8_lossy(&p.given_name)
                    )
                })
                .unwrap_or_default();
            seats.push(FrozenSeat {
                body_index: body,
                person_cid: person,
                role_code: role.into(),
                role_name: role_name.clone(),
                account_id,
                name,
            });
        }
        Ok(seats)
    }

    #[cfg(test)]
    #[allow(clippy::expect_used, clippy::unwrap_used)]
    mod tests {
        legislation_display_tests!(display_chain_read);
    }
}
/// 免登录只读 HTTP 入口(`GET /api/public/legislation/display/board`)。 / Login-free read-only HTTP entry (`GET /api/public/legislation/display/board`).
pub(crate) mod handler {
    //! 按节点绑定机构提供免登录立法大屏快照及短期缓存。 / By node binding agency provides login-free legislative large-screen snapshots and short-term caches.

    use std::sync::OnceLock;
    use std::time::{Duration, Instant};

    use axum::{
        extract::State,
        http::StatusCode,
        response::{IntoResponse, Response},
        Json,
    };
    use tokio::sync::Mutex;

    use crate::{api_error, AppState};
    use onchina::authentication::repo;
    use onchina::chain_runtime::identity_from_binding_parts;
    use onchina::response::ApiResponse;

    use super::model::DisplayBoard;
    use super::service;

    /// 大屏看板缓存 TTL:远短于前端 12s 轮询,主要用于合并并发请求为单次链读扇出。 / Dashboard cache TTL: much shorter than the frontend's 12-second polling interval, primarily to coalesce concurrent requests into one chain-read fan-out.
    const BOARD_CACHE_TTL: Duration = Duration::from_secs(3);

    struct CachedBoard {
        at: Instant,
        board: DisplayBoard,
    }

    /// 节点级单例看板缓存(每节点仅一个绑定机构,故全局单例即可,无需按机构分键)。 / Node-level single instance Kanban cache (there is only one binding institution for each node, so the global single instance is fine, and there is no need to divide the keys by mechanism).
    fn board_cache() -> &'static Mutex<Option<CachedBoard>> {
        static CACHE: OnceLock<Mutex<Option<CachedBoard>>> = OnceLock::new();
        CACHE.get_or_init(|| Mutex::new(None))
    }

    /// 辖区文案:省·市;皆空(国家级)为「全国」。 / Jurisdictional copywriting: provinces and cities; all empty (national level) is "national".
    fn scope_label(province: Option<&str>, city: Option<&str>) -> String {
        let parts: Vec<&str> = [province, city]
            .into_iter()
            .flatten()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .collect();
        if parts.is_empty() {
            "全国".to_string()
        } else {
            parts.join(" · ")
        }
    }

    /// 大屏看板快照(本节点绑定机构:名册 × 活跃立法提案 × 逐席投票)。 / Large-screen Kanban Snapshot (This Node Binding Organization: Roster × Active Legislative Proposal × Vote One-By-Seat).
    pub(crate) async fn display_board(State(state): State<AppState>) -> Response {
        match cached_board(&state).await {
            Ok(board) => Json(ApiResponse {
                code: 0,
                message: "ok".to_string(),
                data: board,
            })
            .into_response(),
            Err(resp) => resp,
        }
    }

    /// 单飞 + TTL 缓存:持异步锁串行化构建,新鲜期内并发/高频请求直接复用快照, / Single flight + TTL cache: serialized construction with asynchronous lock, direct reuse of snapshots for concurrent/high-frequency requests during the fresh period,
    /// 链读扇出每 TTL 窗口至多一次(对无鉴权端点是链读放大的主要抑制手段)。 / Chain reading fans out of each TTL window at most once (the main means of inhibiting chain reading amplification for uncensored endpoints).
    async fn cached_board(state: &AppState) -> Result<DisplayBoard, Response> {
        let mut guard = board_cache().lock().await;
        if let Some(cached) = guard.as_ref() {
            if cached.at.elapsed() < BOARD_CACHE_TTL {
                return Ok(cached.board.clone());
            }
        }
        let board = build_board_uncached(state).await?;
        *guard = Some(CachedBoard {
            at: Instant::now(),
            board: board.clone(),
        });
        Ok(board)
    }

    /// 冷路径:解析节点绑定 → 身份 → 装配看板。错误细节仅落日志,对外回固定文案。 / Cold path: parse node binding → identity → assembly board. The details of the error are only in the log, and the fixed copy is returned to the outside.
    async fn build_board_uncached(state: &AppState) -> Result<DisplayBoard, Response> {
        let binding = match repo::active_node_binding(&state.db) {
            Ok(Some(binding)) => binding,
            Ok(None) => {
                return Err(api_error(
                    StatusCode::NOT_FOUND,
                    1004,
                    "node is not bound to any institution",
                ));
            }
            Err(err) => {
                tracing::error!(error = %err, "display board: read node binding failed");
                return Err(api_error(
                    StatusCode::INTERNAL_SERVER_ERROR,
                    5001,
                    "service temporarily unavailable",
                ));
            }
        };
        // 绑定表只存链上身份键；名称与授权作用域在使用点从各自真源临时派生。 / The binding table only stores the identity key on the chain; the name and authorization scope are temporarily derived from their respective true sources at the point of use.
        let candidate = match state
            .db
            .with_client(move |conn| repo::candidate_for_binding_conn(conn, &binding))
        {
            Ok(candidate) => candidate,
            Err(err) => {
                tracing::warn!(error = %err, "display board: binding metadata derivation failed");
                return Err(api_error(
                    StatusCode::BAD_REQUEST,
                    1001,
                    "node configuration error",
                ));
            }
        };
        let identity = match identity_from_binding_parts(
            &candidate.institution_code,
            candidate.institution_cid_number.as_deref(),
        ) {
            Ok(identity) => identity,
            Err(err) => {
                tracing::warn!(error = %err, "display board: node binding is misconfigured");
                return Err(api_error(
                    StatusCode::BAD_REQUEST,
                    1001,
                    "node configuration error",
                ));
            }
        };
        let label = scope_label(
            candidate.scope_province_name.as_deref(),
            candidate.scope_city_name.as_deref(),
        );
        service::build_display_board(
            &identity,
            candidate.institution_code.clone(),
            candidate.short_name.clone(),
            label,
        )
        .await
        .map_err(|err| {
            tracing::warn!(error = %err, "display board: assemble from chain failed");
            api_error(
                StatusCode::BAD_GATEWAY,
                5002,
                "upstream chain data unavailable",
            )
        })
    }

    #[cfg(test)]
    mod tests {
        legislation_display_tests!(display_handler);
    }
}
/// 大屏看板 DTO(机构头 + 名册 + 每个活跃提案的进度与席位)。 / Large-screen billboard DTO (institution head + roster + progress and seat of each active proposal).
pub(crate) mod model {
    //! 定义立法大屏的席位、活跃提案和看板响应模型。 / Define the seats, active proposals and kanban response models on the legislative big screen.

    use serde::Serialize;

    use crate::chain_read_proposal::LegProposalState;

    /// 单个席位(议员)对当前提案的投票态。 / The voting status of a single seat (member) on the current proposal.
    #[derive(Debug, Clone, Serialize)]
    #[serde(rename_all = "camelCase")]
    pub(crate) struct SeatView {
        /// 完整票据身份，仅供前端稳定 key 使用。 / The identity of the complete bill is only for the use of the front-end stable key.
        pub(crate) ticket_id: String,
        pub(crate) role_code: String,
        /// 人员当前有效绑定账户；没有绑定时保留冻结人员CID和票据。 / The personnel are currently validly bound to the account; if there is no binding, the frozen personnel CID and bills are kept.
        pub(crate) account_id: Option<String>,
        pub(crate) person_cid: String,
        /// 姓名只取同块identity可用资料；缺失时留空，不推造历史姓名。 / The name only takes the available information of the same block of identity; leave it blank when it is missing, and do not create a historical name.
        pub(crate) name: String,
        /// 机构岗位名称(链上 entity 任职关系)。 / Institutional job title (on-chain entity service relationship).
        #[serde(rename = "title")]
        pub(crate) role_name: String,
        /// 该席位对本提案的院内投票:`Some(true)`=赞成 / `Some(false)`=反对 / `None`=未投。 / The seat voted in the house for this proposal: `Some(true)`=in favor / `Some(false)`=no/ `None`=non.
        pub(crate) vote: Option<bool>,
    }

    /// 单个活跃提案的看板视图(进度投影 + 席位板 + 聚合计数)。 / Kanban view of a single active proposal (progress projection + seat board + aggregate count).
    #[derive(Debug, Clone, Serialize)]
    #[serde(rename_all = "camelCase")]
    pub(crate) struct ActiveProposalView {
        /// 提案进度只读投影(阶段/状态/计票,复用 `LegProposalState`)。 / The progress of the proposal is read-only projection (stage/status/counting, reuse `LegProposalState`).
        pub(crate) state: LegProposalState,
        /// 本机构议员对该提案的逐席投票。 / The members of this body voted on the proposal one by one.
        pub(crate) seats: Vec<SeatView>,
        /// 赞成席位数。 / The number of seats in favor.
        pub(crate) approved_count: u32,
        /// 反对席位数。 / The number of opposing seats.
        pub(crate) rejected_count: u32,
        /// 未投席位数。 / The number of uncast seats.
        pub(crate) pending_count: u32,
    }

    /// 大屏看板顶层快照(本节点机构 + 名册规模 + 活跃提案列表)。 / Top-level snapshot of the large-screen board (node organization + roster scale + active proposal list).
    #[derive(Debug, Clone, Serialize)]
    #[serde(rename_all = "camelCase")]
    pub(crate) struct DisplayBoard {
        /// 本节点绑定机构码(如 `NRP`)。 / This node binds the institutional code (such as `NRP`).
        pub(crate) institution_code: String,
        /// 机构简称(单源 `short_name`;未加载为 `None`)。 / The abbreviation of the institution (single source `short_name`; not loaded as `None`).
        pub(crate) short_name: Option<String>,
        /// 辖区文案(省·市;国家级为「全国」)。 / Jurisdictional copywriting (provincial and municipal; national level is "national").
        pub(crate) scope_label: String,
        /// 本机构议员岗位的有效人员任职数。 / The number of valid personnel in the position of members of the institution.
        pub(crate) roster_total: u32,
        /// 活跃立法提案看板(仅 kind=立法;无活跃提案时为空)。 / Active legislative proposal board (only kind = legislation; empty when there is no active proposal).
        pub(crate) active_proposals: Vec<ActiveProposalView>,
    }
}
/// 名册 × 活跃提案 × 逐席投票的聚合装配。 / Roster × Active Proposal × Converged Assembly of Vote by Seat.
pub(crate) mod service {
    //! 将议员名册、活跃提案和逐席投票装配为只读看板。 / The list of members, active proposals and seat-by-seat voting are assembled into read-only boards.

    use std::collections::HashMap;

    use crate::chain_read_proposal::{fetch_proposal_state_at, LegProposalState};
    use onchina::chain_runtime::NodeInstitutionIdentity;
    use onchina::institutions::fetch_active_assignments_onchain;

    use super::chain_read::{
        fetch_active_proposal_ids, fetch_frozen_seats, fetch_representative_ballots, BallotKey,
        FrozenSeat,
    };
    use super::model::{ActiveProposalView, DisplayBoard, SeatView};

    /// 立法提案种类判别式(对齐链端 engingcore `PROPOSAL_KIND_LEGISLATION`)。 / Legislative proposal type discrimination (align chain end engingcore `PROPOSAL_KIND_LEGISLATION`).
    const PROPOSAL_KIND_LEGISLATION: u8 = 2;

    /// 装配本节点机构的大屏看板:名册 + 活跃立法提案(逐席投票)。 / Assemble the large-screen billboard of this node institution: roster + active legislative proposal (voting one-by-seat).
    ///
    /// 活跃提案来自 `ActiveProposalsBySubject[InstitutionCid(cid_number)]`;逐个取进度投影, / Active proposals come from `ActiveProposalsBySubject[InstitutionCid(cid_number)]`; take the progress projection one by one,
    /// 非法律提案（无 `LegislationMetas`）或已清理者跳过。 / Non-legal proposals (no `LegislationMetas`) or those who have been cleaned up should skip.
    pub(crate) async fn build_display_board(
        identity: &NodeInstitutionIdentity,
        institution_code: String,
        short_name: Option<String>,
        scope_label: String,
    ) -> Result<DisplayBoard, String> {
        let at = onchina::chain_runtime::finalized_block_hash().await?;
        let roster = fetch_active_assignments_onchain(identity)
            .await?
            .unwrap_or_default();
        // FRG 是唯一机构身份；其任职地域不产生立法提案。 / FRG is the only institutional identity; its area of office does not produce legislative proposals.
        let active_ids = if onchina::chain_runtime::is_tier1_registry(&institution_code) {
            Vec::new()
        } else {
            fetch_active_proposal_ids(&identity.cid_number, at).await?
        };

        let mut active_proposals = Vec::new();
        for proposal_id in active_ids {
            let Some(state) = fetch_proposal_state_at(proposal_id, at).await? else {
                continue;
            };
            if state.kind != PROPOSAL_KIND_LEGISLATION {
                continue;
            }
            let subjects =
                crate::chain_read_proposal::representative_subjects_at(proposal_id, at).await?;
            let mut frozen = Vec::new();
            let mut ballots = HashMap::new();
            for (index, subject) in subjects
                .iter()
                .enumerate()
                .filter(|(_, s)| s.cid_number == identity.cid_number.as_bytes())
            {
                let role = std::str::from_utf8(&subject.role_code).map_err(|_| "代表岗位非UTF-8")?;
                frozen.extend(
                    fetch_frozen_seats(proposal_id, index as u32, &identity.cid_number, role, at)
                        .await?,
                );
                ballots.extend(fetch_representative_ballots(proposal_id, index as u32, at).await?);
            }
            active_proposals.push(build_active_proposal_view(
                state,
                &identity.cid_number,
                &frozen,
                &ballots,
            ));
        }

        Ok(DisplayBoard {
            institution_code,
            short_name,
            scope_label,
            roster_total: roster.len() as u32,
            active_proposals,
        })
    }

    /// 名册左连接逐席投票 → 席位板 + 聚合计数(纯装配,可单测)。 / The left link of the roster is seat-by-seat voting → seat board + aggregate counting (pure assembly, can be tested alone).
    fn build_active_proposal_view(
        state: LegProposalState,
        institution_cid: &str,
        roster: &[FrozenSeat],
        ballots: &HashMap<BallotKey, bool>,
    ) -> ActiveProposalView {
        let mut seen = std::collections::HashSet::new();
        let seats: Vec<SeatView> = roster
            .iter()
            .filter_map(|p| {
                let key = BallotKey {
                    proposal_id: state.proposal_id,
                    body_index: p.body_index,
                    institution_cid_number: institution_cid.to_string(),
                    role_code: p.role_code.clone(),
                    person_cid: p.person_cid.clone(),
                };
                if !seen.insert(key.clone()) {
                    return None;
                }
                Some(SeatView {
                    ticket_id: key.seat_id(),
                    role_code: p.role_code.clone(),
                    account_id: p.account_id.clone(),
                    person_cid: p.person_cid.clone(),
                    name: p.name.clone(),
                    role_name: p.role_name.clone(),
                    vote: ballots.get(&key).copied(),
                })
            })
            .collect();
        let approved_count = seats.iter().filter(|s| s.vote == Some(true)).count() as u32;
        let rejected_count = seats.iter().filter(|s| s.vote == Some(false)).count() as u32;
        let pending_count = seats.iter().filter(|s| s.vote.is_none()).count() as u32;
        ActiveProposalView {
            state,
            seats,
            approved_count,
            rejected_count,
            pending_count,
        }
    }

    #[cfg(test)]
    mod tests {
        legislation_display_tests!(display_service);
    }
}
