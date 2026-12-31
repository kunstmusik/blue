# Phase 33 design

## Context

The scale row is read-only. Composers need to load an authored Scala tuning or return one roll to 12TET without rewriting the notes.

## Goals / Non-Goals

Support the scale chooser, .scl import, right-click reset and replay. Keep independent MIDI input tuning, per-note editing and the field list out of this change.

## Electron UI reference

Inspected `packages/blue-app/src/renderer/components/workbench/panels/score-object/editors/pianoroll/ScaleSelectionPanel.tsx`, `PianoRollPropertiesEditor.tsx`, the inspector input styles, `patch-score-objects.ts` and `packages/blue-data/src/utilities/scala-scale.ts`. The reference at `d77102f0b` is unchanged at this baseline. Scale input x = 132, width 1022.71, y = 607.25 or 687.25, height 26. Leave 4 px before the 28.29 px `...` button with muted 13 px Roboto, 4 px radius and blue border. Captured both dock sizes using the running macOS Electron app, the shared theme and disposable copies of `examples/soundObjects/pianoRoll.blue`, first roll at beat five, dark mode, 1200 × 768 logical pixels, 2× display scale and 100% app zoom with expanded and compact docks. Reference source at `a4677da62`.

## Decisions

- The native app opens a single-file picker and reads at most 1 MiB of UTF-8 on a worker. Send text only through `importScale`. `resetScale` restores the canonical default including 261.625565 Hz. The document swaps only the affected scale on commit or inverse. Reject invalid XML text and invalid intervals before publication.
- Follow Blue's live `parseScalaScale` and the [Scala format](https://www.huygens-fokker.org/scala/scl_format.html) for ratios, cents, implicit 1/1 and final period. The Electron renderer skips malformed records, omits unison and fixes the period at 2. That shifts pitches and loses non-octave periods. Use the shared data interpretation, require 1–4096 declared intervals, and surface errors. Preserve note octaves and degrees as in `PianoRoll.setScale`. Interpret out-of-range degrees in the new tuning through the existing pitch logic. Keep MIDI independent. Retain notes outside the fixed grid, but leave them out of selection. Offscreen notes reachable by scrolling stay selectable.
- Use compensated arithmetic for the cents conversion and nonintegral periods to keep XML and pitches consistent between desktop and WASM. The TypeScript fixtures use live JavaScript exponentiation. Engines can differ by a last bit on other inputs. No epsilon comparisons for stored values.
- The form owns the pressed control and a request token. The workbench settles active text first, validates the captured placement before the picker and checks again after the worker returns. Release the picker lock before reading so Save and new choosers remain available. Cancelled, superseded, detached or stale replies cannot publish. A successful edit refreshes pitch geometry. A failed import leaves the prior scale and history intact.

## Risks / Trade-offs

Revalidate the document, target and revision before committing. Keep identity and projection changes synchronized on replay. Verify cancellation, obsolete actions and invalid input. Cancel running playback only on a changed publication or replay. Revert the operation and its clients together if needed.

## Constitution and license review

Checked the portable and desktop boundaries, lifecycle and licensing before research and again after design. Original GPL-3.0-or-later work using the internal Electron reference and live TypeScript model with the existing Blue data MIT notice. No new dependencies, assets, third-party source, foreign interfaces or packaging. Check both locked inventories. No device playback or external project scripts.
