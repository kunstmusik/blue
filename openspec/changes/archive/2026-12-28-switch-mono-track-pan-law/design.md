## Context

Electron packages/blue-data/src/blue-data/csd-mixer-codegen.ts observes blueMixerStereo after both taps and marks topology transitions. packages/blue-app/src/main/live-mixer-playback.integration.test.ts uses a mono file, position 0.25 and a −3 dB law. The native Mixer retains stereo through retirement. Rust's generated companion currently reuses just the static law.

## Decisions

Keep the compiler's exact mono classification and parameters with the generated strip boundaries. Reuse the existing pan generators for both paths. Switch only after the native Pre and Post row observation. Smooth the change at Master, with the original gate and meter order preserved. Start with a dry stereo ordinary Score and a single unbound gain on the verified mono Track. Exclude other processor families, unsupported edits, shared playback and scheduled Track media. Use the existing engine protocol.

## Risks and verification

Measure actual stereo samples before, at and after insertion and removal. Check the final fading block separately from the return to mono. Exercise Undo, Redo and incompatible layouts. Ordinary generation, scheduled playback, fallback and non-mono sources must keep their existing behavior. Revert the specialized eligibility and generator together if the measured transition cannot be established.

## UI scope

No visible change. This qualifies a compiler and host path only. Desktop scheduling and gesture delivery remain separate.

## Constitution and license review

Use existing Rust pan generators and authored compiler metadata in the current license scopes. Existing Electron behavior is the reference. No external audio, assets, dependency, packaging or platform service change.
