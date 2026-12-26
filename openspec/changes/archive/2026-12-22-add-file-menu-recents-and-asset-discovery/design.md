# Design: File Recent Projects submenu and automatic missing-audio discovery

## Electron UI reference

Baseline source: `packages/blue-app/src/main/application-menu.ts`, `packages/blue-app/src/main/main.ts`, and `packages/blue-app/src/renderer/components/workbench/panels/MissingAudioAssetsModal.tsx` at `2986ed5aa` (matched macOS dark 2× screenshots recorded in `openspec/specs/desktop-workbench/evidence.md:1099-1103` at 1200×768 / 100% and 900×650 / 120%).

- `buildFileMenuTemplate` places `Recent Projects` after `Render to Disk and Open` (before `Settings...` and `Quit` on non-macOS).
- When empty, `buildRecentProjectsMenuTemplate` returns a single disabled `No Recent Projects` item. When populated, entries appear in MRU order and open the selected project path.
- `buildAndSendProjectLoaded` calls `scanMissingAudioAssets` on project open and opens `MissingAudioAssetsModal` only when at least one referenced audio file is missing.
- Intended differences:
  - GPUI adds `Clear Recent` at the bottom of `File → Recent Projects` (after a separator) to clear persisted recents cleanly.
  - GPUI disambiguates colliding basenames in menu labels using parent path or full path while preserving single-line safe labels via `recents::path_label`.
  - GPUI restricts automatic missing-audio scanning to saved editable projects with an explicit `audio_root` grant, preserving the host filesystem authorization boundary.
  - Opening a recent project from `Welcome` replaces `Welcome` in place; opening from `Workbench` opens a new `Workbench` window.

## Constitution and license review

All changes are original Rust implementations within the existing GPL-3.0-or-later repository scope (`apps/blue-gpui`). No new runtime, build, or packaging dependencies, third-party code, or bundled assets are introduced. Automatic missing-audio discovery reads only through the existing `blue_host::unresolved_audio_paths` boundary with an explicit `audio_root`, and relinking routes through single-step undoable `ProjectHistory` edits.

## Technical design

### 1. Recents `Clear` operation and shared label formatting

- Move `path_label(name: &OsStr) -> SharedString` from `welcome/view.rs` to `pub(crate) fn path_label` in `recents.rs` and reuse it in both places.
- Add `pub(crate) fn menu_labels(paths: &[PathBuf]) -> Vec<SharedString>` in `recents.rs`:
  - Base label is `path.file_name().map(path_label).unwrap_or_else(|| path_label(path.as_os_str()))`.
  - Colliding base labels append ` — <parent>` via `path_label`.
  - If two colliding entries still produce identical parent labels (e.g. `dir/same.blue` vs `dir/./same.blue`), append ` — <full path>` instead.
- Add `Operation::Clear` to `recents::Operation`:
  - `Operation::path(&self) -> Option<&Path>` returns `None` for `Clear`.
  - `Operation::apply` clears `paths` and returns `false` if already empty.
  - On persistence failure in `RecentProjects::complete`, `Operation::Clear` rolls back to `self.confirmed` and invokes `on_error` (matching `Operation::Forget`).
  - Expose `pub(crate) fn clear(cx: &mut App, on_error: impl FnOnce(&mut App) + 'static)`.

### 2. Live `File → Recent Projects` submenu and actions

- Register `NoRecentProjects` and `ClearRecentProjects` unit actions and payload action:
  `#[derive(Clone, Debug, PartialEq, gpui::Action)] #[action(namespace = blue, no_json)] pub(crate) struct OpenRecentProject { pub(crate) path: PathBuf; }`
- Register app-level fallback handlers in `main.rs` (`OpenRecentProject` validates and opens a new editable workbench only if loading succeeds; `ClearRecentProjects` clears recents).
- Handle `OpenRecentProject` and `ClearRecentProjects` in `Welcome` (in-place replacement, guarded by `!picking && owns_window && !has_active_dialog`) and `Workbench` (new window, same guards; error alerts on stale/invalid path or failed clear).
- `files::menu(recents: &[PathBuf]) -> Menu` inserts `MenuItem::submenu(recent_projects_menu(recents))` and a separator after `Render to Disk and Open`.
- `menus.rs` adds `SyncedRecents(Option<Vec<OsString>>)` (comparing raw `OsString` spellings rather than component-normalizing `Path::eq`), `application_for(cx)`, `install(cx)` (observing `RecentProjects` once), and `sync_recents(cx)` (only calling `cx.set_menus` when the raw list actually changes). `zoom::install` calls `menus::install(cx)`.
  - Known GPUI 0.3.0 limitation: `gpui_platform_macos::set_menus` appends to its private `menu_actions` Vec without clearing it. `sync_recents` deduplicates updates so menus only rebuild when recents actually change, while `PlaybackChecks` continues to update in-place via `macos.rs`.
- `menus::row` captures `can_open_recent = window.is_action_available(&OpenRecentProject { path: PathBuf::new() }, cx)` alongside `(target, actions)` because `available_actions` omits `no_json` actions, and reads live `recents::paths(cx)` when opening the dropdown.

### 3. Automatic missing-audio asset discovery on project open

- Add `missing_audio_discovery: Option<Arc<AtomicBool>>` and `cancel_missing_audio_discovery(&mut self)` on `Workbench`.
- Cancel discovery on root release, `Drop for Workbench`, `revert_project`, and manual `show_missing_audio`.
- Refactor `missing_audio.rs` with `missing_audio_scope` and `open_missing_audio_dialog(scope, initial, paths, window, cx)`.
- Trigger `discover_missing_audio` from `Workbench::new`'s post-root `cx.defer_in(window, ...)`:
  - Returns immediately if not owned, picking, has an active/project modal, not saved editable project with `audio_root`, or `repairable_audio_paths().is_empty()`.
  - Scans via `blue_host::unresolved_audio_paths` on the background executor.
  - On completion, clears `missing_audio_discovery` if `Arc::ptr_eq`, rechecks `scope.current(window, cx)` and modal/picking guards, and opens the dialog pre-populated (with a fresh dialog-owned cancellation token) only when `Ok(rows)` is non-empty.
