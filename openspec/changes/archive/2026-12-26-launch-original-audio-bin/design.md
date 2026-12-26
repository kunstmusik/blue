## Context

Phase 208b at 9478e224f. Audio bins round-trip, but launcher.rs refuses their events and shared/wire.rs emits zero prepared readers for Clips. Score media evidence does not establish launcher support.

## Decisions

Compile a prepared reader target in the startup CSD as in runtime/track_media.rs. Install the authorized media before publishing in unix/clips.rs. Verify a missing declaration, a synth target or a missing install acknowledgement refuses the launch and cleans up the reader, including after Stop and replay.

Use packages/blue-app/src/main/clip-playback.ts as the reference for path resolution, alias checks, metadata and reader lifecycle. Compare target eligibility separately from actual authorized startup. Keep Check Playback free of ungranted probes and report unresolved prerequisites. Start with one stereo WAV matching engine rate, forward playback, explicit range, no fades, effects, scripts or tempo changes.

Separate the bounded descriptor in rust/crates/blue-data/src/project/csd/playback/runtime/launcher.rs from blue-host grant resolution and source verification. First prove prepared reader encoding against the current engine and Electron bytes at rust/crates/blue-host/src/engine/shared/wire.rs. Check negotiated feature, identity, address, counts, byte limits, ordering and exact receipt. If the existing protocol cannot carry this case, leave it unavailable and report the missing capability. Do not use preview as a substitute.

Player owns launch, pending starts, Track Stop and project Stop. Reject conflicting profiles before interrupting an existing run. Record confirmed playback only from the matching run and instance. A committed edit waits for the next fresh pass. Keep immutable sounding bytes and reclaim after readers close or the owning session retires. Reconcile uncertain publication before any retry. Refuse changed identity before dispatch, including same-size replacement.

## Scope and rollback

Loop refresh, mixed synth and media graphs, shared Score handoff with audio and stretched bins need separate reader lifetime proofs. If qualification fails, retain the previous eligibility checks and behavior. No migration or change to authored XML is required.

## UI scope

No visible change. No new panel or action is introduced. The existing Clips launch action gains an eligible reader using the current notices. Its existing transport capability checks keep Pause and Join Score unavailable for this new one-shot profile.

## Constitution and license review

Preserve typed project edits, history and immutable playback inputs. Under Principle IV, keep Project Play on its own qualified Blue Engine server, separate from standalone CSD. Keep grants project-scoped. Use existing host adapters and keep file and engine work off the UI thread. Retain platform diagnostics wherever the managed backend is unavailable. No new OS integration.

Original GPL-3.0-or-later work within Blue under LICENSING.md. Use Electron and live TypeScript as behavioral references. Preserve MIT and Apache-2.0 notices. No copied assets or source, new runtime, build or packaging dependencies, Node launch, helper expansion or bundled files.
