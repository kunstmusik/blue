## Context

At 4b233e671, the Phase 169 and 209a waveform already offers scoped peak detail, zoom, source units, fades, slip, pointer trim and frame nudges. It lacks the separate source cursor. Frame location is exact relative to the observed sample rate. A sampled waveform remains an overview, with no implied sample-amplitude inspection.

## Decisions

Store the optional zero-based frame in the selected Track editor. Use the painted source viewport and observed WAV rate, independent of project rate, playback direction and tempo. Keep the frame through pan and zoom. Reset it on selection, revision or media observation change, even for a reload at the same path. A stationary interior click places the cursor on release, leaving actual slip drags and trim and fade targets in control of their gestures. Horizontal arrows step one frame only when the plot itself has focus. Keep edge key handling separate.

The Set Downbeat button and focused D command use the same validated AudioClipEdit::SetSourceRange path as the inspector. Preserve a bounded Out exactly and require one source frame. For an implicit loop keep the end absent and the duration unchanged. Leave implicit one-shot conversion to existing numeric controls. Require the same window, presentation, project, selection, revision and observed waveform before publication. Reject draft conflicts and unsupported ranges. Remove the local cursor and its commands for rollback. No data migration is needed.

## Electron UI reference

At 4b233e671 see packages/blue-app/src/renderer/components/workbench/panels/score-object/editors/AudioClipWaveformEditor.tsx and AudioClipScoreObjectEditor.tsx. Compare the amber source line over the stereo peaks below the ruler, source fields, Set Downbeat and D. Preserve the existing Rust unmodified slip gesture. Use a separate explicit command instead of implicit double-click edits so a second inspection click cannot trim accidentally. Use source frames instead of rounding to four decimal places. Keep the action adjacent to a compact Callout 12/15 monospace readout beneath the waveform for visibility when the inspector scrolls. Use the shared small Body 13/16 button with focus and disabled states, no new icons. Require an explicit cursor placement before publication.

Baseline captures at 4b233e671. At 1200×768, 100% and 900×650, 120% on macOS, dark Electron at 2× showed a 48 kHz stereo excerpt with In 0.125 s and Out 0.628 s. The plot measured 863×120 and approximately 413×120 CSS units. The midpoint amber cursor is 0.3765 s, frame 18072. Set Downbeat moved In and retained Out. The action was below the initial cropped editor. Compare before, cursor and applied states in GPUI with the same generated source and project, and distinguish direct cursor setup from pointer and key tests.

## Constitution and license review

Original GPL-3.0-or-later work within Blue's existing desktop scope. Electron supplies behavior only. No copied code or assets, new runtime, build or packaging dependencies, Node helpers, OS integration or notice changes. Keep native media grants, project history and playback ownership unchanged. Use the same GPUI pointer and key dispatch on macOS, Linux and Windows and report untested platforms.
