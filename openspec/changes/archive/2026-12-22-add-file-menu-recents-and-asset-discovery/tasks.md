## Implementation

- [x] 1.1 Add `Operation::Clear`, `recents::clear`, shared `path_label`, and `menu_labels` in `apps/blue-gpui/src/recents.rs` and reuse `path_label` in `apps/blue-gpui/src/welcome/view.rs`.
- [x] 1.2 Add `NoRecentProjects`, `ClearRecentProjects`, and `OpenRecentProject` actions in `apps/blue-gpui/src/main.rs` with `cx.defer` modal-guarded app-level fallbacks and route them in `welcome.rs` and `workbench.rs`.
- [x] 1.3 Add live `File → Recent Projects` submenu in `apps/blue-gpui/src/workbench/files.rs`, synchronize it via `menus.rs` (`SyncedRecents` raw `OsString` comparison) / `zoom.rs`, and support `no_json` availability via `item_disabled` and `can_open_recent` in `menus::row`.
- [x] 1.4 Implement cancellable background missing-audio discovery on `Workbench` open in `apps/blue-gpui/src/workbench.rs` and `apps/blue-gpui/src/workbench/missing_audio.rs`, and update affected test fixtures with `source.wav` / canonical `audio_root`.
- [x] 1.5 Add unit and GPUI integration tests for `Operation::Clear`, `menu_labels`, `File → Recent Projects` menu sync/open/clear/failure/concurrent windows, `menus::row` `item_disabled` states, global fallback modal guards, and automatic missing-audio discovery.

## Delivery

- [x] 2.1 Checks — Passed `node rust/toolchain.mjs portable fmt --all -- --check`, `node rust/toolchain.mjs portable clippy --workspace --all-targets --offline -- -D warnings`, `pnpm rust:ui:verify` (1,293 passed, 0 failed, 61 ignored), and `pnpm rust:verify` (92 `blue-data` unit tests, 97/97 Node WASM tests, 38 host CSD comparisons across Native Rust, Node WASM, and Chromium WASM).
- [x] 2.2 Licensing — Original Rust implementations remain within existing GPL-3.0-or-later scope with zero new dependencies or bundled assets.
- [x] 2.3 Review — Completed 3-round independent adversarial review loop (`54c8a14a-b38a-4749-b0d7-ee19b1bd5c6c`): fixed all 5 Round 1 findings (`main.rs` `cx.defer` modal/picker guards and error alerts, `SyncedRecents` raw `OsString` comparison, GPUI 0.3.0 `menu_actions` growth note, expanded tests, `Workbench::clear_recent_projects` `picking`/`project_has_modal` guards) and 1 Round 2 finding (`menus::item_disabled` helper with explicit assertions); Round 3 returned `NO ACTIONABLE FINDINGS`.
- [x] 2.4 Evidence — Recorded verification counts, Electron comparison, and GPUI 0.3.0 `menu_actions` limitation in `openspec/specs/desktop-workbench/evidence.md`.
- [x] 2.5 Visual — Compared GPUI `File → Recent Projects` menu structure and automatic `Locate Missing Audio Files` dialog against Electron `application-menu.ts` / `MissingAudioAssetsModal.tsx` (`2986ed5aa`) baseline captures (source and headless GPUI tests; live macOS screenshots of the new submenu and auto-opened modal remain a follow-up check).
