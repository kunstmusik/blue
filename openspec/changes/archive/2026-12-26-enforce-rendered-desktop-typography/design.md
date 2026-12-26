## Context

The Score timing labels disagree in size. Menu options and tab labels can inherit Kit defaults even when the surrounding window uses Body. Treat the external audit at `da365b7b3` as a lead. Its modified checkout had file-opening failures. Reproduce observations on current source.

## Electron UI reference

At `624653eb1`, packages/blue-app/src/renderer/components/workbench/panels/ScorePanel.tsx groups the Use Tempo checkbox, Time Signature and Markers in muted Callout order. Compare tabs against the Dockview rules in packages/blue-app/src/renderer/styles/index.css. Compare Linux and Windows menu commands with the closest Electron popup. Leave native menu bars under OS control.

Before the typography changes, captured the Electron renderer and a GPUI build from 624653eb1 plus the pending vertical tabs fix. Both used macOS dark mode, a disposable copy of rust/fixtures/sine.blue, 2× display, 1200 × 768 at 100% and 900 × 650 at 120%. Each pass captured Welcome and the same 26 panels, including the Score with the Sine Phrase. Electron measured the Use Tempo label at 12/15 in rgb(154,168,194) and the Score and Project Properties tabs at 13/16 in both sizes. GPUI’s tempo checkbox label stands out from the smaller meter text at both widths. Its dock labels and active underline have different spacing. Retain the GPUI transport icons, hover close control, independent layout zoom and compact header strategy. The native macOS menu, additional tool surfaces and physical Linux and Windows fonts need separate evidence.

Compare role dimensions before device rounding. Record snapped line heights separately because a 7.5-unit scaled line may remain fractional at 2×. Test requested family, weight and inherited color at the last nested label. GPUI’s test font system cannot prove which physical face a platform chose. For native rendering use the existing visual harness and native font checks, with platform limitations recorded.

## Goals / Non-Goals

Check resolved text roles and align Score headers, in-window menus and tabs. Preserve window behavior, document state and authored content.

## Decisions

Extend the nested layout probe in `style/button.rs` into test support. Observe the exact production label context after Kit inheritance and assert that it was visited. Measure any outlined text through the face and advances used for drawing. Keep `style.rs` responsible for scalable units. Use the existing 35-unit tab and 28–32-unit menu row targets and record any Kit constraints.

Preserve compact BPM and Meter labels, the accessible Use Tempo name, read-only behavior and the separate disclosure. Probe both ordinary commands and unchecked toggles. Kit keyboard badges have a 12/12 inner line box. Check the actual label and shortcut separately. Keep intentional library constraints explicit.

## Risks / Trade-offs

Use Body at each window root without changing the 16-unit rem. Target `timeline/timing_rows.rs`, `timeline/markers.rs`, `menus.rs`, `workbench/dock_commands.rs` and Source/CSD tabs. Reuse tab IDs and close actions. The fixed uppercase rotated side labels use bundled Roboto Bold outlines because no Semibold face ships. Compare Regular and the existing Bold treatment at both densities. Document any retained exception in `docs/typography.md` only for those labels. Preserve both directions and hit bounds.

## Constitution and license review

Original GPL-3.0-or-later GPUI work using existing fonts and dependencies. Electron supplies visual references only. No new runtime, build or packaging dependencies, Node services, native bindings, assets or notices. Use shared GPUI paths on macOS, Windows and Linux and report platform gaps separately.
