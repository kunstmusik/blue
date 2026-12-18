# Portable Rust and host adapters

- Keep the data crate portable across native and `wasm32-unknown-unknown`. Hosts own filesystem access, clocks, identity seeds, external interpreters, engine processes and user permission. Bindings expose the same model operations.
- Add project graph migrations before deserializing. Put class-local compatibility in the loader shared by project, disk, library and BlueShare paths. Read `specs/116-xml-compatibility-contracts/` for evidence. Preserve fields even when their runtime is absent.
- For a compatibility gap, reproduce it on an original read-only input, isolate it in a focused fixture, and test a malformed or conflicting case. Check canonical reload, history-copy stability and unchanged source bytes. Check CSD separately for renderable projects. Document unsupported capabilities and first errors.
- Keep differential coverage on native Rust, Node WASM and Chromium. Use live TypeScript expectations. Keep examples in their licensed locations.
- From the repository root, start with `pnpm rust:check`, `pnpm rust:test`, `pnpm rust:parity --category midi` or `pnpm rust:wasm --category midi`. Substitute the relevant category. Run `pnpm rust:verify` for the complete portable and host checks. See `rust/README.md` for setup, offline audio and measurement commands.

- Use `pnpm rust:corpus` for the read-only example inventory. Distinguish accepted originals from diagnostic re-serialization. Require review for changed failures, retire resolved exceptions and keep regression fixtures in ordinary CI.
- Preserve the separate app build. Commit `rust/Cargo.lock`. Keep generated bindings, caches and local reports under `rust/target/`. Keep speed measurements separate from functional checks.
