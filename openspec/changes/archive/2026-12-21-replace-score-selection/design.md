## Context

Users need to replace selected content without losing timing or collapsing vertical gaps.

## Goals / Non-Goals

Support replacement from a single SoundObject in the clipboard and paste multiple compatible entries as one PolyObject. Test detached content, nonadjacent layers, incompatible destinations, references, fresh descendant identities and exact replay.

## Electron UI reference

At f22daf764 use packages/blue-app/src/renderer/components/workbench/panels/score/layer-groups/ScoreTimeCanvasContextMenus.tsx and ScoreTimeCanvas.tsx for command placement and eligibility. The Phase 121 dark Score menu screenshot baseline at 1200×768 (100% zoom) and 900×650 (120%) on a 2× display shows conversion before alignment and time commands. Capture the updated GPUI menu at both sizes. Preserve disabled states where possible, document host-dependent commands and differences for unsupported Track destinations.

## Decisions

Prepare all replacement objects and allocate their identities before detaching destinations. Retain original slot and interleaved Track position for undo. Use the copied row offsets, even after the user changes views. AudioClip excerpt replacement requires its own typed operation and separate media evidence.

## Risks / Trade-offs

Single buffer entry — When one entry replaces several valid targets, all destinations retain their timing with independent replacement branches in one undo step.

Grouped paste — When the source rows have a gap, the pasted group preserves that gap and relative starts.

Invalid payload — When the destination does not accept the content or an identity reference cannot be resolved, no existing object is removed.

## Constitution and license review

Original work in the existing GPL-3.0-or-later scope. No new runtime, build or packaging dependencies, helper operations, Node launches or assets. Existing notices apply.
