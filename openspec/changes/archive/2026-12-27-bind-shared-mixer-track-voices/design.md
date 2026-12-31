## Context

Electron exercises Track and Orchestra Sends in its dynamic Mixer workflow. Rust currently declines the shared routing companion whenever a Track adds a writer. Treating a generated instrument number as proof of ownership would allow a replacement instrument to inherit the old voice. Electron comparison at e32039b50 uses `packages/blue-app/src/main/live-routing-reconciliation.ts`, `score-automation-runtime-sync.ts` and `live-routing-controls.integration.test.ts`. The managed Rust engine owns the current route and checks confirmed control identities. The Mixer must run after Blue's audio producers.

## Goals / Non-Goals

Qualify a single directly routed, enabled stereo Track instrument, alone or beside one independently bound numeric Orchestra instrument. Accept a proven association to the originating Track. Preserve native grouped strips, including empty display names. Check flat linked legacy sources separately. Carry the stable Track identity, replacement mark, generated assignment, channel identity and source order through shared startup and later proposals, including history. Reject stale or conflicting ownership, private voices and ambiguous name fallbacks. Verify supported fader, gate and Send changes on held voices under real silent playback, including cancellation or Undo. Keep ordinary rendering and unsupported fallbacks available. Do not grant new access to external code or replace the running project to simulate a live change.

## Decisions

Review the compiler’s `prepare_track_instruments`, the compiled Clip graph’s Track marks, stock source lookup, `tests/clips_graph.rs` and `tests/track_apply.rs`. Use the same effective assignment numbers and the same stable Track ownership as the launcher. Constrain any blank-name exception to a proven Track source. Recheck the reference before accepting a later proposal, even if the replacement has identical code. Distinguish the original instrument from the replacement in Undo. Verify the final Mixer follows the expanded instruments. Use approved deterministic stereo test fixtures and no hardware or scripts.

## Risks / Trade-offs

Track identity cannot be recovered from its name or generated number alone. An older worker or reassigned strip must not change the current voice. Keep grouped, legacy and unsupported cases distinct. Reject an unproven owner or unsupported gesture with the current playback preserved. Roll back this isolated delivery path if qualification fails.

## UI scope

No visible change. Reuse existing controls, layout, type roles, keyboard dispatch and editing commands. The changes affect what sounds during playback.

## Constitution and license review

Original Rust work and tests within the existing GPL-3.0-or-later scope. Electron is a behavior reference. No new runtime, build or packaging dependencies, Node integration, platform services, third-party code, assets or notices. Keep portable state deterministic. Verify silent engine output separately from hardware.
