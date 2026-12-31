## 1. Layout store and shared display recovery

- [x] 1.1 Promote `apps/blue-gpui/src/workbench/frames/bounds.rs` display/inset/bounds recovery helpers into a shared module reusable by top-level windows, floating dock frames, and session editor frames.
- [x] 1.2 Add the app-wide `window-layout.json` (`version: 1`) store using atomic writes, bounded reads, coalesced background writer, quit flush, monotonic revision tracking, per-entry validation, and malformed/unsupported-version fallback.
- [x] 1.3 Add one-time fallback from `workbench-project.json`'s `score_header_width` into `window-layout.json`'s `score.main` while keeping `score_header_width` deserializable in `workbench/preferences.rs`.

## 2. Top-level and session window bounds

- [x] 2.1 Restore and persist `main` window normal bounds and display state (`normal`, `maximized`, `fullscreen`) in `apps/blue-gpui/src/main.rs`, add `window_min_size`, and ignore minimized state.
- [x] 2.2 Restore and persist `settings` window bounds and display state in `apps/blue-gpui/src/settings.rs` while keeping `about.rs` non-persistent.
- [x] 2.3 Add session-only per-target bounds tracking for floating Effect Interface windows (`apps/blue-gpui/src/workbench/effects.rs`) and Track Instrument windows (`apps/blue-gpui/src/workbench/track_instrument.rs`), cleared on project close/replace, target removal, and reset.
- [x] 2.4 Verify macOS outer/client inset handling and disconnected-display recovery with unit and GPUI tests.

## 3. Persist existing splitters and accessibility parity

- [x] 3.1 Migrate `score.main` (`workbench/timeline/split.rs`, `workbench/score_panel.rs`) to read/commit through `window-layout.json`.
- [x] 3.2 Persist `orchestra.outer` (independent H and V sizes) and `udo.workspace.outer` through `window-layout.json` with display-only clamping.
- [x] 3.3 Persist `bsb.interface.properties` (adding keyboard resize while keeping double-click reset) and `piano-roll.field-editor` (adding `Role::Splitter`, `aria_label`, `aria_value`, focus, and keyboard resize).
- [x] 3.4 Replace `soundfont-viewer.tables`'s ephemeral `ResizablePanelGroup` with a controlled splitter persisting H and V sizes independently with keyboard and `Role::Splitter` parity.

## 4. Add PatternObject, LineObject, and ZakLineObject splitters

- [x] 4.1 Add interactive, accessible, keyboard-resizable, persisted splitters for `pattern-object.layers` and `pattern-object.score` in `apps/blue-gpui/src/workbench/pattern_editor.rs`.
- [x] 4.2 Add interactive, accessible, keyboard-resizable, persisted splitters for `line-object.lines` and `zak-line-object.lines` in `apps/blue-gpui/src/workbench/sound_object_editor/lines/view.rs`.
- [x] 4.3 Verify pointer drag commit, Escape/blur/deactivation/mouse-exit cancellation, display-only clamping, and clean project history for all 4 newly added splitters.

## 5. Unified Reset Windows and regression tests

- [x] 5.1 Extend `ResetLayout` (`Window → Reset Windows`) to clear `window-layout.json`, clear the active workbench profile, clear session editor bounds, advance revision counters against stale writes from inactive windows, and broadcast reset to all open workbench, Settings, and editor windows.
- [x] 5.2 Add focused unit and GPUI tests covering `window-layout.json` validation/fallback, window bounds/display-state restore, minimized-state exclusion, session editor bounds lifecycle, all 10 splitters, and multi-window `ResetLayout`.
- [x] 5.3 Confirm no regression in existing `workbench::preferences::`, `workbench::timeline::`, `workbench::orchestra::`, `workbench::opcodes::`, `workbench::bsb::`, `workbench::piano_roll::`, `workbench::soundfont_viewer::`, and `settings::` tests.

## Delivery

- [x] 6.1 Checks — Run `pnpm rust:ui:verify`, `pnpm rust:verify`, `pnpm spec:check`, and `git diff --check`.
- [x] 6.2 Visual — Compare matched Electron and GPUI screenshots of PatternObject, LineObject, ZakLineObject, Orchestra, UDO, BSB, Piano Roll, and SoundFont split panes plus restored window bounds in the dark theme at 100% zoom.
- [x] 6.3 Licensing — Confirm that no dependency, asset, XML schema, or C++ source changed.
- [x] 6.4 Review — Obtain an independent adversarial review covering gesture cancellation, multi-window reset races, display recovery, and backward compatibility; resolve findings and rerun affected tests.
- [x] 6.5 Evidence — Record verification results in `openspec/specs/desktop-workbench/evidence.md` and update `openspec/electron-parity.md`.
