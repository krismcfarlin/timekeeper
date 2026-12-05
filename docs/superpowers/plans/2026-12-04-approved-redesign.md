# Approved Timekeeper Redesign Implementation Plan

Goal: make the existing local time-to-invoice workflow safe, then integrate the approved responsive teal design. Keep invoices, all existing record relationships, local login and SQLite. AWS sync is a later phase, not part of this implementation.

Architecture: extract testable timer persistence, local calendar and invoice import/validation/print modules. Keep current Tauri command contracts and React Query. Mount the timer above route content so navigation cannot interrupt it. Introduce reusable accessible controls and the approved sidebar/mobile navigation without importing demo records.

## Safety
- [x] Add Node regression tests for paused restoration, legacy timer recovery, failed create/stop and stop retry.
- [x] Add invoice tests for preserved manual rows/rates, source-ID deduplication, validation, blank notes and HTML escaping.
- [x] Move timer state into a persistent controller and authenticated-layout provider; clear pending work only after successful saves.
- [x] Apply invoice validation in the editor and native save command; preserve edits after failures and prevent silent hydration overwrite.
- [x] Replace duplicate invoice print templates with one escaped renderer and remove hardcoded personal payment defaults. Existing saved invoice notes remain unchanged.
- [x] Use local calendar dates and Monday weeks; clamp month navigation.

## Approved Interface
- [x] Introduce Public Sans, teal/navy tokens, shared fields/buttons/error states, desktop sidebar and phone bottom navigation.
- [x] Integrate the time capture/week ledger and global running timer without changing command payloads.
- [x] Integrate searchable clients/projects, accessible inline forms and task management.
- [x] Integrate reports and invoice list/editor layouts, keeping export, statuses, printing, discounts, currencies and source entry links.
- [x] Keep local-password setup/unlock; improve startup errors and submission feedback rather than simulating cloud identity.

## Verification
- [x] Watch new regression tests fail, implement and rerun with `node --test`.
- [x] Run native Rust tests using temporary databases, never the user's working database.
- [x] Build the frontend and desktop binary/checks available on this Mac.
- [x] Crawl the actual React app using isolated synthetic Tauri fixtures at desktop, tablet and phone widths. Exercise failures as well as success, and inspect screenshots.
- [x] Review the final diff, preserve pre-existing fixes and report any native-runtime verification limits. Do not auto-commit or merge.

Native builds and isolated tests pass; real Tauri window interactions, VoiceOver, physical devices and native print/PDF pagination remain manual release checks. AWS implementation is not included.
