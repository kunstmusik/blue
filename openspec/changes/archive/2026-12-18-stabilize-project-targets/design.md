## Context

Electron at `8c5fb47b6` uses `packages/blue-app/src/main/project-session.ts` and `project-history.ts` for document and history transitions.

## Goals / Non-Goals

Assign document-local keys for authored placements, containers and instrument assignments. Project the timeline and text targets from the same ordering, preserving wire shapes. Keep runtime keys out of XML.

## Decisions

Store keys outside BlueData. Allocate once per loaded document and keep the allocation frontier outside undo. Share identity across text edits, instruments and placements. A placement may refer to another definition without sharing that definition’s identity.

## Risks / Trade-offs

A key cannot be derived from a mutable name or slot. Reject unknown, wrong-kind and foreign targets. Preserve the legacy detached projection for existing consumers.

## Constitution and license review

Retain one canonical document, reversible history, host-owned I/O and explicit execution. Original code and Blue reference behavior stay in the GPL-3.0-or-later scope with existing notices. No new dependencies, format migrations or runtime permissions.
