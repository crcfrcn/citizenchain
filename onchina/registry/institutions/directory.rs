//! 全国最终确认公开机构目录。机构档案始终由本节点数据库单独管理。

use onchina::chain_runtime::InstitutionDirectoryEntry;
use std::collections::{BTreeSet, HashMap};
use std::sync::{LazyLock, RwLock};
use std::time::Duration;

#[derive(Default)]
struct Directory {
    entries: HashMap<String, InstitutionDirectoryEntry>,
    names: HashMap<String, BTreeSet<String>>,
}

impl Directory {
    fn new(entries: Vec<InstitutionDirectoryEntry>) -> Self {
        let mut result = Self::default();
        for entry in entries {
            for name in entry.names.iter().filter(|name| !name.is_empty()) {
                result
                    .names
                    .entry(name.to_lowercase())
                    .or_default()
                    .insert(entry.cid.clone());
            }
            result.entries.insert(entry.cid.clone(), entry);
        }
        result
    }
    fn lookup(&self, query: &str) -> Vec<InstitutionDirectoryEntry> {
        let mut cids = self
            .names
            .get(&query.to_lowercase())
            .cloned()
            .unwrap_or_default();
        if self.entries.contains_key(query) {
            cids.insert(query.to_owned());
        }
        cids.iter()
            .filter_map(|cid| self.entries.get(cid).cloned())
            .collect()
    }
}

#[derive(Default)]
struct Snapshot {
    directory: Directory,
    available: bool,
}

static SNAPSHOT: LazyLock<RwLock<Snapshot>> = LazyLock::new(RwLock::default);

pub(crate) async fn sync() {
    loop {
        match tokio::time::timeout(
            Duration::from_secs(60),
            onchina::chain_runtime::read_institution_directory(),
        )
        .await
        {
            Ok(Ok(entries)) => {
                let directory = Directory::new(entries);
                if let Ok(mut snapshot) = SNAPSHOT.write() {
                    *snapshot = Snapshot {
                        directory,
                        available: true,
                    };
                }
            }
            Err(error) => {
                tracing::warn!(%error, "public institution directory synchronization timed out");
                if let Ok(mut snapshot) = SNAPSHOT.write() {
                    snapshot.available = false;
                }
            }
            Ok(Err(error)) => {
                tracing::warn!(%error, "public institution directory synchronization failed");
                if let Ok(mut snapshot) = SNAPSHOT.write() {
                    snapshot.available = false;
                }
            }
        }
        tokio::time::sleep(Duration::from_secs(90)).await;
    }
}

pub(crate) fn lookup(query: &str) -> (Vec<InstitutionDirectoryEntry>, bool) {
    let Ok(snapshot) = SNAPSHOT.read() else {
        return (Vec::new(), false);
    };
    (snapshot.directory.lookup(query), snapshot.available)
}

pub(crate) fn enrich(row: &mut serde_json::Value, entry: &InstitutionDirectoryEntry) {
    for (field, name) in [
        "fullName",
        "shortName",
        "fullNameZh",
        "shortNameZh",
        "fullNameEn",
        "shortNameEn",
    ]
    .into_iter()
    .zip(&entry.names)
    {
        row[field] = serde_json::json!(name);
    }
    row["registrarCidNumber"] = serde_json::json!(entry.registrar);
    row["registrarName"] = serde_json::json!(entry.registrar.as_deref().map(registrar_name));
}

pub(crate) fn registrar_name(cid: &str) -> String {
    if let Ok(snapshot) = SNAPSHOT.read() {
        if let Some(entry) = snapshot.directory.entries.get(cid) {
            if onchina::chain_runtime::is_tier1_registry(&entry.code) {
                return "联邦注册局".to_owned();
            }
            for name in [&entry.names[2], &entry.names[0]] {
                if !name.is_empty() {
                    return name.clone();
                }
            }
        }
    }
    cid.to_owned()
}

pub(crate) fn entry(cid: &str) -> Option<InstitutionDirectoryEntry> {
    SNAPSHOT.read().ok()?.directory.entries.get(cid).cloned()
}

pub(crate) fn available() -> bool {
    SNAPSHOT.read().is_ok_and(|snapshot| snapshot.available)
}

pub(crate) async fn require_registrar(
    ctx: &onchina::authentication::login::AdminAuthContext,
    cid: &str,
    block_hash: Option<[u8; 32]>,
) -> Result<(), axum::response::Response> {
    onchina::chain_runtime::require_institution_registrar(ctx, cid, block_hash).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn index_matches_all_names_exactly_without_repeating_an_institution() {
        let names = [
            "测试机构甲",
            "同名简称",
            "测试机构甲",
            "同名简称",
            "Example A",
            "EXA",
        ]
        .map(str::to_owned);
        let other_names = [
            "测试机构乙",
            "同名简称",
            "测试机构乙",
            "同名简称",
            "Example B",
            "EXB",
        ]
        .map(str::to_owned);
        let directory = Directory::new(vec![
            InstitutionDirectoryEntry {
                cid: "CID-A".into(),
                code: "CGOV".into(),
                names,
                is_private: false,
                registrar: Some("REGISTRY".into()),
            },
            InstitutionDirectoryEntry {
                cid: "CID-B".into(),
                code: "CGOV".into(),
                names: other_names,
                is_private: false,
                registrar: None,
            },
        ]);
        assert_eq!(directory.lookup("同名简称").len(), 2);
        assert_eq!(directory.lookup("EXample a")[0].cid, "CID-A");
        assert_eq!(
            directory.lookup("CID-A")[0].registrar.as_deref(),
            Some("REGISTRY")
        );
        assert!(directory.lookup("测试机构").is_empty());
    }
}
