## Context

Electron at `8c5fb47b6` uses `packages/blue-app/src/main/project-session.ts` and `project-history.ts` for document and history transitions.

## Goals / Non-Goals

Validate a typed operation at the requested revision and publish a single inverse and change description. Keep the existing Rust and WASM adapters, including the raw equal-value behavior. Desktop no-ops preserve redo and playback.

## Decisions

Use a typed operation entry point over the existing document. Validate the base before comparing content. Prepare the prior state, apply once and advance the revision exactly once. Only the active history step can replay its private inverse against a later revision. Keep the current public text and transport patch shapes.

## Risks / Trade-offs

Legacy equal-value requests still advance revision. Desktop actions that change nothing must retain the redo stack. Failed operations keep all document and history state intact.

## Constitution and license review

Retain one canonical document, reversible history, host-owned I/O and explicit execution. Original code and Blue reference behavior stay in the GPL-3.0-or-later scope with existing notices. No new dependencies, format migrations or runtime permissions.
