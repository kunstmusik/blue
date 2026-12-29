## Why

Composers need to reuse snippets while editing the Live Code draft.

## What Changes

Electron LiveCodeTab uses SelectedCodeEditor for its context menu. Capture or compare the menu order and editor at corresponding conditions. GPUI borrows the existing shared menu, capture and insertion. Check the originating draft, owner, window and revision before adding or inserting. Insertion is one local editor undo step and project Apply owns publication.

## Capabilities

- `desktop-workbench`. Use Code Repository in Live Code.
