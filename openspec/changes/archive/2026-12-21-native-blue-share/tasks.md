## Implementation

- [x] 1.1 Add `ureq = "=3.5.0"` (`default-features = false`, `features = ["rustls"]`) to `blue-host`'s `unified-library` feature, verify offline cargo checks, update `rust/licenses/{portable,gpui}.json`, add `rust/licenses/blue-share.txt`, and wire it in `apps/blue-gpui/notices.sh`.
- [x] 1.2 Flatten `rust/crates/blue-host/src/libraries/`: remove `transport.rs`, `transport/`, `wire.rs`, `Runtime`, `Backend`, and `*_native`; move `libraries/native/*` up to `libraries/`; add `capture_publish_source` and `import_resource` to `repository.rs`; strip `discovery.rs` to `Profile::electron()`/`Profile::at()`.
- [x] 1.3 Implement `share_transport.rs` and `share.rs` with full Electron Blue Share parity (15 `ShareRequest` variants, strict `CookieSession`, no redirects, loopback-only origin override, XML envelope validation, allowlisted errors, reconciliation fencing, `410` removal, `401` expiry).
- [x] 1.4 Update GPUI `libraries/worker.rs`, `libraries.rs`, `exchange/host.rs`, `share/worker.rs`, and all affected GPUI tests; rewrite `libraries/share/tests/flow.rs` as a non-ignored loopback HTTP `#[gpui::test]`.
- [x] 1.5 Delete `rust/libraries/` and `apps/blue-gpui/library-bundle.sh`; clean `apps/blue-gpui/macos.sh`, `rust/dev.mjs`, `package.json`, `.github/workflows/rust.yml`, `scripts/check-desktop-dependencies.{mjs,test.mjs}`, and README/AGENTS docs.
- [x] 1.6 Rewrite `rust/crates/blue-host/tests/libraries.rs` with comprehensive Unified Library and Blue Share loopback HTTP tests (dropping obsolete subprocess mock tests).

## Delivery

- [x] 2.1 Checks — Run `portable fmt --check`, `portable clippy --workspace --all-targets --features blue-host/code-repository,blue-host/local-control,blue-host/unified-library -- -D warnings`, `portable check -p blue-host --lib --no-default-features --locked`, `pnpm rust:libraries:test`, `pnpm rust:licenses`, `node scripts/check-desktop-dependencies.mjs`, `node --test scripts/check-desktop-dependencies.test.mjs`, `pnpm rust:ui:verify`, `pnpm rust:verify`, `pnpm test:governance`, `pnpm spec:check`, `node scripts/check-electron-parity.mjs`, and `git diff --check`.
- [x] 2.2 Licensing — Verify `rust/licenses/{portable,gpui}.json` and `rust/licenses/blue-share.txt` contain exact cached license texts for `ureq` and its transitive TLS/HTTP crates.
- [x] 2.3 Review — Audit cookie rules, redirect refusal, error sanitization, reconciliation fencing, zero leftover `native`/`Backend`/`Runtime` symbols, and clean removal of `rust/libraries/`.
- [x] 2.4 Evidence — Update `openspec/specs/rust-development/evidence.md`, `openspec/specs/desktop-workbench/evidence.md`, and `openspec/electron-parity.md`.
