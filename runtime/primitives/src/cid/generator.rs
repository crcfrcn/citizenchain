//! CID 号核心生成协议。 / CID number core generation protocol.
//! 这里只处理字节协议;SQLite、时间、UUID 和查重由 registry 负责。 / Only byte protocols are handled here; registry is responsible for SQLite, time, UUID and weight check.

use alloc::{format, string::String};

use sp_crypto_hashing::blake2_256;

use crate::cid::{
    code::{self, ProfitPolicy},
    number::{checksum_char_m1, checksum_char_mod36},
};

/// 个人主体公开编码只精确到省。 / The public code of the individual subject is only accurate to the province.
pub const RESERVED_PROVINCE_CITY_CODE: &str = "000";

pub struct GenerateCidNumberInput<'a> {
    pub public_key: &'a str,
    /// 可变/继承盈利策略读取的 0/1 输入。 / 0/1 input of variable/inheritance profit strategy reading.
    pub p1: &'a str,
    /// 两位省行政区代码。 / Two provincial administrative codes.
    pub province_code: &'a str,
    /// 省行政区名称,N9 hash 使用。 / Provincial administrative region name, N9 hash use.
    pub province_name: &'a str,
    /// 三位市行政区代码。 / Three city administrative district codes.
    pub city_code: &'a str,
    /// 市行政区名称,N9 hash 使用。 / City administrative district name, N9 hash use.
    pub city_name: &'a str,
    /// UTC 生成年份；编码为至少四位十进制，超过 9999 后自然扩展，最大为 u32::MAX。 / UTC generation year; the code is at least four-digit decimal, and it expands naturally after exceeding 9999, with a maximum of u32::MAX.
    pub year: u32,
    /// 机构码或机构简称。 / Agency code or abbreviation of institution.
    pub institution: &'a str,
}

fn hash_text(input: &str) -> u32 {
    let digest = blake2_256(input.as_bytes());
    let mut out = [0_u8; 4];
    out.copy_from_slice(&digest[..4]);
    u32::from_le_bytes(out)
}

/// 公民号段用:blake2_256 前 8 字节小端 → u64,承载 12 位十进制号段(1e12/年)。 / Citizen segment: blake2_256 first 8-byte small end → u64, carrying 12-bit decimal segment (1e12/year).
fn hash_u64(input: &str) -> u64 {
    let digest = blake2_256(input.as_bytes());
    let mut out = [0_u8; 8];
    out.copy_from_slice(&digest[..8]);
    u64::from_le_bytes(out)
}

fn resolve_profit(p1: &str) -> Result<bool, &'static str> {
    match p1.trim() {
        "0" | "非盈利" => Ok(false),
        "1" | "盈利" => Ok(true),
        _ => Err("p1 must be 0/1 for variable/inherit institution code"),
    }
}

fn valid_ascii_code(value: &str, len: usize) -> bool {
    value.len() == len
        && value
            .bytes()
            .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit())
}

pub fn generate_cid_number(input: GenerateCidNumberInput<'_>) -> Result<String, &'static str> {
    if input.public_key.trim().is_empty() || input.institution.trim().is_empty() {
        return Err("public_key, institution are required");
    }
    // 哈希、校验和及显示共用同一文本，保留包括 0000～0999 在内的旧四位年份字节。 / Hash, checksum and display share the same text, retaining the old four-digit year bytes including 0000 to 0999.
    let year = format!("{:04}", input.year);

    let institution_code = code::institution_code_from_str(input.institution)
        .ok_or("institution must be a registered CID institution code")?;
    if institution_code == code::PMUL {
        return Err("personal multisig (PMUL) has no cid number");
    }

    // 盈利属性由机构码策略决定。 / Profit attributes are determined by the institutional code strategy.
    let profit = match code::profit_policy(&institution_code) {
        Some(ProfitPolicy::NonProfit) => false,
        Some(ProfitPolicy::Profit) => true,
        Some(ProfitPolicy::Variable | ProfitPolicy::InheritParent) => resolve_profit(input.p1)?,
        None => return Err("institution profit policy missing"),
    };

    let code_str =
        code::institution_code_text(&institution_code).ok_or("institution code text missing")?;

    // 人主体(公民 CTZN / 居民 NATP / 智能人 SMTP)去地域化:R5 = 本国国家码 + 号码高 3 位, / Human subject (citizen CTZN / resident NATP / intelligent person SMTP) de-regionalization: R5 = the selected national code plus three high number digits,
    // N9 = 号码低 9 位。号段容量 = 12 位十进制 = 1e12/年(不占省/市码,国家前缀与机构天然分流)。 / N9 = The number is 9 digits lower. Segment capacity = 12-bit decimal system = 1e12/year (not occupying provincial/city code, the national prefix separates people from institutions).
    // 人与机构的 CID 生成方式彻底分开:人只吃公钥/码/年,不吃省市;撞号仅由桶数 1e12 决定, / The CID generation method of people and institutions is completely separated: people only eat public key/code/year, not provinces and cities; the collision number is only determined by the number of barrels 1e12,
    // 由 registry nonce 探测吸收。 / Detect and absorb by registry nonce.
    let (r5, n9) = if code::is_person_code(&institution_code) {
        let number =
            hash_u64(&format!("{}|{}|{}", input.public_key, code_str, year)) % 1_000_000_000_000;
        let high3 = number / 1_000_000_000; // 0..=999
        let low9 = number % 1_000_000_000;
        (
            format!("{}{high3:03}", code::COUNTRY_ENTRY.properties.country_code),
            format!("{low9:09}"),
        )
    } else {
        // 机构:R5 = 省码 + 市码。 / Organization: R5 = provincial code + city code.
        if input.province_code.trim().is_empty()
            || input.province_name.trim().is_empty()
            || input.city_name.trim().is_empty()
        {
            return Err("province_code, province_name, city_name are required");
        }
        if !valid_ascii_code(input.province_code, 2) {
            return Err("province_code must be 2 uppercase ascii chars");
        }
        if !valid_ascii_code(input.city_code, 3) {
            return Err("city_code must be 3 uppercase ascii chars");
        }
        // 同一分类四元组共享 10 亿 n9 桶;碰撞由 registry 处理。 / The same classification four-tuple shares a billion n9 buckets; the registry handles collisions.
        let n9 = format!(
            "{:09}",
            (hash_text(&format!(
                "{}|{}|{}|{}|{}",
                input.public_key, code_str, input.province_name, input.city_name, year
            )) as usize)
                % 1_000_000_000
        );
        (format!("{}{}", input.province_code, input.city_code), n9)
    };

    if code::is_three_char_code(&institution_code) {
        let profit_char = if profit { "1" } else { "0" };
        let payload = format!("{r5}{code_str}{profit_char}{n9}{year}");
        let c = checksum_char_mod36(&payload);
        Ok(format!("{r5}-{code_str}{profit_char}{c}-{n9}-{year}"))
    } else {
        let payload = format!("{r5}{code_str}{n9}{year}");
        let m1 = checksum_char_m1(&payload, profit);
        Ok(format!("{r5}-{code_str}{m1}-{n9}-{year}"))
    }
}
