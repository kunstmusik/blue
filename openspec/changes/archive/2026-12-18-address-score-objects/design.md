## Context

A title and the first score can already be edited. Multiple targets require an explicit selection, a way to detect stale drafts and a tested save and playback lifecycle. This work can proceed on supported fixtures alongside the XML migrations.

## Decisions

- Let the Rust document issue opaque, document-local identities. Bind a patch to its originating document, target and revision. Keep identity through undo and redo. Invalidate old handles on replacement. Do not serialize session identifiers into project XML. Preserve the existing convenience call for the first object by resolving it through the same path.
- Keep one draft in the GPUI session. An unresolved draft must be applied or explicitly discarded before changing targets. Cancellation preserves the draft, its target and focus. Validate edits before history preparation. A commit invalidates playback, updates the view and regenerates CSD once.
- Size new text, controls and spacing in rem. Provide one conversion for design dimensions needed by pixel-only APIs. Derive hit testing and painting from the same resolved bounds and test at two rem baselines. Reserve device hairlines intentionally. Keep local magnification independent.

## Sequence and risks

Finish both Phase 6 changes before implementing [application zoom](../../../specs/project-editing/evidence.md#verification) in Phase 6.5. Exercise selection, zoom, save, reopen, undo and playback together before expanding the score timeline. Prioritize the remaining Score workflows, then Orchestra and Mixer. Propose each separately against observed gaps. Avoid creating standalone plans for unverified features.

## Constitution review

Keep durable changes in the existing history path and selection in the session. Validate canonical XML and CSD on all three hosts. Use the existing MIT attribution for any Blue data adaptations and check dependency notices before implementation. No Java source, new persistence format or additional runtime is proposed.
