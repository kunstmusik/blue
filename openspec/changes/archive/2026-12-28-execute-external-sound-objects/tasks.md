## 1. Permissions and model

- [x] 1.1 Add `ScriptKind::External`, `ScriptNeeds.external`, `script_source(ScriptKind::External)`, `external_commands()`, `Machine(EXTERNAL)` needs, `ClipHost.external`, and `test_external_score_object_with_host` in `blue-data`.

## 2. Host execution

- [x] 2.1 Implement `rust/crates/blue-host/src/external.rs` (`EXTERNAL_DISABLED`, `Options.external`/`external_timeout`/`project_dir`, `$infile`/`$outfile`, exclusive `0o600` temp files with RAII cleanup, macOS `PATH` augmentation, 1 MiB caps, timeout/cancel process-group teardown) and wire it into `generate`, `prepare_clips`, `blue_live`, and `test_external_score_object`.

## 3. Desktop UI and security

- [x] 3.1 Add `PermissionKind::External`, command-preview prompt with `Always Allow` unsaved-edit guard and TOCTOU check, `external_grant_fingerprint`, `Revocations` (`[u32; 4]`), Settings → Scripts, Project Properties `Withdraw`, Score Object Test (refusing uncommitted External drafts), Playback/Render/Clips/Blue Live/Audition/Inspection/`apply_machine_audio` revocation gating, and MCP unattended refusal + edit revocation.

## Delivery

- [x] 4.1 Checks — Passed `portable fmt`, `gpui fmt`, `gpui clippy` (`default` + `zoom-probe`), `gpui build --locked`, `node scripts/rust-licenses.mjs` (portable 148, gpui 904), `pnpm test:governance` (26/26), `pnpm rust:verify`, and `pnpm rust:ui:verify` (1,741 passed, 0 failed, 110 ignored).
- [x] 4.2 Visual — Compare matched GPUI screenshots of the External command permission prompt and Settings/Project Properties rows with existing GPUI prompts and settings at 100% zoom dark theme. See Phase 335 Permission surfaces in desktop-workbench evidence.
- [x] 4.3 Licensing — Confirmed no new dependency, `Cargo.toml`/`Cargo.lock` change, asset, or C++ source change (`rust-licenses.mjs`: portable 148, gpui 904 match).
- [x] 4.4 Review — Completed 2 rounds of independent adversarial security review (`Gemini Neon (High)`, `ea5b0aa5-ec92-4a26-b9fc-56d7828db6a7`, resolving 8 Round 1 and 2 Round 2 findings) plus Round 3 planning-model review (which caught and fixed `Player::stop()` cancellation on `apply_machine_audio` and verified `external_timeout` monotonicity) and fixed `REVOKED` notice preservation in `workbench.rs`.
- [x] 4.5 Evidence — Updated `openspec/specs/desktop-workbench/evidence.md`, `openspec/specs/host-execution/evidence.md`, `openspec/specs/csd-generation/evidence.md`, and `openspec/electron-parity.md`.
