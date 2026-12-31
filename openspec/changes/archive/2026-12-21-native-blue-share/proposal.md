## Why

Milestone A moved Unified Library storage into native Rust (`blue-host` feature `unified-library`), leaving Blue Share and the temporary `Backend` / `Runtime` / `native` indirection as the last consumers of `rust/libraries/`, `apps/blue-gpui/library-bundle.sh`, Node.js, and `packages/blue-app`. Porting Blue Share to native Rust completes the decoupling of the desktop application from Node.js and `packages/blue-app`, and flattening the temporary `native` module and API naming leaves a single clean implementation.

## What Changes

- Add `ureq = { version = "=3.5.0", default-features = false, features = ["rustls"], optional = true }` to `blue-host` under the `unified-library` feature and add exact third-party license notices (`rust/licenses/blue-share.txt` and updated `rust/licenses/{portable,gpui}.json`).
- Implement native Rust Blue Share inside `rust/crates/blue-host/src/libraries/`:
  - `share_transport.rs`: strict host-only `CookieSession` (rejects `Domain=`, rejects `Secure` on HTTP, enforces `__Secure-`/`__Host-` rules, 4096-byte cookie cap, max 64 cookies, `Max-Age`/`Expires`, path-length-descending `Cookie` header), `ureq::Agent` with `max_redirects(0)`, `http_status_as_error(false)`, 30s timeout, 16 MiB body cap, loopback-only HTTP origin override (`http://127.0.0.1:<port>`), `Retry-After` integer parsing, and allowlisted remote error codes with fixed recovery messages.
  - `share.rs`: all 15 `ShareRequest` variants, category hierarchy validation, resource page/latest ordering validation, `blue_data::project::read_resource_xml` publish XML envelope validation (size, depth, elements, no DOCTYPE/ENTITY/XInclude), login/publish request validation, uncertain-write reconciliation fencing across `Close`/`Open`, `410 RESOURCE_REMOVED` handling, and `401` session expiry.
  - `repository.rs`: add `capture_publish_source` and `import_resource` helpers used directly by `share.rs`.
- Flatten temporary Milestone A indirection and naming:
  - Remove `libraries/transport.rs`, `libraries/transport/`, `libraries/wire.rs` (moving public domain types to `libraries/types.rs`).
  - Move `libraries/native/*` directly into `libraries/` and merge public exchange types into `libraries/exchange.rs`.
  - Strip `libraries/discovery.rs` down to `Profile::electron()` and `Profile::at()` only (remove `HELPER`, `Runtime`, `Runtime::discover()`, `BLUE_LIBRARY_HELPER`, `BLUE_LIBRARY_NODE`).
  - Simplify `Client` to `Client::open(&profile, cancelled)`, `Client::recover(&profile, cancelled, action)`, and `Client::set_loopback_share_origin(&mut self, origin)` with no `Backend`, `Runtime`, or `*_native` methods (gated on `unified-library`).
  - Collapse GPUI `Source` to `User` / `Disposable { profile, share_origin }` and `use_disposable(profile)` (plus `use_disposable_with_share_origin` for loopback HTTP tests).
- Delete `rust/libraries/` and `apps/blue-gpui/library-bundle.sh`, remove helper build/env hooks from `apps/blue-gpui/macos.sh`, `rust/dev.mjs`, `package.json`, and `.github/workflows/rust.yml`, tighten `scripts/check-desktop-dependencies.mjs` to zero desktop helper exceptions, and update README/AGENTS docs.
- Rewrite `rust/crates/blue-host/tests/libraries.rs` and `apps/blue-gpui/src/workbench/libraries/share/tests/flow.rs` to test against an in-process Rust loopback HTTP server instead of the deleted Node.js helper.

## Impact

- Affected crates and apps: `rust/crates/blue-host`, `apps/blue-gpui`, `rust/Cargo.lock`, `apps/blue-gpui/Cargo.lock`, `rust/licenses/{portable,gpui}.json`, `rust/licenses/blue-share.txt`, `apps/blue-gpui/notices.sh`.
- Deleted files/scripts: `rust/libraries/`, `apps/blue-gpui/library-bundle.sh`, `rust:libraries:build`.
- Desktop boundary: zero runtime or build-time dependency on Node.js, `packages/blue-app`, or `blue-libraries.cjs`.
