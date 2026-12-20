# Phase 71 — Project Play on the engine server

## Why

Composers need Play to perform the automation saved in their projects while preserving the current transport and Mixer meters. The limited gain proof in `prove-realtime-automation` establishes the audio path. The desktop still needs a production session for ordinary project playback, including projects that require explicitly enabled host services.

## What Changes

- Use the ordinary Blue Engine server for supported editable project playback from the existing Play action.
- Apply compiled automation before the first block and preserve the project clock, committed range, loop, Follow, Output and calibrated Mixer readings. Repeating requires verified successful completion.
- Keep standalone playback for explicitly opened CSDs and permit a compatible project fallback only when it preserves the requested playback. Surface missing engine capabilities, failed compilation and failed startup with a recovery action.
- Keep disk rendering and project persistence independent of the running engine. Live manual writes, edits to a running curve and Runtime Score scheduling follow in subsequent changes.

## Capabilities

### Modified Capabilities

- `desktop-workbench` — Play editable projects with authored automation and preserve transport, meters and recoverable diagnostics.
- `host-execution` — Generate host-backed project playback from a single authorized, cancellable compilation.

## Impact

Phase 71 follows the server proof and the planned Score automation editors. It affects GPUI Player, the playback snapshot and compiler, the native host and engine integration checks. The saved project format and public Rust, WASM and JS generation contracts retain their existing semantics.
