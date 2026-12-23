## Context

`expand-machine-and-sound-automation` records which Machine and placement owns each private channel of a running pass. Machine code, UDO, table and widget-layout edits still wait for the next Play.

Electron (`packages/blue-app/src/main/shared-machine-reconciliation.ts`, `packages/blue-app/src/main/shared-project-playback.ts`) compiles a replacement for each generated instrument of the Machine, checks that its dependencies match the running session, publishes it and records what the engine adopted. It refuses the change when the control layout or the shared startup code differs.

## Decisions

### Spike first

Before other work, prove on the real engine that an instrument can be compiled again under its existing number while a note sounds: the held note keeps the old code, the next note uses the new one, and rejected code leaves the old instrument and playback intact. If a rejected compile can end the performance, stop and record the result instead of shipping the control.

### What can be applied

The candidate is compiled from the committed document through the same path as Play. It is accepted when only the instrument bodies and private UDOs of the edited Machine changed. The replacement keeps instrument numbers, channel names and automation.

A change that needs different startup state is refused with a message and heard on the next Play: added or removed controls, project or global code, new function tables, media files, output routing, and dependencies of other instruments. A Score-only Machine has no instrument and offers no button.

The placements, notes and score text already scheduled in the pass do not change.

### One change at a time

Apply commits the open code draft first, then compiles off the UI thread. A result is used only for the same document session, pass and Machine revision. Stopping, replacing the pass or closing the project cancels it. A second press while one is running does nothing.

The replacement is sent whole or not at all. When a Machine has several generated instruments, all are sent in one compile request so that a rejection leaves every one unchanged.

After success, the pass records the new code as what it was given. Loop repeats and staged restarts use it. Undo makes the Machine pending again and does not apply by itself.

### States

- Pending: the committed Machine differs from what the pass was given. "Instrument changes pending".
- Applying: "Applying instrument".
- Applied: "Instrument applied".
- Failed: the engine or compiler message, then "Correct the instrument and apply again."
- Needs a new Play: the reason, then "Stop and play again to hear the instrument."

Without a running pass that contains the Machine, the button is disabled with the title "Start playback to apply instrument changes." This differs from Electron, whose texts name Project Audio.

Messages can be dismissed and shown again. The state is not saved in the project.

## Electron UI reference

- Source: `packages/blue-app/src/renderer/components/workbench/panels/score-object/editors/MachineEditor.tsx`
- Revision: `fff17d9bf`
- Capture baseline: the Machine editor header in the idle, pending, applied and failed states, in the dark theme at 100% zoom.

## Testing

- Data tests: which edits produce a replacement, which are refused, stable numbers and channels, and unchanged disk and realtime CSD.
- Worker tests: stale result, stop during apply, failure, undo after apply, loop repeat after apply, live knob and curve after apply.
- Opt-in Blue Engine PCM: a held note keeps its level, the next note has the new one, and a rejected replacement leaves both unchanged.
- Editor tests: states, disabled reasons, keyboard access and dismissing a message.

## Constitution and license review

- XML and `ProjectHistory` are unchanged. Applying is playback state and is never undoable or saved.
- Playback stays on the private Blue Engine server and existing commands. No script runs because of Apply.
- Existing GPL and MIT project sources only. No dependency, asset or C++ source changes.
- Applying to the ordinary pass is an intentional, tested difference from Electron.
