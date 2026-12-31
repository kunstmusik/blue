## Why

Set Subjective Time to Objective Time cannot currently measure a selected PolyObject containing a script, even when the owner already granted the project its matching runtime. The ordinary edit has no host. An asynchronous replacement must preserve the whole selection if any measurement fails or the editor moves on.

## What Changes

- Keep direct measurement for portable projects. Prepare authorized PolyObject durations off the UI thread on an explicit command, with no new permission or External execution.
- Publish all changed coordinates once through project history. Reject stale, failed, cancelled and empty results. Store exact coordinates for undo and redo.
- Compare the existing Score workflow with Electron using controlled requests and synthetic results.

## Capabilities

### New Capabilities

- `project-editing` — Snapshot-bound duration preparation with a caller-provided host.
- `desktop-workbench` — Authorization and retirement of the Score duration request.

## Impact

Affects the portable Rust model, its native tests and the GPUI Score command. The native ProjectOperation enum gains a prepared variant. The host-free wire patch, JS and WASM APIs, authored XML and release defaults stay compatible.
