## Why

Local UDO names alone cannot explain a signature or insert saved source.

## What Changes

- Extend scoped editor completion, show contextual help and offer saved snippet insertion without losing local undo.
- Check lexical context, stale targets, multiline replacement, composition and keyboard use. Keep catalog provenance explicit.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `desktop-workbench` — Csound completion, help and custom insertion.

## Impact

Use existing editor services and the read-only repository path. Keep builtin catalog import, manual licensing and repository migration independent.
