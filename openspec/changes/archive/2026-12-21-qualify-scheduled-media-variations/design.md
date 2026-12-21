## Context

Electron shared playback requires constant tempo and its ordinary AudioClip generator checks tempo over the audible interval for stretches. Prepared Rust readers use a qualified fixed clock. Original clips can use ordinary compilation and playback with a changing project tempo.

## Decisions

Test overlap under both a small tempo step and a ramp. Compare native Rust and live Electron TypeScript disk compilation using the same stereo source and Csound engine. Separately check prepared-reader cancellation and retry. Reuse the constant-tempo prepared playback tests for source replacement, stale launch rejection and replay.

## UI scope

No visible change. The comparison uses the existing playback programs and host tests.

## Constitution and license review

Original fixtures and tests in existing scopes, running offline or using paced null audio. No new runtime, build, helper or packaging dependencies.
