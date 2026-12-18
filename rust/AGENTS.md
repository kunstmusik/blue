# Portable Rust and host adapters

- Keep the data crate portable across native and `wasm32-unknown-unknown`. Hosts own filesystem access, clocks, identity seeds, external interpreters, engine processes and user permission. Bindings expose the same model operations.
- Add project graph migrations before deserializing. Put class-local compatibility in the loader shared by project, disk, library and BlueShare paths. Read `specs/116-xml-compatibility-contracts/` for evidence. Preserve fields even when their runtime is absent.
- For a compatibility gap, reproduce it on an original read-only input, isolate it in a focused fixture, and test a malformed or conflicting case. Check canonical reload, history-copy stability and unchanged source bytes. Check CSD separately for renderable projects. Document unsupported capabilities and first errors.
- Use [typed operations and history](../docs/modularization.md#rust-and-gpui-ownership). Check document, revision and stable keys before any writes. Preserve existing WASM wire shapes and test the JS wrapper when changing exports.
- Keep differential coverage on native Rust, Node WASM and Chromium. Use live TypeScript expectations. Keep examples in their licensed locations.
- From the repository root, start with `pnpm rust:check`, `pnpm rust:test`, `pnpm rust:parity --category midi` or `pnpm rust:wasm --category midi`. Substitute the relevant category. Run `pnpm rust:verify` for the complete portable and host checks. See `rust/README.md` for setup, offline audio and measurement commands.

- Use `pnpm rust:corpus` for the read-only example inventory. Distinguish accepted originals from diagnostic re-serialization. Every original and canonical copy must load and round-trip. Keep regression fixtures in ordinary CI.
- Review [per-project CSD differences](../openspec/specs/csd-generation/evidence.md#reviewing-a-generation-change) by path. A matching count can conceal a regression. Never refresh baselines as a side effect of a test.
- Run `pnpm rust:licenses portable` for dependency changes. Recheck the desktop graph when a shared crate changes. Follow the [license review](../LICENSING.md#rust-dependency-and-bundle-review).
- Preserve the separate app build. Commit `rust/Cargo.lock`. Keep generated bindings, caches and local reports under `rust/target/`. Keep speed measurements separate from functional checks.
