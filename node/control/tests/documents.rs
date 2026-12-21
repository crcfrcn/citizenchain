//! 验证白皮书与两张图片引用唯一原件及章节顺序。 / Verify that the white paper and the two pictures cite the unique original and chapter order.

use crate::documents::{get_other_tabs_content, get_whitepaper_document};

#[test]
fn bundled_whitepaper_uses_root_source_and_embeds_both_original_images() {
    // 验证命令实际返回完整正文及可解码的原始配图，无须访问网络。 / The verification command actually returns the full text and decodable original map without accessing the network.
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let document = runtime.block_on(get_whitepaper_document()).unwrap();
    let mut expected = include_str!("../../../CitizenChainWhitepaper.md").to_string();
    for (name, svg) in [
        (
            "whitepaper-node-diagram.svg",
            include_str!("../../../assets/icons/whitepaper-node-diagram.svg"),
        ),
        (
            "whitepaper-reserve-architecture.svg",
            include_str!("../../../assets/icons/whitepaper-reserve-architecture.svg"),
        ),
    ] {
        let reference = format!("./assets/icons/{name}");
        assert!(expected.contains(&reference));
        // 按原文位置逐张解码，防止只内嵌其中一张。 / Decode one by one according to the position of the original text to prevent only one of them from being embedded.
        let prefix = expected.split(&reference).next().unwrap();
        let actual = &document.markdown[prefix.len()..];
        assert!(actual.starts_with("data:image/svg+xml,"));
        let encoded = actual["data:image/svg+xml,".len()..]
            .split('"')
            .next()
            .unwrap();
        let decoded: Vec<u8> = encoded
            .as_bytes()
            .chunks_exact(3)
            .map(|part| {
                assert_eq!(part[0], b'%');
                u8::from_str_radix(std::str::from_utf8(&part[1..]).unwrap(), 16).unwrap()
            })
            .collect();
        assert_eq!(decoded, svg.as_bytes());
        expected = expected.replacen(&reference, &format!("data:image/svg+xml,{encoded}"), 1);
    }
    assert_eq!(document.markdown, expected);
    assert!(!document.markdown.contains("./assets/icons/whitepaper-"));
    assert!(get_other_tabs_content()
        .unwrap()
        .tabs
        .iter()
        .all(|tab| tab.key != "whitepaper"));
}

#[test]
fn chapter_five_matches_current_module_groups() {
    let source = include_str!("../../../CitizenChainWhitepaper.md");
    let headings: Vec<_> = source
        .lines()
        .filter(|line| line.starts_with("## 5."))
        .collect();
    let groups = [
        "Genesis", "vote", "govern", "public", "entity", "issuance", "trade", "other",
    ];
    assert_eq!(headings.len(), groups.len());
    for (index, (heading, name)) in headings.iter().zip(groups).enumerate() {
        let number = index + 1;
        assert!(heading.starts_with(&format!("## 5.{number}.")));
        assert!(heading.contains(&format!(">5.{number}. {name}</span>")));
    }
    for line in source.lines().map(str::trim).filter(|line| line.starts_with('#') || line.starts_with('[')) {
        for title in ["协议基础库", "量子签名", "链上兑换"] {
            assert!(!line.contains(title), "旧目录或标题残留：{line}");
        }
    }
    assert!(source.contains("[8.6. 公民付](#86公民付)"));
    let exchange = source
        .split_once("### 5.7.4.跨链交易")
        .unwrap().1
        .split_once("### 5.7.5.公民付")
        .unwrap().0;
    assert!(exchange.contains("AssetConversion（29号）"));
}

#[test]
fn whitepaper_contents_match_body_headings_and_anchors() {
    use std::collections::HashSet;
    let source = include_str!("../../../CitizenChainWhitepaper.md");
    let (contents, body) = source.split_once("\n****\n").unwrap();
    let heading_id = |text: &str| -> String {
        text.split_whitespace()
            .map(|word| word.chars().filter(|ch| ch.is_alphanumeric() || *ch == '-').collect::<String>())
            .collect::<Vec<_>>()
            .join("-")
            .to_lowercase()
    };
    let headings: Vec<_> = body.lines().filter_map(|line| {
        let (prefix, text) = line.split_once(' ')?;
        if !matches!(prefix, "##" | "###") {
            return None;
        }
        Some(text.split_once("<br>").unwrap().0)
    }).collect();
    let links: Vec<_> = contents.lines().filter_map(|line| {
        let (label, fragment) = line.trim().strip_prefix('[')?.split_once("](#")?;
        Some((label, fragment.strip_suffix(')').unwrap()))
    }).collect();
    assert_eq!(links.len(), headings.len(), "目录漏收或多收正文小节");

    let mut ids = HashSet::new();
    for ((label, fragment), heading) in links.into_iter().zip(headings) {
        let label_without_spaces: String = label.chars().filter(|ch| !ch.is_whitespace()).collect();
        let heading_without_spaces: String = heading.chars().filter(|ch| !ch.is_whitespace()).collect();
        assert_eq!(label_without_spaces, heading_without_spaces, "目录标题或顺序不符");
        assert_eq!(fragment, heading_id(heading), "目录锚点不符：{label}");
        assert!(ids.insert(fragment), "重复目录锚点：{fragment}");
    }

    let mut explicit_ids = HashSet::new();
    for line in body.lines() {
        if let Some(id) = line.trim().strip_prefix("<a id=\"").and_then(|tag| tag.strip_suffix("\"></a>")) {
            assert!(ids.contains(id), "正文保留了无对应小节的旧锚点：{id}");
            assert!(explicit_ids.insert(id), "重复正文锚点：{id}");
        }
    }
}

#[test]
fn personal_belongs_to_other_and_entitybase_has_no_independent_state() {
    let source = include_str!("../../../CitizenChainWhitepaper.md");
    let manifest = include_str!("../../../runtime/Cargo.toml");
    // 白皮书归属同时核对真实模块声明，防止个人多签重新进入实体模组。 / The white paper belongs to and checks the real module statement at the same time to prevent individuals from re-entering the entity module.
    for (name, path, heading) in [
        ("entitybase", "entity/entitybase", "5.5.1.实体基础库"),
        ("personal", "other/personal", "5.8.3.个人多签"),
    ] {
        let declaration = manifest
            .lines()
            .find(|line| line.starts_with(&format!("{name} = {{")))
            .unwrap();
        assert!(declaration.contains(&format!("path = \"{path}\"")));
        assert!(source.contains(&format!("### {heading}<br>")));
    }
    let entity = source
        .split("## 5.5.实体模组")
        .nth(1)
        .unwrap()
        .split("## 5.6.发行模组")
        .next()
        .unwrap();
    assert!(!entity.contains("personal"));
    assert!(entity.contains("不独立保存链上业务状态，也不提供独立交易入口"));
    let other = source
        .split("## 5.8.其他模组")
        .nth(1)
        .unwrap()
        .split("# 6.节点程序")
        .next()
        .unwrap();
    assert!(other.contains("### 5.8.3.个人多签"));
    assert!(other.contains("不以取得公民 CID 为创建或参与条件"));
    assert!(other.contains("neither creation nor participation requires a citizen CID"));
}

#[test]
fn whitepaper_keeps_current_fixed_offices_and_excludes_retired_groups() {
    let source = include_str!("../../../CitizenChainWhitepaper.md");
    for retired in [
        "省专员",
        "admins",
        "personaladmin",
        "privateadmin",
        "publicadmin",
        "personalentity",
        "PROVINCE_COMMISSIONER_",
    ] {
        assert!(!source.contains(retired), "旧名称残留：{retired}");
    }
    for role in [
        "国家储委会委员",
        "省储委会委员",
        "省储行董事",
        "联邦注册局专员",
        "市注册局专员",
        "系统管理员",
        "账户管理员",
        "首席大法官",
        "护宪大法官",
    ] {
        assert!(source.contains(role), "岗位称谓缺失：{role}");
    }
}
