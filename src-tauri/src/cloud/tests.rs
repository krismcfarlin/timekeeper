use super::*;
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use serde_json::json;

fn config() -> Config {
    Config::new(
        "us-west-2",
        "us-west-2_example",
        "publicclient123",
        "https://example.lambda-url.us-west-2.on.aws/",
    )
    .unwrap()
}

#[test]
fn config_pins_https_endpoints_and_separates_vault_namespaces() {
    for url in [
        "http://example.lambda-url.us-west-2.on.aws",
        "https://evil.example/",
        "https://example.lambda-url.us-west-2.on.aws/elsewhere",
        "https://user@example.lambda-url.us-west-2.on.aws/",
        "https://example.lambda-url.us-west-2.on.aws/?token=1",
    ] {
        assert!(
            Config::new("us-west-2", "us-west-2_example", "publicclient123", url).is_err(),
            "{url}"
        );
    }
    let a = config();
    let b = Config::new(
        "us-west-2",
        "us-west-2_example",
        "otherclient",
        "https://example.lambda-url.us-west-2.on.aws/",
    )
    .unwrap();
    assert_ne!(
        a.vault_key(std::path::Path::new("/device/a")),
        b.vault_key(std::path::Path::new("/device/a"))
    );
    assert_ne!(
        a.vault_key(std::path::Path::new("/device/a")),
        a.vault_key(std::path::Path::new("/device/b"))
    );
    assert!(Config::new("us-west-2/evil", "us-west-2_example", "id", &a.service).is_err());
}

#[test]
fn cognito_confirmed_identity_must_match_pool_client_subject_and_access_use() {
    let cfg = config();
    let subject = "019b8c00-0000-7000-8000-000000000001";
    let good = json!({"iss":cfg.issuer,"client_id":cfg.client_id,"sub":subject,"token_use":"access","exp":4102444800_u64});
    let user = json!({"UserAttributes":[{"Name":"sub","Value":subject},{"Name":"email","Value":"test@example.com"}]});
    let token = |value: &serde_json::Value| {
        format!(
            "header.{}.signature",
            URL_SAFE_NO_PAD.encode(serde_json::to_vec(value).unwrap())
        )
    };
    // This helper is only used after Cognito GetUser accepts this exact token.
    assert!(confirmed_identity(&cfg, &token(&good), &user).is_ok());
    for (key, value) in [
        ("iss", json!("https://other-pool")),
        ("client_id", json!("other")),
        ("sub", json!("other")),
        ("token_use", json!("id")),
        ("exp", json!(1)),
    ] {
        let mut wrong = good.clone();
        wrong[key] = value;
        assert!(confirmed_identity(&cfg, &token(&wrong), &user).is_err());
    }
}

#[test]
fn auth_errors_are_actionable_and_never_echo_provider_secrets() {
    assert!(
        auth_error(&json!({"__type":"NotAuthorizedException","message":"SECRET"}))
            .contains("Sign in")
    );
    assert!(!auth_error(&json!({"__type":"Unknown","message":"SECRET"})).contains("SECRET"));
    assert!(auth_error(&json!({"__type":"UserNotConfirmedException"})).contains("confirmation"));
}

#[test]
fn vault_serialization_contains_only_refresh_credential_and_verified_owner() {
    let saved = SavedCredential {
        refresh_token: "fixture-refresh".into(),
        owner: "verified-owner".into(),
    };
    let value = serde_json::to_value(&saved).unwrap();
    assert_eq!(value.as_object().unwrap().len(), 2);
    assert!(!value.to_string().contains("access_token"));
    assert!(!value.to_string().contains("password"));
}

#[derive(Default)]
struct MemoryVault {
    saved: std::cell::RefCell<Option<SavedCredential>>,
    fail: bool,
}

impl Vault for MemoryVault {
    fn load(&self) -> Result<Option<SavedCredential>> {
        Ok(self.saved.borrow().as_ref().map(|c| SavedCredential {
            refresh_token: c.refresh_token.clone(),
            owner: c.owner.clone(),
        }))
    }
    fn save(&self, c: &SavedCredential) -> Result<()> {
        if self.fail {
            return Err("Vault locked".into());
        }
        *self.saved.borrow_mut() = Some(SavedCredential {
            refresh_token: c.refresh_token.clone(),
            owner: c.owner.clone(),
        });
        Ok(())
    }
    fn clear(&self) -> Result<()> {
        *self.saved.borrow_mut() = None;
        Ok(())
    }
}

struct TestDb {
    conn: Connection,
    path: std::path::PathBuf,
}
impl TestDb {
    fn new() -> Self {
        let directory =
            std::env::temp_dir().join(format!("timekeeper-cloud-test-{}", uuid::Uuid::now_v7()));
        let path = directory.join("main.db");
        db::ensure_db_ready(&path).unwrap();
        Self {
            conn: db::open_conn(&path).unwrap(),
            path,
        }
    }
}
impl Drop for TestDb {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(self.path.parent().unwrap());
    }
}

#[test]
fn vault_failure_or_wrong_account_never_changes_workspace_binding() {
    let mut db = TestDb::new();
    let mut runtime = Runtime::default();
    let make_session = |owner: &str| Session {
        access: "fixture-access".into(),
        owner: owner.into(),
        email: "fixture@example.com".into(),
        expires: u64::MAX,
    };
    let broken = MemoryVault {
        fail: true,
        ..Default::default()
    };
    assert!(retain_session(
        &mut db.conn,
        &mut runtime,
        &broken,
        make_session("owner-a"),
        "fixture-refresh".into()
    )
    .is_err());
    assert!(sync::status(&db.conn).unwrap().owner_key.is_none());
    assert!(runtime.session.is_none());
    let vault = MemoryVault::default();
    retain_session(
        &mut db.conn,
        &mut runtime,
        &vault,
        make_session("owner-a"),
        "fixture-refresh".into(),
    )
    .unwrap();
    assert!(retain_session(
        &mut db.conn,
        &mut runtime,
        &vault,
        make_session("owner-b"),
        "other-refresh".into()
    )
    .is_err());
    assert_eq!(runtime.session.as_ref().unwrap().owner, "owner-a");
    assert_eq!(vault.load().unwrap().unwrap().owner, "owner-a");
    assert_eq!(
        sync::status(&db.conn).unwrap().owner_key.as_deref(),
        Some("owner-a")
    );
}

#[test]
fn local_unlock_is_required_before_any_cloud_status_or_network_access() {
    let db = TestDb::new();
    let mut runtime = Runtime::default();
    assert!(run_request(&db.path, &mut runtime, Request::Status)
        .err()
        .unwrap()
        .contains("Unlock"));
    assert!(
        run_request(&db.path, &mut runtime, Request::Sync { choice: None })
            .err()
            .unwrap()
            .contains("Unlock")
    );
}

// Loopback-only, isolated HTTP fixture. No AWS endpoints or credential vaults are touched.
fn server(
    responses: Vec<(u16, String)>,
) -> (String, std::thread::JoinHandle<Vec<(String, Value)>>) {
    use std::{
        io::{Read, Write},
        net::TcpListener,
        time::Instant,
    };
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let address = format!("http://{}", listener.local_addr().unwrap());
    let handle = std::thread::spawn(move || {
        let mut requests = Vec::new();
        for (status, body) in responses {
            let deadline = Instant::now() + Duration::from_secs(5);
            let (mut stream, _) = loop {
                match listener.accept() {
                    Ok(connection) => break connection,
                    Err(e)
                        if e.kind() == std::io::ErrorKind::WouldBlock
                            && Instant::now() < deadline =>
                    {
                        std::thread::sleep(Duration::from_millis(5))
                    }
                    Err(e) => panic!("HTTP fixture timed out: {e}"),
                }
            };
            // macOS can inherit the listener's nonblocking mode on accepted sockets.
            stream.set_nonblocking(false).unwrap();
            stream
                .set_read_timeout(Some(Duration::from_secs(3)))
                .unwrap();
            let mut bytes = Vec::new();
            let mut buffer = [0; 4096];
            let (header, value) = loop {
                let n = stream.read(&mut buffer).unwrap();
                assert!(n > 0);
                bytes.extend_from_slice(&buffer[..n]);
                if let Some(split) = bytes.windows(4).position(|p| p == b"\r\n\r\n") {
                    let header = String::from_utf8(bytes[..split].to_vec()).unwrap();
                    let length = header
                        .lines()
                        .find_map(|l| {
                            l.to_lowercase()
                                .strip_prefix("content-length:")
                                .map(|s| s.trim().parse::<usize>().unwrap())
                        })
                        .unwrap_or(0);
                    if bytes.len() >= split + 4 + length {
                        let value = if length == 0 {
                            Value::Null
                        } else {
                            serde_json::from_slice(&bytes[split + 4..split + 4 + length]).unwrap()
                        };
                        break (header, value);
                    }
                }
            };
            requests.push((header, value));
            write!(stream, "HTTP/1.1 {status} Fixture\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).unwrap();
        }
        requests
    });
    (address, handle)
}

#[test]
fn authentication_rejects_tokens_that_cognito_does_not_accept() {
    let mut cfg = config();
    let (url, handle) = server(vec![(200, json!({"AuthenticationResult":{"AccessToken":"fake.token.signature","RefreshToken":"fixture-refresh"}}).to_string()), (400, json!({"__type":"NotAuthorizedException"}).to_string())]);
    cfg.cognito = url;
    assert!(authenticate(
        &http_client().unwrap(),
        &cfg,
        json!({"AuthFlow":"USER_PASSWORD_AUTH"})
    )
    .is_err());
    let requests = handle.join().unwrap();
    assert_eq!(requests[1].1["AccessToken"], "fake.token.signature");
    assert!(requests[1]
        .0
        .contains("AWSCognitoIdentityProviderService.GetUser"));
}

#[test]
fn http_upload_omits_local_bookkeeping_and_maps_conflict_and_auth_failures() {
    let db = TestDb::new();
    let mut conn = db::open_conn(&db.path).unwrap();
    sync::bind_account(&mut conn, "fixture-owner").unwrap();
    let p = sync::prepare_upload(&mut conn, "fixture-owner").unwrap();
    let (url, handle) = server(vec![
        (409, "{}".into()),
        (401, "{}".into()),
        (503, "{}".into()),
    ]);
    let mut cfg = config();
    cfg.service = url;
    let client = http_client().unwrap();
    let transport = HttpTransport {
        client: &client,
        config: &cfg,
        access: "fixture-access",
    };
    assert!(matches!(transport.upload(&p), Err(TransferError::Conflict)));
    assert!(matches!(
        transport.fetch(),
        Err(TransferError::Unauthorized)
    ));
    assert!(matches!(transport.fetch(), Err(TransferError::Unavailable)));
    let requests = handle.join().unwrap();
    assert!(!requests[0]
        .1
        .as_object()
        .unwrap()
        .contains_key("local_revision"));
    assert_eq!(requests[0].1.as_object().unwrap().len(), 3);
    assert!(requests[0]
        .0
        .to_lowercase()
        .contains("authorization: bearer fixture-access"));
    assert!(!requests[0].1.to_string().contains("fixture-refresh"));
}

#[test]
fn empty_success_response_is_valid_for_revocation() {
    let (url, handle) = server(vec![(200, String::new())]);
    let mut cfg = config();
    cfg.cognito = url;
    assert!(cognito(
        &http_client().unwrap(),
        &cfg,
        "RevokeToken",
        json!({"ClientId":cfg.client_id,"Token":"fixture-refresh"})
    )
    .is_ok());
    handle.join().unwrap();
}

#[test]
fn refresh_revalidates_identity_and_access_tokens_remain_native_only() {
    let mut cfg = config();
    let subject = "019b8c00-0000-7000-8000-000000000001";
    let claims = json!({"iss":cfg.issuer,"client_id":cfg.client_id,"sub":subject,"token_use":"access","exp":4102444800_u64});
    let access = format!(
        "header.{}.signature",
        URL_SAFE_NO_PAD.encode(serde_json::to_vec(&claims).unwrap())
    );
    let user = json!({"UserAttributes":[{"Name":"sub","Value":subject},{"Name":"email","Value":"fixture@example.com"}]});
    let owner = confirmed_identity(&cfg, &access, &user).unwrap().owner;
    let (url, handle) = server(vec![
        (
            200,
            json!({"AuthenticationResult":{"AccessToken":access}}).to_string(),
        ),
        (200, user.to_string()),
    ]);
    cfg.cognito = url;
    let mut db = TestDb::new();
    sync::bind_account(&mut db.conn, &owner).unwrap();
    let vault = MemoryVault::default();
    vault
        .save(&SavedCredential {
            owner: owner.clone(),
            refresh_token: "fixture-refresh".into(),
        })
        .unwrap();
    let mut runtime = Runtime::default();
    let client = http_client().unwrap();
    let first = runtime.session(&db.conn, &client, &cfg, &vault).unwrap();
    assert_eq!(first.owner, owner);
    assert_eq!(first.access, access);
    // Cached access is used only inside Rust, not returned by any IPC response.
    assert_eq!(
        runtime
            .session(&db.conn, &client, &cfg, &vault)
            .unwrap()
            .access,
        access
    );
    let requests = handle.join().unwrap();
    assert_eq!(requests[0].1["AuthFlow"], "REFRESH_TOKEN_AUTH");
    assert_eq!(
        requests[0].1["AuthParameters"]["REFRESH_TOKEN"],
        "fixture-refresh"
    );
    let reply = Reply {
        status: status(&db.conn, &runtime, None, &db.path).unwrap(),
        message: String::new(),
        outcome: None,
    };
    let ipc = serde_json::to_string(&reply).unwrap();
    assert!(!ipc.contains(&access));
    assert!(!ipc.contains("fixture-refresh"));
    assert!(!ipc.contains("owner_key"));
}

#[test]
fn ipc_cannot_supply_owner_or_arbitrary_cloud_endpoints() {
    for request in [
        json!({"action":"sync","choice":null,"owner":"attacker"}),
        json!({"action":"sign_in","email":"fixture@example.com","password":"fixture","endpoint":"https://evil.example"}),
    ] {
        assert!(serde_json::from_value::<Request>(request).is_err());
    }
}
