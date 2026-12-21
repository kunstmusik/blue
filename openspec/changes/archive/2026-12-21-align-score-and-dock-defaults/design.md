## Context

See `proposal.md` — Why. Phase 156 (`openspec/specs/desktop-workbench/evidence.md#phase-156-project-menus-and-shortcuts`) captured `rust/fixtures/scheduled-piano-roll.blue` in Electron and GPUI and left differences in layer header depth, collapsed rail labels, and fresh dock defaults open for Phase 162.

## Electron UI reference

- **Source paths (`packages/blue-app/` at Git revision `324ccf1d8`):**
  - `packages/blue-app/src/shared/workbench-menu.ts` (`openAtStartup`, `auxiliaryRailLabel`)
  - `packages/blue-app/src/renderer/components/workbench/auxiliary-layout-model.ts` (`createDefaultSeededInstance`)
  - `packages/blue-app/src/renderer/components/workbench/AuxiliaryRail.tsx`
  - `packages/blue-app/src/renderer/components/workbench/panels/ScorePanel.tsx`
  - `packages/blue-app/src/renderer/components/workbench/panels/score/types.ts`
- **Capture conditions:** `rust/fixtures/scheduled-piano-roll.blue`, dark macOS, display scale 2, fresh disposable profile, three matched viewports: `1200×768 / 100%`, `900×650 / 120%`, and `1200×768 / 150%`.
- **Observed Electron controls and dimensions:**
  - Center tabs: `Score` (active) and `Project Properties`. No right dock/rail.
  - Bottom dock collapsed; bottom rail shows `[Restore]` (`28×28`), `Mixer` (`116×27`), and `Output` (`116×27`) in that order even when `mixer.enabled = false`. `Score Object Editor` is not shown on fresh startup.
  - Score sub-toolbar: `Score | Single Line | Multi Line | Root v ... Snap: Beat v | Ruler | Gear`.
  - Left header column width `200 px` + `12 px` gutter (timeline starts at `x = 212`). Four stacked header rows (`Use Tempo >`, `Time Signature`, `Markers`, `Manage` / Beat Ruler) total `81 px`.
  - No group banner above `Piano` for single root PolyObject `<name>Score</name>`: `Piano` row (`height = 22 px`, `heightIndex="0"`) sits directly below `Manage` / Beat Ruler.
  - Beat spacing: `100 px/beat` at 100%, `120 px/beat` at 120%, `150 px/beat` at 150%.
  - Transport: single row at `1200×768 / 100%` (`height ≈ 67 px`, centered `PLAYHEAD` & `SELECTION` cards, left transport buttons, right `All Notes Off`); two-row wrapped layout at `900×650 / 120%` and `1200×768 / 150%` (`height ≈ 113 px`).
  - Collapsed rail labels (`auxiliaryRailLabel`): `Properties`, `Score Editor`, `SoundObjects`, `Audio Player`, `Files`, `JS Console`, `Mixer`, `Output`, `Scratch Pad`, `Libraries`, `SoundFont Viewer`, `Markers`, `Undo History`, `MIDI Input`, `Virtual Keyboard`, `Python Console`, `Clojure REPL`.
- **Intentional and observed differences retained:**
  - GPUI keeps its existing auto-open `Score Object Editor` when a `GenericScore` is auto-selected on open (preserving the 300%-zoom dock budget on non-mixer `GenericScore` sessions without adding an extra `Mixer` rail there; `Window → Mixer` / `Shift+F5` remain reachable).
  - On `scheduled-piano-roll.blue` (no auto-selected `GenericScore`), `PanelKey::ScoreEditor` remains in the collapsed Kit bottom dock header bar (`[collapse] Score Object Editor`) stacked above `[Mixer] [Output]`, and its title baseline clips slightly along the bottom edge at `150%` zoom (pre-existing Kit collapsed-dock chrome, disclosed here as out of scope for Phase 162).
  - GPUI keeps compact horizontal abbreviations on 40 px narrow vertical side rails rather than 90°-rotated vertical text.
  - GPUI uses native macOS menus and omits Electron's transient `"Loaded: ..."` toast.

## Verification of saved layouts

The migration checks capture a closed bottom region and restore a separate workbench from its v1 envelope. The visible comparison uses fresh layouts. This keeps preference compatibility separate from the change to fresh defaults.

## Goals / Non-Goals

- Match Electron's fresh editable-project Score header depth (no redundant banner for default-named single root PolyObject `"Score"` without note processors), fresh bottom-rail `[Mixer, Output]`, and `auxiliaryRailLabel` text on bottom rails and slideouts.
- Verify saved layout migration independently from visual fixes (pre-Phase 162 v1 layouts without `MixerTopComponent`, v1 layouts with `[Mixer, Output]`, retired panels, invalid/future envelopes, and `ResetLayout`).
- Verify matched GPUI vs Electron captures at `1200×768 / 100%`, `900×650 / 120%`, and `1200×768 / 150%` (display scale 2).
- Non-goals: No changes to `.blue` XML, CSD generation, `blue-data`, `add-app-zoom`, physical multi-display behavior, or Electron source files.

## Decisions

1. **Offer `Mixer` on fresh collapsed bottom rails (`workbench.rs`):** Offer `Mixer` whenever `mixer.enabled()` is true OR the project uses `default_rails()`'s collapsed bottom rail (`selected_phrase().is_none()` with `self.score_panel().is_some()`). On `scheduled-piano-roll.blue` and similar projects without an auto-selected `GenericScore`, both `Mixer` and `Output` appear on the bottom rail in Electron order (`[Mixer, Output]`). On projects where GPUI intentionally auto-opens `Score Object Editor` docked at the bottom (`selected_phrase().is_some()` and `mixer.enabled() == false`), no extra bottom rail steals 300%-zoom vertical height from the docked editor and forms; `Window → Mixer` / `Shift+F5` remain reachable. Existing non-mixer layout preferences without `MixerTopComponent` stay valid because `PanelKey::Mixer` remains `initial() == false` (optional in `Layout::prepare`).
2. **Authoritative `rail_label()` matching Electron (`registry.rs`, `presentation.rs`, `rail.rs`):** Add `PanelKey::rail_label(self) -> &'static str` matching Electron's `auxiliaryRailLabel`. Render `rail_label` on bottom rails and slideout headers while preserving full `title` for `debug_selector("blue-rail-{title}")`, tooltips, and accessibility labels.
3. **Suppress default single root `"Score"` group banner (`timeline.rs`, `timeline/note_processors.rs`):** Treat `"Score"` alongside `""` and `"SoundObject Layer Group"` when `sections.len() == 1` and `document.note_processor_count(...)` is `0` (or `Err`). When processors are attached or multiple groups exist, keep the group header reachable. Include `"Score"` in `first_group` inside `note_processors.rs` so the `Root ⌄` dropdown still exposes `score-edit-group-processors` when the banner is hidden.
4. **Independent saved layout migration tests (`preferences/tests.rs`):** Keep migration verification separate from visual/geometry assertions so compatibility guarantees hold regardless of future layout polish.

## Risks / Trade-offs

- **Existing tests expecting `Mixer` absent on non-mixer projects:** Mitigated by running `pnpm rust:ui:verify` and inspecting/updating only genuinely stale assertions if any exist.
- **Unreachable group note processor control:** Mitigated by hiding the `"Score"` banner only when `self.groups[g].note_processors` is empty.
- **Unexercised platforms:** Headless macOS Metal captures do not verify physical multi-display behavior, non-macOS native menus/DPI, or live user-profile persistence; record these explicitly in `evidence.md`.

## Constitution and license review

Original work in the existing `GPL-3.0-or-later` desktop scope (`apps/blue-gpui/`). No new runtime, build, or packaging dependencies, no helper operations, no Node.js launches, and no bundled assets. Existing notices apply. Preserves Principle I (`blue-data` untouched), Principle II (canonical `.blue` XML untouched), Principle III (`ProjectHistory` and unsaved edits preserved on layout reset), Principle IV (no engine/host boundary changes), Principle V (regression tests and matched captures), and Principle VI (provenance).
