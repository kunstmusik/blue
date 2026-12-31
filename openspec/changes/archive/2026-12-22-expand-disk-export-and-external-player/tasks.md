## 1. Settings and planning

- [x] 1.1 Add `DiskOutput` to the Program Settings profile with validation, new-project seeding, old-profile loading and round-trip tests.
- [x] 1.2 Add the Disk Render file output, message, other and Render and Open controls with Reset, Cancel and Apply tests.
- [x] 1.3 Add the pure argument planner with tests for all container and sample pairs, flag order, advanced options, overrides and refusals.

## 2. Rendering and Open

- [x] 2.1 Stage, validate and publish every container through the existing cancellation and no-clobber path, with header tests for each container.
- [x] 2.2 Select the container by extension and setting in the picker, configured filename, Play and override paths, with Workbench tests.
- [x] 2.3 Launch the configured Render and Open command once after publication and report launch failures and nonzero exits.
- [x] 2.4 Add an opt-in engine test for every supported pair, advanced options and a complete override.

- [x] 2.5 Update the desktop user guide for formats, project options and the Render and Open command.

## Delivery

- [x] 3.1 Checks — Passed `node rust/toolchain.mjs portable fmt --all -- --check` through `pnpm rust:verify` with 38 host CSD comparisons on Native Rust, Node WASM and Chromium WASM, `pnpm rust:ui:verify` (1,329 passed, 0 failed, 62 ignored), `pnpm test:governance` (25 of 25), and nine opt-in real-engine render, Freeze and authoring tests. No TypeScript changed, so `pnpm test` and `pnpm lint` were not run.
- [x] 3.2 Licensing — Original Rust code inside the GPL-3.0-or-later scope with no new dependency, asset or C++ change. `pnpm rust:licenses` matched all 148 portable and 903 desktop declarations and `node scripts/check-desktop-dependencies.mjs` passed.
- [x] 3.3 Review — An independent Opus 5.6 reviewer found two moderate and five minor issues, then two minor gaps in those fixes. All were fixed and retested, and the third round reported no actionable findings.
- [x] 3.4 Evidence — Updated `openspec/specs/host-execution/evidence.md` and `openspec/specs/desktop-workbench/evidence.md` with results and limits, plus the parity inventory, roadmap and migration readiness.
- [x] 3.5 Visual — Compared matched screenshots of the running Electron Settings window and a headless GPUI capture at 800 px width, display scale 2 and 100% zoom. Corrected the select style and missing introduction and recorded the remaining differences in evidence.
