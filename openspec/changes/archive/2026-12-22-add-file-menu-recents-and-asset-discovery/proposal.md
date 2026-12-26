## Why

Recent projects are currently shown only on the Welcome screen and cannot be cleared or reopened from the application File menu once a project window is active. Missing Audio Assets repair also requires invoking Tools manually, even when a saved editable project is opened with an authorized audio root.

## What Changes

- Add a live `File → Recent Projects` submenu in the shared application menu template (used on both macOS native menus and non-macOS dropdown menus) showing `No Recent Projects` (disabled) when empty, MRU project entries with disambiguated single-line labels when populated, a separator, and `Clear Recent`.
- Add `Operation::Clear` and `recents::clear` with persisted, locked cross-process merge and rollback-with-alert on write failure.
- Add `OpenRecentProject { path }`, `NoRecentProjects`, and `ClearRecentProjects` actions routed through `Welcome` (in-place replacement), `Workbench` (new project window), and app-level fallback handlers.
- Keep `File → Recent Projects` synchronized with `RecentProjects` global mutations across concurrent windows without interfering with `PlaybackChecks` in-place native menu updates.
- Add cancellable background missing-audio asset discovery on `Workbench` open when the project is saved, editable, and has an authorized `audio_root`, opening the `Locate Missing Audio Files` dialog pre-populated only when at least one reference is unresolved.

## Capabilities

### New Capabilities

- None.

### Modified Capabilities

- `desktop-workbench`: Adds requirements for the live `File → Recent Projects` submenu (including `Clear Recent` and concurrent-window sync) and automatic missing-audio asset discovery on project open.

## Impact

- `apps/blue-gpui/src/main.rs`
- `apps/blue-gpui/src/recents.rs` (and tests)
- `apps/blue-gpui/src/welcome.rs`, `apps/blue-gpui/src/welcome/view.rs` (and tests)
- `apps/blue-gpui/src/menus.rs` (and tests)
- `apps/blue-gpui/src/zoom.rs`
- `apps/blue-gpui/src/workbench.rs`
- `apps/blue-gpui/src/workbench/files.rs`
- `apps/blue-gpui/src/workbench/missing_audio.rs` (and tests)
- Existing test fixtures with `Some(audio_root)` and missing `source.wav`: `apps/blue-gpui/src/workbench/timeline/tests/structure_tests.rs`, `apps/blue-gpui/src/workbench/sound_object_editor/track_clip/tests.rs`
