# AWS Service Verification

Date: December 4, 2026, America/Vancouver. Branch: `cleanup-unneeded-pieces`.

## Scope

Phase 2 implements the separate Rust Lambda service, snapshot wire protocol, Cognito access-JWT verification, versioned DynamoDB storage, CloudFormation templates and account/stack-guarded deployment helper. The desktop app is not connected to the service. No live records were opened/uploaded, no AWS resources were provisioned, no Tax resources were modified and no commit/push was made.

## Checks Run

From `/Users/kris/conductor/workspaces/platform-starter-v1/abuja/timekeeper/cloud`, using Rustup stable 1.96.1 with `/Users/kris/.cargo/bin` first on PATH:

- `cargo +stable test --locked`: 16 passed. The opt-in DynamoDB test is ignored in this default run.
- `TIMEKEEPER_DYNAMODB_LOCAL_PORT=48967 cargo +stable test --locked --test dynamodb_local -- --ignored`: 1 passed against official DynamoDB Local 3.3.2 with in-memory data and fictional credentials. Test endpoints are constructed as loopback only. Covers maximum-sized old/new snapshots, real conditional transactions, stale writes, independent owners, receipts, TTL assignment, concurrent updates and atomic rollback on missing prior chunks.
- `cargo +stable clippy --all-targets --locked -- -D warnings`: passed.
- `cargo +stable fmt --check`: passed.
- `cargo +stable build --locked`: passed for the native development service binary.
- `cargo +stable lambda build --release --arm64 --output-format zip --locked`: passed for Linux ARM64. Cargo Lambda 1.9.2.
- `node --test tests/deployment.test.mjs`: 3 passed. No AWS command is run by these tests.
- `uvx cfn-lint infra/artifacts.json infra/template.json`: passed, no findings. This is static validation, not an actual AWS deployment.

Separate native tests used `CARGO_TARGET_DIR=/Users/kris/.cargo/shared-targets/timekeeper-cloud-native` to avoid blocking the cross-build cache. This does not affect source or deployment configuration. This machine's Homebrew Rust 1.94.0 is too old for the pinned AWS SDK; no global toolchain was changed.

Regression checks from the existing app: `cargo test --lib --locked` in `/Users/kris/conductor/workspaces/platform-starter-v1/abuja/timekeeper/src-tauri` passed all 25 tests; `npm test` in `/Users/kris/conductor/workspaces/platform-starter-v1/abuja/timekeeper/frontend` passed all 10 tests. Existing native shell-open deprecation warning remains. No frontend source was changed in phase 2.

## Build Artifact

| Filename | Complete Absolute Path |
| --- | --- |
| bootstrap.zip | /Users/kris/.cargo/shared-targets/platform-starter-v1/lambda/timekeeper-cloud/bootstrap.zip |

ZIP integrity check passed. The contained `bootstrap` is an ELF 64-bit ARM aarch64 Linux executable. It was not invoked on AWS. Deployment tooling computes the ZIP's SHA-256 and uses that immutable object key rather than a mutable latest ZIP.

## Failure Tests

The initial protocol/service/auth tests were observed failing against unimplemented interfaces, then passing. HTTP tests first failed on the missing endpoint; the DynamoDB integration test first failed on the unimplemented adapter. A later regression test reproduced a false conflict when a concurrent retry commits between receipt and head reads; the service now rechecks the immutable receipt before declaring a version conflict.

Tests also cover invalid signatures, wrong issuer/client/token type, expired tokens, invalid subjects, oversized bodies, client-supplied owner fields, lost success responses, changed operation-ID content, cross-owner isolation, and distinguishing storage outages from session expiry/conflicts. The Lambda adapter round-trips the maximum 1 MiB compressed envelope through POST and GET.

## Still Unverified

No live Cognito signup/sign-in/refresh/revoke or JWKS-fetch acceptance; no deployed Function URL/IAM/resource-policy acceptance; no live CloudFormation execution. The deployment helper's account/tag validation and template contents are tested, but its actual AWS `plan`/`apply` paths have not been run. DynamoDB Local does not enforce IAM or model AWS latency/failures/TTL deletion timing. JWKS transport caching is implemented but was not tested against a live pool.

Native cloud credentials, OS vault, account/settings UI, synchronization coordinator, first pairing, whole-workspace conflict choices, backup-recovery UI and automatic scheduling remain phase 3. A native build is not a test of iOS/Android support. The temporary emulator is stopped after verification; its data was fictional and in-memory. The downloaded emulator is test tooling, not a new app runtime dependency.

## Deployment Review Notes

The public Function URL does application-level JWT authorization and has no browser CORS policy. Concurrency is capped, not spending. Production still needs budget/abuse monitoring, privacy/retention policy and user account deletion/export. MFA is off in the initial template; it is not silently advertised as supported. Access JWTs can remain usable until their 15-minute expiry after refresh-token revocation. Snapshot data is TLS-protected and encrypted at rest, not end-to-end encrypted. None of these local checks constitutes an App Store release sign-off.
