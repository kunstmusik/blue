## Why

Copying a clip works only inside the Clips panel. Three dialogs repeat what copy, paste and dragging already do for every other object. The project owner asked on 2026-12-23 to use the shared clipboard instead.

## What Changes

- Paste a copied clip into the Score and Blue Live.
- Remove **Copy to Clips…**, **Copy to…** and **Move to…**.
- Remove **Place in Score…** from single clips. Scenes keep it, and so does dragging a clip onto the Score.
- Replace an occupied slot and delete a scene at once. Undo restores them.

## Capabilities

### New Capabilities

- None.

### Modified Capabilities

- `desktop-workbench`: Clips transfer through the shared clipboard, without destination dialogs or confirmations.

## Impact

- `apps/blue-gpui/src/workbench/{clips,blue_live,timeline,clipboard}` and tests
- `blue-data` gains an audio clip paste operation and its WASM type
- An intentional difference from Electron. No C++, XML or dependency change.
