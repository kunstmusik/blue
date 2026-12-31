## Context

At 4ad8078f7 plus Phase 258b, the panel and worker compare application order but cannot see a command admitted between audio boundaries. A prepared launch can also cross after the host reads its snapshot, including while it verifies media. The existing CANCEL operation addresses a specific reservation. It cannot atomically stop the current source or replace several pending Tracks. Sending cancellation before a replacement would lose the original reservation on failure.

## Decisions

The launcher worker keeps the inbox intact until the last admitted command retires. Retirement means consumption, even when a quantized reservation remains pending. It continues polling, delivering observations and checking cancellation. Once consumed, use the normal per-Track activation and pending checks before modifying deferred launches. Preserve ticket-scoped cancellation and global Stop. Bound the continuous unretired interval by the configured request timeout across polls. A stuck consumer ends the pass and its owned worker.

Pass the latest immutable worker observation with prepared scene, Return and individual Stop commands. EngineSession retains that exact immutable allocation until the next poll, Clip submission, audition change or graph publication. Compare allocation identity before IPC. Graph publication may advance the host record cursor, so immediately poll again after an attempted publication and skip publication on that dispatch turn to avoid starving Stop. The host checks the run and retirement, compares only affected sources and pending ownership and rejects any newer affected member effect, even for the same instance. The host remains the sole control producer. With the command queue retired, only a previously pending group can restart an affected Clip before the next native consumption.

For that case negotiate `runtime-score-shared-pending-fence-v1`. Append the observed pending ID for STOP_CLIP or an ordered array for RESERVE with flag 0x04. A zero member has no pending precondition. Reject unsupported guarded sends before writing. Preserve ordinary packets and retry identity. Before changing any Track, the audio thread verifies each nonzero ID still owns that member. Stale commands leave all voices and pending groups intact. RESERVE replaces previous pending ownership at consumption before crossings are processed. A later launch supersedes that reservation normally. A direct Stop retains the existing behavior of stopping the sounding voice without cancelling a future launch.

## UI scope

No visible change. Existing Clips controls and status reporting handle cancellation and stale results. No typography or layout change.

## Constitution and license review

Original GPL-3.0-or-later Rust and original MIT native changes within their respective scopes. Existing in-tree protocol fixture and notices remain unchanged. No new dependencies for runtime, build, packaging or Node, no added helper, external source or OS integration. Preserve the existing private engine, media grants and portable boundaries. The same negotiated checks apply to macOS, Linux and Windows. Record build, simulated boundary tests and actual playback separately.
