## Context

Electron centralizes window bounds, workbench layout, and split-pane locations in `packages/blue-app/src/shared/window-layout-settings.ts`, `packages/blue-app/src/main/window-layout-store.ts`, and `packages/blue-app/src/main/window-state-manager.ts`, with renderer splitters driven by `packages/blue-app/src/renderer/components/workbench/panels/orchestra/SplitPane.tsx` and a global `WINDOW_LAYOUT_RESET_CHANNEL` broadcast for `Window → Reset Windows`.

In Rust GPUI (`apps/blue-gpui/src/`):

- Workbench dock trees, dock extents, floating dock frames, and `score_header_width` (`score.main`) persist in profile-scoped `workbench-{project,preview,source}.json` files via `workbench/preferences.rs` and `workbench/preferences/storage.rs`.
- `workbench/frames/bounds.rs` already implements multi-display recovery (display UUID, overlap/distance scoring, primary fallback), macOS outer/client inset conversion, and a `160×160` minimum client floor for floating dock frames.
- `main.rs` and `settings.rs` open hardcoded centered windows (`1200×800` with no `window_min_size`, and `800×600` with `window_min_size: 440×320`).
- `effects.rs` and `track_instrument.rs` do not track session-only editor bounds.
- Five internal splitters exist without persistence (`orchestra.outer`, `udo.workspace.outer`, `bsb.interface.properties`, `piano-roll.field-editor`, `soundfont-viewer.tables`), and four Electron splits are static non-resizable layouts (`pattern-object.layers`, `pattern-object.score`, `line-object.lines`, `zak-line-object.lines`).

## Decisions

### 1. App-wide `window-layout.json` store (`version: 1`)

Store window bounds and split locations in a single app-owned file (`window-layout.json`) inside `crate::zoom::preferences::config_dir()`, alongside `workbench-{project,preview,source}.json`:

- Reuse the same durability guarantees as `workbench/preferences/storage.rs`: atomic writes via `atomic_file`, bounded regular-file reads (`MAX_FILE_BYTES`), coalesced background writer thread, quit flush, and a monotonic revision counter so passive redraws or resize notifications from inactive windows cannot reverse an explicit `ResetLayout`.
- Top-level envelope uses `version: 1` and `#[serde(deny_unknown_fields)]`:
  - `legacy_score_consumed`: migration marker that prevents an old project profile from repopulating the Score split after reset.
  - `windows`: optional entries for `main` and `settings`, each `{ bounds: [f32; 4], inset: [f32; 2], display: Option<String>, display_state: "normal" | "maximized" | "fullscreen" }`.
    - Minimized state is never persisted.
    - While maximized or fullscreen, preserve the last known windowed `bounds` as normal bounds.
  - `splits`: typed fields for all 10 canonical Electron `SplitId`s:
    - Single-axis (`Option<f32>`, logical pixels, validated `1.0..=65536.`): `score.main`, `udo.workspace.outer`, `bsb.interface.properties`, `piano-roll.field-editor`, `pattern-object.layers`, `pattern-object.score`, `line-object.lines`, `zak-line-object.lines`.
    - Dual-axis (`{ horizontal: Option<f32>, vertical: Option<f32> }`, each validated `1.0..=65536.`): `orchestra.outer` (wide horizontal / stacked vertical below 420 px) and `soundfont-viewer.tables` (wide horizontal at/above 640 px / narrow vertical). Keeping both axes separate prevents narrow-viewport adjustments from overwriting wide-viewport widths.
- Validation and backward compatibility:
  - Malformed JSON or an unsupported `version` is rejected atomically and falls back to defaults without blocking startup or workbench layout loading.
  - Following Electron's `mergeWindowLayoutSettings`, individual invalid entries are dropped while valid sibling window/split entries survive (validate finite numbers, size bounds `1.0..=65536.`, insets `-1.0..=512.`, `display.len() <= 128`, and valid `display_state`).
  - On first load when `window-layout.json` has no `score.main` entry, fall back once to `score_header_width` from `workbench-project.json` if present. Keep `score_header_width` deserializable in `workbench/preferences.rs` so existing profile files remain valid.

### 2. Shared display recovery and window sizing

Promote `apps/blue-gpui/src/workbench/frames/bounds.rs` helpers (`Geometry`, `restore`, display UUID / overlap / distance / primary fallback, macOS outer/client inset handling, minimum client clamping) into a shared module reused by `main`, `settings`, floating dock frames, and session editor windows:

- **`main` (`apps/blue-gpui/src/main.rs`)**: Restore `windows.main` (default `1200×800` centered) with `window_min_size: Some(size(px(480.), px(360.)))` (confirm narrow resize tests remain valid under `simulate_resize`). Observe resize, move, maximize/fullscreen transitions, and close to save normal bounds and display state. Note: Welcome, Project, and Source windows share the `main` window identity, matching Electron.
- **`settings` (`apps/blue-gpui/src/settings.rs`)**: Restore `windows.settings` (default `800×600` centered on active display, `window_min_size: 440×320`, `is_minimizable: false`). Observe resize, move, and close to save bounds and display state.
- **`about` (`apps/blue-gpui/src/about.rs`)**: Unchanged (zoom-scaled `520×460` clamped to display work area, `is_resizable: false`, non-persistent).
- **`effect-interface` (`apps/blue-gpui/src/workbench/effects.rs`) and `track-instrument` (`apps/blue-gpui/src/workbench/track_instrument.rs`)**: Maintain a session-only in-memory bounds map keyed by `(workbench/project identity, target_id)`. Restore on reopen within the session (clamped to a visible display work area); clear entries on project close/replace, target removal, and `ResetLayout`. Never write these bounds to disk.
- Effect Definition editing remains an in-window UI in GPUI (not a separate OS window).

### 3. Interactive splitters, defaults, keyboard/a11y parity, and display-only clamping

All 10 Electron `SplitId`s map to interactive dividers with consistent defaults and constraints:

| SplitId                    | Orientation / Breakpoint | Controlled Pane           | Divider | Default (logical px)  | Min First / Min Second               | Parity Additions                                                                                                                 |
| -------------------------- | ------------------------ | ------------------------- | ------- | --------------------- | ------------------------------------ | -------------------------------------------------------------------------------------------------------------------------------- |
| `score.main`               | Horizontal               | First (layer headers)     | 6 px    | 206 (`206 + 6 = 212`) | 80 / 200                             | Move persistence source to `window-layout.json` with one-time `score_header_width` fallback                                      |
| `orchestra.outer`          | H / V (< 420 px)         | First (arrangement)       | 12 px   | H: 300, V: 145        | Existing limits preserved            | Persist H and V independently                                                                                                    |
| `udo.workspace.outer`      | Vertical                 | First (UDO table)         | 12 px   | 200                   | 120 (single) / 156 (multi) / 192 def | Persist height                                                                                                                   |
| `bsb.interface.properties` | Horizontal               | Second (properties sheet) | 12 px   | 250                   | 200 canvas / 180 sheet               | Persist width; add focus + keyboard (`left`/`right`/`shift`/`home`/`end`); keep double-click reset (commits default)             |
| `piano-roll.field-editor`  | Vertical                 | Second (field lane)       | 12 px   | 40                    | min grid / 40 lane                   | Persist height; add `Role::Splitter`, `aria_label`, `aria_value`, focus + keyboard (`up`/`down`/`shift`/`home`/`end`)            |
| `soundfont-viewer.tables`  | H / V (≥ 640 px)         | First (instruments)       | 6 px    | 200                   | 140 / 140                            | Replace ephemeral `ResizablePanelGroup` with controlled splitter; persist H and V independently; add keyboard + `Role::Splitter` |
| `pattern-object.layers`    | Vertical                 | First (grid area)         | 6–12 px | 200                   | 60 / 50                              | Add interactive splitter + persistence (`PatternObjectEditor.tsx:371`)                                                           |
| `pattern-object.score`     | Horizontal               | First (row labels)        | 6–12 px | 200                   | 80 / 100                             | Add interactive splitter + persistence (`PatternObjectEditor.tsx:383`)                                                           |
| `line-object.lines`        | Horizontal               | First (lines table)       | 6–12 px | 200                   | 220 / 200                            | Add interactive splitter + persistence (`LineObjectEditor.tsx:99`)                                                               |
| `zak-line-object.lines`    | Horizontal               | First (zak table)         | 6–12 px | 200                   | 240 / 200                            | Add interactive splitter + persistence (`ZakLineObjectEditor.tsx:114`)                                                           |

Gesture, lifecycle, and ownership invariants (per `docs/modularization.md`):

- Each divider press captures one `(host, rem, bounds)` frame and baseline size, cancelling any competing gesture in the owning view.
- Pointer movement previews transiently without writing to disk or project history.
- Only pointer release (when changed), committed keyboard steps (`arrow`, `shift+arrow`, `home`, `end`), or explicit double-click reset commit and trigger persistence.
- Escape, focus blur, window deactivation, mouse exit, app zoom, or host/geometry change cancel an active drag back to the baseline without persisting.
- Window narrowing clamps only the displayed extent; committed logical sizes are never overwritten by transient layout clamping.
- Share a small explicit divider/resize helper only where it reduces duplication without obscuring view-local competing-gesture cancellation.

### 4. Unified `ResetLayout` (`Window → Reset Windows`)

Extend `ResetLayout` so it behaves like Electron's Reset Windows across the whole app:

- Clear `window-layout.json` (`windows` and `splits` reset to empty/default) and clear the active workbench profile (`workbench-{project,preview,source}.json`), advancing revision counters so inactive windows cannot re-publish stale state.
- Clear all session-only `effect-interface` and `track-instrument` bounds.
- Notify all open workbench views, the Settings window, and open editor windows to reset live splitters to defaults and restore default window bounds/display state (exiting fullscreen/maximized if needed):
  - `main`: `1200×800` centered on next open
  - `settings`: `800×600` centered on next open
  - `effect-interface`: content-fitted initial size
  - `track-instrument`: zoom-scaled `1000×760` display-clamped
- Never dirty project history or discard unsaved drafts.

## Electron UI reference

- Source: `packages/blue-app/src/shared/window-layout-settings.ts`, `packages/blue-app/src/main/window-state-manager.ts`, `packages/blue-app/src/renderer/components/workbench/panels/orchestra/SplitPane.tsx`, `packages/blue-app/src/renderer/components/workbench/panels/score-object/editors/{PatternObjectEditor.tsx,LineObjectEditor.tsx,ZakLineObjectEditor.tsx}`
- Revision: `5ff553b2d` plus the window persistence change
- Capture baseline: Paired Electron and GPUI screenshots at `1200×768` client size, 2× display scale and 100% zoom in the dark theme covering the PatternObject dual split, LineObject/ZakLineObject splits, Orchestra/UDO/BSB/PianoRoll/SoundFont splits, and restored window bounds after restart. Reset Windows is covered by simulated tests. GPUI can resize existing native windows but lacks a portable live reposition operation. Reset clears the saved origin for the next open and leaves live placement to the OS. A peer modal or pending edit can defer the entire reset.

## Testing

- Unit tests for `window-layout.json`: serialization round-trip, atomic replacement, bounded reads, malformed/unsupported-version fallback, per-entry validation keeping valid siblings, one-time `score_header_width` fallback, and revision guards against stale writes.
- Shared bounds recovery unit tests: multi-display UUID match, overlap/distance fallback, primary fallback, macOS inset preservation, invalid inset clamping, and minimized-state exclusion.
- GPUI integration tests:
  - Main and Settings bounds/display-state restore across restarts and disconnected-display recovery.
  - Session-only Effect Interface and Track Instrument bounds restore on reopen and clear on project close/replace, target removal, and `ResetLayout`.
  - All 10 split panes: pointer commit, Escape/blur/exit cancel without disk writes, keyboard resize and `Role::Splitter`/`aria_label` attributes, display-only clamping when narrowed, independent H/V persistence on responsive splits, and restart restore.
  - Multi-window `ResetLayout`: resets open main/settings/editor windows, all live splitters, session bounds, and persisted files without dirtying project history or losing unsaved drafts.

## Constitution and license review

- Principles I and IV: Pure desktop UI layout and app-owned preference persistence. Never mutates `.blue` project XML, project history, audio rendering, or script execution.
- Principle VI: Original Rust code within existing repository license scopes; no new crates, bundled assets, or C++ sources.
