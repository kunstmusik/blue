## Context

An operation has a live class. `Player::reconcile` stops the pass when an edit has none, or when a class such as `Orchestra` or `ScheduledNoteMove` cannot be applied. A tool edit goes through `reconcile_keeping`, which never stops a pass.

Electron has no edit that calls `stopPlayback`. Project replacement, Stop and engine failures do.

## Decisions

### The default keeps playing

An edit without a live class is saved, the pass follows the new revision and the next-Play notice shows. The rule for tool edits becomes the rule for every edit, so there is one path and not two. Live classes stay as an improvement: a note move or an instrument body that the pass can take is still heard at once, and waits if the pass refuses it.

After any edit the controls that the pass compiled stay live, matched by identity. An edit that makes no sound, such as a comment, marker or selection, shows no notice. One notice covers a run of edits until it is replaced.

Undo back to the playing state shows no new notice if nothing waits any more.

### What still stops a pass

Stop, a new Play, replacing or closing the project, loss of the engine and withdrawal of a permission that the pass uses. An uncertain reply from the engine about a mute still stops it, as now.

### Clips, auditions and loops

A Clips performance keeps its compiled clips. A launch after an edit uses the compiled clip, and a clip that the performance does not have is refused with the notice. An audition ends by itself. A loop repeats the compiled pass, so an edit is heard at the next Play.

### Play in preparation

An edit during preparation does not cancel it. The pass starts with the revision that was compiled, and then follows the newest one under the same rules. A second Play or Stop cancels it as now.

## Electron UI reference

- Source: `packages/blue-app/src/main/main.ts` and `packages/blue-app/src/main/shared-project-playback.ts`
- Revision: `fff17d9bf`
- Capture baseline: the transport and Output notice after a note is moved during playback, in the dark theme at 100% zoom.

## Testing

- A table over every project operation, with commit, undo and redo, in an ordinary, routed, scheduled and Clips performance, that proves playback continues and a control still reaches the engine.
- Notices: present when something waits, absent for silent edits.
- Edits during preparation, then a control edit after the start.
- The next Play uses the saved project.
- The opt-in real-engine tests for a moved note, an edited object and an edited instrument.

## Constitution and license review

- Edits stay typed operations in `ProjectHistory`. Script and audio permissions do not change.
- Existing GPL and MIT project sources only.
