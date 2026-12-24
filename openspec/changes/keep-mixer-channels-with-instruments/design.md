## Context

Electron calls `reconcileMixerWithArrangement` after every Orchestra or Mixer edit and when it takes a project snapshot. It matches channels by association, uses channels without an association by position, creates the missing ones and drops the rest. Java Blue names the channel after the instrument ID and renames, creates or removes it when the ID changes.

`ArrangementEdit` in Rust changes a linked channel when an ID changes, but it creates none. `prepare_removal` refuses an instrument whose channel exists.

## Decisions

### One channel for each instrument ID

An Orchestra edit leaves every assignment with one flat source channel. The channel is part of the same operation, so one Undo restores both with their identities.

- **Match.** A channel belongs to an instrument by its association. A channel without an association belongs to the instrument whose ID is its name, as Java Blue writes it, and receives the association. Electron would match it by position, which can give an instrument the settings of another one.
- **Add, paste, import, duplicate.** The new instrument gets a new channel with the default values and output Master. Its name is the instrument's name, as in Electron.
- **Older projects.** The first Orchestra edit also creates the missing channels of other instruments. Opening a project changes nothing, so it does not become unsaved.
- **Renumber.** The association follows the ID. The channel keeps its settings, effects, Sends and automation. A name equal to the old ID follows too.
- **Rename.** A channel name that equals the old instrument name follows the new name. A name that the user chose stays.
- **Remove.** The channel goes with the instrument, together with its effects, Sends and automation lines. Undo restores all of it. The edit is refused only if something outside the channel still needs it and cannot be removed with it, and the message names it.
- **Shared IDs.** Instruments that share an ID share one channel. It goes with the last of them.
- **Channels without an instrument** in an existing file stay as they are. Electron drops them, which loses settings without a question.

Channels exist whether or not the mixer is enabled. Flat channels stay behind the grouped Track channels.

An ID that a stray channel already uses no longer blocks a new instrument when the match rule gives it that channel.

### Tracks

Removing a linked Track or Track group removes its channel or channel list in the same step under the same rules. Event mode stays as it is.

### Playback

A new or removed channel follows the existing rules for Orchestra edits while the project plays.

### Empty effect window

A new effect has no controls to measure. Electron opens 460 by 560 in that case, and so did GPUI. GPUI opens 320 by 200 instead, at the owner's request. An effect with controls keeps its measured size.

## Electron UI reference

- Source: `packages/blue-app/src/shared/project-editor/{patch-document,snapshot-mixer-orchestra}.ts` and `packages/blue-app/src/main/effect-editor-window-manager.ts`
- Revision: `fff17d9bf`
- Capture baseline: the Mixer after an instrument is added to a new project, in the dark theme at 100% zoom.

## Testing

- Differential tests of add, paste, renumber and remove against live Electron, with the listed differences.
- Undo, redo, identities, dirty state, save and reopen for each edit.
- Channels with effects, Sends, automation and a custom name, shared IDs, older files without associations and stray channels.
- Generated CSD routes a new instrument through its channel.
- Desktop: a new project, an added instrument and its strip in the Mixer.

## Constitution and license review

- Edits stay typed operations in `ProjectHistory`. The XML format does not change.
- Existing GPL and MIT project sources only.
