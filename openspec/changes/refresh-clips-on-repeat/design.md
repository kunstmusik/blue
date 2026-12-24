## Context

The launcher publishes one graph with every clip when it starts, and launches refer to clip instances in it. Blue Engine accepts later revisions of the same graph. For a loop that keeps its instance, it changes to the new notes and length exactly at the wrap. Electron's `clip-playback.ts` and `shared-project-playback.ts` use this. The Rust host only sends the first revision.

## Decisions

### When clips are prepared again

After a committed edit, undo or redo that can change the notes of a clip, a worker prepares the affected clips from the latest project. That includes edits of a shared library object that a clip refers to and edits of note processors on its Track. Edits in quick succession are combined, and only the latest result is used. Nothing is prepared on the window's thread or on the thread that serves the engine.

### What the pass must still have

New notes may only use instruments, numbers, Tracks and the tempo that the running pass was compiled with. An instrument is matched by identity, not by number. If a clip needs something that the pass does not have, its last version stays and the edit waits for the next Play with the existing notice. An edit that waits elsewhere in the project, such as a changed instrument body, does not hold back the notes of a clip.

### Loops, one-shots and launches

- A sounding loop keeps its instance, its place in time and the mode of its launch. New notes and a new length start at the next repeat.
- A sounding one-shot finishes as it began.
- The next launch of any clip uses its latest version and mode, and a new clip can be launched.
- A removed clip that sounds keeps playing until it is stopped, because an edit never stops sound. It cannot be launched again.
- A clip whose notes were all removed repeats in silence, as in Electron.
- A queued launch that has not started uses the latest version if it arrives in time, and otherwise the version it was queued with.

### Failure

Each clip is prepared on its own. One that fails keeps its last version, and a message names it. A revision that the engine rejects leaves the previous one playing. An uncertain reply is read back before anything else is sent. None of these stops playback.

### Scripts

An edit runs no script. A clip that needs a script keeps its last version until the next Play or launch from a stopped session, with the notice.

### Notices and the next Play

An edit that reaches the pass shows no next-Play notice and does not mark the session as out of date. Undo returns the earlier notes at the next repeat.

### Score

The Score beside the clips stays as it was compiled. Updating it in the same way belongs to the roadmap item on shared Project Audio.

## Failure handling

- Stop, a new session, project replacement and engine loss discard a preparation. A late result never reaches another session.
- The limits of the engine for events, clips and bytes are checked before sending. Over a limit, the last version stays with the notice.
- Memory: one waiting project at most, and no list of earlier versions beyond those that still sound.

## Electron UI reference

- Source: `packages/blue-app/src/main/clip-playback.ts` and `packages/blue-app/src/main/shared-project-playback.ts`
- Revision: `fff17d9bf`
- Capture baseline: the Clips panel with one playing loop after its notes were edited, in the dark theme at 100% zoom.

## Testing

- Preparation of single clips against the full graph, for every kind of clip, and against live TypeScript where a fixture exists.
- Edit, undo, redo, a changed length, all notes removed, a mode change, an added clip, a removed clip, a shared object, and a changed Track processor.
- Quick edits, Stop during preparation, a rejected and an uncertain revision, and a queued launch.
- A real engine: a loop changes pitch exactly at its repeat without a gap, another Track keeps playing, and a one-shot finishes.

## Constitution and license review

- Edits stay typed operations in `ProjectHistory`. No new permission, dependency or engine source.
- Existing GPL and MIT project sources only.
