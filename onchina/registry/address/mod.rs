//! 按市保存公共地址并同步本地副本。 / Store public addresses by city and synchronize local copies.

use axum::{
    extract::{Query, State},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    Json,
};
use onchina::{
    api_error,
    authentication::login::{registry_commissioner_context, require_admin_any},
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
        if !onchina::cid::china::provinces().iter().any(|province| {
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
            || !onchina::cid::china::town_exists(&self.province_code, &self.city_code, town)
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
    std::env::var_os("ONCHINA_ADDRESS_DIR")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .ok_or_else(Error::unavailable)
}
fn central() -> Result<PathBuf, Error> {
    std::env::var_os("ONCHINA_ADDRESS_CENTER_DIR")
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
    let source = std::env::var_os("ONCHINA_ADDRESS_SEED_DB")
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
    let base = std::env::var("ONCHINA_ADDRESS_CENTER_URL").map_err(|_| Error::unavailable())?;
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
    std::env::var("ONCHINA_ADDRESS_READ_TOKEN")
        .ok()
        .filter(|s| s.len() >= 32)
        .ok_or_else(Error::unavailable)
}
fn peer_token(city: &City, headers: &HeaderMap) -> Result<(), Error> {
    let config = std::env::var("ONCHINA_ADDRESS_CITY_TOKENS").map_err(|_| Error::forbidden())?;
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
    let binding = onchina::authentication::repo::active_node_binding(&state.db)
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
        url.set_path("/api/public/address/snapshot");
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
            endpoint("/api/public/address/changes")?,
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
    if root().is_err() || (central().is_err() && endpoint("/api/public/address/changes").is_err()) {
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
        let ctx = registry_commissioner_context(&state, &ctx, None).await?;
        if !may_write_city(&ctx.institution_cid_number, &edit.city) {
            return Err(Error::forbidden().into_response());
        }
        onchina::authentication::passkey::require_passkey_assertion(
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
                let secret = std::env::var("ONCHINA_ADDRESS_CITY_TOKEN")
                    .map_err(|_| Error::unavailable())?;
                send_edit(
                    &client()?,
                    endpoint("/api/public/address/edit")?,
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
    use super::*;

    #[tokio::test]
    async fn https_replica_rebuilds_after_gap_and_center_rollback() {
        use axum::{
            routing::{get, post},
            Router,
        };
        use axum_server::tls_rustls::RustlsConfig;
        use std::{
            net::TcpListener,
            sync::{Arc, Mutex},
        };

        struct Fixture(PathBuf);
        impl Drop for Fixture {
            fn drop(&mut self) {
                let _ = std::fs::remove_dir_all(&self.0);
            }
        }
        let fixture = Fixture(
            std::env::temp_dir()
                .canonicalize()
                .unwrap()
                .join(uuid::Uuid::new_v4().to_string()),
        );
        std::fs::create_dir(&fixture.0).unwrap();
        let city = city();
        let mut center = database();
        for code in [1, 2] {
            commit(&mut center, record(&city, code), None, true).unwrap();
        }
        let center = Arc::new(Mutex::new(center));
        let valid = format!("{}{}", uuid::Uuid::new_v4(), uuid::Uuid::new_v4());
        let (feed_db, feed_token) = (center.clone(), valid.clone());
        let (snapshot_db, snapshot_token) = (center.clone(), valid.clone());
        let write_db = center.clone();
        let write_city = city.key().unwrap();
        let write_token = format!("{}{}", uuid::Uuid::new_v4(), uuid::Uuid::new_v4());
        let server_write_token = write_token.clone();
        let router = Router::new()
            .route(
                "/api/public/address/changes",
                get(move |headers: HeaderMap, Query(query): Query<FeedQuery>| {
                    let (db, secret) = (feed_db.clone(), feed_token.clone());
                    async move {
                        if !token(&headers, &secret) {
                            return Err(Error::forbidden());
                        }
                        query.city.key()?;
                        feed(&db.lock().unwrap(), query.after).map(Json)
                    }
                }),
            )
            .route(
                "/api/public/address/snapshot",
                get(move |headers: HeaderMap, Query(query): Query<City>| {
                    let (db, secret) = (snapshot_db.clone(), snapshot_token.clone());
                    async move {
                        if !token(&headers, &secret) {
                            return Err(Error::forbidden());
                        }
                        query.key()?;
                        snapshot(&db.lock().unwrap()).map(Json)
                    }
                }),
            )
            .route(
                "/api/public/address/edit",
                post(move |headers: HeaderMap, Json(edit): Json<Edit>| {
                    let (db, city, secret) = (
                        write_db.clone(),
                        write_city.clone(),
                        server_write_token.clone(),
                    );
                    async move {
                        if !token(&headers, &secret) || edit.city.key()? != city {
                            return Err(Error::forbidden());
                        }
                        validate_edit(&edit)?;
                        commit(
                            &mut db.lock().unwrap(),
                            edit.change,
                            Some(edit.request_id),
                            true,
                        )
                        .map(Json)
                    }
                }),
            );
        let _ = rustls::crypto::ring::default_provider().install_default();
        let ca_key = rcgen::KeyPair::generate().unwrap();
        let mut ca_params = rcgen::CertificateParams::default();
        ca_params.is_ca = rcgen::IsCa::Ca(rcgen::BasicConstraints::Unconstrained);
        let ca = ca_params.self_signed(&ca_key).unwrap();
        let key = rcgen::KeyPair::generate().unwrap();
        let leaf = rcgen::CertificateParams::new(vec!["127.0.0.1".into()])
            .unwrap()
            .signed_by(&key, &ca, &ca_key)
            .unwrap();
        let config =
            RustlsConfig::from_pem(leaf.pem().into_bytes(), key.serialize_pem().into_bytes())
                .await
                .unwrap();
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let url = reqwest::Url::parse(&format!(
            "https://{}/api/public/address/changes",
            listener.local_addr().unwrap()
        ))
        .unwrap();
        let server = tokio::spawn(
            axum_server::from_tcp_rustls(listener, config)
                .unwrap()
                .serve(router.into_make_service()),
        );
        let anchored = reqwest::Client::builder()
            .no_proxy()
            .add_root_certificate(reqwest::Certificate::from_pem(ca.pem().as_bytes()).unwrap())
            .timeout(std::time::Duration::from_secs(5))
            .build()
            .unwrap();
        let invalid = (
            anchored.clone(),
            url.clone(),
            uuid::Uuid::new_v4().to_string(),
        );
        assert!(fetch(&invalid, &city, Some(0)).await.is_err());
        let remote = (anchored, url, valid);
        assert_eq!(
            sync_city(&fixture.0, &city, Some(&remote)).await.unwrap(),
            2
        );
        let mut edit_url = remote.1.clone();
        edit_url.set_path("/api/public/address/edit");
        let edit = Edit {
            city: city.clone(),
            request_id: uuid::Uuid::new_v4(),
            change: record(&city, 3),
        };
        assert!(send_edit(&remote.0, edit_url.clone(), &remote.2, &edit)
            .await
            .is_err());
        assert_eq!(
            send_edit(&remote.0, edit_url.clone(), &write_token, &edit)
                .await
                .unwrap(),
            3
        );
        assert_eq!(
            send_edit(&remote.0, edit_url.clone(), &write_token, &edit)
                .await
                .unwrap(),
            3
        );
        let next = Edit {
            city: city.clone(),
            request_id: uuid::Uuid::new_v4(),
            change: record(&city, 4),
        };
        assert_eq!(
            send_edit(&remote.0, edit_url, &write_token, &next)
                .await
                .unwrap(),
            4
        );
        {
            let center = center.lock().unwrap();
            center
                .execute("DELETE FROM change WHERE revision=3", [])
                .unwrap();
        }
        assert_eq!(
            sync_city(&fixture.0, &city, Some(&remote)).await.unwrap(),
            4
        );
        {
            let mut center = center.lock().unwrap();
            *center = database();
            commit(&mut center, record(&city, 5), None, true).unwrap();
        }
        assert_eq!(
            sync_city(&fixture.0, &city, Some(&remote)).await.unwrap(),
            1
        );
        let local = open(&fixture.0, &city, false).unwrap();
        let codes = local
            .prepare("SELECT address_code FROM address")
            .unwrap()
            .query_map([], |row| row.get::<_, i64>(0))
            .unwrap()
            .collect::<Result<Vec<_>, _>>()
            .unwrap();
        assert_eq!(codes, [5]);
        server.abort();
    }

    #[test]
    fn commissioner_scope_distinguishes_federal_and_city() {
        use genesis::cid::country::country_zf::FEDERAL_REGISTRY_CID;
        let local = City {
            province_code: "NX".into(),
            city_code: "013".into(),
        };
        let other = City {
            province_code: "GZ".into(),
            city_code: "027".into(),
        };
        let city_registrar = "NX013-CREGN-937676656-2026";
        assert!(may_write_city(city_registrar, &local));
        assert!(!may_write_city(city_registrar, &other));
        assert!(may_write_city(FEDERAL_REGISTRY_CID, &local));
        assert!(may_write_city(FEDERAL_REGISTRY_CID, &other));
    }

    fn city() -> City {
        let first = onchina::cid::china::provinces()
            .iter()
            .find_map(|p| {
                p.cities
                    .iter()
                    .find(|c| !c.towns.is_empty())
                    .map(|c| (p, c))
            })
            .unwrap();
        City {
            province_code: first.0.province_code.into(),
            city_code: first.1.city_code.into(),
        }
    }

    fn record(city: &City, code: u16) -> Change {
        let town = onchina::cid::china::provinces()
            .iter()
            .find(|p| p.province_code == city.province_code)
            .unwrap()
            .cities
            .iter()
            .find(|c| c.city_code == city.city_code)
            .unwrap()
            .towns[0]
            .town_code;
        Change {
            address: Address {
                town_code: town.into(),
                address_code: code,
                address_name: "中华路".into(),
                address_number: "1".into(),
                address_detail: "云端社区3栋".into(),
                postal_code: "564500".into(),
                record_version: 0,
            },
            previous: None,
            remove: false,
        }
    }
    fn database() -> Connection {
        let db = Connection::open_in_memory().unwrap();
        db.execute_batch("PRAGMA foreign_keys=ON;").unwrap();
        db.execute_batch(SCHEMA).unwrap();
        db
    }

    #[test]
    fn two_local_replicas_download_only_their_selected_city() {
        struct Fixture(PathBuf);
        impl Drop for Fixture {
            fn drop(&mut self) {
                let _ = std::fs::remove_dir_all(&self.0);
            }
        }
        let fixture = Fixture(std::env::temp_dir().join(uuid::Uuid::new_v4().to_string()));
        let city = City {
            province_code: "GZ".into(),
            city_code: "027".into(),
        };
        let other = City {
            province_code: "NX".into(),
            city_code: "013".into(),
        };
        let mut center = open(&fixture.0.join("center"), &city, true).unwrap();
        commit(
            &mut center,
            record(&city, 1),
            Some(uuid::Uuid::new_v4()),
            true,
        )
        .unwrap();
        let mut city_a = open(&fixture.0.join("node-a"), &city, true).unwrap();
        let mut city_b = open(&fixture.0.join("node-b"), &city, true).unwrap();
        let initial = feed(&center, 0).unwrap();
        apply_batch(&mut city_a, &city, &initial).unwrap();
        apply_batch(&mut city_b, &city, &initial).unwrap();

        commit(
            &mut center,
            record(&city, 2),
            Some(uuid::Uuid::new_v4()),
            true,
        )
        .unwrap();
        let change = feed(&center, revision(&city_b).unwrap()).unwrap();
        assert_eq!(change.entries.len(), 1);
        apply_batch(&mut city_b, &city, &change).unwrap();
        drop(center);
        drop(city_a);
        drop(city_b);
        let city_a = open(&fixture.0.join("node-a"), &city, false).unwrap();
        let city_b = open(&fixture.0.join("node-b"), &city, false).unwrap();
        assert_eq!(revision(&city_a).unwrap(), 1);
        assert_eq!(revision(&city_b).unwrap(), 2);
        assert!(open(&fixture.0.join("node-b"), &other, false).is_err());
    }

    #[test]
    fn duplicate_name_distinct_code_and_versioned_replay() {
        let city = city();
        let mut center = database();
        let mut local = database();
        let first = record(&city, 17);
        let second = record(&city, 42);
        let id = uuid::Uuid::new_v4();
        first.address.validate(&city).unwrap();
        assert_eq!(
            commit(&mut center, first.clone(), Some(id), true).unwrap(),
            1
        );
        assert_eq!(
            commit(&mut center, first.clone(), Some(id), true).unwrap(),
            1
        );
        assert_eq!(
            commit(&mut center, second, Some(uuid::Uuid::new_v4()), true).unwrap(),
            2
        );
        assert_eq!(revision(&local).unwrap(), 0);
        let first_copy = feed(&center, 0).unwrap();
        assert_eq!(apply_batch(&mut local, &city, &first_copy).unwrap(), 2);
        assert_eq!(apply_batch(&mut local, &city, &first_copy).unwrap(), 2);
        let mut edited = first.clone();
        edited.address.record_version = 1;
        edited.address.postal_code = "564501".into();
        let conflicting = edited.clone();
        assert_eq!(
            commit(&mut center, edited, Some(uuid::Uuid::new_v4()), true).unwrap(),
            3
        );
        assert_eq!(
            commit(&mut center, conflicting, Some(uuid::Uuid::new_v4()), true)
                .unwrap_err()
                .0,
            StatusCode::CONFLICT
        );
        let delta = feed(&center, 2).unwrap();
        assert_eq!(delta.entries.len(), 1);
        apply_batch(&mut local, &city, &delta).unwrap();
        let value: String = local
            .query_row(
                "SELECT postal_code FROM address WHERE address_code=17",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(value, "564501");
        let count: i64 = local
            .query_row(
                "SELECT count(*) FROM segment WHERE address_name='中华路'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(count, 2);
    }

    #[test]
    fn code_boundaries_and_missing_revision_are_rejected_without_writes() {
        let city = city();
        for code in [0, 10000] {
            assert!(record(&city, code).address.validate(&city).is_err());
        }
        for code in [1, 9999] {
            assert!(record(&city, code).address.validate(&city).is_ok());
        }
        let mut local = database();
        let broken = Feed {
            entries: vec![
                Entry {
                    revision: 1,
                    change: record(&city, 17),
                },
                Entry {
                    revision: 3,
                    change: record(&city, 42),
                },
            ],
        };
        assert!(apply_batch(&mut local, &city, &broken).is_err());
        assert_eq!(revision(&local).unwrap(), 0);
        let count: i64 = local
            .query_row("SELECT count(*) FROM address", [], |r| r.get(0))
            .unwrap();
        assert_eq!(count, 0);
    }
}
