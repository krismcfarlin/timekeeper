# TrailBase Removal Design

## Goal

Replace TrailBase with a simpler single-user local architecture while preserving existing SQLite business data and keeping the login flow, timer, reports, and invoices working.

## Non-Goals

- Multi-user support
- Password recovery
- Remote sync
- New product features
- Full schema rewrite

## Current Context

Timekeeper currently runs as:

- React frontend
- Tauri desktop shell
- TrailBase sidecar on `localhost:47400`
- SQLite database under the app data directory

The existing SQLite database already contains real user data:

- clients
- projects
- tasks
- time entries
- invoice tables

That data must be preserved. The migration should reuse the existing SQLite file instead of creating a fresh application store.

## Product Requirements

### Authentication

- The app is always single-user on a local machine.
- On first launch, the app should prompt for password creation.
- After the password is created, the app should log in immediately.
- On later launches, the app should remain unlocked until the user logs out.
- After logout, the app should require the password again.
- No password reset or recovery flow is required for now.

### Data

- Existing business tables must remain usable.
- Existing records must remain available after TrailBase removal.
- Invoice workflows must remain intact.
- Timer and report behavior must remain intact.

### Runtime

- No TrailBase sidecar process.
- No local HTTP CRUD API.
- One desktop app process plus SQLite.

## Recommended Architecture

### High-Level Shape

Replace TrailBase with:

- Rust-owned SQLite access inside the Tauri process
- explicit Tauri commands for app operations
- a thin frontend API wrapper around `invoke(...)`

This keeps the runtime simple:

- one app
- one SQLite file
- one local password hash
- one local session state

### Why This Approach

This is preferable to frontend-direct SQL because:

- auth rules stay out of React components
- data integrity logic stays centralized
- invoice/time-entry linking is easier to keep correct
- the app stops depending on a local server process

This is preferable to replacing TrailBase with another local backend because that would preserve the same class of complexity the cleanup is trying to remove.

## Data Model Strategy

### Reuse Existing SQLite File

The existing SQLite database file remains the source of truth.

We should preserve these current business tables:

- `clients`
- `projects`
- `tasks`
- `time_entries`
- `invoices`
- `invoice_line_items`

We should preserve current invoice linkage fields needed by the invoice workflow.

We should remove or ignore only fields that existed solely for removed features such as Calendar import.

### New Local Auth Tables

Add small app-owned tables for auth/session state.

Recommended minimum:

#### `app_settings`

- `key TEXT PRIMARY KEY`
- `value TEXT NOT NULL`

Used for:

- `owner_password_hash`
- `owner_password_salt` if needed by the chosen hashing scheme
- `is_initialized`

This key-value shape keeps migration simple and avoids overdesign.

#### `app_session`

Single-row local session state, for example:

- `id INTEGER PRIMARY KEY CHECK (id = 1)`
- `is_logged_in INTEGER NOT NULL`
- `updated_at TEXT NOT NULL`

Only one session exists because the app is single-user.

### TrailBase-Owned Tables

TrailBase-specific internal tables such as `_user`, `_session`, `_schema_history`, and similar should not be used by the rewritten app logic.

They may remain in the database initially during migration, but the app should stop depending on them as soon as auth and CRUD are moved to Rust.

## Auth Design

### First Run

On startup:

1. open the SQLite database
2. check `app_settings.is_initialized`
3. if missing or false, route the app to a password setup screen

Setup flow:

1. user enters a password
2. Rust hashes the password
3. Rust stores the hash locally
4. Rust marks the app initialized
5. Rust marks the local session logged in
6. frontend transitions into the app

### Login

Normal login flow:

1. frontend submits password to a Tauri command
2. Rust verifies against stored local hash
3. on success, Rust writes logged-in session state
4. frontend unlocks

### Session Persistence

The app should reopen directly into the authenticated UI if `app_session.is_logged_in = 1`.

Logout should only clear session state, not delete the password hash or app data.

## Frontend API Design

React components should stop talking directly to TrailBase and stop making assumptions about tables or views.

Introduce one frontend wrapper module that exposes explicit app operations.

### Auth Commands

- `authStatus()`
- `setupOwnerPassword(password)`
- `login(password)`
- `logout()`

### Clients

- `listClients()`
- `createClient(input)`
- `updateClient(input)`
- `setClientArchived(id, archived)`

### Projects

- `listProjects()`
- `createProject(input)`
- `updateProject(input)`

### Tasks

- `listTasks(projectId?)`
- `createTask(input)`
- `updateTask(input)`

### Time Entries

- `listTimeEntries(filter)`
- `createTimeEntry(input)`
- `updateTimeEntry(input)`
- `deleteTimeEntry(id)`

### Reports

- `reportSummary(filter)`

### Invoices

- `listInvoices()`
- `getInvoice(id)`
- `saveInvoice(input)`
- `deleteInvoice(id)`
- `listUninvoicedTime(clientId, from, to)`

## Backend Command Design

Rust should expose commands at the level of business operations, not generic SQL execution.

This means:

- no frontend raw SQL
- no generic `query(sql)` command
- no table-shaped auth API

Rust remains responsible for:

- opening the DB
- validating auth
- enforcing invoice/time-entry integrity
- shaping joined results for the UI

## Migration Strategy

### Principle

Do not perform a flag-day rewrite.

Move the app off TrailBase in vertical slices while continuing to use the same SQLite file.

### Order

#### Phase 1: Auth bootstrap

- add `app_settings`
- add `app_session`
- replace login/setup gating
- stop using TrailBase auth/session tables in the app flow

#### Phase 2: Shared frontend wrapper

- introduce a JS module around `invoke(...)`
- prepare React Query callers to use app commands instead of `client.records(...)`

#### Phase 3: Low-risk CRUD

- clients
- projects
- tasks

#### Phase 4: Timer and time entries

- preserve current timer semantics
- preserve tray integration

#### Phase 5: Reports

- replace current joined/view reads with Rust-shaped query results

#### Phase 6: Invoices

- preserve current invoice linkage behavior
- preserve uninvoiced time loading
- preserve in-place edit behavior

#### Phase 7: Remove TrailBase runtime

Only after the frontend no longer depends on TrailBase:

- remove sidecar spawn
- remove `trailbase` frontend dependency
- remove `traildepot/config.textproto`
- remove bundle `externalBin`
- remove spawn/execute permissions that existed only for the sidecar

## Data Preservation Rules

- Existing SQLite file path should remain stable where practical.
- Existing records must not be rewritten unless required for schema cleanup.
- The rewrite should prefer additive migrations over destructive transforms.
- Any dropped columns or tables must be verified as TrailBase-only or removed-feature-only before deletion.

## Error Handling

### Auth

- wrong password returns a simple invalid-password error
- uninitialized app routes to setup instead of erroring

### Data Access

- missing rows return explicit not-found errors
- invoice saves should remain atomic from the user’s perspective
- time-entry/invoice linkage updates must not leave partial detached state

### Migration

- if the existing DB cannot be opened, show a startup failure with the path and DB-open error
- if required auth tables are missing, create them automatically during bootstrap

## Testing Strategy

### Rust

Add focused tests for:

- password setup
- password verification
- session persistence rules
- invoice save/relink behavior
- uninvoiced time queries

### Frontend

Add tests at the wrapper/component level for:

- first-run auth routing
- login/logout transitions
- invoice editor loading/saving behavior

### Manual Verification

Required manual checks during migration:

1. existing DB opens without data loss
2. first-run setup works on a fresh DB
3. current DB with real data still logs in and loads clients/projects/time
4. timer start/stop still works
5. reports still match existing totals
6. invoices still save and reload correctly
7. logout returns to lock screen
8. relaunch while logged in reopens unlocked

## Risks

### Main Risk

The app currently relies on TrailBase for both auth and CRUD, so removing it touches nearly every screen.

### Mitigation

- keep the same SQLite file
- migrate one domain at a time
- remove the sidecar only after all screens are off it
- add tests before touching invoice and auth logic

## Decision Summary

- remove TrailBase
- keep login
- single-user local auth only
- first-run password setup inside the app
- remain unlocked until logout
- no password recovery for now
- preserve existing SQLite business data
- move to Rust-owned SQLite plus explicit Tauri commands
