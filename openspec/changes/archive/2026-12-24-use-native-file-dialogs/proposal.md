## Why

GPUI's open dialog has no starting folder and no file type filter. Blue has 28 file dialogs, and its open dialogs show every file and start wherever the system chooses. Electron filters its dialogs by type. The project owner asked for the same dialogs everywhere and approved the `rfd` package for them on 2026-12-23.

## What Changes

- Open every file and folder dialog through one module that uses `rfd`.
- Offer the file types that Electron offers.
- Start in a useful folder.

## Capabilities

### New Capabilities

- None.

### Modified Capabilities

- `desktop-workbench`: File dialogs with types and a starting folder.

## Impact

- A new `apps/blue-gpui/src/file_dialog.rs` and the 28 callers
- New dependency `rfd` 0.18.0 (MIT), with its inventory, notice and packaging check
- No XML or C++ change
