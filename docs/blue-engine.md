# Blue Engine playback and live edits

## GPUI project playback

The [GPUI workbench](../apps/blue-gpui/README.md#play-audio) plays a committed
project through an ordinary Blue Engine server. The project session captures
the document, revision, range, directory and grants. One cancellable
[host compilation](../rust/crates/blue-host/src/lib.rs) produces the Score,
controls, automation, effective clock and optional Mixer bindings. This
includes Play requests without host grants. Java, JavaScript and local WAV access are
independent project grants. Only use `--javascript` with trusted projects. The
native host runs a bounded QuickJS VM on a worker, without Node or host APIs.
This in-process VM shares the application process.

1. [Player](../apps/blue-gpui/src/engine.rs) owns the run. Its background
   worker uses the [native host adapter](../rust/crates/blue-host/src/engine.rs)
   to launch a separate process, verify the private peer and negotiate
   [qualified ordinary startup](../native/blue-engine/README.md#qualified-ordinary-startup).
   The adapter submits the orchestra and Score, installs supported curves and
   seeds initial controls before the first performance block. A Score submission
   acknowledgement confirms receipt. Check diagnostics and terminal state for the
   same pass to verify performance.
2. Reconcile progress and completion through `GET_ENGINE_STATE`. The engine's
   frame count and sample rate drive position relative to the committed range.
   Increasing frames can share a lifecycle sequence. When requested, use
   [acknowledged meter windows](../native/blue-engine/README.md#acknowledged-ordinary-mixer-windows)
   for normalized RMS, peak and interval maximum. Attribute readings to the
   active pass and compiled strip bindings.
3. Repeat only after natural completion with positive progress and zero Csound
   errors. Retire the old process before starting a fresh pass from the same
   plan. Stop, close and supersession invalidate old results before teardown.
   Cleanup commands require a proven peer. Reap the owned child if peer
   identity cannot be established.

The explicit CSD editor uses `--run-csound` with
`BLUE_ENGINE_REPORT_PROGRESS=1`. Read `BLUE_PROGRESS` microseconds from stdout
and the diagnostics from stderr. Use process exit status for completion.
A project can use this service for a compatible fixed Score after a known
capability mismatch. The current fallback requires Loop off and no compiled
control, gate, panner or meter bindings. Other startup failures surface in
Output. Standalone playback and disk generation have separate entry points.

Run the [native engine tests](../native/blue-engine/README.md#testing) and
[desktop checks](../apps/blue-gpui/README.md#checks) for lifecycle or wire
changes. Run actual audio-device checks separately. Shared audio and live
updates below describe Electron.

## Managed engine transport

GPUI and Electron use private IPC by default on macOS and Linux. Windows
uses [authenticated loopback TCP](../native/blue-engine/README.md#running).
For TCP, upgrade the desktop client and sidecar together. The parent pins a
fresh server identity and authorizes one client identity per child on both
the command and event sockets. Keep launch-name checks for process ownership.
The [qualification record](../openspec/specs/host-execution/evidence.md#authenticated-engine-sockets)
separates forced loopback checks from native Windows playback.

## Electron shared playback

When you change a Track's source, Blue changes which events reach the existing instruments.
When you move a delay, Blue changes the order in which the mixer calls existing processors.
When you replace an Orchestra instrument, Blue needs a fresh compiled program. These operations
have different owners and different points at which the result becomes audible.

## Follow one performance

| Layer                                                                                   | Responsibility                                                                                                                                                                     |
| --------------------------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| [BlueData](../packages/blue-data/src/blue-data)                                         | Owns the saved project. Generates the Csound orchestra, Score, channel names and mixer layout.                                                                                     |
| [Project audio coordinator](../packages/blue-app/src/main/project-audio-coordinator.ts) | Owns project audio lifetime. [Shared playback](../packages/blue-app/src/main/shared-project-playback.ts) prepares the program, holds media leases and reconciles document changes. |
| [EngineBridge](../packages/blue-app/src/main/engine-bridge.ts)                          | Manages a sidecar session. The [engine client](../packages/blue-engine-client/src) negotiates capabilities and encodes typed requests.                                             |
| [ZmqHandler](../native/blue-engine/src/ipc/ZmqHandler.cpp)                              | Receives control requests and publishes state and meters. Shared memory mirrors numeric channels for readers.                                                                      |
| [CsoundEngine](../native/blue-engine/src/engine/CsoundEngine.cpp)                       | Owns the Csound instance, performance thread, schedule, mixer publication and block processing.                                                                                    |

Score, Clips, Blue Live, MIDI and Piano Roll previews share one project Csound
instance and mixer. Track handoff changes the scheduled events, while
performance inputs keep their own activation identities. Whole-object
audition can request exclusive audio when the coordinator is idle. Disk
renders and reference renders start independent Csound performances.

**Render on Play** acquires project audio on demand and releases it after the last use.
**Always On** can keep a prepared host parked between runs. An explicit
Power on holds audio in either lifetime. Transport Stop ends sequenced playback and
clears Track overrides. Managed performance inputs drain independently. Audio Off,
project replacement and device loss invalidate the host. The coordinator waits for retirement before another start, including
cleanup of a host that finished starting after cancellation. A new run can reuse the same
device generation. Always check the native owner, run and required applied revision when
acting on a delayed reply.

### From Play to the first block

1. The desktop [Play handler](../packages/blue-app/src/main/main.ts) calls
   `startSharedScore`. The [engine session](../packages/blue-app/src/main/engine-session.ts)
   launches the sidecar when needed. On TCP the client checks the launch identity
   before creating the engine. The [Csound loader](../native/blue-engine/src/csound/CsoundLoader.cpp)
   checks the selected library separately from the sidecar's protocol features.
2. [Score preparation](../packages/blue-data/src/score/runtime-score.ts) separates
   startup dependencies such as the orchestra and routing from the events, timing
   and automation that can be revised during a run. Shared playback checks the
   generated program and native readiness before accepting transport commands.
3. [RuntimeScoreSession](../native/blue-engine/src/engine/RuntimeScoreSession.cpp)
   prepares a revision on the control side. The [publication slot](../native/blue-engine/src/engine/RuntimeScorePublication.h)
   transfers ownership to the performer. The performer can defer, reject or adopt
   the revision. The control side collects the result and reclaims old storage.
4. The app waits for the initial applied revision. A parked shared program can be
   ready before a musical run starts. An intact stock Score consumes its own score
   events and is prepared again for a new run.

### What happens in one Csound control block

One call to `csoundPerformKsmps` renders `ksmps` sample frames. The performance loop in
[CsoundEngine.cpp](../native/blue-engine/src/engine/CsoundEngine.cpp) sets the order.

1. An intact Csound Score can wait for Play without advancing Csound. In that state the
   loop sleeps until a transport command, revision, pending channel write or
   stop wakes it. A pause drains writes without advancing the mixer or score.
2. On a performing block, open the mixer boundary. The runtime scheduler resolves due
   commands, releases and starts, and evaluates the applicable automation. The separate
   performance input queue publishes managed notes for the same Csound block. Shared
   playback advances from native sample frames. The UI never drives the audio clock.
3. Csound runs the source instruments. They feed the generated buses. The generated
   [BlueMixer](../packages/blue-data/src/blue-data/csd-mixer-codegen.ts) processes strips,
   Sends, Subchannels and Master, writes the outputs and clears accumulators for reuse.
   A live insert runs **inside** this processing order at its pre- or post-fader position.
4. Complete the mixer block, consume queued channel batches and sample the meter mirror.
   A published mixer change earns an applied receipt only after the dispatcher ran and
   the Csound block succeeded. A successful control request alone cannot prove this.

### Managed performance input

[ProjectPerformance](../packages/blue-app/src/main/project-performance.ts) captures
the engine owner, session generation and currently applied targets. The main process
checks each workbench sender and derives source ownership on the host. A batch reserves
all its notes before native publication, including delayed starts. The
[native queue](../native/blue-engine/src/engine/ProjectPerformance.cpp) reserves its own
records and reports admissions, starts, releases and terminal receipts independently
of the transport schedule. Each voice releases through its captured Csound activation
reference, so a note-off from MIDI, Blue Live or the Piano Roll can coexist with a note
at the same pitch from another source. All Notes Off advances the cancellation epoch,
retires managed input and leaves the authored transport schedule running.

The render-on-play lifetime retains active performance uses until their terminal receipts.
Repeat arming is transient. It uses the current project values for interval and enabled
cells, skips missed periods and drains through the same trigger preparation as a manual
trigger. Power off clears runtime arming without changing the project.

Managed input has its own negotiated capability. Old peers preserve ordinary Score
playback. Projects that require the intact stock Score path can use a stopped Live-only
preparation when Power is requested. The compatibility CSD uses the same project
instruments and mixer with the legacy `BLUE_LIVE` macros. Legacy command lines remain
serialized without taking part in device or Csound startup.

Piano Roll preview requests carry the editor target, document revision, gesture and pitch
sequence. Main resolves canonical placement and current assignments, including Track
context when applicable. Tune and expand only the single raw note. A replacement retires
the previous token and a stale completion cannot start an outdated pitch. Preview state
lives in the audio session and never enters the project or Undo history.

### Channels, automation and mute

The [channel mailbox](../native/blue-engine/src/engine/RealtimeChannelMailbox.h)
passes whole batches of resolved channel pointers and values to the performer.
Each batch carries the binding generation so a recompilation cannot redirect a
stale pointer. [AutomationManager](../native/blue-engine/src/automation/AutomationManager.cpp)
resolves bindings again when the generation changes. The shared scheduler supplies
the project beat. Intact stock Score automation uses elapsed sample time.

Mute and Solo stage a complete vector in an inactive bank and commit it with a
token. The [gate publisher](../packages/blue-app/src/main/mixer-mute-solo-runtime.ts)
distinguishes a queued write, a drained write and the mixer's echo of the applied
token. Reuse the request identity when a reply is lost. See the
[gate protocol](../native/blue-engine/README.md#ordered-mixer-gate-writes).

### Sample rates and routing

Shared playback checks that the project rate is finite, positive and matches
the running engine. Csound and the selected output device must support it.
Shared playback, live Orchestra edits and standalone Clips accept positive
integer `ksmps` values and 1–256 outputs with stock Csound 7. The
[host guard](../native/blue-engine/src/csound/RuntimeScoreHost.h) mirrors
[`MAXCHNLS`](https://github.com/csound/csound/blob/7.0.0/include/coreDefs.h)
because Csound indexes fixed-size [peak and overload arrays](https://github.com/csound/csound/blob/7.0.0/include/csoundCore.h)
by output channel. The interleaved block size `ksmps * nchnls` must also fit
a signed 32-bit sample count. A device can have fewer outputs.
Scheduling uses the actual block size. Stretch preparation
also uses it for the excerpt end taper and includes it in the cache key.

With the mixer enabled, disable stereo panning above two output channels
and match effect input and output widths to the project. With the mixer
disabled, a stored pan setting has no effect on multichannel compilation.
This applies to realtime playback and to the single disk CSD.
The [mixer generator](../packages/blue-data/src/blue-data/csd-mixer-codegen.ts)
splits large sets of signals across `clear` statements with at most 1,998
inputs each. Csound 7.1 rejects a call with 1,999 inputs. This batching
keeps wide mixes within the opcode argument budget. New live effects use
the same channel bound. The native `LiveMixerColdWideTests` case checks
both opcode and instrument processors at output 256.

The [prepared reader](../native/blue-engine/src/csound/RuntimeScorePreparedReader.cpp)
requires a positive decoded rate, a representable source frame index and a
nonzero, representable fixed-point step at the selected project rate. When
only integer positions are supported, the source and project rates must match.
[Stretch preparation](../packages/blue-app/src/main/clip-stretch-preparation.ts)
writes a private WAV. Its rate must be a positive whole number of Hz and
`rate × channels × bytes per sample` must fit the unsigned 32-bit byte-rate
field. The existing cache and media bounds still apply. An unsupported
recording can prevent an audio clip from playing without disqualifying
instrument edits. The 6 kHz and 768 kHz regression cases test both sides
of the former range.

## Which music reaches a Track?

[RuntimeScoreSharedSession.cpp](../native/blue-engine/src/engine/RuntimeScoreSharedSession.cpp)
tracks the project position, local Clip positions, pending actions and the current source
of each Track. Suppose Drums and Bass follow Score and the user launches a bass fill.

- Until the agreed boundary Bass still follows Score. At that boundary release the
  departing sequenced voices on Bass, suppress its coincident written onset and start
  the fill once. Drums, project automation and the existing reverb continue.
- Track Stop or the end of a one-shot leaves Bass in **Clips stopped**. **Return to Score**
  rejoins at the current arrangement position. An ordinary note already in progress
  waits for its next authored onset. An eligible overlapping AudioClip resumes at its
  elapsed source and fade position. Both engine lifetime policies use this rule.
- A scene changes its prepared targets together. Keep Playing leaves a Track alone.
  An explicit seek cancels queued changes. An arrangement loop can carry them into
  the next pass. Running Clips keep their local phase.

[RuntimeScoreHost.cpp](../native/blue-engine/src/csound/RuntimeScoreHost.cpp) registers
Blue opcodes with the stock Csound 7 plugin API. The older Runtime Score path uses
`blueScoreBind`, `blueScoreReady` and `blueScoreControl` to track and release a specific
activation. Standalone Clips uses `blueClipVoice`. Shared voices use `blueSharedVoice`
and `blueSharedTime` for ownership and timing. Releasing by instrument number alone
would also cut another Track using the same instrument.

For prepared audio, `blueSharedReaderInfo` and `blueSharedReader` connect the generated
instrument to a [prepared reader](../native/blue-engine/src/csound/RuntimeScorePreparedReader.cpp).
Readers can share sample data while keeping independent cursors. Main retains the
media needed by old voices until native retirement confirms it can release the leases.
Only Track readers overlapping the selected Score range need media at startup.
Event-mode mute or solo can exclude a reader. Audio-mode gates keep it running so
unmuting reveals the correct phase. A backward seek can require earlier readers.
When Score joins running Clips, it follows the current beat and can continue past
the selected end. Both operations wait for any additional readers before taking effect.

Main tries the shared scheduler for ordinary SoundObject layers too. GenericScore and
PianoRoll events on untransformed layers have no Track owner. They participate in
Score transport, including loop wraps, without entering the Clips handoff table.
At a wrap, the scheduler releases the previous pass's activations and dispatches
the new pass in the same engine. Release tails, delay memory and the mixer survive.
Java's CommandlineRunner restarts a render here. Blue retains that behavior for
Track-free projects that need an intact Csound Score, including authored startup
events. Only startup can select this fallback. An incompatible edit leaves the
current performance running. See the [shared engine contract](../specs/129-shared-score-clips-playback/contracts/engine.md).

The startup Track inventory fixes the order of audio readers. For a newly added
Track that only plays existing sources, [the preparation step](../packages/blue-data/src/score/shared-startup-tracks.ts)
omits unused neutral strips from a detached copy while keeping the new Track in
the event inventory. It refuses new readers, instruments and routing dependencies.
Gate writes use the installed strip order. The project and Disk CSD retain all strips.

## How live instrument edits reach Csound

Development and packaged builds negotiate `live-orchestra-v1` with a
compatible shared host. The session checks that its startup program supports
live editing before accepting an Apply.
The [layout compiler](../packages/blue-data/src/blue-data/live-orchestra-plan.ts)
orders private numeric addresses by public instrument ID. Each eligible Generic or BlueSynthBuilder
source has an initial address and up to 15 reserved replacements. A separate
worker prepares a new definition. The audio thread adopts a ready address for
future attacks at a control-block boundary. Old voices keep their definition.
`blueOrchestraVoice` restores authored p1, p2 and p3 in the instrument body,
and `blueOrchestraTime` restores the host fields at its end. The bus and mixer
execution order stay fixed. See [stock compilation](../native/blue-engine/src/csound/StockOrchestraRevision.cpp)
and [publication](../native/blue-engine/src/engine/OrchestraRevisionPublication.cpp).

Blue checks the boundary of a single voice and Csound compiles its DSP.
The [parsed orchestra investigation](../specs/131-dynamic-orchestra-crud/orchestra-tree.md)
shows why speculative parsing on the performing instance can affect later notes
even after the draft tree is deleted.

An edit can contain long statements, including a single multichannel `outch`.
The [revision protocol](../specs/131-dynamic-orchestra-crud/contracts/engine.md)
carries one source body per edit. The native compiler accounts for the entire
generated instrument, including its wrapper, against the remaining session
budget of 16 MiB and 1,024 compile attempts. Csound can retain resources after
a failed compile. Blue checks the budget before invoking the compiler.
There is no separate line or replacement body length preset. For fixed
code, the dependency scan limits macro expansion work to one million
characters regardless of the size of the original text. Exact retries
share a separate 16 MiB history of up to 128 receipts. An evicted request
returns a gap and cannot trigger another compile.
The ordinary and live code paths share the [mixer output argument parser](../packages/blue-data/src/blue-data/blue-mixer-out.ts).
A mixed voice ends in one `blueMixerOut`. Its startup marker records all
available buses in channel order. As in the ordinary renderer, the compiler
writes the first `min(nchnls, argument count)` buses. Native validation checks
the bus identity, order and width before accepting a replacement.

With mixing disabled, `blueMixerOut` expands to `outc`. Instruments can also
write directly using stock Csound output statements, including multiple
`outch` calls. The [shared opcode list](../native/blue-engine/src/csound/LiveOrchestraScope.h)
applies only at statement boundaries. Both layers check output arguments
for forbidden dependencies and reject incomplete `outch` pairs before
calling `csoundCompileOrc`. Filter calls such as
`zdf_ladder(asig, 800, 0.5)`, division, arrays and local control flow pass
through to Csound. Compiler errors leave the current binding in place.
When a replacement fails while initializing a note and Csound can safely
continue, the engine skips the failed onset and restores the last source.
Blue reports the failure and excludes that run from sample parity evidence.

The [scope lists](../native/blue-engine/src/csound/LiveOrchestraScope.h) identify
operations that interact with scheduling, host state, global resources and I/O.
The [project check](../packages/blue-data/src/blue-data/live-orchestra-fixed-bsb.ts)
and [native check](../native/blue-engine/src/csound/StockOrchestraRevision.cpp)
allow reads of `sr`, `kr`, `ksmps`, `nchnls`, `nchnls_i`, `0dbfs` and `A4`.
They protect these values and scheduled p-fields in assignment and opcode
destinations, including typed outputs, tuples and loop counters. For example,
`loop_lt iChannel, 1, nchnls, Next` reads the layout. Putting `nchnls` first
would instead overwrite a value visible to the next instrument. Stock Csound
accepts that write, so checking its compiler result alone cannot preserve
the rest of the performance.
Run `node packages/blue-data/scripts/generate-live-orchestra-scope.mjs` after
changing them. A data test checks the generated copy. These checks assume
trusted project code. They cannot guarantee bounded execution, deterministic
output or isolation of an arbitrary opcode.

Shared scheduling has a separate eligibility check. A Generic Instrument
that uses a literal string or a different fixed output can keep its exact
compiled program and participate in a loop without replacement slots.
Blue checks instrument references, scheduling and fractional note IDs even
when every source stays fixed. A project that needs Csound to own the Score
still uses standard playback.

### Reusing installed dependencies

The ordinary startup CSD installs project and instrument globals, UDOs and
function tables once. Numbered Score tables with a literal zero start remain
in the Score in declaration order. Timed replacement and deletion cannot
follow a parked or looped musical clock. The performed disk reference retains
the same table rows when replacing the tempo statement. Csound handles the
GEN routine and table contents.

[Source bindings](../packages/blue-data/src/blue-data/live-orchestra-source-bindings.ts)
capture ordinary UDO collision renames and widget substitutions before emitting
each voice. Apply expands the detached authored text using the installed
parameter and string channel names. A knob value can change while its channel
identity remains the same. The reconciler checks authored startup declarations
across instruments because a voice may call another instrument's UDO. Changed
declarations or incompatible substitutions prevent submission of a new body.
The performing instance never receives a speculative global or UDO definition.

After `csoundCompileOrc` compiles the private voice and before publication,
`compatibleCompiledVoice` follows the resolved opcode entries and operand
storage in Csound's compiled instrument templates. It follows nested calls
by installed UDO identity, including the selected overload, and carries
protected input positions through `xin`. This detects writes through aliased
operands as well as direct writes. Only the generated wrapper and the verified
mixer route may update their respective protected destinations. A rejected
private address stays out of dispatch. This validation runs on the preparation
worker and needs no extra performing engine.

For a project BlueSynthBuilder, the editable field is `instrumentText`.
Always-on helpers keep the source fixed. Blue also preserves the original
address when relocation could lose
fractional note precision or displace a later fixed BSB. The startup
signature includes the editor type, so converting an instrument cannot
reuse a different editor's pending revision.

The [fixed-source check](../packages/blue-data/src/blue-data/live-orchestra-fixed-bsb.ts)
can admit an unchanged BlueSynthBuilder alongside those instruments. It preserves
the public numeric address so a verified fractional self-event still reaches its
parent. Generated always-on inserts start once at the first musical block.
Starting an insert at device open would advance a chorus oscillator through
the parked interval. For verified BSB definitions, `blueOrchestraClock:k()`
uses Csound's local control counter with the initial device-only frames removed
from explicit `timek:k()` calls. The clock and helpers keep running across
wraps and warm restarts. Disk compilation keeps the original opcode.
An incompatible dependency or insufficient address space prevents live replacement.

The [main-process reconciler](../packages/blue-app/src/main/live-orchestra-reconciliation.ts)
tracks authored and accepted versions separately. Apply settles the editor
transaction and verifies that the canonical body matches the settled text.
The selected instrument owns
the action across editor tabs. A change of selection, document, generation
or hosting window cancels a pending submission. Once main takes ownership,
the editor checks the version and sequence before displaying any failure.
Blank Add waits for explicit Apply after typing. Complete compatible structural
edits request preparation after project history accepts them. With
`live-orchestra-structural-v1`, the startup program can reserve dormant
numeric sites for later instruments and existing Tracks. A compatible new
source can feed the default route already compiled in the graph. Withdrawal
stops future attacks for that owner and retains active voice leases. Renumber
can withdraw and install the same owner in a single publication. A new owner
reusing a public ID gets a distinct native identity.

The shared scheduler resolves assignable Track notes at onset against the
current instrument binding. It retains the original p1 for Clear and checks
that the fallback target is still valid. Explicit targets and audio readers
retain their compiled bindings. Score preparation uses a detached projection
of the startup program so a pending source or mixer edit cannot silently
become part of an unrelated Score update.

Apply validates the document, owner, generation and version. A compile refusal
leaves the accepted address active. History retains the previous and replacement
sounds while their entry remains undoable. If Undo crosses a claimed block,
the reconciler honors the reversal before a newer waiting operation proceeds.
If Redo arrives during cancellation or reversal, the queue compares the
requested version with the version that actually won the previous block.
A fresh audio session and ordinary disk rendering use the current project text.
See [Spec 131 verification](../specs/131-dynamic-orchestra-crud/quickstart.md).

Cancel and Stop return a successfully compiled private address to the pool
if the performer never claimed it. The compiler isolates addresses whose
contents are uncertain. Sounding voices retain their leases. Score preparation
checks the Orchestra revision before and after reading its bindings. Main
retries a refused preparation only while the same session, run, base revision
and user request remain current.

At startup, each fixed insert calls `blueOrchestraHelperReady` at the end of
initialization. Blue checks those receipts after the first musical block.
A voice failing in that block cannot by itself make a successful insert look
like a failed startup.

When a loop changes, the final onsets of the old Clip and the first onsets of its
replacement can fall in one control block. Both count toward the same admission
limit. A stock Csound allocation limit such as `maxalloc` can also suppress a valid
note. The host brackets dispatch with an arm and a receipt, comparing Csound's
error count to distinguish a suppressed onset from an initialization error.

A successful compilation cannot guarantee that a later note's p-fields will
initialize the instrument. For a body change with the same owner and route,
[StockOrchestraRevision](../native/blue-engine/src/csound/StockOrchestraRevision.cpp)
retains the predecessor address. If initialization fails, the scheduler first
acknowledges the failed starts and checks the surviving voice order. When that
order permits a rollback, it restores the predecessor for future notes and
reports a sequenced failure to main. The editor can then show the failed draft
and the version still playing. The missed attack stays silent and invalidates
the capture for parity testing. A structural change or a surviving voice that
prevents safe rollback still faults the host.

A newly started voice can also occupy the last usable address between
preparation and publication. Blue retries this transient conflict for up to
250 ms. Compiler budget exhaustion and incompatible routes remain refusals.

## How an effect moves, starts and retires

### Compile the fixed parts once

[The mixer plan](../packages/blue-data/src/mixer/live-mixer-plan.ts) assigns stable identities,
ordered pre- and post-fader sites including empty chains, send positions and control bindings.
It checks channel width, identities and capacity. The generated orchestra carries a
`;@blue-live-mixer-v1` declaration. [LiveMixerHost](../native/blue-engine/src/csound/LiveMixerHost.cpp)
reads it and registers the mixer opcodes. The native engine knows which entries to run.
Csound still computes each effect's audio.

For enabled startup effects, the generator uses `create opcoderef(...)` and `init`
to store initialized Csound user-defined opcode instances in an `Opcode[]`.
Each block, `blueMixerCount` and `blueMixerEntry`
supply the ordered operations for a site. The generated loop calls `perf` on the selected
object or runs an existing send tap. A move changes the order and retains the object's
delay memory and controls. A second copy has an independent identity and state.

### Insert a processor that was absent at startup

A new processor needs initialization before it can enter the chain. Blue calls these
**cold** inserts. The generated program reserves 16 reusable positions for a
compatible session. [StockColdMixer](../native/blue-engine/src/csound/StockColdMixer.cpp)
validates the definition and bindings, gives them private names and calls
`csoundCompileOrc` on the **same** Csound instance from the control path. Preparation
can take time. Measure both preparation latency and audio deadlines.

- The opcode path installs private user-defined opcodes and initializes a scalar
  `Opcode` object for the reserved slot. Equivalent definitions can reuse compiled code.
- With `live-mixer-instr-v1`, an eligible self-contained effect body can use a private
  Csound `InstrDef` and `Instr`. The mixer passes audio through slot-local buses and
  explicitly calls `perf` at the insert position. Before recycling an occupied instrument
  slot, the cleanup instrument calls `delete`, native code waits for
  `blueMixerColdReleased`, then removes the old definition as needed.

The reusable positions, definition cache and cumulative compiler budgets are separate
limits. Recycling a slot does not refund every compilation. A refusal leaves the
authored edit in project history. Check the effect diagnostic and the last audible
revision before assuming what the listener hears.

### Publish a complete chain

1. [Commit reconciliation](../packages/blue-app/src/main/live-mixer-commit.ts) handles edits,
   Undo and Redo. [Live mixer reconciliation](../packages/blue-app/src/main/live-mixer-reconciliation.ts)
   compares the desired chain with the last confirmed one. It sends a document ID,
   engine generation, request ID, base audible revision and desired project revision.
2. [MixerRevisionPublication](../native/blue-engine/src/engine/MixerRevisionPublication.cpp)
   validates the base and prepares one complete candidate. Publish makes it eligible
   for the next processing block, independent of Clip quantization. Cancellation can
   win before adoption. Inspect the same request after an uncertain reply.
3. `blueMixerEnd` confirms that the generated mixer reached the end of the chain.
   A successful adoption advances the native audible revision by **one**. Project
   revisions can skip numbers. Check the applied receipt and frame against the request.
4. The `live-mixer-v2` capability governs chain updates. The startup marker
   stays at v1 because its format is unchanged. A chain token with bit
   `0x8000` set identifies an installed, bypassed processor. A Send cannot
   carry this flag. Snapshot recovery checks the flag and compares owners
   by their underlying token.

### Smooth edits without replaying a processor

Blue computes a linear wet/dry ramp over `max(2, round(sr * 0.010))` samples,
including both endpoints. The incoming signal feeds both paths during the
ramp. Bypass stops calling `perf` at the first block after the fade, keeping
the Csound instance and delay memory. Re-enabling reverses from the current
wet fraction. Removal releases the processing slot after the fade. Undo starts
stateful DSP with fresh storage, even during a fade. Proved history-free
processors can reuse their original storage. A startup allocation can stay
resident in Csound until the session ends.

Moving an effect preserves its instance. A move, destination change or
Subchannel removal can change several inputs at once. `blueMixerTopologyChanged`
flags the adoption block. The generated mixer adds the difference between
the preceding output sample and the first sample of the new mix on each
Master channel, then ramps this correction to zero over 10 ms. The same
smoothing applies when the last stereo insert changes a mono strip’s pan law.
This evaluates every surviving effect once per block. The performed disk CSD
derives transitions from the authored snapshots and the applied sample times.
Note releases and Disk **Extra render time** remain independent.

See the [mixer protocol](../specs/130-live-mixer-effects/contracts/mixer-revision.md) and
[history rules](../specs/130-live-mixer-effects/contracts/mixer-history.md) for failure,
automation, scoped string and numeric writes, and recovery.

### Negotiate routing at startup

Development and packaged builds use dynamic routing when the engine advertises
`live-mixer-routing-v1` and the session can initialize the routing manifest.
The fixed mixer remains available to older engines and sessions that cannot
admit routing. A routing change that the running session cannot apply stays
pending. See the [routing engine contract](../specs/132-dynamic-mixer-routing/contracts/engine.md).

Adding or enabling a Send opens its gate over 5 ms, beginning with the first
control block. The independent performed CSD applies the same ramp.
Disabling or deleting an enabled Send stops that tap on the accepted block.
The destination Subchannel continues to process any tail. To avoid a click without running
the old route twice, the mixer starts each Master lane at its last output
sample and fades the correction to zero over 10 ms. The performed disk CSD
uses the same boundary. Closing an already disabled Send needs no correction.

Score edits keep the installed strip and effect identities. Blue projects the
current automation onto matching parameters and takes Extra Render Time from
the project. Changing the compiled panning configuration requires reopening
audio. A new stereo Subchannel has one live Balance control in version 1.
Stereo Pan and Dual Pan need additional controls, so Blue leaves those edits
pending until the next audio session.

Engines advertising `live-mixer-route-automation-v1` also accept automation
for new Send amounts and for the levels and balance of new Subchannels. Main stages new curves
before the route edit. The native automation manager resolves their names
against the active graph and evaluates the current project beat on adoption.
The slot and incarnation keep old curves away from replacements. Main retires
removed bindings after confirmation. Electron keeps its startup bindings on Csound channels.
See the [port lifecycle](../specs/132-dynamic-mixer-routing/contracts/engine.md#runtime-automation).

Electron uses the original route automation capability. Rust also requires
`live-mixer-route-automation-handoff-v1` before enabling automation on a new
route. This guarantees that a pending manual write cannot displace a held
curve on the next block. Older engines can continue to accept manual edits.

An engine with `live-mixer-startup-send-automation-v1` also exposes a
routing port for each saved Send in the initial graph. Its token and
incarnation address that Send only while the same attachment owns it.
See the [engine contract](../native/blue-engine/README.md#automation-on-mixer-routes)
for initial curve staging, readiness and the recompile guard.

### Routing order, controls and metering

The main process validates the complete proposed graph, including muted
or disabled edges. One accepted revision changes the graph at a control
block boundary. Sources run first. The mixer then processes Subchannels in
reverse postorder, traversing outputs before ordered Sends to match the
saved mix. Master runs last. An earlier tap hears only the processing
before its position. A separate output to the same bus adds a second path.

The renderer identifies strips independently of their labels. A restored
Subchannel needs a fresh native incarnation. Control messages from an earlier
occupant cannot target the reused slot. Route meters also clear accumulated
power and peak on reuse. The engine stores dynamic meter values in a bounded
native buffer, avoiding Csound channels for unused Subchannels. Fixed strips measure each block’s mean square with
`downsamp` over all `ksmps` samples. They average those values until the
roughly 30 Hz peak update and take one square root. The raw display window
matches the meter for a new Subchannel and avoids a per-sample smoothed RMS
calculation. No meter participates in the Master signal path.

## What happens to instrument edits?

[Project reconciliation](../packages/blue-app/src/main/project-runtime-reconciliation.ts)
classifies each document patch. The saved Orchestra and the currently compiled program
can temporarily differ.

| Operation                                                              | Behavior during playback                                                                                                            |
| ---------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------- |
| Read, rename or edit comments                                          | Read the project model. Metadata alone requires no audio work.                                                                      |
| Change a supported widget, preset or BlueX7 control                    | Update the existing binding if live reconciliation supports the field.                                                              |
| Start or release a note                                                | Act on an activation of an already compiled instrument.                                                                             |
| Edit an eligible instrument body and choose Apply to Audio             | Compile a private definition and switch future attacks after confirmation. Earlier voices retain their releases.                    |
| Add, rename an ID, disable, remove or replace a source                 | Prepare a compatible structural change from the accepted project edit. The startup program must have a suitable position and route. |
| Make the existing Score or Clip notes use a different Track instrument | Update assignable notes at onset while retaining the original targets for Clear. Explicitly addressed notes keep their targets.     |
| Edit unsupported dependencies or exhaust reserved capacity             | Keep the written project change and the last accepted sound. Loading a fresh Project Audio session uses the authored version.       |
| Evaluate Code                                                          | Submit explicit orchestra or Score text to the current Csound instance. Csound determines the effect of the text.                   |

The toolbar and MCP report the shared transport and its owning document.

Evaluate is a separate capability and uses the active engine owner. Orchestra and
Score text go to the corresponding Csound API. The performer pauses at a control
boundary for submission. The native path preserves runtime diagnostic handlers,
refreshes cached channels after compilation and reports Csound diagnostics to the
caller. A submitted score event can still fail later, when its instrument starts.
Disconnects can leave the outcome unknown. Blue does not replay evaluation text.

Deterministic performance parity compares equivalent events and applied definitions
through the same mixer with an independent single disk CSD. Arbitrary evaluation can
change runtime state outside the project. A fresh start and an ordinary disk render
use the authored project. Reproducible evaluated events can be compared with an
explicit disk equivalent.

The generic `COMPILE_ORC` path rejects a runtime schedule or a running live mixer.
Where allowed, the engine joins the performer at a block boundary and rebuilds cached
channel pointers around compilation. Live Orchestra and live effects each have a
separate private definition protocol and both use the stock compiler. Editing
effect source requires a fresh session. Live changes to Subchannels and Sends
use the negotiated routing path.

## Verify a change

- Build from the [native README](../native/blue-engine/README.md). Run
  `blue-engine --probe-csound --json` on the executable the app will actually use.
  Check `engine.features`, `csound.runtimeScoreHost` and then session readiness.
  A loadable Csound library alone does not establish opcode support.
- When tracing a prepared file, distinguish the [confined WAV render](../native/blue-engine/src/csound/ConfinedRender.cpp)
  from the reader that consumes the result. On Windows the Csound soundfile
  callback opens the inherited WAV output descriptor. The shared reader then
  operates on prepared samples during playback.
- [Render to Disk](../packages/blue-app/src/main/render-to-disk.ts) checks the destination
  against the original recordings before rendering and again before publishing a staged
  file. Preserve native path traversal until the filesystem resolves symlinks. Collapsing
  `..` before that step can hide a reference to the same recording.
- Run `pnpm --filter @blue/engine-client test`, `pnpm --filter @blue/engine-native test`
  and `pnpm --filter @blue/engine-native test:integration`. Set `BLUE_ENGINE_PATH` to
  the built executable for the app's [shared](../packages/blue-app/src/main/shared-playback-parity.integration.test.ts)
  and [mixer](../packages/blue-app/src/main/live-mixer-parity.integration.test.ts) parity suites.
  The [audio CI workflow](../.github/workflows/audio-clip-correctness.yml) lists the
  test requirements for cold inserts and original and processed readers.
- The [live Orchestra parity suite](../packages/blue-app/src/main/live-orchestra-parity.integration.test.ts)
  compares a looping Clip with a live edit and stereo mixing to a single disk
  CSD at 32, 44.1, 48, 88.2, 96 and 192 kHz in both engine modes. Additional
  cases cover mono, four-channel mixing, and direct four- and eight-channel
  output with non-power-of-two blocks. The 128-channel cases exercise both
  direct and mixed output, including the last channel, at 12 kHz with
  `ksmps=24`. Keep 44.1 and 48 kHz as the standard
  performance benchmarks.
- A normal Disk CSD renders the authored project. To compare an interactive performance,
  collect the [native master and action receipts](../native/blue-engine/src/engine/SharedPlaybackCapture.h).
  Reproduce the same timed actions and initial state in a single standalone CSD using
  the [shared reference](../packages/blue-data/src/blue-data/shared-playback-reference.ts)
  and [performed mixer](../packages/blue-data/src/blue-data/csd-performed-mixer.ts).
  Compare all output channels through the tails. This test does not record live edits
  into a user's arrangement.
- Exact sample comparisons and physical callback continuity answer different questions.
  Follow the [performance guide](performance-testing.md) and the [shared playback](../specs/129-shared-score-clips-playback/quickstart.md)
  and [live mixer](../specs/130-live-mixer-effects/quickstart.md) procedures for device evidence.
