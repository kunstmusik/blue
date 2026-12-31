## Context

Electron packages/blue-app/src/main/live-orchestra-reconciliation.ts and the native OrchestraRevisionProtocol.h reserve a vacant target before a move. Startup logical target lists and private banks must agree. The target number is not a durable owner key.

## Decisions

Reserve one eligible empty destination for a specific original dry assignment. Require a validated, stable writer and owner identity. Use one native transition to withdraw and install the confirmed body without applying unpublished text. A subsequent revision must use the retained owner key. Refuse ambiguous event rebinding, changed topology, stale history and unproven destinations. Keep normal single and multi-target startup independent of this opt-in reservation.

## Risks and verification

Test owner, route, reservation and stale-history rejection for forward and reverse moves. Exercise a held peer and old source, a new attack and rejection of the departed target in a paced silent capture. Distinguish simulated checks, real silent engine captures and any unavailable hardware or platform evidence.

## UI scope

No visible change. This change concerns compiler or host behavior and its tests.

## Constitution and license review

Original Rust and tests under existing terms. No new dependencies, assets, native services or grants.
