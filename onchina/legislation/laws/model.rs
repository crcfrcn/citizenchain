//! 定义法律案请求及章节条款结构，转换为链调用编码入参。 / Define the structure of legal case requests and chapter clauses, and convert them into chain call coding parameters.

use super::chain_propose::{ArticleArg, ChapterArg, ClauseArg, SectionArg};
use serde::{Deserialize, Serialize};

/// 立法动作(对应 propose_enact/amend/repeal_law 三个 extrinsic)。 / Legislative action (corresponding to the three extrinsic of propose_enact/amend/repeal_law).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LawActionInput {
    /// 立法(新法)。 / Legislation (new law).
    Enact,
    /// 修法(针对既有 law_id 提交新版本全文)。 / Amord the law (submit the full text of the new version for the existing law_id).
    Amend,
    /// 废法(废止既有 law_id)。 / Abolition of the law (repeal the existing law_id).
    Repeal,
}

/// 款(最末层正文)。 / (The last text).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[serde(rename_all = "camelCase")]
pub struct LawClause {
    pub number: u32,
    pub text: String,
    pub text_en: Option<String>,
}

/// 条(目录 + 正文 + 款列表)。 / Article (table of contents + text + list of paragraphs).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[serde(rename_all = "camelCase")]
pub struct LawArticle {
    pub number: u32,
    pub title: String,
    pub title_en: Option<String>,
    pub body: String,
    pub body_en: Option<String>,
    pub clauses: Vec<LawClause>,
}

/// 节(目录 + 条列表)。 / Section (table of contents + list of bars).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[serde(rename_all = "camelCase")]
pub struct LawSection {
    pub number: u32,
    pub title: String,
    pub title_en: Option<String>,
    pub articles: Vec<LawArticle>,
}

/// 章(目录 + 节列表)。 / Chapter (Table of Contents + Section List).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[serde(rename_all = "camelCase")]
pub struct LawChapter {
    pub number: u32,
    pub title: String,
    pub title_en: Option<String>,
    pub sections: Vec<LawSection>,
}

/// 发起法律案请求体(houses/executive/legislature 后端解析,不收前端)。 / Initiate the legal case request body (houses/executive/legislature back-end analysis, do not accept the front-end).
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
#[serde(rename_all = "camelCase")]
pub struct ProposeLawInput {
    /// 立法动作。 / Legislative action.
    pub law_action: LawActionInput,
    /// 发起账户在当前机构内实际任职的岗位码。 / The position code of the initiation account that actually serves in the current institution.
    pub proposer_role_code: String,
    /// 层级(0 宪法 / 1 国家 / 2 省 / 3 市,对齐链 Tier 枚举序号)。 / Level (0 Constitution / 1 Country / 2 Province / 3 Cities, Align Chain Tier Enumeration Serial Number).
    pub tier: u8,
    /// 表决类型(0 常规 / 1 常规教育 / 2 重要 / 3 重要教育 / 4 特别)。 / Type of voting (0 regular / 1 regular education / 2 important / 3 important education / 4 special).
    pub vote_type: u8,
    /// 法律标题(中文)。 / Legal title (Chinese).
    pub title: String,
    /// 法律标题(英文;宪法必填,普通法可空)。 / Legal title (English; the Constitution is required, the common law can be blank).
    pub title_en: Option<String>,
    /// 正文:章>节>条>款(立法/修法携带;废法为空)。 / Text: Chapter> Section> Article> Paragraph (Legislation/Law Amemment Carrying; Abolition of the Law is Empty).
    pub chapters: Vec<LawChapter>,
    /// 生效时间戳(毫秒,立法/修法)。 / Effective time stamp (miseconds, legislation/law revision).
    pub effective_at: u64,
    /// 修法/废法目标法律 ID;立法(Enact)为 None。 / The target law ID of law revision/repealation; Enact is None.
    pub law_id: Option<u64>,
}

/// `Option<String>` → `Option<Vec<u8>>`(UTF-8 字节)。 / `Option<String>` → `Option<Vec<u8>>`(UTF-8 bytes).
fn opt_bytes(value: &Option<String>) -> Option<Vec<u8>> {
    value.as_ref().map(|s| s.clone().into_bytes())
}

/// 章节条款 DTO → 链编码器入参(String→Vec<u8>,逐层下沉)。 / Chapter clause DTO → chain encoder entry (String→Vec<u8>, sinking layer by layer).
pub fn to_chapter_args(chapters: &[LawChapter]) -> Vec<ChapterArg> {
    chapters
        .iter()
        .map(|chapter| ChapterArg {
            number: chapter.number,
            title: chapter.title.clone().into_bytes(),
            title_en: opt_bytes(&chapter.title_en),
            sections: chapter
                .sections
                .iter()
                .map(|section| SectionArg {
                    number: section.number,
                    title: section.title.clone().into_bytes(),
                    title_en: opt_bytes(&section.title_en),
                    articles: section
                        .articles
                        .iter()
                        .map(|article| ArticleArg {
                            number: article.number,
                            title: article.title.clone().into_bytes(),
                            title_en: opt_bytes(&article.title_en),
                            body: article.body.clone().into_bytes(),
                            body_en: opt_bytes(&article.body_en),
                            clauses: article
                                .clauses
                                .iter()
                                .map(|clause| ClauseArg {
                                    number: clause.number,
                                    text: clause.text.clone().into_bytes(),
                                    text_en: opt_bytes(&clause.text_en),
                                })
                                .collect(),
                        })
                        .collect(),
                })
                .collect(),
        })
        .collect()
}

// ──────────────── 读模型 DTO(链上 Law/LawVersion → 前端展示)──────────────── / ────────────── Read model DTO (on-chain Law/LawVersion → front-end display)────────────────

/// 立法代表机构引用；机构身份只保存 CID。 / Cited by legislative representative bodies; the identity of the institution is only kept in CID.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HouseRef {
    /// 机构唯一 CID。 / The only CID of the institution.
    pub cid_number: String,
}

/// 共享 LawRegion 的 HTTP 展示投影；省码直接显示原字母，省级/全国不携市号。 / Share the HTTP display projection of LawRegion; the provincial code directly displays the original letter, and the provincial/national city number is not carried.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LawRegionView {
    pub province_code: String,
    pub city_number: u16,
}

impl From<primitives::genesis::LawRegion> for LawRegionView {
    fn from(region: primitives::genesis::LawRegion) -> Self {
        Self {
            province_code: if region == primitives::genesis::LawRegion::NATIONAL {
                String::new()
            } else {
                String::from_utf8_lossy(&region.province_code).into_owned()
            },
            city_number: region.city_number,
        }
    }
}

/// 法律只读视图(Law 主体 + 办理端展示版本全文,供操作端列表/详情与大屏展示)。 / Legal read-only view (Law subject + processing terminal display version full text, for operation terminal list/details and large screen display).
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LawView {
    pub law_id: u64,
    pub version: u32,
    /// 链上版本标签中文名;无标签时前端显示 `v{version}`。 / The Chinese name of the on-chain version label; when there is no label, the front-end displays `v{version}`.
    pub version_title: Option<String>,
    /// 链上版本标签英文名;英文展示无标签时前端显示 `v{version}`。 / The English name of the on-chain version label; when there is no label in English, the front-end displays `v{version}`.
    pub version_title_en: Option<String>,
    /// 当前已生效版本;新法通过但未到生效时间时为空。 / The current effective version; it is empty when the new law is passed but has not reached the effective time.
    pub effective_version: Option<u32>,
    /// 已写入链上的最新版本。 / The latest version has been written on the chain.
    pub latest_version: u32,
    /// 已通过但未到生效时间的版本。 / The version that has been approved but has not reached the effective time.
    pub pending_version: Option<u32>,
    /// 层级(0 宪法 / 1 国家 / 2 省 / 3 市)。 / Level (0 Constitution / 1 Country / 2 Province / 3 Cities).
    pub tier: u8,
    pub region: LawRegionView,
    /// 法律状态(0 待生效 / 1 生效 / 2 废止)。 / Legal status (0 to take effect / 1 to take effect / 2 to be abolished).
    pub status: u8,
    /// 表决类型(0 常规 / 1 常规教育 / 2 重要 / 3 重要教育 / 4 特别)。 / Type of voting (0 regular / 1 regular education / 2 important / 3 important education / 4 special).
    pub vote_type: u8,
    pub title: String,
    pub title_en: Option<String>,
    /// 正文哈希(0x hex)。 / Body hash (0x hex).
    pub content_hash: String,
    #[serde(serialize_with = "onchina::response::serialize_decimal", deserialize_with = "onchina::response::deserialize_decimal")]
    pub proposal_id: u128,
    pub published_at: u64,
    pub effective_at: u64,
    /// 表决院序列(机构 CID)。 / Sequence of voting houses (institution CID).
    pub houses: Vec<HouseRef>,
    /// 宪法不可修改条款号;普通法律为空。 / The constitution may not modify the clause number; the ordinary law is empty.
    pub immutable_article_numbers: Vec<u32>,
    /// 正文:章>节>条>款。 / Text: Chapter> Section> Article> Section.
    pub chapters: Vec<LawChapter>,
}

/// 4 字节机构码 → 去尾 `\0` 的可读字符串。 / 4-byte institutional code → a readable string with the end `\0`.
pub fn institution_code_text(code: &[u8; 4]) -> String {
    let end = code.iter().position(|&b| b == 0).unwrap_or(code.len());
    String::from_utf8_lossy(&code[..end]).into_owned()
}

/// CID 原始字节 → 代表机构读模型。 / CID original byte → represents the institutional reading model.
pub fn house_ref(cid_number: &[u8]) -> HouseRef {
    HouseRef {
        cid_number: String::from_utf8_lossy(cid_number).into_owned(),
    }
}

/// `Option<Vec<u8>>` → `Option<String>`(非法 UTF-8 以 lossy 兜底,仅展示用)。 / Convert Option<Vec<u8>> to Option<String>, using lossy decoding for invalid UTF-8 as a display-only fallback.
fn opt_string(value: &Option<Vec<u8>>) -> Option<String> {
    value
        .as_ref()
        .map(|b| String::from_utf8_lossy(b).into_owned())
}

/// 链编码器章节(字节)→ 显示用章节(String);`to_chapter_args` 的逆向。 / Chain encoder chapter (byte) → Display the reverse of the chapter (String); `to_chapter_args`.
pub fn to_law_chapters(chapters: &[ChapterArg]) -> Vec<LawChapter> {
    chapters
        .iter()
        .map(|chapter| LawChapter {
            number: chapter.number,
            title: String::from_utf8_lossy(&chapter.title).into_owned(),
            title_en: opt_string(&chapter.title_en),
            sections: chapter
                .sections
                .iter()
                .map(|section| LawSection {
                    number: section.number,
                    title: String::from_utf8_lossy(&section.title).into_owned(),
                    title_en: opt_string(&section.title_en),
                    articles: section
                        .articles
                        .iter()
                        .map(|article| LawArticle {
                            number: article.number,
                            title: String::from_utf8_lossy(&article.title).into_owned(),
                            title_en: opt_string(&article.title_en),
                            body: String::from_utf8_lossy(&article.body).into_owned(),
                            body_en: opt_string(&article.body_en),
                            clauses: article
                                .clauses
                                .iter()
                                .map(|clause| LawClause {
                                    number: clause.number,
                                    text: String::from_utf8_lossy(&clause.text).into_owned(),
                                    text_en: opt_string(&clause.text_en),
                                })
                                .collect(),
                        })
                        .collect(),
                })
                .collect(),
        })
        .collect()
}

#[cfg(test)]
#[allow(clippy::expect_used, clippy::unwrap_used)]
#[path = "../tests/laws_model.rs"]
mod tests;
