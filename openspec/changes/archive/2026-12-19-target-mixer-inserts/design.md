# Phase 52 design

## Context

Two effects with the same name can sit on opposite sides of a fader. An editor needs to keep its target when a neighbor moves, reject a stale command and restore the exact instance on undo.

## UI scope

No visible change. This phase provides a typed model and its bindings for a later editor.

## Decisions

Follow `packages/blue-app/src/shared/project-editor/patch-mixer-bluelive.ts`, the Electron chain menu and the TypeScript Mixer. Index the combined effect and send order independently from XML. Address the channel through the targeted entry, use an insertion slot before removal and preserve the opaque key on replay. Limit moves to one channel until routing checks cover cross-channel changes. Refuse destructive automation loss. The existing mixer and effect XML readers and writers are unchanged. Java Blue reference `3ca3f4057`.

## Risks and recovery

Reject stale identity and revision before publication. Discard transient state on cancellation. Replay the accepted change through the same history and invalidate playback. Verify save, reload and competing edits. Keep data intact if any step fails.

## Constitution and license review

Checked ownership, lifecycle and licensing before research and after design. Original GPL-3.0-or-later work with the existing Electron sources and MIT Blue data behavior as references. Keep existing attribution and distribution terms. No external code, dependency, asset or packaging changes.
