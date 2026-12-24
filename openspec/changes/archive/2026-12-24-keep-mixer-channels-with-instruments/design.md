## Context

Electron calls `reconcileMixerWithArrangement` after every Orchestra or Mixer edit and when it takes a project snapshot. It matches channels by association, uses channels without an association by position, creates the missing ones and drops the rest. Java Blue names the channel after the instrument ID and renames, creates or removes it when the ID changes.

`ArrangementEdit` in Rust changes a linked channel when an ID changes, but it creates none. `prepare_removal` refuses an instrument whose channel exists.

## Decisions

### One channel for each instrument ID

An Orchestra edit leaves every assignment with one flat source channel. The channel is part of the same operation, so one Undo restores both with their identities.

- **Match.** The match applies to instruments that the project already has. A channel belongs to an instrument by its association. A channel without an association belongs to the instrument whose ID is its name, as Java Blue writes it, and receives the association. Electron would match it by position, which can give an instrument the settings of another one.
- **Add, paste, import, duplicate.** The new instrument always gets a new channel with the default values and output Master, never the settings of a leftover channel. Its name is the instrument's name, as in Electron.
- **Older projects.** The first Orchestra edit also creates the missing channels of other instruments. Opening a project changes nothing, so it does not become unsaved.
- **Renumber.** The association follows the ID. The channel keeps its settings, effects, Sends and automation. A name equal to the old ID follows too.
- **Rename.** A channel name that equals the old instrument name follows the new name. A name that the user chose stays.
- **Remove.** The channel goes with the instrument, together with its effects, Sends and automation lines. Undo restores all of it. The edit is refused only if something outside the channel still needs it and cannot be removed with it, and the message names it.
- **Shared IDs.** Instruments that share an ID share one channel. It goes with the last of them.
- **Channels without an instrument** in an existing file stay as they are. Electron drops them, which loses settings without a question.

Channels exist whether or not the mixer is enabled. Flat channels stay behind the grouped Track channels.

A leftover channel never blocks an ID. When a new or renumbered instrument takes an ID that a leftover channel links to, the instrument keeps its own channel, and the leftover channel stays with its settings and loses the link. Links of submixes, Master and channel lists still refuse the ID.

Renumbering one of several instruments that share an ID leaves the channel with the others and gives the moved instrument a new channel.

### Tracks

Removing a linked Track or Track group removes its channel or channel list in the same step under the same rules. An instrument that belongs to the Track goes with it, together with its parameters and their automation lines on any layer. The removal is refused if something outside the removed Tracks calls one of that instrument's opcodes. Event mode stays as it is.

### Playback

Adding, pasting, importing, renumbering, renaming or removing an instrument or a Track keeps the current pass playing. The change is heard at the next Play, with the notice that other such edits show. A change of name alone needs no notice.

Mute, Solo and faders of the channels that the pass compiled keep working after such an edit. A running pass finds its channels by their stable identities and not by name, link or position. A control that the pass cannot take shows the existing notice and never fails silently.

A channel that was removed keeps its own last heard Mute, output and Sends for the rest of the pass, so its sound does not jump. Its Solo no longer counts, because the Mixer no longer shows a button that could release it. The Solo of other channels still closes and releases it, since live channels can run through a removed submix. Channels that ran through a removed submix keep that route until the next Play, unless the user picks another one. The pass finds buses by identity and uses the names that it compiled, so a rename never affects routing. If kept and current routes together are invalid, for example a loop, the last valid routes stay, gates and Send levels still apply, and the notice shows. Instrument and Track channels are never destinations, so only submix and Master names must be unique for live routing.

No Mixer edit stops a pass. An insert, output or Send destination that the pass cannot take is saved, shows the next-Play notice, and leaves the other controls live. Live routing needs panning off, so in a project with panning on every output and Send destination change waits for the next Play. An effect or Send that was removed sounds as last heard until then.

A pass computes its gates on the effects, Sends and routes that it compiled, matched by identity. An entry that moved to another channel sounds on its old channel, and its bypass and knobs still control that entry. A route to a bus that was added during the pass, and a moved or added Send, wait for the next Play. If the live Master Post rack cannot take a new chain, the last one stays. A loop repeats the compiled pass, so these edits are heard at the next Play and not at the next repeat. Tool edits to routing and Master Post also wait for the next Play.

### New projects

A new project starts as in Electron: panning on, pan law -3 dB, no off-center boost, and Track Mute and Solo in `audio` mode. These are fixed defaults, not Program Settings. Mixer Enabled still comes from Program Settings. The first Track has its linked channel, which audio mode needs.

### Empty effect window

A new effect has no controls to measure. Electron opens 460 by 560 in that case, and so did GPUI. GPUI opens 320 by 200 instead, at the owner's request. An effect with controls keeps its measured size.

## Electron UI reference

- Source: `packages/blue-app/src/shared/project-editor/{patch-document,snapshot-mixer-orchestra}.ts`, `packages/blue-app/src/main/program-settings-application.ts` and `packages/blue-app/src/main/effect-editor-window-manager.ts`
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
