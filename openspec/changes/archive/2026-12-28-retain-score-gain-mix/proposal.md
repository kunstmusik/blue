## Why

On the ordinary Score an independently muted strip or changed fader can prevent curve replacement. A composer should be able to edit a sounding gain under mute, then reopen the channel without restoring an earlier level.

## What Changes

- Qualify curve-only changes against the acknowledged gain while preserving independent gate and level state.
- Keep installation, switch authority, manual controls and broader topology restrictions unchanged.
- Test the desktop and host paths with guards for deferred edits, cancellation, stale ownership and Undo.

## Capabilities

### Modified Capabilities

- `host-execution` — Preserve independently controlled gain and gate state during curve-only updates.

## Impact

Rust model, ordinary Score host and desktop queue. Existing controls, project format, engine protocol and grants remain unchanged.
