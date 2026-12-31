## Why

Desktop Python scores using personal modules cannot import them through an authorized helper. Electron supplies a second import root and the Rust host supplies only the packaged one.

## What Changes

Add an optional full folder path to Program Settings → Scripts. Capture it when opening a project and pass it to the existing Java helper only on authorized use. Leave the field empty by default.

## Capabilities

### Modified Capabilities

- `desktop-workbench` — Configure an optional Jython user library without changing grants.

## Impact

GPUI settings and project activation, blue-host Java session initialization and Blue Live interpreter reuse. No changes to project XML, Java, WASM or distribution.
