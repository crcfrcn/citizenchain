//! 判定非法人组织的挂靠要求、父主体资格及行政范围。 / Determine the dependent requirements, parent-subject qualifications and administrative scope of unincorporated organizations.

use crate::codes::{code, AdminLevel};

pub fn requires_parent(institution_code: &str) -> bool {
    // 个体经营(SFGT)/无限合伙(SFGP)是独立非法人;只有非法人组织(UNIN)必须挂靠法人父级。 / Self-employment (SFGT)/Infinite Partnership (SFGP) is an independent unincorporated person; only an unincorporated organization (UNIN) must rely on the legal person's parent level.
    institution_code == "UNIN"
}

pub fn can_attach_to_parent(parent_institution_code: &str) -> bool {
    // 父级是公法人或私法人才可作所属法人。 / Only a public legal person or a private legal person can be a legal person.
    code::institution_code_from_str(parent_institution_code)
        .is_some_and(|c| code::is_public_legal_code(&c) || code::is_private_legal_code(&c))
}

pub fn parent_subject_requirement_message() -> &'static str {
    "所属法人必须是私法人(S)或公法人(G)"
}

/// 非法人落位地域规则(由所属法人的行政层级决定)。 / Geographical rules for the location of illegal persons (determined by the administrative level of the legal person to which they belong).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ParentLocalityRule {
    /// 全国不限(私法人父级、国家级公权机构父级) / Nationwide is not limited (parent level of private legal persons, parent level of national public authority institutions)
    Nationwide,
    /// 同省(省级公权机构父级) / The same province (provincial public authority parent level)
    SameProvince,
    /// 同市(市/镇级公权机构、手动公权机构、法人教育机构父级) / The same city (municipal/town-level public authority institutions, manual public authority institutions, parent-level legal person educational institutions)
    SameCity,
}

/// 判定父级是否学校/大学(公立 GUN/私立 SUN/教会 JUN 大学 + 公立 GSCH/私立 SFSC/教会 JSCH 学校)。 / Determine whether the parent level is a school/university (public GUN/private SUN/church JUN University + public GSCH/private SFSC/church JSCH school).
/// 教育委员会(NED/CEDU)是公权委员会,不是学校,不算分校所属法人。 / The Education Board (NED/CEDU) is a public authority committee, not a school, and it is not a legal person belonging to a branch.
pub(crate) fn parent_is_education_school(parent_institution_code: &str) -> bool {
    matches!(
        parent_institution_code,
        "GUN" | "SUN" | "JUN" | "GSCH" | "SFSC" | "JSCH"
    )
}

/// 所属法人的地域规则: / The geographical rules of the legal person to which it belongs:
/// - 私法人(S)父级 → 全国不限(唯一允许跨省市;S+JY 学校例外,分校与本部同市); / - Private legal person (S) parent level → unlimited nationwide (the only one allowed to cross-provincial and city; S+JY school except, the branch school is in the same city as the department);
/// - 法人教育机构父级 → 同市; / - The parent level of the legal person education institution → the same city;
/// - 公法人(G)父级按机构码行政层级:市级/镇级/无层级(含手动公权机构)→ 同市, / - The parent level of the public legal person (G) according to the institutional code administrative level: municipal level/town level/no level (including manual public authority institutions) → the same city,
///   省级 → 同省,国家级 → 全国。 / Provincial → the same province, national → national.
pub(crate) fn parent_locality_rule(parent_institution_code: &str) -> ParentLocalityRule {
    if parent_is_education_school(parent_institution_code) {
        return ParentLocalityRule::SameCity;
    }
    if code::institution_code_from_str(parent_institution_code)
        .is_some_and(|c| code::is_private_legal_code(&c))
    {
        return ParentLocalityRule::Nationwide;
    }
    // 公法人(G)按机构码行政层级判级 / Public and legal persons (G) are graded according to the administrative hierarchy of the institution code
    match code::institution_code_from_str(parent_institution_code)
        .and_then(|c| code::admin_level(&c))
    {
        Some(AdminLevel::National) => ParentLocalityRule::Nationwide,
        Some(AdminLevel::Province) => ParentLocalityRule::SameProvince,
        // 市级、镇级及一切无层级公权机构 → 同市 / Municipal, town and all non-level public authority institutions → the same city
        Some(AdminLevel::City) | Some(AdminLevel::Town) | None => ParentLocalityRule::SameCity,
    }
}

/// 校验非法人落位省市是否符合所属法人的地域规则,违规时返回提示文案。 / Check whether the province and city where the unincorporated person is located meet the geographical rules of the legal person to which it belongs, and return the prompt copy in case of violation.
pub(crate) fn locality_violation(
    rule: ParentLocalityRule,
    parent_province: &str,
    parent_city: &str,
    f_province: &str,
    f_city: &str,
) -> Option<&'static str> {
    match rule {
        ParentLocalityRule::Nationwide => None,
        ParentLocalityRule::SameProvince => {
            if parent_province == f_province {
                None
            } else {
                Some("省级公权机构所属的非法人只能落位本省")
            }
        }
        ParentLocalityRule::SameCity => {
            if parent_province == f_province && parent_city == f_city {
                None
            } else {
                Some("该所属法人的非法人只能落位同一市")
            }
        }
    }
}

/// 非法人(UNIN)是通用从属机构,可挂任意法人父级(S/G):挂学校即分校、挂政府即下属、 / Unincorporated persons (UNIN) are general subordinate institutions, which can hang any legal person at the parent level (S/G): hanging school is a branch school, hanging government is subordinates,
/// 挂公司即分支。父级合法性由 [`can_attach_to_parent`] 校验,机构码不做交叉约束。 / Hanging the company is a branch. The legality of the parent level is verified by [`can_attach_to_parent`], and the institutional code is not cross-constrained.
pub(crate) fn code_consistency_violation(
    _f_institution_code: &str,
    _parent_institution_code: &str,
) -> Option<&'static str> {
    None
}

/// 非法人盈利属性附属于所属法人:公法人父级恒非盈利(0),私法人父级继承其 p1。 / The profit attribute of the incorporated person is attached to the affiliated legal person: the parent level of the public legal person is always non-profit (0), and the parent level of the private legal person inherits its p1.
pub(crate) fn inherited_p1(parent_institution_code: &str, parent_p1: &str) -> String {
    if code::institution_code_from_str(parent_institution_code)
        .is_some_and(|c| code::is_public_legal_code(&c))
    {
        "0".to_string()
    } else {
        parent_p1.to_string()
    }
}

#[cfg(test)]
#[path = "../tests/institutions_subjects_unincorporated_org.rs"]
mod tests;
