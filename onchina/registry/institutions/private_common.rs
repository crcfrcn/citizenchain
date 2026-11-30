//! 定义私权机构分类及其固定或实例指定的输入规则。 / Define the classification of private rights institutions and their fixed or instance-specified input rules.

use serde::{Deserialize, Serialize};

use crate::institutions::private::participants::ParticipantRole;
use onchina::institutions::CreateInstitutionInput;

/// 私权机构业务类型。 / Business type of private rights institutions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub(crate) enum PrivateType {
    Sole,
    Partnership,
    Company,
    Corporation,
    Welfare,
    Association,
}

impl PrivateType {
    pub(crate) fn from_str(value: &str) -> Option<Self> {
        match value.trim() {
            onchina::institutions::PRIVATE_TYPE_SOLE => Some(Self::Sole),
            onchina::institutions::PRIVATE_TYPE_PARTNERSHIP => Some(Self::Partnership),
            onchina::institutions::PRIVATE_TYPE_COMPANY => Some(Self::Company),
            onchina::institutions::PRIVATE_TYPE_CORPORATION => Some(Self::Corporation),
            onchina::institutions::PRIVATE_TYPE_WELFARE => Some(Self::Welfare),
            onchina::institutions::PRIVATE_TYPE_ASSOCIATION => Some(Self::Association),
            _ => None,
        }
    }

    pub(crate) fn as_code(self) -> &'static str {
        match self {
            Self::Sole => onchina::institutions::PRIVATE_TYPE_SOLE,
            Self::Partnership => onchina::institutions::PRIVATE_TYPE_PARTNERSHIP,
            Self::Company => onchina::institutions::PRIVATE_TYPE_COMPANY,
            Self::Corporation => onchina::institutions::PRIVATE_TYPE_CORPORATION,
            Self::Welfare => onchina::institutions::PRIVATE_TYPE_WELFARE,
            Self::Association => onchina::institutions::PRIVATE_TYPE_ASSOCIATION,
        }
    }

    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Sole => "个体经营",
            Self::Partnership => "合伙企业",
            Self::Company => "股权公司",
            Self::Corporation => "股份公司",
            Self::Welfare => "公益组织",
            Self::Association => "注册协会",
        }
    }
}

/// 合伙企业内部形态。 / The internal form of the partnership.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub(crate) enum PartnershipKind {
    General,
    Limited,
}

impl PartnershipKind {
    pub(crate) fn from_str(value: &str) -> Option<Self> {
        match value.trim() {
            "GENERAL" => Some(Self::General),
            "LIMITED" => Some(Self::Limited),
            _ => None,
        }
    }

    pub(crate) fn as_code(self) -> &'static str {
        match self {
            Self::General => "GENERAL",
            Self::Limited => "LIMITED",
        }
    }
}

/// 创建私权机构时由类型规则锁定的身份字段。 / The identity field pinned by the type rule when creating a private authority.
#[derive(Debug, Clone, Copy)]
pub(crate) struct PrivateTypeRule {
    pub(crate) private_type: PrivateType,
    pub(crate) partnership_kind: Option<PartnershipKind>,
    pub(crate) institution_code: &'static str,
    /// `Some` 表示由类型规则固定；`None` 表示必须由本次机构实例显式提交。 / `Some` means that it is fixed by the type rule; `None` means that it must be explicitly submitted by this institutional instance.
    pub(crate) p1: Option<&'static str>,
}

/// 私权机构真实子模块的静态边界描述。 / The static boundary description of the real sub-module of the private rights institution.
#[derive(Debug, Clone, Copy)]
pub(crate) struct PrivateModuleSpec {
    pub(crate) route_segment: &'static str,
    pub(crate) private_type: PrivateType,
    pub(crate) title: &'static str,
    pub(crate) description: &'static str,
    pub(crate) allowed_participant_roles: &'static [ParticipantRole],
}

/// 把请求强制锁定为某个私权类型。调用方只传业务类型,不信任前端的主体属性和机构码。 / Force the request to pinned to a private right type. The caller only transmits the business type and does not trust the main attributes and institutional codes of the front-end.
pub(crate) fn lock_input_to_rule(input: &mut CreateInstitutionInput, rule: PrivateTypeRule) {
    input.private_type = Some(rule.private_type.as_code().to_string());
    input.partnership_kind = rule.partnership_kind.map(|kind| kind.as_code().to_string());
    input.institution = rule.institution_code.to_string();
    // 注册协会 SFAS 的盈利属性由本次实例显式选择；其它私权类型继续由类型规则锁定。 / The profit attribute of the registered association SFAS is explicitly selected by this instance; other types of private rights continue to be pinned by the type rule.
    if let Some(p1) = rule.p1 {
        input.p1 = Some(p1.to_string());
    }
    // 六类目标私权机构都是独立主体;非法人个体经营/无限合伙也不挂靠所属法人。 / The six types of target private rights institutions are all independent subjects; unincorporated self-employment/unlimited partnership does not depend on the legal person to which they belong.
    input.parent_cid_number = None;
}

/// 通用非合伙私权类型的规则解析。合伙企业必须显式走 partnership 模块校验。 / Analysis of the rules of general non-partnership private rights types. The partnership must explicitly go through the partnership module verification.
pub(crate) fn fixed_rule(private_type: PrivateType) -> Result<PrivateTypeRule, &'static str> {
    resolve_private_type_rule(private_type.as_code(), None)
}

/// 模块边界运行期自检。开发期用 debug_assert 暴露空配置,生产期无额外返回成本。 / Self-test during the module boundary operation period. Use debug_assert to expose empty configuration during the development period, and there is no additional return cost during the production period.
pub(crate) fn assert_module_spec(spec: &PrivateModuleSpec) {
    debug_assert!(!spec.route_segment.is_empty());
    debug_assert_eq!(spec.private_type.label(), spec.title);
    debug_assert!(!spec.description.is_empty());
    debug_assert!(!spec.allowed_participant_roles.is_empty());
    for participant_role in spec.allowed_participant_roles {
        debug_assert!(!participant_role.label().is_empty());
    }
}

/// 按私权类型解析身份字段。调用方不得让前端自带 institution_code 覆盖本规则。 / Analyze identity fields according to the type of private rights. The caller shall not allow the front-end to cover this rule with its own institution_code.
pub(crate) fn resolve_private_type_rule(
    private_type: &str,
    partnership_kind: Option<&str>,
) -> Result<PrivateTypeRule, &'static str> {
    let private_type =
        PrivateType::from_str(private_type).ok_or("private_type must be a valid private type")?;
    let rule = match private_type {
        PrivateType::Sole => PrivateTypeRule {
            private_type,
            partnership_kind: None,
            institution_code: "SFGT",
            p1: Some("1"),
        },
        PrivateType::Partnership => match partnership_kind
            .and_then(PartnershipKind::from_str)
            .ok_or("partnership_kind must be GENERAL or LIMITED")?
        {
            PartnershipKind::General => PrivateTypeRule {
                private_type,
                partnership_kind: Some(PartnershipKind::General),
                institution_code: "SFGP",
                p1: Some("1"),
            },
            PartnershipKind::Limited => PrivateTypeRule {
                private_type,
                partnership_kind: Some(PartnershipKind::Limited),
                institution_code: "SFLP",
                p1: Some("1"),
            },
        },
        PrivateType::Company => PrivateTypeRule {
            private_type,
            partnership_kind: None,
            institution_code: "SFGQ",
            p1: Some("1"),
        },
        PrivateType::Corporation => PrivateTypeRule {
            private_type,
            partnership_kind: None,
            institution_code: "SFGF",
            p1: Some("1"),
        },
        PrivateType::Welfare => PrivateTypeRule {
            private_type,
            partnership_kind: None,
            institution_code: "SFGY",
            p1: Some("0"),
        },
        PrivateType::Association => PrivateTypeRule {
            private_type,
            partnership_kind: None,
            // 注册协会(SFAS)的 p1 由实例输入；类型规则不提供默认值。 / The p1 of the registration association (SFAS) is entered by the instance; the type rule does not provide the default value.
            institution_code: "SFAS",
            p1: None,
        },
    };
    Ok(rule)
}

#[cfg(test)]
#[allow(clippy::expect_used, clippy::unwrap_used)]
#[path = "../tests/institutions_private_common.rs"]
mod tests;
