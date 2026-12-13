# Blue Engine playback and live edits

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

Score and Clips share one project Csound instance, transport and mixer. A private
effect runs inside that instance. [Blue Live](../packages/blue-app/src/main/blue-live-engine.ts)
still owns a separate session. The shared coordinator handles exclusive requests for
Blue Live and audition, including releasing parked audio and rearming it afterwards.
Disk renders and reference renders start their own Csound performances.

**Render on Play** acquires project audio on demand and releases it after the last use.
**Always On** can keep a prepared host parked between runs. A transport Stop ends a
musical run and clears Track overrides. Audio Off, project replacement and device loss
invalidate the host. The coordinator waits for retirement before another start, including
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
   loop still consumes pending channel writes. It does not execute the mixer.
2. On a performing block, open the mixer boundary. The runtime scheduler resolves due
   commands, releases and starts, and evaluates the applicable automation. Shared
   playback advances from native sample frames. The UI never drives the audio clock.
3. Csound runs the source instruments. They feed the generated buses. The generated
   [BlueMixer](../packages/blue-data/src/blue-data/csd-mixer-codegen.ts) processes strips,
   sends, submixes and master, writes the outputs and clears accumulators for reuse.
   A live insert runs **inside** this processing order at its pre- or post-fader position.
4. Complete the mixer block, consume queued channel batches and sample the meter mirror.
   A published mixer change earns an applied receipt only after the dispatcher ran and
   the Csound block succeeded. A successful control request alone cannot prove this.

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

The development app negotiates `live-orchestra-v1` with a compatible shared host.
Packaged builds require `BLUE_TEST_LIVE_ORCHESTRA=1` for qualification.
The session still checks that its startup program supports live editing.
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
The ordinary and live code paths share the [mixer output argument parser](../packages/blue-data/src/blue-data/blue-mixer-out.ts).
An editable voice ends in one stereo `blueMixerOut`. The compiler verifies the
startup expansion against the resolved buses. The native engine also checks
the expanded writes before calling `csoundCompileOrc`. Filter calls such as
`zdf_ladder(asig, 800, 0.5)`, division, arrays and local control flow pass
through to Csound. Compiler errors leave the current binding in place.
When a replacement fails while initializing a note and Csound can safely
continue, the engine skips the failed onset and restores the last source.
Blue reports the failure and excludes that run from sample parity evidence.

The [scope lists](../native/blue-engine/src/csound/LiveOrchestraScope.h) identify
operations that interact with scheduling, host state, global resources and I/O.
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

For a project BlueSynthBuilder, the editable field is `instrumentText`.
Blue compares the detached widget expansion with the authored body and
verifies the routed output against stock compilation. A substitution,
always-on helper, embedded UDO or global dependency keeps the definition
fixed. Blue also preserves the original address when relocation could lose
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
A fresh audio session and ordinary disk rendering use the current project text.
See [Spec 131 verification](../specs/131-dynamic-orchestra-crud/quickstart.md).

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
**cold** inserts. The generated program reserves 16 reusable positions when the cold
bank is enabled. [StockColdMixer](../native/blue-engine/src/csound/StockColdMixer.cpp)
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
4. A removed stateful effect receives silence and contributes its tail before the
   first remaining successor at its old site, or at the site's end. Its ten-second
   limit includes a final ten-millisecond fade. Undo can reattach a draining instance.
   After retirement a stateful processor needs fresh storage. Disk Extra render time
   is independent of this limit.

See the [mixer protocol](../specs/130-live-mixer-effects/contracts/mixer-revision.md) and
[history rules](../specs/130-live-mixer-effects/contracts/mixer-history.md) for failure,
automation, scoped string and numeric writes, and recovery.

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
| Recompile Blue Live                                                    | Stop and start its session from a newly generated CSD. Evaluate Orchestra submits text to the current session separately.           |

The toolbar and MCP report the shared transport and its owning document.
Evaluate Code uses Blue Live when running. During shared playback the editor
directs users to stop playback and start Blue Live before submitting code.

The generic `COMPILE_ORC` path rejects a runtime schedule or a running live mixer.
Where allowed, the engine joins the performer at a block boundary and rebuilds cached
channel pointers around compilation. Live Orchestra and live effects each have a
separate private definition protocol and both use the stock compiler. Editing effect source,
changing bus topology and creating or rerouting sends also fall outside live insert moves.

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
  flags for cold inserts, original and processed readers, and both sample rates.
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
