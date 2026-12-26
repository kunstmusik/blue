## Context

Java Blue 3ca3f40579c48a023299a68130d8ab6b9e950974 supplies the v1 manifest and three TSV files under fixtures/java-blue-automation-parity/. At 0dcdb20ad the Electron references in packages/blue-data/src/automation/parameter-java-parity.test.ts and csd-parameter-automation.test.ts use raw points. Loading the same points through XML can change them during snapping. The full document path in packages/blue-data/src/blue-data/csd-parameter-score.ts parses the raw score into notes. packages/blue-data/src/sound-objects/note.ts formats their start and duration.

## Goals / Non-Goals

Pin the raw evaluator and disk generator independently of ordinary document round trips. Preserve existing live comparisons. No general decimal range expansion, device audio claim, playback change or Java execution.

## Decisions

Use a private Rust test beside Orchestra to drive the real resolution, parameter, evaluation and disk paths with the original binary64 data. Check the manifest before comparing cases. Respect legacy normalization, exact decimal precedence and the parameter's override of line metadata. Distinguish malformed values and documented unsupported scales from numerical matches. Verify the existing zero-step rejection in all three fixtures. Java emits an infinite note time in two and an empty score in the clipped case. Compare Java bytes with explicit accounting for the final note writer's decimal spellings. Retain the established nonfinite evaluator behavior of Electron while keeping invalid XML out of the document.

Test representative lossless project inputs against live TypeScript and the production native and WASM adapters. Raw private operations are unavailable at the WASM boundary. No exported test interface. Include the committed corpus in the packages-free source export for ordinary tests.

## Signed decimal zero

The v1 case c-res-parse-9 exposed a negative zero in Rust playback and Blue Live metadata before reload. Java Parameter.loadFromXML at the pinned revision uses BigDecimal, which preserves the scale but has no signed zero. The live TypeScript Parameter at 0dcdb20ad also projects positive zero for -0.0. Normalize the numeric projection when the coefficient is zero. Keep the existing 0.0 XML spelling and the original authored point bits.

## Risks / Trade-offs

Check exact bytes and bits, include case context, and prove a one-bit change fails. Lock exception boundaries so a new rejection cannot silently reduce coverage. Isolate malformed samples in test-local values. No active project, worker or callback lifecycle changes.

## UI scope

No visible change. Only the portable regression tests and source export use the development fixtures.

## Constitution and license review

Rechecked Principles I–VI. Original GPL-3.0-or-later tests use the existing repository-owned corpus in place. Its manifest records the Java repository, revision, generator and source hashes. No Java or third-party code copied. Existing MIT notices remain in place. No new runtime, build or packaging dependencies, production imports, Node helpers, services, inventories or bundle changes.
