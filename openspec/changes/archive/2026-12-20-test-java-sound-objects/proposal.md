## Why

The existing generated Score dialog cannot preview Python or Clojure notes.

## What Changes

- Use current draft source and On Load settings without editing the project or starting audio.
- Cancel stale results on a competing draft, presentation change, selection or dismissal.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `desktop-workbench` — Java placement test preview.

## Impact

Preserve existing contracts outside this scope. Keep host I/O and lifecycle in the host and preserve cancellation and failure diagnostics.
