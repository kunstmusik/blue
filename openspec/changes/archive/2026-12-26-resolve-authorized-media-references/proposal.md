# Proposal

## Why

Phase 230l addresses missing files when a composition uses local file URIs, an explicit media folder or names found through SFDIR. The current host joins every reference to the selected audio root.

## What Changes

- Resolve authored references through a shared, grant-limited native search.
- Supply the project location and media folder to desktop probes and workers.
- Preserve the original text until an explicit, undoable relink.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `host-execution` — consistent local media resolution within one explicit folder grant.

## Impact

blue-host, GPUI audio workers and focused tests. No additional grants, UI, dependencies, model, XML or WASM API changes.
