use super::*;
use crate::{db, sync};
use std::{cell::RefCell, path::PathBuf};

struct Device {
    conn: rusqlite::Connection,
    directory: PathBuf,
}

impl Device {
    fn new() -> Self {
        let directory =
            std::env::temp_dir().join(format!("timekeeper-device-{}", uuid::Uuid::now_v7()));
        let path = directory.join("main.db");
        db::ensure_db_ready(&path).unwrap();
        let mut conn = db::open_conn(&path).unwrap();
        sync::bind_account(&mut conn, "verified-pool|user").unwrap();
        Self { conn, directory }
    }

    fn edit(&self, name: &str) {
        self.conn
            .execute(
                "INSERT INTO clients(id,created,updated,name) VALUES(uuid_v7(),1,1,?1)",
                [name],
            )
            .unwrap();
    }

    fn run(&mut self, cloud: &impl Transport, choice: Option<Choice>) -> Result<Outcome, String> {
        run(&mut self.conn, "verified-pool|user", cloud, choice)
    }
}

impl Drop for Device {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.directory);
    }
}

#[derive(Default)]
struct Cloud {
    head: RefCell<Option<Remote>>,
    receipts: RefCell<std::collections::HashMap<String, Receipt>>,
    lose_response: std::cell::Cell<bool>,
}

impl Transport for Cloud {
    fn fetch(&self) -> Result<Remote, TransferError> {
        Ok(self.head.borrow().clone().unwrap_or(Remote {
            version: 0,
            operation_id: None,
            envelope: None,
        }))
    }

    fn upload(&self, pending: &sync::PendingUpload) -> Result<Receipt, TransferError> {
        if let Some(receipt) = self.receipts.borrow().get(&pending.operation_id) {
            return Ok(receipt.clone());
        }
        let mut head = self.head.borrow_mut();
        let version = head.as_ref().map_or(0, |h| h.version);
        if version != pending.expected_version {
            return Err(TransferError::Conflict);
        }
        let receipt = Receipt {
            operation_id: pending.operation_id.clone(),
            version: version + 1,
            sha256: pending.envelope.sha256.clone(),
        };
        *head = Some(Remote {
            version: version + 1,
            operation_id: Some(pending.operation_id.clone()),
            envelope: Some(pending.envelope.clone()),
        });
        self.receipts
            .borrow_mut()
            .insert(receipt.operation_id.clone(), receipt.clone());
        if self.lose_response.replace(false) {
            return Err(TransferError::Unavailable);
        }
        Ok(receipt)
    }
}

#[test]
fn two_devices_pull_upload_and_require_explicit_conflict_choice() {
    let cloud = Cloud::default();
    let mut a = Device::new();
    let mut b = Device::new();
    a.edit("A");
    assert_eq!(a.run(&cloud, None).unwrap().kind, "uploaded");
    assert_eq!(b.run(&cloud, None).unwrap().kind, "downloaded");
    assert_eq!(
        sync::capture(&a.conn).unwrap().tables,
        sync::capture(&b.conn).unwrap().tables
    );
    a.edit("A offline");
    b.edit("B offline");
    a.run(&cloud, None).unwrap();
    let conflict = b.run(&cloud, None).unwrap();
    assert_eq!(conflict.kind, "conflict");
    assert!(sync::status(&b.conn).unwrap().dirty());
    let choice = Choice {
        action: Action::UseCloud,
        local_revision: conflict.local_revision,
        cloud_version: conflict.cloud_version,
    };
    assert_eq!(b.run(&cloud, Some(choice)).unwrap().kind, "downloaded");
    assert_eq!(sync::list_backups(&b.conn).unwrap().len(), 2);
}

#[test]
fn first_pairing_with_existing_records_on_both_sides_needs_choice() {
    let cloud = Cloud::default();
    let mut a = Device::new();
    let mut b = Device::new();
    a.edit("A");
    b.edit("B");
    a.run(&cloud, None).unwrap();
    let before = sync::capture(&b.conn).unwrap();
    let conflict = b.run(&cloud, None).unwrap();
    assert_eq!(conflict.kind, "conflict");
    assert_eq!(sync::capture(&b.conn).unwrap(), before);
    b.run(
        &cloud,
        Some(Choice {
            action: Action::KeepDevice,
            local_revision: conflict.local_revision,
            cloud_version: conflict.cloud_version,
        }),
    )
    .unwrap();
    assert_eq!(sync::status(&b.conn).unwrap().cloud_version, 2);
    assert_eq!(a.run(&cloud, None).unwrap().kind, "downloaded");
    assert_eq!(sync::capture(&a.conn).unwrap().tables, before.tables);
}

#[test]
fn lost_success_retries_same_operation_before_capturing_new_edits() {
    let cloud = Cloud::default();
    let mut a = Device::new();
    a.edit("First");
    cloud.lose_response.set(true);
    assert!(a.run(&cloud, None).is_err());
    let pending = sync::pending_upload(&a.conn).unwrap().unwrap();
    a.edit("During outage");
    assert_eq!(a.run(&cloud, None).unwrap().kind, "uploaded");
    assert!(cloud.receipts.borrow().contains_key(&pending.operation_id));
    assert_eq!(sync::status(&a.conn).unwrap().cloud_version, 2);
    assert!(!sync::status(&a.conn).unwrap().dirty());
}

#[test]
fn stale_choices_and_account_mismatch_never_replace_records() {
    let cloud = Cloud::default();
    let mut a = Device::new();
    let mut b = Device::new();
    a.edit("A");
    b.edit("B");
    a.run(&cloud, None).unwrap();
    let conflict = b.run(&cloud, None).unwrap();
    b.edit("New unsaved decision");
    let choice = Choice {
        action: Action::UseCloud,
        local_revision: conflict.local_revision,
        cloud_version: conflict.cloud_version,
    };
    let before = sync::capture(&b.conn).unwrap();
    assert!(b.run(&cloud, Some(choice)).is_err());
    assert!(run(&mut b.conn, "another-user", &cloud, None).is_err());
    assert_eq!(sync::capture(&b.conn).unwrap(), before);
}

#[test]
fn backup_restore_is_atomic_preserves_cloud_version_and_marks_dirty() {
    let cloud = Cloud::default();
    let mut a = Device::new();
    let mut b = Device::new();
    a.edit("Cloud");
    b.edit("Device");
    a.run(&cloud, None).unwrap();
    let before = sync::capture(&b.conn).unwrap();
    let conflict = b.run(&cloud, None).unwrap();
    b.run(
        &cloud,
        Some(Choice {
            action: Action::UseCloud,
            local_revision: conflict.local_revision,
            cloud_version: conflict.cloud_version,
        }),
    )
    .unwrap();
    let backups = sync::list_backups(&b.conn).unwrap();
    let revision = sync::status(&b.conn).unwrap().local_revision;
    sync::restore_backup(&mut b.conn, "verified-pool|user", &backups[0].id, revision).unwrap();
    assert_eq!(sync::capture(&b.conn).unwrap().tables, before.tables);
    assert_eq!(sync::status(&b.conn).unwrap().cloud_version, 1);
    assert!(sync::status(&b.conn).unwrap().dirty());
    assert!(
        sync::restore_backup(&mut b.conn, "verified-pool|user", &backups[0].id, revision).is_err()
    );
}

#[test]
fn malformed_receipt_never_acknowledges_pending_data() {
    struct BadCloud(Cloud);
    impl Transport for BadCloud {
        fn fetch(&self) -> Result<Remote, TransferError> {
            self.0.fetch()
        }
        fn upload(&self, p: &sync::PendingUpload) -> Result<Receipt, TransferError> {
            let mut r = self.0.upload(p)?;
            r.sha256 = "wrong".into();
            Ok(r)
        }
    }
    let mut a = Device::new();
    a.edit("A");
    assert!(a.run(&BadCloud(Cloud::default()), None).is_err());
    assert!(sync::pending_upload(&a.conn).unwrap().is_some());
    assert!(sync::status(&a.conn).unwrap().dirty());
}

#[test]
fn edits_during_download_prevent_replacement_and_keep_both_copies() {
    struct EditingCloud<'a> {
        cloud: &'a Cloud,
        conn: rusqlite::Connection,
    }
    impl Transport for EditingCloud<'_> {
        fn fetch(&self) -> Result<Remote, TransferError> {
            self.conn.execute("INSERT INTO clients(id,created,updated,name) VALUES(uuid_v7(),1,1,'During network')", []).unwrap();
            self.cloud.fetch()
        }
        fn upload(&self, p: &sync::PendingUpload) -> Result<Receipt, TransferError> {
            self.cloud.upload(p)
        }
    }
    let cloud = Cloud::default();
    let mut a = Device::new();
    let mut b = Device::new();
    a.edit("Initial");
    a.run(&cloud, None).unwrap();
    b.run(&cloud, None).unwrap();
    a.edit("Cloud change");
    a.run(&cloud, None).unwrap();
    let during = EditingCloud {
        cloud: &cloud,
        conn: db::open_conn(&b.directory.join("main.db")).unwrap(),
    };
    assert!(b
        .run(&during, None)
        .err()
        .unwrap()
        .contains("Local edits changed"));
    assert!(sync::capture(&b.conn).unwrap().tables["clients"]
        .iter()
        .any(|r| r[3] == "During network"));
    assert_eq!(sync::status(&b.conn).unwrap().cloud_version, 1);
    assert_eq!(b.run(&cloud, None).unwrap().kind, "conflict");
}

#[test]
fn active_timers_block_even_network_checks() {
    struct NoNetwork;
    impl Transport for NoNetwork {
        fn fetch(&self) -> Result<Remote, TransferError> {
            panic!("Must not contact cloud while tracking")
        }
        fn upload(&self, _: &sync::PendingUpload) -> Result<Receipt, TransferError> {
            panic!("Must not upload while tracking")
        }
    }
    let mut device = Device::new();
    device.edit("Timer client");
    device.conn.execute("INSERT INTO projects(id,created,updated,name,client) SELECT uuid_v7(),1,1,'Timer project',id FROM clients LIMIT 1", []).unwrap();
    device.conn.execute("INSERT INTO time_entries(id,created,updated,project,date,hours,started_at,ended_at) SELECT uuid_v7(),1,1,id,'2026-12-04',0.001,'2026-12-04T12:00:00Z','' FROM projects LIMIT 1", []).unwrap();
    assert!(device
        .run(&NoNetwork, None)
        .err()
        .unwrap()
        .contains("Stop the active timer"));
}

#[test]
fn a_newer_remote_version_invalidates_the_displayed_conflict_choice() {
    let cloud = Cloud::default();
    let mut a = Device::new();
    let mut b = Device::new();
    a.edit("A");
    b.edit("B");
    a.run(&cloud, None).unwrap();
    let conflict = b.run(&cloud, None).unwrap();
    a.edit("Another cloud edit");
    a.run(&cloud, None).unwrap();
    let before = sync::capture(&b.conn).unwrap();
    assert!(b
        .run(
            &cloud,
            Some(Choice {
                action: Action::KeepDevice,
                local_revision: conflict.local_revision,
                cloud_version: conflict.cloud_version
            })
        )
        .is_err());
    assert_eq!(sync::capture(&b.conn).unwrap(), before);
}
