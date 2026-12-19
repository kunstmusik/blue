# Edit BlueSynthBuilder values and recall presets

## Why

An instrument control must change both its authored value and the correct fixed parameter, without changing the target on sort, consuming a redo on failure or overwriting automation.

## What Changes

- Expose a detached instrument interface with stable widget identifiers, authored geometry, font and color data, bindings, subchannels and preset paths. Keep the data usable by native Rust and JS.
- Submit typed control and preset edits through the revision-bound arrangement operation. Validate ambiguous targets, ranges, resolution, strings, compound values and automation before publication. Support parameter and selection restoration in one inverse.
- Test accepted, cancelled and rejected edits, real preset input, stale targets, dirty state, undo and redo, canonical reload and the next generated CSD. Exercise the wrapper and public types.

## Capabilities

### Modified Capabilities

- `project-editing` — BlueSynthBuilder performance editing.

## Impact

This change adds portable document operations and detached control data for the subsequent desktop editor. The wire additions are optional for existing callers.
