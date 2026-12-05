use crate::{
    protocol::{Envelope, Receipt, Stored, Upload, CHUNK_BYTES, MAX_BYTES},
    service::Store,
    Error, Result,
};
use async_trait::async_trait;
use aws_sdk_dynamodb::{
    operation::transact_write_items::TransactWriteItemsError,
    primitives::Blob,
    types::{AttributeValue as Av, Put, TransactWriteItem, Update},
    Client,
};
use base64::{engine::general_purpose::STANDARD, Engine};
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use std::{
    collections::HashMap,
    time::{SystemTime, UNIX_EPOCH},
};

type Item = HashMap<String, Av>;
const RETENTION_SECONDS: u64 = 30 * 24 * 60 * 60;

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Manifest {
    receipt: Receipt,
    chunks: usize,
}

fn key(owner: &str, sk: String) -> Item {
    HashMap::from([
        ("PK".into(), Av::S(format!("USER#{owner}"))),
        ("SK".into(), Av::S(sk)),
    ])
}

fn document<T: Serialize>(owner: &str, sk: String, value: &T) -> Result<Item> {
    let mut item = key(owner, sk);
    item.insert(
        "document".into(),
        Av::S(serde_json::to_string(value).map_err(|_| Error::Unavailable)?),
    );
    Ok(item)
}

fn decode<T: DeserializeOwned>(item: Item) -> Result<T> {
    let json = item
        .get("document")
        .and_then(|v| v.as_s().ok())
        .ok_or(Error::Unavailable)?;
    serde_json::from_str(json).map_err(|_| Error::Unavailable)
}

fn immutable_put(table: &str, item: Item) -> Result<TransactWriteItem> {
    Ok(TransactWriteItem::builder()
        .put(
            Put::builder()
                .table_name(table)
                .set_item(Some(item))
                .condition_expression("attribute_not_exists(PK)")
                .build()
                .map_err(|_| Error::Unavailable)?,
        )
        .build())
}

fn expire(table: &str, owner: &str, sk: String, at: u64) -> Result<TransactWriteItem> {
    let update = Update::builder()
        .table_name(table)
        .set_key(Some(key(owner, sk)))
        .condition_expression("attribute_exists(PK)")
        .update_expression("SET expires_at = :at")
        .expression_attribute_values(":at", Av::N(at.to_string()))
        .build()
        .map_err(|_| Error::Unavailable)?;
    Ok(TransactWriteItem::builder().update(update).build())
}

pub struct DynamoStore {
    client: Client,
    table: String,
}

impl DynamoStore {
    pub fn new(client: Client, table: String) -> Self {
        Self { client, table }
    }

    async fn get(&self, owner: &str, sk: String) -> Result<Option<Item>> {
        Ok(self
            .client
            .get_item()
            .table_name(&self.table)
            .set_key(Some(key(owner, sk)))
            .consistent_read(true)
            .send()
            .await
            .map_err(|_| Error::Unavailable)?
            .item)
    }

    fn transaction(
        &self,
        owner: &str,
        previous: Option<&Stored>,
        upload: &Upload,
        now: u64,
    ) -> Result<(Vec<TransactWriteItem>, Receipt)> {
        let bytes = upload.bytes()?;
        if previous.map_or(0, |s| s.receipt.version) != upload.expected_version {
            return Err(Error::Conflict);
        }
        let receipt = Receipt {
            operation_id: upload.operation_id.clone(),
            version: upload.expected_version + 1,
            sha256: upload.envelope.sha256.clone(),
        };
        let manifest = Manifest {
            receipt: receipt.clone(),
            chunks: bytes.len().div_ceil(CHUNK_BYTES),
        };
        let mut head = document(owner, "HEAD".into(), &manifest)?;
        head.insert("version".into(), Av::N(receipt.version.to_string()));
        head.insert("operation_id".into(), Av::S(receipt.operation_id.clone()));
        let mut head_put = Put::builder().table_name(&self.table).set_item(Some(head));
        head_put = if let Some(old) = previous {
            if old.receipt.operation_id == upload.operation_id {
                return Err(Error::Conflict);
            }
            head_put
                .condition_expression("#v = :expected AND #op = :old")
                .expression_attribute_names("#v", "version")
                .expression_attribute_names("#op", "operation_id")
                .expression_attribute_values(
                    ":expected",
                    Av::N(upload.expected_version.to_string()),
                )
                .expression_attribute_values(":old", Av::S(old.receipt.operation_id.clone()))
        } else {
            head_put.condition_expression("attribute_not_exists(PK)")
        };
        let mut items = vec![TransactWriteItem::builder()
            .put(head_put.build().map_err(|_| Error::Unavailable)?)
            .build()];
        items.push(immutable_put(
            &self.table,
            document(owner, format!("OP#{}", upload.operation_id), &receipt)?,
        )?);
        items.push(immutable_put(
            &self.table,
            document(owner, format!("SNAP#{}", upload.operation_id), &manifest)?,
        )?);
        for (i, chunk) in bytes.chunks(CHUNK_BYTES).enumerate() {
            let mut item = key(owner, format!("SNAP#{}#{i:03}", upload.operation_id));
            item.insert("bytes".into(), Av::B(Blob::new(chunk)));
            items.push(immutable_put(&self.table, item)?);
        }
        if let Some(old) = previous {
            let old_bytes = old.envelope.bytes().map_err(|_| Error::Unavailable)?;
            let expires = now
                .checked_add(RETENTION_SECONDS)
                .ok_or(Error::Unavailable)?;
            items.push(expire(
                &self.table,
                owner,
                format!("SNAP#{}", old.receipt.operation_id),
                expires,
            )?);
            for i in 0..old_bytes.len().div_ceil(CHUNK_BYTES) {
                items.push(expire(
                    &self.table,
                    owner,
                    format!("SNAP#{}#{i:03}", old.receipt.operation_id),
                    expires,
                )?);
            }
        }
        // At most 16 distinct actions and ~2 MiB of old+new data at the fixed 1 MiB cap.
        // Old data counts toward DynamoDB's 4 MiB transaction limit even for TTL updates.
        Ok((items, receipt))
    }
}

#[async_trait]
impl Store for DynamoStore {
    async fn read(&self, owner: &str) -> Result<Option<Stored>> {
        let Some(head) = self.get(owner, "HEAD".into()).await? else {
            return Ok(None);
        };
        let manifest: Manifest = decode(head)?;
        if manifest.chunks == 0
            || manifest.chunks > MAX_BYTES.div_ceil(CHUNK_BYTES)
            || manifest.receipt.version < 1
            || uuid::Uuid::parse_str(&manifest.receipt.operation_id).is_err()
        {
            return Err(Error::Unavailable);
        }
        let mut bytes = Vec::new();
        for i in 0..manifest.chunks {
            let item = self
                .get(
                    owner,
                    format!("SNAP#{}#{i:03}", manifest.receipt.operation_id),
                )
                .await?
                .ok_or(Error::Unavailable)?;
            let chunk = item
                .get("bytes")
                .and_then(|v| v.as_b().ok())
                .ok_or(Error::Unavailable)?
                .as_ref();
            if chunk.is_empty()
                || chunk.len() > CHUNK_BYTES
                || (i + 1 < manifest.chunks && chunk.len() != CHUNK_BYTES)
                || bytes.len() + chunk.len() > MAX_BYTES
            {
                return Err(Error::Unavailable);
            }
            bytes.extend_from_slice(chunk);
        }
        let envelope = Envelope {
            sha256: manifest.receipt.sha256.clone(),
            payload: STANDARD.encode(bytes),
        };
        envelope.bytes().map_err(|_| Error::Unavailable)?;
        Ok(Some(Stored {
            receipt: manifest.receipt,
            envelope,
        }))
    }
    async fn receipt(&self, owner: &str, operation: &str) -> Result<Option<Receipt>> {
        self.get(owner, format!("OP#{operation}"))
            .await?
            .map(decode)
            .transpose()
    }
    async fn commit(
        &self,
        owner: &str,
        previous: Option<&Stored>,
        upload: &Upload,
    ) -> Result<Receipt> {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(|_| Error::Unavailable)?
            .as_secs();
        let (items, receipt) = self.transaction(owner, previous, upload, now)?;
        self.client
            .transact_write_items()
            .set_transact_items(Some(items))
            .send()
            .await
            .map_err(|e| match e.as_service_error() {
                Some(TransactWriteItemsError::TransactionCanceledException(e))
                    if e.cancellation_reasons()
                        .iter()
                        .take(2)
                        .any(|r| r.code() == Some("ConditionalCheckFailed")) =>
                {
                    Error::Conflict
                }
                _ => Error::Unavailable,
            })?;
        Ok(receipt)
    }
}
