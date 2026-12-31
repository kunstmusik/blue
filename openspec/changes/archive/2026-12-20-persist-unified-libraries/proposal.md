## Why

Composers already have user libraries in Electron. Both desktops must open and update the same profile and respect the same migration decisions.

## What Changes

Expose the existing SQLite repository and legacy importer through a bundled, headless storage helper. Add a native Rust client with typed profile paths and errors. Protect cross-process initialization and prove bidirectional reads and writes with disposable profiles.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `desktop-workbench` covers shared user library persistence.

## Impact

The desktop host, shared Electron repository startup, tooling and library storage are affected. Project history, project execution policy, standalone Cargo builds and Electron release defaults remain unchanged.
