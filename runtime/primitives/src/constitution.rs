//! 分类宪法修改范围，并判定公投与护法审查的通过条件。 / Classify the scope of constitutional amendment, and determine the conditions for passing the examination of the public protection law.

pub const CONSTITUTION_CORE_CHAPTER_INDEX: usize = 0;

/// 一次修宪改动的范围判定结果,决定它**要求**的表决档位。 / The result of the scope judgment of a constitutional amendment and change determines the voting stage of its **requirement**.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AmendmentScope {
    /// 未改动任何条文(空提案),应拒绝。 / If no provision has been changed (empty proposal), it should be rejected.
    NoChange,
    /// 触碰了不可修改条款(违反第十九条禁改清单),应拒绝。 / If you touch the non-modifying clause (violation of the prohibition list of Article 19), you should refuse.
    ImmutableViolation,
    /// 触碰了第一章总则的核心(非禁改)条款 → 要求特别案 Special + 强制公投。 / Touch the core (non-prohibited) clause of the General Provisions of Chapter 1 → Require a special case Special + compulsory referendum.
    CoreChapter,
    /// 仅触碰第二章及以后的一般条款 → 要求重要案 Major。 / Only touch the general terms of Chapter II and beyond → Require important cases Major.
    GeneralOnly,
}

/// 纯判定:由「变更条号」「核心章条号」「不可修改清单」决定本次改动落在哪一档。 / Pure judgment: The "change bar number", "core chapter bar number" and "non-modification list" determine which file the change falls into.
///
/// - `changed`:新旧宪法逐条 diff 出的变更条号(增/删/改任一即变更),顺序不限、可含重复。 / - `changed`: The change number of the old and new constitutions (add/delete/change any one is changed), the order is not limited, and it can be repeated.
/// - `core`:第一章总则(核心章)的全部条号;禁改条虽在核心章内,但判定时禁改优先归入 / - `core`: All numbers of Chapter I General Provisions (core Chapter); Although the prohibition of modification is in the core chapter, the prohibition of modification is prioritized at the time of judgment.
///   [`AmendmentScope::ImmutableViolation`],故调用方无需预先剔除。 / [`AmendmentScope::ImmutableViolation`], so the caller does not need to be eliminated in advance.
/// - `immutable`:不可修改条款清单(第十九条禁改的 8 条)。 / - `immutable`: a list of terms that cannot be modified (Article 19 Prohibited from changing Article 8).
///
/// 判定优先级:禁改 > 核心章 > 一般章,确保同批改动里只要触及更严的一档即按更严处理。 / Determine the priority: forbidden to change > core chapter > general chapter, to ensure that as long as it touches a stricter file in the same batch of changes, it will be dealt with more strictly.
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

/// 立法公投通过口径(公民宪法:≥70% 参与 + ≥70% 赞成,赞成率以参与者为基数)。 / Legislative referendum pass caliber (citizen constitution: ≥70% participation + ≥70% approval, the approval rate is based on participants).
///
/// 全链单源:runtime `legislationvote` 结算与节点守卫「核心章公投凭据」背书共用同一口径, / Whole chain single source: runtime `legislationvote` settlement and node guard "core chapter referendum credentials" endorsement share the same caliber,
/// 禁止两份漂移(节点侧 `check_core_chapter_tier` 的 follow-up 直接调本函数)。 / Prohibit two drifts (follow-up direct modulation function of `check_core_chapter_tier` on the node side).
/// `eligible`=公投选民总数,`yes`/`no`=赞成/反对票数。分母为 0 或零参与 → 不通过(fail-closed)。 / `eligible` = the total number of referendum voters, `yes`/`no` = yes/no votes. The denominator is 0 or zero participation → fail-closed.
pub fn referendum_passed(eligible: u64, yes: u64, no: u64) -> bool {
    let casted = yes.saturating_add(no);
    if eligible == 0 || casted == 0 {
        return false;
    }
    casted.saturating_mul(100) >= eligible.saturating_mul(70)
        && yes.saturating_mul(100) >= casted.saturating_mul(70)
}

/// 护宪大法官终审通过阈值(公民宪法第21条:7 名护宪大法官中 4 名及以上赞成)。 / The final pass of the threshold of the Supreme Court of the Constitution (Article 21 of the Civil Constitution: 4 or more of the 7 Supreme Courts of the Constitution are in favor).
/// 全链单源:legislationvote 终审结算与节点守卫「护宪终审凭据」背书共用,禁止两份漂移。 / Full-chain single source: legislationvote final settlement and node guard "constitutional protection final credentials" endorsement are shared, and two drifts are prohibited.
pub const CONSTITUTION_GUARD_APPROVAL_THRESHOLD: u32 = 4;

/// 护宪大法官终审通过口径(第21条):赞成票数 ≥ 4。`approve`=护宪大法官赞成票数。 / The final approval of the Constitutional Court Justice (Article 21): The number of votes in favor ≥ 4. `approve` = the number of votes in favor of the Constitutional Protection Judge.
/// runtime `legislationvote` 结算与节点守卫核心同一口径,禁止两份。 / Runtime `legislationvote` settlement is the same caliber as the node guard core, and two copies are prohibited.
pub fn guard_review_passed(approve: u32) -> bool {
    approve >= CONSTITUTION_GUARD_APPROVAL_THRESHOLD
}
