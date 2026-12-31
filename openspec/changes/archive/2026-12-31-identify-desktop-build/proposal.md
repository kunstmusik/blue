## Why

Different Blue desktop binaries can share a version. Users need the source revision when reporting issues from the app or a terminal.

## What Changes

Show a short Git commit in About Blue and emit matching build details once on normal launch. Keep machine-readable invocations quiet and allow builds without Git.

## Capabilities

### Modified Capabilities

- `desktop-workbench` — identify the running desktop build.

## Impact

Rust desktop build, About window and normal startup only. No project data, runtime services or release identity changes.
