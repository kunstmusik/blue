## 1. Library

- [x] 1.1 Copy the bundled examples to the user's folder with a record and safe recovery.
- [x] 1.2 Update the copy without replacing the user's changes.

## 2. Opening

- [x] 2.1 Choose an example in a system file selector that starts in the library.
- [x] 2.2 Open it as an ordinary project and remove the list dialog and draft path.

## 3. Package

- [x] 3.1 Bundle the `pieces` examples with their files and notices.

## Delivery

- [x] 4.1 Checks — Passed `node rust/toolchain.mjs portable fmt --all -- --check`, `node rust/toolchain.mjs portable clippy --all-targets -- -D warnings`, `node scripts/rust-licenses.mjs` (portable 148, gpui 904), `pnpm test:governance` (26/26 including `examples-bundle.sh` staging test), `pnpm rust:verify` (97/97 JS/WASM tests, 38/38 host CSD comparisons across native/Node WASM/Chromium WASM), `gpui fmt --all --check`, `gpui clippy --locked --all-targets -- -D warnings`, `gpui clippy --locked --all-targets --features zoom-probe -- -D warnings`, `gpui build --locked` (zero `rust-objcopy` warnings), and `git diff --check`. On `pnpm rust:ui:verify` (1,788 tests: 1,677 passed, 109 ignored, 2 failed): `controls::tests::permission::a_render_never_replaces_a_file_or_leaves_its_folder` passed immediately on rerun (1/1 in 0.18s); `controls::tests::permission::play_answers_from_the_ordinary_pass_when_the_score_is_refused` is the pre-existing unrelated failure from `fcefb9a14`.
- [x] 4.2 Visual — Compared prompt wording, button order, and flow against Electron `packages/blue-app/src/main/main.ts` (`3105-3120`) and `packages/blue-app/src/main/open-example-project-flow.ts` (`fff17d9bf`); project owner verified live on macOS on 2026-12-25 (first-use copy into `~/Library/Application Support/Blue/examples`, opening examples via system file selector, and `Blue` app naming); matched Electron/GPUI dark-theme screenshots of the Update Examples prompt were not separately captured.
- [x] 4.3 Licensing — Reused existing `sha2` in `blue-host` with zero new crates or `Cargo.lock` changes; bundled all 107 catalog entries (including 36 `pieces` projects) + `examples/THIRD_PARTY_NOTICES.md` (noting Gyre CC BY-NC 3.0 and Triune CC BY-NC-SA 3.0 noncommercial terms); staged `Examples-THIRD-PARTY-NOTICES.md` in `apps/blue-gpui/notices.sh`; updated `LICENSING.md`, `apps/blue-gpui/README.md`, and `scripts/rust-licenses.test.mjs`.
- [x] 4.4 Review — Completed 3-round independent adversarial review (`Gemini Neon (High)`, `8ee13e19-ebc0-4785-883c-e8fd0be4b4d2`): resolved all 9 Round 1 findings (async `example_locations` error delivery, `LIBRARY_LOCK` serialization and stale `PendingUpdate` re-read, regular-file `record_path` validation before mutation, `NotADirectory` handling in `all_manifest_files_match`, Windows NTFS reparse-point checks, `CARGO_MANIFEST_DIR` fallback guard, `EINTR` retry in `sha256_file_hex`, direct `syzygyr.blue` edit/Save/reopen/Revert and `SourceDirectory::Import` Save As tests, trailing-newline loop fix in `examples-bundle.sh`) and both Round 2 findings (cross-version V3 stale `PendingUpdate` guard in `apply_update`/`record_decline` and `AlreadyExists` reparse-point guard); Round 3 returned `NO ACTIONABLE FINDINGS`.
- [x] 4.5 Evidence — Updated `openspec/specs/desktop-workbench/evidence.md` and the `Open Example Project` row in `openspec/electron-parity.md`.
