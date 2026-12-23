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
