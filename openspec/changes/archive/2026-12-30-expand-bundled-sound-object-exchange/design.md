# Exchange reviewed instrument edits

## Context

Phase 356 verified desktop marker edits on the package copies in `packages/blue-app/assets/examples/soundObjects/`. The existing exchange assumes a GenericScore in the first placement. These examples start with a Comment or a PianoRoll. Both contain two editable instruments. The live TypeScript reference is `packages/blue-data/src/instruments/generic-instrument.ts` at 1a0534d9c and the current project reader, writer and generators.

## Goals / Non-Goals

Compare the actual TypeScript save, a typed Rust edit with history, and the save returned to TypeScript. Require independent effects on measured sound. UI, physical playback, script grants and other projects stay separate.

## Decisions

- Check all source digests before handing any copy to the exchange. Change gain in instrument 1 with TypeScript. Reuse the arrangement comparison for instrument 2 to preserve the original placements and all unrelated content. Verify the stale text patch after reload, the complete snapshots and the historical diagnostics. Reverse both edits in the live TypeScript model.
- The two LineObject voices sound alone in the opening and ending windows. Each edit halves one. The PianoRoll voice and its stereo output stage run in series. Measure each halving independently. Compare each complete edited render with TypeScript, including both channels, rate and duration.
- Verify the whole batch including every approved disk CSD digest before any opt-in rendering. Use existing disposable offline output and cleanup. Never use a saved command line, output destination, script or device.

## Risks / Trade-offs

Canonical saves may retain historical diagnostics. Preserve and compare those on reload. Compare unmodified PCM in the isolated untouched voice and require meaningful signal in measured windows to distinguish a silent pass. A changed input requires review before updating any pinned value. No intended generator difference.

## UI scope

No visible change. The parity harness exercises in-memory models and the existing optional offline comparison.

## Constitution and license review

Original GPL-3.0-or-later test work under rust/. The two existing GPL examples remain in their licensed locations. The MIT TypeScript reference runs through the existing development harness. No copied assets, new runtime, build or packaging dependencies, Node helper, native service, production change, distribution or notice change. Rechecked the portable model, project permissions, typed history and parity boundaries.
