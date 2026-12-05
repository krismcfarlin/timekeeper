//! Serialized by the native account runtime; the transport never receives local credentials.

use crate::sync::{self as snapshot, Envelope, PendingUpload};
use rusqlite::Connection;
use serde::{Deserialize, Serialize};

#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Remote {
    pub version: i64,
    pub operation_id: Option<String>,
    pub envelope: Option<Envelope>,
}

#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Receipt {
    pub operation_id: String,
    pub version: i64,
    pub sha256: String,
}

pub(crate) enum TransferError {
    Conflict,
    Unauthorized,
    Unavailable,
    InvalidResponse,
}

impl TransferError {
    pub fn message(&self) -> String {
        match self {
            Self::Conflict => "Cloud records changed. Check for updates before choosing again.",
            Self::Unauthorized => "Cloud session expired. Sign in again; your local records are safe.",
            Self::Unavailable => "Cloud sync is unavailable. Your records are safe on this device; retry when online.",
            Self::InvalidResponse => "The sync service returned an invalid response. No replacement was applied.",
        }.into()
    }
}

pub(crate) trait Transport {
    fn fetch(&self) -> Result<Remote, TransferError>;
    fn upload(&self, pending: &PendingUpload) -> Result<Receipt, TransferError>;
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Action {
    KeepDevice,
    UseCloud,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Choice {
    pub action: Action,
    pub local_revision: i64,
    pub cloud_version: i64,
}

#[derive(Serialize)]
pub(crate) struct Outcome {
    pub kind: &'static str,
    pub local_revision: i64,
    pub cloud_version: i64,
    pub local_records: usize,
    pub cloud_records: usize,
}

fn acknowledge(
    conn: &mut Connection,
    owner: &str,
    p: &PendingUpload,
    receipt: Receipt,
) -> Result<(), String> {
    if receipt.sha256 != p.envelope.sha256 {
        return Err(TransferError::InvalidResponse.message());
    }
    snapshot::acknowledge(conn, owner, &receipt.operation_id, receipt.version)
        .map_err(|e| e.to_string())
}

pub(crate) fn run(
    conn: &mut Connection,
    owner: &str,
    cloud: &impl Transport,
    choice: Option<Choice>,
) -> Result<Outcome, String> {
    snapshot::require_owner(conn, owner).map_err(|e| e.to_string())?;
    snapshot::require_stopped_timer(conn).map_err(|e| e.to_string())?;
    let mut uploaded = false;
    // Reconcile a lost success before making any decisions from the current head.
    if let Some(p) = snapshot::pending_upload(conn).map_err(|e| e.to_string())? {
        match cloud.upload(&p) {
            Ok(receipt) => {
                acknowledge(conn, owner, &p, receipt)?;
                uploaded = true;
            }
            Err(TransferError::Conflict) => {}
            Err(e) => return Err(e.message()),
        }
    }
    let local = snapshot::capture(conn).map_err(|e| e.to_string())?;
    let state = snapshot::status(conn).map_err(|e| e.to_string())?;
    let remote = cloud.fetch().map_err(|e| e.message())?;
    if remote.version < state.cloud_version
        || remote.version < 0
        || (remote.version == 0 && (remote.envelope.is_some() || remote.operation_id.is_some()))
        || (remote.version > 0
            && (remote.envelope.is_none()
                || remote
                    .operation_id
                    .as_ref()
                    .is_none_or(|id| uuid::Uuid::parse_str(id).is_err())))
    {
        return Err(TransferError::InvalidResponse.message());
    }
    let local_records = local.tables.values().map(Vec::len).sum();
    let cloud_records = remote
        .envelope
        .as_ref()
        .map(|e| snapshot::unpack(e).map(|s| s.tables.values().map(Vec::len).sum::<usize>()))
        .transpose()
        .map_err(|e| e.to_string())?
        .unwrap_or(0);
    let outcome = |kind, revision| Outcome {
        kind,
        local_revision: revision,
        cloud_version: remote.version,
        local_records,
        cloud_records,
    };
    if let Some(ref choice) = choice {
        if choice.local_revision != local.local_revision
            || choice.cloud_version != remote.version
            || remote.version <= state.cloud_version
        {
            return Err("Conflict choice is stale. Check for updates and choose again.".into());
        }
    }
    if remote.version > state.cloud_version {
        let empty_new_device =
            state.cloud_version == 0 && local.local_revision == 0 && local_records == 0;
        if choice.is_none() && state.dirty() && !empty_new_device {
            return Ok(outcome("conflict", local.local_revision));
        }
        match choice.map(|c| c.action).unwrap_or(Action::UseCloud) {
            Action::UseCloud => {
                snapshot::apply_remote(
                    conn,
                    owner,
                    remote.envelope.as_ref().unwrap(),
                    remote.version,
                    local.local_revision,
                )
                .map_err(|e| e.to_string())?;
                return Ok(outcome(
                    "downloaded",
                    snapshot::status(conn)
                        .map_err(|e| e.to_string())?
                        .local_revision,
                ));
            }
            Action::KeepDevice => {
                snapshot::keep_local(conn, owner, remote.version, local.local_revision)
                    .map_err(|e| e.to_string())?;
            }
        }
    }
    if snapshot::status(conn).map_err(|e| e.to_string())?.dirty() {
        let pending = snapshot::prepare_upload(conn, owner).map_err(|e| e.to_string())?;
        let receipt = cloud.upload(&pending).map_err(|e| e.message())?;
        acknowledge(conn, owner, &pending, receipt)?;
        uploaded = true;
    }
    let state = snapshot::status(conn).map_err(|e| e.to_string())?;
    Ok(Outcome {
        kind: if uploaded { "uploaded" } else { "current" },
        cloud_version: state.cloud_version,
        ..outcome("current", state.local_revision)
    })
}

#[cfg(test)]
mod tests;
