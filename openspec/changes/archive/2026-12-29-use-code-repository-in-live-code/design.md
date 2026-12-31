## Electron UI reference

Compare `packages/blue-app/src/renderer/components/workbench/panels/blue-live/LiveCodeTab.tsx` at `1b733fb30`.

Use the Live Code Csound editor context menu as the capture reference. It puts repository commands beside the existing text-editing actions. Reuse the established GPUI Csound context menu and native popup styling.

## Design

Electron LiveCodeTab uses SelectedCodeEditor for its context menu. Capture or compare the menu order and editor at corresponding conditions. GPUI borrows the existing shared menu, capture and insertion. Check the originating draft, owner, window and revision before adding or inserting. Insertion is one local editor undo step and project Apply owns publication.

## Constitution and license review

Existing source license and dependencies. No new assets, runtime, packaging or production Node requirements.
