## Context

Milestone A (`2026-12-21-native-unified-libraries`) replaced Unified Library storage with native Rust behind `Backend::Native` while keeping `Backend::Helper`, `Runtime`, and `rust/libraries/` for Blue Share and subprocess mock tests. This change ports Blue Share to native Rust, flattens the temporary `native` module and API naming into one clean implementation, and removes all desktop Node.js/`packages/blue-app` helper coupling.

## UI scope

No visible change. Existing GPUI Libraries, Blue Share, item editor, exchange, and recovery panels keep the same layout, controls, copy, and visual appearance.

## Goals / Non-Goals

- Match Electron's Blue Share API contract, strict host-only cookie semantics, redirect refusal, 16 MiB body cap, 30s timeout, allowlisted remote error codes, XML envelope validation, `410 RESOURCE_REMOVED` semantics, `401` expiry, and uncertain-write reconciliation fencing.
- Remove `rust/libraries/`, `apps/blue-gpui/library-bundle.sh`, `Runtime`, `Backend`, `libraries/native/`, `*_native` qualifiers, and all desktop `reviewedSites` entries in `scripts/check-desktop-dependencies.mjs`.
- Keep `blue-host --lib --no-default-features` compiling cleanly without `rusqlite`, `ureq`, or `midir`/`alsa`.
- Non-goal: persisting remembered Blue Share sessions to OS keychain (not present in the GPUI client today; sign-in remains in-memory for the `Client` lifetime).

## Architecture and Decisions

- **HTTP client:** `ureq = { version = "=3.5.0", default-features = false, features = ["rustls"], optional = true }` under `blue-host`'s `unified-library` feature. All transitive crates are cached offline and use permissive licenses already compatible with the workspace.
- **Strict cookie session:** Do not use `ureq`'s built-in cookie store. Implement `CookieSession` manually to match `rust/libraries/share-transport.ts` exactly (`Domain=` rejected, `Secure` rejected over HTTP, `__Secure-`/`__Host-` rules, 4096B cap, max 64 cookies, `Max-Age`/`Expires`, path-length-descending `Cookie` header, cookies updated only on `200..300`).
- **Redirect & TLS safety:** `ureq::Agent` configured with `max_redirects(0)`, `http_status_as_error(false)`, and `timeout_global(Some(timeout))`. Production origin is fixed to `https://blue.kunstmusik.com`. The loopback test helper (`set_loopback_share_origin`) strictly accepts only `http://127.0.0.1:<port>` with no path, query, or fragment.
- **Flattened module layout:**
  - `libraries.rs`: public re-exports, `Profile`, `Error`, and `#[cfg(feature = "unified-library")] Client` with direct methods (no `Backend` enum, no `Runtime`, no `*_native`).
  - `libraries/discovery.rs`: `Profile::electron()` and `Profile::at()` only (needed unconditionally by `code_repository.rs`).
  - `libraries/types.rs`: shared domain types (`LibraryType`, `Node`, `Snapshot`, `ItemPayload`, etc.) and integer validation.
  - `libraries/exchange.rs`: public exchange types + native migration/import/export implementation.
  - `libraries/share_transport.rs`: `CookieSession`, origin guard, `ureq` transport, response parser, error allowlist.
  - `libraries/share.rs`: public share types + native `ShareState` and all 15 `ShareRequest` handlers.
  - `libraries/{schema.sql,schema.rs,payload.rs,state.rs,startup.rs,recovery.rs,repository.rs}`: moved directly out of `libraries/native/`.
- **Error sanitization:** Remote error responses project only Electron's allowlisted error codes and fixed recovery messages; credentials, cookies, and arbitrary server strings are never echoed.

## Cross-platform considerations

- `ureq` with `rustls` and `webpki-roots` requires no platform OpenSSL/system TLS library and behaves identically on macOS, Linux, and Windows.
- Loopback HTTP tests use `std::net::TcpListener::bind("127.0.0.1:0")`, portable across all three platforms.

## Constitution and license review

- Original Rust implementation of Blue Share following Electron's public/in-repo behavioral contract within Blue's GPL-3.0-or-later scope.
- Adds `ureq = "=3.5.0"` and its transitive pure-Rust HTTP/TLS crates (`ureq-proto`, `utf8-zero`, `base64`, `percent-encoding`, `rustls`, `ring`, `rustls-webpki`, `rustls-pki-types`, `webpki-roots`, `log`, `zeroize`, `untrusted`, etc.), all under MIT / Apache-2.0 / ISC / CDLA-Permissive-2.0 licenses already cached and compatible with GPL-3.0-or-later.
- Records full texts/attributions in `rust/licenses/blue-share.txt` (staged via `apps/blue-gpui/notices.sh`) and updates `rust/licenses/{portable,gpui}.json` verified with `pnpm rust:licenses`.
- Removes `rust/libraries/` and all build/runtime dependencies from the desktop app on Node.js and `packages/blue-app`.
