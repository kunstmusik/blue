## Implementation

- [x] 1.1 Add `unified-library` feature and `unicode-normalization = "=0.1.24"` to `blue-host` and `blue-gpui`, update lockfiles and license inventories, and verify `pnpm rust:licenses`.
- [x] 1.2 Implement `rust/crates/blue-host/src/libraries/native/` (`schema.sql`, `schema.rs`, `payload.rs`, `state.rs`, `startup.rs`, `recovery.rs`, `repository.rs`, `exchange.rs`).
- [x] 1.3 Wire `Backend::Native`, `Client::open_native`, and `Client::recover_native` in `rust/crates/blue-host/src/libraries.rs`.
- [x] 1.4 Switch GPUI `libraries/worker.rs` and `libraries/exchange/host.rs` `Source::User` to native, add `Source::Native`, and remove those two sites from `scripts/check-desktop-dependencies.mjs`.
- [x] 1.5 Add native `blue-host` integration tests, a GPUI native-source test, and an Electron-to-Rust-to-Electron SQLite interop test.

## Delivery

- [x] 2.1 Checks — Run `node rust/toolchain.mjs portable test --manifest-path rust/Cargo.toml -p blue-host --features unified-library`, `pnpm rust:licenses`, `node scripts/check-desktop-dependencies.mjs`, `pnpm rust:ui:verify`, `pnpm rust:verify`, `pnpm rust:libraries:test`, `pnpm test:governance`, `pnpm spec:check`, and `git diff --check`.
- [x] 2.2 Licensing — Verify `rust/licenses/portable.json`, `rust/licenses/gpui.json`, and notice requirements for `unicode-normalization` and its transitive crates.
- [x] 2.3 Review — Review schema parity, cross-process locking, recovery rollback, raw XML preservation, export target safety, and cancellation handling; resolve findings and rerun affected tests.
- [x] 2.4 Evidence — Record verification results and remaining Milestone B scope in `openspec/specs/rust-development/evidence.md` and `openspec/specs/desktop-workbench/evidence.md`.
