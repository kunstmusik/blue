## Why

The project owner opened an example project and got a list dialog instead of a file selector. Electron copies its examples to a folder that the user can write to and opens a file selector there. GPUI opens an unsaved draft that reads its audio files from the application. Saving the draft elsewhere leaves those files behind. GPUI also lacks the 36 examples in `pieces`.

## What Changes

- Copy the examples to a folder in Blue's application data and choose one with the system file selector.
- Open the copied file as an ordinary project that can be saved.
- Offer new and changed examples after an update of Blue without replacing the user's changes.
- Bundle the `pieces` examples with their license notices.

## Capabilities

### New Capabilities

- None.

### Modified Capabilities

- `desktop-workbench`: Example projects open from the user's own copy.

## Impact

- `apps/blue-gpui/src/workbench/files*`, `apps/blue-gpui/src/project/session.rs`, `apps/blue-gpui/assets/examples.txt`, the bundling script, notices and packaging checks
- A larger package, because `pieces` is added
- A file selector that starts in a given folder. GPUI has none, so the design proposes the `rfd` package, which needs approval.
- No XML or C++ change
