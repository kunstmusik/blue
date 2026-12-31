## Context

`expand-machine-and-sound-automation` records which Machine and placement owns each private channel of a running pass. Machine code, UDO, table and widget-layout edits still wait for the next Play.

Electron (`packages/blue-app/src/main/shared-machine-reconciliation.ts`, `packages/blue-app/src/main/shared-project-playback.ts`) compiles a replacement for each generated instrument of the Machine, checks that its dependencies match the running session, publishes it and records what the engine adopted. It refuses the change when the control layout or the shared startup code differs.

## Decisions

### Spike first

Before other work, prove on the real engine that an instrument can be compiled again under its existing number while a note sounds: the held note keeps the old code, the next note uses the new one, and rejected code leaves the old instrument and playback intact. If a rejected compile can end the performance, stop and record the result instead of shipping the control.

Result, 2026-12-23, `blue-engine` debug build with Csound 7.1.0:

- On a plain pass without meters or a live mixer, compiling an instrument under its existing number left the held note on the old code and gave the next note, including one already scheduled, the new code.
- A syntax error and an undefined opcode were rejected. The pass completed with the old code and no Csound error.
- An init-time error (`table 0, 999`) compiled. The next note was silent, so the old instrument did not stay, and the pass ended with "Csound reported 1 performance error(s)".
- Several instruments in one compile were all or nothing.
- Redefining a UDO changed new notes of every instrument that calls that name, including instruments that were not recompiled. Held notes kept the old definition.
- The engine refuses the host command `COMPILE_ORC` on metered passes ("Metered ordinary playback requires a stable orchestra") and on live mixer passes ("Live mixer orchestras require a fresh performance"). These are the passes of typical projects.

The last three results changed the mechanism below. No C++ changed.

### Mechanism

A pass with Machines carries a small helper instrument in its engine orchestra only. It is not part of the generated disk or realtime CSD. The host writes the replacement to two files in the session's private directory and sends one score event, with the paths escaped as Csound strings. The helper runs `compileorc` from inside the performance, which metered and live mixer passes accept.

1. It compiles probe copies of the new bodies and private UDOs. A probe ends before it performs a block, after its initialization. It calls `turnoff` and then skips the rest with `kgoto` to a label of its own, because `turnoff` alone lets an instrument with a release (`linsegr`, `xtratim`) go on sounding. A label rather than a condition cannot be jumped over by the body, whose own labels all come earlier.
2. Each probe starts with the p-fields of a note the pass plays with that instrument.
3. Only when every probe initialized does it compile the replacement, in one `compileorc` call, two control blocks or 20 ms later, whichever is longer. It reports the outcome as a line of engine output.

A probe that fails leaves one Csound performance error. The worker counts it, as it does for effects that fail to start, so it does not end the pass or a loop. It counts only the probes whose instrument Csound reported as deleted.

A probe only proves the fields it was given. Once any replacement has been applied in a run, Csound's error total no longer ends a pass or a loop of that run, also when the errors come from instruments that were not replaced or only appear as the pass ends. The messages stay in the console. Errors that arrive only as the pass ends are written to the console too, without repeating lines already shown. Loss of the engine or its process still ends the run.

A changed private UDO is compiled under a new name and only the replaced instruments call it. An existing definition is never redefined.

The compile runs on the engine's performance thread. A large instrument can cause a brief dropout.

`native/blue-engine/README.md` says "A qualified metered performance requires a stable orchestra". This design deliberately compiles inside such a performance instead of asking the host command. The reasons that it is safe: the perform thread is not stopped, the mixer host is not reset, and no channel is rebuilt, because a replacement changes only instrument bodies and new UDO names and keeps numbers, channels and automation. The project owner has not yet confirmed this departure.

### What a trial start may run

A replacement contains only its own instruments and freshly named UDOs. The refusals cover the new instrument bodies and every UDO they reach, including unchanged project UDOs:

- Active `instr`, `endin`, `opcode` or `endop` words, which would compile globally as soon as the probe is compiled.
- Any `$` macro use outside comments, even in a string, except the constants Csound defines itself (`$M_PI`, `$M_E`, `$M_SQRT2` and the rest of the `$M_` set) when the project neither defines, undefines nor includes anything that could. Also `#define`, `#undef`, `#include` and conditional directives. A replacement inherits the macros of the running orchestra, so their text cannot be checked.
- Once-only opcodes, the list used for effect probes: external commands, Python, output written at initialization, instrument instances and events, ports and devices, shared counters and stacks, and messages or controllers sent at initialization. Both their Csound 7.1 names and the older spellings it still accepts are listed. For Apply only, also the other file writers (`fout`, `fiopen`, `ftsave` and the like) and opcodes that reconfigure or start instruments at initialization or end the performance (`mute`, `maxalloc`, `massign`, `subinstr` and the like). `event`, `scoreline`, `turnoff2`, `turnoff3` and `schedkwhen` are sent: they act at control rate, which the probe never reaches.
- A UDO header that is more than a name and type lists.

Comments and strings are ignored, except for macros. Csound is case sensitive, so these words are matched exactly.

Other initialization work still runs once more in the probe: writes to global variables, software bus channels (`chnset`) and function tables. Apply does not refuse these.

### Loop repeats

A repeat compiles the whole program from the top, where a global variable must be defined before the code that reads it. Apply is therefore refused with "The instrument uses other global variables. Stop and play again" when the old and new instruments, with the UDOs they reach, name different global variables (`g` with a type letter, arrays and `@global` declarations, but not UDO names spelled that way) other than those the orchestra defines outside every instrument.

The same names can still be used in an order that only fails from the top. When a repeat does not start after a replacement, the worker starts it once more from the code of the last pass that started, with the live values and other edits made since. The replaced Machines are shown as failed with Csound's message, are not sent again by themselves, and the console has the full output. A second failure ends playback as any startup failure does. Loop repeats are the only restarts a pass with Machines has.

### Held notes

After an instrument is compiled again, Csound no longer matches its sounding instances: a later `i-` event does not stop a held note, and a tied note starts a second one. Apply is refused with "The Score holds or turns off notes, which a replaced instrument loses. Stop and play again" when the pass's score has a negative p1 or p3 for an instrument of the Machine, when a p1 or p3 cannot be read as a number, or when the old or new code uses `ihold`. `turnoff2` and `turnoff3` work by instrument number and still reach a note held before the replacement. Orchestra code elsewhere in the project that holds or stops the Machine's instrument with a negative p1 or p3 in `schedule` or `event` is not detected, and after Apply it no longer reaches the older notes.

### What can be applied

The candidate plan is compiled from the committed document by the same compiler call as Play. It takes no playback job lock, which the running performance holds. It is accepted when only the instrument bodies and private UDOs of the edited Machine changed. The replacement keeps instrument numbers, channel names and automation.

A change that needs different startup state is refused with a message and heard on the next Play: added or removed controls, project or global code, new function tables, media files, output routing, project UDOs, audio settings, mixer channels, and a Score change that renumbers the Machine's instruments. A Score-only Machine has no instrument and offers no button. A Machine shared by Instances is not covered.

The placements, notes and score text already scheduled in the pass do not change.

### One change at a time

Apply commits the open code draft first, then compiles off the UI thread. A result is used only for the same document session, run and Machine revision. Stopping, replacing the run or closing the project cancels it. A second press on the same Machine while one is running does nothing. Another Machine can be applied meanwhile, and the worker sends them one at a time.

In a loop, a replacement not yet sent waits for the next pass. One that was sent but not reported when its pass ended is reported as failed. When a report does not arrive within ten seconds, the editor says that the instrument is not confirmed and Apply stays unavailable for that Machine. The request stays tracked, so no other request uses the helper meanwhile, and a late success is adopted as usual until the pass ends.

The replacement is sent whole or not at all. When a Machine has several generated instruments, all are compiled in one `compileorc` call so that a rejection leaves every one unchanged.

After success, the pass records the new code as what it was given. Loop repeats and staged restarts use it. Undo makes the Machine pending again and does not apply by itself.

### States

- Pending: the committed Machine differs from what the pass was given. "Instrument changes pending".
- Applying: "Applying instrument".
- Applied: "Instrument applied".
- Delayed: "The engine has not answered yet, so the instrument is not confirmed. Apply is available again when it answers or the pass ends."
- Failed: the engine or compiler message, then "Correct the instrument and apply again."
- Needs a new Play: the reason, then "Stop and play again to hear the instrument."

Without an ordinary running pass that contains the Machine, the button is disabled. Shared-clock, launcher and Project Audio passes do not take replacements. The button is then disabled with the title "Start playback to apply instrument changes." This differs from Electron, whose texts name Project Audio.

The notice for a committed code edit in such a pass adds that Apply to Audio sends instrument changes now, only when that edit itself left a Machine with new pending code.

Messages can be dismissed and shown again. The state is not saved in the project.

## Electron UI reference

- Source: `packages/blue-app/src/renderer/components/workbench/panels/score-object/editors/MachineEditor.tsx`
- Revision: `fff17d9bf`
- Capture baseline: the Machine editor header in the idle, pending, applied and failed states, in the dark theme at 100% zoom.

## Testing

- Data tests: which edits produce a replacement, which are refused (code that compiles or acts elsewhere, held notes), stable numbers and channels, the escaped event and its delay, and unchanged disk and realtime CSD.
- Worker tests: stale result, stop during apply, failure, late report, undo after apply, loop repeat after apply, errors that appear only as a pass ends, live knob and curve after apply.
- Opt-in Blue Engine PCM: a held note keeps its level, the next note has the new one, and a rejected replacement leaves both unchanged. Probes of instruments with a release stay silent, also with 4096 samples per control block.
- Editor tests: states, disabled reasons, keyboard access and dismissing a message.

## Constitution and license review

- XML and `ProjectHistory` are unchanged. Applying is playback state and is never undoable or saved.
- Playback stays on the private Blue Engine server and existing commands. Apply compiles the project as Play does, so Score scripts run again under the grants already given for the project. No instrument code runs that Play would not run, apart from one initialization by the probe, within the limits above.
- The helper instrument compiles from inside the performance, which passes the engine's refusal of host compiles on metered and live mixer passes. That refusal protects mixer and meter wiring, which a Machine replacement does not touch.
- Existing GPL and MIT project sources only. No dependency, asset or C++ source changes.
- Applying to the ordinary pass is an intentional, tested difference from Electron.
