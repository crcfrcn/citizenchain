//! 定义公权机构命名、机构集及行政层级模板。 / Define the naming, institutional set and administrative hierarchy template of public authorities.

use alloc::format;
use alloc::string::String;

/// 机构码与六字段名称后缀；完整名称由模板与行政区地名组合。 / Institution code and six name suffixes, composed with an area name.
pub struct OfficialOrgTemplate {
    /// 机构码模板,用于 CID 生成和链上机构码写入。 / The institutional code template is used for CID generation and on-chain institutional code writing.
    pub institution_code: &'static str,
    /// 生成最终 `short_name` 的名称后缀,不是完整机构简称。 / The name suffix that generates the final `short_name` is not a complete institutional abbreviation.
    pub short_name_suffix: &'static str,
    /// 生成最终 `full_name` 的名称后缀,不是完整机构全称。 / Generate the name suffix of the final `full_name`, not the full name of the complete institution.
    pub full_name_suffix: &'static str,
    pub full_name_zh_suffix: &'static str,
    pub short_name_zh_suffix: &'static str,
    pub full_name_en_suffix: &'static str,
    pub short_name_en_suffix: &'static str,
}

/// 所有派生机构使用同一套名称字段。 / Every derived institution uses the same six name fields.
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
    /// 按本地及英文地名组合完整六字段名称。 / Compose all six fields from native and romanized area names.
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

    /// 生成最终机构简称:`显示名 + short_name_suffix`。 / Generate the final institutional abbreviation: `Display name + short_name_suffix`.
    pub fn short_name(&self, display_area_name: &str) -> String {
        format!("{display_area_name}{}", self.short_name_suffix)
    }

    /// 生成最终机构全称:`显示名 + full_name_suffix`。 / Generate the full name of the final institution: `Display name + full_name_suffix`.
    pub fn full_name(&self, display_area_name: &str) -> String {
        format!("{display_area_name}{}", self.full_name_suffix)
    }
}

/// 省行政区部门模板(11 类;省核心治理 6 类为 china_*.rs 常量,不在此)。 / Provincial administrative department template (type 11; category 6 of provincial core governance is china_*.rs constant, not here).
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

/// 市行政区机构模板(C 族 17 类,全)。 / Municipal administrative district institutional template (C group 17 categories, all).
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

/// 镇行政区机构模板(D 族 14 类,全;镇无立法/教委,制度设计)。 / The institutional template of the township administrative region (D ethnic group 14 categories, all; the town has no legislation/education committee, institutional design).
///
/// 本模板不参与创世直铸。镇行政区公权机构由市注册局在运行期选择 / This template does not participate in the direct casting of Genesis. The public authority of the township administrative region shall be selected by the municipal registration bureau during the operation period.
/// `province_code/city_code/town_code` 后注册上链,链上机构记录才是唯一真源。 / After registering on the chain after `province_code/city_code/town_code`, the on-chain institutional record is the only true source.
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
