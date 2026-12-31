## Context

Electron packages/blue-app/src/main/live-mixer-playback.integration.test.ts observes a live gain on a mono file with a stereo panner. Rust has distinct ordinary and scheduled Track writers. Phase 310a qualified the ordinary compiler and host path only.

## Decisions

Select the new companion only after the existing ordinary playback decision. Keep the fixed fallback and previous route-only profile available on rejection. Restrict the single gain to a verified mono Track. Preserve dry Send and Subchannel edits supported before admission. Do not infer an audio grant from project paths. Leave scheduled playback and shared readers alone.

## Risks and verification

Test the desktop decision with a real authorized mono file, meter and gate order, an insertion with Undo and Redo, capability refusal and an unqualified layout. Recheck existing dynamic routing and scheduled reader tests. Record which surfaces and playback profiles were exercised. If necessary revert companion selection while retaining the qualified compiler.

## UI scope

No visible change. Reuse the current Mixer actions and feedback.

## Constitution and license review

Original Rust changes under existing component terms. Electron is the behavior reference. No dependencies, copied assets, packaging or platform service changes.
