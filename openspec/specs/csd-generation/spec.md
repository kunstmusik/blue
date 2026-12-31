# CSD Generation Specification

## Purpose

Generate complete Csound documents and playback data from validated Blue projects. The [coverage matrix](evidence.md#coverage-and-boundaries) records supported score, instrument, mixer and runtime forms.

## Requirements

### Requirement: Isolated generation

Compilation MUST borrow a valid project and return fresh, detached results. A failed load MUST block document generation until a successful replacement. Unsupported syntax, invalid profile settings and unavailable host services SHALL produce diagnostics without changing project XML or returning stale output.

#### Scenario: Active script without a runtime

- **WHEN** an active score needs script evaluation and no host provides it
- **THEN** compilation identifies the failing project path, preserves the script source and performs no execution.

### Requirement: Profile-specific rendering

Realtime and disk generation MUST match complete TypeScript output for supported inputs, including section formatting, clocks, placement, note processing, routing, automation and tails. The selected profile MUST validate audio settings before assembly. Render-only instruments and events SHALL remain local to the call.

#### Scenario: Selection with whole-project disk output

- **WHEN** a project has a selected end and disk settings request the whole project
- **THEN** realtime output includes the temporary exit instrument and 0.1-beat note while disk output uses the full project and disk audio settings.

### Requirement: Function-table allocation

Each allocation cursor MUST skip authored positive table numbers, absolute literal global ftgen numbers and its own explicit reservations.

#### Scenario: Independent reservations

- **WHEN** a caller reserves the next available number on one cursor
- **THEN** another fresh cursor still offers that number and the project XML is unchanged.

### Requirement: Playback preparation

Realtime playback and Blue Live MUST return the applicable instrument, parameter, panning, gate and MIDI bindings. Scheduled and shared runtime generation SHALL return startup data, ordered events, enabled targets and a dependency signature. The host owns scheduling and playback.

#### Scenario: Preparing a shared runtime

- **WHEN** a caller prepares a supported shared score
- **THEN** the result contains the startup plan and ordered events without launching a process, opening an audio device or modifying the score.

### Requirement: Rendering retained project content

Newly readable data MUST be preserved regardless of runtime availability. Generation SHALL use verified semantics or report a diagnostic when a requested operation needs unsupported behavior. A load or copy MUST NOT request host access.

#### Scenario: Unsupported execution in a valid document

- **WHEN** a readable score needs an unavailable runtime during generation
- **THEN** compilation reports the relevant limitation without producing an incomplete CSD or altering the project

### Requirement: Portable score generation

For supported events the portable compiler SHALL resolve numeric carry, relative starts and arithmetic, generate tracker notes from typed grids, and allocate per-render line tables and voices. It MUST preserve the source and report unsupported or invalid input without publishing partial output.

#### Scenario: Relative and computed notes

- **WHEN** a numeric i-event uses a supported prior field, relative start or bracketed expression
- **THEN** the resolved values follow the score reference before time transforms and note processing

#### Scenario: Tracker grid

- **WHEN** an active tracker contains configured columns and rows
- **THEN** generated notes follow its instrument, note template, step timing, ties and OFF boundaries

#### Scenario: Control lines

- **WHEN** a timeline contains multiple audible line objects
- **THEN** allocation respects authored numbers, reuses matching generated resources and limits phase playback to the selected region

#### Scenario: Invalid or unbounded input

- **WHEN** generation encounters invalid values, an unavailable voice or a work limit
- **THEN** the operation returns a diagnostic and leaves canonical XML and subsequent generation independent

### Requirement: Automated private audio voices

The portable compiler SHALL allocate isolated voices for supported Audio Machine placements, including migrated Sound objects. It MUST map the authored controls to each sounding interval, merge supported local opcodes and leave the canonical project unchanged.

#### Scenario: Clipped audio placement

- **WHEN** playback or export begins within a supported automated Audio Machine
- **THEN** the compiler uses the interpolated value at that position and includes the remaining control points within the placement

#### Scenario: Repeated voice templates

- **WHEN** multiple placements use the same local opcode or parameter identity
- **THEN** each placement has independent controls and the orchestra resolves opcode definitions without collisions

#### Scenario: Unavailable context

- **WHEN** a placement needs unsupported timing or private resources
- **THEN** compilation returns an actionable diagnostic and the document remains reusable for subsequent edits and renders

### Requirement: Per-project generation regression checks

Portable verification MUST check every bundled project path and source digest against a reviewed manifest without executing project code or changing source files. For each distinct input, original and canonical reload SHALL agree on both complete host-free CSD profiles or the exact first missing-runtime diagnostic.

#### Scenario: Offsetting coverage changes

- **WHEN** one supported project stops generating and another starts generating
- **THEN** verification identifies the changed projects even when the coverage totals are unchanged

#### Scenario: Changed output or inventory

- **WHEN** an output profile, diagnostic, source digest or set of example paths differs from the reviewed baseline
- **THEN** verification fails with the affected path and difference and leaves the baseline untouched

### Requirement: Render named piano roll instruments

For generated PianoRoll events the compiler SHALL support a quoted instrument name as the first score field. This exception SHALL leave the numeric and Machine syntax of other score sources unchanged. Template expansion SHALL respect the score event byte limit before allocating an expanded string.

#### Scenario: Use a named instrument

- **WHEN** a roll's template expands `<INSTR_ID>` for an authored name such as `Soft Chord`
- **THEN** the generated event preserves that name as a single quoted instrument and retains the other p-fields

#### Scenario: Reject ambiguous instrument substitutions

- **WHEN** a name inserted into a quoted instrument through `<INSTR_NAME>` would alter the field boundaries or inject another event
- **THEN** compilation returns a diagnostic without emitting a partial score or changing the project

### Requirement: Multi-value BlueSynthBuilder replacements

Generation MUST resolve the individual slider and axis names and their linked parameters using the live TypeScript contract.

#### Scenario: Expand multiple values

- **WHEN** an instrument refers to multiple bank entries and both XY axes
- **THEN** the resulting CSD uses the corresponding values or parameter bindings on native Rust and WASM

### Requirement: Independent send inclusion and output reachability

The compiler SHALL distinguish an included route from a path reaching Master. Muting an explicitly soloed Subchannel closes its outgoing gates while preserving inclusion of upstream sends to that solo.

#### Scenario: Muted solo with a dry path

- **WHEN** a single unmuted source sends to a muted soloed Subchannel and both outputs feed unmuted Master
- **THEN** the ordered gates for send, source output, Subchannel output and Master output are 1, 0, 0, 0. The source indicates an included send with no reachable audible output and the rendered signal is silent

### Requirement: Media-aware mixer panning

Playback and disk generation SHALL follow the TypeScript reference for resolved track layout and panning, including application of law and off-center boost to eligible signals.

#### Scenario: Track to mixer routing

- **WHEN** a supported linked Track with a simple mono or stereo clip plays with Mixer enabled
- **THEN** the signal enters its assigned source strip once and follows the strip’s processing and gates. It cannot also bypass Mixer through a direct output

#### Scenario: Verified mono

- **WHEN** a linked track contains only confirmed mono clips and has no stereo-generating effects
- **THEN** its mono signal uses the mono panner exactly once. A mixed, stereo or unclassified layout cannot take this path

#### Scenario: Channel separation

- **WHEN** an isolated stereo side is rendered at full and zero width and with crossed Dual Pan positions
- **THEN** the per-output gain and placement follow the reference. Balance ignores the project pan law and a mono output receives no stereo law

#### Scenario: No implicit media access

- **WHEN** a portable caller supplies no usable media metadata
- **THEN** the portable model performs no I/O and cannot infer mono from a filename. Existing host requirements and missing-file diagnostics remain intact

### Requirement: Optional mixer meter generation

Metered playback generation SHALL expose a deterministic map from compiled source, Subchannel and Master meter keys to their original strips and output count, together with matching gated RMS and sample-peak taps.

#### Scenario: Request metered playback

- **WHEN** a caller explicitly requests metering for an enabled mixer in realtime playback or Blue Live generation
- **THEN** the CSD and bindings match TypeScript for ordinary inputs and preserve the original strip assignment when dependency order differs from display order

#### Scenario: Colliding meter prefixes

- **WHEN** two distinct Subchannel aliases share a truncated meter prefix and process in reverse dependency order relative to their stored positions
- **THEN** each declaration, binding and tap uses the same uniquely suffixed key for the same Subchannel, even where allocating a second time after sorting would swap owners

#### Scenario: Suppress instrumentation

- **WHEN** a caller generates a disk render, requests no meters or uses a disabled mixer
- **THEN** no meter taps or binding map are produced and all previously supported unmetered results and diagnostics are preserved

#### Scenario: Prove independence

- **WHEN** a muted source shares a caption with an active strip, or only its send reaches a soloed bus
- **THEN** each meter taps its own gated output. The audible bus and silent direct output have separate, unambiguous bindings

#### Scenario: Portable parity

- **WHEN** the same project and request are compiled on native Rust, Node WASM and browser WASM
- **THEN** typed results agree without host pointers, runtime document keys or XML changes. Invalid options fail without modifying the document

### Requirement: Attribute compiled parameters to instrument and mixer owners

Playback preparation SHALL associate every supported compiled control with its intended project owner and update policy. The compiler MUST preserve existing output for unchanged projects and report unresolved required bindings before returning playable output.

#### Scenario: Same captions and independent owners

- **WHEN** a project contains a BSB instrument, a Track instrument, same-name effects, a send and a mixer gain
- **THEN** reachable supported controls resolve in deterministic reference order to independent destinations, and reordering owners and reloading still attributes each curve to its intended control
- **AND** generated score events use the intended Track instrument without overwriting an arrangement target

#### Scenario: BlueX7 automation

- **WHEN** a supported BlueX7 parameter is automated and the project is generated for disk, realtime and bound playback
- **THEN** the generated definitions, initialization and parameter bindings match the live reference for their respective profiles and distinguish next-note from active changes
- **AND** an unsupported binding returns a diagnostic without altering the saved line

### Requirement: Prepare elapsed-time automation for ordinary playback

For a supported ordinary playback pass the compiler SHALL provide the unique owner, channel, exact canonical resolution, effective initial value and ordered curve in elapsed seconds. The existing numeric projection and file-generation profiles MUST remain compatible.

#### Scenario: Start inside a line

- **WHEN** a pass starts midway through a curve with a tempo change and an endpoint beyond the render window
- **THEN** the initial value agrees with evaluation at that beat, subsequent times use the same effective clock as the played Score, and the endpoint still determines interpolation inside the window
- **AND** equal-time transitions keep their reference order and another pass starts with a fresh origin

#### Scenario: A seeded or already finished line

- **WHEN** fewer than two authored or projected points remain for this pass
- **THEN** preparation initializes the effective value without installing a running curve, and authored automation still protects the parameter against competing edits

#### Scenario: Preserve exact quantization

- **WHEN** resolutions with significant trailing zeroes, integer steps and continuous values are prepared for the same supported controls on native and WASM
- **THEN** the exact decimal semantics agree with the reference without changing existing numeric consumers
- **AND** an unsupported clock, duplicate channel, nonfinite point or unrepresentable decimal prevents a partial plan

### Requirement: Prepare a bounded shared Score revision

For a supported scheduled Score the portable compiler SHALL expose attributable events, enabled targets, effective timing, startup dependencies and the release window as one consistent revision. Unsupported or ambiguous material MUST produce an eligibility reason without losing music.

#### Scenario: Move a future note

- **WHEN** a user moves one future note of a directly placed PianoRoll using an unchanged numeric instrument
- **THEN** the candidate keeps the identities of the moved note and unaffected voices, preserves deterministic simultaneous-event order and matches the reference transport window, tempo and event content

#### Scenario: Distinguish unsupported inputs

- **WHEN** a required field exceeds the admitted limits, a source cannot be mapped uniquely or the project requires an unqualified Track, mixer, parameter or startup change
- **THEN** the result names the unsupported condition without publishing a truncated schedule or losing the original document

### Requirement: Looping linked Track audio

Generation SHALL support authorized simple linked Track loops over the original source and preserve mixer routing and non-looping behavior.

#### Scenario: Seek into a loop

- **WHEN** playback starts after a source wrap
- **THEN** the note starts at the corresponding source phase and stops at the earlier of its authored end and the requested render boundary

#### Scenario: Keep distinct routing

- **WHEN** two placements share a source with different looping behavior
- **THEN** each retains its own playback mode and assigned signal path

#### Scenario: Reject missing media

- **WHEN** a looping file is unavailable or outside the grant
- **THEN** the host reports the failure without silently substituting audio

### Requirement: Scheduled Score dependency qualification

The Rust playback path SHALL implement scheduled score dependency qualification within the negotiated shared engine contract.

#### Scenario: Eligible project

- **WHEN** a parameterized score is prepared
- **THEN** startup channels and dependencies match the instrument and mixer that will play

#### Scenario: Reject unsupported publication

- **WHEN** an edit replaces a frozen dependency or an unsupported feature is present
- **THEN** publication fails closed and ordinary playback remains available before startup

### Requirement: Shared stock Score playback

The Rust playback path SHALL implement shared stock score playback within the negotiated shared engine contract.

#### Scenario: Eligible project

- **WHEN** the shared stock feature is available for a track-free project
- **THEN** an empty event pass owns the transport while the embedded score supplies the music

#### Scenario: Reject unsupported publication

- **WHEN** readiness is absent or a stale response arrives
- **THEN** no second writer starts and no unconfirmed control is treated as applied

### Requirement: Scheduled Track media

The Rust playback path SHALL implement scheduled track media within the negotiated shared engine contract.

#### Scenario: Eligible project

- **WHEN** an eligible linked Track is prepared and played
- **THEN** the verified source, seek, audible range and route belong to that pass

#### Scenario: Reject unsupported publication

- **WHEN** media changes, cannot be prepared or misses a deadline
- **THEN** the stale input cannot be published as a successful revision

### Requirement: Clip and scene launch contract

The project SHALL support clip and scene launch with validated project identities. Compile a fixed synth graph from committed data. Keep the one engine owner in Player. Validate revision, run, Track and instance receipts. Keep work off the UI thread. Block unsupported material with a diagnostic and keep existing Score playback available.

#### Scenario: Apply clip and scene launch

- **WHEN** a supported row is launched
- **THEN** occupied bins start at the agreed boundary, Stop releases its Track and blanks retain previous playback

#### Scenario: Reject stale clip and scene launch actions

- **WHEN** a request is cancelled, superseded or rejected
- **THEN** no speculative playing state survives and no second performer starts

### Requirement: Score and Clips handoff contract

The project SHALL support score and clips handoff with validated project identities. Use the same compiled revision for eligible fixed synth events and Clips. Apply commands through the existing shared transport and require native proof of active sources. Preserve ordinary playback for unsupported graphs before publication. Distinguish Track Stop from Return and end the session on project Stop.

#### Scenario: Apply score and clips handoff

- **WHEN** a playing Track switches to a clip and returns
- **THEN** other Tracks keep playing and the returning Track follows the Score clock without restart

#### Scenario: Reject stale score and clips handoff actions

- **WHEN** a reply belongs to an earlier performance
- **THEN** it cannot update a newer run or revive a stopped source

### Requirement: Live Master effect insertion qualification

The compiler SHALL distinguish eligible startup dependencies from a replacement and preserve ordinary generation. Reserve the initially empty Master post-effect site for a qualified stereo mix. Insert a compatible gain effect, bypass or remove it, and hear the committed chain without a restart.

#### Scenario: Apply a compatible revision

- **WHEN** a compatible edit is committed during an eligible performance
- **THEN** the active owner can adopt the prepared revision and its audible result is confirmed before reporting success

#### Scenario: Reject an invalid revision

- **WHEN** a revision cannot be proven compatible or is stale
- **THEN** the last confirmed state is preserved or the uncertain pass is retired and a later performance cannot consume the stale request

### Requirement: Live instrument replacement qualification

The compiler SHALL distinguish eligible startup dependencies from a replacement and preserve ordinary generation. Replace an eligible GenericInstrument definition in a fixed score. Existing notes retain their definition and subsequent notes use the replacement.

#### Scenario: Apply a compatible revision

- **WHEN** a compatible edit is committed during an eligible performance
- **THEN** the active owner can adopt the prepared revision and its audible result is confirmed before reporting success

#### Scenario: Reject an invalid revision

- **WHEN** a revision cannot be proven compatible or is stale
- **THEN** the last confirmed state is preserved or the uncertain pass is retired and a later performance cannot consume the stale request

### Requirement: Live mixer routing qualification

The compiler SHALL distinguish eligible startup dependencies from a replacement and preserve ordinary generation. Reassign a channel output between eligible fixed mixer destinations. Preserve a complete acyclic graph and the playing score during publication.

#### Scenario: Apply a compatible revision

- **WHEN** a compatible edit is committed during an eligible performance
- **THEN** the active owner can adopt the prepared revision and its audible result is confirmed before reporting success

#### Scenario: Reject an invalid revision

- **WHEN** a revision cannot be proven compatible or is stale
- **THEN** the last confirmed state is preserved or the uncertain pass is retired and a later performance cannot consume the stale request

### Requirement: Per-project compatibility reporting

Blue SHALL report individual load, canonical reload and disk and realtime generation results by path and original digest.

#### Scenario: Original identities

- **WHEN** an optional report is requested
- **THEN** the 134 original paths are tied to the 77 distinct digests and live comparisons preserve the individual results

#### Scenario: Changed outcome

- **WHEN** two original results differ despite unchanged aggregate counts
- **THEN** the manifest check diagnoses the affected entries

### Requirement: Zak channel line generation

Blue SHALL generate timed Zak channel writes, GEN07 tables and helper definitions without inserting a new zakinit.

#### Scenario: Bounded segment

- **WHEN** a render range clips a positive duration line
- **THEN** the generated helper event follows the corresponding source phases and ends within the requested range before user-authored note processors run

#### Scenario: Unrelated line

- **WHEN** a named global line resembles a Zak target
- **THEN** their generated instruments remain independent

### Requirement: Preserve transformed audition timing

Blue SHALL preserve the authored timing of the selected placements when creating a disposable audition copy through transformed ancestors.

#### Scenario: Scaled children

- **WHEN** an unselected sibling defines a source span
- **THEN** the selected notes keep their original timing

#### Scenario: Repeated children

- **WHEN** a repeat clips or omits the last occurrence
- **THEN** the audition range and generated notes follow the same rule

#### Scenario: Excessive work

- **WHEN** the occurrence budget is exhausted
- **THEN** a diagnostic prevents partial audition

### Requirement: JMask generation pipeline

Blue SHALL sample each generator in Electron field order and apply enabled mask, quantizer and accumulator in sequence.

#### Scenario: Repeatability

- **WHEN** a seeded mask is compiled twice
- **THEN** both runs begin with independent state and produce the same score

#### Scenario: Invalid step

- **WHEN** a modifier would prevent the clock from advancing
- **THEN** fail generation without hanging

#### Scenario: Independent shuffle draws

- **WHEN** a heap permutation precedes a seeded random field
- **THEN** the permutation does not consume a draw from that field's stream

### Requirement: Private Machine automation in Project Audio

Project Audio SHALL use the compiler's explicit private binding metadata when preparing supported Machine controls. Each playback pass owns its private controls. Only an edit of the owning Machine SHALL reach them. Manual project channel writes MUST NOT.

#### Scenario: Shared parameter name

- **WHEN** several placements have the same parameter ID and an authored control resembles a generated ID
- **THEN** each qualified envelope drives its own voice and public control updates keep the private schedules intact

#### Scenario: Unsupported curve projection

- **WHEN** the pass cannot project a private curve without changing its meaning
- **THEN** preparation fails with a diagnostic before starting the engine

#### Scenario: Identify the owner of a private channel

- **WHEN** interactive playback is compiled for repeated, linked and copied Machine placements
- **THEN** the plan identifies the source Machine, placement and parameter of each private channel and the generated text is unchanged

### Requirement: Machine preview runtime selection

Blue SHALL generate Machine Test output with the same supported runtime gates as the selected project and an isolated instrument scope.

#### Scenario: Denied runtime

- **WHEN** a script would need an unavailable host
- **THEN** no script starts and a diagnostic is returned

#### Scenario: Private output

- **WHEN** a supported Machine is tested
- **THEN** preview notes use the detached placement and preserve the project and playback state

### Requirement: Processor order and attachment scopes

Blue SHALL verify processor semantics in Electron and portable Rust including chain order at Score, group, layer and placement scope.

#### Scenario: Ordered arithmetic

- **WHEN** two different scopes apply noncommuting operations
- **THEN** generated notes observe the Electron order

#### Scenario: Inactive chain

- **WHEN** a processor occurs only in an unused preset or muted placement
- **THEN** no host work is requested for it

#### Scenario: Missing dependency

- **WHEN** an active processor requires a missing scale or script runtime
- **THEN** generation fails explicitly without a partial result

### Requirement: Scheduled Track playback recipes

Blue SHALL prepare bounded, independently keyed Score Track events and reuse qualified constant-tempo stretch recipes through the existing portable model.

#### Scenario: Concurrent sources

- **WHEN** eligible excerpts overlap
- **THEN** each reader has independent timing and a stable media assignment

#### Scenario: Timing limits

- **WHEN** stretching would cross an unsupported change of tempo
- **THEN** preparation declines without approximating the tempo

#### Scenario: Original timing

- **WHEN** a variable clock can render through ordinary CSD
- **THEN** the scheduled limitation cannot disable supported ordinary playback

### Requirement: Controlled JMask random and Heap order comparisons

Blue SHALL compare JMask shared random consumption and controlled Heap order against live Electron generation.

#### Scenario: Controlled draw sequences survive reload

- **WHEN** a seeded multi-generator JMask or a JMask Heap with controlled shuffle draws is generated before and after canonical reload
- **THEN** native Rust, Node WASM and Chromium WASM match the reference for the controlled score

### Requirement: Shared runtime meter generation

Shared runtime-score generation SHALL accept an explicit metering request. Profiles that accept an enabled mixer SHALL then emit the same `bm_meter_rms_*` and `bm_meter_peak_*` taps and binding map as ordinary realtime generation for the same project snapshot.

#### Scenario: Request meters for shared generation

- **WHEN** a caller requests metering for qualified Scheduled, live-only or TrackMedia generation of a project with an enabled mixer
- **THEN** the startup declares the meter channels, each strip taps its own gated output, the binding map equals the ordinary map and the dependency signature differs from the unmetered startup

#### Scenario: No request or no mixer

- **WHEN** no metering is requested or the mixer is disabled
- **THEN** no meter taps or binding map are produced and the unmetered output is byte-identical to the previous result

#### Scenario: Metering decision is shared with the ordinary plan

- **WHEN** a shared candidate and the ordinary plan are prepared from one snapshot
- **THEN** both use the same metering decision, so a metered startup never matches an unmetered one

#### Scenario: Profiles without mixer support

- **WHEN** a caller requests metering for Stock, plain shared or Clips generation of a project with an enabled mixer
- **THEN** generation refuses the project with the same error as without metering

### Requirement: Note moves after live control edits

A scheduled note move SHALL compare the graph, bindings and event structure of two snapshots independently of manual control values and gate states that the live writer owns.

#### Scenario: Only control values changed

- **WHEN** a note moves and manual control values or gates differ from the startup snapshot
- **THEN** the candidate is accepted for the running startup and keeps that startup's CSD and dependency signature

#### Scenario: Structure changed

- **WHEN** a note move requires a different installed binding, range, gate order, panning law, instrument body or route
- **THEN** the candidate is refused

#### Scenario: Unapplied source on the same live assignment

- **WHEN** a qualified scheduled live assignment has committed source waiting for explicit Apply and an otherwise eligible note moves
- **THEN** preparation SHALL qualify the move against the fixed startup plan in a detached copy, leaving the sounding definition and the authored document unchanged
- **AND** the move SHALL retain private evidence of the pending body, assignment and revision for a subsequent explicit Apply without serializing it or authorizing a different body at the same revision
- **AND** Apply SHALL still check the current owner, installed program and event dependencies

### Requirement: Machine with Score and Audio output and controls

Generation SHALL accept a Machine with Both output that has controls.

#### Scenario: Both output

- **WHEN** a Both Machine has a manual and an automated control
- **THEN** its notes are scheduled and its instrument reads both controls, matching Electron

### Requirement: Clip launch with general instruments and mixers

Generation SHALL compile a Clips graph with several instruments, BlueX7, UDOs, function tables, effects, Sends and buses.

#### Scenario: Different instruments

- **WHEN** two Tracks with different instruments and a shared effect bus launch clips
- **THEN** each clip plays its own Track's instrument through the project mixer

#### Scenario: Unsupported part

- **WHEN** the graph contains material that cannot be launched
- **THEN** the launch is refused before any sound with a message that names it, and Score playback stays available

### Requirement: Clip contents from generated sound objects

Generation SHALL prepare clips from sound objects that produce numeric notes, including their note processors.

#### Scenario: Processed clip

- **WHEN** a PatternObject clip has a transposing note processor
- **THEN** the launched notes match Electron

#### Scenario: Script clip without permission

- **WHEN** a clip contains a script and its runtime was not allowed for the project
- **THEN** the launch is refused before any script starts

### Requirement: Render controlled Both Machines repeating themselves or placed directly inside repeating PolyObjects

The compiler SHALL schedule controlled Both Machines repeating themselves or placed directly inside repeating PolyObjects with isolated occurrence timing and bounded expansion.

#### Scenario: Self-repeating Machine

- **WHEN** a controlled Both Machine has its own Repeat or RepeatClassic behavior in an ordinary layer
- **THEN** generation succeeds for both outputs with isolated automation for each occurrence

#### Scenario: Repeated placement

- **WHEN** a controlled Both Machine plays in consecutive PolyObject repeats
- **THEN** each audible occurrence produces both outputs with the expected local automation and no private voice collision

#### Scenario: Clipped repeats

- **WHEN** the render window excludes an entire repeat and cuts the last one
- **THEN** excluded events are silent and the surviving output follows the reference window and release policy

#### Scenario: Bounded generation

- **WHEN** the occurrence count exceeds the supported expansion limit
- **THEN** generation fails deterministically without publishing a partial plan

### Requirement: Render controlled Machine sources on Pattern rows

The compiler SHALL schedule direct controlled Audio and Both Machine sources for eligible Pattern steps using the row’s effective timing and gates.

#### Scenario: Sparse rows

- **WHEN** a controlled Audio or Both Machine is triggered on two active steps with a silent gap
- **THEN** only the enabled steps schedule output and their private voices follow independent local automation

#### Scenario: Independent sources and recurring triggers

- **WHEN** two same-name active rows with distinct control values each trigger twice with overlap in either output mode
- **THEN** each occurrence uses its own row’s values and independent envelope, and no Pattern voice accepts a live editor update

#### Scenario: Row ownership

- **WHEN** a row is muted or excluded by solo while an identically named row plays
- **THEN** the inactive row contributes no events and cannot control the audible voice

#### Scenario: Render-local offset

- **WHEN** a step length is changed and the project is rendered then reopened
- **THEN** the trigger times follow the new length and the saved source start remains intact

### Requirement: Stable target for a scheduled Track body

The compiler SHALL identify one eligible Track voice by document, Track and replacement identity and allow only its body to change.

#### Scenario: Reused instrument number

- **WHEN** a replacement has the same name and target number
- **THEN** the prior plan rejects the new owner even after a positional reorder

### Requirement: Tap identity for a routed Pre Send

The live routing plan SHALL preserve source, tap, stable entry, order and destination independently of display names and chain indices.

#### Scenario: Pre and Post together

- **WHEN** both chains have an entry at index zero
- **THEN** the plan assigns distinct owners and samples the Pre signal before the fader

### Requirement: Literal Score Machine clips

Clips SHALL accept a direct SCORE Machine with CSOUND_SCORE notes targeting existing eligible instruments and no execution dependency.

#### Scenario: Processor order

- **WHEN** a Track retargets literal Machine notes and applies a numeric processor
- **THEN** initial and incremental events match the transformed Score and share timing and limits

#### Scenario: Ineligible Machine

- **WHEN** a Machine needs scripting, unsupported private audio or an unresolved target
- **THEN** preflight names the clip and refuses it without calling a host or changing Blue Live eligibility

### Requirement: Original audio bin preparation

Preparation SHALL describe one eligible bounded Original WAV excerpt on its Track with finite frame and launch bounds independent of filesystem access. A Loop cell SHALL repeat the same finite event at its excerpt duration. A One Shot cell SHALL play it once.

#### Scenario: Wrong profile

- **WHEN** a bin needs stretching, unbounded source wrapping or an unsupported channel layout
- **THEN** preparation refuses that bin explicitly without losing its saved settings

#### Scenario: Loop duration

- **WHEN** a looping bin spans fewer than two control periods or a fractional number of control periods
- **THEN** Check Playback and launch reject the period before requesting media and identify the whole-block requirement. This restriction does not apply to One Shot

### Requirement: Preserve the selected attack of a Sync AudioClip

The generated Sync reader SHALL retain a native-pitch attack at the selected source start, blend into pitch-preserving stretch within a bounded window and respect authored fades and pass-relative time in ordinary playback. Eligible prepared readers SHALL use the same attack at a pass start. Prepared playback still excludes fades and mid-pass Sync entry.

#### Scenario: First selected frame

- **WHEN** the selected excerpt starts with an isolated stereo attack without an authored fade
- **THEN** playback starts with the selected per-channel values and does not repeat the attack at the opposite end

#### Scenario: Entry within a pass

- **WHEN** ordinary playback starts partway through a Sync pass
- **THEN** the attack blend and authored fades follow elapsed pass time without restarting the initial attack

#### Scenario: Full Re-Pitch tail

- **WHEN** a Re-Pitch pass has no authored fade
- **THEN** it retains linear source playback through its last output frame without an automatic silent block

### Requirement: Consistent live mixer projection

The portable model SHALL validate gate, route and rack projections before updating retained playback state. Unavailable shared state MUST yield a distinguishable failure without guessing a control value.

#### Scenario: Rejected projection

- **WHEN** a late validation fails after computing gates
- **THEN** the next projection retains the previous valid mute and Send decisions, including on a removed strip.

#### Scenario: Failed routing memory

- **WHEN** a gate, shape, rack or routing owner cannot be trusted
- **THEN** no candidate built from that state is published. A newly compiled plan can start independently.

### Requirement: Direct Java automation regression comparisons

Portable verification MUST exercise the committed Java automation corpus directly from Rust, retain live TypeScript comparisons on native and WASM, and distinguish supported values from documented limits. Tests SHALL use the recorded raw binary64 values and distinguish Java score fragments from final document formatting.

#### Scenario: A quantized value differs in its last bit

- **WHEN** the evaluator result differs by one bit from a supported Java expectation
- **THEN** the regression check fails and identifies the case even if formatting the value would hide the change

#### Scenario: Decimal resolution with a negative zero

- **WHEN** a parameter loads a decimal resolution of `-0.0`
- **THEN** the numeric playback resolution is positive zero before and after reload and the saved decimal retains its scale as `0.0`

#### Scenario: Verify disk events and unsupported input

- **WHEN** checking Java disk automation cases
- **THEN** verification compares initialization and ordered score text with explicit final note spelling rules and checks unsupported input for the expected rejection separately

### Requirement: Manual gain in a live Master Post rack

A negotiated stereo Master Post companion SHALL retain the compiled manual writer for each qualified enabled startup effect with one matching knob and direct stereo gain multiplication. The stock playback and disk renderers SHALL remain unchanged.

#### Scenario: Preserve the scalar writer

- **WHEN** a qualifying effect is admitted with fixed or routed playback
- **THEN** both respective input lanes read the matching compiled control channel
- **AND** moving the knob does not create a different rack owner

#### Scenario: Decline an unsafe gain

- **WHEN** the startup writer is missing, ambiguous, locked or incompatible, or the code exceeds the qualified grammar
- **THEN** that startup cannot use the negotiated rack
- **AND** the ordinary playback plan remains available

### Requirement: Stock Master Pre gain beside a fixed live Post rack

The fixed stereo Score companion SHALL preserve the original Master Pre gate and manual writer before the fader for a single enabled, qualified stereo gain. The dynamic routing companion MUST decline this shape.

#### Scenario: Retain a stock Pre gain

- **WHEN** the Pre gain has one matching manual knob, two direct multiplications and a compatible compiled writer and gate
- **THEN** the stock Pre call runs once before the fader and the live Post rack follows the fader
- **AND** a later Post update cannot adopt the compiled Pre owner

#### Scenario: Decline unsafe Pre processing

- **WHEN** the Pre entry is disabled, ambiguous, automated, nonlinear or outside the supported stereo profile
- **THEN** it cannot enable the fixed rack
- **AND** the ordinary renderer is unchanged

### Requirement: Two fixed Pre Sends on one source

Negotiated stereo routing SHALL admit up to two unautomated fixed Pre Sends per otherwise qualified source and retain separate stable tokens for those Sends and parallel Post Sends.

#### Scenario: Reorder and edit two siblings

- **WHEN** two Sends occupy the same source Pre site and the composer changes their order and edits one amount
- **THEN** both contributions still sample before the fader and only the edited token changes amount
- **AND** undo restores the original contribution

#### Scenario: Reject an unsupported Pre chain

- **WHEN** a source starts with three Pre Sends, an automated Pre Send or a Subchannel with a Pre Send
- **THEN** the fixed profile declines negotiation and ordinary playback remains available

#### Scenario: Select independent Subchannels

- **WHEN** a qualified processor-free Score has multiple Subchannels whose main outputs all feed Master
- **THEN** the desktop requests ordered routing for its manual Sends and preserves ordinary playback on capability refusal
- **AND** cascaded main outputs keep the existing startup policy

#### Scenario: Reopen an ordered Subchannel Send

- **WHEN** an otherwise qualified ordinary stereo Score without processors or panning reopens a saved Subchannel with one manual Pre Send to a second Subchannel and both main outputs to Master
- **THEN** the ordered profile can negotiate those Sends with their original gates and positions, including an outgoing Post Send
- **AND** this does not authorize a third source Pre Send, automation or a change to shared startup

#### Scenario: Recalculate solo gates for a missing owner

- **WHEN** a projected change has no native receipt and the Send loses its original site
- **THEN** delivery can resolve the missing owner from confirmed state and calculate the solo paths of the resolved graph
- **AND** a changed delivery base cannot silently replace an already checked result

### Requirement: Audio scene preparation

Blue SHALL qualify each occupied cell of an eligible audio-only graph and preserve its Track, finite Original stereo excerpt and One Shot or Loop mode independently of cell order.

#### Scenario: Separate Track bindings

- **WHEN** two eligible cells in a scene use different Tracks and durations
- **THEN** each finite reader addresses the intended Track and excerpt after canonical reload

#### Scenario: Invalid sibling

- **WHEN** any recording needs an unsupported profile or a Loop period fails qualification
- **THEN** Check Playback identifies the blocker and launch refuses the graph before capturing any media

#### Scenario: Meter grid capacity

- **WHEN** the grid contains 1024 valid meter points
- **THEN** preparation preserves the full grid and one more point causes Check Playback and launch to report a capacity error before any media request

### Requirement: Mixed Clip graph preparation

Blue SHALL qualify dry mixed scenes with a GenericInstrument at 1 and distinct prepared stereo targets without running scripts or reading media during Check Playback.

#### Scenario: Mixed graph after reload

- **WHEN** a numeric clip and two Original audio cells are reopened
- **THEN** the numeric notes target the authored instrument and both excerpts retain independent Track and reader identities

#### Scenario: Ineligible sibling

- **WHEN** a note addresses a generated reader or a recording requires unsupported processing
- **THEN** checking either kind of cell identifies the blocker and preparation refuses the whole graph before any media request

### Requirement: Private Audio Machine clip targets

Clips SHALL assign each eligible direct Audio Machine its own finite private note and render-only BSB target on a dry script-free synth graph.

#### Scenario: Local voice and disabled reservation

- **WHEN** an Audio Machine with a fixed body shares a Track with a Track instrument and an Orchestra number is disabled
- **THEN** Check Playback and launch agree, the private note targets neither reserved number and canonical reload preserves its timing and generated fields

#### Scenario: Private number isolation

- **WHEN** a public Score or clip note tries to address a private bin number
- **THEN** generation refuses that target and the private assignment cannot be selected as a MIDI instrument

#### Scenario: Unsupported dependencies

- **WHEN** a private Machine needs controls, global sections, helpers, embedded UDOs, processors, enabled mixer routing or a script-dependent graph
- **THEN** Check Playback reports a blocker and preparation refuses before dispatching a script

#### Scenario: Local errors during a selected check

- **WHEN** an enabled mixer or an exhausted instrument range prevents a private Machine claim, including a disabled assignment with more digits than the parser accepts
- **THEN** the private bin reports a blocker, the complete launch fails and an unrelated literal Machine can still pass its selected check and refresh
- **AND** no private target exceeds 2147483647

### Requirement: Mixed loop update qualification

Blue SHALL derive changed numeric loops for a fixed mixed scene without scripts, media requests or project mutations.

#### Scenario: Incompatible edit

- **WHEN** a recording, layout or required instrument identity differs from the installed mixed graph
- **THEN** qualification refuses the update and undo can restore eligibility

### Requirement: Root Track Machines in a shared Score

The launcher SHALL admit direct literal SCORE Machines on sounding root Tracks in a script-free synth graph and keep private bin numbers outside the Score target set.

#### Scenario: Timed public notes

- **WHEN** a root Track holds a literal Machine and a private Audio Machine occupies a bin
- **THEN** Check Playback and launch accept eligible notes, retain their transformed timing and Track identity through reload and keep the private target separate

#### Scenario: Unsafe handoff

- **WHEN** the shared Score addresses a private bin number, exceeds clock limits or requires an unsupported Machine mode or script
- **THEN** a Machine handoff check reports the blocker and preparation refuses without executing a host
- **AND** a recording scene with nonempty Score Tracks remains ineligible before recording access

#### Scenario: Incompatible sibling and instrument range

- **WHEN** a sounding root Machine shares a Score with an active Track AudioClip
- **THEN** Check Playback of an ordinary bin reports the same unsupported Score as preparation and respects mute and solo selection
- **AND** an enabled startup target or complete fractional event p1 above 2147483647 is refused even when its integer part would fit

### Requirement: Reviewed example edit exchange

Portable verification SHALL compare complete canonical XML and repeated realtime and disk CSD against live TypeScript for separately authored changes to reviewed examples on native Rust, Node WASM and Chromium WASM.

#### Scenario: Edited round trip

- **WHEN** TypeScript edits one Score placement in a disposable mixer.blue or blueLiveMidi.blue copy and Rust edits another
- **THEN** undo, redo and reload preserve the expected saves, both edits affect each generation profile, TypeScript reopens the returned project with matching output and reversing the two edits restores the original canonical save

#### Scenario: Instrument edits across the SoundObject examples

- **WHEN** TypeScript changes instrument 1 in a disposable lineObject2.blue or pianoRoll.blue copy and Rust changes instrument 2
- **THEN** Undo, Redo and reload retain the expected XML, instrument identities within the edit session and canonical diagnostics
- **AND** both edits change each CSD profile, TypeScript regenerates the returned result and reversing both edits restores the original canonical XML

#### Scenario: Example drift

- **WHEN** any reviewed source digest differs
- **THEN** the exchange stops before any reviewed example reaches reference generation, identifies the affected path and never updates the original inputs or generation manifest

### Requirement: Reviewed example exchange offline audio

The opt-in comparison SHALL check both authored handoffs for mixer.blue, blueLiveMidi.blue, lineObject2.blue and pianoRoll.blue against live TypeScript using native Rust and Node WASM disk CSD, separately from application playback.

#### Scenario: Two successive edits

- **WHEN** the verified level edit and returned timing edit are rendered offline
- **THEN** each handoff matches the complete TypeScript stereo PCM at the expected rate and duration, both channels are active, and each edit changes the expected audio relative to its predecessor

#### Scenario: Two instrument gain changes

- **WHEN** the verified instrument edits are rendered offline
- **THEN** each edited handoff matches the complete TypeScript stereo PCM at the expected rate and duration
- **AND** each LineObject edit halves its isolated voice and preserves the other isolated voice, while each PianoRoll edit halves the stereo signal again

#### Scenario: Unexpected execution input

- **WHEN** a reviewed source digest, canonical exchange, generated profile or approved disk CSD differs
- **THEN** the comparison stops before running the engine and never uses project commands, devices or saved output paths

### Requirement: Stateful startup effect ownership during a live reorder

A qualified live Mixer plan SHALL identify each eligible stateful startup processor independently of its position and use that one processor for every surviving order in the same run. Ordinary generation and authored XML MUST remain independent of runtime storage.

#### Scenario: Two identical delay definitions in the same chain

- **WHEN** either delay moves past a gain in the same qualified Master Post chain
- **THEN** the changed order identifies each original processor exactly once and consumes no replacement slot or compiler submission
- **AND** each delay keeps its own stored samples and bindings

#### Scenario: Decline a different processor

- **WHEN** the body, dependencies, effective layout or owner identity no longer match the qualified startup processor
- **THEN** the change cannot pass as a reorder
- **AND** fresh ordinary generation uses the authored definitions regardless of the live decision

#### Scenario: Bypass a qualified delay and restore it

- **WHEN** the same startup delay is disabled and enabled again without removal
- **THEN** its paused history resumes on that owner alone
- **AND** the bypass interval neither advances that delay nor invokes a replacement

### Requirement: Private live insertion of a bounded stereo delay

A qualified live Master Post projection SHALL support adding and removing the closed stereo cross-feedback delay during ordinary Score playback. Each distinct enabled entry MUST have its own processor. Fixed and routed projections MUST preserve the startup clock, independent dependencies and owner identities. Ordinary project serialization and CSD generation MUST remain independent of live storage.

#### Scenario: Insert two equal delays after startup

- **WHEN** a composer adds a qualified delay to an empty eligible rack and duplicates it
- **THEN** the projection supplies independent private instruments with the parsed cross-feedback and dry paths
- **AND** moving either entry preserves each surviving owner's memory and does not compile it again

#### Scenario: Bypass and retirement differ

- **WHEN** an installed delay is bypassed and enabled again
- **THEN** it fades dry over 10 ms, pauses after the fade and resumes its retained state with a wet ramp
- **AND** a newly inserted disabled delay needs no processing slot until it is enabled

#### Scenario: Restore after confirmed removal

- **WHEN** Undo restores a delay after its removal was adopted, even during its 10 ms fade
- **THEN** the restored entry uses its original project identity and settings with fresh DSP memory and fades in from dry
- **AND** the former owner retires safely without resetting surviving processors or replaying held notes

#### Scenario: Decline an unsafe or unconfirmed change

- **WHEN** a definition or dependency is unsupported, the startup clock differs, capacity is exhausted or preparation is cancelled before adoption
- **THEN** no substitute identity processor or partial chain is installed
- **AND** the last confirmed sound remains authoritative and a subsequent valid proposal can reuse its surviving owners

#### Scenario: Reject an altered fixed projection

- **WHEN** a caller submits a raw rack, an altered key or processor, a different startup's projection or a mismatched revision
- **THEN** the host refuses the proposal before allocating a token or publishing a change

#### Scenario: A speculative delay never ran

- **WHEN** a new delay was only projected or was inserted disabled without a processor and its definition changes before first activation
- **THEN** the qualified new definition can enter the rack
- **AND** an already acknowledged processor cannot change definition through this path

#### Scenario: A deferred definition cannot block an independent Master mute

- **WHEN** a new delay has been acknowledged, its definition changes under the same key and a routed Master mute follows
- **THEN** the desktop and host retain the confirmed rack while applying the mute to the current run
- **AND** the desktop reports that the definition waits for the next Play without recording it as audible

#### Scenario: Retry a refused insertion before changing a gate

- **WHEN** a combined rack and route change has been definitely refused for lack of slots and the same revision is retried
- **THEN** the retry cannot apply just the route
- **AND** a later independent gate edit can use the confirmed rack without claiming adoption of the refused processor

### Requirement: Private gain UDO qualification

The portable live Mixer MUST recognize a single isolated Master Post gain defined by a classic mono audio UDO applied separately to both stereo lanes. The replacement MUST contain only generated operations with validated numeric coefficients.

#### Scenario: Change the private coefficient

- **WHEN** the local attenuation changes while the definition remains eligible
- **THEN** the same processor key projects the new stereo gain and ordinary compilation keeps the authored UDO

#### Scenario: Reject a dependency or an unsupported operation

- **WHEN** the UDO has an external caller, an ambiguous owner, a changed control binding or unsupported code
- **THEN** no private gain replacement is admitted

#### Scenario: Reject a substituted startup definition

- **WHEN** the stock or companion CSD for an enabled private gain changes even without a length change
- **THEN** fixed and routed startup reject the mismatched source and preserve ordinary reduced startup for unrelated closed effects

#### Scenario: Require the original private gain owner

- **WHEN** a gain is pasted after startup, replaces a removed owner, or uses a new opcode identity or different signature
- **THEN** the fixed and startup-bound routed paths decline replacement until a new playback compilation qualifies it, even if a conflicting definition has since disappeared
- **AND** restoring the original qualified identities through Undo restores eligibility

#### Scenario: Install after confirmed retirement

- **WHEN** playback starts with an empty Mixer on the profile that accepts newly installed effects and the confirmed insert list is empty
- **THEN** a new or independently pasted private gain may qualify, including after confirmed removal of an earlier owner
- **AND** a single proposal that substitutes the current private owner or its opcode identity is refused

#### Scenario: Change an unsupported body again

- **WHEN** the composer confirms a second different unsupported UDO body with the same call sites
- **THEN** each edit reports that it waits for Play and the audible gain stays unchanged
- **AND** a subsequent supported body can be adopted by the same pass

### Requirement: Single source Send tap selection

The negotiated stereo routing companion SHALL sample a source's sole compiled Send before or after its fader according to the active site. The Send MUST contribute once with its original token, amount writer and gate. Ordinary CSD and saved project content MUST remain independent of live site storage.

#### Scenario: A source changes its tap

- **WHEN** the same single Send moves between Pre and Post on its original source
- **THEN** the live graph moves the token without changing the strip or allocating a new writer
- **AND** Undo and Redo restore the corresponding site and amount binding

#### Scenario: An entry has no eligible tap

- **WHEN** a replacement, cross-strip transfer or move between taps of a multi-Send source cannot use the original binding
- **THEN** the project retains the edit for replay without redirecting a compiled writer to a different entry

#### Scenario: A new sibling follows an unconfirmed move

- **WHEN** an originally single Send shares its source with a newly authored sibling
- **THEN** independent route updates keep the original token at its last confirmed tap regardless of intermediate projections
- **AND** removing the sibling permits the original Send to change taps again

### Requirement: Qualified terminal Subchannel removal

A running routing projection SHALL distinguish an eligible removal of the only stateless Subchannel from a general absent strip. It MUST preserve every compiled Send token and avoid adopting speculative changes.

#### Scenario: Redirect distinct incoming paths

- **WHEN** the only Subchannel has no processors, Sends, external inputs or protected gates and the committed mix removes it from a compatible graph
- **THEN** the incoming outputs and Sends reach Master together with their original contributions
- **AND** Undo can restore the same Subchannel while a different owner with its old name cannot claim that slot

#### Scenario: Previous edit rejected

- **WHEN** the preceding routing base differs from the confirmed graph or the projected edit could bypass a protected path
- **THEN** the candidate cannot open the fallback
- **AND** a later unrelated edit cannot retry that rejected opening

### Requirement: Run-local dynamic Mixer routing identities

A qualified companion SHALL execute the current native Send order at each tap and support slots for new Subchannels independently of the authored strip order. It MUST preserve compiled ingress and Master processing.

#### Scenario: Add a bus during a held note

- **WHEN** an eligible projection introduces a Subchannel and adds independent Sends across taps
- **THEN** each enabled path contributes once in the native schedule and disabled paths remain silent
- **AND** the original source and Master keep their compiled slots and an ordinary render uses the saved graph

#### Scenario: Remove and restore a writer

- **WHEN** a confirmed owner disappears and its authored key returns through Undo
- **THEN** the restored owner receives a new incarnation while continuous owners keep theirs
- **AND** ambiguous aliases, unsupported processors, invalid destinations, capacity overflow and feedback including disabled edges cannot claim a route

### Requirement: Expose confirmed dynamic Mixer targets

The projection SHALL associate the fader of each new Subchannel and eligible Send amount with its correct authored owner and parameter and its resolved physical incarnation.

#### Scenario: Reorder and restore

- **WHEN** surviving Sends change order or a removed Subchannel is restored
- **THEN** targets are mapped from the resolved identities, never from row numbers or names
- **AND** compiled channel controls and automated parameters are not exposed as fresh dynamic faders

### Requirement: Retain panners in the dynamic Mixer companion

A supported stereo Score with compiled pan controls SHALL preserve its existing panner code and processing order when compiled for routing. Ordinary saved CSD and project data MUST remain unchanged.

#### Scenario: A source with Pre and Post taps

- **WHEN** a compiled panned strip feeds a dynamically installed Send
- **THEN** the appropriate Pre or Post signal remains upstream of the original strip panner
- **AND** the main output, gate and meter include the original pan matrix and full-scale convention

#### Scenario: Incompatible panning

- **WHEN** a new route requires a writer the pass did not compile or cannot authorize
- **THEN** the unsupported change is deferred without substituting a different stereo mode

### Requirement: Balance a new Subchannel

The panned dynamic Mixer SHALL apply stereo Balance on an eligible new Subchannel after its Post chain and before its output gate and meter. Unpanned playback and ordinary CSD MUST remain unchanged.

#### Scenario: Independent stereo endpoints

- **WHEN** Balance moves from center to either endpoint
- **THEN** the retained side has unity gain and the opposite side reaches silence without crossing lanes
- **AND** the Subchannel's Pre and Post Sends are unchanged

### Requirement: Place a retained processor in the dynamic route

A dynamic companion with an eligible startup delay SHALL keep that processor's private history and execute the retained processor exactly once at its current supported location.

#### Scenario: Move across a Send

- **WHEN** a running delay moves from the Master to a source or eligible Subchannel and then across a Send
- **THEN** the Send signal respects the authored order, including disabled entries
- **AND** the same processor token and state follow the move without duplicate execution

#### Scenario: Protect unsupported DSP

- **WHEN** the proposed definition, writer, tap or target is unsupported
- **THEN** the candidate is rejected with no approximate substitution and ordinary generation remains intact

### Requirement: Preserve delay history on a routed bypass

A qualified transferred delay SHALL run at its confirmed site throughout a bypass fade, pause processing when dry and resume with its retained history. Other strips and Sends MUST keep their owners.

#### Scenario: Resume a bypassed processor

- **WHEN** the enabled processor is bypassed after a transfer and the composer later enables it or uses Undo
- **THEN** its prior state resumes at the current eligible site with the native gain transition
- **AND** the dry interval does not advance the private delay

### Requirement: Dispatch an eligible cold insert at its authored site

The dynamic Score companion SHALL execute each admitted new unbound stereo insert exactly once at its authored strip, tap and chain position. The companion SHALL preserve Send order and signal separation and MUST NOT approximate effects with unsupported writers, dependencies or formats.

#### Scenario: Insert before and after a Send

- **WHEN** an eligible insert is created or moved relative to a Send in an admitted chain
- **THEN** the Send receives the signal at its own position and the main path uses the requested order
- **AND** the fixed and saved CSD retain their ordinary behavior

### Requirement: Run the Mixer after Blue audio producers

For an enabled Mixer the generator SHALL run it after every Blue-managed source of the block, including sparse assignments and generated audio helpers. A suitable named helper MAY be retained when its execution order is already correct. The generator SHALL keep the declaration, startup notes, companions and selected profiles consistent. Authored instrument identities and project XML MUST be preserved.

#### Scenario: A sparse Orchestra

- **WHEN** instrument 2 is the only numeric voice and feeds the Mixer in realtime or disk generation
- **THEN** the Mixer processes that source in the same block, including the first block and the end of the note
- **AND** the generated helper cannot occupy an earlier empty assignment slot

#### Scenario: Live and scheduled helpers

- **WHEN** Blue prepares scheduled playback, a routed companion, or Blue Live
- **THEN** the helper event references the actual final Mixer and address validation cannot mistake an authored instrument for it

#### Scenario: Retain compatible output

- **WHEN** the generator can establish that the named Mixer already runs after all generated producers without depending on optional preprocessor declarations
- **THEN** previously compatible generation stays byte-identical and no silent instruments are added merely to fill numbering holes

### Requirement: Recognize the installed private gain on any qualified tap

A running Mixer accepting new inserts SHALL recognize one isolated private stereo gain using its existing strict opcode shape. It SHALL retain the opcode identity on moves and refuse unrelated bindings, replacement identities or dependencies.

#### Scenario: Edit an inserted private gain

- **WHEN** the existing private opcode changes only its supported scalar at the confirmed position
- **THEN** the same owner's two gain lanes reflect the new value without compiling arbitrary opcode text
- **AND** a move or Undo preserves the effect and opcode identity

### Requirement: Retain the writer for a moved Mixer gain

The live Mixer SHALL admit an eligible single stereo gain initially on Master Post only with its matching processor, control, parameter range and binding. Repositioning it SHALL preserve the same live value source and independent channel levels. The live path SHALL decline a conflicting writer, changed definition, ambiguous identity or unsupported placement without redirecting the control.

#### Scenario: Move while adjusting gain

- **WHEN** the qualified gain moves from Master Post to either side of a Send or a compatible Subchannel
- **THEN** only the signal through the confirmed site follows its bound value
- **AND** Undo and Redo retain the same control identity

#### Scenario: Incompatible owner

- **WHEN** a replacement or an unsupported automation change cannot retain that writer
- **THEN** the previous audio graph remains authoritative and the project can be restored or replayed

### Requirement: Keep a scheduled source on its compiled Mixer strip

A qualified scheduled GenericInstrument with a direct stereo strip to Master SHALL preserve its assignment, physical output route and live writer during an explicit source revision. It SHALL keep ordinary compilation and other live profiles independent.

#### Scenario: Replace future attacks without replacing the strip

- **WHEN** a supported body changes while a voice is held
- **THEN** the Mixer runs after every voice in the private bank and only future attacks take the revision
- **AND** the live writer continues to own its route, faders and gates

#### Scenario: Refuse an ambiguous writer

- **WHEN** an identity, destination, layout or dependency cannot be matched to the startup writer
- **THEN** the update is unavailable without redirecting a held voice

### Requirement: Prepare dynamic routes for a shared Clips graph

The compiler SHALL offer a matching dynamic routing companion for a qualified shared stereo Clips graph and SHALL retain the original ordinary startup on refusal. All source instruments MUST precede the final Mixer in execution order.

#### Scenario: Shared startup

- **WHEN** a supported single GenericInstrument graph gains its shared input controls
- **THEN** only the intended Mixer region changes and shared events, source buses, controls and startup identity remain intact

#### Scenario: Different source

- **WHEN** a supplied plan or startup text differs, or an unsupported graph is requested
- **THEN** the compiler refuses a dynamic companion without changing ordinary compilation

### Requirement: Recover a live Subchannel in Balance mode

For an otherwise supported Subchannel added during playback, the live projection SHALL accept Balance when the active mode returns to Balance even when inactive Stereo Pan width or Dual Pan positions differ from their defaults. Inactive coordinates SHALL remain in the document and SHALL NOT be delivered as independent controls on the one-coordinate writer.

#### Scenario: Restore Balance after a deferred edit

- **WHEN** a composer chooses an unsupported pan mode on a new Subchannel, changes its settings and selects Balance again
- **THEN** the running mix retains its previously confirmed route through the refusal
- **AND** returning to Balance publishes the supported position and enables subsequent eligible controls on the same owner

#### Scenario: Undo and Redo

- **WHEN** history revisits both modes or the document is reopened
- **THEN** authored positions and width remain intact, and revisiting an unsupported mode does not partially install it

### Requirement: Project live dynamic automation on the Score clock

For a qualified Mixer control added during ordinary Score playback the model SHALL project an enabled automation lane against that pass, distinguish a constant hold from a release, and reject mismatched ownership or parameter domain.

#### Scenario: Keep the pass time

- **WHEN** an eligible lane is assigned, edited, undone or released
- **THEN** projection uses the original render range, curve, resolution and tempo, including a lane with one fixed value

#### Scenario: Decline a changed target

- **WHEN** the supplied control belongs to a different item, parameter or project, or the lane is no longer eligible
- **THEN** the proposal cannot redirect automation to a different owner

#### Scenario: Release after an unrelated refusal

- **WHEN** a gate refresh observed a rejected route and the composer restores the original site before releasing its existing automation
- **THEN** the model may project the release for the independently confirmed owner on the original clock
- **AND** a stale projection alone cannot assign a new lane or admit an unrelated graph

#### Scenario: A preview needs a new routing image on commit

- **WHEN** an unrelated dynamic control previews during the Send curve and the full routing image cannot be published
- **THEN** an actual committed amount change reports deferral and an unchanged amount creates no extra write

### Requirement: Project automation for new Subchannels on the Score clock

The model SHALL project eligible newly added Subchannel level and Balance automation on the original Score clock. Independently assigned controls SHALL coexist without acquiring each other's writers or authorizing a topology change.

#### Scenario: Independent domains on one slot

- **WHEN** a new Subchannel has an automated level and a Balance curve while a Send is automated
- **THEN** each individual edit projects the correct values for its parameter with the original render offset, and releasing one leaves the other curves intact

#### Scenario: Decline a stale or incompatible curve

- **WHEN** an owner was replaced, Balance is unavailable, the parameter belongs to a compiled channel or the range or control kind differs
- **THEN** the projection cannot redirect the curve or weaken the manual and routing guards

### Requirement: Retain installed automation sites in a routing proposal

An ordinary Score MAY propose a routing change around eligible automation. The projection SHALL identify every required dynamic control and allow comparison of its attachment to the last confirmed graph. It SHALL NOT grant an automation writer or an engine acknowledgement.

#### Scenario: Add a parallel path

- **WHEN** a separate Subchannel or Send is added while an eligible curve is enabled
- **THEN** the resolved proposal carries the original target, private slot, incarnation and unchanged attachment for host validation

#### Scenario: A different attachment

- **WHEN** the active Send moves or its source or destination is replaced, or the output of an automated Subchannel changes
- **THEN** the proposal cannot attest that the same site survived, even if a name or physical slot is reused

### Requirement: Project shared route automation in project beats

The shared runtime projection SHALL keep eligible live route points in authored beats and distinguish release from a constant hold. Ordinary Score projections SHALL retain pass-relative seconds.

#### Scenario: Distinct clocks

- **WHEN** identical points are prepared for the shared writer and an ordinary Score with a non-unit tempo or offset
- **THEN** the shared projection retains authored beat coordinates and only the ordinary projection uses the pass clock

#### Scenario: Unqualified writer

- **WHEN** the running plan, route binding, control domain or parameter is ineligible
- **THEN** the model cannot grant a new curve or broaden shared startup admission

### Requirement: Keep automation attached to a shared route proposal

The shared projection SHALL require a qualified dynamic launcher binding and preserve the project clock and all confirmed automation attachments through an eligible parallel change. It SHALL NOT confer host ownership.

#### Scenario: Add an independent path

- **WHEN** the active shared plan proposes another Send while an existing Send or Subchannel holds its curve
- **THEN** the proposal identifies every required control, original incarnation, unchanged site and project-beat curve for independent checks

#### Scenario: Incorrect owner

- **WHEN** the launcher, active control or route attachment has changed
- **THEN** the proposal cannot justify continued ownership under that binding, including after slot reuse

### Requirement: Qualify saved manual routes on the shared launcher

A compatible shared launcher SHALL preserve a qualified, saved, manual source Send and its Subchannel with the original compiled identities. The compiler SHALL keep the Mixer after its sources and SHALL reject unsupported routing companions without weakening ordinary playback.

#### Scenario: Reopen an edited project

- **WHEN** a saved manual source Send to one empty Subchannel is reloaded and the matching shared launcher is prepared
- **THEN** the original Send amount, Subchannel level, gates and control identities belong to the compiled layout while a new parallel path gets independent owners

#### Scenario: Unqualified startup

- **WHEN** the writer, plan, control catalog or supported layout has changed
- **THEN** the compiler cannot adopt the supplied graph under another startup contract

### Requirement: Reopen paired manual Pre and Post Sends for shared playback

Shared routing SHALL qualify the manual stereo pair only when each tap and its saved destination are unambiguous. Each Send SHALL keep its own authored amount, identity and enabled state.

#### Scenario: Reopen a pair

- **WHEN** a supported source has a manual Pre and Post Send to one or two empty Subchannels after XML reload
- **THEN** the shared routing companion preserves both tap contributions, their separate gates and the Mixer after all producers

#### Scenario: Edited second attachment

- **WHEN** a pending edit changes the second tap, target or enabled state while the earlier layout is being admitted
- **THEN** the layout comparison rejects the mismatch even if all channel identities match and either Send is inaudible

### Requirement: Use the instrument association for a shared Mixer source

For a supported shared Mixer layout the routing companion SHALL accept an unambiguous explicit source association independently of the channel display name and SHALL retain the legacy match for an unassociated source.

#### Scenario: Custom display name

- **WHEN** a manually routed numeric instrument is linked to a source with a different display name
- **THEN** save and reopen preserve the link, the Mixer remains after the source and the shared companion retains its control and routing identities

#### Scenario: Conflicting display name

- **WHEN** a source name resembles the assignment but an explicit association selects a different owner
- **THEN** the shared companion refuses that evidence without changing the persisted project

### Requirement: Preserve independent numeric Orchestra sources in the shared Mixer

The shared companion SHALL accept two eligible numeric stereo Orchestra assignments with unambiguous independent strips and retain their compiled order for the performance. The Mixer SHALL run after both writers.

#### Scenario: Opposite ordering

- **WHEN** two eligible instrument assignments are linked to strips in reverse order and the shared launcher is prepared
- **THEN** the attachment, fader, gate and meter for each strip remain associated with the correct writer, including supported shared route edits and history

#### Scenario: Stale or ambiguous source

- **WHEN** the proposal loses an owner, reuses an identity or changes a required attachment during startup
- **THEN** Blue refuses the unproven shared layout without retargeting sound or changing project data

### Requirement: Bind a Track instrument to its shared Mixer strip

The optional shared routing companion SHALL bind one eligible Track instrument only to its own explicitly associated source. A generated number or display name alone SHALL NOT authorize a Track binding.

#### Scenario: Reopen a linked Track

- **WHEN** a supported Track-owned voice is launched with a proved source and, optionally, a second independent Orchestra voice
- **THEN** its Mixer controls and Sends follow that Track in the existing session with the terminal Mixer after both writers

#### Scenario: Replace or detach the voice

- **WHEN** the Track is removed, its instrument is replaced or a strip loses its required source association
- **THEN** a stale proposal cannot retarget a voice even with a reused number or equal code and Undo can restore the earlier authority when the original ownership is proved

### Requirement: Prepare a retained delay on a saved Subchannel

The portable model SHALL prepare the qualified manual Subchannel Pre stereo delay as a single retained processor for a shared routing session.

#### Scenario: Plan the saved delay

- **WHEN** an eligible project with one manual Send feeding a saved Subchannel Pre delay is reopened and prepared
- **THEN** the routed CSD binds the original delay once on its own strip, and preserves the terminal Master and other source writers

#### Scenario: Retarget or reject

- **WHEN** a later proposal changes the incoming Send or substitutes an unqualified processor
- **THEN** a valid destination change preserves the delay’s identity and an unsupported processor cannot borrow that identity

### Requirement: Exact consumption of routed Mixer gates

The routing projection SHALL consume exactly the supplied enabled Send and output gates in the order used by the project Mixer.

#### Scenario: Distinguish paths

- **WHEN** a mixture of enabled and disabled Pre and Post Sends is projected under Solo
- **THEN** the enabled Sends precede the owning output and the terminal Master consumes the final output gate

#### Scenario: Reject a size mismatch

- **WHEN** a supplied gate list is too short or too long
- **THEN** preparation returns a diagnostic and cannot publish an incomplete or misaligned candidate

### Requirement: Embedded BlueX7 voice contract

The embedded BlueX7 voice used for project generation SHALL retain its reviewed parameter order, live adaptation, pitch envelope references, release and output semantics.

#### Scenario: Adapt a voice

- **WHEN** the project compiler inlines the embedded voice for a selected algorithm
- **THEN** the selected algorithm and fallback remain, live envelope reads use the expected arrays, and release and instrument output occur in order

#### Scenario: Drift in the asset contract

- **WHEN** a required signature field, marker or substitution target disappears or changes order
- **THEN** a regression check fails without weakening the asset digest or TypeScript comparisons

### Requirement: Indexed startup processor ownership

Eligible running Mixers SHALL initialize each enabled startup processor once in indexed Opcode storage. Each admitted site SHALL process its ordered entries by the confirmed token independently of the current placement, preserving control binding, processor state and Master-last scheduling.

#### Scenario: Reorder or move a retained processor

- **WHEN** a supported edit reorders a retained processor or transfers it between eligible sites
- **THEN** the running processor uses its existing initialized element, follows the new order at the confirmed frame and preserves its memory

#### Scenario: Non-processor entries

- **WHEN** the stream includes a Send, a retired entry, a bypassed hole or a new reusable processor
- **THEN** the Mixer does not read an uninitialized element and keeps the native Send and replacement paths distinct

### Requirement: One ordered placement model for startup and added processors

Qualified effects already present when audio starts and qualified live additions SHALL use the same ordered placement and acknowledgment rules. Surviving owners preserve their storage on a change of position. Removal and recreation allocate a fresh lifetime.

#### Scenario: Edit an occupied graph

- **WHEN** a second compatible processor is copied or inserted beside a startup processor and a Send, moved across the Send, bypassed, removed and restored
- **THEN** the Mixer runs the acknowledged order exactly once and retains only the surviving owners and controls, with distinct memory for a restored or copied owner

#### Scenario: Reject unsafe alternatives

- **WHEN** a replacement conflicts with an existing writer, is superseded or cannot be prepared
- **THEN** the last confirmed audio and automation remain authoritative and explicit recovery can proceed without resurrecting the refused edit

#### Scenario: Silence a manual Send after a refused insert

- **WHEN** a supported ordinary Score cannot apply a processor change and the user turns off one manual Send
- **THEN** only that Send may close on its confirmed graph and processor ownership stays unchanged
- **AND** a superseded owner, active writer, mismatched graph or switch of another Send cannot authorize the change

#### Scenario: Preserve existing controls during playback

- **WHEN** playback admits an occupied chain with a saved manual Send or the user temporarily removes a soloed source
- **THEN** the first drag and cancellation address the admitted Send immediately, and only surviving or restored source identities contribute their Solo switches

### Requirement: Unified placement at shared playback startup

Qualified saved shared processors SHALL be emitted using the same ordered bank and placement semantics as Score startup while retaining their own writer and lifetime authority.

#### Scenario: Shared owner away from Master

- **WHEN** a qualified saved processor starts on a Subchannel and later moves
- **THEN** the original processor remains initialized once and appears only at the confirmed position, with Master last

#### Scenario: Mismatched startup

- **WHEN** a foreign writer, incompatible active automation or stale owner is proposed
- **THEN** no unqualified shared processor is installed and the existing fallback or refusal remains available

### Requirement: Ordered Score processor reduction on Subchannel removal

The portable model SHALL validate removal and restoration of a qualified saved Subchannel on ordinary Score against the acknowledged ordered image, including bypassed entries and inserts added during this pass.

#### Scenario: Add independent taps without a gain expression

- **WHEN** each output delays its corresponding stereo input by a qualified literal duration without a multiplier
- **THEN** the ordinary ordered Score image represents the same taps as explicit unity gain while retaining the authored project text
- **AND** swapped inputs, malformed products, additional statements and invalid durations remain ineligible

#### Scenario: Remove and restore only the affected owners

- **WHEN** a saved Pre gain is bypassed after adding a live Pre delay and the user removes the Subchannel receiving two manual Post Sends
- **THEN** only its own entries disappear, both Sends retain identity and amount while targeting Master, and every surviving processor keeps its ordered site with Master last
- **AND** Undo restores the same authored identities and destinations, the gain still bypassed ahead of the enabled delay, on a fresh strip incarnation

#### Scenario: Reject an unrelated change in either direction

- **WHEN** an attempted reduction or restoration also changes another owner, substitutes an identical-looking entry, alters order or restores an unexpected bypass state
- **THEN** validation fails without replacing confirmed placement or authorizing a gate-only publication of the rejected change
- **AND** the committed project remains available for save and later playback

### Requirement: Distinguish saved effect owners with matching local widget IDs

The live control plan SHALL resolve a manual control within its effect owner after project reload even when a different effect has the same name and local widget ID.

#### Scenario: Edit two reloaded controls independently

- **WHEN** a project stores two qualified gains with matching local widget IDs and distinct parameters
- **THEN** their live channels differ and each preview requires its own owner and parameter
- **AND** each committed edit and Undo targets only the corresponding channel

### Requirement: Project an inserted gain on the original Score clock

The portable model SHALL distinguish the curve of an eligible newly pasted automated gain from manual control and compiled startup writers. It SHALL project that curve on the original ordinary Score pass clock.

#### Scenario: Insert an automated copy after Play

- **WHEN** the destination receives a qualified single-knob gain with an enabled continuous multipoint curve
- **THEN** the proposal identifies the new owner, binding and placement and uses seconds relative to the original render start
- **AND** the curve is independent of the instant of Paste

#### Scenario: Avoid granting unconfirmed control

- **WHEN** the proposed gain has an ambiguous, stale or incompatible binding or the running profile is unsupported
- **THEN** projection fails without changing the confirmed sound
- **AND** neither the projection nor the manual path grants permission to publish a gain without its curve

### Requirement: Project private inserted gain handback without publishing a processor

For an already confirmed automated ordinary Score gain the portable model SHALL project release to the authored fixed value and restoration to the retained curve on the original clock. A projection SHALL NOT grant a manual preview, graph installation or permission to write.

#### Scenario: Remove and restore the Score assignment

- **WHEN** the composer removes the assigned line then undoes that removal
- **THEN** the release proposal preserves the unchanged curve, position and binding with the same fixed value as a fresh manual plan
- **AND** restoration proves the original automation against the confirmed released owner

#### Scenario: Undo overtakes an undelivered transition

- **WHEN** a newer revision exactly matches the acknowledged control after a pending release or restoration
- **THEN** the new matching receipt invalidates that older transition without changing the amount or mode

#### Scenario: The underlying processor or line changed

- **WHEN** the clock, owner, placement, line or switch proof is stale or the processor is unrelated
- **THEN** mode comparison fails without changing the confirmed receipt
- **AND** neither an ordinary point replacement nor an initial installation can stand in for mode delivery

### Requirement: Qualify the initial site of an inserted automated Score gain

For an eligible empty-start ordinary Score graph the model SHALL support a single qualified automated gain on either Pre or Post of a Source, Subchannel or Master. The proposed site SHALL include the exact strip, tap and preceding Send count in authored order.

#### Scenario: Paste next to a Send

- **WHEN** an eligible gain is pasted before or after a Send
- **THEN** only paths downstream of the inserted gain receive its processing
- **AND** disabled Sends retain their position and Master remains last

#### Scenario: A control edit cannot move an installed writer

- **WHEN** a candidate for the installed gain refers to another placement or a changed route
- **THEN** the control update is rejected without changing the confirmed graph or taking authority over another parameter

#### Scenario: Release follows a pending point on the same processor

- **WHEN** an eligible gain receives a point edit immediately followed by removal of automation
- **THEN** the authored projection retains the released amount and allows Undo after the updates succeed
- **AND** it grants no independent manual-only placement or control of a different pass

### Requirement: Project an inserted gain on the shared launcher beat clock

The portable model SHALL keep the authored project beats of an eligible inserted Master Post gain on a matching shared launcher. A shared proposal SHALL be distinct from an ordinary Score projection and SHALL NOT by itself authorize a host or manual write.

#### Scenario: A gain joins a prepared shared graph

- **WHEN** one eligible continuous linear gain is pasted on the otherwise unchanged empty-start shared processor graph
- **THEN** the proposed points retain the original project beat positions even at non-unit tempo
- **AND** undo and redo preserve the intended processor and parameter identity

#### Scenario: Reject a borrowed clock

- **WHEN** an ordinary Score, foreign launcher, unsupported profile or changed routing is substituted
- **THEN** the shared proposal fails and grants no access to the confirmed processor

### Requirement: Isolate a live private filter on Master Post

An ordinary Score pass with ordered routing and an empty startup rack SHALL admit one private Master Post Classic a/ak butterlp filter with a dry right channel. Validate body, calls, positive literal cutoff below Nyquist, ownership and layout before generating from typed values alone. Only a cutoff change to the same enabled filter at its confirmed site MAY replace its definition live, using fresh state before retiring the old processor.

#### Scenario: Install and restore a filter

- **WHEN** a qualified effect is pasted during playback, removed and restored
- **THEN** the left signal is filtered, the right remains dry and restoration uses fresh state after confirmed removal

#### Scenario: Preserve the confirmed definition

- **WHEN** an unsupported definition changes, a dependency is ambiguous or the pass layout is incompatible
- **THEN** refuse the unsupported update without overwriting the previous processor or forwarding authored source to the live compiler

#### Scenario: Replace only the literal cutoff

- **WHEN** the user commits, undoes or redoes a qualifying cutoff change
- **THEN** only an acknowledged replacement advances the audible owner while the right signal continues dry
- **AND** a rejected or stale proposal cannot retire the current processor

### Requirement: Resolve a stock constant for one live Master insert

An ordinary ordered stereo Score pass with an empty startup rack and independent sources SHALL support a single unbound Master Pre effect multiplying the left lane by Csound's stock M_PI token and passing the right lane unchanged. Preparation SHALL resolve the generated token through the running engine.

#### Scenario: Insert and restore the constant gain

- **WHEN** the qualified gain is inserted, removed and restored
- **THEN** the acknowledged changes follow the existing processor envelopes and leave the right lane dry

#### Scenario: Refuse an unverified dependency

- **WHEN** a different macro, compound expression or unverified definition is submitted
- **THEN** the previous mix continues without a new program from the unverified source

### Requirement: Bind a live stock gain to one numeric source definition

On an eligible ordinary ordered stereo Score pass starting with a single standalone numeric M_PI definition and otherwise independent sources, the isolated Master Pre stock gain SHALL use the effective startup constant. The presence of this definition SHALL NOT authorize other processor families.

#### Scenario: Source override

- **WHEN** an unchanged startup definition supplies a supported decimal value and the user inserts the qualified gain
- **THEN** the left signal uses that value after adoption and the right remains dry

#### Scenario: Dependency changes after playback starts

- **WHEN** the definition is changed or removed
- **THEN** the pass does not adopt a gain using the edited interpretation
- **AND** restoring the original definition permits a subsequent qualified edit

#### Scenario: Keep earlier commits and manual routing independent

- **WHEN** a valid insert is queued before the user edits Global Orchestra
- **THEN** its ordered snapshot can still publish with the original startup value
- **AND** while the definition matches, qualified Subchannels and manual Send edits continue to route through Master last

### Requirement: Distinguish a private filter call from its same-named numeric macro

An eligible ordinary Score pass with one verified numeric definition SHALL distinguish a same-named private filter call and macro references in a single isolated Master Post effect. The generated live program SHALL preserve the two gains and keep the original opcode and macro names private to the authored project.

#### Scenario: Insert, remove and restore the filter

- **WHEN** the approved filter uses the matching macro on the filtered left result and the direct right input
- **THEN** both gains follow the confirmed processor envelopes and restoring the effect starts fresh filter state

#### Scenario: Reject ambiguous or unconfirmed dependencies

- **WHEN** the current source, owner, call or macro use cannot be matched to the running definition
- **THEN** the previous audio continues and the edit cannot publish an arbitrary new program

#### Scenario: Keep the direct channel stable

- **WHEN** a cutoff edit would overlap two processors that both scale the direct channel
- **THEN** the edit waits for the next Play and the current processor keeps sounding

### Requirement: Move a direct stereo low-pass in the ordered Mixer

An eligible ordinary stereo Score pass with live preparation SHALL process an unbound two-line butterlp insert using the respective input and positive literal cutoff below Nyquist for each channel. Both filter memories SHALL travel with the confirmed processor when its position changes.

#### Scenario: Move, remove and restore a live filter

- **WHEN** the user moves an admitted stereo filter, removes it and undoes removal
- **THEN** movement keeps both histories, retirement follows the ordered fade and restoration starts fresh state on the original pass

#### Scenario: Reject an unqualified lane or unavailable preparation

- **WHEN** either call is unsupported or the pass lacks compatible preparation
- **THEN** no partial installation occurs and the previous mix continues

### Requirement: Follow the audible mono Track layout during ordinary playback

The eligible ordinary live routing companion SHALL preserve a verified mono Track pan law until a stereo processor becomes active, and use the stereo law while either insert site still reports stereo processing.

#### Scenario: Add the first eligible stereo gain

- **WHEN** the engine adopts a first compatible Pre or Post stereo gain on an eligible mono Track
- **THEN** the Track panner uses its stereo law for the adopted block and the Master smooths the topology transition
- **AND** the original gate and meter stages remain downstream of that panner

#### Scenario: Retire the last stereo insert

- **WHEN** the last stereo gain is retired
- **THEN** the stereo law remains in effect through the fade and the mono law resumes when the engine reports no active stereo insert

#### Scenario: Reject unsupported scope

- **WHEN** the panned startup or proposed rack lacks the required mono proof or contains an unsupported change
- **THEN** the new companion does not authorize that insertion

### Requirement: Preserve four lanes in ordinary live routing

The ordinary routing companion SHALL retain the compiled output width for eligible dry four-channel playback.

#### Scenario: Adopt and reverse a four-channel change

- **WHEN** the engine applies a qualified Mixer change and its reversal in an ordinary four-channel Score
- **THEN** each lane retains its signal order and the original gate and meter boundaries with the Mixer performing last

#### Scenario: Withhold unqualified processing

- **WHEN** the layout or processor width cannot be represented by the selected profile
- **THEN** admission refuses it without silently substituting a stereo companion or changing the running graph

### Requirement: Match the running width for Master Post insertion

The ordinary four-output routing companion SHALL process all four lanes in order for eligible independent Master Post gains.

#### Scenario: Install and reverse matching gain

- **WHEN** a matching four-input four-output gain is installed and undone on an eligible pass
- **THEN** the same pass processes every lane with its own gain and restores each original signal

#### Scenario: Decline incompatible declarations

- **WHEN** either processor width differs from the running width or the program cannot assign all outputs safely
- **THEN** the previous confirmed graph keeps playing and the refusal explains the required correction

### Requirement: Keep saved four-channel processors available during playback

The fixed four-channel Score companion SHALL bind eligible saved Master Post gains to their original indexed processor owners at startup.

#### Scenario: Start and edit after reopening

- **WHEN** an eligible four-channel project is saved, reopened and played with an enabled Master Post gain
- **THEN** the startup result applies every lane once and the same pass accepts a compatible chain edit and reversal

#### Scenario: Withhold unverified startup

- **WHEN** the compiled owner or signal layout does not match the saved program
- **THEN** live admission fails without a narrower substitute or partial rack

#### Scenario: Revalidate a changed gain body during playback

- **WHEN** text expansion or a line break makes the compiled program differ from the qualified gains
- **THEN** the edit cannot publish the unverified program and reversing it restores eligibility

### Requirement: Preserve sparse source ownership in the shared Mixer

The shared Mixer SHALL resolve supported sparse Orchestra assignments independently of strip position after save and reopen.

#### Scenario: Reopen three sources in reverse strip order

- **WHEN** a composer reopens a supported project with three nonconsecutive assignments playing into reversed strips
- **THEN** each source retains its own controls and Mixer path and Master runs last
- **AND** an individual control change leaves the other voices on their intended routes

#### Scenario: Reject an unsupported mapping

- **WHEN** the shared graph cannot establish unique owners or exceeds capacity
- **THEN** the routing companion refuses the graph before it can publish an incorrect mapping

### Requirement: Resolve multiple linked writers during shared playback

The shared Mixer SHALL distinguish supported Track sources by their compiled and authored owners, independent of strip position.

#### Scenario: Reopen two linked Track writers

- **WHEN** two eligible linked Track instruments have reversed Mixer strips after save and reopen
- **THEN** their compiled targets, controls and gates remain independent during shared playback
- **AND** Master follows both writers

#### Scenario: An owner changes

- **WHEN** a voice's link or instrument generation no longer matches the installed owner
- **THEN** requests that rely on the stale owner are refused without assigning its voice to another Track

### Requirement: Preserve several saved Sends on a shared tap

The shared Mixer SHALL accept supported manual Send chains within available capacity while retaining their original order and independent controls.

#### Scenario: Reopen a tap with repeated destinations

- **WHEN** a supported project has more than one manual Send on a single tap
- **THEN** reopened Sends retain their distinct identities and destinations in authored order
- **AND** an adjustment to one Send does not address another Send to the same destination

#### Scenario: Preserve disabled and silent Sends

- **WHEN** an eligible chain contains disabled and enabled zero-level entries
- **THEN** the graph preserves the difference and the remaining gate bindings still reach their correct owners

### Requirement: Route shared main outputs through Subchannels

The shared Mixer SHALL preserve eligible main output paths through multiple Subchannels on reopen, including empty Subchannels within supported capacity.

#### Scenario: A main output converges with a Send

- **WHEN** the source main path and a Send converge through Subchannels listed in a different order from their dependencies
- **THEN** the Mixer processes the paths in dependency order, preserves authored control identity and renders Master last

#### Scenario: A saved or pending destination cannot be used

- **WHEN** a destination is missing, ambiguous, cyclic or changed after preparation
- **THEN** the invalid or stale graph cannot replace the confirmed one

### Requirement: Preserve nested manual Sends in shared playback

The shared Mixer SHALL preserve valid manual Sends from Subchannels to downstream Subchannels inside supported limits and process Master last.

#### Scenario: Reopen a saved Subchannel Send

- **WHEN** a supported Subchannel feeds another Subchannel through a saved Pre or Post Send
- **THEN** the receiving strip includes each contribution once in dependency order
- **AND** the Send retains its own control binding and observes its tap position

#### Scenario: Reject an unsafe route

- **WHEN** a nested route would create feedback even through a disabled or zero-level Send or the destination cannot be resolved uniquely
- **THEN** the shared Mixer refuses the layout without changing the confirmed graph

### Requirement: Separate shared strip labels from running ownership

The shared Mixer SHALL preserve the linked Track owner across a group label change and distinguish each running incarnation of a removed and restored Subchannel.

#### Scenario: Rename a group and reopen the project

- **WHEN** a linked group is renamed, restored with history and saved under the new name
- **THEN** the reopened strip and its controls remain linked to the original Track and routing target

#### Scenario: Restore a removed destination

- **WHEN** a supported Subchannel is removed during shared playback and the removal is undone
- **THEN** the main output uses its fallback until restoration
- **AND** a retired preview cannot take control of the restored destination or supply its meter reading

### Requirement: Prepare explicit instrument changes for a shared launcher

The compiler SHALL prepare eligible shared Orchestra revisions separately from ordinary scheduled Score playback, maintaining the launcher’s public target identity, Mixer ownership and processor order.

#### Scenario: Prepare one dry numeric instrument

- **WHEN** a matching shared launcher and Mixer are prepared for a supported numeric GenericInstrument
- **THEN** the companion reserves private voice addresses, preserves public note addressing and places the running Mixer after every voice
- **AND** a candidate body for the same owner can be prepared without replacing the installed program or changing project content

#### Scenario: Refuse another writer

- **WHEN** a candidate refers to another assignment, generation, Mixer owner or incompatible dependency
- **THEN** preparation refuses the mismatch without reusing the old writer for a new owner or executing scripts

### Requirement: Prepare multiple shared Orchestra voices

The compiler SHALL preserve independent voice and writer identity in eligible fixed multi-instrument shared programs.

#### Scenario: Sparse owners in a different Mixer order

- **WHEN** multiple supported numeric instruments are prepared in a different order from the Mixer
- **THEN** each has a distinct private range and uses its original bus, and the Mixer declaration and event run after all voices

#### Scenario: Prepare one edit

- **WHEN** a selected instrument changes while another body is also edited
- **THEN** only the requested source becomes a candidate and no other change is implicitly published

#### Scenario: Refuse an unsafe layout

- **WHEN** an event cannot retain its target, fractional p1 or required fields, or a strip owner changes
- **THEN** the companion refuses preparation without modifying the project or installed graph

### Requirement: Apply an instrument after compatible Clip edits

The compiler SHALL permit an eligible shared body change after a compatible event-only edit to a looping Clip without granting new scheduling or assignment authority.

#### Scenario: Edit a Clip before applying source

- **WHEN** a looping Clip’s pitch changes through project history, the revised Clip is published and the same project supplies a new body
- **THEN** the next attack uses the refreshed pitch and selected body while the already sounding attack retains its source

#### Scenario: Change the target contract

- **WHEN** the refreshed Clip refers to a different owner, loses a required p-field or cannot preserve fractional addressing
- **THEN** the previous admission does not authorize a replacement against that Clip

### Requirement: Refresh authored Clips on a moved assignment

A moved shared owner SHALL admit a newly authored Clip attack at its confirmed destination only when document identity, owner, graph and target agree.

#### Scenario: Authored Clip

- **WHEN** an eligible Clip body is edited to address a moved instrument
- **THEN** the incremental compiler admits the new attack on the derived graph and the old number remains withdrawn

#### Scenario: Stale association

- **WHEN** the owner is replaced or the move is undone
- **THEN** a stale derived graph cannot authorize a different owner

### Requirement: Reopen independent shared routing curves

The shared Mixer SHALL establish all supported saved routing controls at the current beat before the first audible block and preserve their separate target ownership.

#### Scenario: Reopen assigned controls

- **WHEN** a project contains eligible paired Send curves distinct from their manual fallbacks
- **THEN** every assignment is installed before launch and follows the shared clock through transport changes

#### Scenario: Release one curve

- **WHEN** one target returns to manual control
- **THEN** the remaining curves keep their identities and playback values and Undo reinstates the removed assignment

#### Scenario: Invalid admission

- **WHEN** one binding is missing or belongs to another generation
- **THEN** a partial graph cannot begin performing with manual values substituted for required automation

#### Scenario: Reopen one manual and one assigned Send

- **WHEN** two eligible enabled source Sends feed the same empty Subchannel and exactly one retains its assignment after saving and reopening
- **THEN** the launcher SHALL verify both receipts in route order before sounding, apply the assigned curve at its own tap from the first block and leave the other amount independently manual
- **AND** restoring the released assignment SHALL preserve its peer and restore both writers on the next eligible launch

#### Scenario: Edit and undo the manual amount on held Clips

- **WHEN** a composer edits and then undoes the manual amount on a reopened mixed pair while both Clips sound and the assigned curve has reached its final value
- **THEN** for either manual tap each stereo frame SHALL retain the previous mix until the confirmed adoption frame and carry the newly authored mix from that frame
- **AND** the assigned tap, Subchannel and Master contributions SHALL remain intact without restarting either Clip

### Requirement: External script needs, fingerprinting, and live-refresh isolation

Generation SHALL report `External` script needs across Score, `Machine(EXTERNAL)`, Library, `PolyObject`, Clips, Blue Live, and `Frozen` originals, fingerprint both command lines and text bodies, support host-backed Score Object Test, and never execute `External` commands during live Clips refresh.

#### Scenario: Needs and fingerprint

- **WHEN** a project contains a `Content::External` or `Content::Machine(EXTERNAL)` object
- **THEN** `script_source(ScriptKind::External)` covers both command lines and text bodies, and `render_script_needs`, `clip_script_needs`, and `blue_live_script_needs` report `external` when required

#### Scenario: Live Clips refresh

- **WHEN** a user edits an `External` clip while Clips are playing
- **THEN** `prepare_clip_updates_incremental` refuses the edited clip without running any shell command

#### Scenario: Host-free Score Object Test

- **WHEN** host-free `test_score_object` is called on a non-empty `External` object
- **THEN** it continues to refuse with `"External commands are unavailable in Score Object Test."` while `test_external_score_object_with_host` executes with an explicit host callback

### Requirement: Prepare single clips for a running graph

Generation SHALL prepare chosen clips for a graph that is already compiled, without running a script. The notes MUST equal those that a full compile of the same project gives.

#### Scenario: Same instruments

- **WHEN** a clip changed and the instruments, Tracks and tempo that it uses are those of the running graph
- **THEN** its new notes and length are returned for its Track

#### Scenario: Changed dependency

- **WHEN** a clip uses an instrument, Track or tempo that differs from the running graph
- **THEN** it is refused with a reason that names the clip, and other clips are still prepared

### Requirement: Trim streamed Original Score excerpts

The TypeScript reference SHALL silence each bounded Original Score stream at its exclusive output end even when the scheduled note continues into control block padding.

#### Scenario: Entry and channel isolation

- **WHEN** playback begins partway through a mono or stereo excerpt
- **THEN** the stream retains its source offset and plays at most the independently rounded end frame minus the independently rounded entry frame, rounding half frames up for both
- **AND** gating one reader leaves other readers on the same output untouched

#### Scenario: Compare both exchanged edits

- **WHEN** the reviewed original and edited Welcome projects render through both generators
- **THEN** both stereo PCM streams match through the last selected sample and all subsequent block padding is silent

### Requirement: Compact Global Score tempo in ordinary playback

For a single numeric Global Score tempo table with digit-leading fields starting at beat zero with no competing project map, Blue SHALL interpret a first beat adjacent to the lowercase t opcode like a separated first beat. Ordinary engine automation and transport SHALL use the same pass-relative tempo, preserving ordered steps and ramps. Saving and generating CSD SHALL retain the authored Global Score spelling.

#### Scenario: Play a compact table after reopening

- **WHEN** a composer reopens a project containing only `t0 132` in Global Score and plays an excerpt
- **THEN** the playhead advances 2.2 beats per second from the excerpt start, the project ruler remains independent and the generated score retains the compact statement

#### Scenario: Reject an unqualified clock before engine startup

- **WHEN** a compact statement has missing fields, literals starting with a sign or decimal point, decreasing beats, nonfinite numbers, nonpositive BPM or a competing clock
- **THEN** ordinary playback planning fails without publishing a partial plan or changing the saved project
- **AND** compact syntax alone does not authorize scheduled playback or suppression of a competing project map during CSD generation

### Requirement: Return edits on reviewed desktop projects

A compatibility study SHALL identify the exact original, verify sequential edits and reopened data, and classify each execution boundary as passed, failed, rejected or unrun. No new execution authorization follows from successful loading.

#### Scenario: Compare an exchanged study

- **WHEN** both implementations have saved a reviewed study
- **THEN** reopen it and verify its edits, unchanged references and generation results before interpreting measured audio

#### Scenario: Reject drift before audio

- **WHEN** an input no longer matches its reviewed digest
- **THEN** refuse the comparison without executing a script or starting an unreviewed render
