## Why

At 300% zoom the bottom group displayed the Output label over Clojure REPL content. Choosing Clojure REPL again left the selected label offscreen.

## What Changes

- Reveal the active dock tab on app zoom and explicit panel activation, including a repeated Window command.
- Keep manual scrolling stable on ordinary redraws and preserve independent group positions.

## Capabilities

### New Capabilities

### Modified Capabilities

- `desktop-workbench`: extend the existing dock overflow reveal rules.

## Impact

Only the Rust workbench tab strip and its tests change. No new dependencies or persisted state.
