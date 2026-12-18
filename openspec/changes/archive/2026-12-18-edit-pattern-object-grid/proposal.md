# Edit placed PatternObject grids

## Why

The score can load and generate the bundled PatternObject composition but cannot change its rhythm. Use that working path to prove real notes change across the desktop, native Rust and WASM hosts.

## What Changes

- Allow one reversible paint stroke or row mute on the selected PatternObject. Preserve its placement, names, score, time units, row order, solo and unrelated data.
- Show the pattern in the existing score editor with Electron's beat ruler, row list, grid and selected pattern score preview. Reuse the common inspector.
- Compare the real example's XML and realtime and disk CSD after edits and reload against live TypeScript. No new script hosts or project migrations.

## Capabilities

### Modified Capabilities

- `project-editing` — Add document-scoped typed pattern grid edits and their portable bindings.
- `desktop-workbench` — Activate the grid for a placed PatternObject and settle selection, history and playback safely.

## Impact

Affects the portable document, JS and WASM adapters, parity tests, the GPUI workbench and capability evidence. The example is an input only. No new dependencies or external execution.
