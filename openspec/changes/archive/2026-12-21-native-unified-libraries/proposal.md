## Why

GPUI's Unified Libraries pane, legacy Java XML import/export, and recovery flows currently shell out to Node.js and an `esbuild`-bundled helper (`blue-libraries.cjs`) that imports production code from `packages/blue-app/src/main/unified-library/`. Moving Unified Library storage into native Rust inside `blue-host` removes that Node.js and Electron-package dependency for library browsing, editing, migration, import/export, and recovery while preserving exact on-disk SQLite compatibility with Electron.

## What Changes

- Add an optional `unified-library` feature to `blue-host` (enabled by `blue-gpui`) powered by `rusqlite`, `roxmltree`, `sha2`, `getrandom`, `unicode-normalization = "=0.1.24"`, and `blue-data`.
- Implement native Rust modules under `rust/crates/blue-host/src/libraries/native/` covering:
  - Schema v1/v2 creation, pragma configuration, version checks, and Machine metadata migration (`schema.sql`, `schema.rs`).
  - FNV-1a payload hashing, raw XML slicing via `roxmltree`, `blue-data` resource classification, NFKC search normalization, display-name validation, UUID v4 generation, and ISO-8601 UTC timestamps (`payload.rs`).
  - Atomic `blue-libraries-state.json` persistence and interrupted-attempt handling (`state.rs`).
  - Cross-process `.startup.sqlite` / `.lease.sqlite` coordination, file preservation/rollback, backup verification/creation, and fresh/backup recovery (`startup.rs`, `recovery.rs`).
  - Full transactional repository CRUD, search with breadcrumbs, paging, optimistic concurrency checks, subtree operations, and startup reconciliation (`repository.rs`).
  - Legacy Java XML envelope validation/parsing for all four library formats, automatic one-time `~/.blue` migration, and two-phase manual import/export with revision and target guards (`exchange.rs`).
- Add `Client::open_native` and `Client::recover_native` on `blue_host::libraries::Client` with an internal `Backend` enum so existing `Backend::Helper` remains intact only for Blue Share and fake-helper tests (Milestone B will remove Blue Share's helper dependency and `rust/libraries/`).
- Switch GPUI's `Libraries` and `Exchange/Recovery` workers (`Source::User`) to the native backend without `Runtime::discover()` or Node.js, and remove those two entries from `reviewedSites` in `scripts/check-desktop-dependencies.mjs`.
- Add native integration tests, a GPUI native-source test, and cross-app SQLite interoperability verification between Electron and native Rust.

## Impact

- Affected crates and apps: `rust/crates/blue-host`, `apps/blue-gpui`, `rust/Cargo.lock`, `apps/blue-gpui/Cargo.lock`, `rust/licenses/{portable,gpui}.json`, `scripts/check-desktop-dependencies.mjs`.
- On-disk compatibility: exact same `blue_libraries.sqlite`, `.lease.sqlite`, `.startup.sqlite`, and `blue-libraries-state.json` format as Electron.
- Non-goals (deferred to Milestone B): native Rust Blue Share HTTP client and removal of `rust/libraries/` / `blue-libraries.cjs` / `Runtime::discover()`.
