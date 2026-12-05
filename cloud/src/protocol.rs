use crate::{Error, Result};
use base64::{engine::general_purpose::STANDARD, Engine};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

pub const MAX_BYTES: usize = 1024 * 1024;
pub const CHUNK_BYTES: usize = 192 * 1024;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Envelope {
    pub sha256: String,
    pub payload: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Upload {
    pub operation_id: String,
    pub expected_version: i64,
    pub envelope: Envelope,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Receipt {
    pub operation_id: String,
    pub version: i64,
    pub sha256: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Stored {
    pub receipt: Receipt,
    pub envelope: Envelope,
}

impl Upload {
    pub fn bytes(&self) -> Result<Vec<u8>> {
        let operation = uuid::Uuid::parse_str(&self.operation_id).map_err(|_| Error::Invalid)?;
        if operation.to_string() != self.operation_id
            || self.expected_version < 0
            || self.expected_version == i64::MAX
        {
            return Err(Error::Invalid);
        }
        self.envelope.bytes()
    }
}

impl Envelope {
    pub fn bytes(&self) -> Result<Vec<u8>> {
        if self.sha256.len() != 64 || self.payload.len() > MAX_BYTES.div_ceil(3) * 4 {
            return Err(Error::Invalid);
        }
        let bytes = STANDARD.decode(&self.payload).map_err(|_| Error::Invalid)?;
        if bytes.is_empty()
            || bytes.len() > MAX_BYTES
            || format!("{:x}", Sha256::digest(&bytes)) != self.sha256
        {
            return Err(Error::Invalid);
        }
        Ok(bytes)
    }
}
