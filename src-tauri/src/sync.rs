//! Local snapshot foundation. No network requests or credentials belong here.

use std::{
    collections::BTreeMap,
    io::{Read, Write},
};

use base64::{engine::general_purpose::STANDARD, Engine};
use flate2::{read::GzDecoder, write::GzEncoder, Compression};
use rusqlite::{
    params, params_from_iter,
    types::{Value as SqlValue, ValueRef},
    Connection, OptionalExtension, TransactionBehavior,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use uuid::Uuid;

type SyncResult<T> = Result<T, Box<dyn std::error::Error + Send + Sync>>;

const MAX_COMPRESSED_BYTES: usize = 1024 * 1024;
const MAX_JSON_BYTES: usize = 32 * 1024 * 1024;

#[derive(Clone, Copy)]
enum Kind {
    Id,
    OptionalId,
    Integer,
    Real,
    Text,
}

struct Table {
    name: &'static str,
    columns: &'static str,
    kinds: &'static [Kind],
}

use Kind::*;

// Wire schema v1. Identifiers below are compile-time SQL, never remote input.
const TABLES: &[Table] = &[
    Table { name: "clients", columns: "id,created,updated,name,email,phone,notes,archived", kinds: &[Id,Integer,Integer,Text,Text,Text,Text,Integer] },
    Table { name: "projects", columns: "id,created,updated,name,client,active", kinds: &[Id,Integer,Integer,Text,Id,Integer] },
    Table { name: "tasks", columns: "id,created,updated,name,project", kinds: &[Id,Integer,Integer,Text,Id] },
    Table { name: "invoices", columns: "id,created,updated,invoice_number,client,date_from,date_to,issue_date,due_date,po_number,subject,notes,discount,currency,status", kinds: &[Id,Integer,Integer,Text,Id,Text,Text,Text,Text,Text,Text,Text,Real,Text,Text] },
    Table { name: "invoice_line_items", columns: "id,created,updated,invoice,description,quantity,unit_price,item_type,sort_order,source_entry_ids", kinds: &[Id,Integer,Integer,Id,Text,Real,Real,Text,Integer,Text] },
    Table { name: "time_entries", columns: "id,created,updated,project,task,date,hours,notes,started_at,ended_at,invoice_id", kinds: &[Id,Integer,Integer,Id,OptionalId,Text,Real,Text,Text,Text,OptionalId] },
];

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Snapshot {
    pub schema_version: u32,
    pub local_revision: i64,
    pub tables: BTreeMap<String, Vec<Vec<Value>>>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Envelope {
    pub sha256: String,
    pub payload: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct PendingUpload {
    pub operation_id: String,
    pub expected_version: i64,
    pub local_revision: i64,
    pub envelope: Envelope,
}

#[derive(Debug)]
pub(crate) struct SyncStatus {
    pub owner_key: Option<String>,
    pub local_revision: i64,
    pub synced_revision: i64,
    pub cloud_version: i64,
}

impl SyncStatus {
    pub fn dirty(&self) -> bool {
        self.local_revision != self.synced_revision
    }
}

pub(crate) fn initialize(conn: &Connection) -> SyncResult<()> {
    let tx = conn.unchecked_transaction()?;
    tx.execute_batch(
        "
        CREATE TABLE IF NOT EXISTS sync_state (
            id INTEGER PRIMARY KEY CHECK(id=1),
            owner_key TEXT,
            local_revision INTEGER NOT NULL DEFAULT 0 CHECK(local_revision>=0),
            synced_revision INTEGER NOT NULL DEFAULT -1 CHECK(synced_revision>=-1),
            cloud_version INTEGER NOT NULL DEFAULT 0 CHECK(cloud_version>=0)
        ) STRICT;
        INSERT OR IGNORE INTO sync_state(id) VALUES(1);
        CREATE TABLE IF NOT EXISTS sync_pending (
            id INTEGER PRIMARY KEY CHECK(id=1),
            document TEXT NOT NULL
        ) STRICT;
        CREATE TABLE IF NOT EXISTS sync_backups (
            id TEXT PRIMARY KEY,
            created INTEGER NOT NULL DEFAULT (UNIXEPOCH()),
            cloud_version INTEGER NOT NULL,
            document TEXT NOT NULL
        ) STRICT;
    ",
    )?;
    for table in TABLES {
        for event in ["INSERT", "UPDATE", "DELETE"] {
            tx.execute_batch(&format!(
                "CREATE TRIGGER IF NOT EXISTS sync_{name}_{event} AFTER {event} ON {name}
                BEGIN UPDATE sync_state SET local_revision=local_revision+1 WHERE id=1; END;",
                name = table.name,
            ))?;
        }
    }
    tx.commit()?;
    Ok(())
}

pub(crate) fn status(conn: &Connection) -> SyncResult<SyncStatus> {
    Ok(conn.query_row(
        "SELECT owner_key,local_revision,synced_revision,cloud_version FROM sync_state WHERE id=1",
        [],
        |r| {
            Ok(SyncStatus {
                owner_key: r.get(0)?,
                local_revision: r.get(1)?,
                synced_revision: r.get(2)?,
                cloud_version: r.get(3)?,
            })
        },
    )?)
}

pub(crate) fn capture(conn: &Connection) -> SyncResult<Snapshot> {
    let tx = conn.unchecked_transaction()?;
    let snapshot = capture_rows(&tx)?;
    tx.commit()?;
    Ok(snapshot)
}

fn capture_rows(conn: &Connection) -> SyncResult<Snapshot> {
    // Read the revision first to pin a consistent WAL snapshot across all six tables.
    let local_revision = status(conn)?.local_revision;
    let mut tables = BTreeMap::new();
    for table in TABLES {
        let mut stmt = conn.prepare(&format!(
            "SELECT {} FROM {} ORDER BY id",
            table.columns, table.name
        ))?;
        let mut cursor = stmt.query([])?;
        let mut records = Vec::new();
        while let Some(row) = cursor.next()? {
            let mut record = Vec::new();
            for i in 0..table.kinds.len() {
                record.push(match row.get_ref(i)? {
                    ValueRef::Null => Value::Null,
                    ValueRef::Integer(v) => v.into(),
                    ValueRef::Real(v) if v.is_finite() => serde_json::json!(v),
                    ValueRef::Text(v) => std::str::from_utf8(v)?.into(),
                    ValueRef::Blob(v) => Uuid::from_slice(v)?.to_string().into(),
                    _ => return Err("Unsupported or non-finite SQLite value".into()),
                });
            }
            records.push(record);
        }
        tables.insert(table.name.into(), records);
    }
    let snapshot = Snapshot {
        schema_version: 1,
        local_revision,
        tables,
    };
    validate(&snapshot)?;
    Ok(snapshot)
}

fn sql_value(value: &Value, kind: Kind) -> SyncResult<SqlValue> {
    match kind {
        OptionalId if value.is_null() => Ok(SqlValue::Null),
        Id | OptionalId => {
            let text = value.as_str().ok_or("Expected UUID string")?;
            Ok(SqlValue::Blob(Uuid::parse_str(text)?.as_bytes().to_vec()))
        }
        Integer => Ok(SqlValue::Integer(
            value.as_i64().ok_or("Expected signed integer")?,
        )),
        Real => {
            let number = value
                .as_f64()
                .filter(|v| v.is_finite())
                .ok_or("Expected finite number")?;
            Ok(SqlValue::Real(number))
        }
        Text => Ok(SqlValue::Text(
            value.as_str().ok_or("Expected text")?.into(),
        )),
    }
}

fn validate(snapshot: &Snapshot) -> SyncResult<()> {
    if snapshot.schema_version != 1
        || snapshot.local_revision < 0
        || snapshot.tables.len() != TABLES.len()
    {
        return Err("Unsupported snapshot schema".into());
    }
    for table in TABLES {
        let rows = snapshot
            .tables
            .get(table.name)
            .ok_or("Missing business table")?;
        for row in rows {
            if row.len() != table.kinds.len() {
                return Err("Invalid snapshot column count".into());
            }
            for (value, kind) in row.iter().zip(table.kinds) {
                sql_value(value, *kind)?;
            }
        }
    }
    Ok(())
}

pub(crate) fn pack(snapshot: &Snapshot) -> SyncResult<Envelope> {
    validate(snapshot)?;
    let json = serde_json::to_vec(snapshot)?;
    if json.len() > MAX_JSON_BYTES {
        return Err("Workspace exceeds the 32 MiB snapshot limit".into());
    }
    let mut encoder = GzEncoder::new(Vec::new(), Compression::default());
    encoder.write_all(&json)?;
    let bytes = encoder.finish()?;
    if bytes.len() > MAX_COMPRESSED_BYTES {
        return Err("Workspace exceeds the 1 MiB compressed sync limit".into());
    }
    Ok(Envelope {
        sha256: format!("{:x}", Sha256::digest(&bytes)),
        payload: STANDARD.encode(bytes),
    })
}

pub(crate) fn unpack(envelope: &Envelope) -> SyncResult<Snapshot> {
    if envelope.payload.len() > MAX_COMPRESSED_BYTES.div_ceil(3) * 4 || envelope.sha256.len() != 64
    {
        return Err("Invalid snapshot envelope size".into());
    }
    let bytes = STANDARD.decode(&envelope.payload)?;
    if bytes.len() > MAX_COMPRESSED_BYTES
        || format!("{:x}", Sha256::digest(&bytes)) != envelope.sha256
    {
        return Err("Snapshot integrity check failed".into());
    }
    let mut decoder = GzDecoder::new(bytes.as_slice()).take((MAX_JSON_BYTES + 1) as u64);
    let mut json = Vec::new();
    decoder.read_to_end(&mut json)?;
    if json.len() > MAX_JSON_BYTES {
        return Err("Decompressed snapshot exceeds 32 MiB".into());
    }
    let snapshot = serde_json::from_slice(&json)?;
    validate(&snapshot)?;
    Ok(snapshot)
}

fn require_owner(conn: &Connection, owner: &str) -> SyncResult<SyncStatus> {
    let state = status(conn)?;
    if owner.trim().is_empty() || state.owner_key.as_deref() != Some(owner) {
        return Err("This workspace is not linked to that cloud account".into());
    }
    Ok(state)
}

/// The caller must supply a verified, pool-qualified Cognito identity, not UI input.
pub(crate) fn bind_account(conn: &mut Connection, owner: &str) -> SyncResult<()> {
    if owner.trim().is_empty() || owner.len() > 512 {
        return Err("Invalid cloud account identity".into());
    }
    let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let existing = status(&tx)?.owner_key;
    if existing.as_deref().is_some_and(|key| key != owner) {
        return Err(
            "Local records belong to another cloud account; use a separate workspace".into(),
        );
    }
    tx.execute("UPDATE sync_state SET owner_key=?1 WHERE id=1", [owner])?;
    tx.commit()?;
    Ok(())
}

pub(crate) fn pending_upload(conn: &Connection) -> SyncResult<Option<PendingUpload>> {
    let document: Option<String> = conn
        .query_row("SELECT document FROM sync_pending WHERE id=1", [], |r| {
            r.get(0)
        })
        .optional()?;
    document
        .map(|s| serde_json::from_str(&s).map_err(Into::into))
        .transpose()
}

pub(crate) fn prepare_upload(conn: &mut Connection, owner: &str) -> SyncResult<PendingUpload> {
    let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let state = require_owner(&tx, owner)?;
    require_stopped_timer(&tx)?;
    if let Some(pending) = pending_upload(&tx)? {
        return Ok(pending);
    }
    let pending = create_pending(&tx, state.cloud_version)?;
    tx.commit()?;
    Ok(pending)
}

fn create_pending(conn: &Connection, expected_version: i64) -> SyncResult<PendingUpload> {
    let snapshot = capture_rows(conn)?;
    let pending = PendingUpload {
        operation_id: Uuid::now_v7().to_string(),
        expected_version,
        local_revision: snapshot.local_revision,
        envelope: pack(&snapshot)?,
    };
    conn.execute(
        "INSERT INTO sync_pending(id,document) VALUES(1,?1)",
        [serde_json::to_string(&pending)?],
    )?;
    Ok(pending)
}

pub(crate) fn acknowledge(
    conn: &mut Connection,
    owner: &str,
    operation: &str,
    version: i64,
) -> SyncResult<()> {
    let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let state = require_owner(&tx, owner)?;
    let pending = pending_upload(&tx)?.ok_or("No pending upload to acknowledge")?;
    if pending.operation_id != operation
        || pending.expected_version.checked_add(1) != Some(version)
        || state.cloud_version != pending.expected_version
        || pending.local_revision > state.local_revision
    {
        return Err("Acknowledgement does not match the pending upload".into());
    }
    tx.execute(
        "UPDATE sync_state SET cloud_version=?1,synced_revision=?2 WHERE id=1",
        params![version, pending.local_revision],
    )?;
    tx.execute("DELETE FROM sync_pending WHERE id=1", [])?;
    tx.commit()?;
    Ok(())
}

/// Explicit replacement primitive. The coordinator must obtain the user's conflict choice first.
pub(crate) fn apply_remote(
    conn: &mut Connection,
    owner: &str,
    envelope: &Envelope,
    version: i64,
    revision: i64,
) -> SyncResult<String> {
    let snapshot = unpack(envelope)?;
    let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let state = require_owner(&tx, owner)?;
    if state.local_revision != revision {
        return Err("Local edits changed while syncing; retry before replacing".into());
    }
    require_stopped_timer(&tx)?;
    if version <= state.cloud_version {
        return Err("Cloud version must advance".into());
    }
    let backup_id = save_backup(&tx, state.cloud_version)?;
    replace_rows(&tx, &snapshot)?;
    tx.execute(
        "UPDATE sync_state SET synced_revision=local_revision,cloud_version=?1 WHERE id=1",
        [version],
    )?;
    tx.execute("DELETE FROM sync_pending WHERE id=1", [])?;
    tx.commit()?;
    Ok(backup_id)
}

fn save_backup(conn: &Connection, version: i64) -> SyncResult<String> {
    let backup_id = Uuid::now_v7().to_string();
    let backup = pack(&capture_rows(conn)?)?;
    conn.execute(
        "INSERT INTO sync_backups(id,cloud_version,document) VALUES(?1,?2,?3)",
        params![backup_id, version, serde_json::to_string(&backup)?],
    )?;
    Ok(backup_id)
}

fn replace_rows(conn: &Connection, snapshot: &Snapshot) -> SyncResult<()> {
    // Delete children before parents to honor RESTRICT even on legacy schemas.
    for name in [
        "time_entries",
        "invoice_line_items",
        "invoices",
        "tasks",
        "projects",
        "clients",
    ] {
        conn.execute(&format!("DELETE FROM {name}"), [])?;
    }
    for table in TABLES {
        let placeholders = vec!["?"; table.kinds.len()].join(",");
        let mut stmt = conn.prepare(&format!(
            "INSERT INTO {} ({}) VALUES ({})",
            table.name, table.columns, placeholders
        ))?;
        for row in &snapshot.tables[table.name] {
            let values = row
                .iter()
                .zip(table.kinds)
                .map(|(v, k)| sql_value(v, *k))
                .collect::<SyncResult<Vec<_>>>()?;
            stmt.execute(params_from_iter(values))?;
        }
    }
    Ok(())
}

#[derive(Serialize)]
pub(crate) struct BackupInfo {
    pub id: String,
    pub created: i64,
    pub cloud_version: i64,
}

pub(crate) fn list_backups(conn: &Connection) -> SyncResult<Vec<BackupInfo>> {
    let mut stmt = conn.prepare(
        "SELECT id,created,cloud_version FROM sync_backups ORDER BY created DESC,id DESC",
    )?;
    let rows = stmt.query_map([], |r| {
        Ok(BackupInfo {
            id: r.get(0)?,
            created: r.get(1)?,
            cloud_version: r.get(2)?,
        })
    })?;
    Ok(rows.collect::<Result<Vec<_>, _>>()?)
}

pub(crate) fn restore_backup(
    conn: &mut Connection,
    owner: &str,
    id: &str,
    revision: i64,
) -> SyncResult<()> {
    let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let state = require_owner(&tx, owner)?;
    require_stopped_timer(&tx)?;
    if state.local_revision != revision {
        return Err("Local records changed. Refresh before restoring a backup.".into());
    }
    if pending_upload(&tx)?.is_some() {
        return Err("Retry the pending sync before restoring a backup.".into());
    }
    let snapshot = unpack(&load_backup(&tx, id)?)?;
    save_backup(&tx, state.cloud_version)?;
    replace_rows(&tx, &snapshot)?;
    // Even an empty-to-empty restore is a new local choice, not a cloud acknowledgement.
    tx.execute(
        "UPDATE sync_state SET local_revision=local_revision+1 WHERE id=1",
        [],
    )?;
    tx.commit()?;
    Ok(())
}

pub(crate) fn load_backup(conn: &Connection, id: &str) -> SyncResult<Envelope> {
    let document: String =
        conn.query_row("SELECT document FROM sync_backups WHERE id=?1", [id], |r| {
            r.get(0)
        })?;
    let envelope: Envelope = serde_json::from_str(&document)?;
    unpack(&envelope)?;
    Ok(envelope)
}

fn require_stopped_timer(conn: &Connection) -> SyncResult<()> {
    let running: bool = conn.query_row(
        "SELECT EXISTS(SELECT 1 FROM time_entries WHERE started_at<>'' AND ended_at='')",
        [],
        |r| r.get(0),
    )?;
    if running {
        return Err("Stop the active timer before syncing".into());
    }
    Ok(())
}

/// Rebase only after an explicit conflict choice. Cloud CAS still protects newer remote edits.
pub(crate) fn keep_local(
    conn: &mut Connection,
    owner: &str,
    version: i64,
    revision: i64,
) -> SyncResult<PendingUpload> {
    let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let state = require_owner(&tx, owner)?;
    require_stopped_timer(&tx)?;
    if state.local_revision != revision || version <= state.cloud_version {
        return Err("Conflict choice is stale; refresh before choosing again".into());
    }
    tx.execute(
        "UPDATE sync_state SET cloud_version=?1 WHERE id=1",
        [version],
    )?;
    tx.execute("DELETE FROM sync_pending WHERE id=1", [])?;
    let pending = create_pending(&tx, version)?;
    tx.commit()?;
    Ok(pending)
}

#[cfg(test)]
mod tests;

pub(crate) mod coordinator;
