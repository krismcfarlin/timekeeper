//! Native-only cloud boundary. Public deployment configuration is pinned at build time.
use crate::{
    db,
    sync::{
        self,
        coordinator::{self, Choice, Outcome, Receipt, Remote, TransferError, Transport},
    },
};
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use reqwest::blocking::{Client, Response};
use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    io::Read,
    path::Path,
    sync::{Arc, Mutex},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

type Result<T> = std::result::Result<T, String>;
const VAULT_SERVICE: &str = "com.timekeeper.cloud.refresh";

#[derive(Clone)]
struct Config {
    issuer: String,
    cognito: String,
    client_id: String,
    service: String,
    namespace: String,
}

impl Config {
    fn new(region: &str, pool: &str, client: &str, service: &str) -> Result<Self> {
        let safe =
            |v: &str| !v.is_empty() && v.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-');
        if !safe(region)
            || !pool.starts_with(&format!("{region}_"))
            || !pool
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || c == b'_' || c == b'-')
            || !safe(client)
        {
            return Err(
                "Invalid cloud account configuration. Rebuild with the Timekeeper stack outputs."
                    .into(),
            );
        }
        let url = reqwest::Url::parse(service).map_err(|_| "Invalid sync service URL.")?;
        let suffix = format!(".lambda-url.{region}.on.aws");
        let valid_host = url
            .host_str()
            .and_then(|h| h.strip_suffix(&suffix))
            .is_some_and(|label| safe(label) && !label.contains('.'));
        if url.scheme() != "https"
            || !valid_host
            || url.path() != "/"
            || url.query().is_some()
            || url.fragment().is_some()
            || !url.username().is_empty()
            || url.password().is_some()
            || url.port().is_some()
        {
            return Err("Sync must use the configured HTTPS Lambda Function URL.".into());
        }
        let service = url.as_str().trim_end_matches('/').to_owned();
        let cognito = format!("https://cognito-idp.{region}.amazonaws.com/");
        let issuer = format!("{}{pool}", cognito);
        let namespace = format!(
            "{:x}",
            Sha256::digest(format!("{issuer}|{client}|{service}"))
        );
        Ok(Self {
            issuer,
            cognito,
            client_id: client.into(),
            service,
            namespace,
        })
    }

    fn bundled() -> Result<Option<Self>> {
        let values = [
            option_env!("TIMEKEEPER_COGNITO_REGION"),
            option_env!("TIMEKEEPER_COGNITO_POOL_ID"),
            option_env!("TIMEKEEPER_COGNITO_CLIENT_ID"),
            option_env!("TIMEKEEPER_SYNC_URL"),
        ];
        if values.iter().all(|v| v.is_none_or(str::is_empty)) {
            return Ok(None);
        }
        let [Some(region), Some(pool), Some(client), Some(url)] = values else {
            return Err(
                "Cloud configuration is incomplete. Local time tracking is still available.".into(),
            );
        };
        Self::new(region, pool, client, url).map(Some)
    }

    fn vault_key(&self, path: &Path) -> String {
        format!(
            "{:x}",
            Sha256::digest(format!("{}|{}", self.namespace, path.display()))
        )
    }
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct SavedCredential {
    refresh_token: String,
    owner: String,
}

trait Vault {
    fn load(&self) -> Result<Option<SavedCredential>>;
    fn save(&self, credential: &SavedCredential) -> Result<()>;
    fn clear(&self) -> Result<()>;
}

struct OsVault(String);

#[cfg(target_os = "macos")]
impl Vault for OsVault {
    fn load(&self) -> Result<Option<SavedCredential>> {
        match security_framework::passwords::get_generic_password(VAULT_SERVICE, &self.0) {
            Ok(bytes) => serde_json::from_slice(&bytes).map(Some).map_err(|_| {
                "Stored cloud credential is invalid. Disconnect and sign in again.".into()
            }),
            Err(e) if e.code() == -25300 => Ok(None),
            Err(_) => Err(
                "macOS Keychain is unavailable. Unlock it and retry; local records are unchanged."
                    .into(),
            ),
        }
    }
    fn save(&self, credential: &SavedCredential) -> Result<()> {
        let bytes =
            serde_json::to_vec(credential).map_err(|_| "Could not encode cloud credential.")?;
        security_framework::passwords::set_generic_password(VAULT_SERVICE, &self.0, &bytes).map_err(
            |_| {
                "Could not save the cloud credential in macOS Keychain. Sign-in was not retained."
                    .into()
            },
        )
    }
    fn clear(&self) -> Result<()> {
        match security_framework::passwords::delete_generic_password(VAULT_SERVICE, &self.0) {
            Ok(()) => Ok(()), Err(e) if e.code() == -25300 => Ok(()),
            Err(_) => Err("Could not remove the cloud credential. Unlock macOS Keychain and retry disconnect.".into()),
        }
    }
}

#[cfg(not(target_os = "macos"))]
impl Vault for OsVault {
    fn load(&self) -> Result<Option<SavedCredential>> {
        Ok(None)
    }
    fn save(&self, _: &SavedCredential) -> Result<()> {
        Err("Cloud sign-in currently requires macOS Keychain. This platform's secure vault is not implemented yet.".into())
    }
    fn clear(&self) -> Result<()> {
        Ok(())
    }
}

struct Session {
    access: String,
    owner: String,
    email: String,
    expires: u64,
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

fn http_client() -> Result<Client> {
    Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .connect_timeout(Duration::from_secs(5))
        .timeout(Duration::from_secs(20))
        .build()
        .map_err(|_| "Could not initialize cloud networking.".into())
}

fn read_json(response: Response, limit: u64) -> Result<Value> {
    let mut bytes = Vec::new();
    response
        .take(limit + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| "Cloud response was interrupted. Retry when online.")?;
    if bytes.len() as u64 > limit {
        return Err("Cloud response exceeds the safety limit.".into());
    }
    if bytes.is_empty() {
        return Ok(json!({}));
    }
    serde_json::from_slice(&bytes).map_err(|_| "Cloud returned an unreadable response.".into())
}

fn auth_error(value: &Value) -> String {
    match value["__type"]
        .as_str()
        .unwrap_or("")
        .rsplit('#')
        .next()
        .unwrap_or("")
    {
        "NotAuthorizedException" | "UserNotFoundException" => {
            "Sign in again with your cloud email and password."
        }
        "UserNotConfirmedException" => "Enter the email confirmation code before signing in.",
        "UsernameExistsException" => {
            "That email already has an account. Sign in or reset its password."
        }
        "InvalidPasswordException" => {
            "Use at least 12 characters with uppercase, lowercase and a number."
        }
        "CodeMismatchException" | "ExpiredCodeException" => {
            "That code is invalid or expired. Request another code and retry."
        }
        "TooManyRequestsException" | "LimitExceededException" => {
            "Too many attempts. Wait a moment and retry."
        }
        "PasswordResetRequiredException" => "Reset your cloud password before signing in.",
        _ => "Cloud account request failed. Check your details and retry.",
    }
    .into()
}

fn cognito(client: &Client, config: &Config, action: &str, body: Value) -> Result<Value> {
    let response = client
        .post(&config.cognito)
        .header("Content-Type", "application/x-amz-json-1.1")
        .header(
            "X-Amz-Target",
            format!("AWSCognitoIdentityProviderService.{action}"),
        )
        .json(&body)
        .send()
        .map_err(|_| "Cannot reach cloud sign-in. Your local records are still available.")?;
    let success = response.status().is_success();
    let value = read_json(response, 128 * 1024)?;
    if !success {
        return Err(auth_error(&value));
    }
    Ok(value)
}

// GetUser has already authenticated this exact access token with Cognito over pinned TLS.
// Claims here restrict that authenticated token to our pool/client, not just any regional pool.
fn confirmed_identity(config: &Config, access: &str, user: &Value) -> Result<Session> {
    let invalid =
        || "Cloud identity did not match the configured Timekeeper account service.".to_string();
    if access.len() > 32 * 1024 {
        return Err(invalid());
    }
    let parts: Vec<_> = access.split('.').collect();
    if parts.len() != 3 {
        return Err(invalid());
    }
    let claims: Value =
        serde_json::from_slice(&URL_SAFE_NO_PAD.decode(parts[1]).map_err(|_| invalid())?)
            .map_err(|_| invalid())?;
    let attr = |name: &str| {
        user["UserAttributes"]
            .as_array()
            .and_then(|attrs| attrs.iter().find(|a| a["Name"] == name))
            .and_then(|a| a["Value"].as_str())
    };
    let sub = attr("sub").ok_or_else(invalid)?;
    let expires = claims["exp"].as_u64().ok_or_else(invalid)?;
    if claims["iss"] != config.issuer
        || claims["client_id"] != config.client_id
        || claims["token_use"] != "access"
        || claims["sub"] != sub
        || uuid::Uuid::parse_str(sub).is_err()
        || expires <= now() + 30
    {
        return Err(invalid());
    }
    Ok(Session {
        access: access.into(),
        owner: format!("{}|{sub}|{}", config.issuer, config.namespace),
        email: attr("email").unwrap_or("Cloud account").into(),
        expires,
    })
}

fn authenticate(
    client: &Client,
    config: &Config,
    body: Value,
) -> Result<(Session, Option<String>)> {
    let response = cognito(client, config, "InitiateAuth", body)?;
    if response.get("ChallengeName").is_some() {
        return Err(
            "This account requires an additional sign-in challenge not supported in this build."
                .into(),
        );
    }
    let auth = &response["AuthenticationResult"];
    let access = auth["AccessToken"]
        .as_str()
        .ok_or("Cloud sign-in returned no access token.")?;
    let user = cognito(client, config, "GetUser", json!({"AccessToken":access}))?;
    Ok((
        confirmed_identity(config, access, &user)?,
        auth["RefreshToken"].as_str().map(str::to_owned),
    ))
}

struct HttpTransport<'a> {
    client: &'a Client,
    config: &'a Config,
    access: &'a str,
}

impl HttpTransport<'_> {
    fn response<T: serde::de::DeserializeOwned>(
        &self,
        response: std::result::Result<Response, reqwest::Error>,
    ) -> std::result::Result<T, TransferError> {
        let response = response.map_err(|_| TransferError::Unavailable)?;
        match response.status().as_u16() {
            200 => serde_json::from_value(
                read_json(response, 1500 * 1024).map_err(|_| TransferError::InvalidResponse)?,
            )
            .map_err(|_| TransferError::InvalidResponse),
            401 => Err(TransferError::Unauthorized),
            409 => Err(TransferError::Conflict),
            413 => Err(TransferError::InvalidResponse),
            _ => Err(TransferError::Unavailable),
        }
    }
}

impl Transport for HttpTransport<'_> {
    fn fetch(&self) -> std::result::Result<Remote, TransferError> {
        self.response(
            self.client
                .get(format!("{}/sync", self.config.service))
                .bearer_auth(self.access)
                .send(),
        )
    }
    fn upload(&self, p: &sync::PendingUpload) -> std::result::Result<Receipt, TransferError> {
        // local_revision is device bookkeeping, not part of the upload protocol.
        self.response(self.client.post(format!("{}/sync", self.config.service)).bearer_auth(self.access)
            .json(&json!({"operation_id":p.operation_id,"expected_version":p.expected_version,"envelope":p.envelope})).send())
    }
}

#[derive(Default)]
struct Runtime {
    session: Option<Session>,
}

fn retain_session(
    conn: &mut Connection,
    runtime: &mut Runtime,
    vault: &impl Vault,
    session: Session,
    refresh_token: String,
) -> Result<()> {
    let existing = sync::status(conn).map_err(|e| e.to_string())?.owner_key;
    if existing.as_ref().is_some_and(|o| o != &session.owner) {
        return Err(
            "These local records belong to another cloud account. Sign in to the original account."
                .into(),
        );
    }
    vault.save(&SavedCredential {
        refresh_token,
        owner: session.owner.clone(),
    })?;
    if let Err(error) = sync::bind_account(conn, &session.owner) {
        runtime.session = None;
        vault.clear()?;
        return Err(error.to_string());
    }
    runtime.session = Some(session);
    Ok(())
}

impl Runtime {
    fn session<'a>(
        &'a mut self,
        conn: &Connection,
        client: &Client,
        config: &Config,
        vault: &impl Vault,
    ) -> Result<&'a Session> {
        if self
            .session
            .as_ref()
            .is_none_or(|s| s.expires <= now() + 60)
        {
            self.session = None;
            let saved = vault
                .load()?
                .ok_or("Sign in to your cloud account to enable sync.")?;
            if sync::status(conn)
                .map_err(|e| e.to_string())?
                .owner_key
                .as_deref()
                != Some(&saved.owner)
            {
                return Err("Stored cloud account does not own this workspace. Disconnect and sign in to the original account.".into());
            }
            let (session, _) = authenticate(
                client,
                config,
                json!({"AuthFlow":"REFRESH_TOKEN_AUTH","ClientId":config.client_id,"AuthParameters":{"REFRESH_TOKEN":saved.refresh_token}}),
            )?;
            if session.owner != saved.owner {
                return Err(
                    "Cloud account changed. This workspace cannot sync with that account.".into(),
                );
            }
            self.session = Some(session);
        }
        Ok(self.session.as_ref().unwrap())
    }
}

#[derive(Default, Clone)]
pub(crate) struct CloudState(Arc<Mutex<Runtime>>);

#[derive(Serialize)]
pub(crate) struct Status {
    configured: bool,
    supported: bool,
    connected: bool,
    credential_error: Option<String>,
    email: Option<String>,
    linked: bool,
    dirty: bool,
    pending: bool,
    local_revision: i64,
    cloud_version: i64,
    backups: Vec<sync::BackupInfo>,
}

fn status(
    conn: &Connection,
    runtime: &Runtime,
    config: Option<&Config>,
    path: &Path,
) -> Result<Status> {
    let local = sync::status(conn).map_err(|e| e.to_string())?;
    let credential = config
        .map(|c| OsVault(c.vault_key(path)).load().map(|v| v.is_some()))
        .transpose();
    let credential_error = credential.as_ref().err().cloned();
    let connected = credential.ok().flatten().unwrap_or(false);
    Ok(Status {
        configured: config.is_some(),
        supported: cfg!(target_os = "macos"),
        connected,
        credential_error,
        email: runtime.session.as_ref().map(|s| s.email.clone()),
        linked: local.owner_key.is_some(),
        dirty: local.dirty(),
        pending: sync::pending_upload(conn)
            .map_err(|e| e.to_string())?
            .is_some(),
        local_revision: local.local_revision,
        cloud_version: local.cloud_version,
        backups: sync::list_backups(conn).map_err(|e| e.to_string())?,
    })
}

#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
pub(crate) enum Request {
    Status,
    SignIn {
        email: String,
        password: String,
    },
    SignUp {
        email: String,
        password: String,
    },
    Confirm {
        email: String,
        code: String,
    },
    Resend {
        email: String,
    },
    ForgotPassword {
        email: String,
    },
    ResetPassword {
        email: String,
        code: String,
        password: String,
    },
    Disconnect,
    Sync {
        choice: Option<Choice>,
    },
    Restore {
        id: String,
        local_revision: i64,
    },
}

#[derive(Serialize)]
pub(crate) struct Reply {
    status: Status,
    outcome: Option<Outcome>,
    message: String,
}

fn run_request(path: &Path, runtime: &mut Runtime, request: Request) -> Result<Reply> {
    let mut conn = db::open_conn(path)?;
    if !db::read_auth_status(&conn)?.logged_in {
        return Err("Unlock Timekeeper before using cloud sync.".into());
    }
    if let Request::Restore { id, local_revision } = request {
        let owner = sync::status(&conn)
            .map_err(|e| e.to_string())?
            .owner_key
            .ok_or("This workspace has no cloud recovery history.")?;
        sync::restore_backup(&mut conn, &owner, &id, local_revision).map_err(|e| e.to_string())?;
        let bundled = Config::bundled().ok().flatten();
        return Ok(Reply {
            status: status(&conn, runtime, bundled.as_ref(), path)?,
            outcome: None,
            message: "Backup restored on this device. Check for updates before syncing it.".into(),
        });
    }
    let bundled = Config::bundled()?;
    let mut outcome = None;
    let mut message = String::new();
    if !matches!(request, Request::Status) {
        let config = bundled
            .as_ref()
            .ok_or("Cloud sync is not configured in this build. Local records are unaffected.")?;
        let vault = OsVault(config.vault_key(path));
        let client = http_client()?;
        match request {
            Request::Status => unreachable!(),
            Request::SignIn { email, password } => {
                let (session, refresh) = authenticate(
                    &client,
                    config,
                    json!({"AuthFlow":"USER_PASSWORD_AUTH","ClientId":config.client_id,"AuthParameters":{"USERNAME":email.trim(),"PASSWORD":password}}),
                )?;
                retain_session(
                    &mut conn,
                    runtime,
                    &vault,
                    session,
                    refresh.ok_or("Cloud sign-in returned no refresh credential.")?,
                )?;
                message = "Cloud account connected. Check for updates to start syncing.".into();
            }
            Request::Disconnect => {
                let saved = vault.load().unwrap_or(None);
                vault.clear()?;
                runtime.session = None;
                let revoked = saved
                    .map(|s| {
                        cognito(
                            &client,
                            config,
                            "RevokeToken",
                            json!({"ClientId":config.client_id,"Token":s.refresh_token}),
                        )
                        .is_ok()
                    })
                    .unwrap_or(true);
                message = if revoked { "Disconnected. Local records and account ownership are unchanged." } else { "Disconnected on this device. Cloud revocation could not be confirmed; existing access tokens can remain valid for up to 15 minutes." }.into();
            }
            Request::Sync { choice } => {
                let session = runtime.session(&conn, &client, config, &vault)?;
                outcome = Some(coordinator::run(
                    &mut conn,
                    &session.owner,
                    &HttpTransport {
                        client: &client,
                        config,
                        access: &session.access,
                    },
                    choice,
                )?);
            }
            Request::Restore { .. } => unreachable!(),
            Request::SignUp { email, password } => {
                cognito(
                    &client,
                    config,
                    "SignUp",
                    json!({"ClientId":config.client_id,"Username":email.trim(),"Password":password,"UserAttributes":[{"Name":"email","Value":email.trim()}]}),
                )?;
                message = "Check your email for a confirmation code.".into();
            }
            Request::Confirm { email, code } => {
                cognito(
                    &client,
                    config,
                    "ConfirmSignUp",
                    json!({"ClientId":config.client_id,"Username":email.trim(),"ConfirmationCode":code.trim()}),
                )?;
                message = "Email confirmed. You can now sign in.".into();
            }
            Request::Resend { email } => {
                cognito(
                    &client,
                    config,
                    "ResendConfirmationCode",
                    json!({"ClientId":config.client_id,"Username":email.trim()}),
                )?;
                message = "A new confirmation code has been requested.".into();
            }
            Request::ForgotPassword { email } => {
                cognito(
                    &client,
                    config,
                    "ForgotPassword",
                    json!({"ClientId":config.client_id,"Username":email.trim()}),
                )?;
                message = "Check your email for a password reset code.".into();
            }
            Request::ResetPassword {
                email,
                code,
                password,
            } => {
                cognito(
                    &client,
                    config,
                    "ConfirmForgotPassword",
                    json!({"ClientId":config.client_id,"Username":email.trim(),"ConfirmationCode":code.trim(),"Password":password}),
                )?;
                message = "Cloud password reset. Sign in with your new password.".into();
            }
        }
    }
    Ok(Reply {
        status: status(&conn, runtime, bundled.as_ref(), path)?,
        outcome,
        message,
    })
}

#[tauri::command]
pub(crate) async fn cloud_command(
    state: tauri::State<'_, db::AppState>,
    cloud: tauri::State<'_, CloudState>,
    request: Request,
) -> Result<Reply> {
    let path = state.db_path.clone();
    let cloud = cloud.0.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let mut runtime = cloud
            .lock()
            .map_err(|_| "Cloud runtime needs an app restart.")?;
        run_request(&path, &mut runtime, request)
    })
    .await
    .map_err(|_| "Cloud task could not finish. Retry sync to reconcile its result.".to_owned())?
}

pub(crate) fn suspend_for_logout(
    cloud: &CloudState,
    path: &Path,
    logout: impl FnOnce() -> Result<()>,
) -> Result<()> {
    let mut runtime = cloud
        .0
        .lock()
        .map_err(|_| "Cloud runtime needs an app restart.")?;
    runtime.session = None;
    // A broken deployment configuration must never prevent local logout.
    if let Ok(Some(config)) = Config::bundled() {
        OsVault(config.vault_key(path)).clear()?;
    }
    logout()
}

#[cfg(test)]
mod tests;
