//! 运行期审计记录和目录核验。

pub mod audit_runtime {
    //! 提供运行期审计记录追加及显式维护辅助。 / Provide additional audit records and explicit maintenance assistance during the operation period.

    use onpsql::db::SqlConnection;
    use crate::AppState;

    /// 审计日志只存"事实"——detail 是结构化 JSON(键小写蛇形,值存系统原值: / The audit log only saves "facts" - detail is structured JSON (key lowercase snake, value storage system original value:
    /// 代码/布尔/原始字段),不得写展示文案;人话翻译统一归前端操作记录渲染器 / Code/Boolean/original field), do not write display copy; human language translation is unified to the front-end operation record renderer
    /// (OperationRecords 的键名/值映射),文案改版零后端改动且历史行同样适用。 / (Key name/value mapping of OperationRecords), zero back-end changes for copywriting revision and history lines are also applicable.
    #[allow(clippy::too_many_arguments)]
    pub fn append_audit_log(
        state: &AppState,
        action: &'static str,
        actor_account_id: &str,
        target_cid: Option<String>,
        detail: serde_json::Value,
    ) {
        let actor_account_id = crate::crypto::pubkey::normalize_account_id(actor_account_id);
        let action = action.to_string();
        let log_action = action.clone();
        // 审计归属「办理该动作的注册局」= 本节点自身作用域(省/市),与目标 CID 无关。 / The audit belongs to the "registrar that handles the action" = the scope of this node itself (provincial/city), which has nothing to do with the target CID.
        // 目标 CID 只作关联列 target_cid:人主体目标 R5 去地域化不载省市,机构目标省市也不代表办理局。 / The target CID is only an associated column target_cid: human subject target R5 de-regionalization does not contain provinces and cities, and the institutional target provinces and cities do not represent the processing bureau.
        // 单一真源 resolve_node_scope(与审计读侧管理员作用域同源);节点未绑定机构 = 非法调用, / Single true source resolve_node_scope (same source as the scope of the audit read-side administrator); the node is not bound to the institution = illegal call,
        // 丢弃不写(禁止兜底/退化,绝不落到错误分区)。 / Discard without writing: no fallback or degradation is allowed, and data must never enter the wrong partition.
        let (province_code, city_code) = match crate::institutions::resolve_node_scope(&state.db) {
            Ok(Some((_is_federal, scope))) => {
                let city = (scope.city_code != "000").then_some(scope.city_code);
                (scope.province_code, city)
            }
            Ok(None) => {
                tracing::warn!(action = %log_action, "append audit dropped: node unbound, no registrar scope");
                return;
            }
            Err(err) => {
                tracing::warn!(action = %log_action, error = %err, "append audit dropped: resolve node scope failed");
                return;
            }
        };
        if let Err(err) = state.db.with_client(move |conn| {
            conn.write_rows(
                onpsql::db::sql::audit::APPEND_AUDIT_LOG_INSERT,
                &[
                    &province_code,
                    &city_code,
                    &actor_account_id,
                    &action,
                    &target_cid,
                    &detail,
                ],
            )
            .map_err(|e| format!("insert audit failed: {e}"))?;
            Ok(())
        }) {
            tracing::warn!(action = %log_action, error = %err, "append audit failed");
        }
    }
}
