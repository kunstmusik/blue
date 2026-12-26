## Context

Phase 206 at 9478e224f. The detached Track editor can commit code but cannot publish it to a playing pass. The live Orchestra plan requires an enabled arrangement assignment. The scheduled note collector in score/render/scheduled.rs requires one direct PianoRoll outside Tracks.

## Decisions

Give Apply its own request and cancellation identity in engine/server/scheduled.rs. The scheduled worker observes consecutive project revisions, but an explicit request may target the already committed revision. Test Apply after Save or blur, same-revision retry after rejection, post-adoption initialization rollback, and pause then close before resume. Require no duplicate history entry or stale queued submission.

Start with a failing scheduled fixture in rust/crates/blue-data/src/project/csd/playback/runtime/scheduled.rs. Restrict the new path to a single sounding GenericInstrument Track with one direct PianoRoll, fixed clock, mixer off, no extra assignments or global dependency changes. Keep the MIDI admission guards unchanged. Compare ordinary Track generation and compiled note retargeting. Reuse live_orchestra.rs wrapper and dependency checks with distinct Track ownership. Never synthesize an AssignmentKey. Carry the stable Track key and replacement mark as in launcher.rs. Keep arrangement publication unchanged.

Use apps/blue-gpui/src/workbench/track_instrument.rs ownership and the worker lifecycle of engine/machine_apply.rs. Cmd/Ctrl+Shift+Enter in the body or one click settles IME, checks draft base and commits once. Disable repeat while busy. Keep explicit Apply separate from close-time text settlement. A later undo or edit marks the body pending until Apply or replay. Unsupported passes retain the next-Play notice.

Validate document, body revision, frame binding, run, generation and request at dispatch and completion. Cancel outstanding preparation on detach, replacement or Stop. Reconcile uncertain publication with the engine before retry. A late adoption can affect the old pass only. Keep the diagnostic and Output action tied to the initiating owner. No success before confirmation.

## Scope and rollback

Keep multi-source and mixer-enabled replacement, BSB Track bodies and shared Clips passes separate. If qualification fails, retain the previous eligibility checks and behavior. No migration or change to authored XML is required.

## Electron UI reference

At 9478e224f inspect packages/blue-app/src/renderer/components/track-instrument-editor/TrackInstrumentEditorPage.tsx. Use the GenericInstrument body, trailing 28px Apply button with 16px RotateCw, tooltip, busy and failed states, then diagnostic, Csound Output and dismiss actions. Compare renderer/browser/track-instrument-apply.browser.test.tsx and the Orchestra use-live-orchestra-apply.tsx control.

Before editing GPUI, captured Electron on macOS at 2× display scale, dark theme, 1200×768 at 100% and 900×650 at 120%. A disposable Sine Track in layers.blue opened in the detached editor. Focused the body, clicked its last line and hovered the disabled 28-unit circular Apply button beside Instrument Editor and Comments. The tooltip showed the shortcut and unavailable project audio. The macOS title bar adds 32 logical units above the content. Compare the same states offscreen in GPUI. No Electron active-engine capture.

## Constitution and license review

Preserve typed project edits, history and immutable playback inputs. Under Principle IV, keep Project Play on its own qualified Blue Engine server, separate from standalone CSD. Keep grants project-scoped. Use existing host adapters and keep file and engine work off the UI thread. Retain platform diagnostics wherever the managed backend is unavailable. No new OS integration.

Original GPL-3.0-or-later work within Blue under LICENSING.md. Use Electron and live TypeScript as behavioral references. Preserve MIT and Apache-2.0 notices. No copied assets or source, new runtime, build or packaging dependencies, Node launch, helper expansion or bundled files.
