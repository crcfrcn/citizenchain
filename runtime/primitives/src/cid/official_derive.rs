//! 按行政区和公权机构模板确定性派生完整机构目录。 / A complete institutional directory is derived according to the determinism of the administrative district and the template of the public authority.

use alloc::string::String;

use crate::cid::country::area::{for_each_area, AreaItem};
use crate::cid::generator::{generate_cid_number, GenerateCidNumberInput};
use crate::cid::official_template::{
    OfficialOrgTemplate, CITY_TEMPLATES, PROVINCE_DEPARTMENT_TEMPLATES,
};
use crate::cid::seed::official_institution_account_seed;

/// 创世直铸年份(固定,确定性):与 china_*.rs 常量号年份一致。 / Genesis direct casting year (fixed, definite): consistent with the year of china_*.rs constant number.
pub const GENESIS_INSTITUTION_YEAR: u32 = 2026;

/// 用模板 + 行政区确定性派生一个机构号(与 onchina official_institution_cid 同源)。 / Use the template + administrative region certainty to derive an institution number (same origin as onchina official_institution_cid).
fn derive_template_cid(
    scope: &str,
    province_code: &str,
    city_code: &str,
    town_code: &str,
    template: &OfficialOrgTemplate,
    province_name: &str,
    city_name: &str,
) -> String {
    let seed = official_institution_account_seed(
        scope,
        province_code,
        city_code,
        town_code,
        template.institution_code,
    );
    generate_cid_number(GenerateCidNumberInput {
        public_key: seed.as_str(),
        p1: "0",
        province_code,
        province_name,
        city_code,
        city_name,
        year: GENESIS_INSTITUTION_YEAR,
        institution: template.institution_code,
    })
    .unwrap_or_else(|e| {
        panic!(
            "genesis template cid 生成失败 code={} scope={scope}: {e}",
            template.institution_code
        )
    })
}

/// 派生机构明细:链上创世与链下(onchina 目录物化/同源校验)共用的完整上下文。 / Derivative institution details: complete context shared by on-chain creation and on-chain (onchina catalog objectification/co-source verification).
pub struct DerivedInstitutionItem<'a> {
    /// "PROVINCE" | "CITY"(创世枚举的 seed 作用域,与 onchina 一致)。 / "PROVINCE" | "CITY" (the seed scope of Genesis enumeration, consistent with onchina).
    pub scope: &'a str,
    pub province_code: &'a str,
    pub city_code: &'a str,
    pub town_code: &'a str,
    pub province_name: &'a str,
    pub city_name: &'a str,
    /// 名称组装用显示名(省名/市名/镇名)。 / Name assembly display name (provincial name/city name/town name).
    pub display_area_name: &'a str,
    pub template: &'static OfficialOrgTemplate,
    pub cid_number: &'a str,
    pub full_name: &'a str,
    pub short_name: &'a str,
    pub full_name_zh: &'a str,
    pub short_name_zh: &'a str,
    pub full_name_en: &'a str,
    pub short_name_en: &'a str,
}

/// 明细版枚举(创世/onchina 物化/同源校验共用)。 / Detailed version enumeration (Genesis/onchina materialization/co-source verification common).
pub fn for_each_public_institution<F>(mut f: F)
where
    F: for<'a> FnMut(&DerivedInstitutionItem<'a>),
{
    let mut emit = |scope: &str,
                    province_code: &str,
                    city_code: &str,
                    town_code: &str,
                    template: &'static OfficialOrgTemplate,
                    province_name: &str,
                    city_name: &str,
                    display_area_name: &str,
                    display_area_name_en: &str| {
        let cid = derive_template_cid(
            scope,
            province_code,
            city_code,
            town_code,
            template,
            province_name,
            city_name,
        );
        let names = template.names(display_area_name, display_area_name_en);
        f(&DerivedInstitutionItem {
            scope,
            province_code,
            city_code,
            town_code,
            province_name,
            city_name,
            display_area_name,
            template,
            cid_number: cid.as_str(),
            full_name: &names.full_name,
            short_name: &names.short_name,
            full_name_zh: &names.full_name_zh,
            short_name_zh: &names.short_name_zh,
            full_name_en: &names.full_name_en,
            short_name_en: &names.short_name_en,
        });
    };

    for_each_area(|item| match item {
        AreaItem::Province {
            province_code,
            province_name,
            province_name_en,
            home_city_code,
            home_city_name,
        } => {
            for template in PROVINCE_DEPARTMENT_TEMPLATES {
                emit(
                    "PROVINCE",
                    province_code,
                    home_city_code,
                    "",
                    template,
                    province_name,
                    home_city_name,
                    province_name,
                    province_name_en,
                );
            }
        }
        AreaItem::City(city) => {
            for template in CITY_TEMPLATES {
                emit(
                    "CITY",
                    city.province_code,
                    city.city_code,
                    "",
                    template,
                    city.province_name,
                    city.city_name,
                    city.city_name,
                    city.city_name_en,
                );
            }
        }
        // 镇行政区仍是行政区真源的一部分,但镇行政区公权机构不再参与创世直铸。 / The township administrative region is still a part of the true source of the administrative region, but the public authorities of the township administrative region no longer participate in the creation of the world.
        // 运行期由注册局按 town_code 创建,链上 PublicManage 才是机构唯一真源。 / The running period is created by the registry according to town_code, and PublicManage on the chain is the only true source of the institution.
        AreaItem::Town(_) => {}
    });
}

/// 派生机构总数(= 省部门 11×省 + 市行政区 17×市)。 / The total number of derived institutions (= provincial departments 11 × provinces + municipal administrative regions 17 × cities).
pub fn public_institution_derived_count() -> usize {
    let (provinces, cities, _towns) = crate::cid::country::area::area_counts();
    PROVINCE_DEPARTMENT_TEMPLATES.len() * provinces as usize
        + CITY_TEMPLATES.len() * cities as usize
}

/// 从本国常量及派生规则读取名称；不能给运行期未知机构猜译名。 / Resolve names from national constants and derivation rules, never invent names for dynamic institutions.
pub fn builtin_institution_name(cid: &[u8]) -> Option<crate::cid::official_template::InstitutionName> {
    use crate::cid::country::*;
    use crate::cid::official_template::InstitutionName;
    macro_rules! find {
        ($items:expr) => {
            if let Some(item) = $items.iter().find(|item| item.cid_number.as_bytes() == cid) {
                return Some(InstitutionName {
                    full_name: item.full_name.into(), short_name: item.short_name.into(),
                    full_name_zh: item.full_name_zh.into(), short_name_zh: item.short_name_zh.into(),
                    full_name_en: item.full_name_en.into(), short_name_en: item.short_name_en.into(),
                });
            }
        };
    }
    find!(country_zf::COUNTRY_ZF); find!(country_lf::COUNTRY_LF);
    find!(country_sf::COUNTRY_SF); find!(country_jc::COUNTRY_JC);
    find!(country_jy::COUNTRY_JY); find!(country_cb::COUNTRY_CB); find!(country_ch::COUNTRY_CH);
    find!(core::slice::from_ref(&citizenchain::CITIZENCHAIN_FOUNDATION));
    let parts = crate::cid::number::parse_cid_number_parts_bytes(cid).ok()?;
    let r5 = parts.r5.as_bytes();
    let template = PROVINCE_DEPARTMENT_TEMPLATES.iter().chain(CITY_TEMPLATES.iter())
        .find(|item| item.institution_code == parts.institution_code_text)?;
    let provincial = PROVINCE_DEPARTMENT_TEMPLATES.iter().any(|item| core::ptr::eq(item, template));
    let city = crate::cid::country::area::city_area(r5)?;
    let scope = if provincial { "PROVINCE" } else { "CITY" };
    if derive_template_cid(scope, city.province_code, city.city_code, "", template,
        city.province_name, city.city_name).as_bytes() != cid { return None; }
    Some(if provincial { template.names(city.province_name, city.province_name_en) }
        else { template.names(city.city_name, city.city_name_en) })
}
