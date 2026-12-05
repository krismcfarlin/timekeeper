use super::*;
use crate::{protocol::Envelope, Error};
use base64::{engine::general_purpose::STANDARD, Engine};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use tokio::sync::Mutex;
use uuid::Uuid;

type OwnerRecords = (Option<Stored>, HashMap<String, Receipt>);

#[derive(Default)]
struct Memory {
    records: Mutex<HashMap<String, OwnerRecords>>,
}

#[async_trait]
impl Store for Memory {
    async fn read(&self, owner: &str) -> Result<Option<Stored>> {
        Ok(self
            .records
            .lock()
            .await
            .get(owner)
            .and_then(|v| v.0.clone()))
    }
    async fn receipt(&self, owner: &str, operation: &str) -> Result<Option<Receipt>> {
        Ok(self
            .records
            .lock()
            .await
            .get(owner)
            .and_then(|v| v.1.get(operation).cloned()))
    }
    async fn commit(
        &self,
        owner: &str,
        previous: Option<&Stored>,
        upload: &Upload,
    ) -> Result<Receipt> {
        let mut records = self.records.lock().await;
        let entry = records.entry(owner.into()).or_default();
        if entry.0.as_ref() != previous || entry.1.contains_key(&upload.operation_id) {
            return Err(Error::Conflict);
        }
        let receipt = Receipt {
            operation_id: upload.operation_id.clone(),
            version: upload.expected_version + 1,
            sha256: upload.envelope.sha256.clone(),
        };
        entry.0 = Some(Stored {
            receipt: receipt.clone(),
            envelope: upload.envelope.clone(),
        });
        entry.1.insert(upload.operation_id.clone(), receipt.clone());
        Ok(receipt)
    }
}

fn request(version: i64, bytes: &[u8]) -> Upload {
    Upload {
        operation_id: Uuid::now_v7().to_string(),
        expected_version: version,
        envelope: Envelope {
            sha256: format!("{:x}", Sha256::digest(bytes)),
            payload: STANDARD.encode(bytes),
        },
    }
}

#[tokio::test]
async fn first_write_and_later_write_return_monotonic_versions() {
    let store = Memory::default();
    let first = upload(&store, "a", request(0, b"first")).await.unwrap();
    assert_eq!(first.version, 1);
    let second = upload(&store, "a", request(1, b"second")).await.unwrap();
    assert_eq!(second.version, 2);
    assert_eq!(store.read("a").await.unwrap().unwrap().receipt, second);
}

#[tokio::test]
async fn retry_returns_original_ack_even_after_head_advances() {
    let store = Memory::default();
    let original = request(0, b"first");
    let receipt = upload(&store, "a", original.clone()).await.unwrap();
    upload(&store, "a", request(1, b"second")).await.unwrap();
    assert_eq!(upload(&store, "a", original).await.unwrap(), receipt);
    assert_eq!(store.read("a").await.unwrap().unwrap().receipt.version, 2);
}

#[tokio::test]
async fn operation_reuse_with_different_content_or_base_is_rejected() {
    let store = Memory::default();
    let original = request(0, b"first");
    upload(&store, "a", original.clone()).await.unwrap();
    let mut changed = request(0, b"different");
    changed.operation_id = original.operation_id.clone();
    assert_eq!(
        upload(&store, "a", changed).await.unwrap_err(),
        Error::Conflict
    );
    let mut changed = original;
    changed.expected_version = 1;
    assert_eq!(
        upload(&store, "a", changed).await.unwrap_err(),
        Error::Conflict
    );
}

#[tokio::test]
async fn concurrent_device_updates_do_not_overwrite_each_other() {
    let store = Memory::default();
    let (a, b) = tokio::join!(
        upload(&store, "a", request(0, b"a")),
        upload(&store, "a", request(0, b"b"))
    );
    assert_eq!(usize::from(a.is_ok()) + usize::from(b.is_ok()), 1);
    assert!(a == Err(Error::Conflict) || b == Err(Error::Conflict));
    assert_eq!(store.read("a").await.unwrap().unwrap().receipt.version, 1);
}

#[tokio::test]
async fn users_have_separate_data_and_separate_operation_receipts() {
    let store = Memory::default();
    let original = request(0, b"a");
    upload(&store, "a", original.clone()).await.unwrap();
    assert!(store.read("b").await.unwrap().is_none());
    assert!(store
        .receipt("b", &original.operation_id)
        .await
        .unwrap()
        .is_none());
    assert_eq!(upload(&store, "b", original).await.unwrap().version, 1);
}

#[test]
fn protocol_rejects_tampering_oversize_bad_operations_and_client_supplied_owner() {
    let valid = request(0, b"example");
    assert_eq!(valid.bytes().unwrap(), b"example");
    let mut bad = valid.clone();
    bad.envelope.sha256 = "0".repeat(64);
    assert!(bad.bytes().is_err());
    let mut bad = valid.clone();
    bad.operation_id = "not-an-operation".into();
    assert!(bad.bytes().is_err());
    let mut bad = valid.clone();
    bad.expected_version = i64::MAX;
    assert!(bad.bytes().is_err());
    assert!(request(0, &vec![1; 1024 * 1024 + 1]).bytes().is_err());
    let mut json = serde_json::to_value(valid).unwrap();
    json["owner"] = "victim".into();
    assert!(serde_json::from_value::<Upload>(json).is_err());
}

struct Session;
#[async_trait]
impl crate::auth::Verifier for Session {
    async fn verify(&self, token: &str) -> Result<String> {
        match token {
            "a" => Ok("a".into()),
            "b" => Ok("b".into()),
            _ => Err(Error::Unauthorized),
        }
    }
}

fn app(store: std::sync::Arc<Memory>) -> axum::Router {
    crate::http::router(std::sync::Arc::new(crate::http::App {
        verifier: std::sync::Arc::new(Session),
        store,
    }))
}

#[tokio::test]
async fn http_requires_valid_session_before_reading_any_payload() {
    use axum::{body::Body, http::Request};
    use tower::ServiceExt;
    let app = app(Default::default());
    for token in [None, Some("Bearer invalid"), Some("Basic a")] {
        let mut request = Request::builder().method("POST").uri("/sync");
        if let Some(token) = token {
            request = request.header("Authorization", token);
        }
        let response = app
            .clone()
            .oneshot(request.body(Body::from("invalid json")).unwrap())
            .await
            .unwrap();
        assert_eq!(response.status(), 401);
        assert_eq!(response.headers()["cache-control"], "no-store");
    }
}

#[tokio::test]
async fn http_round_trip_never_uses_query_or_payload_owner() {
    use axum::{
        body::{to_bytes, Body},
        http::Request,
    };
    use tower::ServiceExt;
    let app = app(Default::default());
    let upload = request(0, b"fixture");
    let response = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/sync")
                .header("Authorization", "Bearer a")
                .body(Body::from(serde_json::to_vec(&upload).unwrap()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), 200);
    for (token, version) in [("a", 1), ("b", 0)] {
        let response = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/sync?owner=a")
                    .header("Authorization", format!("Bearer {token}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), 200);
        let json: serde_json::Value = serde_json::from_slice(
            &to_bytes(response.into_body(), 2 * 1024 * 1024)
                .await
                .unwrap(),
        )
        .unwrap();
        assert_eq!(json["version"], version);
    }
    let mut json = serde_json::to_value(request(1, b"fixture")).unwrap();
    json["owner"] = "b".into();
    let response = app
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/sync")
                .header("Authorization", "Bearer a")
                .body(Body::from(json.to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), 400);
}

#[tokio::test]
async fn http_bounds_body_and_distinguishes_conflicts_from_outages() {
    use axum::{body::Body, http::Request};
    use tower::ServiceExt;
    let app = app(Default::default());
    let response = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/sync")
                .header("Authorization", "Bearer a")
                .body(Body::from(vec![b' '; 2 * 1024 * 1024]))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), 413);
    let response = app
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/sync")
                .header("Authorization", "Bearer a")
                .body(Body::from(
                    serde_json::to_vec(&request(7, b"stale")).unwrap(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), 409);
}

struct LostAck(Memory);
#[async_trait]
impl Store for LostAck {
    async fn read(&self, owner: &str) -> Result<Option<Stored>> {
        self.0.read(owner).await
    }
    async fn receipt(&self, owner: &str, op: &str) -> Result<Option<Receipt>> {
        self.0.receipt(owner, op).await
    }
    async fn commit(&self, owner: &str, old: Option<&Stored>, upload: &Upload) -> Result<Receipt> {
        self.0.commit(owner, old, upload).await?;
        Err(Error::Unavailable)
    }
}

#[tokio::test]
async fn lost_success_response_is_reconciled_from_immutable_receipt() {
    let store = LostAck(Memory::default());
    let req = request(0, b"interrupted response");
    let receipt = upload(&store, "a", req.clone()).await.unwrap();
    assert_eq!(receipt.version, 1);
    assert_eq!(upload(&store, "a", req).await.unwrap(), receipt);
    assert_eq!(store.read("a").await.unwrap().unwrap().receipt.version, 1);
}

struct Offline;
#[async_trait]
impl Store for Offline {
    async fn read(&self, _: &str) -> Result<Option<Stored>> {
        Err(Error::Unavailable)
    }
    async fn receipt(&self, _: &str, _: &str) -> Result<Option<Receipt>> {
        Err(Error::Unavailable)
    }
    async fn commit(&self, _: &str, _: Option<&Stored>, _: &Upload) -> Result<Receipt> {
        Err(Error::Unavailable)
    }
}

#[tokio::test]
async fn infrastructure_outage_is_503_not_conflict_or_session_expiry() {
    use axum::{body::Body, http::Request};
    use tower::ServiceExt;
    let app = crate::http::router(std::sync::Arc::new(crate::http::App {
        verifier: std::sync::Arc::new(Session),
        store: std::sync::Arc::new(Offline),
    }));
    let response = app
        .oneshot(
            Request::builder()
                .uri("/sync")
                .header("Authorization", "Bearer a")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), 503);
    assert_eq!(response.headers()["retry-after"], "5");
}

#[tokio::test]
async fn lambda_adapter_round_trips_maximum_sized_envelope_without_exposing_other_users() {
    let app = app(Default::default());
    let req = request(0, &vec![9; 1024 * 1024]);
    let response = crate::http::lambda_response(
        app.clone(),
        axum::http::Request::builder()
            .method("POST")
            .uri("/sync")
            .header("Authorization", "Bearer a")
            .body(lambda_http::Body::Text(
                serde_json::to_string(&req).unwrap(),
            ))
            .unwrap(),
    )
    .await
    .unwrap();
    assert_eq!(response.status(), 200);
    let response = crate::http::lambda_response(
        app,
        axum::http::Request::builder()
            .uri("/sync")
            .header("Authorization", "Bearer a")
            .body(lambda_http::Body::Empty)
            .unwrap(),
    )
    .await
    .unwrap();
    assert_eq!(response.status(), 200);
    let lambda_http::Body::Binary(body) = response.into_body() else {
        panic!("expected JSON response bytes");
    };
    let json: serde_json::Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(
        json["envelope"],
        serde_json::to_value(req.envelope).unwrap()
    );
}

struct ReceiptRace {
    inner: Memory,
    first: std::sync::atomic::AtomicBool,
}
#[async_trait]
impl Store for ReceiptRace {
    async fn read(&self, owner: &str) -> Result<Option<Stored>> {
        self.inner.read(owner).await
    }
    async fn receipt(&self, owner: &str, operation: &str) -> Result<Option<Receipt>> {
        if self.first.swap(false, std::sync::atomic::Ordering::SeqCst) {
            return Ok(None);
        }
        self.inner.receipt(owner, operation).await
    }
    async fn commit(&self, _: &str, _: Option<&Stored>, _: &Upload) -> Result<Receipt> {
        panic!("must reconcile the completed request")
    }
}

#[tokio::test]
async fn concurrent_retry_that_commits_between_receipt_and_head_reads_is_not_a_conflict() {
    let inner = Memory::default();
    let req = request(0, b"racing retry");
    let receipt = upload(&inner, "a", req.clone()).await.unwrap();
    let store = ReceiptRace {
        inner,
        first: std::sync::atomic::AtomicBool::new(true),
    };
    assert_eq!(upload(&store, "a", req).await.unwrap(), receipt);
}
