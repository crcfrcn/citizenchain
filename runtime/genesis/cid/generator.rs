//! 确定 CID 号码字节格式，时间、UUID 和查重由注册局负责。 / Define CID number bytes. The registry supplies time, UUIDs, and collision checks.

use alloc::{format, string::String};

use sp_crypto_hashing::blake2_256;

use crate::cid::{
    code::{self, ProfitPolicy},
    number::{checksum_char_m1, checksum_char_mod36},
};

/// 省级保留市码。 / Reserved city number for provincial scope.
pub const RESERVED_PROVINCE_CITY_CODE: &str = "000";

pub struct GenerateCidNumberInput<'a> {
    pub public_key: &'a str,
    /// 可变或继承盈利策略的输入。 / Profit input for variable or inherited policies.
    pub p1: &'a str,
    /// 两位省码。 / Two-character province code.
    pub province_code: &'a str,
    /// 用于 N9 哈希的省名。 / Province name for the N9 hash.
    pub province_name: &'a str,
    /// 三位市码。 / Three-character city code.
    pub city_code: &'a str,
    /// 用于 N9 哈希的市名。 / City name for the N9 hash.
    pub city_name: &'a str,
    /// UTC 年份，十进制至少四位。 / UTC year, written with at least four decimal digits.
    pub year: u32,
    /// 机构码或简称。 / Institution code or short name.
    pub institution: &'a str,
}

fn hash_text(input: &str) -> u32 {
    let digest = blake2_256(input.as_bytes());
    let mut out = [0_u8; 4];
    out.copy_from_slice(&digest[..4]);
    u32::from_le_bytes(out)
}

/// 取 BLAKE2-256 的前八字节作小端 u64。 / Read the first eight BLAKE2-256 bytes as little-endian u64.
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
    // 哈希、校验和与显示共用四位补零年份文本。 / Hashing, checksums, and display share the year padded to four digits.
    let year = format!("{:04}", input.year);

    let institution_code = code::institution_code_from_str(input.institution)
        .ok_or("institution must be a registered CID institution code")?;
    if institution_code == code::PMUL {
        return Err("personal multisig (PMUL) has no cid number");
    }

    // 机构码决定盈利规则。 / The institution code determines the profit policy.
    let profit = match code::profit_policy(&institution_code) {
        Some(ProfitPolicy::NonProfit) => false,
        Some(ProfitPolicy::Profit) => true,
        Some(ProfitPolicy::Variable | ProfitPolicy::InheritParent) => resolve_profit(input.p1)?,
        None => return Err("institution profit policy missing"),
    };

    let code_str =
        code::institution_code_text(&institution_code).ok_or("institution code text missing")?;

    // 个人号段由公钥、类型和年份派生，碰撞由注册局处理。 / Derive person serial numbers from key, type, and year. The registry handles collisions.
    // R5 为国家码加高三位，N9 为低九位。 / R5 contains the country code and top three digits. N9 contains the remaining nine.
    let (r5, n9) = if code::is_person_code(&institution_code) {
        let number =
            hash_u64(&format!("{}|{}|{}", input.public_key, code_str, year)) % 1_000_000_000_000;
        let high3 = number / 1_000_000_000; // 高三位 / Top three digits
        let low9 = number % 1_000_000_000;
        (
            format!("{}{high3:03}", code::COUNTRY_ENTRY.properties.country_code),
            format!("{low9:09}"),
        )
    } else {
        // 机构 R5 由省码和市码组成。 / Institution R5 combines province and city codes.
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
        // N9 有十亿个取值，碰撞由注册局处理。 / N9 has one billion values. The registry handles collisions.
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
