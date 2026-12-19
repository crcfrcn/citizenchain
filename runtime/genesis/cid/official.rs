//! 按行政区确定性派生公权机构和名称。 / Derive public institutions and names deterministically by region.

use alloc::{format, string::String};

use crate::cid::country::area::{for_each_area, AreaItem};
use crate::cid::generator::{generate_cid_number, GenerateCidNumberInput};
use crate::cid::seed::official_institution_account_seed;

/// 机构码及名称后缀模板。 / Institution codes and name suffix templates.
pub struct OfficialOrgTemplate {
    /// 用于 CID 和链上登记的机构码。 / Institution code for CID and on-chain registration.
    pub institution_code: &'static str,
    /// 简称后缀。 / Short name suffix.
    pub short_name_suffix: &'static str,
    /// 全称后缀。 / Full name suffix.
    pub full_name_suffix: &'static str,
    pub full_name_zh_suffix: &'static str,
    pub short_name_zh_suffix: &'static str,
    pub full_name_en_suffix: &'static str,
    pub short_name_en_suffix: &'static str,
}

/// 派生机构共用的六个名称字段。 / Six name fields shared by derived institutions.
#[derive(Clone)]
pub struct InstitutionName {
    pub full_name: String,
    pub short_name: String,
    pub full_name_zh: String,
    pub short_name_zh: String,
    pub full_name_en: String,
    pub short_name_en: String,
}

impl OfficialOrgTemplate {
    /// 按本地及英文地名组装名称。 / Compose names from local and English place names.
    pub fn names(&self, area: &str, area_en: &str) -> InstitutionName {
        InstitutionName {
            full_name: self.full_name(area),
            short_name: self.short_name(area),
            full_name_zh: format!("{area}{}", self.full_name_zh_suffix),
            short_name_zh: format!("{area}{}", self.short_name_zh_suffix),
            full_name_en: format!("{area_en} {}", self.full_name_en_suffix),
            short_name_en: format!("{area_en} {}", self.short_name_en_suffix),
        }
    }

    /// 用地区名和后缀组装简称。 / Build a short name from the area and suffix.
    pub fn short_name(&self, display_area_name: &str) -> String {
        format!("{display_area_name}{}", self.short_name_suffix)
    }

    /// 用地区名和后缀组装全称。 / Build a full name from the area and suffix.
    pub fn full_name(&self, display_area_name: &str) -> String {
        format!("{display_area_name}{}", self.full_name_suffix)
    }
}

/// 11 类省级部门模板。 / Templates for 11 provincial departments.
pub const PROVINCE_DEPARTMENT_TEMPLATES: &[OfficialOrgTemplate] = &[
    OfficialOrgTemplate {
        institution_code: "PDF",
        full_name_suffix: "国家防务厅",
        short_name_suffix: "国防厅",
        full_name_zh_suffix: "国家防务厅",
        short_name_zh_suffix: "国防厅",
        full_name_en_suffix: "National Defence Department",
        short_name_en_suffix: "Defence Department",
    },
    OfficialOrgTemplate {
        institution_code: "PHS",
        full_name_suffix: "国土安全厅",
        short_name_suffix: "国安厅",
        full_name_zh_suffix: "国土安全厅",
        short_name_zh_suffix: "国安厅",
        full_name_en_suffix: "Homeland Security Department",
        short_name_en_suffix: "Security Department",
    },
    OfficialOrgTemplate {
        institution_code: "PCW",
        full_name_suffix: "公民生活保障厅",
        short_name_suffix: "民生厅",
        full_name_zh_suffix: "公民生活保障厅",
        short_name_zh_suffix: "民生厅",
        full_name_en_suffix: "Citizen Welfare Department",
        short_name_en_suffix: "Welfare Department",
    },
    OfficialOrgTemplate {
        institution_code: "PHU",
        full_name_suffix: "住房与城镇建设厅",
        short_name_suffix: "住建厅",
        full_name_zh_suffix: "住房与城镇建设厅",
        short_name_zh_suffix: "住建厅",
        full_name_en_suffix: "Housing and Urban Development Department",
        short_name_en_suffix: "Housing Department",
    },
    OfficialOrgTemplate {
        institution_code: "PAG",
        full_name_suffix: "农业与农村发展厅",
        short_name_suffix: "农业厅",
        full_name_zh_suffix: "农业与农村发展厅",
        short_name_zh_suffix: "农业厅",
        full_name_en_suffix: "Agriculture and Rural Development Department",
        short_name_en_suffix: "Agriculture Department",
    },
    OfficialOrgTemplate {
        institution_code: "PCM",
        full_name_suffix: "商务与市场贸易厅",
        short_name_suffix: "商贸厅",
        full_name_zh_suffix: "商务与市场贸易厅",
        short_name_zh_suffix: "商贸厅",
        full_name_en_suffix: "Commerce and Market Trade Department",
        short_name_en_suffix: "Commerce Department",
    },
    OfficialOrgTemplate {
        institution_code: "PFT",
        full_name_suffix: "财政与税务厅",
        short_name_suffix: "财税厅",
        full_name_zh_suffix: "财政与税务厅",
        short_name_zh_suffix: "财税厅",
        full_name_en_suffix: "Finance and Taxation Department",
        short_name_en_suffix: "Finance Department",
    },
    OfficialOrgTemplate {
        institution_code: "PEN",
        full_name_suffix: "能源与环保发展厅",
        short_name_suffix: "能源厅",
        full_name_zh_suffix: "能源与环保发展厅",
        short_name_zh_suffix: "能源厅",
        full_name_en_suffix: "Energy and Environmental Development Department",
        short_name_en_suffix: "Energy Department",
    },
    OfficialOrgTemplate {
        institution_code: "PTR",
        full_name_suffix: "交通运输厅",
        short_name_suffix: "交通厅",
        full_name_zh_suffix: "交通运输厅",
        short_name_zh_suffix: "交通厅",
        full_name_en_suffix: "Transport Department",
        short_name_en_suffix: "Transport Department",
    },
    OfficialOrgTemplate {
        institution_code: "PSN",
        full_name_suffix: "联邦立法院参议会",
        short_name_suffix: "参议会",
        full_name_zh_suffix: "联邦立法院参议会",
        short_name_zh_suffix: "参议会",
        full_name_en_suffix: "Federal Legislative Yuan Senate",
        short_name_en_suffix: "Senate",
    },
    OfficialOrgTemplate {
        institution_code: "PRP",
        full_name_suffix: "联邦立法院众议会",
        short_name_suffix: "众议会",
        full_name_zh_suffix: "联邦立法院众议会",
        short_name_zh_suffix: "众议会",
        full_name_en_suffix: "Federal Legislative Yuan House of Representatives",
        short_name_en_suffix: "House of Representatives",
    },
];

/// 17 类市级机构模板。 / Templates for 17 city institutions.
pub const CITY_TEMPLATES: &[OfficialOrgTemplate] = &[
    OfficialOrgTemplate {
        institution_code: "CGOV",
        full_name_suffix: "自治政府",
        short_name_suffix: "政府",
        full_name_zh_suffix: "自治政府",
        short_name_zh_suffix: "政府",
        full_name_en_suffix: "Autonomous Government",
        short_name_en_suffix: "Government",
    },
    OfficialOrgTemplate {
        institution_code: "CLEG",
        full_name_suffix: "公民立法委员会",
        short_name_suffix: "立法会",
        full_name_zh_suffix: "公民立法委员会",
        short_name_zh_suffix: "立法会",
        full_name_en_suffix: "Citizen Legislative Committee",
        short_name_en_suffix: "Legislative Committee",
    },
    OfficialOrgTemplate {
        institution_code: "CSUP",
        full_name_suffix: "自治监察院",
        short_name_suffix: "监察院",
        full_name_zh_suffix: "自治监察院",
        short_name_zh_suffix: "监察院",
        full_name_en_suffix: "Autonomous Control Yuan",
        short_name_en_suffix: "Control Yuan",
    },
    OfficialOrgTemplate {
        institution_code: "CJUD",
        full_name_suffix: "自治司法院",
        short_name_suffix: "司法院",
        full_name_zh_suffix: "自治司法院",
        short_name_zh_suffix: "司法院",
        full_name_en_suffix: "Autonomous Judicial Yuan",
        short_name_en_suffix: "Judicial Yuan",
    },
    OfficialOrgTemplate {
        institution_code: "CEDU",
        full_name_suffix: "公民教育委员会",
        short_name_suffix: "教委会",
        full_name_zh_suffix: "公民教育委员会",
        short_name_zh_suffix: "教委会",
        full_name_en_suffix: "Citizen Education Committee",
        short_name_en_suffix: "Education Committee",
    },
    OfficialOrgTemplate {
        institution_code: "CSLF",
        full_name_suffix: "公民自治委员会",
        short_name_suffix: "自治会",
        full_name_zh_suffix: "公民自治委员会",
        short_name_zh_suffix: "自治会",
        full_name_en_suffix: "Citizen Self-Government Committee",
        short_name_en_suffix: "Self-Government Committee",
    },
    OfficialOrgTemplate {
        institution_code: "CDEF",
        full_name_suffix: "国家防务局",
        short_name_suffix: "国防局",
        full_name_zh_suffix: "国家防务局",
        short_name_zh_suffix: "国防局",
        full_name_en_suffix: "National Defence Bureau",
        short_name_en_suffix: "Defence Bureau",
    },
    OfficialOrgTemplate {
        institution_code: "CHSC",
        full_name_suffix: "国土安全局",
        short_name_suffix: "国安局",
        full_name_zh_suffix: "国土安全局",
        short_name_zh_suffix: "国安局",
        full_name_en_suffix: "Homeland Security Bureau",
        short_name_en_suffix: "Security Bureau",
    },
    OfficialOrgTemplate {
        institution_code: "CPOL",
        full_name_suffix: "公民安全局",
        short_name_suffix: "公安局",
        full_name_zh_suffix: "公民安全局",
        short_name_zh_suffix: "公安局",
        full_name_en_suffix: "Citizen Security Bureau",
        short_name_en_suffix: "Security Bureau",
    },
    OfficialOrgTemplate {
        institution_code: "CCWF",
        full_name_suffix: "公民生活保障局",
        short_name_suffix: "民生局",
        full_name_zh_suffix: "公民生活保障局",
        short_name_zh_suffix: "民生局",
        full_name_en_suffix: "Citizen Welfare Bureau",
        short_name_en_suffix: "Welfare Bureau",
    },
    OfficialOrgTemplate {
        institution_code: "CHUD",
        full_name_suffix: "住房与城镇建设局",
        short_name_suffix: "住建局",
        full_name_zh_suffix: "住房与城镇建设局",
        short_name_zh_suffix: "住建局",
        full_name_en_suffix: "Housing and Urban Development Bureau",
        short_name_en_suffix: "Housing Bureau",
    },
    OfficialOrgTemplate {
        institution_code: "CAGR",
        full_name_suffix: "农业与农村发展局",
        short_name_suffix: "农业局",
        full_name_zh_suffix: "农业与农村发展局",
        short_name_zh_suffix: "农业局",
        full_name_en_suffix: "Agriculture and Rural Development Bureau",
        short_name_en_suffix: "Agriculture Bureau",
    },
    OfficialOrgTemplate {
        institution_code: "CCOM",
        full_name_suffix: "商务与市场贸易局",
        short_name_suffix: "商贸局",
        full_name_zh_suffix: "商务与市场贸易局",
        short_name_zh_suffix: "商贸局",
        full_name_en_suffix: "Commerce and Market Trade Bureau",
        short_name_en_suffix: "Commerce Bureau",
    },
    OfficialOrgTemplate {
        institution_code: "CFIN",
        full_name_suffix: "财政与税务局",
        short_name_suffix: "财税局",
        full_name_zh_suffix: "财政与税务局",
        short_name_zh_suffix: "财税局",
        full_name_en_suffix: "Finance and Taxation Bureau",
        short_name_en_suffix: "Finance Bureau",
    },
    OfficialOrgTemplate {
        institution_code: "CENR",
        full_name_suffix: "能源与环保发展局",
        short_name_suffix: "能源局",
        full_name_zh_suffix: "能源与环保发展局",
        short_name_zh_suffix: "能源局",
        full_name_en_suffix: "Energy and Environmental Development Bureau",
        short_name_en_suffix: "Energy Bureau",
    },
    OfficialOrgTemplate {
        institution_code: "CTRN",
        full_name_suffix: "交通运输局",
        short_name_suffix: "交通局",
        full_name_zh_suffix: "交通运输局",
        short_name_zh_suffix: "交通局",
        full_name_en_suffix: "Transport Bureau",
        short_name_en_suffix: "Transport Bureau",
    },
    OfficialOrgTemplate {
        institution_code: "CREG",
        full_name_suffix: "身份注册局",
        short_name_suffix: "注册局",
        full_name_zh_suffix: "身份注册局",
        short_name_zh_suffix: "注册局",
        full_name_en_suffix: "Identity Registration Bureau",
        short_name_en_suffix: "Registration Bureau",
    },
];

/// 14 类镇级模板，由市注册局在运行期登记。 / Templates for 14 town institutions, registered at runtime by city registries.
pub const TOWN_TEMPLATES: &[OfficialOrgTemplate] = &[
    OfficialOrgTemplate {
        institution_code: "TGOV",
        full_name_suffix: "自治政府",
        short_name_suffix: "政府",
        full_name_zh_suffix: "自治政府",
        short_name_zh_suffix: "政府",
        full_name_en_suffix: "Autonomous Government",
        short_name_en_suffix: "Government",
    },
    OfficialOrgTemplate {
        institution_code: "TCWF",
        full_name_suffix: "公民生活保障科",
        short_name_suffix: "民生科",
        full_name_zh_suffix: "公民生活保障科",
        short_name_zh_suffix: "民生科",
        full_name_en_suffix: "Citizen Welfare Section",
        short_name_en_suffix: "Welfare Section",
    },
    OfficialOrgTemplate {
        institution_code: "THUD",
        full_name_suffix: "住房与城镇建设科",
        short_name_suffix: "住建科",
        full_name_zh_suffix: "住房与城镇建设科",
        short_name_zh_suffix: "住建科",
        full_name_en_suffix: "Housing and Urban Development Section",
        short_name_en_suffix: "Housing Section",
    },
    OfficialOrgTemplate {
        institution_code: "TAGR",
        full_name_suffix: "农业与农村发展科",
        short_name_suffix: "农业科",
        full_name_zh_suffix: "农业与农村发展科",
        short_name_zh_suffix: "农业科",
        full_name_en_suffix: "Agriculture and Rural Development Section",
        short_name_en_suffix: "Agriculture Section",
    },
    OfficialOrgTemplate {
        institution_code: "TFIN",
        full_name_suffix: "财政与税务科",
        short_name_suffix: "财税科",
        full_name_zh_suffix: "财政与税务科",
        short_name_zh_suffix: "财税科",
        full_name_en_suffix: "Finance and Taxation Section",
        short_name_en_suffix: "Finance Section",
    },
    OfficialOrgTemplate {
        institution_code: "TDEF",
        full_name_suffix: "国家防务科",
        short_name_suffix: "国防科",
        full_name_zh_suffix: "国家防务科",
        short_name_zh_suffix: "国防科",
        full_name_en_suffix: "National Defence Section",
        short_name_en_suffix: "Defence Section",
    },
    OfficialOrgTemplate {
        institution_code: "THSC",
        full_name_suffix: "国土安全科",
        short_name_suffix: "国安科",
        full_name_zh_suffix: "国土安全科",
        short_name_zh_suffix: "国安科",
        full_name_en_suffix: "Homeland Security Section",
        short_name_en_suffix: "Security Section",
    },
    OfficialOrgTemplate {
        institution_code: "TCOM",
        full_name_suffix: "商务与市场贸易科",
        short_name_suffix: "商贸科",
        full_name_zh_suffix: "商务与市场贸易科",
        short_name_zh_suffix: "商贸科",
        full_name_en_suffix: "Commerce and Market Trade Section",
        short_name_en_suffix: "Commerce Section",
    },
    OfficialOrgTemplate {
        institution_code: "TENR",
        full_name_suffix: "能源与环保发展科",
        short_name_suffix: "能源科",
        full_name_zh_suffix: "能源与环保发展科",
        short_name_zh_suffix: "能源科",
        full_name_en_suffix: "Energy and Environmental Development Section",
        short_name_en_suffix: "Energy Section",
    },
    OfficialOrgTemplate {
        institution_code: "TTRN",
        full_name_suffix: "交通运输科",
        short_name_suffix: "交通科",
        full_name_zh_suffix: "交通运输科",
        short_name_zh_suffix: "交通科",
        full_name_en_suffix: "Transport Section",
        short_name_en_suffix: "Transport Section",
    },
    OfficialOrgTemplate {
        institution_code: "TPOL",
        full_name_suffix: "公民安全科",
        short_name_suffix: "公安科",
        full_name_zh_suffix: "公民安全科",
        short_name_zh_suffix: "公安科",
        full_name_en_suffix: "Citizen Security Section",
        short_name_en_suffix: "Security Section",
    },
    OfficialOrgTemplate {
        institution_code: "TSLF",
        full_name_suffix: "公民自治委员会",
        short_name_suffix: "自治会",
        full_name_zh_suffix: "公民自治委员会",
        short_name_zh_suffix: "自治会",
        full_name_en_suffix: "Citizen Self-Government Committee",
        short_name_en_suffix: "Self-Government Committee",
    },
    OfficialOrgTemplate {
        institution_code: "TSUP",
        full_name_suffix: "自治监察院",
        short_name_suffix: "监察院",
        full_name_zh_suffix: "自治监察院",
        short_name_zh_suffix: "监察院",
        full_name_en_suffix: "Autonomous Control Yuan",
        short_name_en_suffix: "Control Yuan",
    },
    OfficialOrgTemplate {
        institution_code: "TJUD",
        full_name_suffix: "自治司法院",
        short_name_suffix: "司法院",
        full_name_zh_suffix: "自治司法院",
        short_name_zh_suffix: "司法院",
        full_name_en_suffix: "Autonomous Judicial Yuan",
        short_name_en_suffix: "Judicial Yuan",
    },
];

/// 与内置机构一致的冻结创世年份。 / Frozen genesis year matching built-in institutions.
pub const GENESIS_INSTITUTION_YEAR: u32 = 2026;

/// 按模板和行政区派生机构号。 / Derive an institution CID from its template and region.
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

/// 从省政府所在地派生同省法定参众议会。 / Derive a province's statutory legislative bodies from its seat.
pub fn provincial_legislature_cid(provincial_seat: &[u8], code: &str) -> Option<String> {
    if !matches!(code, "PSN" | "PRP") {
        return None;
    }
    let area = crate::cid::country::area::city_area(provincial_seat)?;
    let template = PROVINCE_DEPARTMENT_TEMPLATES.iter().find(|item| item.institution_code == code)?;
    Some(derive_template_cid(
        "PROVINCE", area.province_code, area.city_code, "", template, area.province_name, area.city_name,
    ))
}

/// 创世和链上中国共用的派生记录。 / Derived records shared by genesis and OnState.
pub struct DerivedInstitutionItem<'a> {
    /// 种子作用域为 PROVINCE 或 CITY。 / Seed scope is PROVINCE or CITY.
    pub scope: &'a str,
    pub province_code: &'a str,
    pub city_code: &'a str,
    pub town_code: &'a str,
    pub province_name: &'a str,
    pub city_name: &'a str,
    /// 用于组装名称的行政区名称。 / Area name for composing institution names.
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

/// 枚举创世派生机构明细。 / Enumerate details of derived genesis institutions.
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
        // 镇级公权机构由注册局在运行期登记。 / Registries register town-level institutions at runtime.
        AreaItem::Town(_) => {}
    });
}

/// 总数为 11 乘省数加 17 乘市数。 / Total is 11 per province plus 17 per city.
pub fn public_institution_derived_count() -> usize {
    let (provinces, cities, _towns) = crate::cid::country::area::area_counts();
    PROVINCE_DEPARTMENT_TEMPLATES.len() * provinces as usize
        + CITY_TEMPLATES.len() * cities as usize
}

/// 由规范省市号派生属地市注册局。 / Derive a municipal registry from its canonical province and city codes.
pub fn city_registry_cid(r5: &[u8]) -> Option<String> {
    let city = crate::cid::country::area::city_area(r5)?;
    let template = CITY_TEMPLATES.iter().find(|item| item.institution_code == "CREG")?;
    Some(derive_template_cid("CITY", city.province_code, city.city_code, "", template, city.province_name, city.city_name))
}

/// 按本国常量和派生规则查询机构名称。 / Find institution names from national constants and derivation rules.
pub fn builtin_institution_name(cid: &[u8]) -> Option<InstitutionName> {
    use crate::cid::country::*;
    use InstitutionName;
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
    find!(core::slice::from_ref(&crate::genesis::CITIZENCHAIN_FOUNDATION));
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
