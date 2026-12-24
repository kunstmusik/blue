## Context

An operation has a live class. `Player::reconcile` stops the pass when an edit has none, or when a class such as `Orchestra` or `ScheduledNoteMove` cannot be applied. A tool edit goes through `reconcile_keeping`, which never stops a pass.

Electron has no edit that calls `stopPlayback`. Project replacement, Stop and engine failures do.

## Decisions

### The default keeps playing

An edit without a live class is saved, the pass follows the new revision and the next-Play notice shows. The rule for tool edits becomes the rule for every edit, so there is one path and not two. Live classes stay as an improvement: a note move or an instrument body that the pass can take is still heard at once, and waits if the pass refuses it.

After any edit the controls that the pass compiled stay live, matched by identity. An edit that makes no sound, such as a comment, marker or selection, shows no notice. One notice covers a run of edits until it is replaced.

Undo back to the playing state shows no new notice if nothing waits any more.

### Position

A pass keeps the transport and tempo that it was compiled with. The playhead and recorded automation use those, so a change of the render start or tempo moves neither.

### Next Play with Project Audio

A powered session remembers whether an edit waits. Play, a clip launch and an audition from such a session compile the current project instead of using the older one. This holds for the desktop, MCP and OSC. While clips sound, nothing is compiled again, because that would stop them.

If the edited Score cannot share the session, Play ends the session and plays the Score in the ordinary way, with a notice. A clip launch is refused with the reason instead.

### Saving

Saving never stops playback, also under a new name. The pass keeps the folder that it was compiled for.

### What still stops a pass

Stop, a new Play, replacing or closing the project, loss of the engine and withdrawal of a permission that the pass uses. An uncertain reply from the engine about a mute still stops it, as now.

### Clips, auditions and loops

A Clips performance keeps its compiled clips. A launch after an edit uses the compiled clip, and a clip that the performance does not have is refused with the notice. An audition ends by itself. A loop repeats the compiled pass, so an edit is heard at the next Play.

### Play in preparation

An edit during preparation does not cancel it. The pass starts with the revision that was compiled, and then follows the newest one under the same rules. A second Play or Stop cancels it as now.

A changed script asks for permission at the next Play. The preparation runs only the version that was approved. A permission that the user withdraws cancels it with a message.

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
