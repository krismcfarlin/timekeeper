use crate::{Error, Result};
use async_trait::async_trait;
use jsonwebtoken::{decode, decode_header, jwk::JwkSet, Algorithm, DecodingKey, Validation};
use serde::Deserialize;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tokio::sync::Mutex;

#[derive(Clone)]
pub struct Config {
    pub region: String,
    pub pool: String,
    pub client_id: String,
}

impl Config {
    pub fn validate(&self) -> Result<()> {
        let prefix = format!("{}_", self.region);
        if !(3..=32).contains(&self.region.len())
            || !self
                .region
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
            || !self.pool.starts_with(&prefix)
            || self.pool.len() <= prefix.len()
            || self.pool.len() > 128
            || !self.pool[prefix.len()..]
                .bytes()
                .all(|b| b.is_ascii_alphanumeric())
            || self.client_id.is_empty()
            || self.client_id.len() > 128
            || !self.client_id.bytes().all(|b| b.is_ascii_alphanumeric())
        {
            return Err(Error::Invalid);
        }
        Ok(())
    }
    pub fn issuer(&self) -> String {
        format!(
            "https://cognito-idp.{}.amazonaws.com/{}",
            self.region, self.pool
        )
    }
}

#[async_trait]
pub trait Verifier: Send + Sync {
    async fn verify(&self, token: &str) -> Result<String>;
}

#[derive(Deserialize)]
struct Claims {
    sub: String,
    client_id: String,
    token_use: String,
    exp: u64,
}

pub fn verify_with_keys(config: &Config, token: &str, keys: &JwkSet) -> Result<String> {
    config.validate().map_err(|_| Error::Unauthorized)?;
    if token.len() > 16_384 {
        return Err(Error::Unauthorized);
    }
    let header = decode_header(token).map_err(|_| Error::Unauthorized)?;
    if header.alg != Algorithm::RS256 {
        return Err(Error::Unauthorized);
    }
    let kid = header
        .kid
        .filter(|s| !s.is_empty() && s.len() <= 256)
        .ok_or(Error::Unauthorized)?;
    let key = keys.find(&kid).ok_or(Error::Unauthorized)?;
    let key = DecodingKey::from_jwk(key).map_err(|_| Error::Unauthorized)?;
    let mut validation = Validation::new(Algorithm::RS256);
    validation.set_issuer(&[config.issuer()]);
    validation.set_required_spec_claims(&["iss", "sub", "exp"]);
    validation.validate_aud = false; // Cognito access tokens bind via client_id, not ID-token aud.
    validation.validate_nbf = true;
    validation.leeway = 0;
    let claims = decode::<Claims>(token, &key, &validation)
        .map_err(|_| Error::Unauthorized)?
        .claims;
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|_| Error::Unavailable)?
        .as_secs();
    if claims.client_id != config.client_id
        || claims.token_use != "access"
        || claims.exp <= now
        || uuid::Uuid::parse_str(&claims.sub).is_err()
    {
        return Err(Error::Unauthorized);
    }
    Ok(claims.sub)
}

struct Cache {
    keys: Option<JwkSet>,
    fetched: Option<Instant>,
    attempted: Option<Instant>,
}

pub struct CognitoVerifier {
    config: Config,
    client: reqwest::Client,
    cache: Mutex<Cache>,
}

impl CognitoVerifier {
    pub fn new(config: Config) -> Result<Self> {
        config.validate()?;
        let client = reqwest::Client::builder()
            .timeout(Duration::from_secs(5))
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .map_err(|_| Error::Unavailable)?;
        Ok(Self {
            config,
            client,
            cache: Mutex::new(Cache {
                keys: None,
                fetched: None,
                attempted: None,
            }),
        })
    }
}

#[async_trait]
impl Verifier for CognitoVerifier {
    async fn verify(&self, token: &str) -> Result<String> {
        if token.len() > 16_384 {
            return Err(Error::Unauthorized);
        }
        let header = decode_header(token).map_err(|_| Error::Unauthorized)?;
        if header.alg != Algorithm::RS256 {
            return Err(Error::Unauthorized);
        }
        let kid = header
            .kid
            .filter(|s| !s.is_empty() && s.len() <= 256)
            .ok_or(Error::Unauthorized)?;
        let mut cache = self.cache.lock().await;
        let fresh = cache
            .fetched
            .is_some_and(|t| t.elapsed() < Duration::from_secs(300));
        let known = cache
            .keys
            .as_ref()
            .is_some_and(|keys| keys.find(&kid).is_some());
        if !fresh || !known {
            if cache
                .attempted
                .is_some_and(|t| t.elapsed() < Duration::from_secs(30))
            {
                return Err(if fresh {
                    Error::Unauthorized
                } else {
                    Error::Unavailable
                });
            }
            cache.attempted = Some(Instant::now());
            // Fixed deployment config only: JWT jku/x5u headers never choose a URL.
            let mut response = self
                .client
                .get(format!("{}/.well-known/jwks.json", self.config.issuer()))
                .send()
                .await
                .map_err(|_| Error::Unavailable)?
                .error_for_status()
                .map_err(|_| Error::Unavailable)?;
            if response.content_length().is_some_and(|n| n > 65_536) {
                return Err(Error::Unavailable);
            }
            let mut bytes = Vec::new();
            while let Some(chunk) = response.chunk().await.map_err(|_| Error::Unavailable)? {
                if bytes.len() + chunk.len() > 65_536 {
                    return Err(Error::Unavailable);
                }
                bytes.extend_from_slice(&chunk);
            }
            let keys: JwkSet = serde_json::from_slice(&bytes).map_err(|_| Error::Unavailable)?;
            if keys.keys.is_empty() || keys.keys.len() > 10 {
                return Err(Error::Unavailable);
            }
            cache.keys = Some(keys);
            cache.fetched = Some(Instant::now());
        }
        verify_with_keys(
            &self.config,
            token,
            cache.keys.as_ref().ok_or(Error::Unavailable)?,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
    use jsonwebtoken::{encode, Algorithm, EncodingKey, Header};
    use rsa::{
        pkcs8::{EncodePrivateKey, LineEnding},
        traits::PublicKeyParts,
        RsaPrivateKey,
    };
    use serde_json::{json, Value};
    use std::{
        sync::OnceLock,
        time::{SystemTime, UNIX_EPOCH},
    };

    fn config() -> Config {
        Config {
            region: "ca-central-1".into(),
            pool: "ca-central-1_example".into(),
            client_id: "exampleclient".into(),
        }
    }
    fn keys() -> &'static (String, JwkSet) {
        static KEYS: OnceLock<(String, JwkSet)> = OnceLock::new();
        KEYS.get_or_init(|| {
            let private = RsaPrivateKey::new(&mut rand::rngs::OsRng,2048).unwrap();
            let jwks = json!({"keys":[{"kty":"RSA","alg":"RS256","use":"sig","kid":"test-key", "n":URL_SAFE_NO_PAD.encode(private.n().to_bytes_be()),"e":URL_SAFE_NO_PAD.encode(private.e().to_bytes_be())}]});
            (private.to_pkcs8_pem(LineEnding::LF).unwrap().to_string(), serde_json::from_value(jwks).unwrap())
        })
    }
    fn claims() -> Value {
        json!({"iss":config().issuer(),"sub":"01928f50-6027-7000-8000-000000000001","client_id":config().client_id,"token_use":"access","exp":SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs()+3600})
    }
    fn sign(claims: &Value) -> String {
        let mut header = Header::new(Algorithm::RS256);
        header.kid = Some("test-key".into());
        encode(
            &header,
            claims,
            &EncodingKey::from_rsa_pem(keys().0.as_bytes()).unwrap(),
        )
        .unwrap()
    }

    #[test]
    fn signed_access_token_returns_verified_subject() {
        let claims = claims();
        assert_eq!(
            verify_with_keys(&config(), &sign(&claims), &keys().1).unwrap(),
            claims["sub"].as_str().unwrap()
        );
    }
    #[test]
    fn rejects_wrong_pool_client_token_use_subject_expiry_and_algorithm() {
        for (field, value) in [
            ("iss", json!("https://attacker.example")),
            ("client_id", json!("otherclient")),
            ("token_use", json!("id")),
            ("sub", json!("")),
            ("sub", json!("not-a-cognito-subject")),
            ("exp", json!(1)),
        ] {
            let mut claims = claims();
            claims[field] = value;
            assert_eq!(
                verify_with_keys(&config(), &sign(&claims), &keys().1),
                Err(Error::Unauthorized),
                "{field}"
            );
        }
        let token = encode(
            &Header::new(Algorithm::HS256),
            &claims(),
            &EncodingKey::from_secret(b"01234567890123456789012345678901").unwrap(),
        )
        .unwrap();
        assert!(verify_with_keys(&config(), &token, &keys().1).is_err());
        let mut token = sign(&claims());
        token.push_str("tampered");
        assert!(verify_with_keys(&config(), &token, &keys().1).is_err());
    }
    #[test]
    fn config_rejects_untrusted_host_or_pool_components() {
        assert!(config().validate().is_ok());
        let mut bad = config();
        bad.region = "attacker.example/path".into();
        assert!(bad.validate().is_err());
        let mut bad = config();
        bad.pool = "us-east-1_otherpool".into();
        assert!(bad.validate().is_err());
        let mut bad = config();
        bad.client_id.clear();
        assert!(bad.validate().is_err());
    }
}
