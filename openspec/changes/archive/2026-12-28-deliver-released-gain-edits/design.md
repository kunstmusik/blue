## Context

Electron checks control ownership around automation changes in engine-bridge.ts. Rust must keep the private control of an inserted processor distinct from the startup manual controls.

## Decisions

Use the existing manual transaction and ordered worker. Admit only the released owner, its unchanged retained curve and an exact amount-only change. Apply to the acknowledged processor on the current pass. A pending mode change must resolve first. Recheck the next change against the accepted state and prevent a refusal from triggering a blind retry. Never borrow the general manual bank. Defer unsupported edits. Preserve document history independently of delivery.

## Risks and verification

Exercise before and after release, rapid Undo, refusal, reassignment and stale owners. Measure real stereo after a committed edit and keyboard history. Keep previews fenced until their own lifecycle is proven. Roll back by deferring amount changes until Play.

## UI scope

No visible change. Use the existing knob and history commands.

## Constitution and license review

Original Rust within the existing GPL desktop scope. No dependency, asset, platform service, Node or permission change.
