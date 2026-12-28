## Context

At `19cb4d317`, Electron `packages/blue-app/src/main/live-mixer-playback.integration.test.ts` lines 2472–2480 and 2699–2785 corrects X before releasing its dependent move and insert. `live-mixer-reconciliation.ts` lines 450–499 uses runtime identities and waits for unsettled successors. Rust already proves removal in `project/mixer/dependency.rs`.

## Goals / Non-Goals

Preserve this correction order for one locally unavailable middle paste X, cross-strip move C before X and group before C. This portable proof covers the combination independently of strip names and effect families. It excludes independent intervening edits, native refusal, sample initialization and audio delivery.

## Decisions

- Capture the mover's original location before the successful move. Retain the detached move image including X and the observed paste revision. This bounds waiting storage to one document. Restore the original location only inside a clone of that exact image. No current project index determines the origin.
- Require one successful Definition with changed code on the same runtime key, directly following the observed group publication. A label, equal code, replay or unrelated edit cannot unblock the sequence. Use the validated effect from the current document on both projections. All other entries keep their identities. For removal, omit X only in the movement projection.
- Use the actual paste and move revisions for these detached images, then the current correction revision for the full group. The images represent corrected placements, not the original XML. They cannot edit, replay or confer audio authority. The host must validate each stage, unchanged owners, eligibility, unconsumed revisions and receipts separately.

## Risks / Trade-offs

The proof cannot show that a host never consumed an earlier revision. Discard it on cancellation, branch, changed pass or host refusal. An independent insert that publishes a newer revision would preclude these earlier stages. Resolve that ordering separately before admitting such edits. Rolling back the proof leaves correction deferred.

## UI scope

No visible change. This slice only supplies portable placement evidence.

## Constitution and license review

Original GPL-3.0-or-later Rust and tests within the existing portable scope. Electron is a behavioral reference. Existing fixtures, notices and inventories remain unchanged. No new runtime, build, packaging or Node dependencies, helper changes, host services or execution grants. Canonical history and XML ownership remain with the project.
