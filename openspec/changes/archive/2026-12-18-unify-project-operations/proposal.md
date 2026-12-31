# Atomic changes and trusted history travel

## Why

Editing text and transport follows separate paths today. A stale operation or an invalid target must have the same outcome throughout the project.

## What Changes

Validate a typed operation at the requested revision and publish a single inverse and change description. Keep the existing Rust and WASM adapters, including the raw equal-value behavior. Desktop no-ops preserve redo and playback.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `project-editing` covers atomic changes and trusted history travel.

## Impact

Blue-owned GPL-3.0-or-later work using the current Electron reference and existing dependencies. Keep the MIT data notice, XML compatibility, engine isolation, Java opt-in and release defaults.
