# Local Sync Foundation Verification

Date: December 4, 2026. Branch: `cleanup-unneeded-pieces`.

## Scope

This is phase 1 only: the local snapshot engine and additive SQLite sync metadata. There is no AWS service, cloud login, network coordinator, account settings page or hourly scheduling in this change. The application was not launched. No real user database, Tax resources or AWS account was accessed. No commit, push or deployment was made.

## Evidence

Commands run from `/Users/kris/conductor/workspaces/platform-starter-v1/abuja/timekeeper/src-tauri`:

- `cargo test --lib --locked`: 25 passed, 0 failed. Includes 19 snapshot/sync tests and 6 pre-existing database tests.
- `cargo build --lib`: passed. Existing shell-open deprecation warning remains.
- `cargo check --lib`: passed; the initial run reported intentionally unused private snapshot primitives. The module now explicitly scopes that warning allowance to non-test builds until the network coordinator is connected.
- `cargo fmt`: applied standard Rust formatting, including formatting-only changes in existing native code.

Commands run from `/Users/kris/conductor/workspaces/platform-starter-v1/abuja/timekeeper/frontend`:

- `npm test`: 10 passed, 0 failed.
- `npm run build`: passed. Existing stale Browserslist dataset warning remains.

Command run from `/Users/kris/conductor/workspaces/platform-starter-v1/abuja/timekeeper`:

- `git diff --check`: passed. This checks tracked diffs, not new untracked files.

The first seven tests were observed failing with the unimplemented snapshot interface, then passing after implementation. The timer and explicit keep-local conflict tests were also observed failing before those behaviors were added. Additional edge cases were added as regression coverage.

## Tested Guarantees

- All six business tables round-trip with original IDs, timestamps, time dates, invoice associations, payment notes and source-entry IDs.
- Auth settings and sessions are excluded; applying a snapshot does not sign in the destination device.
- Existing pre-sync records remain unchanged when metadata/triggers are added; they start unsynced.
- Insert/update/delete revisions cover every business table and participate in SQL rollback.
- A stale local revision, wrong owner, old cloud version, invalid column type, invalid UUID or bad relationship cannot replace local data.
- A backup is committed atomically with replacement. Failure to write a backup aborts replacement. Backups can be read and integrity-checked by the private core.
- Upload retries survive database reopen and remain immutable despite later local edits. An acknowledgement advances only the captured revision and rejects stale operation IDs/wrong versions.
- Explicit keep-local resolution captures the latest local work in a new operation; failed rebasing retains the previous pending operation and version.
- Explicit remote resolution preserves the displaced workspace and retires its conflicting pending upload.
- Active timer rows prevent snapshot upload/replacement, including after reopening the database.
- Empty snapshots propagate deletions; optional task/invoice links and zero-hour values survive.
- Integrity checks and both compressed/decompressed size limits reject invalid envelopes, including excessive gzip expansion.

## Limits And Next Work

No end-to-end AWS sync or real account isolation has been tested. Account binding currently accepts a trusted internal identity key; the future Cognito verifier must supply a verified, pool-qualified identity. Callers must obtain explicit user consent before invoking either conflict-resolution primitive. There is no exposed backup-recovery UI yet.

Backups are business-data snapshots inside the same local SQLite database. They are not independent backups of the user's actual database, nor protection against loss of the disk. These tests did not create a new backup of live user data.

Native builds and React tests do not establish iOS/Android support or OS credential-vault behavior. Physical-device, native-window and live-cloud acceptance remain outstanding. Next: implement isolated Cognito-authenticated service and conditional DynamoDB storage, then the native cloud client/settings/scheduler. Do not deploy or point at Tax resources as a shortcut.
