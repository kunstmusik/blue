## Context

Phase 209a at 9478e224f. The lower Track waveform already supports frame-rounded In and Out drags, fade handles and slip. Its source boundaries lack keyboard nudges. Electron uses time steps, which do not identify an individual source frame.

## Decisions

In apps/blue-gpui/src/workbench/sound_object_editor/track_clip/waveform/edges.rs share the In and Out bounds and AudioClipEdit::SetSourceRange path between pointer and key input. Calculate in source frames using verified metadata. For exact movement from an off-grid value choose the next strict frame in the requested direction with floating-point tolerance. For time steps snap the requested offset to the source grid. Preserve the opposite boundary and at least one frame. Validate through the project model including speed and fade limits. Do not round authored values to display precision.

The waveform owns focus for visible source edges in start then end order. Display a focus ring and explain the extra modifier. Keep focus distinct from timeline shortcuts and text editing. Ignore repeats and conflicting modifiers. Cancel a pointer preview before resolving the key against current authored state. Clear stale focus on detach, selection, revision or media changes. Preserve reverse fade polarity, slip and existing drag hit priority.

Electron rounds time to four decimals with a 1 ms gap. Preserve its key intent but use sample precision and existing Rust minimums to avoid losing a frame. Alt/Option is a proposed desktop extension. Verify menu and keyboard layout conflicts before retaining it.

## Scope and rollback

Fade keyboard controls, additional waveform detail and stretch scheduling stay separate. If qualification fails, retain the previous eligibility checks and behavior. No migration or change to authored XML is required.

## Electron UI reference

At 9478e224f inspect packages/blue-app/src/renderer/components/workbench/panels/score-object/editors/AudioClipWaveformEditor.tsx. Capture an interior stereo excerpt with source start and end focused in turn, narrow edges and reversed fades. Compare source-line handles, fade controls and ruler, focus, Left/Right, Shift and key repeat. Reuse current GPUI source handles and focus color.

Running baseline before implementation at 8e9a90310 on macOS, 2× dark, in an isolated Electron profile. The reference used 1200×768 at 100% and 900×650 at 120%, a 5 s stereo 48 kHz recording, a reversed 1–4 s selection with 0.1 and 0.2 s fades, and a separate 3.97–4 s selection. Double-click the source and focus In. Right including repeat moved it once to 1.01 (3.98 on the short selection). Tab focused Out and Shift+Left set it to 3.999. Keep that interaction and position the new focus target at the existing line. Match the ruler, stereo peaks and reversed fades without introducing new controls or layout dimensions. The matched GPUI comparison is recorded in desktop evidence.

## Constitution and license review

Preserve typed project edits, history and immutable playback inputs. Under Principle IV, keep Project Play on its own qualified Blue Engine server, separate from standalone CSD. Keep grants project-scoped. Use existing host adapters and keep file and engine work off the UI thread. Retain platform diagnostics wherever the managed backend is unavailable. No new OS integration.

Original GPL-3.0-or-later work within Blue under LICENSING.md. Use Electron and live TypeScript as behavioral references. Preserve MIT and Apache-2.0 notices. No copied assets or source, new runtime, build or packaging dependencies, Node launch, helper expansion or bundled files.
