## Context

Phase 208a at 9478e224f. Clips share the Blue Live dependency guard in score/render/live.rs. It refuses every Machine before the existing numeric Score generator can prepare notes.

## Decisions

Restrict this profile to host-free graphs. Validate before any on_load callback, including when a malformed Machine follows an otherwise authorized scripted bin. Check zero host calls with a PythonProcessor on the Machine, Track or Score. Verify identical preflight in Check Playback and launch.

Use a loaded direct bin in rust/crates/blue-data/tests/clips_graph.rs. Preserve the scripted Machine negative case there. Qualify by actual output and generation mode in score/machine.rs, ignoring an inactive language label. Isolate eligibility at Score::clip_runtimes in score/render/launcher.rs. Preserve depth, event limits, processor and tuning checks. No global relaxation of live_requirements, private reservation or script execution. Reuse generate_launch_events and launch_events_allow_empty with the same target mapping, clock and processors.

Electron’s launcher recognizes Machine at packages/blue-data/src/clips/clip-playback.ts and checks its generation at launch. Rust checks the direct literal subset earlier. Compare packages/blue-data/src/sound-objects/machine.ts Score events and packages/blue-app/src/main/clip-playback.ts loop semantics separately. The extension reuses numeric notes already handled by Rust. Preserve Check Playback, clip fingerprinting and the revision guards in csd/playback/runtime/launcher.rs. Exercise the existing clip editor handoff where available and use a typed fixture otherwise. Do not claim a new editor.

Keep one-shot and queued launch rules from refresh-clips-on-repeat. Discard old worker results on newer edits, project change or Stop. Reconcile uncertain commits before publishing again. Keep the shared Score schedule unchanged. Unsupported Stock controls stay unavailable.

## Scope and rollback

Keep private Machine voices, script-backed refresh and new bin editors separate. Preserve the existing open matched capture task. If qualification fails, retain the previous eligibility checks and behavior. No migration or change to authored XML is required.

## UI scope

No visible change. The existing Clips panel and launcher actions remain unchanged. This extends event eligibility and reuses existing statuses.

## Constitution and license review

Preserve typed project edits, history and immutable playback inputs. Under Principle IV, keep Project Play on its own qualified Blue Engine server, separate from standalone CSD. Keep grants project-scoped. Use existing host adapters and keep file and engine work off the UI thread. Retain platform diagnostics wherever the managed backend is unavailable. No new OS integration.

Original GPL-3.0-or-later work within Blue under LICENSING.md. Use Electron and live TypeScript as behavioral references. Preserve MIT and Apache-2.0 notices. No copied assets or source, new runtime, build or packaging dependencies, Node launch, helper expansion or bundled files.
