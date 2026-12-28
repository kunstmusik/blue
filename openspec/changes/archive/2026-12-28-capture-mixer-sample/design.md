## Context

The missing sample correction in packages/blue-app/src/main/live-mixer-playback.integration.test.ts around lines 1773 and 1920 uses a mono WAV. Rust already prepares authorized Track media from private bytes. Share its source checks and budget.

## Decisions

The caller supplies the reference, expected rate and explicit host options. Return an opaque preparation retaining the original authority, resolution and bytes. Honor cancellation and revocation at capture and verification. Check identity, current resolution and content again before any subsequent use. Keep project paths and media internals out of generated processor source. A corrected request starts fresh. A host capture alone never starts playback.

## Risks and verification

Use disposable files for allowed and missing paths, spaces, out-of-root references, replacement, invalid formats, revocation and cancellation. No atomic filesystem snapshot is promised. Later activation must use only the captured bytes, check owner, revision and playback state and release staged files through their owning session. The preparation API can be removed independently before integration.

## UI scope

No visible change. No file picker or new automatic scan.

## Constitution and license review

Original Rust host code and generated WAV fixtures, using existing dependencies and filesystem services. No bundled media, new license, packaging or Node change.
