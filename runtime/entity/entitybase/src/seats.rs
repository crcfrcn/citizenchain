//! 确定机构法定席位上限，人口由链上身份统计提供。

use crate::roles::{ACCOUNT_ADMINISTRATOR, SYSTEM_ADMINISTRATOR};
use genesis::cid::{country::area::{for_city_towns, for_province_cities}, number::cid_scope_codes};

pub const SYSTEM_LIMIT: u32 = match SYSTEM_ADMINISTRATOR.seats.max {
    Some(limit) => limit, None => panic!("系统管理员必须指定席位上限"),
};
pub const ACCOUNT_LIMIT: u32 = match ACCOUNT_ADMINISTRATOR.seats.max {
    Some(limit) => limit, None => panic!("账户管理员必须指定席位上限"),
};

/// 人口为具有可核验居住行政区的已注册公民数。缺少可用统计时返回空值。
pub trait Population {
    fn city(province: &[u8; 2], city: &[u8; 3]) -> Option<u64>;
    fn town(province: &[u8; 2], city: &[u8; 3], town: &[u8; 3]) -> Option<u64>;
}

impl Population for () {
    fn city(_: &[u8; 2], _: &[u8; 3]) -> Option<u64> { None }
    fn town(_: &[u8; 2], _: &[u8; 3], _: &[u8; 3]) -> Option<u64> { None }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum DistrictSeats {
    CityCouncil,
    ProvincialSenate,
    ProvincialHouse,
    CityLegislature,
}

fn district_role(code: &[u8; 4], role: &[u8]) -> Option<DistrictSeats> {
    match (code, role) {
        (b"CSLF", b"COMMITTEE_MEMBER") => Some(DistrictSeats::CityCouncil),
        (b"PSN\0", b"SENATOR") => Some(DistrictSeats::ProvincialSenate),
        (b"PRP\0", b"REPRESENTATIVE") => Some(DistrictSeats::ProvincialHouse),
        (b"CLEG", b"COMMITTEE_MEMBER") => Some(DistrictSeats::CityLegislature),
        _ => None,
    }
}

/// 只识别具有辖区席位的固定岗位，避免同名岗位受到影响。
pub fn district_spec(cid: &[u8]) -> Option<&'static crate::roles::RoleSpec> {
    let parts = genesis::cid::number::parse_cid_number_parts_bytes(cid).ok()?;
    crate::roles::by_institution_code(parts.institution).iter()
        .find(|role| district_role(&parts.institution, role.role_code.as_bytes()).is_some())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SeatLimit {
    Other,
    Unknown,
    Known(u32),
}

fn population_seats(population: u64, unit: u64) -> u32 {
    3 + (population.saturating_sub(unit) / unit).min(4) as u32
}

/// 市自治会、省参议会按辖区个数计算。省众议会、市立法会累加各辖区的人口席位。
pub fn limit<P: Population>(cid: &[u8], role: &[u8]) -> SeatLimit {
    if role == SYSTEM_ADMINISTRATOR.role_code.as_bytes() {
        return SeatLimit::Known(SYSTEM_LIMIT);
    }
    if role == ACCOUNT_ADMINISTRATOR.role_code.as_bytes() {
        return SeatLimit::Known(ACCOUNT_LIMIT);
    }
    let Ok(parts) = genesis::cid::number::parse_cid_number_parts_bytes(cid) else {
        return SeatLimit::Other;
    };
    let Some(rule) = district_role(&parts.institution, role) else { return SeatLimit::Other; };
    let Ok((province, city)) = cid_scope_codes(cid) else { return SeatLimit::Unknown; };
    let mut total = Some(0u32);
    let known_scope = match rule {
        DistrictSeats::ProvincialSenate | DistrictSeats::ProvincialHouse => {
            for_province_cities(&province, |city| {
                total = total.and_then(|seats| {
                    let extra = if rule == DistrictSeats::ProvincialSenate { 1 } else {
                        population_seats(P::city(&province, &city)?, 1_000_000)
                    };
                    seats.checked_add(extra)
                });
            })
        }
        DistrictSeats::CityCouncil | DistrictSeats::CityLegislature => {
            let mut r5 = [0; 5];
            r5[..2].copy_from_slice(&province);
            r5[2..].copy_from_slice(&city);
            for_city_towns(&r5, |town| {
                total = total.and_then(|seats| {
                    let extra = if rule == DistrictSeats::CityCouncil { 1 } else {
                        population_seats(P::town(&province, &city, &town)?, 100_000)
                    };
                    seats.checked_add(extra)
                });
            })
        }
    };
    match (known_scope, total) {
        (true, Some(seats)) => SeatLimit::Known(seats),
        _ => SeatLimit::Unknown,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Census;
    impl Population for Census {
        fn city(_: &[u8;2], _: &[u8;3]) -> Option<u64> { Some(2_000_000) }
        fn town(_: &[u8;2], _: &[u8;3], _: &[u8;3]) -> Option<u64> { Some(500_000) }
    }

    fn cid(code:&str) -> alloc::string::String {
        use genesis::cid::generator::{generate_cid_number, GenerateCidNumberInput};
        generate_cid_number(GenerateCidNumberInput {
            public_key:code,p1:"0",province_code:"GD",province_name:"广东省",
            city_code:"001",city_name:"荔湾市",year:2026,institution:code,
        }).unwrap()
    }

    #[test]
    fn seats_accumulate_only_the_institutions_own_districts() {
        let mut towns = 0u32;
        assert!(for_city_towns(b"GD001", |_| towns += 1));
        let mut cities = 0u32;
        assert!(for_province_cities(b"GD", |_| cities += 1));
        assert!(towns > 0 && cities > 0);
        assert_eq!(limit::<()>(cid("CSLF").as_bytes(), b"COMMITTEE_MEMBER"),SeatLimit::Known(towns));
        assert_eq!(limit::<()>(cid("PSN").as_bytes(), b"SENATOR"),SeatLimit::Known(cities));
        assert_eq!(limit::<Census>(cid("CLEG").as_bytes(), b"COMMITTEE_MEMBER"),SeatLimit::Known(towns*7));
        assert_eq!(limit::<Census>(cid("PRP").as_bytes(), b"REPRESENTATIVE"),SeatLimit::Known(cities*4));
        assert_eq!(limit::<()>(cid("CLEG").as_bytes(), b"COMMITTEE_MEMBER"),SeatLimit::Unknown);
        assert_eq!(limit::<()>(cid("PRP").as_bytes(), b"REPRESENTATIVE"),SeatLimit::Unknown);
        assert_eq!(limit::<()>(cid("TSLF").as_bytes(), b"COMMITTEE_MEMBER"),SeatLimit::Other);
    }

    #[test]
    fn population_boundaries_follow_the_constitution() {
        for unit in [100_000, 1_000_000] {
            assert_eq!(population_seats(0, unit), 3);
            assert_eq!(population_seats(2 * unit - 1, unit), 3);
            assert_eq!(population_seats(2 * unit, unit), 4);
            assert_eq!(population_seats(5 * unit - 1, unit), 6);
            assert_eq!(population_seats(5 * unit, unit), 7);
            assert_eq!(population_seats(u64::MAX, unit), 7);
        }
    }
}
