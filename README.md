# Timekeeper

A solo desktop time tracker built with React, Tauri, TrailBase, and SQLite.

## Current scope

Timekeeper currently keeps these core flows:
1. timer tracking
2. clients and projects
3. reports
4. invoices
5. simple local login/auth

Google Calendar import and backup helpers have been removed from the active product surface on this branch.

## Run locally

```bash
chmod +x dev.sh
./dev.sh
```

This starts the Tauri desktop app, the Vite frontend dev server, and the bundled TrailBase sidecar used for local auth and data access.

## Notes

- The frontend waits for the local TrailBase server on `http://localhost:47400`.
- `dev.sh` handles Vite port selection and launches `cargo tauri dev`.
- Legacy backend artifacts in the repository are not part of the current app architecture.
