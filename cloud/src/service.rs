use crate::{
    protocol::{Receipt, Stored, Upload},
    Error, Result,
};
use async_trait::async_trait;

#[async_trait]
pub trait Store: Send + Sync {
    async fn read(&self, owner: &str) -> Result<Option<Stored>>;
    async fn receipt(&self, owner: &str, operation: &str) -> Result<Option<Receipt>>;
    async fn commit(
        &self,
        owner: &str,
        previous: Option<&Stored>,
        upload: &Upload,
    ) -> Result<Receipt>;
}

fn matching(receipt: Receipt, upload: &Upload) -> Result<Receipt> {
    if receipt.operation_id != upload.operation_id
        || receipt.version != upload.expected_version + 1
        || receipt.sha256 != upload.envelope.sha256
    {
        return Err(Error::Conflict);
    }
    Ok(receipt)
}

pub async fn upload(store: &dyn Store, owner: &str, upload: Upload) -> Result<Receipt> {
    upload.bytes()?;
    if let Some(receipt) = store.receipt(owner, &upload.operation_id).await? {
        return matching(receipt, &upload);
    }
    let previous = store.read(owner).await?;
    if previous.as_ref().map_or(0, |s| s.receipt.version) != upload.expected_version {
        if let Some(receipt) = store.receipt(owner, &upload.operation_id).await? {
            return matching(receipt, &upload);
        }
        return Err(Error::Conflict);
    }
    match store.commit(owner, previous.as_ref(), &upload).await {
        Ok(receipt) => matching(receipt, &upload),
        Err(error) => {
            // A lost transaction response can still represent a committed upload.
            if let Some(receipt) = store.receipt(owner, &upload.operation_id).await? {
                return matching(receipt, &upload);
            }
            Err(error)
        }
    }
}

#[cfg(test)]
mod tests;
