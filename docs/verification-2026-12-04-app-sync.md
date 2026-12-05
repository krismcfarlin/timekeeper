# Native Account And Sync Verification

Date: December 4, 2026. Branch: `cleanup-unneeded-pieces`.

## Result

The app-side AWS account/sync integration is implemented and passes isolated local verification. It is not a deployed or live-accepted sync product yet. No real user database was opened, no real Keychain entry was read/written by tests, no AWS profile was loaded and no AWS resources were provisioned.

## Implemented Behavior

- Native Cognito email signup, code confirmation/resend, sign-in, refresh, password recovery/reset and disconnect/revocation. Unsupported authentication challenges fail visibly rather than pretending to support MFA.
- New/refreshed access tokens are first authenticated by Cognito GetUser. The returned subject must match the token, issuer, public client, token use and expiry before the identity can own the local workspace. These native-only checks supplement the service's JWT signature validation.
- Public region/pool/client/Function URL configuration is pinned at build time. Redirects and arbitrary service hosts are rejected. Vault names distinguish deployment and local database path; workspace ownership includes the pool-qualified verified subject and deployment fingerprint.
- macOS Keychain stores only the refresh credential and verified owner. Access tokens remain in Rust memory; IPC replies contain status, not credentials. No cloud password, refresh/access token or AWS credential is stored in SQLite, browser storage or frontend configuration.
- One native runtime lock serializes account changes, sync and local logout. Every cloud command checks local unlock. Local logout clears cloud credentials without waiting for the network and preserves records/binding. Cloud disconnect attempts revocation and reports uncertainty when offline.
- The coordinator reconciles immutable pending operations before checking cloud head. It preserves edits made during requests and rejects invalid receipts, cloud version regression and stale local/remote choices. Initial pairing with existing records on both sides requires a whole-workspace decision.
- Downloads back up displaced data in the same SQLite transaction. Local backup restoration backs up the current records first, retains the known cloud version, and marks the restored copy dirty. It works without cloud credentials or bundled deployment configuration, but refuses unresolved pending uploads and active timers.
- The Account & Sync screen exposes honest unconfigured/unsupported/connected/error/conflict states, explicit replacement confirmations and recovery copies. Existing invoice/time/client/project behavior remains available.
- Automatic checks run hourly, on return/focus/online, on entering a safe screen and best-effort before native window hide. They defer during timers and editing routes. A timer stopping on a safe screen can trigger catch-up. Navigation into an editor during an already-started check waits until completion and data-query refresh. True termination cannot guarantee a sync.

## Verified

- Native `cargo test --lib --locked --quiet`: 45 passing tests, including 19 snapshot tests, 9 coordinator scenarios, 11 native cloud/auth/HTTP tests and 6 existing database tests.
- Native `cargo build --lib --locked --quiet`: passes. Existing deprecated shell-open warning remains unrelated to sync.
- Native `cargo clippy --all-targets --locked -- -D warnings -A deprecated`: passes. The suppression is solely for the existing print-preview shell API deprecation.
- Native `cargo fmt --check`: passes.
- Frontend `npm test`: 12 passing unit tests, including scheduling/deferral and overlapping-request handling.
- Frontend `npm run lint`: passes. Timer/context exports were separated so Fast Refresh checks also pass without weakening lint rules.
- Frontend `npm run build`: passes. The pre-existing stale Browserslist-data advisory remains.
- Frontend `npm run test:browser`: passes with 42 desktop/tablet/phone layout checks, additional desktop/phone conflict captures, no horizontal overflow in the checked states, labeled controls and zero browser page errors.
- Browser interactions cover signup/confirmation/sign-in, explicit conflict choice without unsolicited replacement, backup restoration, disconnect, timer deferral and failed-sync retry. Previous time-entry, timer recovery, invoice safety and local login/logout checks still pass.
- Cloud service `cargo +stable test --lib --locked --quiet`: 16 passing tests. Deployment guard Node suite: 3 passing tests. The DynamoDB Local integration was verified in Phase 2; it was not rerun in this phase.
- `git diff --check`: passes.

All HTTP fixtures bind exclusively to loopback and use fictional credentials. All SQLite fixtures use unique temporary paths. A macOS nonblocking accepted-socket issue in the HTTP test fixture was corrected by explicitly putting accepted sockets in blocking mode; the affected tests and full native suite were rerun successfully.

Visual review checked the approved teal/navy/Public Sans system, stacked phone layout, wrapped controls, readable recovery details and conflict decisions placed before account details. Screenshots are fictional browser fixtures, not screenshots of the user's data.

| Filename | Complete Absolute Path |
| --- | --- |
| desktop-sync-conflict.png | /Users/kris/conductor/workspaces/platform-starter-v1/abuja/.context/timekeeper-implementation/desktop-sync-conflict.png |
| phone-sync-conflict.png | /Users/kris/conductor/workspaces/platform-starter-v1/abuja/.context/timekeeper-implementation/phone-sync-conflict.png |
| verification.json | /Users/kris/conductor/workspaces/platform-starter-v1/abuja/.context/timekeeper-implementation/verification.json |

## Still Required

1. Deliberately select the AWS account/profile/region and verify ownership through the deployment helper before provisioning the independent Timekeeper stack.
2. Rebuild the native app with the resulting public Region/PoolId/ClientId/SyncUrl outputs. The current unconfigured build remains local-only.
3. Use two disposable native app workspaces to verify live email delivery, signup/recovery, Keychain save/unlock/delete and refresh after restart, network interruption, conflicts and recovery. Actual OS Keychain operations, signed/sandboxed packaging, native focus/hide delivery and AWS IAM/JWKS acceptance have not been tested here.
4. Add secure vault support and real packaging/device acceptance for iOS/Android/other desktop platforms before advertising their cloud support. Responsive browser checks do not prove native mobile support.
5. Complete account deletion/export, cloud-history recovery, privacy/retention policy, budget/abuse monitoring and distribution checks before release. Local recovery copies share the device database and are not an independent backup. Whole-workspace sync does not merge individual records or support team editing.
