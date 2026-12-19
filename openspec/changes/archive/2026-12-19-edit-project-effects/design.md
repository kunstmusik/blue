# Phase 54 design

## Context

The performance window and definition editor need to change a single insert without retargeting another instance called Gain. A failed definition or cancelled edit must leave saved content, bindings and sound intact.

## UI scope

No visible change. This phase provides a typed model and its bindings for a later editor.

## Decisions

Use `EffectEditorPanel`, `EffectInterfacePanel` and TypeScript Effect as behavioral references. Use the same project identity and chain ordering as mixer edits, preflight updates on an isolated instance and publish only a validated result. Keep the existing effect XML and opcode representation. Reference Java Blue `3ca3f4057`. Effects have no serialized instrument presets. Reject preset commands, preserve unknown-to-the-editor controls and avoid assigning a control to an existing automation target. Verify two Gain instances with separate knob values and the mixer insert study. Audio evidence covers a fresh render only.

## Risks and recovery

Reject stale identity and revision before publication. Discard transient state on cancellation. Replay the accepted change through the same history and invalidate playback. Verify save, reload and competing edits. Keep data intact if any step fails.

## Constitution and license review

Checked ownership, lifecycle and licensing before research and after design. Original GPL-3.0-or-later work with the existing Electron sources and MIT Blue data behavior as references. Keep existing attribution and distribution terms. No external code, dependency, asset or packaging changes.
