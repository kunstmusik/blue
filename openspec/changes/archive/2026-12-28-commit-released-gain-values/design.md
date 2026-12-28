## Context

Electron engine-bridge.ts restores manual control separately from relinquishing automation. Rust has a private pair after release. It cannot reuse ordinary manual gain writes because an active automation definition drives the amount each block.

## Decisions

Require the current acknowledged released owner and a dedicated fixed amount comparison. Both old and new controls are manual and their retained curves, original clock, placement, raw switches and knob identities must agree. Only the fixed amount can differ. Use one update of the flat amount curve with the same clock and alias checks as mode changes. Renew the receipt without a wire write for exact newer matches. Validate before replacing the sounding owner. The dedicated path must not switch modes.

## Risks and verification

Test automatic, moved, replaced or stale targets, changed retained points, unrelated switches and refused or uncertain replies. Verify an amount edit, Undo and Redo and restoration of automation against the same held voice using a null capture. Keep rejections out of generic writer and preview paths. No new permission. Roll back by deferring scalar edits to Play.

## UI scope

No visible change. Desktop gesture dispatch and preview are independent later changes.

## Constitution and license review

Original Rust in current GPL scopes with existing fixtures. No dependency, third-party asset, new Node service, package or platform change.
