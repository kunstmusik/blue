## Context

Interactive generation already gives every parameter of every Audio Machine placement its own channel (`gk_blue_auto{n}`), and Blue Engine already drives the automated ones from installed definitions. `keep-playback-during-control-edits` marks these controls private and defers every edit, because the plan does not record which Machine and placement a channel belongs to.

Electron behaves differently by session. Ordinary Play resolves only arrangement and Track instruments (`packages/blue-app/src/main/bsb-instrument-runtime-sync.ts`), so a Machine edit waits for the next Play. Project Audio sends changed values and complete curves to sounding Machines, and an empty curve hands the control back to its knob (`packages/blue-app/src/main/shared-machine-reconciliation.ts`). GPUI plays Machines through the ordinary pass. Powered Project Audio cannot play a Score that contains Machines: it powers live input only, so there is no sounding Machine to edit there.

## Decisions

### Ownership of private channels

The compiler records, for each private channel, the owning Machine source, the placement that produced it, the authored parameter and the placement's envelope. The metadata stays outside the CSD text. A manual project channel write still cannot reach a private channel by name. Only the Machine path, which resolves the owner, can.

One authored Machine can sound through several channels: linked Instances share a source. An edit fans out to every channel of that source. Independent copies have their own source and are not affected. Overlapping notes of one placement share its channel.

Linked playback is narrower than the plan supports. GPUI refuses Instances of an Audio Machine with controls, and no GPUI view edits a library Machine's controls, so fan-out is verified on the plan with a Both Machine and `ReplaceShared`, which the desktop treats as a structural edit. Pattern rows are generated ahead of their steps, where no curve can be placed, so a project whose pattern row holds a Machine with controls does not compile and cannot Play. That limit predates this change. Adding, moving or deleting an object is a structural edit and stops playback as before. No other Machine edit stops playback.

### Live values

Machine value edits use the delivery of other controls: whole committed state compared with what the pass was last given, batches, previews, undo, loops and the confirmed owner per channel. Channels of one Machine stay in one batch when they fit. A control-rate reader changes the held note. An init-rate reader changes the next note.

Edits of one Machine are classified as arrangement-instrument edits are:

| Edit                                                                          | While playing                                |
| ----------------------------------------------------------------------------- | -------------------------------------------- |
| Knob, preset recall, curve points, shape, resolution, enablement              | Heard                                        |
| Edit Mode, Edit Code lock, comment, stored presets                            | Saved, no notice                             |
| Instrument, score and global code, UDOs, widget layout, output mode, language | Saved, heard on the next Play, with a notice |

A loop repeats the code its pass was compiled with. Values without a channel keep the same notice and the next Play: Score text of a Score or Both Machine, text and file fields, drawn lines, and Machines that were left out of the pass.

A quantized curve may begin after the render start, on a Machine or any other line: time zero takes the value at the render start, as Electron seeds it. The knob's value beneath an enabled curve stays unsent, so releasing the channel writes it; a knob change that the pass never heard the curve for gets the next-Play notice. A curve that compiling would refuse, such as one beneath a note processor, is saved with a notice that it can't be played for this placement, without promising the next Play.

This is an intentional difference from Electron's ordinary Play, requested by the project owner.

### Live automation

A Machine curve is authored over the placement's own span. The pass compares committed curves, including a point written by a knob at the playhead, and projects each again for its channel through the same envelope calculation that compilation uses, then updates, creates or deletes its definition. Removing or disabling a curve deletes it and writes the knob value. A projection that would change the meaning of the curve is deferred with the notice. Compilation keeps refusing it before start.

### Sound Automation editor

All other enabled lines are drawn behind the selected line with Electron's palette, darkened, in Electron's order. They do not take pointer input. The cursor follows the placement's playback phase, is drawn across the plot, and is hidden when the placement is nested, not sounding or outside its span. It is not clamped to the ends. Repainting is limited to the open editor while it plays.

GPUI keeps its existing parameter menu, Enabled box and points field. Electron's Edit dialog is not part of this change.

### Both output

Electron compiles a Machine with Both output and controls. The renderer accepts it: the instrument reads its channels and the score text uses the authored values. Its curves span the placement, and its notes are cut at the render start and end as Electron cuts them.

A repeated placement or pattern row of a Both Machine with controls is still refused. Electron gives each repetition its own instrument, which one channel cannot stand for. An enabled curve inside a transformed parent is refused, as for Audio output. A Both Machine's notes are cut to the render range after every note processor, whether or not anything is automated, and a Machine with no surviving note gets no instrument. A note that any processor sends to another instrument leaves the voice at once. Notes that ring past a placement with time behavior None are kept for a later render start, also through Instances and PolyObjects.

## Electron UI reference

- Source: `packages/blue-app/src/renderer/components/workbench/panels/score-object/editors/SoundAutomationPanel.tsx`
- Revision: `fff17d9bf`
- Capture baseline: one Machine with three enabled lines in the Score Object Editor, idle and at a known playback phase, in the dark theme at 100% zoom.

## Testing

- Plan tests: two placements, linked Instances, an independent copy, equal parameter IDs, nested placement and render ranges. Each edit reaches exactly the intended channels.
- Worker tests: preview, cancel, commit, undo, redo, preset recall, loop repeat and declined writes. Moved and deleted placements are checked on the plan, since the desktop stops playback for them.
- Generation tests: disk CSD and compared realtime CSD are unchanged. Both output with controls matches Electron.
- Opt-in Blue Engine PCM on one held Machine note: repeated knob turns, undo, preset, curve added, edited and removed, then the knob again, in ordinary Play, with an independent copy sounding.
- Editor tests: line order, hit testing with background lines, cursor position, and hiding.

## Constitution and license review

- XML stays canonical. Edits go through the existing typed Machine operations and `ProjectHistory`, and playback state is never saved.
- Playback stays on the private Blue Engine server. No script runs because of an edit.
- Existing GPL and MIT project sources only. The palette follows the Electron implementation. No dependency, asset or C++ source changes.
- The live behavior in ordinary Play is an intentional, tested difference from Electron.
