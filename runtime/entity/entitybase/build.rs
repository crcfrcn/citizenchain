//! 校验固定岗位表并生成静态数据。 / Validate fixed roles and generate static data.

use serde::de::{self, MapAccess, Visitor};
use serde::{Deserialize, Deserializer};
use std::{
    collections::{BTreeMap, BTreeSet},
    fmt,
    fmt::Write,
    fs,
    path::PathBuf,
};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Catalog {
    common: Common,
    government: Section,
    judiciary: Section,
    legislature: Section,
    oversight: Section,
    education: Section,
    reserves: Section,
    institution_overrides: Group,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Common {
    comment: String,
    roles: Vec<Role>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Section {
    comment: String,
    groups: Vec<Group>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Group {
    comment: String,
    #[serde(default)]
    by_institution_code: Vec<InstitutionRoles>,
    #[serde(default)]
    by_institution_cid: Groups,
    #[serde(default)]
    joint_meeting: Vec<Role>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct InstitutionRoles {
    institution_codes: Vec<String>,
    roles: Vec<Role>,
}

#[derive(Default)]
struct Groups(BTreeMap<String, Vec<Role>>);

impl<'de> Deserialize<'de> for Groups {
    fn deserialize<D: Deserializer<'de>>(source: D) -> Result<Self, D::Error> {
        struct GroupVisitor;
        impl<'de> Visitor<'de> for GroupVisitor {
            type Value = Groups;

            fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                formatter.write_str("an object mapping institution selectors to role lists")
            }

            fn visit_map<M: MapAccess<'de>>(self, mut input: M) -> Result<Groups, M::Error> {
                let mut groups = BTreeMap::new();
                while let Some((selector, roles)) = input.next_entry::<String, Vec<Role>>()? {
                    if groups.contains_key(&selector) {
                        return Err(de::Error::custom(format!("duplicate selector {selector}")));
                    }
                    groups.insert(selector, roles);
                }
                Ok(Groups(groups))
            }
        }
        source.deserialize_map(GroupVisitor)
    }
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
enum RoleClass {
    System,
    MutualElection,
    PopularElection,
    Appointment,
}

#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct Role {
    role_code: String,
    class: Option<RoleClass>,
    seats: Seats,
    #[serde(deserialize_with = "Deserialize::deserialize")]
    selection_method: Option<SelectionMethod>,
    role_name: String,
    role_name_zh: String,
    role_name_en: String,
}

#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct Seats {
    min: u32,
    max: SeatLimit,
    #[serde(default)]
    allow_vacancy: bool,
    allocation: Option<SeatAllocation>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
enum SeatAllocation {
    OnePerTown,
    OnePerCity,
    PopulationPerCity,
    PopulationPerTown,
    NationalEducationRepresentation,
    UniversityConstituencies,
    SchoolConstituencies,
}

#[derive(Clone, Deserialize)]
#[serde(untagged)]
enum SeatLimit {
    Fixed(u32),
    RuntimeCapacity(()),
}

impl Seats {
    fn maximum(&self) -> Option<u32> {
        match self.max {
            SeatLimit::Fixed(seats) => Some(seats),
            SeatLimit::RuntimeCapacity(()) => None,
        }
    }
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
enum SelectionMethod {
    Registry,
    NominationAppointment,
    InstitutionAndRegistry,
    PopularElection,
    MutualElection,
    IndirectElection,
    ConstituencyElection,
    ExOfficio,
    InstitutionGovernance,
}

fn validate_roles<'a>(selector: &str, roles: &'a [Role], existing: &mut BTreeSet<&'a str>) {
    for role in roles {
        let code = role.role_code.as_str();
        assert!(
            !code.is_empty()
                && code.len() <= 64
                && code
                    .bytes()
                    .all(|byte| byte.is_ascii_uppercase() || byte.is_ascii_digit() || byte == b'_'),
            "roles.json: invalid role code {code:?} in {selector}"
        );
        assert!(
            existing.insert(code),
            "roles.json: duplicate role {code} in {selector}"
        );
        assert!(
            role.seats
                .maximum()
                .is_none_or(|max| max > 0 && role.seats.min <= max),
            "roles.json: invalid seat range for {selector}/{code}"
        );
        for name in [&role.role_name, &role.role_name_zh, &role.role_name_en] {
            assert!(
                !name.is_empty()
                    && name.len() <= 128
                    && name.trim() == name
                    && !name.chars().any(char::is_control),
                "roles.json: invalid name for {selector}/{code}"
            );
        }
    }
}

fn validate_comment(comment: &str) {
    let (zh, en) = comment.split_once(" / ").expect("roles.json: comment must be Chinese / English");
    assert!(
        zh.chars().any(|c| matches!(c, '\u{4e00}'..='\u{9fff}')) && en.is_ascii() && !en.trim().is_empty(),
        "roles.json: comment must be Chinese / English"
    );
}

fn validate(common_roles: &[Role], by_code: &Groups, by_cid: &Groups, joint_meeting: &[Role]) {
    let mut common = BTreeSet::new();
    validate_roles("common", common_roles, &mut common);
    validate_roles("joint_meeting", joint_meeting, &mut BTreeSet::new());
    for (code, roles) in &by_code.0 {
        assert!(
            (3..=4).contains(&code.len()) && code.bytes().all(|byte| byte.is_ascii_uppercase()),
            "roles.json: invalid institution code {code}"
        );
        validate_roles(code, roles, &mut common.clone());
    }
    for (cid, roles) in &by_cid.0 {
        let parts: Vec<_> = cid.split('-').collect();
        assert!(
            parts.iter().map(|part| part.len()).eq([5, 5, 9, 4])
                && parts.iter().all(|part| part
                    .bytes()
                    .all(|byte| byte.is_ascii_uppercase() || byte.is_ascii_digit())),
            "roles.json: invalid institution CID {cid}"
        );
        let mut combined = common.clone();
        for (code, inherited) in &by_code.0 {
            if parts[1].starts_with(code) {
                combined.extend(inherited.iter().map(|role| role.role_code.as_str()));
            }
        }
        validate_roles(cid, roles, &mut combined);
    }
}

fn write_roles(output: &mut String, roles: &[Role]) {
    writeln!(output, "&[").unwrap();
    for role in roles {
        let min = role.seats.min;
        let max = role.seats.maximum();
        let allow_vacancy = role.seats.allow_vacancy;
        let selection_method = match role.selection_method.as_ref() {
            Some(method) => format!("Some(SelectionMethod::{method:?})"),
            None => String::from("None"),
        };
        let allocation = match role.seats.allocation.as_ref() {
            Some(rule) => format!("Some(SeatAllocation::{rule:?})"),
            None => String::from("None"),
        };
        let class = role.class.as_ref().map_or_else(|| "None".to_owned(), |value| format!("Some(RoleClass::{value:?})"));
        let code = &role.role_code;
        writeln!(output,
            "    RoleSpec {{ role_code: ROLE_TEXT_{code}, class: {class}, seats: SeatRange {{ min: {min}, max: {max:?}, allow_vacancy: {allow_vacancy} }}, seat_allocation: {allocation}, selection_method: {selection_method}, role_name: {:?}, role_name_zh: {:?}, role_name_en: {:?} }},",
            role.role_name, role.role_name_zh, role.role_name_en,
        ).unwrap();
    }
    write!(output, "]").unwrap();
}

fn insert_groups(target: &mut Groups, source: Groups) {
    for (selector, roles) in source.0 {
        assert!(target.0.insert(selector.clone(), roles).is_none(), "roles.json: duplicate selector {selector}");
    }
}

fn main() {
    let source = "../../genesis/gold/roles.json";
    println!("cargo:rerun-if-changed={source}");
    let catalog: Catalog = serde_json::from_slice(&fs::read(source).expect("read roles.json"))
        .expect("parse roles.json");
    validate_comment(&catalog.common.comment);
    let mut by_code = Groups::default();
    let mut by_cid = Groups::default();
    let mut joint_meeting = Vec::new();
    for (name, section) in [
        ("government", catalog.government), ("judiciary", catalog.judiciary),
        ("legislature", catalog.legislature), ("oversight", catalog.oversight),
        ("education", catalog.education), ("reserves", catalog.reserves),
    ] {
        validate_comment(&section.comment);
        for group in section.groups {
            validate_comment(&group.comment);
            for entry in group.by_institution_code {
                assert!(!entry.institution_codes.is_empty(), "roles.json: institution roles need an institution code");
                for code in entry.institution_codes {
                    assert!(by_code.0.insert(code.clone(), entry.roles.clone()).is_none(),
                        "roles.json: duplicate selector {code}");
                }
            }
            insert_groups(&mut by_cid, group.by_institution_cid);
            if !group.joint_meeting.is_empty() {
                assert!(name == "reserves" && joint_meeting.is_empty(), "roles.json: duplicate or misplaced joint meeting");
                joint_meeting = group.joint_meeting;
            }
        }
    }
    let overrides = catalog.institution_overrides;
    validate_comment(&overrides.comment);
    assert!(overrides.by_institution_code.is_empty() && overrides.joint_meeting.is_empty(),
        "roles.json: institution overrides require an exact CID");
    insert_groups(&mut by_cid, overrides.by_institution_cid);
    validate(&catalog.common.roles, &by_code, &by_cid, &joint_meeting);

    let role_codes: BTreeSet<_> = catalog
        .common
        .roles
        .iter()
        .chain(&joint_meeting)
        .chain(by_code.0.values().flatten())
        .chain(by_cid.0.values().flatten())
        .map(|role| role.role_code.as_str())
        .collect();
    let mut output = String::new();
    for code in role_codes {
        writeln!(output, "const ROLE_TEXT_{code}: &str = {code:?};").unwrap();
        writeln!(output, "pub const ROLE_CODE_{code}: &[u8] = ROLE_TEXT_{code}.as_bytes();").unwrap();
    }
    output.push_str("pub const COMMON: &[RoleSpec] = ");
    write_roles(&mut output, &catalog.common.roles);
    output.push_str(";\npub const RESERVE_JOINT_MEETING: &[RoleSpec] = ");
    write_roles(&mut output, &joint_meeting);
    output.push_str(";\nconst BY_CODE: &[(InstitutionCode, &[RoleSpec])] = &[\n");
    for (code, roles) in &by_code.0 {
        let mut key = [0u8; 4];
        key[..code.len()].copy_from_slice(code.as_bytes());
        write!(output, "({key:?}, ").unwrap();
        write_roles(&mut output, roles);
        output.push_str("),\n");
    }
    output.push_str("];\nconst BY_CID: &[(&[u8], &[RoleSpec])] = &[\n");
    for (cid, roles) in &by_cid.0 {
        write!(output, "(b{cid:?}, ").unwrap();
        write_roles(&mut output, roles);
        output.push_str("),\n");
    }
    output.push_str("];\n");
    let path = PathBuf::from(std::env::var_os("OUT_DIR").expect("Cargo OUT_DIR"));
    fs::write(path.join("catalog.rs"), output).expect("write catalog.rs");
}
