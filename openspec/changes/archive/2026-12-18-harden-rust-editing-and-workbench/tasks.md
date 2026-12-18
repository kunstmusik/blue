## 1. Implementation

- [x] 1.1 Portable owner in `rust/crates/blue-data` and WASM bindings. Type errors, hide restoration, unify strict decoding and test invalid requests and replay.
- [x] 1.2 Desktop persistence owner in `apps/blue-gpui/src`. Move recent publication off the UI thread and share staging without weakening project safeguards.
- [x] 1.3 Desktop rendering owner. Move menu and dock effects to state transitions, make focus and cleanup explicit, cache output and details, protect FFI and logs.
- [x] 1.4 Desktop integration owner. Unify command routing, use shared style and geometry helpers, consolidate repeated gesture and test setup, adopt normal Rust module paths and update references.
- [x] 1.5 Maintainer guidance owner. Record engineering conventions in root and scoped instructions and OpenSpec rules.

## Delivery

- [x] 2.1 Checks — Run `pnpm rust:verify`, `pnpm rust:ui:test`, locked desktop formatting, Clippy and build, workspace tests, lint and OpenSpec checks.
- [x] 2.2 Licensing — Verify notices and both inventories with `pnpm rust:licenses`.
- [x] 2.3 Review — Independently review the integrated change, resolve findings and rerun affected checks.
- [x] 2.4 Evidence — Record results and remaining limits in `openspec/specs/rust-development/evidence.md` and affected capability evidence.
