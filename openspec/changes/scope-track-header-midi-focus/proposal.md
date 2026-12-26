## Why

The existing timeline.rs row_focus capture runs on the parent before child controls. Electron distinguishes header background, buttons and the instrument button. A gate click can otherwise redirect a musician’s next note.

## What Changes

Keep focus on eligible header presses and the explicit instrument control. Exclude child actions, preserve canvas routing, and verify held-note ownership separately from layer selection.

## Capabilities

### Modified Capabilities

- `desktop-workbench` — Focused MIDI routing will distinguish Track header selection, explicit instrument focus and independent child controls.

## Impact

Phase 202c affects the GPUI desktop workflow. Existing project XML stays compatible. No new dependency, permission or distribution change is proposed.
