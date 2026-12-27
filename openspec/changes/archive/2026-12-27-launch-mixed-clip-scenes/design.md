## Context

At d7d3d693a, Electron’s `packages/blue-data/src/clips/clip-playback.ts` collects a finite event list per occupied cell. Its audio cells alone carry a prepared reader. The existing `native/blue-engine/src/csound/RuntimeScoreHost.cpp` accepts prepared readers as a subset of the declared clip targets. The 258b Rust path instead requires every cell to own a reader.

## Decisions

Keep the 258b fixed tempo, empty Score Tracks, dry stereo, trigger-from-start, finite Original excerpts and block-aligned audio Loop requirements. In a mixed graph reserve target 1 for a single enabled GenericInstrument without global code, always-on code or embedded UDOs. Generate private readers in Score Track order starting at 2. Keep Track numbers, clip instance identities and Csound instrument numbers separate. Preserve the original numbering in audio-only playback. Do not change the general synth launcher.

Use the existing numeric event generator for GenericScore and PianoRoll cells with no script hosts or random seed. Reject other families, private voices, processors requiring host services and invalid or missing targets. Use conservative capacity bounds for the first mixed profile, charging the largest cell event count per Track against simultaneous starts. Separately bound retained voices by the densest cell on each Track. RuntimeScoreClips.cpp retains each note for two extra control periods, so an event can need up to three records across short cycles. Charge the higher count at uncertain floating-point boundaries. Validate the whole graph even when checking a single cell. Report deferred media inspection and require an explicit audio grant at launch. These restrictions narrow Electron eligibility until wider configurations have sound and failure evidence.

Retain the existing Player owner, immutable audio snapshots and single managed session. Only audio cells acquire private path fields, reader flags and bindings. Validate all declarations, event ownership and negotiated limits before publication. Guard launch and Ready against source replacement and permission loss. After partial cancellation, bypass media verification only when the surviving reservation members confirmed by ticket and Track are all Stops. Fall back to the issued reservation before pending state is visible. Reject new launches after a document edit. Already submitted or sounding cells keep the installed revision until global Stop and fresh preparation, as in 258a. Do not enable the synth refresher for a mixed run. Stop remains available under grant loss. No changes to Score transport or powered input.

## UI scope

No visible change. The existing Check Playback, scene launch, Track Stop and Output controls handle this graph with their current layout and presentation.

## Constitution and license review

Original GPL-3.0-or-later Rust and synthetic fixtures under LICENSING.md. Electron is a behavioral reference. Preserve existing TypeScript and native protocol notices. No new third-party material, runtime, build, packaging or Node dependencies, helper changes, native services or notice changes. Preserve separate Cargo workspaces and host ownership of filesystem and process access. Separate macOS and Linux paced-null evidence from Windows availability and physical audio checks.
