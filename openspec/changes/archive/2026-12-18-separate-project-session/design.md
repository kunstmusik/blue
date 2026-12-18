## Context

Electron at `8c5fb47b6` uses `packages/blue-app/src/main/project-session.ts` and `project-history.ts` for document and history transitions.

## Goals / Non-Goals

Separate project editing, file writes, history and the details panel. Make panel references explicit. Preserve save conflicts, cancellation and playback invalidation across dock changes.

## Decisions

A plain Rust project session owns document mode, revision, generation validity and publication. History owns reversible states. A GPUI editor manages drafts and guarded prompt replies. A separate details panel observes it. Workbench retains named handles for revealing the requested panel and owns the player.

## Risks / Trade-offs

A failed Save may follow an accepted edit. Stop the old player before blocking work and mark the document clean only after publication succeeds. A cancelled or stale response cannot retarget the project.

## Constitution and license review

Retain one canonical document, reversible history, host-owned I/O and explicit execution. Original code and Blue reference behavior stay in the GPL-3.0-or-later scope with existing notices. No new dependencies, format migrations or runtime permissions.
