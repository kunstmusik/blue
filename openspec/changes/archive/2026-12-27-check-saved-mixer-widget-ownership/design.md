## Context

Phase 306e exercises Duplicate on a running Score. Electron packages/blue-app/src/main/live-mixer-reconciliation.ts resolves controls in the context of each processor. A manually constructed pair of saved owners provides a different test from copying a widget in the editor.

## Goals and limits

Confirm independent compiled targets with the same local widget ID across effect owners. Keep duplicate IDs within a single interface subject to normal loader validation. This check covers the generated live plan and changes proposed to the host. It does not establish audible behavior.

## Decisions

Use the existing saved gain study, canonicalize and reopen it, then identify the two effects and addressable channels. Reject swapped owner and parameter combinations. Edit both, inspect live updates and reverse them in order. Compare the final canonical document. Reuse the saved XML construction with the existing reorder case. Reverting the extra verification leaves runtime behavior intact.

## Verification and risks

Ensure each live delta includes exactly the intended owner, parameter, value and channel. A combined stereo output alone could hide swapped writers because multiplication commutes.

## UI scope

No visible change. This is a portable model check using typed edits.

## Constitution and license review

Original tests using an existing GPL-3.0-or-later Blue fixture. No new dependencies, notices, Node boundary, packaging or platform changes.
