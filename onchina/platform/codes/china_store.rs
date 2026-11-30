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

use primitives::cid::code as chain_code;

use super::model::{CityDivision, ProvinceDivision, TownDivision};

const CHINA_DB_DEV_PATH: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/codes/china.sqlite");

static CHINA_DB_PATH: OnceLock<PathBuf> = OnceLock::new();
static CHINA_SQLITE_HASH_CACHE: OnceLock<String> = OnceLock::new();
static PROVINCE_CACHE: OnceLock<&'static [ProvinceDivision]> = OnceLock::new();

fn leak_text(value: String) -> &'static str {
    Box::leak(value.into_boxed_str())
}

fn china_db_path() -> &'static Path {
    CHINA_DB_PATH.get_or_init(|| {
        // 行政区以开发库 `onchina/platform/codes/china.sqlite` 为权威源。 / The administrative region takes the development library `onchina/platform/codes/china.sqlite` as the authoritative source.
        // 生产环境只允许通过 ONCHINA_CHINA_DB 指向随包只读 SQLite,不得在运行中复制或改写。 / The production environment is only allowed to point to the read-only SQLite with the package through ONCHINA_CHINA_DB, and cannot be copied or rewritten during operation.
        if let Some(raw) = std::env::var("ONCHINA_CHINA_DB")
            .ok()
            .map(|value| value.trim().to_string())
            .filter(|value| !value.is_empty())
        {
            return PathBuf::from(raw);
        }
        let dev = PathBuf::from(CHINA_DB_DEV_PATH);
        if dev.exists() {
            return dev;
        }
        panic!("ONCHINA_CHINA_DB must point to the packaged read-only china.sqlite")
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
        "china.sqlite 省级行政区数量必须与 primitives code.rs 一致",
    );
    for (idx, (province_code, province_name)) in rows.iter().enumerate() {
        let expected = chain_code::PROVINCE_CODE_INFOS[idx];
        let expected_code =
            chain_code::province_code_text(&expected.province_code).expect("province code ascii");
        assert_eq!(
            province_code, expected_code,
            "china.sqlite 省级行政区代码必须与 primitives code.rs 一致",
        );
        assert_eq!(
            province_name, expected.province_name,
            "china.sqlite 省级行政区名称必须与 primitives code.rs 一致",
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
#[path = "../tests/codes_china_store.rs"]
mod tests;
