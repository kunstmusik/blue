## Context

The current GPUI Libraries panel, item editing, import/export, and recovery workflows invoke `blue_host::libraries::Client::open` / `recover`, which launch a Node.js subprocess running `rust/libraries/blue-libraries.cjs` built from `packages/blue-app/src/main/unified-library/`. `blue-host` already embeds bundled SQLite via `rusqlite = "=0.37.0"`, XML parsing via `roxmltree = "=0.21.3"`, hashing via `sha2 = "=0.11.3"`, and RNG via `getrandom = "=0.3.4"` for `code-repository` and `local-control`.

## UI scope

No visible change. This replaces the storage host implementation behind the existing GPUI Libraries, item editor, exchange, and recovery panels without changing controls, layout, copy, or visual appearance.

## Goals / Non-Goals

- Match Electron's SQLite schema (v1 and v2), pragmas, `.startup.sqlite`/`.lease.sqlite` locking, `blue-libraries-state.json` contract, FNV-1a payload hashes, NFKC search normalization, raw XML preservation, and legacy XML import/export rules so both apps can share the same disposable or user profile safely.
- Remove Node.js and `packages/blue-app` execution from GPUI's `Libraries` and `Exchange/Recovery` workers (`Source::User`).
- Keep `Backend::Helper` and `Source::Disposable { runtime, profile }` temporarily for Blue Share (`share/worker.rs`) and existing fake-helper error/timeout tests until Milestone B ports Blue Share.

## Architecture and Decisions

- **Feature gating:** New `unified-library` feature on `blue-host` (`["dep:getrandom", "dep:roxmltree", "dep:rusqlite", "dep:sha2", "dep:unicode-normalization"]`), enabled by `apps/blue-gpui/Cargo.toml`.
- **Backend enum inside `blue_host::libraries::Client`:** `Backend::Helper(HelperSession)` and `#[cfg(feature = "unified-library")] Backend::Native(Box<native::NativeClient>)`. Public `Client` methods dispatch cleanly to the active backend. Calling `share(...)` on a native client returns `Error::Configuration` until Milestone B.
- **Exact compatibility details:**
  - `stable_text_hash`: 32-bit FNV-1a (`0x811c9dc5`, prime `0x01000193`) formatted as 8 lowercase hex characters.
  - `raw_xml`: extracted verbatim using `roxmltree::Node::range()` byte slices so unsupported legacy items survive round-trips unchanged.
  - `classify_library_payload`: uses `blue_data::project::read_resource_xml` with `ResourceOrigin::Library`; canonical XML from `Resource::save_xml()` hashes identically to Electron.
  - Locks: `.lease.sqlite` requires `journal_mode = delete` and holds a shared read transaction (`BEGIN` + `SELECT rootpage FROM sqlite_schema LIMIT 1`) alive in `NativeClient` for its entire lifetime. `.startup.sqlite` serializes open/upgrade with `BEGIN IMMEDIATE` (5s retry / 25ms sleep on `SQLITE_BUSY`; fail-fast for replacement).
  - Recovery: `recover_fresh` and `recover_backup` acquire exclusive locks on both `.startup.sqlite` and `.lease.sqlite`, validate the failed destination and backup, preserve `.failed-<ms>-<uuid>` files with rollback on error, and downgrade `.lease.sqlite` back to shared read lock on success.

## Cross-platform considerations

- SQLite (`rusqlite` with `bundled`), `roxmltree`, `unicode-normalization`, `getrandom`, and `std::fs` work identically across macOS, Linux, and Windows.
- Case-insensitive comparable path checks on macOS/Windows match `rust/libraries/exchange.ts`.
- Export target file identity/link/SQLite-header checks avoid Unix-only failures on Windows and keep Unix symlink/nlink/dev+ino checks on Unix.

## Constitution and license review

- Reuses existing repository-approved crates: `rusqlite = "=0.37.0"` (MIT, bundled SQLite), `roxmltree = "=0.21.3"` (MIT OR Apache-2.0), `sha2 = "=0.11.3"` (MIT OR Apache-2.0), `getrandom = "=0.3.4"` (MIT OR Apache-2.0), and `blue-data` (GPL-3.0-or-later).
- Adds one new crate: `unicode-normalization = "=0.1.24"` (MIT OR Apache-2.0, already in the local Cargo cache) for exact Unicode NFKC parity with JavaScript `String.prototype.normalize('NFKC')`.
- No new runtime executables, Node.js requirements, TypeScript helpers, or production imports from `packages/blue-app`. Removes two existing `reviewedSites` exceptions from `scripts/check-desktop-dependencies.mjs`.
- Original Rust implementation following Electron's behavioral contract within Blue's GPL-3.0-or-later scope.
- Lockfile and license inventories (`rust/licenses/portable.json`, `rust/licenses/gpui.json`) will be updated and verified with `pnpm rust:licenses`.
