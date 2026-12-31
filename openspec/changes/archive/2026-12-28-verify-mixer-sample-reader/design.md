## Context

Electron packages/blue-app/src/main/live-mixer-playback.integration.test.ts around lines 1773 and 1920 uses a looping mono file, with scaled dry and sample signals on the left and the original right lane. The fixture also resolves a missing sample and queued movement. Phase 309f isolates the stock reader lifetime from project authorization and dependent edits.

## Decisions

Use the release engine's existing ordered rack and Master observation in a silent native test. Make two small mono WAVs privately for the test. Generate the fixed processor with only test-controlled locations. Observe actual frames relative to native receipts. Explicitly separate insertion, removal and a later installation from replacing a reader in place. Keep Mixer and Master last.

## Risks and verification

The wrong sample, reversed channels, a stale reader or an inaudible insertion can masquerade as successful compilation. Distinguish both files and lanes numerically. Restrict cleanup to the test's own files including on failure. Do not infer physical timing, access to arbitrary files, sample replacement during a fade or project authorization. Roll back the isolated test independently if the runtime cannot qualify. Future Rust host work must check explicit grants, cancellation, immutable capture, replacement and source identity before allowing project input.

## UI scope

No visible change. The native qualification runs without the desktop or physical output.

## Constitution and license review

Original test code in the existing native license scope and generated test signals. No new dependencies, external samples, platform services, packaging changes or Node execution.
