//! Explicit opt-in, loopback-only AWS emulator tests. Never loads AWS profiles or real credentials.
use aws_sdk_dynamodb::{
    config::{BehaviorVersion, Credentials, Region},
    types::{AttributeDefinition, BillingMode, KeySchemaElement, KeyType, ScalarAttributeType},
    Client,
};
use base64::{engine::general_purpose::STANDARD, Engine};
use sha2::{Digest, Sha256};
use timekeeper_cloud::{
    dynamo::DynamoStore,
    protocol::{Envelope, Upload, MAX_BYTES},
    service::{self, Store},
    Error,
};

fn upload(version: i64, bytes: &[u8]) -> Upload {
    Upload {
        operation_id: uuid::Uuid::now_v7().to_string(),
        expected_version: version,
        envelope: Envelope {
            sha256: format!("{:x}", Sha256::digest(bytes)),
            payload: STANDARD.encode(bytes),
        },
    }
}

#[tokio::test]
#[ignore = "requires DynamoDB Local on loopback; set TIMEKEEPER_DYNAMODB_LOCAL_PORT"]
async fn real_transactions_chunk_roundtrip_cas_receipts_and_retention() {
    let port: u16 = std::env::var("TIMEKEEPER_DYNAMODB_LOCAL_PORT")
        .expect("explicit local port")
        .parse()
        .unwrap();
    let config = aws_sdk_dynamodb::Config::builder()
        .behavior_version(BehaviorVersion::latest())
        .region(Region::new("ca-central-1"))
        .credentials_provider(Credentials::new(
            "localtest",
            "localtest",
            None,
            None,
            "local-only",
        ))
        .endpoint_url(format!("http://127.0.0.1:{port}"))
        .build();
    let client = Client::from_conf(config);
    let table = format!("timekeeper-test-{}", uuid::Uuid::now_v7());
    client
        .create_table()
        .table_name(&table)
        .billing_mode(BillingMode::PayPerRequest)
        .attribute_definitions(
            AttributeDefinition::builder()
                .attribute_name("PK")
                .attribute_type(ScalarAttributeType::S)
                .build()
                .unwrap(),
        )
        .attribute_definitions(
            AttributeDefinition::builder()
                .attribute_name("SK")
                .attribute_type(ScalarAttributeType::S)
                .build()
                .unwrap(),
        )
        .key_schema(
            KeySchemaElement::builder()
                .attribute_name("PK")
                .key_type(KeyType::Hash)
                .build()
                .unwrap(),
        )
        .key_schema(
            KeySchemaElement::builder()
                .attribute_name("SK")
                .key_type(KeyType::Range)
                .build()
                .unwrap(),
        )
        .send()
        .await
        .unwrap();
    let store = DynamoStore::new(client.clone(), table.clone());
    assert!(store.read("owner-a").await.unwrap().is_none());
    let first = upload(0, &vec![7; MAX_BYTES]);
    let receipt = service::upload(&store, "owner-a", first.clone())
        .await
        .unwrap();
    assert_eq!(receipt.version, 1);
    assert_eq!(
        store.read("owner-a").await.unwrap().unwrap().envelope,
        first.envelope
    );
    assert!(store.read("owner-b").await.unwrap().is_none());
    assert_eq!(
        service::upload(&store, "owner-a", upload(0, b"stale")).await,
        Err(Error::Conflict)
    );
    let second = upload(1, &vec![8; MAX_BYTES]);
    service::upload(&store, "owner-a", second.clone())
        .await
        .unwrap();
    assert_eq!(
        service::upload(&store, "owner-a", first.clone())
            .await
            .unwrap(),
        receipt
    );
    let mut reuse = upload(0, b"changed");
    reuse.operation_id = first.operation_id.clone();
    assert_eq!(
        service::upload(&store, "owner-a", reuse).await,
        Err(Error::Conflict)
    );
    assert_eq!(
        store.read("owner-a").await.unwrap().unwrap().envelope,
        second.envelope
    );
    let scan = client
        .scan()
        .table_name(&table)
        .consistent_read(true)
        .send()
        .await
        .unwrap();
    // Scan paginates at 1 MiB; old/new head metadata is checked by exact gets below.
    assert!(!scan.items().is_empty());
    for sk in [
        "HEAD".into(),
        format!("OP#{}", first.operation_id),
        format!("SNAP#{}", second.operation_id),
        format!("SNAP#{}#000", second.operation_id),
    ] {
        let item = client
            .get_item()
            .table_name(&table)
            .key(
                "PK",
                aws_sdk_dynamodb::types::AttributeValue::S("USER#owner-a".into()),
            )
            .key("SK", aws_sdk_dynamodb::types::AttributeValue::S(sk))
            .consistent_read(true)
            .send()
            .await
            .unwrap()
            .item
            .unwrap();
        assert!(!item.contains_key("expires_at"));
    }
    for sk in [
        format!("SNAP#{}", first.operation_id),
        format!("SNAP#{}#000", first.operation_id),
        format!("SNAP#{}#005", first.operation_id),
    ] {
        let item = client
            .get_item()
            .table_name(&table)
            .key(
                "PK",
                aws_sdk_dynamodb::types::AttributeValue::S("USER#owner-a".into()),
            )
            .key("SK", aws_sdk_dynamodb::types::AttributeValue::S(sk))
            .consistent_read(true)
            .send()
            .await
            .unwrap()
            .item
            .unwrap();
        assert!(item.contains_key("expires_at"));
    }
    let (a, b) = tokio::join!(
        service::upload(&store, "owner-b", upload(0, b"a")),
        service::upload(&store, "owner-b", upload(0, b"b"))
    );
    assert_eq!(usize::from(a.is_ok()) + usize::from(b.is_ok()), 1);
    assert_eq!(
        store
            .read("owner-b")
            .await
            .unwrap()
            .unwrap()
            .receipt
            .version,
        1
    );
    let corrupt = upload(0, b"old snapshot");
    service::upload(&store, "owner-c", corrupt.clone())
        .await
        .unwrap();
    let previous = store.read("owner-c").await.unwrap().unwrap();
    client
        .delete_item()
        .table_name(&table)
        .key(
            "PK",
            aws_sdk_dynamodb::types::AttributeValue::S("USER#owner-c".into()),
        )
        .key(
            "SK",
            aws_sdk_dynamodb::types::AttributeValue::S(format!(
                "SNAP#{}#000",
                corrupt.operation_id
            )),
        )
        .send()
        .await
        .unwrap();
    let replacement = upload(1, b"replacement");
    assert_eq!(
        store.commit("owner-c", Some(&previous), &replacement).await,
        Err(Error::Unavailable)
    );
    assert!(store
        .receipt("owner-c", &replacement.operation_id)
        .await
        .unwrap()
        .is_none());
    let head = client
        .get_item()
        .table_name(&table)
        .key(
            "PK",
            aws_sdk_dynamodb::types::AttributeValue::S("USER#owner-c".into()),
        )
        .key(
            "SK",
            aws_sdk_dynamodb::types::AttributeValue::S("HEAD".into()),
        )
        .consistent_read(true)
        .send()
        .await
        .unwrap()
        .item
        .unwrap();
    assert_eq!(head["version"].as_n().unwrap(), "1");
    client
        .delete_table()
        .table_name(&table)
        .send()
        .await
        .unwrap();
}
