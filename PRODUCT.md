# Timekeeper

<!-- impeccable:product-schema 1 -->

## Platform

web

The current interface is responsive React inside a Tauri desktop app, not an OS-native mobile interface. Desktop is the present target; iPad, iPhone and Android are intended future platforms. This platform value describes the interface language, not browser-only storage or a claim that mobile apps have shipped.

## Users

One professional per local workspace, tracking work for clients and billing for it. Kris uses invoices regularly; invoicing is core functionality, not optional cleanup.

## Product Purpose

A local-first time tracker covering clients, projects, tasks, time reports and invoices. Success means reliably capturing work and turning it into accurate reports and invoices without losing existing records.

## Positioning

The confirmed product approach combines a single-user local SQLite workspace with time capture and invoicing, plus optional cross-device sync. Market differentiation, pricing and competitive claims have not been established; do not invent them.

## Operating Context

- Work locally, including without a cloud connection. Keep simple local-password setup/unlock and remain signed in until explicit logout.
- Capture time with a running timer or manual entry, revisit historical dates, and edit or repeat entries.
- Manage clients, archived clients, projects and tasks; inspect date-scoped reports and export CSV.
- Create and update invoices, import time, manage statuses and currencies, apply percentage discounts, preserve notes, and print/save PDF.
- Keep timer status visible across destinations. Defer automatic sync checks during active timers and editing screens.

## Capabilities and Constraints

- Preserve the user's existing SQLite records. Trailbase runtime has been removed; the legacy database location is not evidence that it should be reintroduced. Avoid live-data migrations or demonstration records in the real database.
- AWS Cognito, Lambda Function URL and DynamoDB are the selected synchronization direction. Follow Tax's deployment patterns using separate Timekeeper resources. No API Gateway is planned for the first native-client service.
- Snapshot/revision/retry/conflict-backup foundations, the isolated Rust cloud service, native Cognito account flows, serialized HTTP coordination, macOS Keychain storage and Account & Sync UI are implemented and locally tested.
- Public deployment values are pinned at build time. Cloud tokens must not reach React or SQLite. Secure vault integration for iOS, Android and other desktop platforms remains unimplemented.
- As of the December 5, 2026 documentation refresh, AWS resources have not been deployed, and live Cognito and OS Keychain acceptance have not been tested. Do not present local tests as live-service validation.
- Invoice imports append/deduplicate rather than overwrite. Preserve the percentage-discount data model, escape printed dynamic content, and keep deliberately blank notes blank.
- Cloud conflict resolution is an explicit whole-workspace choice with a local backup before replacement, not silent record-level merging.

## Brand Commitments

The name is Timekeeper. Kris approved the December 4, 2026 interactive redesign and requested its implementation: restrained teal/navy, Public Sans, desktop sidebar, phone bottom navigation and a readable work ledger. Preserve that identity; documentation maintenance is not a new design round.

## Evidence on Hand

- The existing React interface and global stylesheet are the implementation evidence for the design record.
- The repository's December 4 verification reports record local native, cloud-protocol, frontend and responsive-browser checks. They do not establish a deployed cloud service or released mobile apps.
- Existing user records are real data to protect, not sample content for screenshots or tests. No fictional preview records, testimonials, pricing claims or simulated account/sync states belong in production.

## Product Principles

1. Preserve work first: protect historical time and invoice data before changing infrastructure or replacing a workspace.
2. Keep the single-user local workflow simple and usable without cloud access.
3. Treat time capture and invoicing as equally essential parts of the product.
4. Make account, sync, loading, empty and failure states truthful and actionable.
5. Preserve the approved interface while extending it consistently across screen sizes.

## Accessibility & Inclusion

Retain accessible labels, visible keyboard focus, meaningful status text and reduced-motion support. Responsive layouts must keep time and financial records readable on phone and tablet widths. No formal accessibility conformance certification has been established.
