## Why

A three-beat span at beat 3.75 can stay three beats after changing meter but save as three beats where Electron saves one bar. Those representations have different meaning if reused under a different meter.

## What Changes

Keep the onset meter when its encoded duration round-trips. If it fails, try the first meter before reusing a historical coordinate. Reject changes that would shift authored timing.

## Capabilities

### Modified Capabilities

- `project-editing` — Define the order of span encoding during a meter edit.

## Impact

The portable Score timing edit affects native playback projects and WASM documents. No change to file loading, untouched documents, controls, transports, grants, or API shape.
