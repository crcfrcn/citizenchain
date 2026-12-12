//! 验证修宪分类和表决阈值。 / Verify amendment classification and vote thresholds.

mod constitution {

    use crate::constitution::*;
    use crate::count_const::IMMUTABLE_CONSTITUTION_ARTICLES;

    // 第一章为 1–52 条，含八条禁改条款。 / Chapter one spans articles 1–52 and includes eight immutable articles.
    const CORE_CHAPTER: [u32; 5] = [4, 5, 6, 18, 20];

    #[test]
    fn empty_change_is_no_change() {
        assert_eq!(
            classify(&[], &CORE_CHAPTER, &IMMUTABLE_CONSTITUTION_ARTICLES),
            AmendmentScope::NoChange
        );
    }

    #[test]
    fn touching_immutable_article_is_violation() {
        // 第 19 条不可修改。 / Article 19 is immutable.
        assert_eq!(
            classify(&[19], &CORE_CHAPTER, &IMMUTABLE_CONSTITUTION_ARTICLES),
            AmendmentScope::ImmutableViolation
        );
    }

    #[test]
    fn touching_core_chapter_requires_special() {
        // 第 5 条属于核心章。 / Article 5 is in the core chapter.
        assert_eq!(
            classify(&[5], &CORE_CHAPTER, &IMMUTABLE_CONSTITUTION_ARTICLES),
            AmendmentScope::CoreChapter
        );
    }

    #[test]
    fn touching_general_chapter_requires_major() {
        // 第 60 条属于一般章。 / Article 60 is in a general chapter.
        assert_eq!(
            classify(&[60], &CORE_CHAPTER, &IMMUTABLE_CONSTITUTION_ARTICLES),
            AmendmentScope::GeneralOnly
        );
    }

    #[test]
    fn immutable_takes_priority_over_core_and_general() {
        // 禁改条款优先于核心章。 / Immutable articles take precedence over core amendments.
        assert_eq!(
            classify(&[5, 60, 1], &CORE_CHAPTER, &IMMUTABLE_CONSTITUTION_ARTICLES),
            AmendmentScope::ImmutableViolation
        );
    }

    #[test]
    fn core_takes_priority_over_general() {
        // 核心章优先于一般章。 / Core amendments take precedence over general ones.
        assert_eq!(
            classify(&[60, 6], &CORE_CHAPTER, &IMMUTABLE_CONSTITUTION_ARTICLES),
            AmendmentScope::CoreChapter
        );
    }

    #[test]
    fn referendum_passes_at_seventy_seventy() {
        // 85 人参与且 80 人赞成，通过。 / Pass with turnout of 85 and 80 approvals.
        assert!(referendum_passed(100, 80, 5));
        // 测试 70% 参与和 70% 赞成的边界。 / Test 70% turnout and approval boundaries.
        assert!(referendum_passed(100, 70, 0));
        assert!(referendum_passed(10, 7, 3)); // 全员参与，七成赞成 / Full turnout and 70% approval
    }

    #[test]
    fn referendum_fails_below_threshold() {
        assert!(!referendum_passed(100, 60, 5)); // 参与率为 65% / 65% turnout
        assert!(!referendum_passed(100, 40, 40)); // 参与率达标，赞成率为 50% / Turnout passes but approval is 50%
        assert!(!referendum_passed(0, 0, 0)); // 无选民即失败 / Fail with no eligible voters
        assert!(!referendum_passed(100, 0, 0)); // 无人参与即失败 / Fail with no turnout
    }

    #[test]
    fn guard_review_needs_four_approvals() {
        assert!(guard_review_passed(4)); // 恰好四票 / Exactly four votes
        assert!(guard_review_passed(7)); // 全票通过 / Unanimous approval
        assert!(!guard_review_passed(3)); // 三票不足 / Three votes are insufficient
        assert!(!guard_review_passed(0));
    }
}
