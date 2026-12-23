//! 主体 CID、CC58 元数据与行政区数据。

#[cfg(test)]
include!("../tests/codes.rs");

// 组织CID运行态生成、行政区查询及管理端元信息接口。 / Organize CID operating state generation, administrative district query and management terminal information interface.

pub mod admin {
    //! 从链原语生成机构码选项和管理员CID元信息。 / Generate institutional code options and administrator CID element information from the chain original language.

    #![allow(clippy::expect_used)]

    use axum::{extract::State, http::HeaderMap, response::IntoResponse, Json};

    use crate::cid::china::provinces;
    use crate::cid::code as institution_code;
    use crate::*;

    // 本文件保留 CID 编码元信息接口:管理端 meta(含行政区,需登录) + 公开机构码标签(免登录单源下发)。 / This document retains the CID coded metadata interface: management terminal meta (including administrative regions, need to log in) + public institution code label (free of login single source issuance).
    // 城市列表由 crate::cid::china::admin 提供。 / The list of cities is provided by crate::cid::china::admin.

    /// 机构码→中文标签全集(genesis/cid/code.rs 单源,ALL_CODES = 104 码)。 / Organization code → complete collection of Chinese labels (genesis/cid/code.rs single source, ALL_CODES = 104 codes).
    /// admin_cid_meta 与 public_cid_labels 共用,保证前后端标签同源。 / admin_cid_meta is shared with public_cid_labels to ensure that the front-end and back-end labels are from the same source.
    fn institution_code_items() -> Vec<CidInstitutionCodeItem> {
        institution_code::ALL_CODES
            .iter()
            .map(|c| CidInstitutionCodeItem {
                institution_code: institution_code::institution_code_text(c)
                    .expect("known CID institution code"),
                institution_code_label: institution_code::institution_code_label(c)
                    .expect("known CID institution code"),
            })
            .collect()
    }

    pub(crate) async fn admin_cid_meta(
        State(state): State<AppState>,
        headers: HeaderMap,
    ) -> impl IntoResponse {
        let admin_ctx = match require_admin_any(&state, &headers) {
            Ok(v) => v,
            Err(resp) => return resp,
        };
        let scope = crate::authorization::get_visible_scope(&admin_ctx);
        let scoped = admin_ctx.scope_province_name.as_deref();
        let mut all_provinces: Vec<CidProvinceItem> = provinces()
            .iter()
            .map(|p| CidProvinceItem {
                province_name: p.province_name.to_string(),
                province_code: p.province_code.to_string(),
            })
            .collect();
        let mut provinces_rows: Vec<CidProvinceItem> = provinces()
            .iter()
            .filter(|p| {
                if crate::chain_runtime::is_tier1_registry(&admin_ctx.institution_code) {
                    scope.includes_province(p.province_name)
                } else {
                    scoped.is_none_or(|name| name == p.province_name)
                }
            })
            .map(|p| CidProvinceItem {
                province_name: p.province_name.to_string(),
                province_code: p.province_code.to_string(),
            })
            .collect();
        provinces_rows.sort_by(|a, b| a.province_code.cmp(&b.province_code));
        all_provinces.sort_by(|a, b| a.province_code.cmp(&b.province_code));
        Json(ApiResponse {
            code: 0,
            message: "ok".to_string(),
            data: AdminCidMetaOutput {
                // 机构码选项由 genesis/cid/code.rs 单源派生(104 码,与 public_cid_labels 同源); / The agency code option is derived from a single source of genesis/cid/code.rs (104 codes, the same source as public_cid_labels);
                // 机构类别由机构码派生,不单列。 / The category of institution is derived from the institution code and is not listed alone.
                institution_options: institution_code_items(),
                provinces: provinces_rows,
                all_provinces,
                scoped_province_name: scoped.map(str::to_owned),
            },
        })
        .into_response()
    }

    /// 公开机构码标签表(免登录):前端 `useInstitutionCodeLabels` 拉取,替代原硬编码 INSTITUTION_CODE_LABEL。 / Public institution code label table (login-free): front-end `useInstitutionCodeLabels` pull, replacing the original hard code INSTITUTION_CODE_LABEL.
    /// 数据即 genesis/cid/code.rs 单源,内容与已编译前端旧硬编码等价(且更全),公开无敏感性。 / The data is genesis/cid/code.rs single source, the content is equivalent to the compiled front-end old hard code (and more complete), and the disclosure is not sensitive.
    pub(crate) async fn public_cid_labels() -> impl IntoResponse {
        Json(ApiResponse {
            code: 0,
            message: "ok".to_string(),
            data: CidLabelsOutput {
                institution_labels: institution_code_items(),
            },
        })
        .into_response()
    }
}
pub mod category {
    //! 定义机构展示分类及其数据库和接口表示。 / Define the institutional display classification and its database and interface representation.

    use serde::{Deserialize, Serialize};

    #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
    #[serde(rename_all = "SCREAMING_SNAKE_CASE")]
    pub enum InstitutionCategory {
        /// 公权机构 tab 桶(公法人类)。 / Public power institution tab barrel (public law human).
        GovInstitution,
        /// 私权机构 tab 桶(私法人类;非法人最终按父级属性分流)。 / Private rights institution tab barrel (private law human; illegal people are finally diverted according to parent attributes).
        PrivateInstitution,
    }
}
pub mod china {
    //! 组织随包SQLite行政区划真源及行政范围查询。 / Organize the query of the real source and administrative scope of the administrative division of SQLite.

    pub mod admin {
        //! 行政区划管理员只读接口。 / Administrative division administrator read-only interface.

        // 参数校验辅助函数直接返回统一 Axum Response，错误仅发生在请求拒绝路径。 / The parameter verification auxiliary function directly returns a unified Axum Response, and the error only occurs in the request rejection path.
        #![allow(clippy::result_large_err)]

        use axum::{
            extract::{Query, State},
            http::{HeaderMap, StatusCode},
            response::IntoResponse,
            Json,
        };
        use serde::Serialize;

        use crate::cid::china::provinces;
        use crate::cid::model::{AdminCidCitiesQuery, AdminCidTownsQuery, CidCityItem, CidTownItem};
        use crate::*;

        fn ok<T: Serialize>(data: T) -> axum::response::Response {
            Json(ApiResponse {
                code: 0,
                message: "ok".to_string(),
                data,
            })
            .into_response()
        }

        fn trimmed(value: &str, field: &str) -> Result<String, axum::response::Response> {
            let value = value.trim();
            if value.is_empty() {
                let message = format!("{field} is required");
                return Err(api_error(StatusCode::BAD_REQUEST, 1001, message.as_str()));
            }
            Ok(value.to_string())
        }

        pub(crate) async fn admin_china_cities(
            State(state): State<AppState>,
            headers: HeaderMap,
            Query(query): Query<AdminCidCitiesQuery>,
        ) -> impl IntoResponse {
            let _admin_ctx = match require_admin_any(&state, &headers) {
                Ok(v) => v,
                Err(resp) => return resp,
            };
            let province_name = match trimmed(&query.province_name, "province_name") {
                Ok(v) => v,
                Err(resp) => return resp,
            };
            let Some(p) = provinces()
                .iter()
                .find(|p| p.province_name == province_name)
            else {
                return api_error(StatusCode::NOT_FOUND, 1004, "province not found");
            };
            let mut rows: Vec<CidCityItem> = p
                .cities
                .iter()
                .map(|c| CidCityItem {
                    city_name: c.city_name.to_string(),
                    city_code: c.city_code.to_string(),
                })
                .collect();
            rows.sort_by(|a, b| a.city_code.cmp(&b.city_code));
            ok(rows)
        }

        pub(crate) async fn admin_china_towns(
            State(state): State<AppState>,
            headers: HeaderMap,
            Query(query): Query<AdminCidTownsQuery>,
        ) -> impl IntoResponse {
            let _admin_ctx = match require_admin_any(&state, &headers) {
                Ok(v) => v,
                Err(resp) => return resp,
            };
            let province_name = match trimmed(&query.province_name, "province_name") {
                Ok(v) => v,
                Err(resp) => return resp,
            };
            let city_code = match trimmed(&query.city_code, "city_code") {
                Ok(v) => v,
                Err(resp) => return resp,
            };
            let Some(p) = provinces()
                .iter()
                .find(|p| p.province_name == province_name)
            else {
                return api_error(StatusCode::NOT_FOUND, 1004, "province not found");
            };
            let Some(c) = p
                .cities
                .iter()
                .find(|c| c.city_code.eq_ignore_ascii_case(city_code.as_str()))
            else {
                return api_error(StatusCode::NOT_FOUND, 1004, "city not found");
            };
            let mut rows: Vec<CidTownItem> = c
                .towns
                .iter()
                .map(|t| CidTownItem {
                    town_name: t.town_name.to_string(),
                    town_code: t.town_code.to_string(),
                })
                .collect();
            rows.sort_by(|a, b| a.town_code.cmp(&b.town_code));
            ok(rows)
        }
    }
    pub mod model {
        //! 定义省市镇及完整地址的行政区划运行模型。 / Define the administrative division operation model of provinces, cities, towns and complete addresses.

        /// 镇行政区划。 / Town administrative division.
        ///
        /// CID 公权机构名录只覆盖到镇目录。镇下面的完整地址保存在 / The CID list of public authorities only covers the town directory. The full address below the town is saved in
        /// `china.sqlite.addresses` 中,不参与公权机构目录和 CID 行政区编码。 / In `china.sqlite.addresses`, it does not participate in the directory of public authorities and the CID administrative district code.

        #[derive(Debug)]
        pub struct TownDivision {
            pub town_name: &'static str,
            pub town_code: &'static str,
        }

        #[derive(Debug)]
        pub struct CityDivision {
            pub city_name: &'static str,
            pub city_code: &'static str,
            pub towns: &'static [TownDivision],
        }

        #[derive(Debug)]
        pub struct ProvinceDivision {
            pub province_name: &'static str,
            pub province_code: &'static str,
            pub cities: &'static [CityDivision],
        }
    }
    mod store {
        //! SQLite 行政区划只读层。 / SQLite administrative division read-only layer.

        // 只读行政区数据库是随包权威资产；路径、结构或行数据异常必须在启动时立即失败，禁止降级运行。 / The read-only administrative region database is an authoritative asset with the package; path, structure or line data abnormalities must fail immediately at startup, and downgrade operation is prohibited.
        #![allow(clippy::expect_used)]

        use std::{
            fs,
            path::{Path, PathBuf},
            sync::OnceLock,
        };

        use rusqlite::{Connection, OpenFlags};
        use sha2::{Digest, Sha256};

        use genesis::cid::code as chain_code;

        use super::model::{CityDivision, ProvinceDivision, TownDivision};

        #[cfg(any(test, feature = "test-support"))]
        const CHINA_DB_DEV_PATH: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../onstate/registry/address/china.sqlite");

        static CHINA_DB_PATH: OnceLock<PathBuf> = OnceLock::new();
        static CHINA_SQLITE_HASH_CACHE: OnceLock<String> = OnceLock::new();
        static PROVINCE_CACHE: OnceLock<&'static [ProvinceDivision]> = OnceLock::new();

        fn leak_text(value: String) -> &'static str {
            Box::leak(value.into_boxed_str())
        }

        /// 桌面节点在启动回环认证服务前交付随包行政区库。进程内禁止切换数据源。
        pub fn configure_regions(path: PathBuf) -> Result<(), String> {
            if !path.is_absolute() || !path.is_file() { return Err("缺少随包行政区数据库".into()); }
            let current = CHINA_DB_PATH.get_or_init(|| path.clone());
            if current != &path { return Err("行政区数据库路径已固定".into()); }
            Ok(())
        }

        fn china_db_path() -> &'static Path {
            CHINA_DB_PATH.get_or_init(|| {
                // 行政区以开发库 `onstate/registry/address/china.sqlite` 为权威源。 / The administrative region takes the development library `onstate/registry/address/china.sqlite` as the authoritative source.
                // 生产环境只允许通过 CITIZENCHAIN_CHINA_DB 指向随包只读 SQLite,不得在运行中复制或改写。 / The production environment is only allowed to point to the read-only SQLite with the package through CITIZENCHAIN_CHINA_DB, and cannot be copied or rewritten during operation.
                if let Some(raw) = std::env::var("CITIZENCHAIN_CHINA_DB")
                    .ok()
                    .map(|value| value.trim().to_string())
                    .filter(|value| !value.is_empty())
                {
                    return PathBuf::from(raw);
                }
                #[cfg(any(test, feature = "test-support"))]
                { return PathBuf::from(CHINA_DB_DEV_PATH); }
                #[cfg(not(any(test, feature = "test-support")))]
                panic!("CITIZENCHAIN_CHINA_DB must point to the packaged read-only china.sqlite")
            })
        }

        fn open_china_db() -> Connection {
            Connection::open_with_flags(china_db_path(), OpenFlags::SQLITE_OPEN_READ_ONLY)
                .expect("open read-only china sqlite database")
        }

        /// 使用只读 SQLite 连接执行查询。 / Use read-only SQLite connection to perform queries.
        ///
        /// 业务模块需要读取 `china.sqlite` 时只能通过本闭包入口,不得复制数据库路径推导逻辑, / When the business module needs to read `china.sqlite`, it can only pass through this closure entrance, and the database path derivation logic must not be copied.
        /// 也不得用可写模式打开随包行政区数据库。 / It is also not allowed to open the database of the packaged administrative region in the writeable mode.
        pub fn with_china_connection<T>(
            f: impl FnOnce(&Connection) -> Result<T, String>,
        ) -> Result<T, String> {
            let conn = open_china_db();
            f(&conn)
        }

        /// 返回当前行政区划 SQLite 文件哈希。 / Return the current administrative division SQLite file hash.
        ///
        /// 该哈希只用于部署期行政区资源完整性校验。运行时只读打开数据库, / This hash checks administrative-resource integrity only during deployment. Open the database read-only at runtime,
        /// 不会因为哈希变化自动生成公权机构、写库或发布新版本。 / Public authority, library or new version will not be automatically generated due to hash changes.
        pub fn china_sqlite_hash() -> Result<String, String> {
            // china_db_path 本身已在进程内固定,部署期完整性哈希也随之缓存, / china_db_path itself has been fixed in the process, and the integrity hash of the deployment period is also cached.
            // 避免多处读取行政区资源时重复哈希同一个只读 SQLite 文件。 / Avoid repeatedly hashing the same read-only SQLite file when reading administrative resources in multiple places.
            if let Some(hash) = CHINA_SQLITE_HASH_CACHE.get() {
                return Ok(hash.clone());
            }
            let bytes = fs::read(china_db_path()).map_err(|e| format!("read china sqlite failed: {e}"))?;
            let digest = Sha256::digest(bytes);
            let hash = hex::encode(digest);
            let _ = CHINA_SQLITE_HASH_CACHE.set(hash.clone());
            Ok(CHINA_SQLITE_HASH_CACHE.get().cloned().unwrap_or(hash))
        }

        fn sqlite_province_matches_primitives(conn: &Connection) {
            let mut stmt = conn
                .prepare("SELECT code, name FROM provinces ORDER BY sort_order")
                .expect("prepare province query");
            let rows: Vec<(String, String)> = stmt
                .query_map([], |row| {
                    Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
                })
                .expect("query provinces")
                .map(|row| row.expect("read province row"))
                .collect();
            assert_eq!(
                rows.len(),
                chain_code::PROVINCE_CODE_INFOS.len(),
                "china.sqlite 省级行政区数量必须与 genesis/cid/code.rs 一致",
            );
            for (idx, (province_code, province_name)) in rows.iter().enumerate() {
                let expected = chain_code::PROVINCE_CODE_INFOS[idx];
                let expected_code =
                    chain_code::province_code_text(&expected.province_code).expect("province code ascii");
                assert_eq!(
                    province_code, expected_code,
                    "china.sqlite 省级行政区代码必须与 genesis/cid/code.rs 一致",
                );
                assert_eq!(
                    province_name, expected.province_name,
                    "china.sqlite 省级行政区名称必须与 genesis/cid/code.rs 一致",
                );
            }
        }

        fn load_provinces() -> &'static [ProvinceDivision] {
            let conn = open_china_db();
            sqlite_province_matches_primitives(&conn);

            let mut provinces = Vec::new();
            for province_info in chain_code::PROVINCE_CODE_INFOS {
                let province_code = chain_code::province_code_text(&province_info.province_code)
                    .expect("province code ascii");
                let mut city_stmt = conn
                    .prepare("SELECT code, name FROM cities WHERE province_code = ?1 ORDER BY sort_order")
                    .expect("prepare city query");
                let cities: Vec<CityDivision> = city_stmt
                    .query_map([province_code], |row| {
                        let city_code: String = row.get(0)?;
                        let mut town_stmt = conn
                            .prepare(
                                "SELECT code, name FROM towns
                         WHERE province_code = ?1 AND city_code = ?2
                         ORDER BY sort_order",
                            )
                            .expect("prepare town query");
                        let towns: Vec<TownDivision> = town_stmt
                            .query_map([province_code, city_code.as_str()], |town_row| {
                                Ok(TownDivision {
                                    town_code: leak_text(town_row.get::<_, String>(0)?),
                                    town_name: leak_text(town_row.get::<_, String>(1)?),
                                })
                            })
                            .expect("query towns")
                            .map(|town_row| town_row.expect("read town row"))
                            .collect();
                        Ok(CityDivision {
                            city_code: leak_text(city_code),
                            city_name: leak_text(row.get::<_, String>(1)?),
                            towns: Box::leak(towns.into_boxed_slice()),
                        })
                    })
                    .expect("query cities")
                    .map(|row| row.expect("read city row"))
                    .collect();

                provinces.push(ProvinceDivision {
                    province_code,
                    province_name: province_info.province_name,
                    cities: Box::leak(cities.into_boxed_slice()),
                });
            }

            // 铁律:省名、城市名全国唯一；市/镇 code 不可变且不可复用。 / Iron rule: the province name and city name are the only ones in the country; the city/town code is immutable and cannot be reused.
            // 这里在服务启动读取时同步校验,让错误数据立即暴露。 / Here, synchronous verification is done when the service starts to read, so that the error data is immediately exposed.
            let mut province_names = std::collections::HashSet::new();
            let mut city_names = std::collections::HashSet::new();
            let mut town_triples = std::collections::HashSet::new();
            for p in &provinces {
                assert!(
                    province_names.insert(p.province_name),
                    "china.sqlite 省名重复(违反全国唯一约束): {}",
                    p.province_name
                );
                for c in p.cities {
                    assert!(
                        city_names.insert(c.city_name),
                        "china.sqlite 市名重复(违反全国唯一约束): {}",
                        c.city_name
                    );
                    for t in c.towns {
                        assert!(
                            town_triples.insert((p.province_code, c.city_code, t.town_code)),
                            "china.sqlite 行政区 code 重复(违反不可变且不复用约束): {}/{}/{}",
                            p.province_code,
                            c.city_code,
                            t.town_code
                        );
                    }
                }
            }
            Box::leak(provinces.into_boxed_slice())
        }

        /// 返回全部省份。首次调用从只读 SQLite 加载并缓存到进程内存。 / Return to all provinces. The first call is loaded from read-only SQLite and cached to the process memory.
        pub fn provinces() -> &'static [ProvinceDivision] {
            PROVINCE_CACHE.get_or_init(load_provinces)
        }

        pub fn province_code_by_name(province_name: &str) -> Option<&'static str> {
            let province_code = chain_code::province_code_by_name(province_name)?;
            chain_code::province_code_text(&province_code)
        }

        pub fn city_code_by_name(province_name: &str, city_name: &str) -> Option<&'static str> {
            let p = provinces()
                .iter()
                .find(|p| p.province_name == province_name)?;
            p.cities
                .iter()
                .find(|c| c.city_name == city_name)
                .map(|c| c.city_code)
        }

        /// 按 (省名,市名,镇名) 反查镇代码,返回 None 即该镇不在真源内。 / Reverse the town code according to (provincial name, city name, town name) and return None, that is, the town is not in the true source.
        /// 机构创建与作用域校验使用它确认镇名是否落在 china.sqlite 真源内。 / Organization creation and scope verification use it to confirm whether the town name is in the true source of china.sqlite.
        pub fn town_code_by_name(
            province_name: &str,
            city_name: &str,
            town_name: &str,
        ) -> Option<&'static str> {
            let p = provinces()
                .iter()
                .find(|p| p.province_name == province_name)?;
            let c = p.cities.iter().find(|c| c.city_name == city_name)?;
            c.towns
                .iter()
                .find(|t| t.town_name == town_name)
                .map(|t| t.town_code)
        }

        /// 镇目录详情和后续导入工具需要按代码还原行政区名称,当前查询链路暂未直接调用。 / The details of the town directory and subsequent import tools need to restore the name of the administrative district according to the code, and the current query link has not been called directly.
        pub fn area_name_by_codes(
            province_code: &str,
            city_code: Option<&str>,
            town_code: Option<&str>,
        ) -> Option<(&'static str, Option<&'static str>, Option<&'static str>)> {
            let province = provinces()
                .iter()
                .find(|p| p.province_code.eq_ignore_ascii_case(province_code))?;
            let city = city_code
                .filter(|code| !code.is_empty() && *code != "000")
                .and_then(|code| {
                    province
                        .cities
                        .iter()
                        .find(|c| c.city_code.eq_ignore_ascii_case(code))
                });
            let town = match (city, town_code) {
                (Some(city), Some(code)) if !code.is_empty() => city
                    .towns
                    .iter()
                    .find(|t| t.town_code.eq_ignore_ascii_case(code))
                    .map(|t| t.town_name),
                _ => None,
            };
            Some((province.province_name, city.map(|c| c.city_name), town))
        }

        /// 按 (province_code, city_code, town_code) 派生省/市/镇名字三元组,缺失返回空串。 / Press (province_code, city_code, town_code) to derive the province/city/town name triplet, missing the empty string.
        ///
        /// 行政区名字单一真源是 china.sqlite,subjects 表不再落地名字副本。 / The single source of the administrative region name is china.sqlite, and the subjects table no longer has a copy of the name.
        /// 后端在拼装 DTO 时用本函数把 code 反查成名字,DTO JSON 形状保持不变; / The back-end uses this function to reverse the code as a name when assembling DTO, and the DTO JSON shape remains unchanged;
        /// 名字查不到(退役/异常 code)按空串处理,绝不另造名字。 / If the name cannot be found (decommissioned/abnormal code), it will be processed according to the empty string, and never create another name.
        pub fn area_display_names(
            province_code: &str,
            city_code: Option<&str>,
            town_code: Option<&str>,
        ) -> (String, String, String) {
            match area_name_by_codes(province_code, city_code, town_code) {
                Some((province, city, town)) => (
                    province.to_string(),
                    city.unwrap_or("").to_string(),
                    town.unwrap_or("").to_string(),
                ),
                None => (String::new(), String::new(), String::new()),
            }
        }

        /// 判定 (省,市,镇) 三元组是否对应当前行政区划真源里的一个活镇。 / Determine whether the (province, city, town) triad corresponds to a living town in the current administrative division.
        ///
        /// 孤儿机构清理的唯一判定依据。若机构 `town_code` 指向一个不存在于 / The only basis for judging the cleaning of orphanage institutions. If the institution `town_code` points to a person who does not exist
        /// china.sqlite 的镇,即视为孤儿。空 `tc` 永远返回 true(市级机构、 / The town of china.sqlite is regarded as an orphan. Empty `tc` always returns true (municipal institutions,
        /// 储委会、部委等合法态没有镇维度),由调用方负责跳过空 town_code 行;此处也对空 tc 直接判存在以防误删。 / There is no town dimension in the legal state of the reserve committee, ministries, etc.), the caller is responsible for skipping the empty town_code line; here, the empty tc is also directly judged to exist to prevent accidental deletion.
        pub fn town_exists(pc: &str, cc: &str, tc: &str) -> bool {
            if tc.trim().is_empty() {
                return true;
            }
            let Some(province) = provinces()
                .iter()
                .find(|p| p.province_code.eq_ignore_ascii_case(pc))
            else {
                return false;
            };
            let Some(city) = province
                .cities
                .iter()
                .find(|c| c.city_code.eq_ignore_ascii_case(cc))
            else {
                return false;
            };
            city.towns
                .iter()
                .any(|t| t.town_code.eq_ignore_ascii_case(tc))
        }

        #[cfg(test)]
        mod tests {
            codes_tests!(codes_china_store);
        }
    }

    pub use store::area_display_names;
    pub use store::{
        area_name_by_codes, china_sqlite_hash, city_code_by_name, configure_regions, province_code_by_name, provinces,
        town_code_by_name, town_exists, with_china_connection,
    };
}
pub mod generator {
    //! 将运行态行政区划、年份和唯一性输入交给链原语生成CID。 / Give the administrative division, year and unique input of the running state to the chain original language to generate CID.

    use chrono::{Datelike, Utc};

    use crate::cid::china::{city_code_by_name, province_code_by_name};

    pub struct GenerateCidInput<'a> {
        /// 内部发号种子原文，不是授权账户 ID；账户校验由原身份入口负责。 / The original text of the internal number seed is not an authorized account ID; the account verification is the responsibility of the original identity entrance.
        pub seed: &'a str,
        /// 盈利输入,仅 Variable(注册协会/智能人)与 InheritParent(非法人组织,传父级) / Profit input, only Variable (registered association/intelligent) and Inherit Parent (non-legal organization, parent level)
        /// 策略的机构码读取;固定盈利策略的码忽略本字段。取值 0/1 或 非盈利/盈利。 / The institutional code of the strategy is read; the code of the fixed profit strategy ignores this field. Take the value 0/1 or non-profit/profit.
        pub p1: &'a str,
        pub province_name: &'a str,
        pub city_name: &'a str,
        /// 机构码(3 或 4 字符代码,或机构码中文标签),全仓库机构分类唯一真源。 / Institution code (3 or 4 character code, or Chinese label of institution code), the only true source of the whole repository institutional classification.
        pub institution: &'a str,
    }

    pub fn generate_cid_number(input: GenerateCidInput<'_>) -> Result<String, &'static str> {
        let institution_code = genesis::cid::code::institution_code_from_str(input.institution)
            .ok_or("institution must be a registered CID institution code")?;
        let person_level = genesis::cid::code::is_person_code(&institution_code);
        let province_code =
            province_code_by_name(input.province_name).ok_or("province not found in code table")?;
        let city_code = if person_level {
            genesis::cid::generator::RESERVED_PROVINCE_CITY_CODE
        } else {
            city_code_by_name(input.province_name, input.city_name)
                .ok_or("city not found in province code table")?
        };
        let year = u32::try_from(Utc::now().year()).map_err(|_| "UTC year must fit u32")?;

        genesis::cid::generator::generate_cid_number(
            genesis::cid::generator::GenerateCidNumberInput {
                public_key: input.seed,
                p1: input.p1,
                province_code,
                province_name: input.province_name,
                city_code,
                city_name: input.city_name,
                year,
                institution: input.institution,
            },
        )
    }

    #[cfg(test)]
    #[allow(clippy::expect_used, clippy::unwrap_used)]
    mod tests {
        codes_tests!(codes_generator);
    }
}
pub mod model {
    //! CID 行政区 / 选项元数据 DTO(管理员控制台元信息接口使用)。 / CID administrative region / option metadata DTO (administrator console metadata interface use).

    use serde::{Deserialize, Serialize};

    #[derive(Serialize)]
    #[serde(rename_all = "camelCase")]
    pub(crate) struct CidInstitutionCodeItem {
        pub(crate) institution_code: &'static str,
        pub(crate) institution_code_label: &'static str,
    }

    #[derive(Serialize)]
    #[serde(rename_all = "camelCase")]
    pub(crate) struct CidProvinceItem {
        pub(crate) province_name: String,
        pub(crate) province_code: String,
    }

    #[derive(Serialize)]
    #[serde(rename_all = "camelCase")]
    pub(crate) struct CidCityItem {
        pub(crate) city_name: String,
        pub(crate) city_code: String,
    }

    #[derive(Serialize)]
    #[serde(rename_all = "camelCase")]
    pub(crate) struct CidTownItem {
        pub(crate) town_name: String,
        pub(crate) town_code: String,
    }

    #[derive(Serialize)]
    #[serde(rename_all = "camelCase")]
    pub(crate) struct AdminCidMetaOutput {
        pub(crate) institution_options: Vec<CidInstitutionCodeItem>,
        pub(crate) provinces: Vec<CidProvinceItem>,
        pub(crate) all_provinces: Vec<CidProvinceItem>,
        pub(crate) scoped_province_name: Option<String>,
    }

    /// 公开机构码标签表(免登录):前端替代原硬编码 INSTITUTION_CODE_LABEL 的单一真源。 / PUBLIC INSTITUTION CODE LABEL TABLE (LOGIN-FREE): THE FRONT-END REPLACES THE SINGLE TRUE SOURCE OF THE ORIGINAL HARD CODE INSTITUTION_CODE_LABEL.
    #[derive(Serialize)]
    #[serde(rename_all = "camelCase")]
    pub(crate) struct CidLabelsOutput {
        pub(crate) institution_labels: Vec<CidInstitutionCodeItem>,
    }

    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    #[serde(rename_all = "camelCase")]
    pub(crate) struct AdminCidCitiesQuery {
        pub(crate) province_name: String,
    }

    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    #[serde(rename_all = "camelCase")]
    pub(crate) struct AdminCidTownsQuery {
        pub(crate) province_name: String,
        pub(crate) city_code: String,
    }
}

pub use category::InstitutionCategory;
pub use generator::{generate_cid_number, GenerateCidInput};
pub use genesis::cid::code;
pub use genesis::cid::code::AdminLevel;
pub use genesis::cid::number::{parse_cid_number_parts, validate_cid_number_format};

/// 将完整搜索 CID 转成链上规范键，名称和原有片段查询保留原词。 / Canonicalize complete CID searches while preserving name and partial queries.
pub fn canonical_search_cid(keyword: &str) -> Option<String> {
    use genesis::cid::number::{
        validate_cid_number_format, CID_NUMBER_SEGMENT_K3P1C1_LEN, CID_NUMBER_SEGMENT_N9_LEN,
        CID_NUMBER_SEGMENT_R5_LEN, CID_NUMBER_SEGMENT_YEAR_MAX_LEN,
    };
    const CORE_END: usize = CID_NUMBER_SEGMENT_R5_LEN + CID_NUMBER_SEGMENT_K3P1C1_LEN;
    const NUMBER_END: usize = CORE_END + CID_NUMBER_SEGMENT_N9_LEN;
    let keyword = keyword.trim();
    if !keyword.is_ascii() || keyword.len() > NUMBER_END + CID_NUMBER_SEGMENT_YEAR_MAX_LEN + 3 {
        return None;
    }
    let keyword = keyword.to_ascii_uppercase();
    if keyword.contains('-') {
        return validate_cid_number_format(&keyword).ok();
    }
    let region = keyword.get(..CID_NUMBER_SEGMENT_R5_LEN)?;
    let core = keyword.get(CID_NUMBER_SEGMENT_R5_LEN..CORE_END)?;
    let number = keyword.get(CORE_END..NUMBER_END)?;
    let year = keyword.get(NUMBER_END..)?;
    validate_cid_number_format(&format!("{region}-{core}-{number}-{year}")).ok()
}

/// 人员目录只接收完整的公民或居民 CID。
pub fn canonical_person_search_cid(keyword: &str) -> Option<String> {
    canonical_search_cid(keyword).filter(|cid| {
        matches!(
            cid.split('-').nth(1).and_then(|segment| segment.get(..4)),
            Some("CTZN" | "NATP")
        )
    })
}

#[cfg(test)]
#[test]
fn person_cid_search_accepts_case_and_compact_forms() {
    use genesis::cid::number::checksum_char_m1;

    for kind in ["CTZN", "NATP"] {
        let check = checksum_char_m1(&format!("CN220{kind}1000000012026"), true);
        let cid = format!("CN220-{kind}{check}-100000001-2026");
        let compact = cid.replace('-', "");
        for variant in [
            cid.clone(),
            cid.to_ascii_lowercase(),
            compact.clone(),
            compact.to_ascii_lowercase(),
        ] {
            assert_eq!(canonical_person_search_cid(&variant).as_deref(), Some(cid.as_str()));
        }
        assert!(canonical_person_search_cid(&compact[..19]).is_none());
        let wrong_check = if check == '0' { '1' } else { '0' };
        assert!(canonical_person_search_cid(
            &format!("CN220-{kind}{wrong_check}-100000001-2026")
        ).is_none());
    }
    assert!(canonical_person_search_cid("ZS001-FRG07-249474503-2026").is_none());
}

#[cfg(test)]
#[tokio::test]
#[ignore = "需要本机节点和真实人员 CID 测试输入"]
async fn person_cid_search_reads_local_finalized_state() {
    let url = crate::chain_url::chain_ws_url().unwrap();
    assert_eq!(reqwest::Url::parse(&url).unwrap().host_str(), Some("127.0.0.1"));
    let fixture = std::env::var("ONSTATE_LOCAL_PERSON_CID_FIXTURES").unwrap();
    let mut anchor = None;
    let verify_real_name = std::env::var_os("ONSTATE_TEST_EXPECT_REAL_NAME").is_some();
    for (sample, kind) in fixture.split(',').zip(["CTZN", "NATP"]) {
        let compact = sample.replace('-', "");
        let canonical = canonical_person_search_cid(&compact.to_ascii_lowercase()).unwrap();
        assert_eq!(canonical, sample);
        assert_eq!(&canonical[6..10], kind);
        let snapshot = crate::chain_identity::read_citizen_identity_at(&canonical, anchor)
            .await
            .unwrap();
        assert_eq!(snapshot.cid_status, crate::chain_identity::FinalizedCidStatus::Active);
        assert!(snapshot.active_binding().is_some());
        if verify_real_name {
            assert!(snapshot.supports_real_name);
            assert_eq!(snapshot.identity_level(),
                if kind == "CTZN" { Some("ANONYMOUS") } else { Some("REAL_NAME") });
        }
        anchor = Some(snapshot.finalized_block_hash);
    }
    assert_eq!(fixture.split(',').count(), 2);
}

pub fn citizen_region_names(
    province_code: Option<&str>,
    city_code: Option<&str>,
    town_code: Option<&str>,
) -> (Option<String>, Option<String>, Option<String>) {
    let Some(province_code) = province_code.map(str::trim).filter(|code| !code.is_empty()) else {
        return (None, None, None);
    };
    crate::cid::china::area_name_by_codes(province_code, city_code, town_code)
        .map(|(province, city, town)| {
            (
                Some(province.to_string()),
                city.map(str::to_string),
                town.map(str::to_string),
            )
        })
        .unwrap_or((None, None, None))
}
