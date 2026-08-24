use std::{
    fs,
    path::{Path, PathBuf},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use argon2::{
    password_hash::{PasswordHash, PasswordHasher, PasswordVerifier, SaltString},
    Argon2,
};
use rand::rngs::OsRng;
use rusqlite::{
    params, params_from_iter, types::Type, types::Value, Connection, OptionalExtension,
};
use serde::{Deserialize, Serialize};
use tauri::State;
use uuid::Uuid;

type AppResult<T> = Result<T, String>;

const BASE_SCHEMA_SQL: &str = r#"
CREATE TABLE IF NOT EXISTS clients (
  id       BLOB NOT NULL PRIMARY KEY,
  created  INTEGER NOT NULL,
  updated  INTEGER NOT NULL,
  name     TEXT NOT NULL,
  email    TEXT NOT NULL DEFAULT '',
  phone    TEXT NOT NULL DEFAULT '',
  notes    TEXT NOT NULL DEFAULT '',
  archived INTEGER NOT NULL DEFAULT 0
) STRICT;

CREATE TRIGGER IF NOT EXISTS _clients__updated_trigger AFTER UPDATE ON clients FOR EACH ROW
  BEGIN UPDATE clients SET updated = UNIXEPOCH() WHERE id = OLD.id; END;

CREATE TABLE IF NOT EXISTS projects (
  id      BLOB NOT NULL PRIMARY KEY,
  created INTEGER NOT NULL,
  updated INTEGER NOT NULL,
  name    TEXT NOT NULL,
  client  BLOB NOT NULL REFERENCES clients(id) ON DELETE RESTRICT,
  active  INTEGER NOT NULL DEFAULT 1
) STRICT;

CREATE TRIGGER IF NOT EXISTS _projects__updated_trigger AFTER UPDATE ON projects FOR EACH ROW
  BEGIN UPDATE projects SET updated = UNIXEPOCH() WHERE id = OLD.id; END;

CREATE TABLE IF NOT EXISTS tasks (
  id      BLOB NOT NULL PRIMARY KEY,
  created INTEGER NOT NULL,
  updated INTEGER NOT NULL,
  name    TEXT NOT NULL,
  project BLOB NOT NULL REFERENCES projects(id) ON DELETE CASCADE
) STRICT;

CREATE TRIGGER IF NOT EXISTS _tasks__updated_trigger AFTER UPDATE ON tasks FOR EACH ROW
  BEGIN UPDATE tasks SET updated = UNIXEPOCH() WHERE id = OLD.id; END;

CREATE TABLE IF NOT EXISTS invoices (
  id             BLOB NOT NULL PRIMARY KEY,
  created        INTEGER NOT NULL,
  updated        INTEGER NOT NULL,
  invoice_number TEXT NOT NULL UNIQUE,
  client         BLOB NOT NULL REFERENCES clients(id) ON DELETE RESTRICT,
  date_from      TEXT NOT NULL DEFAULT '',
  date_to        TEXT NOT NULL DEFAULT '',
  issue_date     TEXT NOT NULL DEFAULT '',
  due_date       TEXT NOT NULL DEFAULT 'upon_receipt',
  po_number      TEXT NOT NULL DEFAULT '',
  subject        TEXT NOT NULL DEFAULT '',
  notes          TEXT NOT NULL DEFAULT '',
  discount       REAL NOT NULL DEFAULT 0,
  currency       TEXT NOT NULL DEFAULT 'USD',
  status         TEXT NOT NULL DEFAULT 'draft'
) STRICT;

CREATE TRIGGER IF NOT EXISTS _invoices__updated_trigger AFTER UPDATE ON invoices FOR EACH ROW
  BEGIN UPDATE invoices SET updated = UNIXEPOCH() WHERE id = OLD.id; END;

CREATE TABLE IF NOT EXISTS invoice_line_items (
  id               BLOB NOT NULL PRIMARY KEY,
  created          INTEGER NOT NULL,
  updated          INTEGER NOT NULL,
  invoice          BLOB NOT NULL REFERENCES invoices(id) ON DELETE CASCADE,
  description      TEXT NOT NULL DEFAULT '',
  quantity         REAL NOT NULL DEFAULT 1,
  unit_price       REAL NOT NULL DEFAULT 0,
  item_type        TEXT NOT NULL DEFAULT 'service',
  sort_order       INTEGER NOT NULL DEFAULT 0,
  source_entry_ids TEXT NOT NULL DEFAULT '[]'
) STRICT;

CREATE TRIGGER IF NOT EXISTS _invoice_line_items__updated_trigger AFTER UPDATE ON invoice_line_items FOR EACH ROW
  BEGIN UPDATE invoice_line_items SET updated = UNIXEPOCH() WHERE id = OLD.id; END;

CREATE TABLE IF NOT EXISTS time_entries (
  id         BLOB NOT NULL PRIMARY KEY,
  created    INTEGER NOT NULL,
  updated    INTEGER NOT NULL,
  project    BLOB NOT NULL REFERENCES projects(id) ON DELETE RESTRICT,
  task       BLOB REFERENCES tasks(id) ON DELETE SET NULL,
  date       TEXT NOT NULL,
  hours      REAL NOT NULL,
  notes      TEXT NOT NULL DEFAULT '',
  started_at TEXT NOT NULL DEFAULT '',
  ended_at   TEXT NOT NULL DEFAULT '',
  invoice_id BLOB REFERENCES invoices(id) ON DELETE SET NULL
) STRICT;

CREATE TRIGGER IF NOT EXISTS _time_entries__updated_trigger AFTER UPDATE ON time_entries FOR EACH ROW
  BEGIN UPDATE time_entries SET updated = UNIXEPOCH() WHERE id = OLD.id; END;

CREATE TABLE IF NOT EXISTS app_settings (
  key   TEXT PRIMARY KEY NOT NULL,
  value TEXT NOT NULL
) STRICT;

CREATE TABLE IF NOT EXISTS app_session (
  id           INTEGER PRIMARY KEY NOT NULL CHECK (id = 1),
  is_logged_in INTEGER NOT NULL,
  updated_at   TEXT NOT NULL
) STRICT;
"#;

pub struct AppState {
    db_path: PathBuf,
}

impl AppState {
    pub fn new(db_path: PathBuf) -> Self {
        Self { db_path }
    }
}

#[derive(Debug, Serialize)]
pub struct AuthStatus {
    pub initialized: bool,
    pub logged_in: bool,
}

#[derive(Debug, Serialize)]
pub struct ClientRecord {
    pub id: String,
    pub created: i64,
    pub updated: i64,
    pub name: String,
    pub email: String,
    pub phone: String,
    pub notes: String,
    pub archived: bool,
}

#[derive(Debug, Deserialize)]
pub struct SaveClientInput {
    pub name: String,
    pub email: String,
    pub phone: String,
    pub notes: String,
}

#[derive(Debug, Serialize)]
pub struct ProjectRecord {
    pub id: String,
    pub created: i64,
    pub updated: i64,
    pub name: String,
    pub client_id: String,
    pub client_name: String,
    pub active: bool,
}

#[derive(Debug, Deserialize)]
pub struct SaveProjectInput {
    pub name: String,
    pub client_id: String,
    pub active: bool,
}

#[derive(Debug, Serialize)]
pub struct TaskRecord {
    pub id: String,
    pub created: i64,
    pub updated: i64,
    pub name: String,
    pub project: String,
}

#[derive(Debug, Deserialize)]
pub struct CreateTaskInput {
    pub project_id: String,
    pub name: String,
}

#[derive(Debug, Serialize)]
pub struct TimeEntryRecord {
    pub id: String,
    pub created: i64,
    pub updated: i64,
    pub project_id: String,
    pub task_id: Option<String>,
    pub date: String,
    pub hours: f64,
    pub notes: String,
    pub started_at: String,
    pub ended_at: String,
    pub invoice_id: Option<String>,
    pub project_name: String,
    pub project_active: bool,
    pub client_id: String,
    pub client_name: String,
    pub task_name: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct CreateTimeEntryInput {
    pub project_id: String,
    pub task_id: Option<String>,
    pub date: String,
    pub hours: f64,
    pub notes: String,
    pub started_at: String,
    pub ended_at: String,
}

#[derive(Debug, Deserialize, Default)]
pub struct UpdateTimeEntryInput {
    pub project_id: Option<String>,
    pub task_id: Option<Option<String>>,
    pub date: Option<String>,
    pub hours: Option<f64>,
    pub notes: Option<String>,
    pub started_at: Option<String>,
    pub ended_at: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct InvoiceSummary {
    pub id: String,
    pub created: i64,
    pub updated: i64,
    pub invoice_number: String,
    pub client_id: String,
    pub client_name: String,
    pub date_from: String,
    pub date_to: String,
    pub issue_date: String,
    pub due_date: String,
    pub po_number: String,
    pub subject: String,
    pub notes: String,
    pub discount: f64,
    pub currency: String,
    pub status: String,
    pub total: f64,
}

#[derive(Debug, Serialize)]
pub struct InvoiceLineItem {
    pub id: String,
    pub invoice: String,
    pub description: String,
    pub quantity: f64,
    pub unit_price: f64,
    pub item_type: String,
    pub sort_order: i64,
    pub source_entry_ids: Vec<String>,
}

#[derive(Debug, Serialize)]
pub struct InvoiceDetail {
    pub invoice: InvoiceSummary,
    pub line_items: Vec<InvoiceLineItem>,
}

#[derive(Debug, Deserialize)]
pub struct SaveInvoiceLineItemInput {
    pub description: String,
    pub quantity: f64,
    pub unit_price: f64,
    pub item_type: String,
    pub source_entry_ids: Vec<String>,
}

#[derive(Debug, Deserialize)]
pub struct SaveInvoiceInput {
    pub id: Option<String>,
    pub invoice_number: String,
    pub client_id: String,
    pub date_from: String,
    pub date_to: String,
    pub issue_date: String,
    pub due_date: String,
    pub po_number: String,
    pub subject: String,
    pub notes: String,
    pub discount: f64,
    pub currency: String,
    pub line_items: Vec<SaveInvoiceLineItemInput>,
}

pub fn ensure_db_ready(db_path: &Path) -> AppResult<()> {
    if let Some(parent) = db_path.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }

    let conn = open_conn(db_path)?;
    bootstrap_schema(&conn)?;
    Ok(())
}

fn open_conn(db_path: &Path) -> AppResult<Connection> {
    let conn = Connection::open(db_path).map_err(|e| e.to_string())?;
    conn.busy_timeout(Duration::from_secs(5))
        .map_err(|e| e.to_string())?;
    conn.pragma_update(None, "foreign_keys", "ON")
        .map_err(|e| e.to_string())?;
    conn.pragma_update(None, "journal_mode", "WAL")
        .map_err(|e| e.to_string())?;
    Ok(conn)
}

fn connect(state: &State<'_, AppState>) -> AppResult<Connection> {
    let conn = open_conn(&state.db_path)?;
    bootstrap_schema(&conn)?;
    Ok(conn)
}

fn bootstrap_schema(conn: &Connection) -> AppResult<()> {
    conn.execute_batch(BASE_SCHEMA_SQL).map_err(|e| e.to_string())?;

    if !column_exists(conn, "time_entries", "invoice_id")? {
        conn.execute(
            "ALTER TABLE time_entries ADD COLUMN invoice_id BLOB REFERENCES invoices(id) ON DELETE SET NULL",
            [],
        )
        .map_err(|e| e.to_string())?;
    }

    if !column_exists(conn, "invoice_line_items", "source_entry_ids")? {
        conn.execute(
            "ALTER TABLE invoice_line_items ADD COLUMN source_entry_ids TEXT NOT NULL DEFAULT '[]'",
            [],
        )
        .map_err(|e| e.to_string())?;
    }

    conn.execute(
        "INSERT OR IGNORE INTO app_session (id, is_logged_in, updated_at) VALUES (1, 0, ?1)",
        [now_marker()],
    )
    .map_err(|e| e.to_string())?;

    Ok(())
}

fn column_exists(conn: &Connection, table: &str, column: &str) -> AppResult<bool> {
    let pragma = format!("PRAGMA table_info({table})");
    let mut stmt = conn.prepare(&pragma).map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map([], |row| row.get::<_, String>(1))
        .map_err(|e| e.to_string())?;

    for row in rows {
        if row.map_err(|e| e.to_string())? == column {
            return Ok(true);
        }
    }

    Ok(false)
}

fn now_unix() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64
}

fn now_marker() -> String {
    now_unix().to_string()
}

fn new_id_blob() -> Vec<u8> {
    Uuid::now_v7().into_bytes().to_vec()
}

fn decode_id(id: &str) -> AppResult<Vec<u8>> {
    Uuid::parse_str(id)
        .map(|uuid| uuid.into_bytes().to_vec())
        .map_err(|e| format!("Invalid id `{id}`: {e}"))
}

fn encode_id(blob: Vec<u8>) -> rusqlite::Result<String> {
    Uuid::from_slice(&blob)
        .map(|uuid| uuid.to_string())
        .map_err(|e| rusqlite::Error::FromSqlConversionFailure(blob.len(), Type::Blob, Box::new(e)))
}

fn encode_optional_id(blob: Option<Vec<u8>>) -> rusqlite::Result<Option<String>> {
    blob.map(encode_id).transpose()
}

fn parse_source_entry_ids(value: &str) -> Vec<String> {
    serde_json::from_str::<Vec<String>>(value).unwrap_or_default()
}

fn read_auth_status(conn: &Connection) -> AppResult<AuthStatus> {
    let initialized = conn
        .query_row(
            "SELECT value FROM app_settings WHERE key = 'owner_password_hash'",
            [],
            |row| row.get::<_, String>(0),
        )
        .optional()
        .map_err(|e| e.to_string())?
        .is_some();

    let logged_in = conn
        .query_row(
            "SELECT is_logged_in FROM app_session WHERE id = 1",
            [],
            |row| row.get::<_, i64>(0),
        )
        .optional()
        .map_err(|e| e.to_string())?
        .unwrap_or(0)
        != 0;

    Ok(AuthStatus {
        initialized,
        logged_in: initialized && logged_in,
    })
}

fn set_logged_in(conn: &Connection, logged_in: bool) -> AppResult<()> {
    conn.execute(
        "UPDATE app_session SET is_logged_in = ?1, updated_at = ?2 WHERE id = 1",
        params![if logged_in { 1 } else { 0 }, now_marker()],
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

fn set_owner_password(conn: &Connection, password: &str) -> AppResult<AuthStatus> {
    if password.trim().len() < 4 {
        return Err("Password must be at least 4 characters.".into());
    }

    let status = read_auth_status(conn)?;
    if status.initialized {
        return Err("Owner password is already set.".into());
    }

    let salt = SaltString::generate(&mut OsRng);
    let password_hash = Argon2::default()
        .hash_password(password.as_bytes(), &salt)
        .map_err(|e| e.to_string())?
        .to_string();

    conn.execute(
        "INSERT INTO app_settings (key, value) VALUES ('owner_password_hash', ?1)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        [password_hash],
    )
    .map_err(|e| e.to_string())?;

    set_logged_in(conn, true)?;
    read_auth_status(conn)
}

fn verify_owner_password(conn: &Connection, password: &str) -> AppResult<AuthStatus> {
    let password_hash = conn
        .query_row(
            "SELECT value FROM app_settings WHERE key = 'owner_password_hash'",
            [],
            |row| row.get::<_, String>(0),
        )
        .optional()
        .map_err(|e| e.to_string())?
        .ok_or_else(|| "Password has not been set up yet.".to_string())?;

    let parsed_hash = PasswordHash::new(&password_hash).map_err(|e| e.to_string())?;
    Argon2::default()
        .verify_password(password.as_bytes(), &parsed_hash)
        .map_err(|_| "Invalid password.".to_string())?;

    set_logged_in(conn, true)?;
    read_auth_status(conn)
}

fn map_client_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<ClientRecord> {
    Ok(ClientRecord {
        id: encode_id(row.get(0)?)?,
        created: row.get(1)?,
        updated: row.get(2)?,
        name: row.get(3)?,
        email: row.get(4)?,
        phone: row.get(5)?,
        notes: row.get(6)?,
        archived: row.get::<_, i64>(7)? != 0,
    })
}

fn map_project_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<ProjectRecord> {
    Ok(ProjectRecord {
        id: encode_id(row.get(0)?)?,
        created: row.get(1)?,
        updated: row.get(2)?,
        name: row.get(3)?,
        client_id: encode_id(row.get(4)?)?,
        client_name: row.get(5)?,
        active: row.get::<_, i64>(6)? != 0,
    })
}

fn map_task_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<TaskRecord> {
    Ok(TaskRecord {
        id: encode_id(row.get(0)?)?,
        created: row.get(1)?,
        updated: row.get(2)?,
        name: row.get(3)?,
        project: encode_id(row.get(4)?)?,
    })
}

fn map_time_entry_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<TimeEntryRecord> {
    Ok(TimeEntryRecord {
        id: encode_id(row.get(0)?)?,
        created: row.get(1)?,
        updated: row.get(2)?,
        project_id: encode_id(row.get(3)?)?,
        task_id: encode_optional_id(row.get(4)?)?,
        date: row.get(5)?,
        hours: row.get(6)?,
        notes: row.get(7)?,
        started_at: row.get(8)?,
        ended_at: row.get(9)?,
        invoice_id: encode_optional_id(row.get(10)?)?,
        project_name: row.get(11)?,
        project_active: row.get::<_, i64>(12)? != 0,
        client_id: encode_id(row.get(13)?)?,
        client_name: row.get(14)?,
        task_name: row.get(15)?,
    })
}

fn map_invoice_summary_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<InvoiceSummary> {
    Ok(InvoiceSummary {
        id: encode_id(row.get(0)?)?,
        created: row.get(1)?,
        updated: row.get(2)?,
        invoice_number: row.get(3)?,
        client_id: encode_id(row.get(4)?)?,
        client_name: row.get(5)?,
        date_from: row.get(6)?,
        date_to: row.get(7)?,
        issue_date: row.get(8)?,
        due_date: row.get(9)?,
        po_number: row.get(10)?,
        subject: row.get(11)?,
        notes: row.get(12)?,
        discount: row.get(13)?,
        currency: row.get(14)?,
        status: row.get(15)?,
        total: row.get(16)?,
    })
}

fn map_invoice_line_item_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<InvoiceLineItem> {
    let source_entry_ids: String = row.get(7)?;
    Ok(InvoiceLineItem {
        id: encode_id(row.get(0)?)?,
        invoice: encode_id(row.get(1)?)?,
        description: row.get(2)?,
        quantity: row.get(3)?,
        unit_price: row.get(4)?,
        item_type: row.get(5)?,
        sort_order: row.get(6)?,
        source_entry_ids: parse_source_entry_ids(&source_entry_ids),
    })
}

#[tauri::command]
pub fn auth_status(state: State<'_, AppState>) -> AppResult<AuthStatus> {
    let conn = connect(&state)?;
    read_auth_status(&conn)
}

#[tauri::command]
pub fn setup_owner_password(state: State<'_, AppState>, password: String) -> AppResult<AuthStatus> {
    let conn = connect(&state)?;
    set_owner_password(&conn, &password)
}

#[tauri::command]
pub fn login(state: State<'_, AppState>, password: String) -> AppResult<AuthStatus> {
    let conn = connect(&state)?;
    verify_owner_password(&conn, &password)
}

#[tauri::command]
pub fn logout(state: State<'_, AppState>) -> AppResult<()> {
    let conn = connect(&state)?;
    set_logged_in(&conn, false)
}

#[tauri::command]
pub fn list_clients(
    state: State<'_, AppState>,
    include_archived: Option<bool>,
) -> AppResult<Vec<ClientRecord>> {
    let conn = connect(&state)?;
    let sql = if include_archived.unwrap_or(false) {
        "SELECT id, created, updated, name, email, phone, notes, archived FROM clients ORDER BY name"
    } else {
        "SELECT id, created, updated, name, email, phone, notes, archived FROM clients WHERE archived = 0 ORDER BY name"
    };
    let mut stmt = conn.prepare(sql).map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map([], map_client_row)
        .map_err(|e| e.to_string())?;
    rows.collect::<rusqlite::Result<Vec<_>>>()
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn create_client(state: State<'_, AppState>, input: SaveClientInput) -> AppResult<String> {
    let conn = connect(&state)?;
    let id = new_id_blob();
    let now = now_unix();
    conn.execute(
        "INSERT INTO clients (id, created, updated, name, email, phone, notes, archived)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, 0)",
        params![id, now, now, input.name, input.email, input.phone, input.notes],
    )
    .map_err(|e| e.to_string())?;
    Ok(Uuid::from_slice(&id).map_err(|e| e.to_string())?.to_string())
}

#[tauri::command]
pub fn update_client(
    state: State<'_, AppState>,
    id: String,
    input: SaveClientInput,
) -> AppResult<()> {
    let conn = connect(&state)?;
    conn.execute(
        "UPDATE clients SET name = ?1, email = ?2, phone = ?3, notes = ?4 WHERE id = ?5",
        params![
            input.name,
            input.email,
            input.phone,
            input.notes,
            decode_id(&id)?
        ],
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

#[tauri::command]
pub fn set_client_archived(
    state: State<'_, AppState>,
    id: String,
    archived: bool,
) -> AppResult<()> {
    let conn = connect(&state)?;
    conn.execute(
        "UPDATE clients SET archived = ?1 WHERE id = ?2",
        params![if archived { 1 } else { 0 }, decode_id(&id)?],
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

#[tauri::command]
pub fn list_projects(
    state: State<'_, AppState>,
    include_inactive: Option<bool>,
) -> AppResult<Vec<ProjectRecord>> {
    let conn = connect(&state)?;
    let sql = if include_inactive.unwrap_or(false) {
        "SELECT p.id, p.created, p.updated, p.name, p.client, c.name, p.active
         FROM projects p
         JOIN clients c ON c.id = p.client
         ORDER BY p.name"
    } else {
        "SELECT p.id, p.created, p.updated, p.name, p.client, c.name, p.active
         FROM projects p
         JOIN clients c ON c.id = p.client
         WHERE p.active = 1
         ORDER BY p.name"
    };
    let mut stmt = conn.prepare(sql).map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map([], map_project_row)
        .map_err(|e| e.to_string())?;
    rows.collect::<rusqlite::Result<Vec<_>>>()
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn create_project(state: State<'_, AppState>, input: SaveProjectInput) -> AppResult<String> {
    let conn = connect(&state)?;
    let id = new_id_blob();
    let now = now_unix();
    let client_id = decode_id(&input.client_id)?;
    conn.execute(
        "INSERT INTO projects (id, created, updated, name, client, active)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        params![
            &id,
            now,
            now,
            input.name,
            client_id,
            if input.active { 1 } else { 0 }
        ],
    )
    .map_err(|e| e.to_string())?;
    Ok(Uuid::from_slice(&id).map_err(|e| e.to_string())?.to_string())
}

#[tauri::command]
pub fn update_project(
    state: State<'_, AppState>,
    id: String,
    input: SaveProjectInput,
) -> AppResult<()> {
    let conn = connect(&state)?;
    conn.execute(
        "UPDATE projects SET name = ?1, client = ?2, active = ?3 WHERE id = ?4",
        params![
            input.name,
            decode_id(&input.client_id)?,
            if input.active { 1 } else { 0 },
            decode_id(&id)?
        ],
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

#[tauri::command]
pub fn set_project_active(
    state: State<'_, AppState>,
    id: String,
    active: bool,
) -> AppResult<()> {
    let conn = connect(&state)?;
    conn.execute(
        "UPDATE projects SET active = ?1 WHERE id = ?2",
        params![if active { 1 } else { 0 }, decode_id(&id)?],
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

#[tauri::command]
pub fn list_tasks(state: State<'_, AppState>, project_id: Option<String>) -> AppResult<Vec<TaskRecord>> {
    let conn = connect(&state)?;
    let mut stmt = if project_id.is_some() {
        conn.prepare(
            "SELECT id, created, updated, name, project FROM tasks WHERE project = ?1 ORDER BY name",
        )
        .map_err(|e| e.to_string())?
    } else {
        conn.prepare("SELECT id, created, updated, name, project FROM tasks ORDER BY name")
            .map_err(|e| e.to_string())?
    };

    let rows = if let Some(project_id) = project_id {
        stmt.query_map([decode_id(&project_id)?], map_task_row)
            .map_err(|e| e.to_string())?
            .collect::<rusqlite::Result<Vec<_>>>()
            .map_err(|e| e.to_string())?
    } else {
        stmt.query_map([], map_task_row)
            .map_err(|e| e.to_string())?
            .collect::<rusqlite::Result<Vec<_>>>()
            .map_err(|e| e.to_string())?
    };

    Ok(rows)
}

#[tauri::command]
pub fn create_task(state: State<'_, AppState>, input: CreateTaskInput) -> AppResult<String> {
    let conn = connect(&state)?;
    let id = new_id_blob();
    let now = now_unix();
    conn.execute(
        "INSERT INTO tasks (id, created, updated, name, project) VALUES (?1, ?2, ?3, ?4, ?5)",
        params![&id, now, now, input.name, decode_id(&input.project_id)?],
    )
    .map_err(|e| e.to_string())?;
    Ok(Uuid::from_slice(&id).map_err(|e| e.to_string())?.to_string())
}

#[tauri::command]
pub fn delete_task(state: State<'_, AppState>, id: String) -> AppResult<()> {
    let conn = connect(&state)?;
    conn.execute("DELETE FROM tasks WHERE id = ?1", [decode_id(&id)?])
        .map_err(|e| e.to_string())?;
    Ok(())
}

#[tauri::command]
pub fn list_time_entries(
    state: State<'_, AppState>,
    start_date: String,
    end_date: String,
    min_hours: Option<f64>,
) -> AppResult<Vec<TimeEntryRecord>> {
    let conn = connect(&state)?;
    let mut stmt = conn
        .prepare(
            "SELECT
                te.id,
                te.created,
                te.updated,
                te.project,
                te.task,
                te.date,
                te.hours,
                te.notes,
                te.started_at,
                te.ended_at,
                te.invoice_id,
                p.name,
                p.active,
                p.client,
                c.name,
                t.name
             FROM time_entries te
             JOIN projects p ON p.id = te.project
             JOIN clients c ON c.id = p.client
             LEFT JOIN tasks t ON t.id = te.task
             WHERE te.date >= ?1 AND te.date <= ?2 AND te.hours > ?3
             ORDER BY te.date ASC, te.created DESC",
        )
        .map_err(|e| e.to_string())?;

    let rows = stmt
        .query_map(params![start_date, end_date, min_hours.unwrap_or(0.0)], map_time_entry_row)
        .map_err(|e| e.to_string())?;
    rows.collect::<rusqlite::Result<Vec<_>>>()
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn create_time_entry(
    state: State<'_, AppState>,
    input: CreateTimeEntryInput,
) -> AppResult<String> {
    let conn = connect(&state)?;
    let id = new_id_blob();
    let now = now_unix();
    conn.execute(
        "INSERT INTO time_entries (id, created, updated, project, task, date, hours, notes, started_at, ended_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
        params![
            &id,
            now,
            now,
            decode_id(&input.project_id)?,
            input.task_id.map(|value| decode_id(&value)).transpose()?,
            input.date,
            input.hours,
            input.notes,
            input.started_at,
            input.ended_at
        ],
    )
    .map_err(|e| e.to_string())?;
    Ok(Uuid::from_slice(&id).map_err(|e| e.to_string())?.to_string())
}

#[tauri::command]
pub fn update_time_entry(
    state: State<'_, AppState>,
    id: String,
    input: UpdateTimeEntryInput,
) -> AppResult<()> {
    let conn = connect(&state)?;
    let mut assignments = Vec::new();
    let mut values = Vec::new();

    if let Some(project_id) = input.project_id {
        assignments.push("project = ?");
        values.push(Value::Blob(decode_id(&project_id)?));
    }
    if let Some(task_id) = input.task_id {
        assignments.push("task = ?");
        values.push(match task_id {
            Some(task_id) => Value::Blob(decode_id(&task_id)?),
            None => Value::Null,
        });
    }
    if let Some(date) = input.date {
        assignments.push("date = ?");
        values.push(Value::Text(date));
    }
    if let Some(hours) = input.hours {
        assignments.push("hours = ?");
        values.push(Value::Real(hours));
    }
    if let Some(notes) = input.notes {
        assignments.push("notes = ?");
        values.push(Value::Text(notes));
    }
    if let Some(started_at) = input.started_at {
        assignments.push("started_at = ?");
        values.push(Value::Text(started_at));
    }
    if let Some(ended_at) = input.ended_at {
        assignments.push("ended_at = ?");
        values.push(Value::Text(ended_at));
    }

    if assignments.is_empty() {
        return Ok(());
    }

    let sql = format!("UPDATE time_entries SET {} WHERE id = ?", assignments.join(", "));
    values.push(Value::Blob(decode_id(&id)?));
    conn.execute(&sql, params_from_iter(values))
        .map_err(|e| e.to_string())?;
    Ok(())
}

#[tauri::command]
pub fn delete_time_entry(state: State<'_, AppState>, id: String) -> AppResult<()> {
    let conn = connect(&state)?;
    conn.execute("DELETE FROM time_entries WHERE id = ?1", [decode_id(&id)?])
        .map_err(|e| e.to_string())?;
    Ok(())
}

#[tauri::command]
pub fn list_invoices(state: State<'_, AppState>) -> AppResult<Vec<InvoiceSummary>> {
    let conn = connect(&state)?;
    let mut stmt = conn
        .prepare(
            "SELECT
                i.id,
                i.created,
                i.updated,
                i.invoice_number,
                i.client,
                c.name,
                i.date_from,
                i.date_to,
                i.issue_date,
                i.due_date,
                i.po_number,
                i.subject,
                i.notes,
                i.discount,
                i.currency,
                i.status,
                COALESCE((
                    SELECT SUM(li.quantity * li.unit_price)
                    FROM invoice_line_items li
                    WHERE li.invoice = i.id
                ), 0) * (1.0 - i.discount / 100.0)
             FROM invoices i
             JOIN clients c ON c.id = i.client
             ORDER BY i.created DESC",
        )
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map([], map_invoice_summary_row)
        .map_err(|e| e.to_string())?;
    rows.collect::<rusqlite::Result<Vec<_>>>()
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn update_invoice_status(
    state: State<'_, AppState>,
    id: String,
    status: String,
) -> AppResult<()> {
    let conn = connect(&state)?;
    conn.execute(
        "UPDATE invoices SET status = ?1 WHERE id = ?2",
        params![status, decode_id(&id)?],
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

#[tauri::command]
pub fn delete_invoice(state: State<'_, AppState>, id: String) -> AppResult<()> {
    let conn = connect(&state)?;
    conn.execute("DELETE FROM invoices WHERE id = ?1", [decode_id(&id)?])
        .map_err(|e| e.to_string())?;
    Ok(())
}

#[tauri::command]
pub fn get_last_invoice_number(state: State<'_, AppState>) -> AppResult<Option<String>> {
    let conn = connect(&state)?;
    conn.query_row(
        "SELECT invoice_number FROM invoices ORDER BY created DESC LIMIT 1",
        [],
        |row| row.get::<_, String>(0),
    )
    .optional()
    .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn get_invoice_detail(state: State<'_, AppState>, id: String) -> AppResult<InvoiceDetail> {
    let conn = connect(&state)?;
    let invoice_id = decode_id(&id)?;
    let invoice = conn
        .query_row(
            "SELECT
                i.id,
                i.created,
                i.updated,
                i.invoice_number,
                i.client,
                c.name,
                i.date_from,
                i.date_to,
                i.issue_date,
                i.due_date,
                i.po_number,
                i.subject,
                i.notes,
                i.discount,
                i.currency,
                i.status,
                COALESCE((
                    SELECT SUM(li.quantity * li.unit_price)
                    FROM invoice_line_items li
                    WHERE li.invoice = i.id
                ), 0) * (1.0 - i.discount / 100.0)
             FROM invoices i
             JOIN clients c ON c.id = i.client
             WHERE i.id = ?1",
            [&invoice_id],
            map_invoice_summary_row,
        )
        .map_err(|e| e.to_string())?;

    let mut stmt = conn
        .prepare(
            "SELECT id, invoice, description, quantity, unit_price, item_type, sort_order, source_entry_ids
             FROM invoice_line_items
             WHERE invoice = ?1
             ORDER BY sort_order ASC, created ASC",
        )
        .map_err(|e| e.to_string())?;
    let line_items = stmt
        .query_map([invoice_id], map_invoice_line_item_row)
        .map_err(|e| e.to_string())?
        .collect::<rusqlite::Result<Vec<_>>>()
        .map_err(|e| e.to_string())?;

    Ok(InvoiceDetail { invoice, line_items })
}

#[tauri::command]
pub fn list_uninvoiced_time(
    state: State<'_, AppState>,
    client_id: String,
    date_from: String,
    date_to: String,
    current_invoice_id: Option<String>,
) -> AppResult<Vec<TimeEntryRecord>> {
    let conn = connect(&state)?;
    let mut stmt = if current_invoice_id.is_some() {
        conn.prepare(
            "SELECT
                te.id,
                te.created,
                te.updated,
                te.project,
                te.task,
                te.date,
                te.hours,
                te.notes,
                te.started_at,
                te.ended_at,
                te.invoice_id,
                p.name,
                p.active,
                p.client,
                c.name,
                t.name
             FROM time_entries te
             JOIN projects p ON p.id = te.project
             JOIN clients c ON c.id = p.client
             LEFT JOIN tasks t ON t.id = te.task
             WHERE p.client = ?1
               AND te.date >= ?2
               AND te.date <= ?3
               AND (te.invoice_id IS NULL OR te.invoice_id = ?4)
             ORDER BY te.date ASC, te.created ASC",
        )
        .map_err(|e| e.to_string())?
    } else {
        conn.prepare(
            "SELECT
                te.id,
                te.created,
                te.updated,
                te.project,
                te.task,
                te.date,
                te.hours,
                te.notes,
                te.started_at,
                te.ended_at,
                te.invoice_id,
                p.name,
                p.active,
                p.client,
                c.name,
                t.name
             FROM time_entries te
             JOIN projects p ON p.id = te.project
             JOIN clients c ON c.id = p.client
             LEFT JOIN tasks t ON t.id = te.task
             WHERE p.client = ?1
               AND te.date >= ?2
               AND te.date <= ?3
               AND te.invoice_id IS NULL
             ORDER BY te.date ASC, te.created ASC",
        )
        .map_err(|e| e.to_string())?
    };

    let rows = if let Some(invoice_id) = current_invoice_id {
        stmt.query_map(
            params![
                decode_id(&client_id)?,
                date_from,
                date_to,
                decode_id(&invoice_id)?
            ],
            map_time_entry_row,
        )
        .map_err(|e| e.to_string())?
        .collect::<rusqlite::Result<Vec<_>>>()
        .map_err(|e| e.to_string())?
    } else {
        stmt.query_map(params![decode_id(&client_id)?, date_from, date_to], map_time_entry_row)
            .map_err(|e| e.to_string())?
            .collect::<rusqlite::Result<Vec<_>>>()
            .map_err(|e| e.to_string())?
    };

    Ok(rows)
}

#[tauri::command]
pub fn save_invoice(state: State<'_, AppState>, input: SaveInvoiceInput) -> AppResult<String> {
    let mut conn = connect(&state)?;
    let tx = conn.transaction().map_err(|e| e.to_string())?;
    let now = now_unix();
    let invoice_id = if let Some(id) = input.id.clone() {
        let invoice_id = decode_id(&id)?;
        tx.execute(
            "UPDATE invoices
             SET invoice_number = ?1,
                 client = ?2,
                 date_from = ?3,
                 date_to = ?4,
                 issue_date = ?5,
                 due_date = ?6,
                 po_number = ?7,
                 subject = ?8,
                 notes = ?9,
                 discount = ?10,
                 currency = ?11
             WHERE id = ?12",
            params![
                input.invoice_number,
                decode_id(&input.client_id)?,
                input.date_from,
                input.date_to,
                input.issue_date,
                input.due_date,
                input.po_number,
                input.subject,
                input.notes,
                input.discount,
                input.currency,
                invoice_id.clone()
            ],
        )
        .map_err(|e| e.to_string())?;
        invoice_id
    } else {
        let invoice_id = new_id_blob();
        tx.execute(
            "INSERT INTO invoices (
                id, created, updated, invoice_number, client, date_from, date_to,
                issue_date, due_date, po_number, subject, notes, discount, currency, status
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, 'draft')",
            params![
                &invoice_id,
                now,
                now,
                input.invoice_number,
                decode_id(&input.client_id)?,
                input.date_from,
                input.date_to,
                input.issue_date,
                input.due_date,
                input.po_number,
                input.subject,
                input.notes,
                input.discount,
                input.currency
            ],
        )
        .map_err(|e| e.to_string())?;
        invoice_id
    };

    let previous_source_ids = {
        let mut stmt = tx
            .prepare(
                "SELECT source_entry_ids FROM invoice_line_items WHERE invoice = ?1",
            )
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([invoice_id.clone()], |row| row.get::<_, String>(0))
            .map_err(|e| e.to_string())?
            .collect::<rusqlite::Result<Vec<_>>>()
            .map_err(|e| e.to_string())?;
        rows.into_iter()
            .flat_map(|value| parse_source_entry_ids(&value))
            .filter(|value| Uuid::parse_str(value).is_ok())
            .collect::<std::collections::BTreeSet<_>>()
    };

    tx.execute(
        "DELETE FROM invoice_line_items WHERE invoice = ?1",
        [invoice_id.clone()],
    )
    .map_err(|e| e.to_string())?;

    let next_source_ids = input
        .line_items
        .iter()
        .flat_map(|item| item.source_entry_ids.iter().cloned())
        .filter(|value| Uuid::parse_str(value).is_ok())
        .collect::<std::collections::BTreeSet<_>>();

    for removed_id in previous_source_ids.difference(&next_source_ids) {
        tx.execute(
            "UPDATE time_entries SET invoice_id = NULL WHERE id = ?1",
            [decode_id(removed_id)?],
        )
        .map_err(|e| e.to_string())?;
    }

    for (index, item) in input.line_items.into_iter().enumerate() {
        let line_item_id = new_id_blob();
        tx.execute(
            "INSERT INTO invoice_line_items (
                id, created, updated, invoice, description, quantity, unit_price,
                item_type, sort_order, source_entry_ids
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
            params![
                &line_item_id,
                now,
                now,
                &invoice_id,
                item.description,
                item.quantity,
                item.unit_price,
                item.item_type,
                index as i64,
                serde_json::to_string(&item.source_entry_ids).map_err(|e| e.to_string())?
            ],
        )
        .map_err(|e| e.to_string())?;

        for source_entry_id in item.source_entry_ids {
            if Uuid::parse_str(&source_entry_id).is_err() {
                continue;
            }
            tx.execute(
                "UPDATE time_entries SET invoice_id = ?1 WHERE id = ?2",
                params![&invoice_id, decode_id(&source_entry_id)?],
            )
            .map_err(|e| e.to_string())?;
        }
    }

    tx.commit().map_err(|e| e.to_string())?;
    Ok(Uuid::from_slice(&invoice_id)
        .map_err(|e| e.to_string())?
        .to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_db_path(name: &str) -> PathBuf {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        std::env::temp_dir().join(format!("timekeeper-{name}-{nonce}.db"))
    }

    #[test]
    fn bootstrap_creates_local_auth_and_invoice_schema() {
        let path = temp_db_path("bootstrap");
        ensure_db_ready(&path).unwrap();

        let conn = open_conn(&path).unwrap();
        assert!(column_exists(&conn, "time_entries", "invoice_id").unwrap());
        assert!(column_exists(&conn, "invoice_line_items", "source_entry_ids").unwrap());

        let status = read_auth_status(&conn).unwrap();
        assert!(!status.initialized);
        assert!(!status.logged_in);

        let _ = fs::remove_file(path);
    }

    #[test]
    fn bootstrap_upgrades_legacy_invoice_line_items() {
        let path = temp_db_path("legacy");
        let conn = Connection::open(&path).unwrap();
        conn.execute_batch(
            r#"
            CREATE TABLE clients (id BLOB PRIMARY KEY, created INTEGER NOT NULL, updated INTEGER NOT NULL, name TEXT NOT NULL, email TEXT NOT NULL DEFAULT '', phone TEXT NOT NULL DEFAULT '', notes TEXT NOT NULL DEFAULT '', archived INTEGER NOT NULL DEFAULT 0) STRICT;
            CREATE TABLE projects (id BLOB PRIMARY KEY, created INTEGER NOT NULL, updated INTEGER NOT NULL, name TEXT NOT NULL, client BLOB NOT NULL, active INTEGER NOT NULL DEFAULT 1) STRICT;
            CREATE TABLE tasks (id BLOB PRIMARY KEY, created INTEGER NOT NULL, updated INTEGER NOT NULL, name TEXT NOT NULL, project BLOB NOT NULL) STRICT;
            CREATE TABLE invoices (id BLOB PRIMARY KEY, created INTEGER NOT NULL, updated INTEGER NOT NULL, invoice_number TEXT NOT NULL UNIQUE, client BLOB NOT NULL, date_from TEXT NOT NULL DEFAULT '', date_to TEXT NOT NULL DEFAULT '', issue_date TEXT NOT NULL DEFAULT '', due_date TEXT NOT NULL DEFAULT 'upon_receipt', po_number TEXT NOT NULL DEFAULT '', subject TEXT NOT NULL DEFAULT '', notes TEXT NOT NULL DEFAULT '', discount REAL NOT NULL DEFAULT 0, currency TEXT NOT NULL DEFAULT 'USD', status TEXT NOT NULL DEFAULT 'draft') STRICT;
            CREATE TABLE invoice_line_items (id BLOB PRIMARY KEY, created INTEGER NOT NULL, updated INTEGER NOT NULL, invoice BLOB NOT NULL, description TEXT NOT NULL DEFAULT '', quantity REAL NOT NULL DEFAULT 1, unit_price REAL NOT NULL DEFAULT 0, item_type TEXT NOT NULL DEFAULT 'service', sort_order INTEGER NOT NULL DEFAULT 0) STRICT;
            CREATE TABLE time_entries (id BLOB PRIMARY KEY, created INTEGER NOT NULL, updated INTEGER NOT NULL, project BLOB NOT NULL, task BLOB, date TEXT NOT NULL, hours REAL NOT NULL, notes TEXT NOT NULL DEFAULT '', started_at TEXT NOT NULL DEFAULT '', ended_at TEXT NOT NULL DEFAULT '') STRICT;
            "#,
        )
        .unwrap();
        drop(conn);

        ensure_db_ready(&path).unwrap();
        let conn = open_conn(&path).unwrap();
        assert!(column_exists(&conn, "time_entries", "invoice_id").unwrap());
        assert!(column_exists(&conn, "invoice_line_items", "source_entry_ids").unwrap());

        let _ = fs::remove_file(path);
    }

    #[test]
    fn owner_password_round_trip_updates_session() {
        let path = temp_db_path("auth");
        ensure_db_ready(&path).unwrap();
        let conn = open_conn(&path).unwrap();

        let status = set_owner_password(&conn, "test1234").unwrap();
        assert!(status.initialized);
        assert!(status.logged_in);

        set_logged_in(&conn, false).unwrap();
        let logged_out = read_auth_status(&conn).unwrap();
        assert!(logged_out.initialized);
        assert!(!logged_out.logged_in);

        let logged_back_in = verify_owner_password(&conn, "test1234").unwrap();
        assert!(logged_back_in.logged_in);

        let _ = fs::remove_file(path);
    }
}
