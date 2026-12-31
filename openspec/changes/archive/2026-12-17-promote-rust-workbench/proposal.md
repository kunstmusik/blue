## Why

The initial Rust port now has a shared native and WASM model, an editor and an engine path. Maintaining a second demo and a separate sequence of porting notes makes it hard to tell what works. The owner selected Rust for new development and Electron maintenance on this branch.

## What Changes

- Promote one GPUI desktop app, retaining the working editor, real project path and existing engine. Retire simulated project displays.
- Use OpenSpec for current behavior, change tracking, governance and future work. Preserve earlier Electron evidence and checks in place.
- Keep quick local Rust commands, add an example compatibility inventory and separate portable and GPUI CI jobs.

## Capabilities

### New Capabilities

- `rust-development` covers workspace ownership, verification and read-only compatibility reporting.

## Impact

Affects contributors, tooling, CI and repository layout. The shipped application, release jobs, file format and engine stay in place. Initial review identified existing GPL, Blue data MIT, BlueX7 Apache and third-party engine and editor obligations. Generated OpenSpec skills require an MIT notice.
