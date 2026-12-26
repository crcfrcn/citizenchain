//! 按市维护公共地址及本地副本，提供登记使用的 CID 和行政区选项。

use axum::{
    extract::{Query, State},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    Json,
};
use nodeon::{
    api_error,
    authentication::login::require_admin_any,
    response::ApiResponse,
    AppState,
};
use rusqlite::{params, Connection, OpenFlags, OptionalExtension, TransactionBehavior};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS segment(town_code TEXT NOT NULL,address_code INTEGER NOT NULL CHECK(address_code BETWEEN 1 AND 9999),address_name TEXT NOT NULL,PRIMARY KEY(town_code,address_code));
CREATE TABLE IF NOT EXISTS address(town_code TEXT NOT NULL,address_code INTEGER NOT NULL,address_number TEXT NOT NULL,address_detail TEXT NOT NULL,postal_code TEXT NOT NULL,record_version INTEGER NOT NULL,PRIMARY KEY(town_code,address_code,address_number,address_detail),FOREIGN KEY(town_code,address_code) REFERENCES segment);
CREATE TABLE IF NOT EXISTS change(revision INTEGER PRIMARY KEY,request_id TEXT UNIQUE,payload TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS metadata(singleton INTEGER PRIMARY KEY CHECK(singleton=1),revision INTEGER NOT NULL,seeded INTEGER NOT NULL DEFAULT 0);
INSERT OR IGNORE INTO metadata(singleton,revision) VALUES(1,0);";
const PAGE: usize = 256;

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct City {
    province_code: String,
    city_code: String,
}
impl City {
    fn key(&self) -> Result<String, Error> {
        let p = self.province_code.as_bytes();
        let c = self.city_code.as_bytes();
        if p.len() != 2
            || !p.iter().all(u8::is_ascii_uppercase)
            || c.len() != 3
            || !c.iter().all(u8::is_ascii_digit)
            || c == b"000"
        {
            return Err(Error::bad("省市代码无效"));
        }
        if !nodeon::cid::china::provinces().iter().any(|province| {
            province.province_code == self.province_code
                && province
                    .cities
                    .iter()
                    .any(|city| city.city_code == self.city_code)
        }) {
            return Err(Error::bad("行政区目录没有该市"));
        }
        Ok(format!("CN{}{}", self.province_code, self.city_code))
    }
    fn town(&self, town: &str) -> Result<(), Error> {
        if town.len() != 3
            || !town.bytes().all(|n| n.is_ascii_digit())
            || town == "000"
            || !nodeon::cid::china::town_exists(&self.province_code, &self.city_code, town)
        {
            return Err(Error::bad("镇代码无效"));
        }
        Ok(())
    }
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Address {
    town_code: String,
    address_code: u16,
    address_name: String,
    #[serde(default)]
    address_number: String,
    #[serde(default)]
    address_detail: String,
    #[serde(default)]
    postal_code: String,
    #[serde(default)]
    record_version: i64,
}
impl Address {
    fn validate(&self, city: &City) -> Result<(), Error> {
        city.town(&self.town_code)?;
        if !(1..=9999).contains(&self.address_code)
            || self.address_name.trim().is_empty()
            || self.address_name.len() > 256
            || self.address_number.len() > 32
            || self.address_detail.len() > 1024
            || (!self.postal_code.is_empty()
                && (self.postal_code.len() != 6
                    || !self.postal_code.bytes().all(|c| c.is_ascii_digit())))
        {
            return Err(Error::bad("地址字段无效"));
        }
        Ok(())
    }
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Change {
    address: Address,
    #[serde(default)]
    previous: Option<Address>,
    #[serde(default)]
    remove: bool,
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Edit {
    city: City,
    request_id: uuid::Uuid,
    change: Change,
}
#[derive(Serialize, Deserialize)]
struct Entry {
    revision: i64,
    change: Change,
}
#[derive(Serialize, Deserialize)]
pub(crate) struct Feed {
    entries: Vec<Entry>,
}
#[derive(Serialize, Deserialize)]
pub(crate) struct Snapshot {
    revision: i64,
    segments: Vec<(String, u16, String)>,
    addresses: Vec<Address>,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct FeedQuery {
    #[serde(flatten)]
    city: City,
    #[serde(default)]
    after: i64,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Lookup {
    #[serde(flatten)]
    city: City,
    town_code: String,
    #[serde(default)]
    q: String,
    #[serde(default)]
    cursor: u32,
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Listing {
    items: Vec<Address>,
    page_size: usize,
    next_cursor: Option<u32>,
}

#[derive(Debug)]
pub(crate) struct Error(StatusCode, &'static str);
impl Error {
    fn bad(message: &'static str) -> Self {
        Self(StatusCode::BAD_REQUEST, message)
    }
    fn gap() -> Self {
        Self(StatusCode::CONFLICT, "地址库版本断档")
    }
    fn unavailable() -> Self {
        Self(StatusCode::SERVICE_UNAVAILABLE, "地址库暂不可用")
    }
    fn forbidden() -> Self {
        Self(StatusCode::FORBIDDEN, "没有该市的地址维护权限")
    }
}
impl From<rusqlite::Error> for Error {
    fn from(error: rusqlite::Error) -> Self {
        tracing::warn!(%error, "address database operation failed");
        Self::unavailable()
    }
}
impl IntoResponse for Error {
    fn into_response(self) -> Response {
        api_error(self.0, self.0.as_u16().into(), self.1)
    }
}
fn ok<T: Serialize>(result: T) -> Response {
    Json(ApiResponse {
        code: 0,
        message: "ok".into(),
        data: result,
    })
    .into_response()
}
fn root() -> Result<PathBuf, Error> {
    std::env::var_os("ONSTATE_ADDRESS_DIR")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .ok_or_else(Error::unavailable)
}
fn central() -> Result<PathBuf, Error> {
    std::env::var_os("ONSTATE_ADDRESS_CENTER_DIR")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .ok_or_else(Error::unavailable)
}
fn open(root: &std::path::Path, city: &City, write: bool) -> Result<Connection, Error> {
    let path = root.join(format!("{}.sqlite", city.key()?));
    if write {
        std::fs::create_dir_all(root).map_err(|_| Error::unavailable())?;
    }
    let flags = if write {
        OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_CREATE
    } else {
        OpenFlags::SQLITE_OPEN_READ_ONLY
    };
    let db = Connection::open_with_flags(path, flags)?;
    db.busy_timeout(std::time::Duration::from_secs(5))?;
    if write {
        db.execute_batch("PRAGMA foreign_keys=ON;")?;
        db.execute_batch(SCHEMA)?;
    }
    Ok(db)
}
fn revision(db: &Connection) -> Result<i64, Error> {
    Ok(
        db.query_row("SELECT revision FROM metadata WHERE singleton=1", [], |r| {
            r.get(0)
        })?,
    )
}
fn apply(db: &Connection, entry: &Entry) -> Result<(), Error> {
    let row = &entry.change.address;
    if let Some(old) = entry
        .change
        .previous
        .as_ref()
        .or(entry.change.remove.then_some(row))
    {
        db.execute("DELETE FROM address WHERE town_code=? AND address_code=? AND address_number=? AND address_detail=?",
            params![old.town_code, old.address_code, old.address_number, old.address_detail])?;
    }
    if !entry.change.remove {
        db.execute("UPDATE address SET record_version=? WHERE town_code=? AND address_code=? AND EXISTS(SELECT 1 FROM segment WHERE town_code=? AND address_code=? AND address_name<>?)",
            params![entry.revision,row.town_code,row.address_code,row.town_code,row.address_code,row.address_name])?;
        db.execute("INSERT INTO segment VALUES(?,?,?) ON CONFLICT(town_code,address_code) DO UPDATE SET address_name=excluded.address_name",
            params![row.town_code,row.address_code,row.address_name])?;
        db.execute("INSERT INTO address VALUES(?,?,?,?,?,?) ON CONFLICT(town_code,address_code,address_number,address_detail) DO UPDATE SET postal_code=excluded.postal_code,record_version=excluded.record_version",
            params![row.town_code,row.address_code,row.address_number,row.address_detail,row.postal_code,entry.revision])?;
    }
    db.execute(
        "UPDATE metadata SET revision=? WHERE singleton=1",
        [entry.revision],
    )?;
    Ok(())
}
fn commit(
    db: &mut Connection,
    change: Change,
    id: Option<uuid::Uuid>,
    check_version: bool,
) -> Result<i64, Error> {
    let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let payload = serde_json::to_string(&change).map_err(|_| Error::unavailable())?;
    let id = id.map(|id| id.to_string());
    let conflict = || Error(StatusCode::CONFLICT, "地址已变更，请重新查询");
    if let Some(ref id) = id {
        let existing = tx
            .query_row(
                "SELECT revision,payload FROM change WHERE request_id=?",
                [id],
                |row| Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?)),
            )
            .optional()?;
        if let Some((version, saved)) = existing {
            return if saved == payload {
                Ok(version)
            } else {
                Err(conflict())
            };
        }
    }
    if check_version {
        let row = &change.address;
        let old = change.previous.as_ref().unwrap_or(row);
        let find = |row: &Address| {
            tx.query_row(
            "SELECT record_version FROM address WHERE town_code=? AND address_code=? AND address_number=? AND address_detail=?",
            params![row.town_code,row.address_code,row.address_number,row.address_detail], |r| r.get::<_,i64>(0)).optional()
        };
        let version = find(old)?;
        if version.unwrap_or(0) != row.record_version
            || ((change.remove || change.previous.is_some()) && version.is_none())
            || (change.previous.as_ref().is_some_and(|old| {
                old.address_number != row.address_number || old.address_detail != row.address_detail
            }) && find(row)?.is_some())
        {
            return Err(conflict());
        }
        let name = tx
            .query_row(
                "SELECT address_name FROM segment WHERE town_code=? AND address_code=?",
                params![row.town_code, row.address_code],
                |r| r.get::<_, String>(0),
            )
            .optional()?;
        if name.is_some_and(|name| name != row.address_name) {
            if change.remove || version.is_none() {
                return Err(conflict());
            }
        }
    }
    let next = revision(&tx)?
        .checked_add(1)
        .ok_or_else(Error::unavailable)?;
    apply(
        &tx,
        &Entry {
            revision: next,
            change,
        },
    )?;
    tx.execute(
        "INSERT INTO change VALUES(?,?,?)",
        params![next, id, payload],
    )?;
    tx.commit()?;
    Ok(next)
}
fn seed(db: &mut Connection, city: &City) -> Result<(), Error> {
    let seeded = |db: &Connection| {
        db.query_row("SELECT seeded FROM metadata WHERE singleton=1", [], |row| {
            row.get::<_, bool>(0)
        })
    };
    if seeded(db)? {
        return Ok(());
    }
    let source = std::env::var_os("ONSTATE_ADDRESS_SEED_DB")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/address/china.sqlite"))
        });
    if !source.is_absolute() {
        return Err(Error::unavailable());
    }
    let base = Connection::open_with_flags(source, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    let rows = {
        let mut stmt = base.prepare("SELECT town_code,address_name_code,address_name,address_local_no,address_detail FROM addresses WHERE province_code=? AND city_code=? ORDER BY town_code,address_name_code,address_local_no,address_detail")?;
        let rows = stmt.query_map(params![city.province_code, city.city_code], |r| {
            let code: String = r.get(1)?;
            Ok(Address {
                town_code: r.get(0)?,
                address_code: code.parse().map_err(|e| {
                    rusqlite::Error::FromSqlConversionFailure(
                        1,
                        rusqlite::types::Type::Text,
                        Box::new(e),
                    )
                })?,
                address_name: r.get(2)?,
                address_number: r.get(3)?,
                address_detail: r.get(4)?,
                postal_code: String::new(),
                record_version: 0,
            })
        })?;
        rows.collect::<Result<Vec<_>, _>>()?
    };
    let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
    if seeded(&tx)? {
        return Ok(());
    }
    for (index, address) in rows.into_iter().enumerate() {
        let entry = Entry {
            revision: index as i64 + 1,
            change: Change {
                address,
                previous: None,
                remove: false,
            },
        };
        apply(&tx, &entry)?;
        tx.execute(
            "INSERT INTO change VALUES(?,NULL,?)",
            params![
                entry.revision,
                serde_json::to_string(&entry.change).map_err(|_| Error::unavailable())?
            ],
        )?;
    }
    tx.execute("UPDATE metadata SET seeded=1 WHERE singleton=1", [])?;
    tx.commit()?;
    Ok(())
}
fn feed(db: &Connection, after: i64) -> Result<Feed, Error> {
    let tx = db.unchecked_transaction()?;
    let head = revision(&tx)?;
    if after < 0 {
        return Err(Error::bad("同步版本无效"));
    }
    if after > head {
        return Err(Error::gap());
    }

    let mut stmt = tx.prepare(
        "SELECT revision,payload FROM change WHERE revision>? ORDER BY revision LIMIT ?",
    )?;
    let rows = stmt.query_map(params![after, PAGE as i64], |r| {
        Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?))
    })?;
    let mut entries = Vec::new();
    for row in rows {
        let (revision, payload) = row?;
        entries.push(Entry {
            revision,
            change: serde_json::from_str(&payload).map_err(|_| Error::unavailable())?,
        });
    }
    let mut cursor = after;
    for entry in &entries {
        if cursor.checked_add(1) != Some(entry.revision) {
            return Err(Error::gap());
        }
        cursor = entry.revision;
    }
    if entries.len() < PAGE && cursor != head {
        return Err(Error::gap());
    }
    Ok(Feed { entries })
}
fn snapshot(db: &Connection) -> Result<Snapshot, Error> {
    let tx = db.unchecked_transaction()?;
    let revision = revision(&tx)?;
    let mut stmt = tx.prepare(
        "SELECT town_code,address_code,address_name FROM segment ORDER BY town_code,address_code",
    )?;
    let segments = stmt
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
        .collect::<Result<Vec<_>, _>>()?;
    let mut stmt = tx.prepare("SELECT a.town_code,a.address_code,s.address_name,a.address_number,a.address_detail,a.postal_code,a.record_version FROM address a JOIN segment s USING(town_code,address_code)")?;
    let addresses = stmt
        .query_map([], |r| {
            Ok(Address {
                town_code: r.get(0)?,
                address_code: r.get(1)?,
                address_name: r.get(2)?,
                address_number: r.get(3)?,
                address_detail: r.get(4)?,
                postal_code: r.get(5)?,
                record_version: r.get(6)?,
            })
        })?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(Snapshot {
        revision,
        segments,
        addresses,
    })
}

fn rebuild(
    db: &mut Connection,
    city: &City,
    after: i64,
    snapshot: Snapshot,
) -> Result<bool, Error> {
    if snapshot.revision < 0 {
        return Err(Error::gap());
    }
    let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
    if revision(&tx)? != after {
        return Ok(false);
    }
    tx.execute_batch("DELETE FROM address; DELETE FROM segment;")?;
    for (town, code, name) in snapshot.segments {
        city.town(&town)?;
        if !(1..=9999).contains(&code) || name.trim().is_empty() || name.len() > 256 {
            return Err(Error::gap());
        }
        tx.execute(
            "INSERT INTO segment VALUES(?,?,?)",
            params![town, code, name],
        )?;
    }
    for row in snapshot.addresses {
        row.validate(city)?;
        if row.record_version <= 0 || row.record_version > snapshot.revision {
            return Err(Error::gap());
        }
        let inserted = tx.execute("INSERT INTO address SELECT ?1,?2,?3,?4,?5,?6 WHERE EXISTS(SELECT 1 FROM segment WHERE town_code=?1 AND address_code=?2 AND address_name=?7)",
            params![row.town_code,row.address_code,row.address_number,row.address_detail,row.postal_code,row.record_version,row.address_name])?;
        if inserted != 1 {
            return Err(Error::gap());
        }
    }
    tx.execute(
        "UPDATE metadata SET revision=?, seeded=1 WHERE singleton=1",
        [snapshot.revision],
    )?;
    tx.commit()?;
    Ok(true)
}

fn endpoint(path: &str) -> Result<reqwest::Url, Error> {
    let base = std::env::var("ONSTATE_ADDRESS_CENTER_URL").map_err(|_| Error::unavailable())?;
    let mut url = reqwest::Url::parse(&base).map_err(|_| Error::unavailable())?;
    if url.scheme() != "https"
        || url.host_str().is_none()
        || !url.username().is_empty()
        || url.password().is_some()
    {
        return Err(Error::unavailable());
    }
    url.set_path(path);
    url.set_query(None);
    url.set_fragment(None);
    Ok(url)
}
fn client() -> Result<reqwest::Client, Error> {
    reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(std::time::Duration::from_secs(15))
        .build()
        .map_err(|_| Error::unavailable())
}
fn token(header: &HeaderMap, expected: &str) -> bool {
    if expected.len() < 32 {
        return false;
    }
    let Some(provided) = header
        .get("authorization")
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.strip_prefix("Bearer "))
    else {
        return false;
    };
    use sha2::{Digest, Sha256};
    let a = Sha256::digest(provided.as_bytes());
    let b = Sha256::digest(expected.as_bytes());
    a.iter().zip(b.iter()).fold(0, |acc, (x, y)| acc | (x ^ y)) == 0
}
fn read_token() -> Result<String, Error> {
    std::env::var("ONSTATE_ADDRESS_READ_TOKEN")
        .ok()
        .filter(|s| s.len() >= 32)
        .ok_or_else(Error::unavailable)
}
fn peer_token(city: &City, headers: &HeaderMap) -> Result<(), Error> {
    let config = std::env::var("ONSTATE_ADDRESS_CITY_TOKENS").map_err(|_| Error::forbidden())?;
    let tokens: std::collections::BTreeMap<String, String> =
        serde_json::from_str(&config).map_err(|_| Error::unavailable())?;
    if tokens.get(&city.key()?).is_some_and(|secret| {
        token(headers, secret) && tokens.values().filter(|value| *value == secret).count() == 1
    }) {
        Ok(())
    } else {
        Err(Error::forbidden())
    }
}
fn center_db(city: &City) -> Result<Connection, Error> {
    let mut db = open(&central()?, city, true)?;
    seed(&mut db, city)?;
    Ok(db)
}

fn require_federal_center(state: &AppState) -> Result<(), Error> {
    use genesis::cid::country::country_zf::FEDERAL_REGISTRY_CID;
    central()?;
    let binding = nodeon::authentication::repo::active_node_binding(&state.db)
        .map_err(|_| Error::unavailable())?;
    if binding.is_some_and(|binding| binding.institution_cid_number == FEDERAL_REGISTRY_CID) {
        Ok(())
    } else {
        Err(Error::forbidden())
    }
}
async fn fetch(
    remote: &(reqwest::Client, reqwest::Url, String),
    city: &City,
    after: Option<i64>,
) -> Result<reqwest::Response, Error> {
    let (client, endpoint, token) = remote;
    let mut url = endpoint.clone();
    if after.is_none() {
        url.set_path("/api/onstate/registry/address/snapshot");
    }
    url.query_pairs_mut()
        .append_pair("provinceCode", &city.province_code)
        .append_pair("cityCode", &city.city_code);
    if let Some(after) = after {
        url.query_pairs_mut()
            .append_pair("after", &after.to_string());
    }
    let response = client
        .get(url)
        .bearer_auth(token)
        .send()
        .await
        .map_err(|_| Error::unavailable())?;
    if response.status() == StatusCode::CONFLICT {
        return Err(Error::gap());
    }
    response
        .error_for_status()
        .map_err(|_| Error::unavailable())
}

async fn send_edit(
    client: &reqwest::Client,
    url: reqwest::Url,
    secret: &str,
    edit: &Edit,
) -> Result<i64, Error> {
    let response = client
        .post(url)
        .bearer_auth(secret)
        .json(edit)
        .send()
        .await
        .map_err(|_| Error::unavailable())?;
    if response.status() == StatusCode::CONFLICT {
        return Err(Error(StatusCode::CONFLICT, "地址已变更，请重新查询"));
    }
    response
        .error_for_status()
        .map_err(|_| Error::unavailable())?
        .json()
        .await
        .map_err(|_| Error::unavailable())
}

async fn sync(city: &City) -> Result<i64, Error> {
    let remote = if central().is_err() {
        Some((
            client()?,
            endpoint("/api/onstate/registry/address/changes")?,
            read_token()?,
        ))
    } else {
        None
    };
    sync_city(&root()?, city, remote.as_ref()).await
}

async fn sync_city(
    root: &std::path::Path,
    city: &City,
    remote: Option<&(reqwest::Client, reqwest::Url, String)>,
) -> Result<i64, Error> {
    loop {
        let mut db = open(root, city, true)?;
        let after = revision(&db)?;
        let batch = if let Some(remote) = remote {
            match fetch(remote, city, Some(after)).await {
                Ok(response) => response
                    .json::<Feed>()
                    .await
                    .map_err(|_| Error::unavailable()),
                Err(error) => Err(error),
            }
        } else {
            feed(&center_db(city)?, after)
        };
        let result = batch.and_then(|batch| {
            let current = apply_batch(&mut db, city, &batch)?;
            Ok((current, batch.entries.len() < PAGE))
        });
        match result {
            Ok((current, true)) => {
                db.execute("UPDATE metadata SET seeded=1 WHERE singleton=1", [])?;
                return Ok(current);
            }
            Ok(_) => {}
            Err(Error(StatusCode::CONFLICT, _)) => {
                let snapshot = if let Some(remote) = remote {
                    fetch(remote, city, None)
                        .await?
                        .json::<Snapshot>()
                        .await
                        .map_err(|_| Error::unavailable())?
                } else {
                    snapshot(&center_db(city)?)?
                };
                let revision = snapshot.revision;
                if rebuild(&mut db, city, after, snapshot)? {
                    return Ok(revision);
                }
            }
            Err(error) => return Err(error),
        }
    }
}
fn apply_batch(db: &mut Connection, city: &City, batch: &Feed) -> Result<i64, Error> {
    if batch.entries.len() > PAGE {
        return Err(Error::unavailable());
    }
    let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let mut current = revision(&tx)?;
    for entry in &batch.entries {
        if entry.revision <= current {
            continue;
        }
        if current.checked_add(1) != Some(entry.revision) {
            return Err(Error::gap());
        }
        entry.change.address.validate(city)?;
        if let Some(previous) = &entry.change.previous {
            previous.validate(city)?;
        }
        apply(&tx, entry)?;
        current = entry.revision;
    }
    tx.commit()?;
    Ok(current)
}

// 每个已下载的市独立跟进中心版本。 / Follow center revisions independently for each downloaded city.
pub(crate) fn start_sync() {
    if root().is_err() || (central().is_err() && endpoint("/api/onstate/registry/address/changes").is_err()) {
        return;
    }
    tokio::spawn(async {
        loop {
            tokio::time::sleep(std::time::Duration::from_secs(300)).await;
            let Ok(root) = root() else {
                break;
            };
            let Ok(entries) = std::fs::read_dir(root) else {
                continue;
            };
            for file in entries.flatten() {
                let name = file.file_name();
                let Some(key) = name
                    .to_str()
                    .and_then(|n| n.strip_prefix("CN"))
                    .and_then(|n| n.strip_suffix(".sqlite"))
                else {
                    continue;
                };
                if key.len() != 5 || !key.is_ascii() {
                    continue;
                }
                let (province, city) = key.split_at(2);
                let city = City {
                    province_code: province.into(),
                    city_code: city.into(),
                };
                if let Err(error) = sync(&city).await {
                    tracing::warn!(city = %key, status = %error.0, "address sync failed");
                }
            }
        }
    });
}

fn validate_edit(edit: &Edit) -> Result<(), Error> {
    edit.change.address.validate(&edit.city)?;
    if let Some(previous) = &edit.change.previous {
        previous.validate(&edit.city)?;
        if previous.town_code != edit.change.address.town_code
            || previous.address_code != edit.change.address.address_code
            || edit.change.remove
        {
            return Err(Error::bad("地址所属镇及代码不可修改"));
        }
    }
    Ok(())
}

fn may_write_city(commissioner_cid: &str, city: &City) -> bool {
    use genesis::cid::{country::country_zf::FEDERAL_REGISTRY_CID, number::cid_scope_codes};
    commissioner_cid == FEDERAL_REGISTRY_CID
        || cid_scope_codes(commissioner_cid.as_bytes()).is_ok_and(|(province, code)| {
            province.as_slice() == city.province_code.as_bytes()
                && code.as_slice() == city.city_code.as_bytes()
        })
}

pub(crate) mod handler {
    use super::*;
    pub(crate) async fn list(
        State(state): State<AppState>,
        headers: HeaderMap,
        Query(query): Query<Lookup>,
    ) -> Result<Response, Response> {
        require_admin_any(&state, &headers)?;
        let result = (|| {
            query.city.town(&query.town_code)?;
            let db = open(&root()?, &query.city, false)?;
            let completed: bool =
                db.query_row("SELECT seeded FROM metadata WHERE singleton=1", [], |row| {
                    row.get(0)
                })?;
            if !completed {
                return Err(Error::unavailable());
            }
            let mut stmt=db.prepare("SELECT a.town_code,a.address_code,s.address_name,a.address_number,a.address_detail,a.postal_code,a.record_version FROM address a JOIN segment s USING(town_code,address_code) WHERE a.town_code=?1 AND (?2='' OR instr(s.address_name,?2)>0 OR instr(CAST(a.address_code AS TEXT),?2)>0 OR instr(a.address_number,?2)>0 OR instr(a.address_detail,?2)>0 OR instr(a.postal_code,?2)>0) ORDER BY a.address_code,a.address_number,a.address_detail LIMIT 21 OFFSET ?3")?;
            let rows = stmt.query_map(
                params![query.town_code, query.q.trim(), query.cursor],
                |r| {
                    Ok(Address {
                        town_code: r.get(0)?,
                        address_code: r.get(1)?,
                        address_name: r.get(2)?,
                        address_number: r.get(3)?,
                        address_detail: r.get(4)?,
                        postal_code: r.get(5)?,
                        record_version: r.get(6)?,
                    })
                },
            )?;
            let mut items = rows.collect::<Result<Vec<_>, _>>()?;
            let next_cursor = (items.len() > 20).then(|| query.cursor.saturating_add(20));
            items.truncate(20);
            Ok::<_, Error>(ok(Listing {
                items,
                page_size: 20,
                next_cursor,
            }))
        })();
        result.map_err(IntoResponse::into_response)
    }
    pub(crate) async fn synchronize(
        State(state): State<AppState>,
        headers: HeaderMap,
        Json(city): Json<City>,
    ) -> Result<Response, Response> {
        require_admin_any(&state, &headers)?;
        sync(&city)
            .await
            .map(ok)
            .map_err(IntoResponse::into_response)
    }
    pub(crate) async fn changes(
        State(state): State<AppState>,
        headers: HeaderMap,
        Query(query): Query<FeedQuery>,
    ) -> Result<Json<Feed>, Error> {
        if !token(&headers, &read_token()?) {
            return Err(Error::forbidden());
        }
        require_federal_center(&state)?;
        feed(&center_db(&query.city)?, query.after).map(Json)
    }
    pub(crate) async fn city_snapshot(
        State(state): State<AppState>,
        headers: HeaderMap,
        Query(city): Query<City>,
    ) -> Result<Json<Snapshot>, Error> {
        if !token(&headers, &read_token()?) {
            return Err(Error::forbidden());
        }
        require_federal_center(&state)?;
        snapshot(&center_db(&city)?).map(Json)
    }
    pub(crate) async fn peer_edit(
        State(state): State<AppState>,
        headers: HeaderMap,
        Json(edit): Json<Edit>,
    ) -> Result<Json<i64>, Error> {
        peer_token(&edit.city, &headers)?;
        require_federal_center(&state)?;
        validate_edit(&edit)?;
        commit(
            &mut center_db(&edit.city)?,
            edit.change,
            Some(edit.request_id),
            true,
        )
        .map(Json)
    }
    pub(crate) async fn edit(
        State(state): State<AppState>,
        headers: HeaderMap,
        Json(edit): Json<Edit>,
    ) -> Result<Response, Response> {
        let ctx = require_admin_any(&state, &headers)?;
        let ctx = onstate::access::registry_business_context(&state, &ctx, None).await?;
        if !may_write_city(&ctx.institution_cid_number, &edit.city) {
            return Err(Error::forbidden().into_response());
        }
        nodeon::authentication::passkey::require_passkey_assertion(
            &state,
            &headers,
            &ctx.account_id,
        )?;
        let result = async {
            validate_edit(&edit)?;
            let version = if central().is_ok() {
                require_federal_center(&state)?;
                commit(
                    &mut center_db(&edit.city)?,
                    edit.change.clone(),
                    Some(edit.request_id),
                    true,
                )?
            } else {
                let secret = std::env::var("ONSTATE_ADDRESS_CITY_TOKEN")
                    .map_err(|_| Error::unavailable())?;
                send_edit(
                    &client()?,
                    endpoint("/api/onstate/registry/address/replicas/edit")?,
                    &secret,
                    &edit,
                )
                .await?
            };
            let synchronized = sync(&edit.city)
                .await
                .is_ok_and(|current| current >= version);
            Ok::<_, Error>(ok(
                serde_json::json!({"revision":version,"synchronized":synchronized}),
            ))
        }
        .await;
        result.map_err(IntoResponse::into_response)
    }
}

#[cfg(test)]
mod tests {
    registry_address_tests!(address);
}

pub(crate) mod registration_options {
    //! 登记表单依赖的机构码、省市镇选项和省级可见范围。

    #![allow(clippy::result_large_err)]

    use axum::{
        Json,
        extract::{Query, State},
        http::{HeaderMap, StatusCode},
        response::IntoResponse,
    };
    use nodeon::cid::{admin::institution_code_items, china::provinces, model::CidInstitutionCodeItem};
    use nodeon::{ApiResponse, AppState, api_error, require_admin_any};
    use serde::{Deserialize, Serialize};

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

    pub(crate) async fn admin_cid_meta(
        State(state): State<AppState>,
        headers: HeaderMap,
    ) -> impl IntoResponse {
        let admin_ctx = match require_admin_any(&state, &headers) {
            Ok(v) => v,
            Err(resp) => return resp,
        };
        let scope = onstate::access::registry_business_scope(&admin_ctx);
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
                if nodeon::chain_runtime::is_tier1_registry(&admin_ctx.institution_code) {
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
