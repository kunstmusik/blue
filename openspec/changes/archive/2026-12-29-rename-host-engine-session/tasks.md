## 1. Session ownership

- [x] 1.1 Rename the shared worker, keep platform-specific child helpers private, update internal paths and preserve exported names and lifecycle.
- [x] 1.2 Update the scripted peer filter, named Windows checks and active references. Verify all paths after the move.

## Delivery

- [x] 2.1 Checks — Compare ordinary and ignored discovery after mapping the former prefix. Run `node rust/toolchain.mjs portable test --locked -p blue-host --lib engine::session::`, `node rust/toolchain.mjs portable test --locked -p blue-host --lib private_peer_failure_never_advances_or_retries_mutation -- --ignored --test-threads=1` with the local ZeroMQ library, `pnpm verify:release-workflows`, `node --test scripts/validate-release-workflows.test.mjs` and applicable integration checks. Distinguish cross-compilation from native Windows results.
- [x] 2.2 Licensing — Check unchanged FFI, citations, imports, manifests and distribution.
- [x] 2.3 Review — Independently review ownership, teardown, public paths and named test coverage. Resolve findings and rerun affected checks.
- [x] 2.4 Evidence — Update `openspec/specs/rust-development/evidence.md` with the discovery mapping, results and platform limitations.
