## Context

The normal Clip refresh matches a number and stable assignment key. Phase 316j reserves a vacant number for one specific owner on an opt-in bank.

## Decisions

Validate a derived graph against the original bank, document and target identity. Leave the old graph immutable. Never rewrite unchanged authored notes to a new number or automatically rebind a new owner by matching text. Test both directions.

## Risks and verification

Cover typed Clip changes, stale ownership and immutable baseline graph in the portable compiler. Use a document-backed refresh in a guarded host playback test with a held sibling. Distinguish simulated checks, real silent engine captures and any unavailable hardware or platform evidence.

## UI scope

No visible change. This change concerns compiler or host behavior and its tests.

## Constitution and license review

Original Rust and tests under existing terms. No new dependencies, assets, native services or grants.
