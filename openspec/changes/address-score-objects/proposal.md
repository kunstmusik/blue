## Why

The initial editor targets only the first GenericScore. Composers need to select and edit the intended object without accidentally changing another score after a selection change or undo.

## What Changes

- Phase 6 adds document-local target identities, revision checks and typed score operations. Use a real selection and text editor to exercise the full edit, save and playback path.
- Establish scalable layout and hit testing before Phase 6.5 application zoom. Defer the full timeline and additional editors.

## Capabilities

### Modified Capabilities

- `project-editing` extends history-safe editing to multiple addressable GenericScore objects.

## Impact

Portable document projections, native and WASM consumers, GPUI session, tests. Keep the original project format and Electron release path. The initial review expects original GPL code, existing dependencies and behavioral comparisons to Java and TypeScript.
