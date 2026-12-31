## Context

Electron's File Manager is a copy-only source. `TrackLayerGroupCanvas.tsx` and `packages/blue-app/src/main/file-manager-service.ts` place one audio file at the snapped beat, copy it into the media folder when that preference is on and the project is saved, store a project-relative path and remove the new copy on failure. `ClipsPanel.tsx` accepts one audio file per bin. `TrackInstrumentControl.tsx` copies an instrument library item into the Track.

GPUI already has a file drag (`FileDrag`), project and library drags with targets in Score, Orchestra, Mixer and UDO lists, staged media import (`timeline/audio/import.rs`) and bounded file readers.

## Decisions

### Audio

Track and bin drops reuse the staged import of the existing file picker, with a path and beat as input. A drop authorizes that one file exactly as choosing it does. Configured audio folder limits stay. The beat is snapped as in Electron. More than one file, a directory or an unsupported format is refused with a message. The copy runs off the UI thread. If the project, revision or target changed meanwhile, nothing is inserted and the new copy is removed. Undo removes the clip and keeps the copied media, as the picker does. A bin whose clip cannot play yet says so.

### Track instrument

A new typed operation sets a detached copy of a library instrument on a Track, replaces an existing one and is undone as one step. An instrument kind that the Track model cannot hold is refused before any change. During playback this is a structural edit under the existing rule.

### Files beyond Electron

The formats are those of Electron's own dialogs: `.binstr` for instruments, `.blueUDO` or `.udo` for UDOs, `.blueObject` for sound objects and effect XML as exported by Blue. The content decides, not the extension alone. Files are read in the background with the existing size, depth and node limits, parsed by the existing library readers and passed to the existing paste paths. Unexpected content is refused without a partial change. No file is executed. A script object or instrument is inserted as text only.

A dropped `.blue` file opens through the existing Open path in its own window with no grants. It never replaces the current project.

## Implementation notes

- No new project operation. A Track instrument is `LayerEdit::SetInstrument` and a bin recording is `ClipsEdit::CreateAudioClip`. Replacing a Track instrument leaves the layer's automation assignments as they are, as Electron does.
- As in Electron, a File Manager drag over a Track sizes its ghost from the recording's duration through the tempo map. The duration is read once per dragged path on a worker. The ghost is four beats until the answer arrives, and for drags from outside the application, which stay at four beats.
- A release or a finished copy whose document and window are still current, but whose revision or target is not, shows one alert asking to drop again. Nothing is said when the document or window is gone. A new selection, or a project question answered during the copy, does not refuse the drop. While a question drawn in the window is open, no alert replaces it. When nothing changed but a draft, file picker or project prompt blocks the edit, the alert is "Finish the pending edit first."
- A second drop or file pick on the same surface cancels the first without an alert. The newer gesture is the visible intent.
- The Track instrument control has the same button role and focus behavior as the M, S and N header buttons. Electron's Edit, Use New Instrument, Cut, Copy and MIDI focus on click remain unported.
- One process-wide lock covers media folder and temporary file creation and folder cleanup, but not the copy. A published recording leaves no folder cleanup, so dropping its import never takes the lock. Cleanup removes a folder only if it is still the one the import created. An empty folder can remain when two imports share it and both are refused.
- A recording dropped on an occupied bin replaces it without a prompt, as Electron does. The owner confirmed this on 2026-12-23: replace at once and rely on Undo.
- Folders that a cancelled, stale or refused import created are removed when empty. This also applies to the file picker.
- `.blueObject` and `.xml` are read as sound objects, `.xml` and `.effect` as effects.
- Drops on Score views that have no placement target, and on the welcome window, are ignored.
- GPUI 0.3 hit-tests nothing while the last input was a key, and platform file drag events do not change that. Each window root sends one mouse move at the drag position, so a drop after a shortcut is not lost.
- A detached frame counted itself as holding a dialog when it asked, which blocked opening a project from it. The check now skips the asking window and includes the main window.
- An audio clip in a bin cannot be launched. The bin says that it plays in the Score only.

## Constitution and license review

Principle III: one typed history operation per drop. Principle IV: a drop grants no execution right. Paths stay native until written to the project with forward slashes. Existing GPL and MIT project sources only. No dependency, asset or C++ change.

## Electron UI reference

- Source: `packages/blue-app/src/renderer/components/workbench/panels/score/layer-groups/TrackLayerGroupCanvas.tsx`
- Revision: `bc617b87d`
- Capture baseline: the drop ghost over a Track layer and the drop highlight of the Track instrument control, dark theme at 100% zoom.

## Testing

- Stale revision, target removal and cancelled drag leave no clip and no file. Name collisions, unsaved project, symlinks and a file replaced during the copy.
- One file only, wrong format, directory, and drops in a detached window.
- Track instrument copy independence, undo, redo, save and reopen, and refusal of unsupported kinds.
- Malformed, oversized and mismatched XML files change nothing.
- `.blue` drop opens a new window without grants and keeps the current project.
