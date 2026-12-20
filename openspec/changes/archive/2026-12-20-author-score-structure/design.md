# Phase 81.5 — Author a score from New Project

## Context

Use the Electron Score Manager, layer-selection-utils and ScoreTimeCanvasContextMenus as the reference. Check empty and absent score and arrangement inputs against both loaders. Continue tracking the other Add SoundObject types individually.

## Electron UI reference

Inspect `packages/blue-app/src/renderer/components/workbench/panels/score/ScoreManagerDialog.tsx` and `layer-groups/ScoreTimeCanvasContextMenus.tsx` at 08715afa8 and capture New Project, the manager, insertion menus and the resulting rows in Electron on macOS dark 2× at 1200×768 100% and 900×650 120% before changing the GPUI views. Match the two lists, group options, ordering controls and confirmation flow, and compare the same states after implementation.

## Decisions

Extend typed structure operations and the existing keyed walk. Give created objects their Electron defaults, allocate keys for the entire subtree once, preserve identity and relative order on moves and retain exact keys for deletion undo. Validate on the current revision before any change. Keep protected, linked and unsupported removals explicit. Never silently disconnect automation, tracks or mixer channels. Test cancellation, absent targets and redo on rejection.

Route manager intents through Workbench, with selection bound to the document and keys. Revalidate the owning window, draft, revision and target after a prompt. Refresh only affected projections. Restore a valid selection and navigation after undo or deletion. Authored timings use the existing coordinate conversions.

## Reference and decisions after comparison

The Electron 3.0.0-beta.7 build at de8c8f6660cfb had identical score and Blue Data sources to 08715afa8. The baseline covered 23 states per viewport before implementation, including a blank Track, manager, group creation, rename, confirmation, nested context menus and reopen. The desktop starts blank for both Welcome and File → New. Keep samples/Untitled.blue available for the explicit starter. Use the same NewProject.blue fixture to exercise the full first-instrument and score path.

Electron couples Track audio mute to provisioned mixer strips. Until the editor can create those strips transactionally the blank project uses event mute and starts with the mixer off. Guard adding unlinked Tracks in audio mode, including when the mixer is bypassed. Protect clip cells, linked strips and automation in active and stored subtrees. Do not attach a new object through a stale parent key. A menu belongs to one frame, revision, navigation path and selection. Score Manager owns its rename buffer and blocks competing publication while dirty. Escape cancels. Removing a last layer offers deletion of its group as one reversible operation.

## Risks / Trade-offs

Track groups have external identities. Verify creation and removal against the mixer and reject unrepresentable changes. Explicitly record differences for unsupported group operations. Later phases own tempo, meter and disk export. Keep the end-to-end acceptance open for those steps.

## Constitution and license review

Original code in existing GPL-3.0-or-later Rust scopes. Use existing TypeScript and Electron as behavior and style references. No new dependency or third-party asset planned.
