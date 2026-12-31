## Why

The private host engine worker now serves Windows as well as Unix. Its old module name obscures that shared ownership. Windows CI and the scripted host test peer also name individual tests under that path.

## What Changes

- Name the shared worker session. Put platform-specific child, diagnostics and launch identity helpers in private platform modules.
- Update the scripted peer selector, three named Windows checks, their workflow assertions and current documentation references. Map the old test prefix to the new one.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

None. Phase 368 is an internal rename and source reorganization.

## Impact

The Rust host keeps its public engine API, transport defaults and permission model. No executable options, wire messages, public exports, installer schedules or dependency changes.
