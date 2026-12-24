## Context

`LayerEdit::SetInstrument` assigns a pasted or dropped library copy to a Track. The instrument editors address an Orchestra assignment. Electron opens a separate window for a Track instrument from `TrackInstrumentControl.tsx`.

## Decisions

### Menu

The menu follows Electron: Edit Instrument, Use New Instrument with Generic, Python, JavaScript, BlueX7 and BlueSynthBuilder, then Cut, Copy and Paste. Edit, Cut and Copy are disabled without an instrument. A double click on the button opens the editor. A new instrument replaces the present one without a question, because Undo restores it. Copy uses the shared clipboard, so the copy can also go to the Orchestra or a library.

### Editor

Edit Instrument opens a window with the same editors as the Orchestra, addressed by the Track. Editors take an owner, which is an assignment or a Track, instead of a second set of editors. There is one window for each Track. It closes when the Track, its instrument or the project goes away. Drafts, history, live controls and playback follow the rules of the Orchestra editors. A Track instrument has no ID and no enabled switch.

Creating or replacing an instrument does not open the editor, as in Electron.

### Edits

Create, clear and edit are typed operations with the Track's stable key. Undo restores the instrument with its identity and automation.

A replaced or cleared instrument can define UDOs that other code calls. The edit is refused only if known code would call a UDO that no longer exists or whose remaining definition has other argument types, and the message names the UDO and the caller. Script instruments whose generated code cannot be read are no reason to refuse, and Undo restores the instrument.

### Playback

Edits of a Track instrument keep the pass playing. Values of the sounding instrument stay live. Its code is heard at the next Play. The Orchestra can take the body of a Generic or BlueSynthBuilder instrument in a running schedule, and Electron offers the same for a Track. That needs a live body for the Track's own instrument in the schedule and is left for a later change.

## Electron UI reference

- Source: `packages/blue-app/src/renderer/components/workbench/panels/score/TrackInstrumentControl.tsx` and the Track instrument editor window
- Revision: `fff17d9bf`
- Capture baseline: the open menu and the editor window with a BlueSynthBuilder instrument, in the dark theme at 100% zoom.

## Testing

- Each menu entry, disabled entries, undo and redo, save and reopen.
- Editing each instrument type through a Track, with playback running where the Orchestra allows it.
- Window reuse, a removed Track, a replaced instrument, project close and unsaved drafts.
- Differential tests of create, clear and edit against live Electron.

## Constitution and license review

- Edits stay typed operations in `ProjectHistory`. The XML format does not change.
- Existing GPL and MIT project sources only.
