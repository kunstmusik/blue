## Context

At d7d3d693a, `packages/blue-data/src/clips/clip-playback.ts` derives repetition from the cell mode while retaining a single finite audio event. `packages/blue-engine-client/src/runtime-score-protocol.ts` encodes Loop and Audio Reader independently. The native parser in `native/blue-engine/src/protocol/RuntimeScoreProtocol.cpp` accepts their combination. Rust rejects Loop in both eligibility and publication.

## Decisions

Use `rust/crates/blue-data/src/project/csd/playback/runtime/launcher.rs` to check the same fixed-tempo graph for Check Playback and launch. Require a finite Original excerpt aligned to sample frames and an integral number of engine control periods, at least two, for a loop. Keep all other eligibility checks, including trigger from start and a single otherwise empty Track. Keep the event bounded and the reader non-wrapping. An unbounded disk reader would play outside the selected excerpt.

Encode the combined playback byte in `rust/crates/blue-host/src/engine/shared/wire.rs`. Preserve the one-shot bytes and the exact event, Track, entry and negotiated reader checks. The native shared clock schedules successive cycles at the authored period with its existing control-block timing. A partial block alternates early and late starts, risking gaps or truncation. A single block can round below the native minimum when converted through beats at extended precision. Reject both before media access. This conservative restriction differs from Electron. Verify both channels against a synthetic excerpt with distinct halves and guard samples outside it. Check exact seams at a block-aligned period. Arbitrary sub-block onset accuracy is outside this change.

The existing Player owns launch, playback and retirement. The host validates the grant and source before capture and launch. The installed reader uses the immutable capture across repeats without reopening the source. Replacement or grant withdrawal must block stale launches without blocking Stop. Track Stop silences the clip and retains the session. Global Stop retires the run and a fresh launch checks permission again.

As in the active refresh-clips-on-repeat design, a launch queued before an edit may use the version it was queued with when no replacement arrives. The initial launch owns the submitted document clone. Later accepted commands target that same compiled audio graph. A document edit cannot update the installed audio reader in this phase. An already queued request and sounding loop retain their version, subject to existing cancellation, grant and source checks. Reject new launch commands against either the stale document or the changed revision. Keep Track Stop available to the current owner. After global Stop, compile the current document and use the new cell mode. Preserve run and revision fences and prevent a second performer. Do not extend the synth refresh path to media in this phase. Follow the active check-clips-playback and refresh-clips-on-repeat changes for their existing scopes.

## UI scope

No visible change. The existing Clips actions, selected mode, playback status and Output diagnostics handle this additional eligible case. No new controls, layout or type roles.

## Constitution and license review

Original GPL-3.0-or-later Rust and test work under LICENSING.md. Electron is the behavioral reference. No third-party source or assets incorporated. No new runtime, build, packaging or Node dependencies, helper operations, native services or notice changes. Preserve the portable and desktop workspaces, host-owned grants and managed engine lifecycle. Keep the existing platform support and diagnostics. Separate macOS and Linux paced-null results from Windows availability and physical device checks.

## Explicit relaunch of a prepared instance

Electron packages/blue-app/src/main/shared-project-playback.ts prepares a fresh instance per launch. Blue retains each prepared reader and its bounded source grant. The shared engine previously skipped a From Start request if that Track already owned the requested instance. This left part of a relaunched scene on the previous cycle.

Treat an explicit From Start request for a Clip as a new activation at both the preflight and release sites in RuntimeScoreSharedSession. A rejection leaves all old owners in place. A committed request releases a matching prior voice even if its instance ID is reused. Score and Stopped requests, phase-preserving modes and command deduplication keep their existing semantics. No protocol field or capability changes. Check this with the matching rebuilt engine. An older binary cannot prove this behavior by its version response. The original native fix and shared-session regression live in the existing MIT component. No copied code or new dependencies. Rollback restores the previous launch comparison without changing any file formats.
