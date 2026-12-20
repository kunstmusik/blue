## Why

Existing Blue libraries need a safe path in and out of the shared store. A failed migration, damaged database or conflicting update must leave recoverable material.

## What Changes

Add guarded import and export, conflict handling and explicit recovery from the Libraries panel using Electron’s formats, repositories and recovery state.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `desktop-workbench` covers library exchange and recovery.

## Impact

Desktop helper and typed Rust host operations, GPUI dialogs and commands. No new database format. Exercise destructive cases only on disposable copies.
