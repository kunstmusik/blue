# Design: BSB item editors, library automation and live BlueX7

## Electron UI reference

Baseline source at `926c09746`: `packages/blue-app/src/renderer/components/workbench/panels/orchestra/bsb/BSBPropertySheet.tsx` (`DropdownItemsEditor`, `LineObjectEditor`), `packages/blue-app/src/shared/project-editor/bsb-widgets.ts` for the resulting model, and `packages/blue-app/src/main/blue-x7-runtime-sync.ts` with `blue-x7-engine-sync.ts` for live voices.

Captured screenshots of the running Electron app with `rust/fixtures/bsb-controls.blue` in a disposable profile on macOS: 1500 × 917 viewport, display scale 2, 100% zoom, dark theme, Edit Mode on, Properties tab, with the `wave` dropdown and then the `curve` Line Object selected. Observations:

- Both editors follow the Comment row and precede the `Type:` line. Each starts with a one-pixel rule, an uppercase bold tracked heading in muted text and a small accent "+ Add" button at the right.
- **Dropdown Items.** Each row has two equal text fields for name and value, 22 px high with 4 px gaps, then up, down and a red remove icon of 12 px. The fields have the placeholders Name and Value.
- **Lines.** A bordered table with a menu-colored header: `[x]`, Line Name, Min, Max, Link First/Last and an empty column, at 36, at least 82, 64, 64, 88 and 42 px. The table is at least 376 px wide and scrolls horizontally inside the 226 px sheet. Rows are 32 px high with a color swatch, borderless name and right-aligned number fields, a centered checkbox and up, down and remove icons.
- The XY Controller shows only property rows, which GPUI already has.

Electron defaults for new entries: an item is named `New Item` with the item count as its value. A line takes the first unused `lineN` name, range 0 to 1, the next palette color, a right bound, no linked ends and two points at 0.5.

Intended differences:

- Typing commits on Enter or focus loss through the existing sheet field instead of on every keystroke, so one edit is one undo step.
- A dropdown keeps its selected item when items move. Electron keeps the index and silently selects another item. Removing the selected item selects the one that takes its place, or the last.
- Removing or renaming a line, or removing an item that Csound code, a preset or automation still uses, follows the existing slider-bank rules and explains the refusal. Electron allows it.
- Under enabled automation, an item move or removal that changes which item any index swept by the curve selects is refused. Changes outside the swept range are allowed. Electron allows them all.
- A new line skips `lineN` names that stored presets still record for deleted lines, and a rename to such a name is refused. Electron would let the line adopt the stale record.
- Narrowing a line's range clamps its points into the range. Electron leaves them outside.
- A duplicate or invalid line name is refused with a message. Electron ignores the keystroke.
- Move up is disabled on the first row and move down on the last.

## Constitution and license review

Original Rust in the existing GPL-3.0-or-later and MIT-noticed scopes, following Blue's own Electron sources. The line palette comes from Blue's Electron source. No new dependency, asset, Node use or C++ change. Rechecked Principle III: every edit is typed, undoable and labeled. Rechecked Principle IV: only the active pass receives values. Rechecked Principle V: failing tests first and live TypeScript comparison of edited XML and CSD.

## Decisions

### Typed edits

`BsbEdit` gains item edits addressed by stable item identity (add, set name, set value, move, remove) and line edits addressed by index and the expected current name (add, set name, set range, set color, set linked, move, remove). The expected name makes a stale row fail instead of changing another line. New item identities come from the caller's seed like other new widgets. The WASM boundary exposes the same operations.

- The result equals what Electron stores for the same final list: names, values, colors, resolution, right bound and points. Setting linked copies the first point's value to the last.
- A range must be finite with minimum below maximum. Points outside a narrower range are clamped into it. Electron leaves them outside, where the curve exceeds its own limits and GPUI could not edit it. A range change that would leave a stored preset outside is refused.
- An automated dropdown's parameter range follows the item count as the model already does on load. A change that would leave a point of enabled automation or a preset out of range, or change what a swept index selects, is refused. Disabled automation never blocks an edit: its points are clamped to the new maximum.
- Limits match the loader's, including expanded replacement size.

### Property sheet

The rows reuse the sheet's existing single active field, settlement, focus and scope guards, so drafts, window changes, Escape, undo and competing edits behave as for other properties. The same surface serves instruments, Machines, effect definitions and detached library items. Color uses the existing color picker.

### Library automation

`prepare_assignment` keeps automation while `read_machine_template` flattens it, both as in Electron. Tests cover project to library to another project and back, disabled curves with points, generated CSD in both profiles, undo and redo, and the layer automation choices. Any loss found is fixed at its owner. GPUI has no command that inserts a library instrument into a Track. That missing command belongs to `expand-file-manager-project-drops`, which brings instruments to Tracks.

### Live BlueX7

- `BlueX7Edit` operations whose result changes only parameter values are classified `LiveEdit::Manual`. Edits to post-processing text, comments or enabled state stay replay-only. An edit of an automated control stays refused.
- The running pass decides which channels a voice writes, since automation changes are deferred to the next Play: a locked channel is skipped and an unlocked one takes the document value. A disabled instrument has no compiled channels, so editing it still requires replay.
- The ordinary plan admits `active-note` and `next-note` BlueX7 channels to its live set. The orchestra reads them at control rate for sounding notes and through `i()` at note start, as Electron relies on. Other next-note parameters, such as private Machine copies, stay excluded.
- One edit is one batch. A whole voice has 151 values, below the 256-entry limit, so no reader sees a partial voice.
- Enabling or disabling automation during playback is deferred to the next pass, so the lock of the running pass decides delivery. A locked channel is skipped, for one control as for a voice: the old automation keeps sounding and the deferral notice already said so. BSB controls still stop playback in that case. An unlocked channel receives the document's value.
- Powered Project Audio uses the same delivery. The shared Scheduled profile still accepts only GenericInstrument and BlueSynthBuilder.
- Undo and redo publish the same way.

## Testing

- Every item and line edit with undo, redo, save, reopen, stale rows, refusals and limits. Live TypeScript, native, Node WASM and Chromium WASM comparison of the resulting XML and CSD.
- Desktop tests with real clicks and keys for both editors, including focus loss, Escape, undo during a draft, a removed widget and a library definition window.
- BlueX7 classification, plan bindings, whole-voice batches, undo and stopped playback.
- An opt-in real engine test with captured PCM: an output level change on a held note, a next-note change heard only on the next note, and a voice import.
