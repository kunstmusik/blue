## Context

Electron packages/blue-app/src/main/live-mixer-reconciliation.ts rebases placement by stable identity. Its csd-mixer-codegen.ts evaluates Sends in authored order. Rust already builds ordered rows but limits new manual controls to Master Post.

## Goals and limits

Prove moving a gain across a Send on a source Pre chain in ordinary Score playback starting with an empty rack. Keep Master last, source and Send identities, unchanged owners and the same engine pass. Preserve unsupported profiles, startup writers and private UDO restrictions.

## Decisions

Separate validation of the physical site and Send offset from ownership. Validate prior and proposed rows against the corresponding graph. Retain tokens, ordered bindings, bypass and values on a pure move. Include placement when deciding if a revision is a no-op. Reject mismatched owners, invalid positions and unsupported layouts. Adopt all rows on one receipt. Stop on unresolved publication and reject stale callbacks. Reverting admission to Master Post restores the earlier scope.

## Verification and risks

Compare dry and sent contributions for a held signal, before and after moving a gain. Test Undo, Redo, previews after moving, disabled Sends, rejection and rollback. Inspect real stereo samples separately from simulated receipts and typed setup.

## UI scope

No visible change. Verify existing desktop routing and history with the current Mixer controls. Existing visual styling is unchanged. Distinguish typed operations from simulated pointer input.

## Constitution and license review

Original Rust in existing GPL-3.0-or-later components, no added dependencies or copied material. No changes to notices, platform APIs, Node, packaging or permissions.
