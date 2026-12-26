## Context

A standard label such as Orchestra’s + Add can acquire a larger inner font. A custom popup row can also lose its menu semantics. Treat the external audit at `da365b7b3` as a lead. Its modified checkout had file-opening failures. Reproduce observations on current source.

## Electron UI reference

At `624653eb1`, packages/blue-app/src/renderer/components/workbench/panels/orchestra/ArrangementPanel.tsx opens a menu below + Add. Compare the trigger, choices, disabled commands and dismissal in order.

Before the typography changes, captured the Electron renderer and a GPUI build from 624653eb1 plus the pending vertical tabs fix. Both used macOS dark mode, a disposable copy of rust/fixtures/sine.blue, 2× display, 1200 × 768 at 100% and 900 × 650 at 120%. Each pass captured Welcome and the same 26 panels, including the Score with the Sine Phrase. Electron measured the Use Tempo label at 12/15 in rgb(154,168,194) and the Score and Project Properties tabs at 13/16 in both sizes. GPUI’s tempo checkbox label stands out from the smaller meter text at both widths. Its dock labels and active underline have different spacing. Retain the GPUI transport icons, hover close control, independent layout zoom and compact header strategy. The native macOS menu, additional tool surfaces and physical Linux and Windows fonts need separate evidence.

Compare role dimensions before device rounding. Record snapped line heights separately because a 7.5-unit scaled line may remain fractional at 2×. Test requested family, weight and inherited color at the last nested label. GPUI’s test font system cannot prove which physical face a platform chose. For native rendering use the existing visual harness and native font checks, with platform limitations recorded.

## Goals / Non-Goals

Share label styling across editor controls and popup branches while preserving input and accessibility. Preserve window behavior, document state and authored content.

## Decisions

Build on `style/button.rs::BlueButton` and its label probe. Apply the role inside Kit at the text node. Preserve a more specific accessible name after setting visible text. Keep state colors inherited and input ownership in each editor. Keep authored BSB dropdowns and widgets outside this treatment.

Exercise checked and unchecked toggles independently of ordinary commands. Inactive controls may be skipped during traversal. Distinguish the BSB designer’s own controls from authored widgets. ElementItem and ordinary Item do not treat check marks, danger and key hints identically. Preserve those semantics.

## Risks / Trade-offs

Probe the pinned popup builder’s inner text sizing before choosing a shared row. Compare styled elements with ordinary, checked, destructive and submenu paths. Keep Kit action dispatch, row identity and shortcut handling. Preserve keyboard scrolling in short menus and 28–32-unit target rows. Use Callout only for a documented secondary or compact role.

## Constitution and license review

Original GPL-3.0-or-later GPUI work using existing fonts and dependencies. Electron supplies visual references only. No new runtime, build or packaging dependencies, Node services, native bindings, assets or notices. Use shared GPUI paths on macOS, Windows and Linux and report platform gaps separately.
