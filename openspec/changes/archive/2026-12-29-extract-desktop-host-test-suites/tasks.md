## 1. Preserve test ownership

- [x] 1.1 Extract the four desktop suites with unchanged test IDs, inputs, ignores and file dialog source guard.
- [x] 1.2 Extract the two native host suites. Compare all moved fixture targets and confirm existing filters remain applicable.

## Delivery

- [x] 2.1 Checks — Compare matching desktop and host `--list --format terse` and `--ignored --list --format terse` output before and after. Run `pnpm rust:ui:test --bin Blue -- project::session::tests:: workbench::files::examples::tests:: engine::server::tests:: file_dialog::tests::` and `node rust/toolchain.mjs portable test --locked -p blue-host --lib -- engine::unix::mixer::routing::tests:: engine::unix::clips::tests::`. Verify source guard coverage and run full applicable integration checks.
- [x] 2.2 Licensing — Verify unchanged sources, provenance, notices and dependencies.
- [x] 2.3 Review — Independently check filters, fixture paths, ignored tests and production isolation. Resolve findings and rerun affected checks.
- [x] 2.4 Evidence — Update `openspec/specs/rust-development/evidence.md` with discovery, focused checks and limitations.
