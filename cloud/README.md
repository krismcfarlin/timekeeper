# Timekeeper Cloud Sync

Separate Rust Lambda service for Timekeeper. This does not connect the desktop app to AWS yet. Do not reuse Tax's pool, table, function, bucket or deployment stack.

## Contract

Every `/sync` request needs `Authorization: Bearer <Cognito access token>`. Only verified RS256 access tokens from this stack's pool/client are accepted. The owner partition comes exclusively from the verified subject, never a request parameter. The public Function URL still runs this authorization check before reading a body or accessing DynamoDB.

`GET /sync` returns `{version, operation_id, envelope}`. An unused account has version `0` and null operation/envelope. `POST /sync` accepts exactly:

```json
{
  "operation_id": "01928f50-6027-7000-8000-000000000001",
  "expected_version": 0,
  "envelope": {"sha256": "<64 lowercase hex characters>", "payload": "<base64 gzip bytes>"}
}
```

Successful POSTs return `{operation_id, version, sha256}`. The native pending upload's `local_revision` is local bookkeeping and must not be included at the request root. The server validates envelope size/digest and treats the compressed business snapshot as opaque; the native snapshot engine validates its decompressed schema and relationships before applying it.

Errors are stable JSON codes: `400 invalid_request`, `401 unauthorized`, `409 conflict`, `413 payload_too_large`, `503 service_unavailable`. A storage/JWKS outage must pause/retry, not sign the user out or invite a conflict overwrite. Responses use `Cache-Control: no-store`. There is no browser CORS configuration because the client sends requests from native Rust.

## Storage And Recovery

The compressed limit is 1 MiB. Binary DynamoDB chunks are at most 192 KiB. One transaction publishes the head, manifest, immutable chunks and operation receipt and adds 30-day TTL to the superseded manifest/chunks. The current head and its data never receive TTL. At maximum size this is 16 distinct transaction actions and approximately 2 MiB of old-plus-new data, below DynamoDB's limits.

Operation receipts remain without TTL so an offline device can safely retry after the data-retention window. Reusing an operation ID with a different digest/base version is rejected. Both lost success responses and retries racing between receipt/head reads are reconciled. Strong reads obtain the head, then its immutable chunks; newer uploads cannot mix chunks from different versions.

Snapshots are encrypted at rest by AWS and transported over TLS. This is not end-to-end encryption: the service/operator can read the data. Prior versions are retained for operator recovery, but a recovery/list-history API and app UI are not implemented. The table also enables point-in-time recovery. Account deletion/export and a retention/privacy policy remain release work.

## Local Checks

Run from `/Users/kris/conductor/workspaces/platform-starter-v1/abuja/timekeeper/cloud`. Use the Rustup stable toolchain; the AWS SDK requires Rust 1.94.1 or newer. Tested here with Rustup 1.96.1. This machine's Homebrew Rust 1.94.0 cannot build it, so put `/Users/kris/.cargo/bin` first on PATH.

```sh
env PATH=/Users/kris/.cargo/bin:$PATH cargo +stable test --locked
node --test /Users/kris/conductor/workspaces/platform-starter-v1/abuja/timekeeper/cloud/tests/deployment.test.mjs
uvx cfn-lint /Users/kris/conductor/workspaces/platform-starter-v1/abuja/timekeeper/cloud/infra/artifacts.json /Users/kris/conductor/workspaces/platform-starter-v1/abuja/timekeeper/cloud/infra/template.json
```

The DynamoDB integration test is deliberately ignored by default. Start the official DynamoDB Local emulator with `-inMemory -sharedDb` on an unused local port, then explicitly opt in:

```sh
env PATH=/Users/kris/.cargo/bin:$PATH TIMEKEEPER_DYNAMODB_LOCAL_PORT=48967 cargo +stable test --locked --test dynamodb_local -- --ignored
```

That test constructs its own loopback endpoint and fictional credentials. It never loads AWS profiles or accepts a remote URL. It creates a uniquely named temporary table and exercises maximum-sized snapshots, version conflicts, cross-owner isolation, idempotency, retention and transaction rollback on a missing old chunk. Stop the temporary emulator afterward. Local DynamoDB does not validate IAM or Cognito deployment behavior.

## Deployment Guard

The deployment helper is deploy.mjs at `/Users/kris/conductor/workspaces/platform-starter-v1/abuja/timekeeper/cloud/scripts/deploy.mjs`. Do not run `apply` until the target account/profile/region are deliberately selected and app integration is ready.

```sh
node /Users/kris/conductor/workspaces/platform-starter-v1/abuja/timekeeper/cloud/scripts/deploy.mjs plan --profile TIMEKEEPER_PROFILE --region ca-central-1 --account YOUR_12_DIGIT_ACCOUNT --stack timekeeper-sync-dev
```

Replace the explicit placeholders. `plan` verifies STS account identity and ownership tags on existing stacks and prints proposed changes without writing resources. `apply` uses the same required arguments, verifies identity/tags, builds a Linux ARM64 ZIP with Cargo Lambda, then deploys a private artifact bucket and separate application stack. Artifact keys are SHA-256-addressed. Uploads enforce the expected bucket owner. Failed commands stop without automatic replay; inspect AWS state before a manual retry.

The helper requires AWS CLI, Cargo Lambda and its cross-compiler prerequisites. Use Rustup on PATH when running it. Its source and templates are tested locally, not against a live account. No deployment has been performed.

The Cognito client has no secret, 15-minute access tokens, revocable 30-day refresh tokens and verified-email signup/recovery. MFA is off in this initial template; no unsupported MFA challenge flow is advertised. Native refresh tokens must go in the OS credential vault, not SQLite or React storage. Local app unlock must remain available when cloud tokens expire. Locally verified access JWTs may remain usable until their short expiry after a refresh token is revoked.

## Native App Configuration

Native account flows and the Account & Sync screen are implemented, but remain deliberately unconfigured until the separate stack is deployed. After deliberately selecting and verifying the AWS account/profile/region, take the stack's public `Region`, `PoolId`, `ClientId` and `SyncUrl` outputs and set these **build-time** variables for the Tauri process:

```sh
export TIMEKEEPER_COGNITO_REGION='<Region output>'
export TIMEKEEPER_COGNITO_POOL_ID='<PoolId output>'
export TIMEKEEPER_COGNITO_CLIENT_ID='<ClientId output>'
export TIMEKEEPER_SYNC_URL='<SyncUrl output>'
```

These values are public configuration, not AWS credentials. Rebuild/restart the native app after changing them. No UI-supplied endpoint, owner identity, client secret or AWS access key is accepted. With all four variables absent, the app remains local-only and displays that sync is not configured. Partial/invalid configuration produces a visible error instead of guessing a destination.

The refresh credential is stored in macOS Keychain, namespaced by the deployment and local database path. Access tokens exist only in native process memory. Every new/refreshed token must pass Cognito GetUser over the pinned TLS endpoint; the authenticated token's issuer, public client, token use, expiry and matching subject are then checked before deriving the workspace owner. Merely decoding an unverified JWT does not establish an identity. The verified pool/subject and deployment fingerprint permanently bind the workspace. Changing pools, public clients or service URLs requires a deliberate future migration, not silently reassigning existing records.

Cloud disconnect removes the local credential and attempts refresh-token revocation; offline revocation uncertainty is reported. Local logout serializes with sync, clears the in-memory session and vault entry, and leaves the local login locked. It does not depend on a revocation network request. Business data, pending snapshots, backups and owner binding remain intact. Expired cloud credentials never prevent local unlock/time tracking. Only macOS vault support is implemented; other platforms fail closed on cloud credential persistence rather than storing plaintext.

Automatic checks run hourly, on focus/online/visibility return, when entering a safe screen, and best-effort before hiding the native window. They defer during active timers or editing routes. Reports, the invoice list and Account & Sync are safe catch-up screens; opening an editor during an in-flight check waits until it finishes to avoid stale form data. Native persisted active timers and SQLite revision checks independently prevent unsafe replacements. A true process exit is not a reliable sync hook. Conflict decisions cover the entire workspace; displaced local records are backed up atomically and are recoverable in the app even without cloud credentials or a configured deployment. Those local copies are not independent disaster-recovery backups.

Official account/vault references: [Cognito InitiateAuth](https://docs.aws.amazon.com/cognito-user-identity-pools/latest/APIReference/API_InitiateAuth.html), [Cognito GetUser](https://docs.aws.amazon.com/cognito-user-identity-pools/latest/APIReference/API_GetUser.html), [security-framework password APIs](https://docs.rs/security-framework/latest/security_framework/passwords/index.html).

## Operational Limits

On-demand DynamoDB, point-in-time recovery, retained S3 artifacts, Cognito and CloudWatch can incur charges. The public Function URL rejects unauthorized data access but still incurs invocation cost; reserved concurrency limits load, not total spend. Production needs budget/abuse monitoring and live IAM/Cognito/Keychain/two-device acceptance. Native account/sync UI paths have isolated automated tests, not live service acceptance. No actual user records should be uploaded until live acceptance passes on disposable workspaces.

Official constraints: [DynamoDB transactions](https://docs.aws.amazon.com/amazondynamodb/latest/APIReference/API_TransactWriteItems.html), [transaction IAM permissions](https://docs.aws.amazon.com/amazondynamodb/latest/developerguide/transaction-apis-iam.html), [Function URL authorization](https://docs.aws.amazon.com/lambda/latest/dg/urls-auth.html).
