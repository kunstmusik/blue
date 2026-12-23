# Design: Keep playback during control edits

## UI scope

No visible change. Controls keep their appearance. Existing playback notices carry the new text, so no new screenshot is needed.

## Constitution and license review

Original Rust in the existing GPL-3.0-or-later and MIT-noticed scopes. No new dependency, asset, Node use or C++ change. Principle III: history, dirty state and undo are unchanged, and only playback reconciliation differs. Principle IV: only the active pass receives writes, and an unconfirmed write still retires the engine. Principle V: failing tests first, with captured engine audio for the audible claims.

## Reference behavior

At `926c09746`, Electron's `packages/blue-app/src/main/score-automation-runtime-sync.ts` deletes the engine automation and writes the fixed value when automation is removed or drops below two points, and creates it when it is enabled. `bsb-instrument-runtime-sync.ts` and `blue-x7-runtime-sync.ts` write values and never stop playback. None of them inspects the Csound that reads a parameter: every parameter channel is written.

## Decisions

### What counts as a control edit

A control edit changes the value of an existing control: BSB widget values in performance, including knobs, sliders, banks, checkboxes, dropdown choices, XY pads, text, file and channel fields and drawn lines; preset recall and randomization; Machine interface controls; effect widgets; BlueX7 voice values, envelopes, reset and import; mixer level, pan, Send amount, mute and solo; and undo or redo of each. The history classification marks these for every operation, whether or not the running pass can take the value.

Structural edits keep the existing rule: design changes, instrument code, effect and Send add, remove and move, channel structure, routing without a live path, Score and project properties. Automation edits already never stop an ordinary pass.

The other toggles and stored settings were decided one by one:

| Edit                                                    | Outcome during playback    |
| ------------------------------------------------------- | -------------------------- |
| Effect enable or bypass, any channel, Pre or Post       | Live                       |
| Send enable, Pre or Post                                | Live                       |
| Mute and solo of audio layers and mixer strips          | Live                       |
| Mixer enable, panning enable, mode, law and boost       | Deferred with the notice   |
| Meters enabled, extra render time                       | Deferred with the notice   |
| Mute and solo of Score layers that are not audio tracks | Deferred with the notice   |
| Instrument enable in the arrangement                    | Deferred with the notice   |
| Meter profile, stored BSB, effect and Machine presets   | Nothing to hear: no notice |

### Delivery

1. Every non-private parameter channel compiled into the pass is written, whatever code reads it. This covers BSB (with any body, always-on or global code), effect, mixer, BlueX7, arrangement and Track-owned parameters. The value is heard as the instrument reads it: at once at control rate, on the next note at init rate. Neither needs a notice. Writing a channel that nothing reads is harmless. Disk rendering is unchanged.
2. Other values have no channel or no writer: text, file and string channel fields, drawn lines, private Machine copies, and disabled instruments. They stay in the project. A bypassed effect is compiled into the pass, so its values are written and are right when it is enabled. The pass continues and one notice names the reason and says that the change is heard on the next Play. The document fence advances, so later live edits, note moves, meters and previews keep working.
3. A mixed edit writes the live part and defers the rest. An edit with more than 256 values is sent as consecutive batches. One owner's values share a batch when they fit, so a BlueX7 voice is never half written, including when a full queue merges edits.
4. A declined write keeps the last sounding value and shows the notice. The desired value or gate is offered again with the next edit of any control.
5. An unconfirmed write, a crash or a lost connection still ends playback, because the state of the engine is unknown.

A deferred value must not leak: a loop repeat starts from the values the pass actually has, or from the committed values where the prepared pass can seed them. It never fails because the document moved on.

This applies to ordinary, shared Scheduled, shared Track audio, Stock, Clips and powered Project Audio playback. Clips and Stock have no writer for most values, so there the edit is deferred instead of stopping.

### Committed against confirmed

Each commit projects the whole committed state (values, automation owners, gates, routing) and hands over what differs from what the pass was last handed, not only what changed since the previous revision. A deferred edit therefore never blocks a later one, and a value the pass could not take is offered again. Routing qualification compares the routing graph and its layout, not the project text. Project Audio that finishes compiling behind later edits catches up as soon as it is adopted.

A gate opening waits behind a declined mixer level and is published once a level lands. Queued routing updates each hold the whole route, so a slow engine drops one that is directly followed by a newer one. A route change is never moved past a value write, so a gain cannot overtake an earlier mute. On a routed pass an unmute does not wait behind a declined level.

While a mixer admission is pending, the newest committed project is kept so that it can be published once admitted. Otherwise no copy is made. An edit made while Project Audio compiles shows no notice then; adopting the pass raises one only for what it could not take.

### Effect and Send switches

Interactive playback compiles one k-rate gate for each effect and Send, on or off, next to the mute and solo gates and with the same five millisecond ramp. A closed effect gate passes the dry signal and skips the call. A closed Send gate adds nothing. Disk render and the standalone realtime CSD that is compared with TypeScript are unchanged. Routed playback keeps its native Send and Master Post switches, and the fixed live Mixer receives a Master Post bypass as well as the gate write.

An effect that is off at Play has no observable effect until it is turned on: no init pass, no file opened, no command run, no table made and no silence. A Csound `if` alone does not give this, because an opcode in the branch not taken still initializes.

- The mixer holds the call behind `reinit` and `i()`, so it initializes the first time the gate opens. It is faded in from the dry signal by its own ramp.
- A failed init in the mixer would delete the mixer, so a one-shot probe instrument `BlueFxProbeN` first calls the effect on silence and sets a flag once init has passed. The probe turns itself off before performance. If it fails, only the probe dies, the dry signal continues and a message says that the effect stays bypassed until the next Play.
- The probe initializes the effect a second time. An off effect that uses an opcode for which that is harmful is left out and enabling it is deferred: external commands (`system`, `system_i`, `exitnow`), code and score evaluation (`compileorc`, `compilestr`, `compilecsd`, `evalstr`, `readscore`), Python (`py*`), event scheduling (`schedule`, `nstance`, `event_i`, `scoreline_i`, `turnon`), ports and devices (`OSCinit`, `OSCinitM`, `sockrecv`, `sockrecvs`, `websocket`, `serialBegin`, `JackoInit`, `arduinoStart`), windows (`FLpanel`, `FLrun`), shared ZAK setup (`zakinit`), freeing a table (`ftfree`), init-time file appends (`fprints`, `fouti`, `foutir`) and MIDI output. The scan covers the widget-expanded code, its private UDOs and the project UDOs it reaches. A file writer such as `fout` is safe: the probe's file is opened again by the real start.
- Each failed init counts one Csound performance error, which would make a completed pass report failure. The host recognizes a report that consists only of as many errors as effects that said they failed, and treats the pass as finished, so a loop goes on. No C++ changes.
- An effect with the wrong width or a string channel, and a Send with no forward destination, is left out. Enabling it is deferred.
- If the orchestra is rejected at compile, it is retried once, before anything has sounded, with the code of effects that are off replaced by passthroughs, in the pass, in later loop passes and in the Project Audio Score startup. Enabling one of them is then deferred. If the retry also fails, its error is reported. Timeouts and engine or device failures are not retried.

Effects that are on at Play initialize as before. Passes without a writer (Stock and Clips) defer both switches.

### Automation ownership

The realtime orchestra reads the same channel whether or not it is automated, and Blue Engine drives it from an installed definition. Ownership is therefore decided by the running pass instead of a compile-time lock:

- Removing, disabling or shrinking a curve below two points deletes the definition and then writes the control's current value. The control is writable from the next edit.
- Enabling or assigning a curve creates the definition at the pass clock and locks the control. Any channel that takes values takes a definition, except a routed Send.
- A change of several lanes that needs creation, deletion and updates is applied in one safe order: deletions, updates, creations, then values. If the engine declines a step, the remaining lanes stay as they are, the notice says so, and each lane's confirmed owner is tracked individually.
- Private Machine copies and shared sessions have no installable definition. Their changes are deferred with the notice.
- Note-rate controls follow their existing timing, so a freed next-note control is heard on the next note.
- The loop repeat, preview, undo and redo use the confirmed owner.

The BlueX7 rule in `expand-bsb-designer-and-bluex7-live` that skipped a locked channel after a deferred removal becomes unnecessary and is removed.

### BlueX7 values on a held note

`bluex7_voice` copied the note's initial operator, feedback, LFO and envelope values into control-rate state on every control block. A live edit is applied once, so the next block undid operator enables, feedback and LFO depth, and each output-level edit was measured from the original level. The copies move into the module's existing once-per-note block. The defect is in the orchestra that Electron and Rust share, so the maintained source changes in `packages/blue-data`, the module is regenerated with `generate:blue-x7`, and the Rust copy stays identical. Provenance records the modification. Notes without edits still match the accepted reference waveform.

## Testing

- For every control edit kind and playback kind, a commit, undo and redo keep the pass. A table-driven test covers each `BsbEdit` value variant, so a new variant cannot silently stop playback.
- Automation removal, disabling, enabling, reassignment, threshold crossing, undo, redo, loop repeat, pause, and refusal at each step on a scripted peer.
- Opt-in Blue Engine tests with captured PCM for effect and Send switches both ways and undone on one held note, a startup that must leave an off effect's code out, mute and unmute after a knob turn on a routed pass, and a note move after a deferred edit on a shared Score.
- Opt-in Blue Engine tests with captured PCM: remove a gain automation during a held note, hear the fixed value, turn the knob and hear it, undo and hear the curve again. The same for a BSB and a BlueX7 control.
- Captured PCM and files for effects that are off at Play: a missing table or sound file, a `fout` target that must stay byte-identical, a command that must never run, and each one turned on, including across a loop.
- The disk and plain realtime CSD of the fixtures, with off effects and Sends, compared byte for byte with the previous revision.
- Captured PCM for a knob read through filter variables, an effect knob in arbitrary code and a knob read at init rate, which changes the next note only.
- A compiled text field and a drawn line edited during a held note leave the sound unchanged, and the next Play has the new value.
- BlueX7 renders with two successive output-level edits, and lasting operator, feedback and LFO edits. They fail with the previous module.
