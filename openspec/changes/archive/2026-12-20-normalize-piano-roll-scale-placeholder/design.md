## Context

At `2f004612a` native Rust and Node WASM stop at `soundObject[11]/scale[2]` in `fixtures/smoke-test.blue`. Removing the empty first scale in memory makes the same project load. The [compatibility record](../../../specs/116-xml-compatibility-contracts/sound-library-evidence.md) identifies SL-H10 as a historical TypeScript writer defect. Electron's [PianoRoll reader](../../../packages/blue-data/src/sound-objects/piano-roll.ts) defines the safe exception. Java Blue `3ca3f405` reads scale elements in order and emits one.

## Goals / Non-Goals

Load the original file unchanged and retain the complete nonempty scale. Keep single-scale defaults, other scale owners and all write formats unchanged.

## Decisions

- Delegate scale cardinality to the shared PianoRoll reader after the outer member check. The same code handles projects, nested objects, disk, library and BlueShare resources without a project version.
- For exactly two scales, require no attributes, children or significant text on the first and at least one child on the second. Use the same whitespace rules as Electron. Warn at the original first path before passing the second element to normal scale validation. Retain that warning if validation fails. Reject other duplicates at the second path.
- Exercise the original in the read-only corpus check outside the example counts. Use focused synthetic tunings to detect fallback to defaults and to compare CSD, diagnostics, canonical saves and reloads.

## Risks / Trade-offs

Accepting arbitrary duplicate scales could silently discard authored tuning. Cover reversed, conflicting, empty, malformed and excessive inputs, failed document replacement and repeated reload. Reverting the reader restores the prior rejection. No persistent schema or data migration is needed.

## UI scope

No visible change. This change concerns portable XML loading and its existing diagnostic surface.

## Constitution and license review

Reviewed serialization ownership, atomic publication, host isolation and regression evidence before and after design. Original Rust and tests stay in the existing GPL-3.0-or-later workspace with the Blue data MIT notice preserved. Read the repository fixture in place. Java serves as a behavioral reference. No new dependencies, notices, assets or packaging changes.
