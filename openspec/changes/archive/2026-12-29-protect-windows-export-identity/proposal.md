## Why

Windows composers can replace an output directory during rendering or an instrument after confirming export. A matching path, size and timestamp do not establish identity.

## What Changes

Pin Windows file identities through final publication checks. Protect staged CSD and instrument files on every desktop during cancellation and publication. Require named Windows tests of conflicting exports and managed recording cleanup.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `desktop-workbench` protects disk render, CSD and instrument exports against observed substitutions.
- `host-execution` preserves foreign and sharing-protected files during managed cleanup.

## Impact

The Rust desktop and blue-host share an existing Windows adapter. No dependency, file format, grant or packaging changes.
