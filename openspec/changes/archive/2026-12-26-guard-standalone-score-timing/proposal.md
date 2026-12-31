## Why

A Score placement at bar two in 3/4 resolves to beat three. Its standalone XML can pass validation yet start at beat four on a default 4/4 timeline. A nested phrase can move even if the outer placement uses beats.

## What Changes

- Check authored timing against the standalone reader before offering a destination. Reject invalid or shifted timing, with a diagnostic in the existing warning prompt.
- Keep the authored units when they resolve to the same beats. Preserve source XML, history and project-local transfers.

## Capabilities

### Modified Capabilities

- `desktop-workbench` — Protect standalone Score XML publication from valid but shifted timing.

## Impact

The native blue-data model supplies a file-specific preflight for GPUI. Existing clipboard, portable XML, Java, WASM and TypeScript contracts remain unchanged. This change adds no conversion command or file format.
