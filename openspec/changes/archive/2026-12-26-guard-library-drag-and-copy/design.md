## Context

The user library tree can display a row before its saved payload is ready. Hover currently prepares a transfer on a worker. A drag without a prepared item needs immediate feedback. Copy needs its own completion even if another row becomes ready first.

## Electron UI reference

At 41cbe5407, packages/blue-app/src/renderer/components/workbench/panels/LibrariesPanel.tsx places search, type filter and actions above a black scrolling area. In packages/blue-app/src/renderer/components/libraries/LibraryTree.tsx the Body rows use a 28-unit minimum height, 14-unit indentation per level, selection fill, focus ring and accent drop outline. LibraryContextMenu.tsx offers Duplicate, Cut, Copy and Paste for a user effect, with unavailable Paste disabled.

Baseline captures at a0ccfb95c with the effect knob changes. The isolated muted Electron application used a disposable copy of mixer-insert-study.blue on macOS with a new user library. An imported and duplicated Gain effect gave two identical labels. The first row was selected by node identity. The packaged renderer revision is unknown. Dark 2× captures at 1200 × 768 at 100% and 900 × 650 at 120% showed a black tree, light row text and a blue selection. Pressing Copy used the popup below Duplicate and Cut. Paste was dimmed. Simulated DOM drag starts on the same saved row before and after selection were accepted. Ending without a drop reported Drag cancelled. There was no native drag image or forced read delay. Match these views in GPUI and also exercise an intentionally delayed worker. The Rust source must not block the UI waiting for data.

Electron library-drag-drop.ts starts a main-process session at dragstart using the key and revision. The native drag carries a descriptor. packages/blue-app/src/renderer/stores/library-store.ts captures a revisioned clipboard reference and checks competing clipboard actions. GPUI instead uses a detached saved value. It refuses a drag that starts before the value is ready, since waiting for SQLite on the UI thread or completing a drop later would make publication unpredictable. Electron has no equivalent cold-drag prompt.

Reuse the 28-unit rows, existing disclosure icons, tree focus and command enablement. Keep Body 13/16 regular text in the 26-unit drag preview with 8-unit horizontal padding, sidebar fill and focus border. Keep retry instructions readable within its 240-unit maximum width. Show Copy progress in the existing muted status area above the tree without moving keyboard focus. Use the existing error area for a failed Copy. Check constrained widths and zoom.

## Ownership and transitions

- In apps/blue-gpui/src/workbench/libraries/organization.rs the panel owns the prepared item. Hover reads through the existing worker. Only the current request for the same store, revision and item may prepare a supported, nonempty payload with resolved dependencies. Returning to the first row after hovering another starts a distinct request. Hover cannot publish a clipboard value.
- In library_transfer.rs resolve the gesture once at drag start. A missing value yields retry or Copy guidance. A pending source draft requires save or revert. A ready gesture displays the item name. Recheck source lifetime, drafts and destination eligibility at use, including a drop back into Libraries. Avoid borrowing a panel again while updating it. Rejection, Escape and release outside a target produce no edit.
- In libraries.rs and its presentation callbacks retire stale requests and drag authority on source invalidation. Hiding or moving a source pane can leave its worker alive. A hidden or retired source must not supply a delayed drop or an obsolete Copy. Check the owning frame and current row before accepting old callbacks. Refresh, failure, a store change or a new source draft must prevent use of stale values.
- Copy uses the prepared item when safe. Otherwise reserve the shared clipboard generation, mask older local values and read the requested row independently of later hover. Escape while pending, invalidation or a newer clipboard operation prevents the old reply from publishing. Clear pending feedback and keep failure actionable. A completed copy remains independent through a later refresh. Only explicit paste or a valid drop reaches the existing destination command.

A same-profile GPUI notification announces known SQLite writes. Retire pending transfers and previews before refreshing idle browsers. Leave a mounted editor, an active rename or confirmation and completed independent clipboard values intact. Another process's write becomes observable on a subsequent checked read. A changed snapshot invalidates transfers even if the requested row is no longer selected. Ordinary version changes and transfer failures do not enter recovery. Intercept unmodified Escape only for the lifetime of a drag in its source frame. An asynchronous tree preview does not request keyboard focus. Choosing the Library Item panel explicitly sends shortcuts to the editor.

## Verification limits

Gate disposable SQLite replies at the UI boundary. Calling hover and drag-start handlers directly proves ordering and guard decisions. Simulated keyboard events exercise command routing. Neither proves physical pointer dispatch, native drag imagery or cross-window delivery. Exercise actual row handlers and compatible and incompatible drops where available. Record manual and platform gaps separately for macOS, Linux and Windows.

## Constitution and license review

Original GPUI work under GPL-3.0-or-later. Electron supplies behavioral and visual references only. Preserve existing notices. No new runtime, build or packaging dependencies, assets, platform bindings, helper operations, Node requirements or production TypeScript imports. Native storage owns reads. Existing project commands own history. Recheck these boundaries after integration.
