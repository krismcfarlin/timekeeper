use std::{env, sync::Arc};
use timekeeper_cloud::{
    auth::{CognitoVerifier, Config},
    dynamo::DynamoStore,
    http::{lambda_response, router, App},
};

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let auth = Config {
        region: env::var("AWS_REGION")?,
        pool: env::var("COGNITO_POOL_ID")?,
        client_id: env::var("COGNITO_CLIENT_ID")?,
    };
    let verifier = CognitoVerifier::new(auth)?;
    let config = aws_config::defaults(aws_config::BehaviorVersion::latest())
        .load()
        .await;
    let store = DynamoStore::new(
        aws_sdk_dynamodb::Client::new(&config),
        env::var("TIMEKEEPER_TABLE")?,
    );
    let app = router(Arc::new(App {
        verifier: Arc::new(verifier),
        store: Arc::new(store),
    }));
    // No request/SDK tracing: tokens and business records must not enter logs.
    lambda_http::run(lambda_http::service_fn(move |request| {
        lambda_response(app.clone(), request)
    }))
    .await?;
    Ok(())
}
