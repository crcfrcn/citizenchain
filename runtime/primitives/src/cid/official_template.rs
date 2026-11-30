//! 定义公权机构命名、机构集及行政层级模板。 / Define the naming, institutional set and administrative hierarchy template of public authorities.

use alloc::format;
use alloc::string::String;

/// 一个机构模板:机构码 + 简称后缀 + 全称后缀。 / An institutional template: institutional code + abbreviation suffix + full name suffix.
pub struct OfficialOrgTemplate {
    /// 机构码模板,用于 CID 生成和链上机构码写入。 / The institutional code template is used for CID generation and on-chain institutional code writing.
    pub institution_code: &'static str,
    /// 生成最终 `cid_short_name` 的名称后缀,不是完整机构简称。 / The name suffix that generates the final `cid_short_name` is not a complete institutional abbreviation.
    pub cid_short_name_suffix: &'static str,
    /// 生成最终 `cid_full_name` 的名称后缀,不是完整机构全称。 / Generate the name suffix of the final `cid_full_name`, not the full name of the complete institution.
    pub cid_full_name_suffix: &'static str,
}

impl OfficialOrgTemplate {
    /// 生成最终机构简称:`显示名 + cid_short_name_suffix`。 / Generate the final institutional abbreviation: `Display name + cid_short_name_suffix`.
    pub fn cid_short_name(&self, display_area_name: &str) -> String {
        format!("{display_area_name}{}", self.cid_short_name_suffix)
    }

    /// 生成最终机构全称:`显示名 + cid_full_name_suffix`。 / Generate the full name of the final institution: `Display name + cid_full_name_suffix`.
    pub fn cid_full_name(&self, display_area_name: &str) -> String {
        format!("{display_area_name}{}", self.cid_full_name_suffix)
    }
}

/// 省行政区部门模板(11 类;省核心治理 6 类为 china_*.rs 常量,不在此)。 / Provincial administrative department template (type 11; category 6 of provincial core governance is china_*.rs constant, not here).
pub const PROVINCE_DEPARTMENT_TEMPLATES: &[OfficialOrgTemplate] = &[
    OfficialOrgTemplate {
        institution_code: "PDF",
        cid_short_name_suffix: "国防厅",
        cid_full_name_suffix: "国家防务厅",
    },
    OfficialOrgTemplate {
        institution_code: "PHS",
        cid_short_name_suffix: "国安厅",
        cid_full_name_suffix: "国土安全厅",
    },
    OfficialOrgTemplate {
        institution_code: "PCW",
        cid_short_name_suffix: "民生厅",
        cid_full_name_suffix: "公民生活保障厅",
    },
    OfficialOrgTemplate {
        institution_code: "PHU",
        cid_short_name_suffix: "住建厅",
        cid_full_name_suffix: "住房与城镇建设厅",
    },
    OfficialOrgTemplate {
        institution_code: "PAG",
        cid_short_name_suffix: "农业厅",
        cid_full_name_suffix: "农业与农村发展厅",
    },
    OfficialOrgTemplate {
        institution_code: "PCM",
        cid_short_name_suffix: "商贸厅",
        cid_full_name_suffix: "商务与市场贸易厅",
    },
    OfficialOrgTemplate {
        institution_code: "PFT",
        cid_short_name_suffix: "财税厅",
        cid_full_name_suffix: "财政与税务厅",
    },
    OfficialOrgTemplate {
        institution_code: "PEN",
        cid_short_name_suffix: "能源厅",
        cid_full_name_suffix: "能源与环保发展厅",
    },
    OfficialOrgTemplate {
        institution_code: "PTR",
        cid_short_name_suffix: "交通厅",
        cid_full_name_suffix: "交通运输厅",
    },
    OfficialOrgTemplate {
        institution_code: "PSN",
        cid_short_name_suffix: "参议会",
        cid_full_name_suffix: "联邦立法院参议会",
    },
    OfficialOrgTemplate {
        institution_code: "PRP",
        cid_short_name_suffix: "众议会",
        cid_full_name_suffix: "联邦立法院众议会",
    },
];

/// 市行政区机构模板(C 族 17 类,全)。 / Municipal administrative district institutional template (C group 17 categories, all).
pub const CITY_TEMPLATES: &[OfficialOrgTemplate] = &[
    OfficialOrgTemplate {
        institution_code: "CGOV",
        cid_short_name_suffix: "政府",
        cid_full_name_suffix: "自治政府",
    },
    OfficialOrgTemplate {
        institution_code: "CLEG",
        cid_short_name_suffix: "立法会",
        cid_full_name_suffix: "公民立法委员会",
    },
    OfficialOrgTemplate {
        institution_code: "CSUP",
        cid_short_name_suffix: "监察院",
        cid_full_name_suffix: "自治监察院",
    },
    OfficialOrgTemplate {
        institution_code: "CJUD",
        cid_short_name_suffix: "司法院",
        cid_full_name_suffix: "自治司法院",
    },
    OfficialOrgTemplate {
        institution_code: "CEDU",
        cid_short_name_suffix: "教委会",
        cid_full_name_suffix: "公民教育委员会",
    },
    OfficialOrgTemplate {
        institution_code: "CSLF",
        cid_short_name_suffix: "自治会",
        cid_full_name_suffix: "公民自治委员会",
    },
    OfficialOrgTemplate {
        institution_code: "CDEF",
        cid_short_name_suffix: "国防局",
        cid_full_name_suffix: "国家防务局",
    },
    OfficialOrgTemplate {
        institution_code: "CHSC",
        cid_short_name_suffix: "国安局",
        cid_full_name_suffix: "国土安全局",
    },
    OfficialOrgTemplate {
        institution_code: "CPOL",
        cid_short_name_suffix: "公安局",
        cid_full_name_suffix: "公民安全局",
    },
    OfficialOrgTemplate {
        institution_code: "CCWF",
        cid_short_name_suffix: "民生局",
        cid_full_name_suffix: "公民生活保障局",
    },
    OfficialOrgTemplate {
        institution_code: "CHUD",
        cid_short_name_suffix: "住建局",
        cid_full_name_suffix: "住房与城镇建设局",
    },
    OfficialOrgTemplate {
        institution_code: "CAGR",
        cid_short_name_suffix: "农业局",
        cid_full_name_suffix: "农业与农村发展局",
    },
    OfficialOrgTemplate {
        institution_code: "CCOM",
        cid_short_name_suffix: "商贸局",
        cid_full_name_suffix: "商务与市场贸易局",
    },
    OfficialOrgTemplate {
        institution_code: "CFIN",
        cid_short_name_suffix: "财税局",
        cid_full_name_suffix: "财政与税务局",
    },
    OfficialOrgTemplate {
        institution_code: "CENR",
        cid_short_name_suffix: "能源局",
        cid_full_name_suffix: "能源与环保发展局",
    },
    OfficialOrgTemplate {
        institution_code: "CTRN",
        cid_short_name_suffix: "交通局",
        cid_full_name_suffix: "交通运输局",
    },
    OfficialOrgTemplate {
        institution_code: "CREG",
        cid_short_name_suffix: "注册局",
        cid_full_name_suffix: "身份注册局",
    },
];

/// 镇行政区机构模板(D 族 14 类,全;镇无立法/教委,制度设计)。 / The institutional template of the township administrative region (D ethnic group 14 categories, all; the town has no legislation/education committee, institutional design).
///
/// 本模板不参与创世直铸。镇行政区公权机构由市注册局在运行期选择 / This template does not participate in the direct casting of Genesis. The public authority of the township administrative region shall be selected by the municipal registration bureau during the operation period.
/// `province_code/city_code/town_code` 后注册上链,链上机构记录才是唯一真源。 / After registering on the chain after `province_code/city_code/town_code`, the on-chain institutional record is the only true source.
pub const TOWN_TEMPLATES: &[OfficialOrgTemplate] = &[
    OfficialOrgTemplate {
        institution_code: "TGOV",
        cid_short_name_suffix: "政府",
        cid_full_name_suffix: "自治政府",
    },
    OfficialOrgTemplate {
        institution_code: "TCWF",
        cid_short_name_suffix: "民生科",
        cid_full_name_suffix: "公民生活保障科",
    },
    OfficialOrgTemplate {
        institution_code: "THUD",
        cid_short_name_suffix: "住建科",
        cid_full_name_suffix: "住房与城镇建设科",
    },
    OfficialOrgTemplate {
        institution_code: "TAGR",
        cid_short_name_suffix: "农业科",
        cid_full_name_suffix: "农业与农村发展科",
    },
    OfficialOrgTemplate {
        institution_code: "TFIN",
        cid_short_name_suffix: "财税科",
        cid_full_name_suffix: "财政与税务科",
    },
    OfficialOrgTemplate {
        institution_code: "TDEF",
        cid_short_name_suffix: "国防科",
        cid_full_name_suffix: "国家防务科",
    },
    OfficialOrgTemplate {
        institution_code: "THSC",
        cid_short_name_suffix: "国安科",
        cid_full_name_suffix: "国土安全科",
    },
    OfficialOrgTemplate {
        institution_code: "TCOM",
        cid_short_name_suffix: "商贸科",
        cid_full_name_suffix: "商务与市场贸易科",
    },
    OfficialOrgTemplate {
        institution_code: "TENR",
        cid_short_name_suffix: "能源科",
        cid_full_name_suffix: "能源与环保发展科",
    },
    OfficialOrgTemplate {
        institution_code: "TTRN",
        cid_short_name_suffix: "交通科",
        cid_full_name_suffix: "交通运输科",
    },
    OfficialOrgTemplate {
        institution_code: "TPOL",
        cid_short_name_suffix: "公安科",
        cid_full_name_suffix: "公民安全科",
    },
    OfficialOrgTemplate {
        institution_code: "TSLF",
        cid_short_name_suffix: "自治会",
        cid_full_name_suffix: "公民自治委员会",
    },
    OfficialOrgTemplate {
        institution_code: "TSUP",
        cid_short_name_suffix: "监察院",
        cid_full_name_suffix: "自治监察院",
    },
    OfficialOrgTemplate {
        institution_code: "TJUD",
        cid_short_name_suffix: "司法院",
        cid_full_name_suffix: "自治司法院",
    },
];
