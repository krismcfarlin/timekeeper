# Mobile Time Capture Implementation Plan

**Goal:** Keep ordinary iPhone time capture within one screen, with inline project/task creation and a separate entries view. Preserve desktop behavior and real records.

**Architecture:** Keep one shared time-entry form and its state. Responsive CSS switches between desktop ledger and phone capture/entries views. A small quick-create component uses existing native client commands; no database schema or cloud changes.

**Approved direction:** Compact phone date navigation, optional notes, project/task quick-add, timer/manual entry controls, and a button opening the selected day's entries. Allow scrolling for expanded forms, keyboard, errors, accessibility text and long lists rather than clipping controls.

**Execution:** Inline in the current workspace; no commits or delegated agents requested.

- [x] Extract the existing isolated browser fixture without behavior changes; add failing browser checks for phone capture, date navigation, entries/edit return, draft preservation, quick creation and retry.
- [x] Add quick-create project/task fields using existing client commands. Preserve drafts, select saved records, refresh relevant queries, prevent accidental time submission, and show recoverable errors.
- [x] Add responsive capture/entries modes, compact date control and expandable notes. Preserve the desktop ledger, active timer, existing entry restrictions and bottom navigation.
- [x] Run focused checks plus existing frontend tests, lint/build and responsive suite. Inspect fresh iPhone/iPad/desktop screenshots; open the mobile preview for Kris. Use fixture data only for testing.

## Verification

The focused browser test initially failed because the quick-add controls were absent. It now passes at 375x667, 390x844, 430x932, 834x1112 and 1440x1000. Phone default and running-timer states fit without document scrolling; expanded forms may scroll. Additional checks cover no-client setup, keyboard cancellation/focus return, collapsed-note persistence, accidental-submit protection and a short 320x480 viewport.

All 12 existing frontend unit tests, the 42-render responsive/interaction browser suite, ESLint, production build and git whitespace checks pass. Screenshots use isolated fixture records. Chromium emulation was used; physical iPhone/iPad, Safari and on-screen keyboard behavior were not tested. The build retains its existing stale Browserslist-data advisory.
