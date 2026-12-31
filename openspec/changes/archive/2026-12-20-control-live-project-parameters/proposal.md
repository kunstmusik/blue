# Phase 72 — Live manual controls and mixer gates

## Why

Composers need to hear an existing fader, pan, effect, instrument or Send control while the project plays. Linked mute and solo also need to apply coherently across Score and Mixer. These actions currently take effect through replay.

## What Changes

- Publish compatible manual gestures to the active project server using the performance’s compiled bindings. Include the existing supported numeric controls and the gate vector for linked mute and solo.
- Present the canonical value and reflect ordered confirmation and recoverable failures in the existing controls and Output. Apply one typed history entry per completed gesture and restore the committed value on cancellation.
- Refuse writes to controls owned by automation. Edits requiring new bindings, processing or routing use explicit replay. Live lane editing is covered by `reconcile-live-automation`.

## Capabilities

### Modified Capabilities

- `desktop-workbench` — Apply compatible manual parameters and linked gates during project playback with run-scoped confirmation and recovery.
- `project-editing` — Admit verified manual controls and Mixer gates through committed history while the compatible run stays active.

## Impact

Phase 72 depends on `play-projects-on-engine-server`. It affects GPUI Player, Mixer, effect and instrument controls, timeline layer gates and host request tests. It uses the versioned native engine control, ordered gate and state contracts. Disk generation and .blue XML require no new fields.
