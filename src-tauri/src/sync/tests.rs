use super::*;
use crate::db;
use rusqlite::{params, Connection};
use serde_json::json;
use std::path::PathBuf;
use uuid::Uuid;

struct Database {
    conn: Connection,
    directory: PathBuf,
}

impl Database {
    fn new() -> Self {
        let directory = std::env::temp_dir().join(format!("timekeeper-sync-{}", Uuid::now_v7()));
        let path = directory.join("main.db");
        db::ensure_db_ready(&path).unwrap();
        Self {
            conn: db::open_conn(&path).unwrap(),
            directory,
        }
    }
}

impl Drop for Database {
    fn drop(&mut self) {
        // Unix permits removal while SQLite is open; tests never use the app data directory.
        let _ = std::fs::remove_dir_all(&self.directory);
    }
}

fn seed(conn: &Connection) {
    let ids: Vec<Vec<u8>> = (0..6).map(|_| Uuid::now_v7().as_bytes().to_vec()).collect();
    conn.execute(
        "INSERT INTO clients(id,created,updated,name) VALUES(?1,1,2,'Example client')",
        [&ids[0]],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO projects(id,created,updated,name,client) VALUES(?1,1,2,'Example project',?2)",
        params![ids[1], ids[0]],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO tasks(id,created,updated,name,project) VALUES(?1,1,2,'Example task',?2)",
        params![ids[2], ids[1]],
    )
    .unwrap();
    conn.execute("INSERT INTO invoices(id,created,updated,invoice_number,client,notes) VALUES(?1,1,2,'101',?2,'Payment instructions')", params![ids[3], ids[0]]).unwrap();
    conn.execute("INSERT INTO time_entries(id,created,updated,project,task,date,hours,invoice_id) VALUES(?1,1,2,?2,?3,'2026-07-14',2.5,?4)", params![ids[4], ids[1], ids[2], ids[3]]).unwrap();
    conn.execute("INSERT INTO invoice_line_items(id,created,updated,invoice,quantity,unit_price,source_entry_ids) VALUES(?1,1,2,?2,2.5,125,?3)", params![ids[5], ids[3], json!([Uuid::from_slice(&ids[4]).unwrap().to_string()]).to_string()]).unwrap();
}

#[test]
fn snapshot_round_trip_preserves_all_business_rows_but_never_auth() {
    let source = Database::new();
    seed(&source.conn);
    source
        .conn
        .execute(
            "INSERT INTO app_settings VALUES('owner_password_hash','secret-hash')",
            [],
        )
        .unwrap();
    source
        .conn
        .execute("UPDATE app_session SET is_logged_in=1", [])
        .unwrap();
    let snapshot = capture(&source.conn).unwrap();
    let json = serde_json::to_string(&snapshot).unwrap();
    assert!(!json.contains("secret-hash"));
    assert!(!json.contains("app_session"));
    assert_eq!(snapshot.tables.len(), 6);
    assert!(snapshot.tables.values().all(|rows| rows.len() == 1));

    let mut destination = Database::new();
    bind_account(&mut destination.conn, "owner-a").unwrap();
    apply_remote(
        &mut destination.conn,
        "owner-a",
        &pack(&snapshot).unwrap(),
        1,
        0,
    )
    .unwrap();
    assert_eq!(capture(&destination.conn).unwrap().tables, snapshot.tables);
    assert_eq!(
        destination
            .conn
            .query_row("SELECT is_logged_in FROM app_session", [], |r| r
                .get::<_, i64>(0))
            .unwrap(),
        0
    );
    assert_eq!(status(&destination.conn).unwrap().cloud_version, 1);
    assert!(!status(&destination.conn).unwrap().dirty());
}

#[test]
fn revisions_track_writes_and_do_not_rewrite_existing_rows_on_bootstrap() {
    let database = Database::new();
    assert_eq!(status(&database.conn).unwrap().local_revision, 0);
    seed(&database.conn);
    let before = capture(&database.conn).unwrap();
    initialize(&database.conn).unwrap();
    assert_eq!(capture(&database.conn).unwrap(), before);
    database
        .conn
        .execute("UPDATE clients SET name='Edited'", [])
        .unwrap();
    let updated = status(&database.conn).unwrap().local_revision;
    assert!(updated > before.local_revision);
    database
        .conn
        .execute("DELETE FROM time_entries", [])
        .unwrap();
    assert!(status(&database.conn).unwrap().local_revision > updated);
}

#[test]
fn restore_rejects_intervening_edits_and_retains_displaced_data() {
    let remote = Database::new();
    seed(&remote.conn);
    let envelope = pack(&capture(&remote.conn).unwrap()).unwrap();
    let mut local = Database::new();
    bind_account(&mut local.conn, "owner-a").unwrap();
    let observed = status(&local.conn).unwrap().local_revision;
    seed(&local.conn);
    assert!(apply_remote(&mut local.conn, "owner-a", &envelope, 1, observed).is_err());
    let before = capture(&local.conn).unwrap();
    let backup_id = apply_remote(
        &mut local.conn,
        "owner-a",
        &envelope,
        1,
        before.local_revision,
    )
    .unwrap();
    let backup = load_backup(&local.conn, &backup_id).unwrap();
    assert_eq!(unpack(&backup).unwrap(), before);
    assert_eq!(
        capture(&local.conn).unwrap().tables,
        capture(&remote.conn).unwrap().tables
    );
}

#[test]
fn malformed_relations_roll_back_data_metadata_and_backup() {
    let mut database = Database::new();
    seed(&database.conn);
    bind_account(&mut database.conn, "owner-a").unwrap();
    let before = capture(&database.conn).unwrap();
    let mut invalid = before.clone();
    invalid.tables.get_mut("projects").unwrap()[0][4] = json!(Uuid::now_v7().to_string());
    let envelope = pack(&invalid).unwrap();
    assert!(apply_remote(
        &mut database.conn,
        "owner-a",
        &envelope,
        1,
        before.local_revision
    )
    .is_err());
    assert_eq!(capture(&database.conn).unwrap(), before);
    assert_eq!(status(&database.conn).unwrap().cloud_version, 0);
    assert_eq!(
        database
            .conn
            .query_row("SELECT count(*) FROM sync_backups", [], |r| r
                .get::<_, i64>(0))
            .unwrap(),
        0
    );
}

#[test]
fn pending_upload_survives_restart_and_acknowledges_only_exported_revision() {
    let mut database = Database::new();
    seed(&database.conn);
    bind_account(&mut database.conn, "owner-a").unwrap();
    let pending = prepare_upload(&mut database.conn, "owner-a").unwrap();
    database
        .conn
        .execute("UPDATE clients SET notes='Edited during upload'", [])
        .unwrap();
    assert_eq!(
        prepare_upload(&mut database.conn, "owner-a").unwrap(),
        pending
    );
    let reopened = db::open_conn(&database.directory.join("main.db")).unwrap();
    assert_eq!(pending_upload(&reopened).unwrap(), Some(pending.clone()));
    acknowledge(&mut database.conn, "owner-a", &pending.operation_id, 1).unwrap();
    let state = status(&database.conn).unwrap();
    assert_eq!(state.synced_revision, pending.local_revision);
    assert!(state.dirty());
    assert!(pending_upload(&database.conn).unwrap().is_none());
    let next = prepare_upload(&mut database.conn, "owner-a").unwrap();
    assert_eq!(next.expected_version, 1);
    assert_ne!(next.operation_id, pending.operation_id);
    assert!(acknowledge(&mut database.conn, "owner-a", &pending.operation_id, 1).is_err());
    assert_eq!(pending_upload(&database.conn).unwrap(), Some(next));
}

#[test]
fn account_binding_cannot_be_silently_replaced() {
    let mut database = Database::new();
    assert!(bind_account(&mut database.conn, " ").is_err());
    bind_account(&mut database.conn, "owner-a").unwrap();
    bind_account(&mut database.conn, "owner-a").unwrap();
    assert!(bind_account(&mut database.conn, "owner-b").is_err());
    assert!(prepare_upload(&mut database.conn, "owner-b").is_err());
    let pending = prepare_upload(&mut database.conn, "owner-a").unwrap();
    assert!(acknowledge(&mut database.conn, "owner-b", &pending.operation_id, 1).is_err());
    assert_eq!(pending_upload(&database.conn).unwrap(), Some(pending));
}

#[test]
fn envelopes_detect_tampering_and_reject_unknown_schema_or_columns() {
    let database = Database::new();
    let mut snapshot = capture(&database.conn).unwrap();
    let mut envelope = pack(&snapshot).unwrap();
    envelope.sha256 = "0".repeat(64);
    assert!(unpack(&envelope).is_err());
    snapshot.schema_version = 99;
    assert!(pack(&snapshot).is_err());
    snapshot.schema_version = 1;
    snapshot.tables.insert("app_settings".into(), vec![]);
    assert!(pack(&snapshot).is_err());
}

#[test]
fn active_timer_blocks_upload_and_replacement_including_after_restart() {
    let mut database = Database::new();
    seed(&database.conn);
    bind_account(&mut database.conn, "owner-a").unwrap();
    let snapshot = capture(&database.conn).unwrap();
    let pending = prepare_upload(&mut database.conn, "owner-a").unwrap();
    database
        .conn
        .execute(
            "UPDATE time_entries SET started_at='2026-12-04T10:00:00Z',ended_at=''",
            [],
        )
        .unwrap();
    let mut reopened = db::open_conn(&database.directory.join("main.db")).unwrap();
    assert!(prepare_upload(&mut reopened, "owner-a").is_err());
    let state = status(&database.conn).unwrap();
    assert!(apply_remote(
        &mut database.conn,
        "owner-a",
        &pack(&snapshot).unwrap(),
        1,
        state.local_revision
    )
    .is_err());
    assert_eq!(pending_upload(&database.conn).unwrap(), Some(pending));
    database
        .conn
        .execute(
            "UPDATE time_entries SET ended_at='2026-12-04T11:00:00Z'",
            [],
        )
        .unwrap();
    assert!(prepare_upload(&mut database.conn, "owner-a").is_ok());
}

#[test]
fn explicit_keep_local_rebases_without_losing_new_edits_or_accepting_stale_choice() {
    let mut database = Database::new();
    seed(&database.conn);
    bind_account(&mut database.conn, "owner-a").unwrap();
    let original = prepare_upload(&mut database.conn, "owner-a").unwrap();
    database
        .conn
        .execute("UPDATE clients SET name='Latest local edit'", [])
        .unwrap();
    assert!(keep_local(&mut database.conn, "owner-a", 3, original.local_revision).is_err());
    assert_eq!(
        pending_upload(&database.conn).unwrap(),
        Some(original.clone())
    );
    let revision = status(&database.conn).unwrap().local_revision;
    let replacement = keep_local(&mut database.conn, "owner-a", 3, revision).unwrap();
    assert_eq!(replacement.expected_version, 3);
    assert_eq!(
        unpack(&replacement.envelope).unwrap().tables,
        capture(&database.conn).unwrap().tables
    );
    assert_ne!(replacement.operation_id, original.operation_id);
    assert!(status(&database.conn).unwrap().dirty());
    assert!(acknowledge(&mut database.conn, "owner-a", &original.operation_id, 1).is_err());
    acknowledge(&mut database.conn, "owner-a", &replacement.operation_id, 4).unwrap();
    assert!(!status(&database.conn).unwrap().dirty());
}

#[test]
fn invalid_acknowledgements_do_not_clear_the_retry() {
    let mut database = Database::new();
    bind_account(&mut database.conn, "owner-a").unwrap();
    let pending = prepare_upload(&mut database.conn, "owner-a").unwrap();
    for version in [-1, 0, 2, i64::MAX] {
        assert!(acknowledge(
            &mut database.conn,
            "owner-a",
            &pending.operation_id,
            version
        )
        .is_err());
        assert_eq!(
            pending_upload(&database.conn).unwrap(),
            Some(pending.clone())
        );
    }
}

#[test]
fn typed_rows_reject_invalid_uuids_missing_tables_and_wrong_column_types() {
    let database = Database::new();
    seed(&database.conn);
    let original = capture(&database.conn).unwrap();
    for bad in [json!(null), json!(25), json!("not-a-uuid")] {
        let mut snapshot = original.clone();
        snapshot.tables.get_mut("clients").unwrap()[0][0] = bad;
        assert!(pack(&snapshot).is_err());
    }
    let mut snapshot = original.clone();
    snapshot.tables.get_mut("time_entries").unwrap()[0][6] = json!("2.5");
    assert!(pack(&snapshot).is_err());
    let mut snapshot = original.clone();
    snapshot.tables.get_mut("clients").unwrap()[0].push(json!("extra-column"));
    assert!(pack(&snapshot).is_err());
    let mut snapshot = original;
    snapshot.tables.remove("tasks");
    assert!(pack(&snapshot).is_err());
}

#[test]
fn oversized_compressed_and_decompressed_payloads_are_rejected() {
    use rand::{RngCore, SeedableRng};
    let database = Database::new();
    seed(&database.conn);
    let mut snapshot = capture(&database.conn).unwrap();
    let mut random = vec![0; 2 * MAX_COMPRESSED_BYTES];
    rand::rngs::StdRng::seed_from_u64(25).fill_bytes(&mut random);
    snapshot.tables.get_mut("clients").unwrap()[0][6] = json!(STANDARD.encode(random));
    assert!(pack(&snapshot)
        .unwrap_err()
        .to_string()
        .contains("compressed"));

    let mut encoder = GzEncoder::new(Vec::new(), Compression::fast());
    encoder.write_all(&vec![b' '; MAX_JSON_BYTES + 1]).unwrap();
    let bytes = encoder.finish().unwrap();
    let envelope = Envelope {
        sha256: format!("{:x}", Sha256::digest(&bytes)),
        payload: STANDARD.encode(bytes),
    };
    assert!(unpack(&envelope)
        .unwrap_err()
        .to_string()
        .contains("Decompressed"));
}

#[test]
fn backup_failure_prevents_any_replacement() {
    let mut database = Database::new();
    seed(&database.conn);
    bind_account(&mut database.conn, "owner-a").unwrap();
    let before = capture(&database.conn).unwrap();
    let empty = Database::new();
    let remote = pack(&capture(&empty.conn).unwrap()).unwrap();
    database.conn.execute_batch("CREATE TRIGGER reject_backup BEFORE INSERT ON sync_backups BEGIN SELECT RAISE(ABORT,'disk simulation'); END;").unwrap();
    assert!(apply_remote(
        &mut database.conn,
        "owner-a",
        &remote,
        1,
        before.local_revision
    )
    .is_err());
    assert_eq!(capture(&database.conn).unwrap(), before);
    assert_eq!(status(&database.conn).unwrap().cloud_version, 0);
}

#[test]
fn existing_pre_sync_database_keeps_records_and_is_marked_unsynced() {
    let database = Database::new();
    seed(&database.conn);
    let before = capture(&database.conn).unwrap().tables;
    for table in TABLES {
        for event in ["INSERT", "UPDATE", "DELETE"] {
            database
                .conn
                .execute_batch(&format!("DROP TRIGGER sync_{}_{event};", table.name))
                .unwrap();
        }
    }
    database
        .conn
        .execute_batch("DROP TABLE sync_state; DROP TABLE sync_pending; DROP TABLE sync_backups;")
        .unwrap();
    db::ensure_db_ready(&database.directory.join("main.db")).unwrap();
    assert_eq!(capture(&database.conn).unwrap().tables, before);
    let state = status(&database.conn).unwrap();
    assert!(state.dirty());
    assert!(state.owner_key.is_none());
    assert_eq!(state.cloud_version, 0);
}

#[test]
fn remote_deletions_and_nullable_relations_round_trip_without_resurrecting_rows() {
    let source = Database::new();
    seed(&source.conn);
    source
        .conn
        .execute(
            "UPDATE time_entries SET task=NULL,invoice_id=NULL,hours=0",
            [],
        )
        .unwrap();
    let snapshot = capture(&source.conn).unwrap();
    let mut local = Database::new();
    bind_account(&mut local.conn, "owner-a").unwrap();
    apply_remote(&mut local.conn, "owner-a", &pack(&snapshot).unwrap(), 1, 0).unwrap();
    assert_eq!(capture(&local.conn).unwrap().tables, snapshot.tables);
    let empty = Database::new();
    let empty_snapshot = capture(&empty.conn).unwrap();
    let revision = status(&local.conn).unwrap().local_revision;
    apply_remote(
        &mut local.conn,
        "owner-a",
        &pack(&empty_snapshot).unwrap(),
        2,
        revision,
    )
    .unwrap();
    assert_eq!(capture(&local.conn).unwrap().tables, empty_snapshot.tables);
    assert!(!status(&local.conn).unwrap().dirty());
}

#[test]
fn failed_conflict_rebase_preserves_the_pending_retry_and_known_version() {
    let mut database = Database::new();
    seed(&database.conn);
    bind_account(&mut database.conn, "owner-a").unwrap();
    let pending = prepare_upload(&mut database.conn, "owner-a").unwrap();
    database.conn.execute_batch("CREATE TRIGGER reject_retry BEFORE INSERT ON sync_pending BEGIN SELECT RAISE(ABORT,'disk simulation'); END;").unwrap();
    let revision = status(&database.conn).unwrap().local_revision;
    assert!(keep_local(&mut database.conn, "owner-a", 3, revision).is_err());
    assert_eq!(pending_upload(&database.conn).unwrap(), Some(pending));
    assert_eq!(status(&database.conn).unwrap().cloud_version, 0);
}

#[test]
fn replacing_from_wrong_account_or_stale_cloud_version_leaves_everything_unchanged() {
    let mut database = Database::new();
    seed(&database.conn);
    bind_account(&mut database.conn, "owner-a").unwrap();
    let before = capture(&database.conn).unwrap();
    let envelope = pack(&before).unwrap();
    let pending = prepare_upload(&mut database.conn, "owner-a").unwrap();
    assert!(apply_remote(
        &mut database.conn,
        "owner-b",
        &envelope,
        1,
        before.local_revision
    )
    .is_err());
    for version in [-1, 0] {
        assert!(apply_remote(
            &mut database.conn,
            "owner-a",
            &envelope,
            version,
            before.local_revision
        )
        .is_err());
    }
    assert_eq!(capture(&database.conn).unwrap(), before);
    assert_eq!(pending_upload(&database.conn).unwrap(), Some(pending));
}

#[test]
fn every_business_table_tracks_insert_update_and_delete_but_rolled_back_edits_do_not() {
    let mut database = Database::new();
    seed(&database.conn);
    assert_eq!(status(&database.conn).unwrap().local_revision, 6);
    for table in TABLES {
        let before = status(&database.conn).unwrap().local_revision;
        database
            .conn
            .execute(&format!("UPDATE {} SET created=created+1", table.name), [])
            .unwrap();
        assert!(
            status(&database.conn).unwrap().local_revision > before,
            "{} update untracked",
            table.name
        );
    }
    let before = capture(&database.conn).unwrap();
    {
        let tx = database.conn.transaction().unwrap();
        tx.execute("DELETE FROM time_entries", []).unwrap();
    }
    assert_eq!(capture(&database.conn).unwrap(), before);
    for name in [
        "time_entries",
        "invoice_line_items",
        "invoices",
        "tasks",
        "projects",
        "clients",
    ] {
        let before = status(&database.conn).unwrap().local_revision;
        database
            .conn
            .execute(&format!("DELETE FROM {name}"), [])
            .unwrap();
        assert!(
            status(&database.conn).unwrap().local_revision > before,
            "{name} delete untracked"
        );
    }
}

#[test]
fn explicit_remote_choice_saves_backup_and_retires_conflicting_upload() {
    let mut database = Database::new();
    seed(&database.conn);
    bind_account(&mut database.conn, "owner-a").unwrap();
    let pending = prepare_upload(&mut database.conn, "owner-a").unwrap();
    let before = capture(&database.conn).unwrap();
    let remote = Database::new();
    let backup_id = apply_remote(
        &mut database.conn,
        "owner-a",
        &pack(&capture(&remote.conn).unwrap()).unwrap(),
        5,
        before.local_revision,
    )
    .unwrap();
    assert_eq!(
        unpack(&load_backup(&database.conn, &backup_id).unwrap()).unwrap(),
        before
    );
    assert!(pending_upload(&database.conn).unwrap().is_none());
    assert!(acknowledge(&mut database.conn, "owner-a", &pending.operation_id, 1).is_err());
    assert_eq!(status(&database.conn).unwrap().cloud_version, 5);
}
