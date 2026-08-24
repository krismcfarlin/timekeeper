# Timekeeper

A solo desktop time tracker built with React, Tauri, and a local SQLite database.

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

This starts the Tauri desktop app and the Vite frontend dev server.

## Notes

- Existing business data is reused from the local app database at `~/Library/Application Support/io.timekeeper.app/traildepot/data/main.db`.
- `dev.sh` handles Vite port selection and launches `cargo tauri dev`.
- The desktop app now talks directly to Rust Tauri commands instead of a local HTTP backend.
