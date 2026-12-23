## Context

`library_transfer.rs` holds the shared clipboard for resources. A Score object or Blue Live cell already pastes into a Clips slot. Copying a clip fills only the panel's `BinClipboard` and reserves the shared clipboard, so the Score and Blue Live refuse it.

## Decisions

- Copy and Cut on a clip fill the shared clipboard and keep the clip form with its launch mode for pasting into another slot. All describe the same copy and share one generation, so a newer copy replaces every form.
- Pasting a clip into the Score uses the existing Score paste: the pointer or playhead position, snapping, layer rules, fresh identities and one history step. It makes one pass of the clip. Launch mode and repeats belong to Clips and are not carried over.
- An audio clip pastes only on a Track layer. Blue Live offers no Paste for it, because a Live cell cannot hold audio.
- The clipboard stays within its project, as it is today for Score copies.
- The three destination dialogs and their menu entries are removed with the code that only they use. **Place in Score…** remains on scenes because it handles several Tracks, repeats loops to a chosen length and previews collisions. A clip dragged onto the Score still opens it.
- Dropping, moving or pasting onto an occupied slot replaces it, and deleting a scene removes it, without a question. Each is one history step. The edit still checks that the slot holds what the user saw.

These are intentional differences from Electron, which has the dialogs and confirmations. The owner chose them because Undo restores the content.

## Impact

The desktop app changes, and `blue-data` gains one typed operation, an audio clip paste onto a Track layer (`AudioClipEdit::Paste`, also in the WASM types), because the Score clipboard holds only sound objects. A clip snapshot, which stays in its project, may keep an unresolved external tuning. Pasting a library item into Clips still rejects one. A copied clip can also be pasted into the user library, as a Score copy already could, and there the tuning keeps its file name without the file.

## Electron UI reference

- Source: `packages/blue-app/src/renderer/components/workbench/panels/ClipsPanel.tsx`
- Revision: `fff17d9bf`
- Capture baseline: the clip, scene, Score item and Blue Live cell menus in the dark theme at 100% zoom. Only the removed entries differ on purpose.

## Testing

- Copy and cut a sound clip, a looped clip, a clip holding an Instance and an audio clip. Paste each into another slot, a Score layer, a Track, a nested Score where allowed, and Blue Live, with undo and redo.
- A later copy from the Score, Blue Live or a library replaces a copied clip, and the reverse. Another project cannot paste it.
- Paste is absent where the target cannot hold the clip.
- The removed entries are absent. A scene and a dragged clip still open the placement dialog.
- Replacing a clip and a Stop marker and deleting a scene ask nothing and undo in one step.

## Constitution and license review

Principle III: each paste, replacement and deletion is one typed history operation. Principle IV: pasting runs no script. Existing GPL and MIT project sources only. No dependency, asset or C++ change.
