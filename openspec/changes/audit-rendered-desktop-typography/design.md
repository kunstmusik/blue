## Context

Direct style checks cannot identify a label that inherits the wrong metrics. A broad screenshot set alone cannot establish its actual font or line height. Treat the external audit at `da365b7b3` as a lead. Its modified checkout had file-opening failures. Reproduce observations on current source.

## Electron UI reference

At `624653eb1`, packages/blue-app/src/renderer/components/workbench/WorkbenchShell.tsx supplies the dock and overlay reference. Compare panel order, active tabs, icon controls, side rails and content in each state against the same project.

Before the typography changes, captured the Electron renderer and a GPUI build from 624653eb1 plus the pending vertical tabs fix. Both used macOS dark mode, a disposable copy of rust/fixtures/sine.blue, 2× display, 1200 × 768 at 100% and 900 × 650 at 120%. Each pass captured Welcome and the same 26 panels, including the Score with the Sine Phrase. Electron measured the Use Tempo label at 12/15 in rgb(154,168,194) and the Score and Project Properties tabs at 13/16 in both sizes. GPUI’s tempo checkbox label stands out from the smaller meter text at both widths. Its dock labels and active underline have different spacing. Retain the GPUI transport icons, hover close control, independent layout zoom and compact header strategy. The native macOS menu, additional tool surfaces and physical Linux and Windows fonts need separate evidence.

Compare role dimensions before device rounding. Record snapped line heights separately because a 7.5-unit scaled line may remain fractional at 2×. Test requested family, weight and inherited color at the last nested label. GPUI’s test font system cannot prove which physical face a platform chose. For native rendering use the existing visual harness and native font checks, with platform limitations recorded.

## Goals / Non-Goals

Add a repeatable rendered audit alongside the source check and correct confirmed remaining defects. Preserve window behavior, document state and authored content.

## Decisions

Extend the desktop visual audit and ordinary rendered probes. Drive every registered panel with controlled fixtures and named interaction states. Report missing visits and unmatched routes. Identify surface, state, role, size, line height, requested and resolved face and weight, inherited color, bounds, zoom and density. Mark unavailable measurements explicitly. Avoid collecting user text. Keep diagnostics out of normal startup.

Check the visited panel set. Source, Generated and the library item editor need distinct setup beyond the 26 standard routes. Account separately for Welcome. Missing required visits are test failures. Unavailable platform measurements stay open.

## Risks / Trade-offs

Exercise long and fallback strings, both densities, Linux in-window menus and detached roots. Distinguish missing fonts from untested platforms. Keep `style/typography_audit.rs` and deterministic failure fixtures in the ordinary suite. Keep physical comparisons separate. Avoid dependency patches or instrumented throwaway builds as the only reproduction path.

## Constitution and license review

Original GPL-3.0-or-later GPUI work using existing fonts and dependencies. Electron supplies visual references only. No new runtime, build or packaging dependencies, Node services, native bindings, assets or notices. Use shared GPUI paths on macOS, Windows and Linux and report platform gaps separately.
