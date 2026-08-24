# Cleanup Unneeded Pieces Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Remove the non-essential subsystems that are creating release, security, and maintenance drag so Timekeeper becomes a simpler local desktop time tracker.

**Architecture:** The cleanup is a subtraction pass, not a redesign pass. Keep the timer, clients, projects, tasks, reports, and invoices flows intact; remove optional integrations and backend-like infrastructure in vertical slices so the app stays runnable after each task.

**Tech Stack:** Tauri v2, React, Vite, Rust, TrailBase/SQLite migrations

---

## File Map

- `frontend/src/App.jsx`
  Route registration. Remove routes for deleted features.
- `frontend/src/components/Layout.jsx`
  Main navigation. Remove menu items for deleted features.
- `frontend/src/lib/client.js`
  Current TrailBase HTTP client bootstrap. Likely replaced or heavily simplified once TrailBase is removed.
- `frontend/src/pages/CalendarImport.jsx`
  Google Calendar import feature. Candidate for deletion.
- `frontend/src/pages/Invoices.jsx`
  Invoice list feature. Must remain working after cleanup.
- `frontend/src/pages/InvoiceEditor.jsx`
  Invoice editor feature. Must remain working after cleanup.
- `frontend/src/pages/Timer.jsx`
  Core timer flow. Must remain working after cleanup.
- `frontend/src/pages/Clients.jsx`
  Core client management. Must remain working after cleanup.
- `frontend/src/pages/Projects.jsx`
  Core project management. Must remain working after cleanup.
- `frontend/src/pages/Reports.jsx`
  Core reporting. Must remain working after cleanup.
- `src-tauri/src/lib.rs`
  Tauri runtime bootstrap. Currently owns TrailBase sidecar spawn, Google OAuth, backup upload, tray/menu integrations.
- `src-tauri/Cargo.toml`
  Rust dependencies. Remove AWS, reqwest, URL encoding, and shell-adjacent dependencies that only exist for deleted features.
- `src-tauri/capabilities/default.json`
  Tauri permissions. Tighten after removing sidecar/shell requirements.
- `src-tauri/tauri.conf.json`
  Tauri bundle/runtime config. Remove `externalBin` and unused resources if TrailBase goes away.
- `traildepot/config.textproto`
  TrailBase record API configuration. Candidate for deletion if TrailBase is removed.
- `traildepot/migrations/main/U1741826400__timekeeper_schema.sql`
  Base schema. Will need a replacement persistence story or migration strategy.
- `traildepot/migrations/main/U1741900000__invoices.sql`
  Invoice schema changes. Must remain compatible with the final persistence layer.
- `traildepot/migrations/main/U1741900001__fix_invoice_view.sql`
  Invoice view patch. Must remain compatible with the final persistence layer.
- `traildepot/migrations/main/U1741900002__entry_source_tracking.sql`
  Calendar/import and invoice linkage schema changes. Calendar-specific parts may be trimmed, but invoice linkage must remain.
- `backup.sh`
  Spaces backup helper. Candidate for deletion.
- `restore.sh`
  Backup restore helper. Candidate for deletion.
- `dev.sh`
  Local dev helper around Tauri/TrailBase ports. Candidate for deletion or rewrite.
- `start.sh`
  Legacy startup script. Must be reconciled with final architecture.
- `README.md`
  User-facing setup and feature documentation. Update after cleanup.

---

### Task 1: Lock The Keep/Remove Boundary

**Files:**
- Modify: `README.md`
- Create: `docs/superpowers/plans/2026-08-24-cleanup-unneeded-pieces.md`

- [ ] **Step 1: Write the feature-retention checklist**

Create and agree on this boundary before code deletion:

```text
Keep:
- Timer
- Clients
- Projects
- Tasks
- Reports
- Invoices
- Tray timer controls

Remove:
- Google Calendar import
- Google OAuth config flow
- Spaces backup/restore helpers
- stale PocketBase leftovers and docs drift

Keep for now:
- TrailBase sidecar
- simple local auth/login
```

- [ ] **Step 2: Verify the current branch base**

Run: `cd timekeeper && git branch --show-current && git log --oneline --decorate -1`

Expected:
- current branch is `cleanup-unneeded-pieces`
- `HEAD` is based on merged `main`

- [ ] **Step 3: Commit the agreed boundary**

```bash
cd timekeeper
git add README.md docs/superpowers/plans/2026-08-24-cleanup-unneeded-pieces.md
git commit -m "docs: define cleanup scope"
```

---

### Task 2: Remove Google Calendar Import End-To-End

**Files:**
- Delete: `frontend/src/pages/CalendarImport.jsx`
- Modify: `frontend/src/App.jsx`
- Modify: `frontend/src/components/Layout.jsx`
- Modify: `src-tauri/src/lib.rs`
- Modify: `src-tauri/Cargo.toml`

- [ ] **Step 1: Delete the route and navigation entry**

Required edits:

```jsx
// frontend/src/App.jsx
// Remove:
// import CalendarImport from './pages/CalendarImport'
// <Route path="calendar" element={<CalendarImport />} />
```

```jsx
// frontend/src/components/Layout.jsx
// Remove the /calendar nav item from the exported nav list.
```

- [ ] **Step 2: Remove Rust Google OAuth commands**

Delete from `src-tauri/src/lib.rs`:

```rust
// Remove:
// struct GoogleOAuthConfig
// load_google_oauth_config(...)
// google_auth_start(...)
// google_fetch_events(...)
```

Also remove them from:

```rust
tauri::generate_handler![ ... ]
```

- [ ] **Step 3: Remove no-longer-needed Rust dependencies**

Delete unused entries from `src-tauri/Cargo.toml` if Google import is gone:

```toml
reqwest = { version = "0.12", features = ["json"] }
urlencoding = "2"
```

Keep only dependencies still used by remaining features.

- [ ] **Step 4: Verify removal**

Run:

```bash
cd timekeeper
rg -n "CalendarImport|google_auth_start|google_fetch_events|google_oauth|calendar.readonly" frontend src-tauri
```

Expected:
- no matches

- [ ] **Step 5: Verify app still builds**

Run:

```bash
cd timekeeper/frontend && npm run lint
cd /Users/kris/conductor/workspaces/platform-starter-v1/abuja/timekeeper/frontend && npm run build
cd /Users/kris/conductor/workspaces/platform-starter-v1/abuja/timekeeper/src-tauri && cargo check
```

Expected:
- all commands exit `0`

- [ ] **Step 6: Commit**

```bash
cd timekeeper
git add frontend/src/App.jsx frontend/src/components/Layout.jsx src-tauri/src/lib.rs src-tauri/Cargo.toml
git rm frontend/src/pages/CalendarImport.jsx
git commit -m "refactor: remove calendar import feature"
```

---

### Task 3: Preserve Invoices While Removing Calendar-Specific Coupling

**Files:**
- Modify: `frontend/src/pages/Invoices.jsx`
- Modify: `frontend/src/pages/InvoiceEditor.jsx`
- Modify: `traildepot/migrations/main/U1741900002__entry_source_tracking.sql`

- [ ] **Step 1: Keep invoice UI routes and nav intact**

Do not delete:

```text
frontend/src/pages/Invoices.jsx
frontend/src/pages/InvoiceEditor.jsx
App.jsx invoice routes
Layout.jsx invoices nav item
```

- [ ] **Step 2: Keep invoice linkage, trim only calendar-specific tracking**

The current migration mixes two different concerns:

```text
source_entry_ids  -> invoice line item linkage, keep
source_event_id   -> calendar import dedupe, remove or ignore once calendar import is deleted
```

- [ ] **Step 3: Verify invoice behavior still works after calendar removal**

Manual verification checklist:

```text
1. Create invoice
2. Import uninvoiced time into invoice
3. Save invoice
4. Re-open invoice
5. Remove one imported line item
6. Save again
7. Confirm removed time entries become available for invoicing again
```

- [ ] **Step 4: Verify invoice totals and refresh behavior**

Manual verification checklist:

```text
1. Edit invoice line items
2. Save
3. Confirm invoice list totals refresh without a full app restart
```

- [ ] **Step 5: Commit**

```bash
cd timekeeper
git add frontend/src/pages/Invoices.jsx frontend/src/pages/InvoiceEditor.jsx traildepot/migrations/main/U1741900002__entry_source_tracking.sql
git commit -m "refactor: preserve invoices while removing calendar coupling"
```

---

### Task 4: Remove Backup/Restore And Cloud Backup Code

**Files:**
- Delete: `backup.sh`
- Delete: `restore.sh`
- Modify: `src-tauri/src/lib.rs`
- Modify: `src-tauri/Cargo.toml`

- [ ] **Step 1: Remove backup helpers**

Delete:

```text
backup.sh
restore.sh
```

- [ ] **Step 2: Remove Rust backup code**

Delete from `src-tauri/src/lib.rs`:

```rust
// Remove:
// SPACES_TEMPLATE
// SpacesConfig
// run_backup(...)
// cleanup_old_backups(...)
```

Also remove the backup spawn from app setup:

```rust
tauri::async_runtime::spawn(async move {
    run_backup(backup_dir).await;
});
```

- [ ] **Step 3: Remove AWS dependencies**

Delete from `src-tauri/Cargo.toml`:

```toml
aws-sdk-s3 = { version = "1", features = ["behavior-version-latest"] }
aws-config = "1"
chrono = "0.4"
toml = "0.8"
```

Then re-add only what is still needed by remaining Rust code.

- [ ] **Step 4: Verify removal**

Run:

```bash
cd timekeeper
rg -n "spaces.toml|run_backup|cleanup_old_backups|aws-sdk-s3|aws-config|DigitalOcean Spaces|backups/" src-tauri backup.sh restore.sh
```

Expected:
- no matches

- [ ] **Step 5: Verify app still builds**

Run:

```bash
cd timekeeper/frontend && npm run lint
cd /Users/kris/conductor/workspaces/platform-starter-v1/abuja/timekeeper/frontend && npm run build
cd /Users/kris/conductor/workspaces/platform-starter-v1/abuja/timekeeper/src-tauri && cargo check
```

Expected:
- all commands exit `0`

- [ ] **Step 6: Commit**

```bash
cd timekeeper
git add src-tauri/src/lib.rs src-tauri/Cargo.toml
git rm backup.sh restore.sh
git commit -m "refactor: remove backup feature"
```

---

### Task 5: Replace TrailBase Sidecar With Simpler Local Persistence

**Files:**
- Modify: `frontend/src/lib/client.js`
- Modify: `frontend/src/pages/Clients.jsx`
- Modify: `frontend/src/pages/Projects.jsx`
- Modify: `frontend/src/pages/Tasks` usage sites embedded in existing pages
- Modify: `frontend/src/pages/Timer.jsx`
- Modify: `frontend/src/pages/Reports.jsx`
- Modify: `src-tauri/src/lib.rs`
- Modify: `src-tauri/Cargo.toml`
- Modify: `src-tauri/capabilities/default.json`
- Modify: `src-tauri/tauri.conf.json`
- Delete: `traildepot/config.textproto`
- Delete: `scripts/download-trail.sh`
- Delete: `src-tauri/binaries/trail-aarch64-apple-darwin`

- [ ] **Step 1: Choose the replacement layer**

Use one of these and commit to it before implementation:

```text
Option A: tauri-plugin-sql for frontend-driven local queries
Option B: rusqlite/sqlx behind explicit Tauri commands
```

Constraint:
- do not keep a local HTTP API server if the goal is cleanup

- [ ] **Step 2: Remove TrailBase bootstrap from Rust**

Delete sidecar startup from `src-tauri/src/lib.rs`:

```rust
// Remove:
// trail_already_running check
// args construction for "trail"
// app.shell().sidecar("trail")...
```

- [ ] **Step 3: Tighten Tauri packaging and permissions**

Required cleanup targets:

```json
// src-tauri/tauri.conf.json
// remove externalBin and trail resources
```

```json
// src-tauri/capabilities/default.json
// remove shell:allow-execute
// remove shell:allow-spawn
```

- [ ] **Step 4: Replace the frontend data client**

`frontend/src/lib/client.js` must stop doing this:

```js
initClient('http://localhost:47400', ...)
```

Replace it with either:
- typed wrappers around Tauri invoke commands, or
- SQL plugin access wrappers

All calling pages must be updated to the new client abstraction in the same task slice.

- [ ] **Step 5: Remove TrailBase-specific files**

Delete:

```text
traildepot/config.textproto
scripts/download-trail.sh
src-tauri/binaries/trail-aarch64-apple-darwin
```

- [ ] **Step 6: Verify TrailBase is gone**

Run:

```bash
cd timekeeper
rg -n "trailbase|TrailBase|localhost:47400|sidecar\\(\"trail\"\\)|externalBin|shell:allow-spawn|shell:allow-execute" frontend src-tauri traildepot scripts
```

Expected:
- no matches

- [ ] **Step 7: Verify app still builds**

Run:

```bash
cd timekeeper/frontend && npm run lint
cd /Users/kris/conductor/workspaces/platform-starter-v1/abuja/timekeeper/frontend && npm run build
cd /Users/kris/conductor/workspaces/platform-starter-v1/abuja/timekeeper/src-tauri && cargo check
```

Expected:
- all commands exit `0`

- [ ] **Step 8: Commit**

```bash
cd timekeeper
git add frontend src-tauri
git rm traildepot/config.textproto scripts/download-trail.sh src-tauri/binaries/trail-aarch64-apple-darwin
git commit -m "refactor: remove trailbase sidecar"
```

---

### Task 6: Clean Scripts, Docs, And Release Surface

**Files:**
- Modify: `README.md`
- Modify: `start.sh`
- Delete or modify: `dev.sh`

- [ ] **Step 1: Update README to match actual retained features**

README must describe only the kept product:

```text
- local desktop time tracking
- how to run it
- what features remain
- what setup files are needed
```

- [ ] **Step 2: Reconcile startup scripts**

If `start.sh` or `dev.sh` still mention PocketBase, TrailBase, invoices, calendar import, or backup flows, either delete them or rewrite them to the retained architecture.

- [ ] **Step 3: Verify docs/scripts consistency**

Run:

```bash
cd timekeeper
rg -n "PocketBase|TrailBase|invoice|calendar import|Google Calendar|backup|restore|spaces.toml" README.md *.sh frontend src-tauri
```

Expected:
- only intentional references remain

- [ ] **Step 4: Final verification**

Run:

```bash
cd timekeeper/frontend && npm run lint
cd /Users/kris/conductor/workspaces/platform-starter-v1/abuja/timekeeper/frontend && npm run build
cd /Users/kris/conductor/workspaces/platform-starter-v1/abuja/timekeeper/src-tauri && cargo check
```

Expected:
- all commands exit `0`

- [ ] **Step 5: Commit**

```bash
cd timekeeper
git add README.md start.sh dev.sh
git commit -m "docs: align scripts and docs with simplified app"
```

---

## Self-Review

- Coverage check:
  - Google Calendar removal: covered in Task 2
  - Invoice removal: covered in Task 3
  - Backup removal: covered in Task 4
  - TrailBase sidecar removal: covered in Task 5
  - Docs and script cleanup: covered in Task 6
- Placeholder scan:
  - No `TODO` or `TBD` markers included
- Consistency check:
  - Cleanup keeps timer/clients/projects/reports and removes calendar/invoices/backup/TrailBase in discrete slices

Plan complete and saved to `docs/superpowers/plans/2026-08-24-cleanup-unneeded-pieces.md`. Two execution options:

1. Subagent-Driven (recommended) - I dispatch a fresh subagent per task, review between tasks, fast iteration
2. Inline Execution - Execute tasks in this session using executing-plans, batch execution with checkpoints

Which approach?
