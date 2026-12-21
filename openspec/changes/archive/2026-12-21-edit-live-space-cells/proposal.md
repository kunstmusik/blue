## Why

Independent local clipboards prevent moving a phrase between editors.

## What Changes

- Support shared single-object clipboard actions and typed Live Space cell edits with fresh identities and reset trigger state.
- Check stale menus, drafts, replacement, undo, reload and object restrictions.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `desktop-workbench` — Live Space authoring and Score clipboard.

## Impact

Keep existing playback qualification. Unimplemented editors or unsupported types must be identified. Never silently replace the original during copy.
