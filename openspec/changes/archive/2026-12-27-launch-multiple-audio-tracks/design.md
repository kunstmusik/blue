## Context

At d7d3d693a, Electron’s `packages/blue-data/src/clips/clip-playback.ts` resolves occupied cells and counts readers across a scene. The shared publication parser in `native/blue-engine/src/protocol/RuntimeScoreProtocol.cpp` binds each reader by clip instance and event key. Build on the Phase 258a loop guard. Keep the existing Rust restriction to a dry, fixed-tempo, audio-only graph without Score participation.

## Decisions

Use one typed cell walk. Enumerate Track addresses in Score order to agree with GPUI Stop and the synth launcher. Keep each clip instance, media ID and finite event together even when cells are in another order. Each Track has a generated reader target. Each occupied bin has its own binding, cursor, output period and mode. Reuse the startup generator for prepared Track media. Keep the single-reader bytes stable.

Check Playback and launch qualify the complete shared audio graph once before any media request. Keep 128 Track and 128 clip ceilings and the simultaneous onset limit. Separately charge the densest cell per Track against negotiated voice capacity, including two extra control periods of retention per event in RuntimeScoreClips.cpp. Use conservative bounds at floating-point edges. Validate and retain a finite ascending meter grid with at most 1024 points starting at zero before requesting any source. The selected cell or scene receives a diagnostic for any graph blocker or the existing deferred media check. Reject invalid authored cells before the host opens a source. The host captures each authorized recording within its existing byte, frame and timeout budgets. Share private path generation and staging with Track playback. Check the complete startup declaration, binding identity, negotiated limits and source freshness before one publication. No partial performer may be armed.

For each preflight, retain the verified file handles and identities through the full source comparison. After reading the last source, resolve every authored reference again and compare each path and handle against its verified metadata. This catches an earlier replacement during a later read without rereading the entire set. There is no atomic filesystem snapshot across files. Changes after a path’s final check or in-place edits restoring metadata can evade this check. The engine only receives private captured bytes. Recheck the grant immediately before each send attempt, including retries after a blocked send. Continue to drain accepted requests.

The existing Player and session worker own the graph. Reserve and Ready recheck sources for any launch. When partial cancellation leaves only Stops, confirm the surviving ticket and Track membership in the engine snapshot before bypassing recording checks. An unobserved reservation or surviving launch still uses the original grant and source checks. Stop and cancellation stay available after grant withdrawal or replacement. Installed loops continue to read immutable private bytes. A new run captures current media under a current grant. Preserve existing stale-run checks, failure cleanup, Stop and teardown. The separate refresh-clips-on-repeat change governs live synth edits. This slice does not grant audio refresh.

## UI scope

No visible change. Existing Clips scene launch, Track Stop, Check Playback and Output controls serve this profile. No new layout, typography or gestures.

## Constitution and license review

Original GPL-3.0-or-later Rust, synthetic test input and test changes within the existing scope under LICENSING.md. Preserve existing protocol and TypeScript notices. Electron supplies behavioral references only. No added third-party material, runtime, build, packaging or Node dependencies, helpers or native services. Keep media and process ownership in blue-host and preserve independent desktop and portable workspaces. Separate macOS and Linux paced-null evidence, Windows verification and physical audio results.
