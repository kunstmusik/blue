# Host Execution Specification

## Purpose

Compile trusted projects that require scripts or audio metadata while keeping the [portable model](../project-xml/spec.md) independent of runtimes. See [supported adapters and limits](evidence.md).

## Requirements

### Requirement: Explicit capabilities

The compiler SHALL request scripts and resources only through caller-supplied capabilities. Loading, copying and saving MUST never execute project code.

#### Scenario: Runtime absent

- **WHEN** a model contains a supported script with execution disabled
- **THEN** the script survives canonical reload and a compile requiring it reports a diagnostic without changing the document

#### Scenario: Restricted audio lookup

- **WHEN** a WAV reference resolves outside the native host's allowed root
- **THEN** the host rejects the request before returning metadata

### Requirement: Isolated compilation

Each compilation MUST start a fresh session, preserve on-load, score and instrument execution order and release resources on success and failure. WASM replay MUST reuse answers without repeating side effects and reject excess requests and reply bytes.

#### Scenario: Shared script state

- **WHEN** on-load initializes a counter consumed by score and instrument scripts
- **THEN** each stage observes the preceding writes and the next compilation starts from a fresh counter

### Requirement: Cancellation and supersession

The JS wrapper MUST invalidate active work on replacement attempts, committed edits, newer requests, abort and close. Late results MUST be discarded and acquired sessions disposed once.

#### Scenario: Session arrives after close

- **WHEN** an asynchronous session is acquired after the document closes
- **THEN** the session is released without invoking a closed handle or publishing a result

### Requirement: Opt-in Java execution

Native generation SHALL support explicit trusted Java execution via the separate Blue Java helper, preserving per-compilation state across Jython score, Machine, processor and instrument requests and Clojure on-load and score requests. Java MUST stay optional for loading, saving and ordinary generation. The adapter MUST NOT silently fetch declared project dependencies.

#### Scenario: Trusted project

- **WHEN** the caller enables Java and generates realtime or disk output
- **THEN** the helper runs in the project directory, keeps state in execution order and closes before a fresh compilation begins

#### Scenario: Interrupted or failed helper

- **WHEN** the helper times out, receives cancellation, fails to start or returns an invalid response
- **THEN** generation fails without playback or partial output, the host releases its child, and the project remains available for retry

### Requirement: Typed Python note processing

Processor-capable hosts SHALL exchange validated note lists with native and WASM callers. An unavailable processor or malformed result MUST produce a diagnostic without mutating the source.

#### Scenario: Returned note list

- **WHEN** a trusted processor updates timing, ties and numeric p-fields
- **THEN** subsequent rendering consumes the validated notes in returned order and preserves the original project XML

#### Scenario: Unsupported host

- **WHEN** no processor capability is present
- **THEN** the compiler retains the existing unsupported processor diagnostic before running a script on that object

### Requirement: Project-scoped audio observations for panning

A desktop project SHALL use only its explicitly granted native audio root for Track layout observations and clip playback preparation. That grant SHALL be independent of Java and script execution and stay outside saved project data.

#### Scenario: Local audio without a script runtime

- **WHEN** a user provides an audio root for a project with supported Track clips and explicitly plays it
- **THEN** metadata and playback resolve the same authorized sources on a worker without invoking script runtimes or granting other projects access

#### Scenario: No usable grant

- **WHEN** access is absent, a resolved path escapes the root or a late answer belongs to a replaced or retargeted project
- **THEN** no unauthorized metadata is used and playback cannot fall back to a stale result. The saved project remains editable

### Requirement: Prove an assigned curve through an owned engine

An explicit native verification run SHALL start a separate compatible server, play the assigned gain through its exported control, capture measured output without a device and release all resources. It MUST refuse stale, unowned or incompatible sessions.

#### Scenario: Measure gain against a negative control

- **WHEN** a steady sine traverses two known mixer gain plateaus and a ramp
- **THEN** the non-silent capture matches expected gain and disk audio windows within declared tolerances, and applying the same assertion to a fixed-gain control fails
- **AND** an attempted manual write to the automated channel during playback is rejected and cannot replace its curve

#### Scenario: Fail before sound starts

- **WHEN** launch identity, capability, framing, compile, control initialization or score admission fails
- **THEN** the run reports the failed stage, starts no performance and cleans up its own child without sending mutations to another process

#### Scenario: Avoid partially automated sound

- **WHEN** the project needs an unexported control or more active automation slots than the performer supports across all batches
- **THEN** no performance starts, even if individual store writes would have succeeded

#### Scenario: Stop or lose a reply

- **WHEN** the test stops, loses a mutation reply, cancels startup or replaces the run
- **THEN** it discards obsolete results, resolves or retires the uncertain session and reaps the owned process within a bounded interval before another run can use its resources

### Requirement: Authorized compilation for project playback

A desktop Play request SHALL prepare the ordinary Score, runtime parameter bindings and requested meter bindings from the same committed project and authorized host session. Java, JavaScript and audio grants MUST remain independent and project-scoped. Desktop JavaScript MUST require an explicit grant and use a bounded, cancellable native session without access to host services.

#### Scenario: Play without host services or meters

- **WHEN** the user plays an editable project that requires no host services and has meters disabled
- **THEN** the current committed Score and its enabled automation still prepare for playback

#### Scenario: Play with authorized host services

- **WHEN** a project needs a supported host service during Play
- **THEN** one session invokes each required callback once in normal compile order, including distinct calls to the same service. The prepared playback bindings refer to the same orchestra and Score as the generated result

#### Scenario: Failed or cancelled preparation

- **WHEN** a required grant is missing, the service fails or the request is cancelled
- **THEN** the host rejects the result and releases acquired resources. No partial performance starts and the saved project data remains available

### Requirement: Reconcile scheduled Score playback with the shared engine

Only a qualified shared session SHALL accept scheduled Score revisions. A successful submission MUST be distinguished from actual adoption under the current owner, run and revision. At most one performer and one authority per control may drive each playback request.

#### Scenario: Qualify the current program

- **WHEN** the selected device, compiled program, capabilities or live session is ineligible before the first performance
- **THEN** an ordinary run can start only after full retirement of the attempt, while Play is still current and ordinary playback preserves the requested music
- **AND** lack of support is reported when no faithful path is available

#### Scenario: Hear exactly one attack

- **WHEN** a revision is confirmed applied ahead of both old and new onsets in one pass while an earlier note sustains
- **THEN** the engine reports that revision as applied and the capture contains one attack at the new time, none at the old time and no interruption to the earlier voice

#### Scenario: Recover from uncertain publication

- **WHEN** a reply is lost, acceptance is delayed across Stop or a retained result is no longer available
- **THEN** the host reconciles the original identity with authoritative state or reports uncertainty and retires the affected session
- **AND** no blind retry, fallback performance or stale callback can double-schedule an event or change a replacement run

### Requirement: Managed performance input

The engine host SHALL negotiate input for the installed project and track voice ownership through terminal receipts.

#### Scenario: Independent notes

- **WHEN** one of two held notes is released
- **THEN** only the addressed voice retires

#### Scenario: Panic

- **WHEN** the client cancels all managed input
- **THEN** authored Score audio can continue independently

### Requirement: Reviewed Java compatibility observations

Blue SHALL require named, digest-pinned cases and explicit Java authorization before producing Java observations.

#### Scenario: Unapproved input

- **WHEN** a case is unknown or its bytes changed
- **THEN** the host is not run for that case

#### Scenario: Scope

- **WHEN** an approved case is generated
- **THEN** results stay separate from the portable baseline, project playback and audio grants

### Requirement: Java score test lifetime

Blue SHALL evaluate only the selected Python or Clojure object and its enabled On Load in an authorized Java Test session.

#### Scenario: Isolation

- **WHEN** a selected script is tested twice
- **THEN** each invocation owns a fresh interpreter and unrelated project code stays dormant

#### Scenario: Denied

- **WHEN** a project has no Java grant
- **THEN** no helper starts and Test provides a diagnostic

### Requirement: Bounded project JavaScript sessions

Blue SHALL require a separate explicit JavaScript grant for a trusted project and isolate the native VM from host services.

#### Scenario: No implicit authorization

- **WHEN** a project is opened normally or only Java or local audio was granted
- **THEN** no JavaScript runs

#### Scenario: Exhaustion

- **WHEN** a script exceeds a limit or the request is cancelled
- **THEN** the operation fails without publishing a partial program and the next fresh session works

### Requirement: JavaScript instrument compilation in desktop projects

Blue SHALL compile the enabled JavaScript instrument in the authorized project session and preserve its generated orchestra text.

#### Scenario: Generated orchestra

- **WHEN** a granted instrument emits orchestra code
- **THEN** the desktop compile uses the result in the selected instrument

#### Scenario: Failure

- **WHEN** instrument generation fails
- **THEN** the user gets a diagnostic and the previous result cannot play

### Requirement: Evaluation on a managed Project Audio session

Blue SHALL send a bounded orchestra or score evaluation only over an installed capable Project Audio connection.

#### Scenario: Current generation

- **WHEN** an explicit evaluation is accepted by the installed owner
- **THEN** a matching receipt identifies whether the code was evaluated or submitted

#### Scenario: Unknown outcome

- **WHEN** a submitted request loses its acknowledgement
- **THEN** the caller sees an uncertain result and no automatic retry occurs

#### Scenario: Unsupported engine

- **WHEN** the active connection lacks the required capability
- **THEN** the operation fails without switching runtimes

### Requirement: Private prepared Track media

Blue SHALL prepare immutable source and derived recordings under a bounded grant, retaining only validated media and cleaning up failures.

#### Scenario: Derive

- **WHEN** a qualified clip requires a constant speed change
- **THEN** only the stock recipe consumes a verified private source

#### Scenario: Cancellation

- **WHEN** the caller cancels preparation
- **THEN** the child and temporary resources retire without publishing an event

#### Scenario: Replacement

- **WHEN** source bytes change before launch
- **THEN** the host refuses the stale plan

### Requirement: Concurrent scheduled Score readers

Blue SHALL install each prepared recording with an exact acknowledgement and run qualified events on independent readers.

#### Scenario: Concurrent audio

- **WHEN** two verified events overlap in one eligible pass
- **THEN** each contributes its intended signal

#### Scenario: Teardown

- **WHEN** a pass ends or is cancelled
- **THEN** media stays alive until the owning reader is retired and the process reaped

#### Scenario: Replay

- **WHEN** a recording is replaced between plays
- **THEN** fresh preparation uses the new recording

### Requirement: MIDI stream mapping and grouping

Blue SHALL prepare a bounded import preview and build a new project from the same notes, selected streams, per-stream instrument IDs, note templates, trim settings and layer grouping.

#### Scenario: Trimmed stream

- **WHEN** the first note follows leading silence and trim is selected
- **THEN** placement moves to the first note and relative starts preserve absolute timing

#### Scenario: Invalid settings

- **WHEN** a stream is duplicated or a selected mapping is invalid
- **THEN** the import cannot publish a partial project

#### Scenario: Layer grouping

- **WHEN** the chosen grouping changes
- **THEN** the project uses that grouping with one layer per selected stream

### Requirement: Live Code run ownership

Blue SHALL keep evaluation scoped to the initiating editor and active Project Audio run.

#### Scenario: Stopped run

- **WHEN** a new run replaces the requested session
- **THEN** the queued evaluation cannot target the new session

#### Scenario: Accepted code

- **WHEN** an authorized evaluation reaches the intended run
- **THEN** the controlled engine output reflects that edit

### Requirement: Managed stereo effect revisions

Blue SHALL extend eligible live stereo effect processing while preserving dependency checks and atomic publication.

#### Scenario: Changed effect

- **WHEN** a supported effect revision is accepted
- **THEN** the intended stereo output is heard in the same run

#### Scenario: Rejected effect

- **WHEN** an unsupported processor is proposed
- **THEN** the installed chain stays authoritative and a later valid revision can succeed

### Requirement: Scheduled BlueSynthBuilder body replacement

Blue SHALL admit a stable numeric BlueSynthBuilder with fixed scalar controls to scheduled instrument body replacement on explicit Apply to Audio. It SHALL additionally admit one manual scalar knob under a confirmed shared writer for the same direct-output, Mixer-off assignment and startup.

#### Scenario: Accepted instrument

- **WHEN** only the eligible body changes and the composer explicitly applies it to audio
- **THEN** held voices continue and new attacks use the new body

#### Scenario: Changed dependency

- **WHEN** the startup control identity, binding, bounds, resolution or global dependencies change, or a seed changes without the owning live writer
- **THEN** body publication is refused without replacing the running voice

#### Scenario: Apply after a manual gain change

- **WHEN** the single confirmed writer has changed the knob and an explicit eligible body revision is applied to that schedule
- **THEN** the new body uses the same installed control and latest value, the held note retains its original definition, and both voices respond to subsequent knob changes
- **AND** a definitive source refusal or initialization rollback retains the same control authority and prior healthy definition

#### Scenario: Unavailable or mismatched writer

- **WHEN** the startup lacks confirmed write capability or the catalog does not belong to the exact startup
- **THEN** the combined profile cannot start, and any faithful fallback occurs only after retirement of an unperformed attempt
- **AND** a later unresolved delivery never starts a fallback performance

#### Scenario: Replace a knob with the same saved identity

- **WHEN** an instrument knob is removed and recreated using the original widget and parameter IDs on the same assignment
- **THEN** the old writer MUST NOT accept that knob or a body compiled against it, even when saved XML is identical
- **AND** undoing the replacement restores the original owner while fresh playback can bind the replacement

### Requirement: Managed post-fader send controls

Blue SHALL allow a supported existing post-fader send to adopt level and enablement changes in one managed performance.

#### Scenario: Changed send

- **WHEN** a supported send amount or enablement changes
- **THEN** the correct destination receives the revised contribution

#### Scenario: Unknown owner

- **WHEN** a send no longer has the expected identity
- **THEN** the engine cannot adopt a revision for a different entry

### Requirement: Managed send routing revisions

Blue SHALL retarget an eligible send between installed Subchannel destinations with graph validation.

#### Scenario: Reroute

- **WHEN** an installed send targets another compatible Subchannel
- **THEN** its contribution reaches the selected destination

#### Scenario: Feedback

- **WHEN** a candidate would close a feedback loop
- **THEN** the running graph stays intact and a valid retry is possible

### Requirement: Parameterized performance integrity

Blue SHALL verify a supported parameterized playback path across a change, refusal and recovery without mutating authored automation.

#### Scenario: Valid change

- **WHEN** the installed owner receives a supported control value
- **THEN** the signal reflects that value

#### Scenario: Invalid update

- **WHEN** a write no longer matches the parameter or run
- **THEN** it cannot alter another owner and valid playback can continue

### Requirement: Shared transport and powered stop

Blue SHALL preserve the verified shared Score and Clips owner when stopping a supported powered performance.

#### Scenario: Powered stop

- **WHEN** Stop is requested in a supported powered run
- **THEN** the same graph parks and replay has fresh run authority

#### Scenario: Ownership

- **WHEN** a callback refers to a previous run
- **THEN** it cannot change the new transport

### Requirement: Initial saved-loop adoption and joins

Blue SHALL install a valid saved loop at initial shared publication and preserve it across eligible Score and Clip joins.

#### Scenario: Saved range

- **WHEN** a supported project with a saved loop starts
- **THEN** the first crossing observes both loop endpoints

#### Scenario: Ownership

- **WHEN** a callback refers to a previous run
- **THEN** it cannot change the new transport

### Requirement: Legacy code repository migration

Blue SHALL migrate an eligible existing codeRepository.xml exactly once into the shared SQLite schema and record provenance atomically.

#### Scenario: First open

- **WHEN** uninitialized storage has an eligible legacy document
- **THEN** the imported tree and audit record appear together and repeated opens do not duplicate them

#### Scenario: Failed migration

- **WHEN** the legacy source is malformed or another writer intervenes
- **THEN** existing content remains intact and retry is explicit

### Requirement: Read-only Score layer inspection

Blue SHALL expose bounded paginated metadata for committed direct objects of a requested layer via the existing authenticated MCP service.

#### Scenario: Inspect

- **WHEN** a client selects a valid layer and beat window
- **THEN** the response orders objects by time then authored order and excludes code bodies

#### Scenario: Invalid locator

- **WHEN** the layer cannot be resolved
- **THEN** no other layer is substituted

### Requirement: Evidence for overlapping Original-speed Track audio under tempo changes

Blue SHALL qualify Original-speed overlapping Track audio separately from variable-tempo prepared stretching.

#### Scenario: Ordinary overlapping media

- **WHEN** controlled Original-speed clips overlap across a small tempo step or ramp
- **THEN** the offline native Rust and live Electron TypeScript renders produce equivalent stereo PCM with each reader audible

#### Scenario: Cancel between prepared materials

- **WHEN** collection is cancelled between two reader materials
- **THEN** no partial result is published and a new preparation can collect both readers

### Requirement: Managed AIFF disk rendering

Blue SHALL provide a managed PCM16 AIFF export in addition to WAV for Render to Disk.

#### Scenario: Scoped operation and verification

- **WHEN** a user selects a supported AIFF destination in Render to Disk
- **THEN** the staged audio validates as a complete AIFF recording before no-clobber publication and cancellation leaves no destination

### Requirement: Multi-Track prepared scheduled media

Blue SHALL prepare scheduled media across multiple audio-only Tracks with independent dry mixer routing, per-Track mono classification, monotonic event ordering, and safe rejection of mixed or unsupported mixer configurations.

#### Scenario: Multiple audio-only Tracks with mixed mono and stereo routes

- **WHEN** a project contains multiple audio-only Tracks with enabled dry mixer channels and overlapping clips (including empty auxiliary Tracks)
- **THEN** `prepare_track_score` emits distinct `track_key`s, events sorted by `start_beat` with original traversal `source_order` breaking ties, per-Track reader targets routed to each Track's mixer bus, and per-Track `mono_tracks` classification
- **AND** `matches_track_source` verifies every Track's resolved source identity

#### Scenario: Constant-tempo synced excerpt in a multi-tempo project

- **WHEN** a Sync or Repitch AudioClip lies entirely inside a constant-tempo segment of a multi-tempo project
- **THEN** ordinary CSD generation compiles the stretched voice cleanly while clips crossing a tempo step or ramp continue to be rejected

### Requirement: Ordinary RuntimeScore pause and resume

`EngineSession` SHALL support `Pause` and `Resume` across `Stock`, `Scheduled`, and `TrackMedia` shared RuntimeScore sessions while preserving `run_token`, paused beat/frame reporting, and clean `Stop` from either state.

#### Scenario: Pause and resume Scheduled playback

- **WHEN** `pause_scheduled` and then `resume_scheduled` run on an active `Scheduled` session
- **THEN** the engine reports `Paused` and then `Playing`, `stop_scheduled` succeeds from either state, and `publish_scheduled` is rejected while paused

#### Scenario: TrackMedia accounts for paused frames

- **WHEN** a `TrackMedia` session pauses at frame `P` and resumes at frame `R`
- **THEN** `terminal_frame` shifts forward by `R - P`, paused state reports the frozen beat and frame, and `stop_track_media` succeeds from `Paused`

### Requirement: Shared in-engine audition transactions

When the engine advertises `runtime-score-shared-audition-v1`, `EngineSession` SHALL encode and execute `SHARED_TRANSACTION_STAGE`, `DECIDE`, and `READ` (v1) on an active `clips::Session` without breaking `clips_state()` invariants or shutting down the session.

#### Scenario: Audition owns transport then completes or stops

- **WHEN** `start_shared_audition` adopts a compatible score on an active `clips::Session`
- **THEN** `clips_state()` reports `audition_active = true` using `SHARED_TRANSACTION_READ` until `stop_shared_audition` or natural completion returns the session to `Parked` or `Project` mode and synchronizes `run_token`

#### Scenario: Staged or adopted audition is rejected

- **WHEN** the engine rejects, cancels, or reports stale for an audition stage or adopt request
- **THEN** any pending candidate is cancelled cleanly, a typed error is returned, and the owning `clips::Session` remains usable

#### Scenario: Missing capability reports false

- **WHEN** the peer omits `runtime-score-shared-audition-v1`
- **THEN** `supports_shared_audition` returns `false` and `start_shared_audition` returns `UnsupportedCapability`

### Requirement: Advisory shared-session mixer meters

When a shared meter layout is configured, `EngineSession` SHALL subscribe to `engine.meters` and report key-mapped RMS, peak and interval-maximum readings in layout order on each state observation of a shared Stock, Scheduled, TrackMedia, Clips or live-input session.

#### Scenario: Valid frame maps by channel key

- **WHEN** the engine publishes a frame whose entries are in any order and cover every layout key
- **THEN** the next observation reports one lane per layout output in request order with the latest RMS and peak and the greatest peak of all frames since the previous observation

#### Scenario: Defective frame retires readings

- **WHEN** a frame is truncated, carries trailing bytes, declares another output count, repeats or omits a layout key, holds a non-finite value, or does not advance the sequence
- **THEN** readings are retired, the next observation reports meters unavailable, the last valid sequence is unchanged and the session keeps running

#### Scenario: Keys outside the layout are skipped

- **WHEN** a frame carries entries for keys that are not in the layout, such as live-mixer route meters
- **THEN** those entries are ignored and the remaining readings are reported

#### Scenario: Transport transitions retire readings

- **WHEN** a command stops or parks the session or stops all clips, or a session that no longer renders is observed
- **THEN** readings are retired and every frame read until one full publication interval after the acknowledgement is discarded, so a frame still in transit is never reported

#### Scenario: Completion on a powered session

- **WHEN** a Score completes on a session that keeps rendering live input
- **THEN** the observation reports the new run token without readings and the same discard interval applies

#### Scenario: Frame larger than the receive buffer

- **WHEN** a frame exceeds the current receive buffer but not the protocol ceiling
- **THEN** that frame is retired, the buffer grows, later frames are read completely and the session does not fail

#### Scenario: Ordinary meters keep their path

- **WHEN** a pass is configured with the ordinary meter manifest
- **THEN** shared meters are not configured on the same pass and ordinary meter windows behave as before

### Requirement: Mixer routing control writes

On a routed live mixer session, `EngineSession` SHALL encode `MIXER_ROUTING_CONTROL` with a fence pinned to the audible revision and report the native outcome without retrying an ambiguous reply.

#### Scenario: Send amount control write

- **WHEN** a routed Send amount is written with a token from the current routing status
- **THEN** the request carries the token, its incarnation, a nonzero advancing sequence, the Send kind and the value, and a Pending or Applied outcome is reported as accepted

#### Scenario: Refused control write

- **WHEN** the engine answers StaleBase, Unsupported, Capacity or a malformed reply
- **THEN** StaleBase refreshes the routing status and retries exactly once, any other outcome is reported as a typed refusal, and nothing is re-sent on a new engine

### Requirement: Disk render argument planning

The desktop host SHALL plan disk render arguments from Program Settings, then project message flags and advanced options, then the managed output path. Project options SHALL NOT redirect the managed output.

#### Scenario: Normal render

- **WHEN** a project has advanced disk options
- **THEN** they follow the program flags and message level and precede the managed output

#### Scenario: Complete override

- **WHEN** a project enables the complete disk override with an output file
- **THEN** its options replace the program flags and the named output is still staged, validated and published without overwriting

#### Scenario: Invalid override

- **WHEN** an override has no output file, names a realtime device or has an unterminated quote
- **THEN** Blue reports the problem before starting the engine

### Requirement: Staged output for each container

The desktop host SHALL validate every rendered container in private staging before exclusive publication.

#### Scenario: Incomplete audio

- **WHEN** a managed render leaves an empty, truncated or mismatched file
- **THEN** no destination is published and staging is removed

#### Scenario: Cancelled render

- **WHEN** the user cancels a render in any container
- **THEN** the engine stops and no destination appears

#### Scenario: Freeze output

- **WHEN** a user freezes while another disk format is configured
- **THEN** Freeze still produces validated PCM16 WAV

### Requirement: Shared Score control ownership

`EngineSession` SHALL accept the compiled control and gate catalog of a shared Scheduled or Track audio Score and confirm each write with the rules of ordinary playback.

#### Scenario: Writable catalog

- **WHEN** a shared Score starts with a plan that matches its startup
- **THEN** only that plan's unlocked manual channels and its gate signature are accepted

#### Scenario: Mismatched catalog

- **WHEN** the plan's channels, document, revision or gate signature differ from the shared startup
- **THEN** the session refuses to start before launching an engine

#### Scenario: Paused Score

- **WHEN** a control or gate is written while the shared Score is paused
- **THEN** the write is confirmed without resuming the Score

### Requirement: Send recovery on the real engine

The refused Send recovery SHALL be verified with refusals produced by Blue Engine and measured from its audio output.

#### Scenario: Full control queue

- **WHEN** Blue Engine refuses a previewed Send because its control queue is full
- **THEN** the captured Subchannel level comes back to the committed amount after the queue drains

### Requirement: BlueX7 values on a running performance

A performance SHALL accept manual writes to compiled BlueX7 parameter channels under the ordered delivery rules of other manual controls.

#### Scenario: Atomic voice

- **WHEN** a complete voice of 151 values is delivered
- **THEN** the engine receives one batch and either all values or none take effect

#### Scenario: Audible result

- **WHEN** an active-note value and a next-note value change on Blue Engine
- **THEN** captured audio shows the first on the held note and the second only from the next note

### Requirement: Automation ownership on a running pass

An ordinary `EngineSession` SHALL create and delete automation definitions for the compiled channels of its running pass and keep its catalog equal to the confirmed state of the engine.

#### Scenario: Delete a definition

- **WHEN** the owner of a sounding definition removes it
- **THEN** the engine stops driving the channel and later control writes to it are accepted

#### Scenario: Create a definition

- **WHEN** automation is enabled for a compiled channel without a definition
- **THEN** the engine drives the channel from the curve at the current pass time and manual writes are refused

#### Scenario: Refusal

- **WHEN** the engine declines one operation
- **THEN** the catalog keeps the previous owner of that channel and the pass continues

#### Scenario: Unconfirmed operation

- **WHEN** the reply to a creation or deletion is lost
- **THEN** the pass is retired before any other write

### Requirement: Replace a Machine instrument in a running pass

The host SHALL replace the generated instruments of one Machine in a running pass without stopping it, or leave every instrument unchanged.

#### Scenario: Apply changed code

- **WHEN** a Machine's instrument code is changed and applied while its note sounds
- **THEN** the sounding note finishes with the old code and the next note uses the new code

#### Scenario: Rejected code

- **WHEN** the engine rejects the replacement
- **THEN** playback continues, the old instrument stays in use and the message is reported

#### Scenario: A loop cannot start with the applied code

- **WHEN** a loop repeat does not start after a replacement
- **THEN** it repeats the previous instrument once, reports the Machine as not applied and keeps later control edits

#### Scenario: Change that needs a new Play

- **WHEN** the change adds a control, a table or global code
- **THEN** nothing is sent and the user is told to stop and play again

#### Scenario: Stale result

- **WHEN** the pass ends or the Machine changes before a replacement is ready
- **THEN** the result is discarded

### Requirement: Script permission from the user

The host SHALL run a project's scripts only after the user allowed that kind of script for that project, in Blue or through a launch option, and MUST NOT take permission from a project file.

#### Scenario: Not allowed

- **WHEN** an action needs a script that the user has not allowed
- **THEN** no script host starts before the user answers

#### Scenario: One kind allowed

- **WHEN** the user allowed JavaScript and a project also contains Python
- **THEN** Python still needs its own permission

#### Scenario: Unattended request

- **WHEN** a Repeat beat, OSC message or MCP request needs a script that was not allowed
- **THEN** no prompt opens and the part that needs the script does not run, with a message; the rest goes on

#### Scenario: Launch option

- **WHEN** Blue starts with `--javascript` or `--java-jar` for a project
- **THEN** that kind of script is allowed for the project in that run and nothing is stored

### Requirement: Read-only MCP inspection

An authorized MCP client SHALL be able to read an instrument, generate a CSD and read project resources of the active project without changing it.

#### Scenario: Read an instrument

- **WHEN** a client calls `get_instrument` with a listed instrument
- **THEN** it receives the committed instrument in Electron's form

#### Scenario: Generate a CSD

- **WHEN** a client calls `generate_csd` for a project without scripts
- **THEN** it receives the CSD that disk rendering would use

#### Scenario: Project that needs a script

- **WHEN** a client calls `generate_csd` for a project that needs a script, Java or an external command
- **THEN** the call fails with the reason and nothing runs

#### Scenario: Missing credential

- **WHEN** a request has no valid token or a foreign Origin
- **THEN** it is refused before any project data is read

### Requirement: MCP port fallback

The MCP server SHALL use the next free port within a bounded range when its preferred port is taken, on the loopback address only.

#### Scenario: Preferred port taken

- **WHEN** another program uses the preferred port
- **THEN** the server listens on another port, reports it and warns that clients set up for the preferred port send their key to that program

### Requirement: OSC from other computers

When enabled the host SHALL listen on all IPv4 interfaces for OSC transport and Blue Live commands. It MUST NOT expose project data or arbitrary editing. Rewind and marker commands MAY change the saved range, including clearing its end, or seek a shared performance without changing the range. Blue SHALL validate each datagram before dispatching the first matching prefix of each message in bundle order.

#### Scenario: Message from another computer

- **WHEN** another computer sends `/score/play` for an eligible active project
- **THEN** Blue requests Play under the unattended transport checks, which may join a shared session or replace a nonshared run

#### Scenario: Unavailable or unauthorized playback

- **WHEN** playback is unavailable or would need an additional script grant
- **THEN** the request cannot grant permission, run the unauthorized script or present interactive engine recovery

#### Scenario: Unknown or oversized message

- **WHEN** a sender floods the port or sends malformed packets
- **THEN** Blue drops malformed or oversized packets and polls valid bursts within the receive budget

#### Scenario: Prefix routing

- **WHEN** a valid OSC message arrives
- **THEN** Blue uses the first case-sensitive matching address prefix in this order — `/score/play`, `/score/stop`, `/score/rewind`, `/score/markerNext`, `/score/markerPrevious`, `/blueLive/onOff`, `/blueLive/allNotesOff`
- **AND** the supported arguments (`i`, `f`, `m`, `s`, `b`, `T`, `F`, `N`) are validated then ignored, unmatched addresses issue no command and trailing address text does not prevent a prefix match

#### Scenario: Ordered nested bundles

- **WHEN** a datagram contains an OSC bundle
- **THEN** Blue validates the entire datagram before accepting commands, visits nested messages in packet order and ignores timetags
- **AND** it rejects a malformed member or a datagram exceeding 16 KiB, eight bundle levels or 64 packets including the outer packet and nested bundles

### Requirement: MCP edits and playback control

An authorized MCP client SHALL be able to edit the active project, control its playback and render it to a new file only while the user allows it.

#### Scenario: Allowed edit

- **WHEN** the user allowed editing and a client changes an instrument with the current revision
- **THEN** the change is one undoable step, keeps changed Orchestra source pending until the composer uses Apply to Audio or starts a new performance, and does not stop a healthy pass. A terminal playback failure preserves the committed edit

#### Scenario: Stale edit

- **WHEN** a client sends an edit for an older revision
- **THEN** it is refused and the project is unchanged

#### Scenario: Not allowed

- **WHEN** the user has not allowed editing or playback
- **THEN** the call has no effect and its answer says that permission was not given

#### Scenario: Render to disk

- **WHEN** the user allowed rendering and a client names a new WAV file
- **THEN** Blue renders it into the project folder or a folder that the user picks

#### Scenario: Existing file

- **WHEN** the named file exists or the name leaves the folder
- **THEN** the call is refused and no file changes

#### Scenario: Client writes a script

- **WHEN** a client adds or changes a script in a project whose scripts were allowed
- **THEN** that script does not run until the user allows the project's scripts again

#### Scenario: Scripts

- **WHEN** a client with both permissions plays a project whose scripts were not allowed
- **THEN** no script starts

### Requirement: Observe exported parameter values without blocking playback control

The engine worker SHALL provide bounded read-only observations of confirmed exported channels for the active pass without interfering with commands or Stop.

#### Scenario: Confirmed live value

- **WHEN** the pass is confirmed and an exported automated channel differs from its staged value
- **THEN** the observation reports the live value tied to that pass and binding

#### Scenario: Unavailable or unconfirmed sample

- **WHEN** the transport lacks observation support, export is unconfirmed or the read fails or times out
- **THEN** the observation is unavailable, a staged value cannot be published as live and subsequent commands and Stop remain usable

#### Scenario: Delayed response

- **WHEN** a cancelled observation completes after the pass changes
- **THEN** its response cannot satisfy a later command or appear in the current observation

### Requirement: Confirmed Track body replacement

The managed pass SHALL accept an eligible replacement only against the current run and confirmed base and preserve unrelated sound.

#### Scenario: Bad opcode

- **WHEN** compilation fails and the user corrects the body
- **THEN** the previous body remains audible until confirmed retry and subsequent notes use the correction

### Requirement: Confirmed pre-fader Send edits

Project Audio SHALL retain the last confirmed route on rejection and scope transient updates to the compiled Send.

#### Scenario: Fader isolation

- **WHEN** the dry fader falls to zero with a Pre Send enabled
- **THEN** the Pre Send retains its level and a parallel Post contribution falls to zero

#### Scenario: Topology edit

- **WHEN** a Send moves to a different tap or is replaced during a preview
- **THEN** the stale preview cannot affect the new owner and unsupported topology waits for replay

### Requirement: Reader ownership for a launched audio bin

The host SHALL require the project audio grant and confirmed shared reader support before publishing a one-shot or looping bin.

#### Scenario: Reader lifetime

- **WHEN** a source changes before publication or Stop races preparation
- **THEN** the stale binding cannot start or leak and a later authorized launch prepares fresh bytes

#### Scenario: Confirmed launch

- **WHEN** a prepared one-shot begins
- **THEN** only its bound excerpt sounds and the reader is retired after its last engine use

#### Scenario: Repeated excerpt

- **WHEN** the active Loop cell crosses its period
- **THEN** the managed launcher restarts the bound excerpt at its selected offset without opening the source again

#### Scenario: Revoked launch

- **WHEN** the grant is withdrawn during playback
- **THEN** another launch using the old grant is refused and Track Stop remains available

#### Scenario: Explicit From Start on an active clip

- **WHEN** a fresh From Start reservation targets an already playing instance on its own or in a scene
- **THEN** the native session preflights the whole group and releases each replaced reader or voice once before starting the new cycle on the common boundary
- **AND** unrelated Tracks and Score keep their current phase, and inspecting the same command again does not start a second cycle

### Requirement: Concurrent prepared stretch on independent Tracks

The host SHALL isolate simultaneous prepared readers by Track, placement and run, sharing only verified identical derivatives. A tempo variation inside a stretched pass SHALL remain unsupported.

#### Scenario: Overlapping readers

- **WHEN** two Tracks use overlapping excerpts with different stretch recipes
- **THEN** each contributes its own expected signal and their combined stereo output agrees with offline rendering

#### Scenario: Changed source

- **WHEN** a source is replaced during preparation or a run is cancelled
- **THEN** stale derivatives cannot enter a new run and unused resources are reclaimed

#### Scenario: Ramp crossing

- **WHEN** a stretched pass crosses a ramp or a small tempo step
- **THEN** preparation reports the limitation before adoption and never approximates the pass at its initial tempo

### Requirement: Desktop one-shot engine ownership

The desktop SHALL require its one-shot Blue Engine to verify and monitor its direct parent before running Csound. Owner loss MUST terminate that child independently of Csound progress. It MUST NOT authorize signaling any other process, publishing unfinished output or deleting files.

#### Scenario: Desktop disappears during performance

- **WHEN** a desktop owning standalone playback, fixed Score fallback, prepared Track stretching, a staged disk render or Freeze exits unexpectedly
- **THEN** the owned engine exits even if an inherited output receiver remains open

#### Scenario: Invalid or unsupported ownership

- **WHEN** the one-shot engine cannot verify its owner or rejects the required option
- **THEN** the request fails without an unmonitored retry

#### Scenario: Live owner

- **WHEN** Csound completes while the owning desktop remains alive
- **THEN** the engine preserves its normal result and the desktop retains publication and teardown authority

### Requirement: Resolve authored audio within the granted folder

The native host SHALL use the same authorized local lookup for discovery, waveform reads, playback, rendering and relink validation. Project data and environment settings MUST NOT authorize file access or rewrite authored references.

#### Scenario: Ordered local search

- **WHEN** a relative audio reference has multiple candidates inside the grant
- **THEN** the project directory precedes the grant-relative file
- **AND** only bare names can fall back to the configured or default project media directory followed by SFDIR

#### Scenario: Direct local reference

- **WHEN** a local file URI or absolute path names an authorized regular file
- **THEN** the host resolves only that file, decoding URI escapes once

#### Scenario: Untrusted references or changed grants

- **WHEN** a reference escapes the root, has a remote URI authority or the grant has been revoked
- **THEN** no unauthorized file is opened and a stale result cannot authorize relink or playback

### Requirement: Confirm scheduled Orchestra assignment publication

The managed scheduler SHALL qualify each explicit Orchestra assignment request against the active owner, startup dependencies, metering decision, applied Score and confirmed definition. It MUST distinguish request identity from the project revision and reconcile the engine's actual base and outcome before reporting a new definition.

#### Scenario: Saved text and explicit retry

- **WHEN** an eligible saved body is applied or the same version is explicitly retried after definitive refusal
- **THEN** the request has a fresh identity without a fabricated project edit and stale or conflicting submissions cannot replace another owner's source

#### Scenario: Acknowledgement and rollback

- **WHEN** the engine adopts a body after the editor was detached or restores the preceding definition after initialization failure
- **THEN** the active scheduler reconciles the actual sounding request and reports the restored version on rollback without issuing another change

#### Scenario: Lost confirmation

- **WHEN** adoption or the sounding base cannot be established
- **THEN** Blue retires the uncertain pass, preserves project edits and never blindly retries or attributes the result to another pass

### Requirement: Preserve bound Master Post owners during live changes

The managed Score session SHALL retain each startup-bound Master Post processor and its compiled writer through qualified bypass, reorder and route updates. A new runtime processor MUST NOT introduce or take over a compiled writer. In an eligible initially empty rack the host MAY install qualified manual stereo gains in a Master Post chain, each with its own isolated numeric port.

#### Scenario: Bypass and reorder around a held note

- **WHEN** the composer changes a bound knob, bypasses and restores its effect and moves it around a literal effect
- **THEN** the confirmed chain uses the same owner and the current control value without restarting the note

#### Scenario: Reject an unbound replacement

- **WHEN** an edit would remove, replace or introduce a compiled gain writer
- **THEN** the playing pass keeps the prior processor instead of redirecting that writer
- **AND** restoring the qualified chain permits further supported edits

#### Scenario: Restore a cancelled preview safely

- **WHEN** a composer cancels an effect gain preview and the engine declines the restore, including when another channel has a pending edit
- **THEN** the worker keeps the confirmed value, reports the failure and stays available for a correction
- **AND** a bypassed gain or closed strip or Send cannot reopen over the declined attenuation
- **AND** a fixed processor due for bypass cannot receive a louder gain before its bypass is confirmed

#### Scenario: Reuse an authored widget ID

- **WHEN** a newly designed or copied knob uses the ID and parameter text of an earlier knob
- **THEN** only the original knob can drive the processor, including after Undo restores it

### Requirement: Independent Master Pre delivery during fixed rack playback

The managed Score pass SHALL retain the stock gain writer and bypass gate through qualified Post changes and MUST NOT restore the wet signal ahead of a declined attenuation.

#### Scenario: Change both taps on a held note

- **WHEN** the composer changes Pre gain and bypass and edits qualified Post processing
- **THEN** the same managed pass delivers the stock control and gate independently of the Post revision without restarting the note

#### Scenario: Decline a restored gain

- **WHEN** restoring a cancelled gain preview is refused before a gate opening
- **THEN** the gate waits for safe control delivery and the prior mix remains available

#### Scenario: Attempt to duplicate the Pre gain through a Post update

- **WHEN** a caller requests a Master Post slot with the identity of the running Master Pre insert, even after rewriting the processor to a literal
- **THEN** the host rejects the candidate before sending any change to the engine
- **AND** the original Pre processor remains available for manual gain, bypass and Undo

#### Scenario: A requested Pre bypass fails

- **WHEN** the engine declines the bypass and the composer increases the affected gain
- **THEN** the increase waits for a confirmed close or for a superseding request to keep the processor active
- **AND** lower levels and unrelated controls remain available

### Requirement: Independent control of sibling Pre Sends

The managed Score session SHALL preserve the other Send and held notes through a qualified edit, rejection, cancellation or undo affecting either source Pre Send.

#### Scenario: Reject and correct a retarget

- **WHEN** a stale routing revision is refused and a current retarget follows
- **THEN** the previous contributions persist through refusal and the confirmed update changes only the intended path in the same pass

#### Scenario: Retire a preview

- **WHEN** a previewed second Pre Send moves to Post during a deferred edit
- **THEN** its overlay retires without writing to its sibling
- **AND** undo permits a new independent preview without reviving the stale one

#### Scenario: Reject, detach and edit the other Send

- **WHEN** an amount and destination update is refused, its owner subsequently moves off the compiled site or is deleted, and the other Send changes
- **THEN** the detached Send keeps the last confirmed destination, amount and enabled state through the sibling update
- **AND** the new graph computes gates for those retained routes without restoring a transient preview or rejected effect rack

#### Scenario: Preserve the confirmed strip output and mute

- **WHEN** the engine refuses a strip change and its output becomes unavailable or its owner disappears
- **THEN** a later Send edit uses the last accepted output and keeps a departed strip's confirmed mute
- **AND** a departed Solo releases its peers, and a gate closed by another Solo is not itself a mute

### Requirement: Hear ordinary Score stereo panner changes

A qualified ordinary stereo Score pass SHALL apply Balance, Stereo Pan and Dual Pan mode, manual lane values, pan law and off-center boost through confirmed writes to the compiled owner. This permission extends to the same compiled owners in qualified fixed-insert and routed companions of an ordinary Score. Shared sessions and all other negotiated profiles MUST NOT inherit this permission.

#### Scenario: Adjust a held stereo signal

- **WHEN** the composer previews a position, cancels, switches mode, commits a width or side edit and uses undo or redo
- **THEN** both input signals follow their respective stereo gains and preserve phase in the same playing pass
- **AND** cancellation restores the prior value without a project history step

#### Scenario: Protect unconfirmed settings

- **WHEN** the engine declines a pan setting that may reduce gain
- **THEN** the confirmed setting remains in effect for playback and repeat, and a waiting gate opening cannot overtake the correction

#### Scenario: Preserve unsupported owners

- **WHEN** the compiled panner set is absent, exceeds capacity or does not include the edited strip
- **THEN** the setting waits for the next Play without stopping playback or writing to a different owner

#### Scenario: Protect the private panner controls

- **WHEN** a host call submits an invalid setting or an automation for a private mode, law or boost channel
- **THEN** the host rejects the batch before sending any command, preserving manual ownership

#### Scenario: A mute is still pending

- **WHEN** the engine declines a mute before the composer enables boost
- **THEN** the worker confirms the gate closure before applying the gain increase
- **AND** the end of a pass cannot acknowledge a declined setting or a gate opening waiting for correction

### Requirement: Offline reference for stretch at tempo boundaries

Blue SHALL verify ordinary Sync and Re-Pitch output against authored timing and channel pitches in both Rust and the Electron reference when a stretched pass exactly fills a constant-tempo interval of a varying project clock.

#### Scenario: A ramp or step ends at the onset

- **WHEN** the clock reaches 60 BPM at beat 2 by a linear ramp or step from 120 BPM and changes again at beat 3
- **THEN** the ordinary stereo render places a one-beat excerpt at 1.5 seconds after the ramp or 1 second after the step with one second of sound surrounded by silence
- **AND** Sync preserves both source pitches while Re-Pitch halves each pitch for a 120 BPM source
- **AND** prepared scheduling refuses the varying clock before acquiring media

#### Scenario: Moving a change inside the pass

- **WHEN** either change moves inside the pass by 0.01 beat or 1/48000 beat
- **THEN** the Rust and Electron disk compilers report unsupported stretch timing without emitting a playable disk score

### Requirement: Atomic audio scene publication

The host SHALL publish a complete verified reader set under one project audio grant and managed session, with independent bindings and negotiated capacity checks.

#### Scenario: Partial recording set

- **WHEN** one source is missing, outside the grant or replaced before admission, or the engine lacks enough reader slots
- **THEN** the scene cannot start with only the remaining readers

#### Scenario: Stale source during playback

- **WHEN** a recording changes after scene launch
- **THEN** a new launch using the stale capture fails, existing readers retain their captured bytes and Stop remains available

#### Scenario: Replacement during another source check

- **WHEN** an already checked recording is replaced while another recording is being compared
- **THEN** the final collective path and metadata check rejects the stale set before publication

#### Scenario: Fewer voice records than the two looping recordings require

- **WHEN** two full-length looping recordings each retain a prior voice across the next onset and only three voices are available
- **THEN** the host refuses publication even when the engine allows two simultaneous starts

#### Scenario: Partial cancellation before Ready

- **WHEN** a pending launch and Stop lose a member and the audio grant is withdrawn
- **THEN** Ready may still complete a surviving Stop but cannot start a surviving recording

### Requirement: One mixed Clip publication

The host SHALL publish instrument events and authorized recordings together, binding private recording paths only to prepared reader events.

#### Scenario: Missing resource

- **WHEN** an audio grant, recording, valid binding or negotiated capacity is missing
- **THEN** no subset of the scene starts

#### Scenario: Partially cancelled reservation

- **WHEN** the composer cancels a launch member before Ready and a recording subsequently becomes unavailable
- **THEN** remaining Stops can still take effect but a remaining launch still requires valid recordings and a current grant

### Requirement: Guard observed Clip changes through native consumption

For desktop scoped Clip changes the host SHALL reject a changed run, unconsumed predecessor, changed affected source or pending ownership, or new affected activation since the latest worker poll. When an affected reservation can cross before consumption, the engine SHALL check its pending command identity on that Track before any mutation.

#### Scenario: A reused Clip instance between polls

- **WHEN** the host reads a fresh effect on a requested Track with the same instance as the worker observed
- **THEN** no scoped Stop, Return or scene based on that observation is sent

#### Scenario: A pending launch crosses during verification

- **WHEN** an affected launch takes effect after the host observation but before native consumption
- **THEN** the engine reports a stale source and no member of the delayed action changes voices or pending ownership

#### Scenario: Negotiating pending ownership

- **WHEN** the engine lacks the pending ownership capability
- **THEN** requests requiring it are refused without fallback and unaffected requests retain the original encoding

#### Scenario: Obsolete or foreign observation

- **WHEN** a caller submits an observation after another poll, a graph publication or a Clip command, or submits an observation from a different session
- **THEN** the host refuses it even when the run, Track, source and pending fields are identical

### Requirement: Pin installed mixed readers during note updates

The host SHALL retain the original reader bindings, media revisions and private paths across note updates and check grant currency before dispatch.

#### Scenario: Retired permission

- **WHEN** access is withdrawn before a mixed loop update
- **THEN** no replacement is submitted, no source is opened and Stop remains available

#### Scenario: Pending mixed command

- **WHEN** the engine has consumed a mixed launch or Stop All reservation that has not crossed yet
- **THEN** a note update waits for the pending Tracks to resolve, Ready and cancellation stay available, and the issued command completes under its accepted graph revision

### Requirement: Preserve issued Clip revisions through crossings

The host SHALL defer graph publication for all refreshable Clips sessions while a control is unconsumed or any Track has a pending reservation. It SHALL validate command effects against the revision that accepted the command and preserve unseen effects for the next caller observation.

#### Scenario: Synth relaunch or Return to Score

- **WHEN** a consumed quantized launch or return still has a pending Track after another member is cancelled
- **THEN** editing an unrelated loop cannot advance the graph revision until the surviving member crosses or is cancelled, and Ready and Stop remain available

#### Scenario: Crossing between observations

- **WHEN** the pre-publication read sees a new command effect since the last worker poll
- **THEN** the host defers publication without consuming the receipt and the worker can observe the effect before retrying

### Requirement: Confirmed source Send tap moves

The managed Score session SHALL accept a qualified single source Send tap move at a control boundary, preserve the held performance and retain the last confirmed placement after refusal. A topology change of an enabled Send MUST receive one 10 ms Master correction.

#### Scenario: Adopt a tap change under a held note

- **WHEN** the composer moves a sole compiled Post Send to Pre on its original source and the engine confirms the revision
- **THEN** the Subchannel receives the signal before the fader and a new amount preview addresses the same Send
- **AND** cancelling that preview restores the committed amount and Undo restores the Post contribution

#### Scenario: A refused move loses its owner

- **WHEN** the engine refuses a move and the Send disappears before an unrelated Subchannel edit
- **THEN** the running projection retains the confirmed tap, amount, destination and enabled state
- **AND** an unrelated supported change may still be adopted

#### Scenario: Reconcile a stale preview write

- **WHEN** a control write requests a status refresh
- **THEN** a retry requires the acknowledged chain sites and writer ownership, including any confirmed tap move
- **AND** a different reported site fences the retry

### Requirement: Single audible boundary for terminal Subchannel removal

During eligible live Subchannel removal the managed Score SHALL preserve the pass and change incoming contributions at one native boundary.

#### Scenario: Direct output and parallel Send

- **WHEN** a held source sends both direct and parallel signals into the same eligible Subchannel and that Subchannel is removed
- **THEN** both contributions reach Master at one receipt with one 10 ms output correction
- **AND** Undo and Redo change both paths together with no retrigger or duplicate signal

### Requirement: Confirm dynamic route ownership at publication

A managed routing worker SHALL allocate physical routes against the confirmed pass and Ready bounds, preserving the current graph until authenticated acknowledgement.

#### Scenario: Superseded or refused topology

- **WHEN** a projection is stale, rejected or unresolved
- **THEN** no unconfirmed owner is treated as audible and uncertain delivery follows the existing fence
- **AND** controls addressed to an earlier owner cannot be silently redirected

#### Scenario: Capture parallel routes

- **WHEN** a running held source is redirected through an added Subchannel and receives a parallel Send
- **THEN** both channels reflect the expected direct and parallel contributions after the bounded transition without another performance
- **AND** removal and restoration update the sound under the same pass

### Requirement: Bind dynamic controls to the confirmed owner

The managed worker SHALL accept a dynamic control only for an eligible Subchannel level or Send amount in the current acknowledged pass. Numeric addresses alone MUST NOT authorize a write.

#### Scenario: Retired address

- **WHEN** a Subchannel or Send is deleted, restored or replaced and a preview arrives from the previous binding
- **THEN** the worker refuses the old target before sending a command
- **AND** only the current binding controls the sounding owner

#### Scenario: Unconfirmed routes

- **WHEN** an engine refuses or fences a proposed graph
- **THEN** newly proposed controls are unavailable and no preview silently retries against an unconfirmed owner
- **AND** an accepted preview is reversible without a project mutation

### Requirement: Validate new Subchannel observations

The managed engine adapter SHALL publish Subchannel peaks only for the active engine, current route slot and confirmed incarnation. Missing observations MUST NOT be synthesized from control values.

#### Scenario: Reuse a slot

- **WHEN** a Subchannel is removed and replaced in its previous slot
- **THEN** delayed values with the previous incarnation are discarded
- **AND** current source and Master observations continue independently

### Requirement: Admit compiled manual panners with routing

The ordinary Score routing worker SHALL negotiate only the compiled manual panner catalog within existing capacity and domain limits. Other playback owners MUST NOT acquire new control permissions.

#### Scenario: Stereo controls during playback

- **WHEN** an admitted original strip changes its balance, mode, width, law, boost or Dual Pan positions
- **THEN** the controls reach the same compiled strip and affect the measured stereo lanes
- **AND** unauthored, automated and invalid writes are refused

### Requirement: Authenticate fresh Balance separately

The control worker SHALL distinguish Balance from gain on the same Subchannel and accept only a current eligible binding and a finite normalized value.

#### Scenario: Stale balance

- **WHEN** a removed Subchannel is restored or another owner uses its slot
- **THEN** its previous Balance binding cannot write and its fader binding cannot address Balance

### Requirement: Adopt dynamic processor placement atomically

The route worker SHALL bind each supported processor at most once to the confirmed graph. It MUST distinguish a placement-only change from an identical graph and refuse to authorize stale placements.

#### Scenario: Retain a ringing processor

- **WHEN** the same private processor is moved through a Send or onto another strip and back
- **THEN** captured audio demonstrates the expected transfer and feedback state
- **AND** a rejected proposal or later gate update cannot install an unconfirmed transfer

### Requirement: Honor bypass on the same live processor

The worker SHALL validate the retained processor token independently from its bypass flag, including during recovery and history changes.

#### Scenario: Reject a bypass

- **WHEN** a bypass proposal fails or refers to a transferred processor that no longer owns its slot
- **THEN** neither a subsequent gate request nor an unrelated routing edit can silently authorize the declined bypass
- **AND** the last confirmed chain continues on a conclusive refusal

### Requirement: Keep inserted processors attached to their owners

The host SHALL validate processor ownership, allocation limits and physical positions against the acknowledged route. A retirement SHALL remove its writer. A new copy or restoration SHALL have independent state.

#### Scenario: Reject a partial substitution

- **WHEN** a proposed effect cannot be prepared at the requested position or the request is stale
- **THEN** the previous confirmed rack and paths stay in force
- **AND** an unrelated command cannot install the declined insert

#### Scenario: Restore an eligible insert

- **WHEN** an admitted insert is removed and restored
- **THEN** measured output distinguishes the restored signal from the removed one and the previous token cannot write to it

### Requirement: Change a routed gain without replacing the source

When a supported newly installed private gain moves or changes its coefficient the host SHALL apply the confirmed output to the intended path once, or retain the prior sound on conclusive refusal.

#### Scenario: Gain on the parallel path

- **WHEN** the gain is moved from the source to a Subchannel fed by a Send and then edited in place
- **THEN** independently measured stereo output follows the changed parallel path
- **AND** the dry signal remains present on the same pass

### Requirement: Bind the existing writer during live Orchestra startup

The host SHALL use the verified control catalog and gate plan of the qualified scheduled Mixer. It SHALL reject an unrelated writer or an incompatible plan before launch.

#### Scenario: Use controls across an assignment revision

- **WHEN** a revised body starts a later note during an older release
- **THEN** both voices follow the same confirmed strip and unsupported requests leave the accepted source intact

### Requirement: Retire a scheduled assignment without cutting off sounding notes

For a supported scheduled Orchestra assignment the host SHALL be able to withdraw its original owner and restore the same owner with the last acknowledged source. It SHALL bind these operations to the running session, the installed assignment, the Score revision and the engine's structural capability. Pending project text MUST NOT be evaluated by a withdrawal or a restoration.

#### Scenario: Withdraw and restore a voice

- **WHEN** the original assignment is disabled or removed while a note is held and the engine confirms withdrawal
- **THEN** that note and its Mixer path continue through release, and later attacks for the missing assignment do not sound
- **AND** restoring the original identity enables later attacks without replaying missed notes

#### Scenario: Prevent ownership transfer

- **WHEN** an assignment with the same number is substituted, an operation is stale or the engine cannot apply structural changes
- **THEN** the host does not install that assignment on the old route or claim an unconfirmed change
- **AND** an ambiguous result cannot authorize subsequent writes

### Requirement: Admit shared routing in a single Project Audio session

The host SHALL publish a supported parked launcher and its matching active routing plan before announcing readiness. It SHALL carry the acknowledged Mixer revision through subsequent shared operations and preserve existing fixed startup where unsupported before publication.

#### Scenario: Retain audio through a Send

- **WHEN** a held Clip is sent to a new Subchannel in parallel with its direct output and the Send is undone
- **THEN** the combined output follows the intended levels and returns to dry without a new voice or session

#### Scenario: Use shared controls after routing

- **WHEN** a shared transaction follows a confirmed route
- **THEN** the transaction uses the last completed Mixer revision even after several route revisions and cannot transfer to an unrelated session

#### Scenario: Ambiguous reply

- **WHEN** a post-publication operation loses its acknowledgement
- **THEN** the host retires the uncertain pass without opening a fallback performer

### Requirement: Observe shared Mixer additions

The shared host SHALL retain the original compiled meter manifest while observing new Subchannel slots from the same meter stream. It MUST check strip identity and incarnation against confirmed routing and retire stale samples.

#### Scenario: Extra readings

- **WHEN** an old or malformed Subchannel observation arrives for a previously used slot
- **THEN** its levels cannot appear on the replacement and valid original strip observations are retained when independently readable

### Requirement: Insert effects on a shared Mixer route

For a qualified empty stereo rack on a shared launcher Blue SHALL admit supported new inserts only when the running processor layout can implement them. It SHALL retain the same pass, source ordering and transport ownership during confirmed edits and preserve the last healthy route on refusal.

#### Scenario: Insert across a Send

- **WHEN** an eligible stereo gain is inserted, moved across a Send, bypassed and removed through history
- **THEN** each channel follows the confirmed processor placement while the held source and parallel path continue

#### Scenario: Unqualified processor

- **WHEN** a processor needs unavailable dependencies or the engine lacks the required feature
- **THEN** the change stays authored and the running graph remains available for a supported correction or explicit restart

### Requirement: Preserve held route automation at the next block

A native engine advertising route automation handoff SHALL apply the active curve to a confirmed route even when an earlier manual write drains after automation has produced a held value. A client requiring this guarantee SHALL check support before using the route automation path.

#### Scenario: Install before the next drain

- **WHEN** a manual Send or Subchannel write is queued after a block begins and automation installs before that write drains
- **THEN** the active definition remains audible on the next block even when its value has stopped changing
- **AND** a new definition installed after a release receives the same protection

#### Scenario: Release without reassignment

- **WHEN** a definition has been deleted and the stored manual value is restored
- **THEN** the deleted definition cannot regain control
- **AND** an unrelated gate or stale write cannot change automation ownership

### Requirement: Address automation on a confirmed dynamic route

The host SHALL limit dynamic Mixer automation to a currently confirmed endpoint on a supporting pass. It SHALL derive the binding from the acknowledged owner, reject stale or foreign controls and prevent ordinary writes from overriding an active curve.

#### Scenario: Install, adjust and release a curve

- **WHEN** a running Score installs, changes and releases an automation curve on an eligible new Mixer route
- **THEN** the owner follows its curve on the current play clock and resumes its stored manual value on release
- **AND** manual control remains unavailable until release is confirmed

#### Scenario: Decline a stale or unqualified owner

- **WHEN** the peer does not support the feature, a token has been reassigned, an owner belongs to another pass or a delivery is refused
- **THEN** no unrelated binding is changed and an outright refusal leaves the previous sounding control intact
- **AND** uncertainty cannot release the owner for competing use

#### Scenario: Restore refused after successful deletion

- **WHEN** the automation definition has been removed but restoring the stored manual value is refused
- **THEN** the host keeps the endpoint reserved, reports an incomplete release and can retry the restore without deleting twice
- **AND** a new explicit assignment can reinstall the definition

### Requirement: Verify installed curves before a live routing change

The host SHALL require a matching live control, confirmed definition and attachment for every required dynamic lane and preserve each held lane across ordinary routing changes. It SHALL keep existing safety closures independent of admission.

#### Scenario: Retain a completed curve

- **WHEN** the peer installs a curve and then acknowledges a compatible new path
- **THEN** that curve retains ownership with the new control generation and can be edited and released using the new handle

#### Scenario: Reject an unconfirmed dependency

- **WHEN** a proposed graph needs a missing installation, a partially released control or a changed attachment
- **THEN** the host declines before publication or a no-op acknowledgement, with no transfer of the prior lane

### Requirement: Confirm the shared playback clock for Mixer automation

The shared host SHALL require compatible automation, route and handoff capabilities before installing a new route curve. The confirmed writer SHALL use the shared Score transport beat across parked and advancing states.

#### Scenario: A sustained Clip with Score joining

- **WHEN** a shared Send has a nonconstant curve and a held Clip continues before, during and after Score transport movement
- **THEN** the channel follows the project position and releases to the stored amount without restarting the Clip

#### Scenario: Incompatible session

- **WHEN** a required capability or the current control identity is absent
- **THEN** the host refuses the write without changing the existing route or taking a new clock

### Requirement: Automate a routed Send present at startup

An engine advertising `live-mixer-startup-send-automation-v1` SHALL provide an automation endpoint for each validated Send in the initial routed Mixer graph and in each accepted successor containing that same owner.

#### Scenario: Confirm the amount before performance

- **WHEN** the host installs a valid curve on a routed Send before the first block
- **THEN** the first processed block uses that value and an eligible routing revision retains the curve on the same Send

#### Scenario: Retire the original target

- **WHEN** a routing change fails or retires the original Send
- **THEN** failure keeps the confirmed route intact and a retired target cannot redirect its curve to another Send

### Requirement: Assign a curve to a saved manual Send during shared playback

For eligible shared playback the host SHALL support live automation on a confirmed initially manual Send only when the negotiated engine, active target, authored site and session clock all match.

#### Scenario: Assign and restore

- **WHEN** a composer assigns a curve to that Send, edits the curve and removes the assignment
- **THEN** the running Send follows the confirmed curve and returns to the stored manual amount without restarting its source

#### Scenario: Unsupported or stale owner

- **WHEN** the initial Send capability is missing or the confirmed owner no longer matches the request
- **THEN** the host does not address an unverified writer or report the unsupported edit as sounding

### Requirement: Admit the retained Subchannel delay at its saved site

The host SHALL verify a saved Subchannel delay against its compiled site and preserve its running instance when a manual Send feeding it changes destination.

#### Scenario: Keep the tail

- **WHEN** a Send switches from the Subchannel to Master during a held note
- **THEN** the source continues, the previous stereo delay drains and the new level reaches Master in the same run

#### Scenario: Reject unsafe placement

- **WHEN** the proposed compiled processor differs from the verified site or generation
- **THEN** the host refuses to acknowledge a different processor and retains the healthy owner where possible

### Requirement: Retirement and rapid restoration of a stateful Mixer processor

A shared Mixer performance SHALL preserve the audio lifetime of each admitted stateful processor across retirement and restoration. Restoring a confirmed removal before its fade completes SHALL start a distinct instance without reactivating the retiring one.

#### Scenario: Restore while a previous delay still drains

- **WHEN** a 48 kHz performance adopts a fresh delay 64 to 448 frames after removing its predecessor
- **THEN** both instances process in native order for the overlap, each at most once per block, and the new delay emits no old queued samples
- **AND** the source continues, Master remains last and the measured stereo samples agree with independent predictions through expiry and the first new echoes

#### Scenario: Cancel before retirement

- **WHEN** the user undoes a prepared removal before it becomes audible
- **THEN** the original processor, held source and delay memory remain continuous without a new installation

### Requirement: Capacity recovery at the native Mixer rack boundary

The native Mixer SHALL preserve the confirmed audio, owners and audible revision when all available processing racks are occupied or draining. A reservation SHALL remain unavailable until the block completing its expiry finishes.

#### Scenario: All racks occupied

- **WHEN** fifteen racks are retained and one drains in a sixteen-rack native performance
- **THEN** an additional processor is refused for capacity before and during the expiry block without replacing an active or draining instance
- **AND** bypassed racks retain their reservation until explicitly retired

#### Scenario: Explicit retry after expiry

- **WHEN** the expiry block has completed and a fresh request is prepared
- **THEN** a free rack may accept a new token with clean audio state
- **AND** cancelling an unpublished preparation does not consume the rack or change the confirmed path

### Requirement: Independent live Mixer capacity limits

A qualified Mixer SHALL admit more than four processors within its verified logical, site and protocol capacities. Established startup owners SHALL consume no reusable installation rack. New owners SHALL be bounded by actual capacity with the confirmed graph unchanged on refusal.

#### Scenario: Many compatible startup effects

- **WHEN** a project starts with forty-eight qualified stereo effects
- **THEN** the indexed performance agrees with the reference mix and the original processors can be reordered without a fresh installation

#### Scenario: Insufficient processing space

- **WHEN** a transaction would exceed an available logical, compiler or physical limit
- **THEN** the engine retains previous audio and the user receives a recoverable refusal, with no partial installation or automatic retry

### Requirement: Bounded investigation of additional live processing storage

Any proposed growth of runtime storage SHALL be evaluated separately from logical slot count and cumulative compiler budget, using opt-in reproducible evidence. Production SHALL retain its existing bounds until the expansion is qualified.

#### Scenario: Prototype storage beyond the shipping limit

- **WHEN** a controlled run requests more than sixteen runtime owners
- **THEN** preparation, adoption, audio, resource use and recycling are measured separately, with any unsupported operation reported explicitly

#### Scenario: Growth cannot be proved safe

- **WHEN** the resource limit is exceeded or a supported build cannot demonstrate correct lifetimes
- **THEN** the production limit remains unchanged and no unsafe rebinding or partial audio edit is exposed

### Requirement: Common physical placement for retained processors

At qualified fixed and movable routing sites the host SHALL use one physical row builder for ordered processor placements during startup and publication. It SHALL preserve each owner's admitted lifetime and validate exact rows before accepting a recovered outcome.

#### Scenario: Retained and restored processors

- **WHEN** a placement changes relative to a Send or a restored owner moves
- **THEN** the confirmed physical token appears once at the requested Pre or Post offset and the Send keeps its token

#### Scenario: Missing or stale owner

- **WHEN** a position is invalid or recovered rows identify another owner
- **THEN** the host declines the proposal or leaves its outcome unresolved without confirming a different graph

### Requirement: Preserve Send and output ownership through Subchannel removal

The running Score Mixer SHALL remove a qualified Subchannel with its outgoing Sends, retarget surviving inputs once to the final Master and preserve their authored identity, amount, gate and tap. Undo SHALL restore the original routing without reviving stale runtime controls.

#### Scenario: Several paths into a Subchannel

- **WHEN** a composer removes a Subchannel receiving Pre and Post Sends and a main output
- **THEN** only enabled paths contribute at the corrected destination and every surviving Send keeps its identity, amount and tap

#### Scenario: Restore outgoing and disabled Sends

- **WHEN** the composer undoes removal of a Subchannel that fed a second Subchannel
- **THEN** the original ordered edges and gates return, with new runtime ownership for the recreated strip, and stale or cyclic edits cannot change them

#### Scenario: Refuse a manual Send on the ordered Score path

- **WHEN** the engine declines a saved Send amount, explicit destination, enable or tap change and a sibling revision is already queued
- **THEN** the queued graph cannot silently apply that refused edit
- **AND** restoring the confirmed routes and levels through Undo allows a new correction while ordinary safety closures remain available

### Requirement: Atomic retirement of ordered Score Subchannel processors

The native host SHALL publish a qualified saved Subchannel removal and its ordered processor changes as one acknowledged Score revision, preserving surviving processor lifetimes and Master-last execution.

#### Scenario: Retire a bypassed startup gain and an enabled live delay

- **WHEN** the saved Subchannel receives two manual Post Sends and both Pre processors are removed with the strip after prior revisions settle
- **THEN** both Sends switch to Master in the same adoption as removal of the strip and its gain and delay
- **AND** the continuing stereo output reflects the direct and redirected signal after the transition with no further contribution from the deleted delay

#### Scenario: Restore bypass before enabling

- **WHEN** Undo restores the strip after settlement and a later revision enables its restored gain
- **THEN** both Sends reach a fresh strip with a bypassed gain ahead of a fresh delay, and enabling the gain preserves that delay’s memory
- **AND** unrelated sounding owners remain continuous and old strip observations and control writes have no authority

#### Scenario: Reject or retire safely

- **WHEN** the proposed change lacks an exact witness, overlaps an unsafe fade, exceeds available capacity or lacks a trustworthy acknowledgement
- **THEN** no partial routing or processor image is accepted and no unavailable position is reused
- **AND** a known rejection preserves the confirmed pass while an unresolvable outcome retires the untrusted pass without replaying the edit

### Requirement: Atomic ordered mixed paste during ordinary Score playback

For an eligible ordered Score chain the host SHALL publish a committed group of qualified unbound processors and a manual Send as one complete audible revision. It SHALL preserve retained owners and execute Master last.

#### Scenario: Paste between an occupied source trim and Send

- **WHEN** a single project command inserts a delay, a Send and a trim in that order after the saved trim on source Pre or Post
- **THEN** both new processors and the new route enter the same block with their normal transitions and no intermediate audible revision
- **AND** the copied Send reads before the copied trim, the saved Send reads after it and the original Master delay continues without retriggering the Score

#### Scenario: Undo and restore a settled group

- **WHEN** the composer undoes a settled paste and redoes it after retirement
- **THEN** each action changes the complete group in one audible revision while retained processing continues through the transitions
- **AND** Redo restores the authored identities with fresh processing memory and a fresh Send incarnation

#### Scenario: Prevent partial adoption

- **WHEN** the ordered proposal is declined because a member cannot be installed
- **THEN** neither a processor subset nor the new Send is published, the authored change remains undoable and unrelated queued edits cannot silently apply the refused group
- **AND** a stale reply, gate-only update or retained rack cannot confirm the group

### Requirement: Dependent ordered Score edits after removal of an unavailable insert

The managed Score session SHALL keep a cross-strip processor move and a subsequent two-effect paste pending while their locally unavailable insertion anchor remains authored. It SHALL resolve the proven dependency in gesture order after explicit removal of the anchor, without restarting the Score.

#### Scenario: The proposed successor has not reached its new location

- **WHEN** a never-installed processor blocks a move from Subchannel Pre to source Post and two effects are pasted immediately before the waiting mover
- **THEN** the confirmed source, Send, Subchannel and Master continue sounding at their original sites
- **AND** the project retains each separate undoable edit without placing either copy at the old site or publishing a partial group

#### Scenario: Remove the blocker on the same pass

- **WHEN** the composer removes only the unavailable processor and the move and paste still match the original owners and dependent positions
- **THEN** the move is acknowledged before the paste and both copies enter together in one subsequent audible revision with independent memory
- **AND** the existing Send preserves its owner, the Master delay continues last and no synthetic project history steps are added

#### Scenario: Interrupt or refuse the sequence

- **WHEN** a stage is refused, superseded or cancelled, or the pass changes while an acknowledgement is pending
- **THEN** no later stage can use that attempt as authority and a known refusal preserves the last confirmed sound
- **AND** an uncertain adoption retires the affected pass without automatically replaying a mutation

#### Scenario: Revisit the blocker through history

- **WHEN** settled Undo restores the unavailable insert and Redo removes it again
- **THEN** the project revisits the authored identities and dirty states while the unavailable definition remains excluded from audio
- **AND** an already confirmed placement is not installed again and a branched history cannot release abandoned work

### Requirement: Resolve an excluded Mixer processor by correcting its definition

Ordinary managed Score playback SHALL admit a proven correction of a locally excluded processor before releasing the waiting cross-strip move and the dependent group. The prior exclusion alone SHALL NOT grant a retry of a native preparation or publication.

#### Scenario: Correct the unavailable insertion anchor

- **WHEN** a locally excluded insert, a move before that insert and a group immediately before the mover are followed by an explicit compatible definition correction of the same insert on the same branch
- **THEN** the corrected insert is acknowledged at its original site before the move and the move is acknowledged before the whole group
- **AND** the Send retains its owner, the Master delay continues last and the running Score keeps its transport
- **AND** the correction is one project action and its intermediate audio projections are absent from project history

#### Scenario: Lose authority during correction

- **WHEN** ownership changes, the pass ends, a stage is refused or superseded, or a required acknowledgement is absent or inconsistent
- **THEN** the waiting stages cannot use that attempt to publish further work
- **AND** a known refusal retains the last confirmed sound and an uncertain adoption retires the affected pass without retry

#### Scenario: Revisit an excluded definition

- **WHEN** settled Undo and Redo revisit the original unsupported and corrected definitions
- **THEN** project history restores the authored states without installing another copy or retrying a declined write

### Requirement: Hear an independent insert while a dependent group waits

The managed ordinary Score session SHALL be able to apply a proven independent effect paste on a disjoint chain after a locally excluded insertion, a dependent cross-strip move and a group paste. It SHALL distinguish delivery order from the project's edit history.

#### Scenario: A different chain is available

- **WHEN** the composer pastes one compatible processor on a disjoint chain and the current pass proves that only the preceding excluded sequence is waiting
- **THEN** only that independent processor is added to the confirmed mix and the other three edits remain pending
- **AND** feedback identifies that partial progress without claiming the unavailable insert was applied

#### Scenario: Resolve the original placement after confirmation

- **WHEN** the independent processor has been fully acknowledged and the composer removes or explicitly corrects the original unavailable insert on the same branch
- **THEN** the corrected processor if applicable, the mover and the whole group are acknowledged in order while the independent processor remains in place
- **AND** keyboard Undo and Redo revisit the resolution without duplicate installations or synthetic project edits

#### Scenario: Ownership cannot be confirmed

- **WHEN** the independent change is refused, an acknowledgement is incomplete, resolution precedes confirmation or the request loses authority
- **THEN** the pending group cannot be released by that attempt or retried by an unrelated change
- **AND** a known refusal preserves confirmed sound and uncertain publication retires the affected pass

### Requirement: Retain confirmed Mixer ownership after a submitted insertion is refused

The host SHALL exclude an unchanged refused installation from later full Mixer submissions until explicit recovery. An unrelated edit SHALL NOT implicitly authorize a retry.

#### Scenario: A subsequent image still contains the refused effect

- **WHEN** a submitted insertion is explicitly refused and a dependent move or a paste on a different chain offers an image still containing it
- **THEN** the host sends no second installation and retains the last confirmed routing targets
- **AND** undoing just the later operations does not retry the refused effect

#### Scenario: The composer restores the confirmed image

- **WHEN** the composer undoes the refused insertion as well as its successors
- **THEN** the host recognizes the confirmed placement without installing a duplicate processor or retrying the refused descriptor

### Requirement: Preserve an audible Mixer processor during failed native preparation

The native Mixer SHALL retain the confirmed chain and its output if a new processor fails compilation or initialization while an earlier processor is sounding.

#### Scenario: Prepare another processor in a running bank

- **WHEN** the engine refuses a candidate before publication
- **THEN** the existing chain remains audible without a new applied revision, an unowned live processor or a pending reservation or an unintended change in signal
- **AND** a fresh eligible request can be prepared and adopted against the confirmed revision

### Requirement: Apply a superseding removal in an ordinary Score session

The ordinary managed Score session SHALL isolate a removal of the first waiting processor from the subsequent pending move and locally unavailable insertion.

#### Scenario: Cut or remove the first mover

- **WHEN** two distinct enabled processors move from Pre in sequence immediately before one locally unavailable effect pasted at the end of a nonempty Post chain on the same strip and the first mover is removed
- **THEN** only the removal can take effect and the other move remains pending until the removal is confirmed and the insertion explicitly resolved

#### Scenario: Resolve the unavailable append

- **WHEN** the composer removes the original unavailable processor or explicitly corrects its definition code in a single edit on the same branch
- **THEN** removal needs only the final image while correction places the corrected processor before applying the remaining move
- **AND** no intermediate image reinstates the removed processor

#### Scenario: The sequence is interrupted

- **WHEN** the receipt, owner, pass or topology barrier fails to confirm the removal
- **THEN** the unconfirmed sequence cannot authorize further dependent changes

### Requirement: Adopt a newly bound manual Mixer gain

An eligible Score host SHALL initialize each recognized manual stereo gain on Master Post with its authored scalar during adoption and SHALL reconcile a committed value change only for the exact confirmed processor and binding.

#### Scenario: Apply and undo a manual value change

- **WHEN** a confirmed gain receives a new committed scalar followed by the earlier value through Undo
- **THEN** the same processor applies both values in order to the stereo output without restarting playback

#### Scenario: Refuse an unrelated binding

- **WHEN** a retained write addresses a different entry, definition, widget or parameter
- **THEN** the host does not apply the write to the sounding processor or claim the proposed owner was adopted

#### Scenario: Control two same-name gains

- **WHEN** the composer installs independent copies and changes one gain
- **THEN** only its own confirmed binding receives the new value, even across bypass, re-enable and Undo
- **AND** an outstanding preview on a sibling is restored in the same adoption if displaced by the edit

#### Scenario: Refuse stale ownership

- **WHEN** a removed or superseded control handle attempts to write
- **THEN** it cannot change the sibling or a new occupant of the released position

### Requirement: Replay the exact confirmed superseding Mixer removal

An ordinary managed Score session SHALL reconcile a settled superseding removal through its immediately adjacent Undo and Redo without admitting either blocked move or the unavailable Post insertion.

#### Scenario: Restore and retire the removed processor

- **WHEN** the composer undoes the settled removal and then redoes it after confirmation
- **THEN** the first processor returns to its original Pre placement on Undo and leaves on Redo
- **AND** the second remains at its original Pre position until the unavailable insertion is resolved
- **AND** after confirmed Redo a qualifying correction is heard before the remaining move

#### Scenario: Interrupt a waiting history step

- **WHEN** the expected publication, history branch, owner, session or settled delivery no longer matches
- **THEN** the project history remains usable but an unconfirmed view cannot authorize another partial audio change

### Requirement: Scope a live preview to an installed gain

The Score host SHALL accept a transient numeric gain only for the current confirmed enabled processor and binding. The engine SHALL prevent earlier queued previews from superseding a later adopted value for the same port.

#### Scenario: Cancel a preview

- **WHEN** a valid preview is followed by restoration on the same current owner
- **THEN** the original value resumes without restarting playback or committing an edit

#### Scenario: Commit during rapid adjustment

- **WHEN** a value supersedes queued previews and a further revision is adopted
- **THEN** no older preview can overwrite the committed value
- **AND** other independent control writes continue to apply

#### Scenario: Roll back or bypass while cancelling

- **WHEN** a queued cancellation competes with an adoption that fails
- **THEN** the earlier confirmed owner can still receive the restoration
- **AND** resuming from bypass stages the authored value even if bypass fenced a cancellation

#### Scenario: Open a gate while the preview queue drains

- **WHEN** a retained gain has queued previews and the host publishes a different routing change
- **THEN** the first adopted block uses the authored value even when the queued cancellation has yet to execute

#### Scenario: Connect to an earlier engine

- **WHEN** the peer lacks ordered preview delivery
- **THEN** committed gain installation remains available without granting a preview handle

#### Scenario: Reject a previous handle

- **WHEN** a writer retains a handle after replacement, bypass, removal or a new pass
- **THEN** the host refuses the write without targeting a successor processor

### Requirement: Stage numeric Mixer controls atomically

The host SHALL validate a bounded batch of distinct numeric ports before preparing a Mixer revision. Every write MUST use the same preparation fence and be acknowledged before publication.

#### Scenario: Prepare multiple ports

- **WHEN** two eligible port values are supplied for the same revision
- **THEN** both are prepared before the single publication and the existing first-port encoding is preserved

#### Scenario: Reject malformed requests before dispatch

- **WHEN** the list exceeds the native bound, contains a duplicate port or supplies an invalid target or value
- **THEN** the host refuses the batch before sending a preparation request

#### Scenario: Reject a later value

- **WHEN** a preceding write was accepted and the next value is refused or superseded
- **THEN** the earlier pending values cannot be published as a partial revision
- **AND** an uncertain outcome retires the pass without blindly retrying any write

### Requirement: Control the lanes of a single installed gain independently

An eligible ordinary Score host SHALL admit a qualified manual two-knob Master Post stereo gain as one processor with two independent ports. The processor SHALL preserve the left and right binding identities through publication, bypass and history.

#### Scenario: Install and change a lane

- **WHEN** the composer installs a gain with distinct left and right scalars and changes only one
- **THEN** the first audible image uses both authored values and subsequent changes affect only the matching lane

#### Scenario: Restore authority and sound

- **WHEN** the composer cancels a preview, undoes a committed change or resumes the processor after bypass
- **THEN** both lanes reflect their own current committed bindings without restarting the pass

#### Scenario: Reject an ambiguous control

- **WHEN** either binding is missing, ambiguous, unsupported or stale
- **THEN** the host refuses the unsafe operation without redirecting a write to another port

### Requirement: Move installed manual gains across a Send

In qualified ordinary Score playback the host SHALL retain each installed manual numeric gain and its one or two independent control bindings when moving it between Pre and Post on sources, Subchannels and Master or across a Send at either eligible tap. Playback SHALL follow the confirmed order without restarting.

#### Scenario: Change only execution order

- **WHEN** a gain moves from before a Send to after it with all values unchanged
- **THEN** the Send takes the input at its new position upon adoption, the main path still uses the gain and Master runs last
- **AND** Undo and Redo restore the appropriate order and keep the processor identity

#### Scenario: Protect the destination and bindings

- **WHEN** an unsupported move or stale control targets the processor
- **THEN** no unconfirmed placement or value can take effect
- **AND** a confirmed new handle can still adjust the correct gain

#### Scenario: Move a numeric bank member between roles

- **WHEN** an admitted ordinary stereo Score moves an inserted gain to a new Subchannel whose physical slot follows Master
- **THEN** the gain runs at the chosen tap before Master with the same token and control destinations
- **AND** missing or mismatched physical owners, Sends on Master and unsupported selector placements are rejected before publication

### Requirement: Read an inserted automated gain at the stock Score boundary

For a qualified prepared gain with a staged linear definition already installed on the stock Score seconds clock, the native Mixer SHALL use the current curve value on its first adopted processing block and advance with the same clock.

#### Scenario: Start a gain partway through a ramp

- **WHEN** the engine adopts the new processor while the ordinary Score is running
- **THEN** stereo output from that block onward follows the intended gain, with direct admission in the two native fixtures
- **AND** a competing manual write cannot change the automated value

#### Scenario: Cancel before publication

- **WHEN** a prepared processor is cancelled and its staged definition withdrawn before publication
- **THEN** the existing output remains active and the cancelled processor cannot become audible

### Requirement: Resume batch automation on the first processing block after reclamation

With one performer and a serialized publisher, the native automation store SHALL support first-block evaluation of an acknowledged batch after normal retirement reclamation resumes, including a binding generation change.

#### Scenario: A prepared control becomes resolvable under retirement pressure

- **GIVEN** retirement pressure has deferred a snapshot and an automation target could not resolve in the previous generation
- **WHEN** ordinary reclamation resumes, the store accepts a final batch and the processor binding generation advances
- **THEN** the next process call uses the new binding and the current elapsed-time value without a separate manual reclamation call

### Requirement: Couple staged Score automation to the inserted Mixer owner

The ordinary Score host SHALL allow an explicitly qualified automated gain insertion only with a fresh private channel, matching staged curve and confirmed processor placement. It SHALL keep the new automated owner separate from manual preview authority.

#### Scenario: Insert a gain into a qualified running Score

- **WHEN** the host accepts an eligible new automated gain on an otherwise unchanged empty-start processor graph
- **THEN** it reserves the logical channel and installs the curve before publishing that gain
- **AND** only a confirmed adoption establishes the new sounding owner

#### Scenario: Preparation cannot complete

- **WHEN** the staged insertion is definitively cancelled or refused before adoption
- **THEN** the host withdraws the staged definition and retains the previous sounding graph without recycling the logical alias
- **AND** if delivery or withdrawal is uncertain the host retires the session without blindly retrying a mutation

#### Scenario: Recover an unknown outcome from a graph snapshot

- **WHEN** the host attempts to establish adoption from a matching snapshot
- **THEN** the adoption must follow the last observed completed block, including startup
- **AND** reservations cannot substitute for installed owners, and only draining processors may account for excess cold ownership

### Requirement: Replace a confirmed inserted gain curve on the Score clock

The host SHALL accept a curve-only replacement for the same acknowledged inserted Score gain, parameter and pass through its existing private channel. It SHALL preserve placement and the processor instance and SHALL NOT grant manual authority or treat a generic routing update as a curve acknowledgement.

#### Scenario: Replace the sounding curve

- **WHEN** the qualified curve changes at a later project revision and its acknowledged preimage still matches
- **THEN** the host updates the existing private definition without recompiling or changing the graph
- **AND** the replacement follows elapsed Score time without retriggering the voice

#### Scenario: A stale or refused update cannot change an owner

- **WHEN** the owner or playback epoch is stale or the engine definitively rejects the new curve
- **THEN** the previous confirmed curve remains authoritative
- **AND** ambiguous delivery or lost ownership stops further writes on the uncertain session

### Requirement: Preserve independent Mixer switches and levels across inserted gain curve edits

During ordinary Score playback the host SHALL allow a qualified curve replacement on the same confirmed inserted gain after a separately controlled mute or compiled level change. The update SHALL preserve the current graph, switch owners, processor lifetime and independently controlled values. This SHALL NOT relax the initial paste or authorize a manual writer.

#### Scenario: Edit under mute and reopen

- **WHEN** a composer mutes a source, edits the confirmed gain curve, then unmutes it
- **THEN** curve replacement leaves the source muted until the explicit reopening
- **AND** the restored audio follows the acknowledged curve on the original clock at the current fader level

#### Scenario: A rejected update cannot release a switch

- **WHEN** an edit changes another routing dependency or the engine refuses the curve
- **THEN** the host retains the prior confirmed writer and switches
- **AND** a later switch cannot claim a rejected curve as sounding

### Requirement: Qualify paired gain control mode publication

Before enabling live manual release through paired gain and mode definitions, the implementation SHALL demonstrate atomic publication on a held ordinary Score processor with measured stereo output. It SHALL preserve the existing automation after a rejected batch.

#### Scenario: Release a running curve then restore it

- **WHEN** a qualified paired publication switches an installed automated gain to a fixed amount and then back
- **THEN** both channels enter the same ten-millisecond transition from the preceding sounding value
- **AND** automation resumes on one common block at elapsed Score time without restarting the voice

#### Scenario: A bad control pair is rejected

- **WHEN** a batch targets one valid definition and one missing definition
- **THEN** the prior sounding processor and both current controls remain intact

### Requirement: Own the paired gain and mode of an automated Score insertion

The host SHALL stage the private gain and its mode together for a qualified automated ordinary Score insertion, verify both reservations before later edits, and retain exclusive control until the installation is definitively refused or removal is confirmed.

#### Scenario: Admit and update an automated pair

- **WHEN** the host installs the processor on a running ordinary Score
- **THEN** it first creates both definitions together with automatic mode enabled
- **AND** a curve edit preserves the same mode, clock, owner and logical port identities

#### Scenario: Retire or lose a pair

- **WHEN** installation is definitively refused or a confirmed processor is removed
- **THEN** the host withdraws both definitions before permitting reuse
- **AND** missing reservations, partial withdrawal or uncertain delivery prevent further writes on that session

### Requirement: Deliver paired automatic and fixed values on one confirmed Score insert

The serial host SHALL confirm the current inserted gain, ordinary Score pass and mode projection before delivering amount and mode in one private update. Only acknowledgement SHALL advance the sounding mode.

#### Scenario: Release and restore during sustained playback

- **WHEN** a confirmed inserted gain loses its automation assignment and Undo restores it
- **THEN** both channels ramp to the fixed amount over ten milliseconds on release
- **AND** both resume the original curve on a common elapsed Score block, without replacing the processor

#### Scenario: Superseded mode or regressed clock

- **WHEN** a newer revision already matches the confirmed mode and line
- **THEN** it fences the older request without sending an unnecessary update
- **AND** a clock earlier than the confirmed Mixer installation cannot authorize a later change

#### Scenario: Refusal or uncertainty during mode delivery

- **WHEN** the owner is stale or a mode change is refused
- **THEN** the prior private writer remains authoritative
- **AND** an uncertain outcome stops further delivery without retrying or granting generic manual access

### Requirement: Deliver a committed fixed amount on a released private Score gain

The ordinary Score host SHALL accept only a proven fixed-to-fixed change for the confirmed released gain with the same binding, retained line, placement and active pass. Publication SHALL preserve mode and processor identity without authorizing a general preview.

#### Scenario: A fixed change precedes reassignment

- **WHEN** a committed amount edit, Undo and Redo target the confirmed released gain
- **THEN** only the amount definition changes with a ten millisecond ramp on the same processor
- **AND** restoring automation resumes the retained line at elapsed Score time

#### Scenario: An amount update is stale or refused

- **WHEN** the requested owner, mode or line is stale or the engine refuses a change
- **THEN** a different control cannot inherit it and a definitive refusal preserves the previous amount
- **AND** loss of acknowledgement retires uncertain authority

### Requirement: Isolate provisional writes on a released Score gain

The host SHALL keep provisional values of a released inserted Score gain separate from its committed amount and automation, with authority limited to the confirmed processor and current playback pass.

#### Scenario: Commit or cancel the current drag

- **WHEN** a composer previews several values on the same released gain
- **THEN** committing the last value does not briefly restore the old amount
- **AND** cancelling restores the confirmed sound without a history edit

#### Scenario: A control becomes stale

- **WHEN** a preview is refused or loses its owner during a transition
- **THEN** a failed restoration retires uncertain control authority
- **AND** stale values cannot reach a restored line or replacement processor

### Requirement: Follow an authored STEP line on an inserted ordinary Score gain

The host SHALL preserve the shape and elapsed Score time of a qualifying inserted stereo gain with STEP automation, strictly ordered points and inactive numeric resolution.

#### Scenario: Adopt between two step points

- **WHEN** the gain enters the ordinary Score between two authored points
- **THEN** it uses the preceding level until the first evaluation at or beyond the next point
- **AND** subsequent edits and Undo retain the same curve kind and playback clock

#### Scenario: Return from a manual preview

- **WHEN** a released stepped gain returns to automation after a manual preview
- **THEN** the elapsed step takes ownership and an earlier preview cannot overwrite it
- **AND** an unsupported curve or positive resolution cannot borrow that writer

### Requirement: Preserve exact decimal resolution on eligible inserted Score gains

The host SHALL apply a qualifying positive decimal resolution to the inserted automated gain with the original Score time and interpolation semantics. Manual values and mode switches SHALL remain independent of this resolution.

#### Scenario: A decimal line crosses a playback cut

- **WHEN** an eligible gain is pasted on the running ordinary Score
- **THEN** its initial value, outgoing segment and later rising and falling values match the fresh projected writer
- **AND** a resolution or projection that cannot guarantee the supported range is refused before adoption

#### Scenario: Hear the manual value then restore the line

- **WHEN** the composer removes automation, previews a manual amount and returns to the line
- **THEN** the manual amount retains its precision and the restored automation uses the original exact decimal resolution at elapsed Score time
- **AND** a stale writer cannot replace the restored line

### Requirement: Preserve the original Score offset when inserting an automated effect

When an eligible automated gain joins ordinary playback after a nonzero Score start, the host SHALL evaluate it on the same Score pass as the sounding voice.

#### Scenario: An insertion follows a cut inside the authored slope

- **WHEN** a composer starts partway through a segment and later pastes a compatible automated gain
- **THEN** the gain follows the authored time at adoption through the next point on both channels
- **AND** restoring the line after manual control resumes the elapsed curve
- **AND** a changed start or foreign pass cannot silently retarget that writer

### Requirement: Stage an inserted gain with the shared launcher clock

The host SHALL allow an eligible inserted automated Master Post gain only on its matching shared routing companion, with fresh private controls evaluated on project beats. Generic shared automation creation SHALL remain unavailable.

#### Scenario: The launcher clock and elapsed time differ

- **WHEN** the project beat begins moving after the launcher has been parked and a compatible gain joins the sounding graph
- **THEN** the voice continues in the same performance and both channels follow the shared project beat
- **AND** confirmed removal retires the pair and restores the original path

#### Scenario: Installation loses its authority

- **WHEN** a shared proposal targets another session, lacks support, is superseded or receives uncertain delivery
- **THEN** the host does not grant control ownership without confirming adoption
- **AND** it avoids withdrawing another writer or replaying an uncertain publication

### Requirement: Preserve shared gain through Stop All Clips

An installed automated Master Post gain SHALL keep following the shared project beat while Stop All Clips leaves the Score running.

#### Scenario: Relaunch a Clip at a later grid crossing

- **WHEN** the Score continues after Stop All Clips and a Clip launches at a quantized crossing
- **THEN** the same running session and gain owner remain active
- **AND** the resumed Clip is processed at the current project beat without a gain restart

### Requirement: Follow the shared Score on repeated saved ranges

An installed automated Master Post gain in the shared launcher SHALL evaluate the wrapped project beat while an independent Clip keeps its own phase.

#### Scenario: The Score repeats under a held Clip

- **WHEN** the shared Score reaches the end of its initial saved range twice with an inserted gain
- **THEN** both channels reflect the repeated project beat without restarting the Clip
- **AND** the same running transport can retire and restore the gain through Undo and Redo

### Requirement: Reposition an inserted gain with a shared Score seek

An installed shared gain SHALL use the destination project beat on the first block of a successful Score seek without rewinding a sounding Clip.

#### Scenario: Seek in both directions

- **WHEN** the participating Score seeks forward and then backward while a Clip is held
- **THEN** both output channels track the new project position from each confirmed crossing
- **AND** the same active Clip advances in its own phase under the same gain owner

### Requirement: Publish native Mixer string and numeric controls together

The native Mixer SHALL stage a retained processor's scoped selector and gain on a common preparation fence. The running processor SHALL observe both updated values at the same adoption boundary.

#### Scenario: Change between names of equal length

- **WHEN** an existing processor compares the selector by content and receives a different equal-length name and gain together
- **THEN** the old pair remains audible before publication and the first adopted block reflects the new pair

#### Scenario: Cancel or reject an old request

- **WHEN** a staged revision is cancelled or a stale control targets the previous revision
- **THEN** neither value from that request replaces the confirmed pair

### Requirement: Apply a controlled selector and gain to one live Score insert

On an eligible ordinary ordered stereo Score pass, the host SHALL preserve separate binding and value identities for one Master Pre gain and file selector comparison. The live comparison SHALL use only validated labels and SHALL NOT open, resolve or authorize the named files.

#### Scenario: A label changes without a numeric change

- **WHEN** an eligible user edit changes only the selector to a different supported value with the same length
- **THEN** the control change reaches the correct running owner even when its numeric value and position are unchanged

#### Scenario: Stage the gain together with the selector

- **WHEN** an eligible edit, Undo or Redo changes both controls
- **THEN** the host validates the complete update and stages the values on one request before publishing
- **AND** either the whole revision is confirmed or the host follows its rejection and uncertain delivery rules without blind retry

#### Scenario: Refuse an unsupported binding

- **WHEN** a replacement widget, invalid label or ineligible program cannot be matched to the running owner
- **THEN** the edit cannot reach the old installation and the previous audio is preserved

#### Scenario: Reopen a comparison with a compiled selector

- **WHEN** an ordinary pass compiles the qualified comparison from a saved project
- **THEN** the validated label is a quoted Csound literal
- **AND** the desktop defers later selector edits to the next Play without leaking an independent gain change to the old program
- **AND** attaching a string channel to an existing ordinary effect likewise prevents an old control writer from taking half of the edit

### Requirement: Keep live selector copies independent across placement changes

An eligible running stereo Score SHALL keep the gain and selector of each of two supported processor instances bound to that instance across duplicate, move, edit and history operations.

#### Scenario: Change the earlier of two copies

- **WHEN** the user changes the earlier processor and then moves it after the other processor
- **THEN** the later output initially stays unchanged and the move exposes the edited value
- **AND** Undo and Redo preserve both processors' bindings and the held note

#### Scenario: Reject a bad destination before publication

- **WHEN** a combined numeric and selector update names a stale, duplicate, inactive or unsupported destination, exceeds the control budget, or fails during staging
- **THEN** the host does not publish a partial revision and follows the cancellation and uncertain delivery rules

#### Scenario: A legacy Master Send follows a selector

- **WHEN** project history restores an unsupported Send on either Master chain while a selector remains installed
- **THEN** the user can mute the confirmed graph but cannot reopen it using the incompatible placement as evidence
- **AND** a disabled Send is subject to the same check

### Requirement: Reconcile an unknown selector publication through the owning session

The serial Mixer host SHALL confirm a selector and gain update after an unknown publication outcome only from an exact matching applied routing snapshot, without repeating a mutation.

#### Scenario: Observe a matching adoption

- **WHEN** the session observes an exact adoption of the prepared selector and gain after publication returns an unknown outcome
- **THEN** the new controls belong to the acknowledged revision and stale handles cannot write to it
- **AND** neither the control writes nor the publication are repeated

#### Scenario: Reject conflicting evidence

- **WHEN** an unknown publication is followed by a conflicting snapshot
- **THEN** the session cannot report confirmation or grant the proposed controls authority

### Requirement: Bind a horizontal slider alongside an inert selector

The host SHALL accept the qualified manual horizontal slider as the gain of the live selector comparison only when its authored value, range, resolution, parameter and two widget identities are valid. A positive widget resolution sets the required step. A nonpositive widget resolution retains continuous control within the authored range. The automation parameter resolution is independent.

#### Scenario: Commit a stepped control and selector

- **WHEN** an eligible slider value and label change together on a confirmed installation
- **THEN** the pair is staged on the same revision and the gain follows the existing ramp

#### Scenario: Refuse a stale or off-grid write

- **WHEN** a request uses a replaced widget, stale handle or a value outside the authored grid
- **THEN** it cannot change the confirmed controls or enter a pending publication

### Requirement: Qualify a privately staged Mixer sample reader

The native qualification SHALL distinguish sample content and retirement in the captured output of a running stereo Mixer before claiming support for a live file reader.

#### Scenario: Install different test recordings in succession

- **WHEN** a test-owned mono recording is used in a live Master Pre processor, that processor is removed, and a different recording is installed
- **THEN** captured left audio identifies each intended recording and returns to dry after retirement
- **AND** the right lane retains its original signal
- **AND** the test owns and removes its files without using project media or opening a physical device

### Requirement: Capture a grant-bound Mixer sample

The host SHALL require an explicit audio grant to capture one bounded mono WAV at the requested rate and SHALL preserve the authorized bytes separately from the original path.

#### Scenario: Revalidate an authorized capture

- **WHEN** a prepared sample is checked for subsequent use
- **THEN** authorization, cancellation, source identity, reference resolution and contents are checked again
- **AND** a failed check cannot silently substitute another recording

#### Scenario: Correct a failed choice

- **WHEN** a missing or unsupported selection is replaced with an eligible one under an active grant
- **THEN** a new capture can succeed independently without running project code or changing playback

### Requirement: Identify an authorized-host-only Mixer sample request

The portable Mixer SHALL keep the closed Master Pre sample operation distinct from live definitions which require no file access.

#### Scenario: Request a sample using the static effect program

- **WHEN** an eligible sample effect is added to an initially empty live rack
- **THEN** the request identifies the authored reference, processor, selector incarnation and clock
- **AND** the ordinary live definition path cannot turn the reference into executable Csound or authorize a read

#### Scenario: Change an owner or program

- **WHEN** the selector is recreated or the requested program no longer meets the qualified layout
- **THEN** the edited proposal cannot inherit a prior reader by matching a filename or serialized widget ID

### Requirement: Publish a private live Mixer recording

The host SHALL only install the qualified sample reader for a matching authorized capture and current routing proposal. It SHALL send a generated private recording name as a bound value and keep the authored reference out of the running program.

#### Scenario: Install a private sample

- **WHEN** a current eligible routing proposal has a verified capture and available staging capacity
- **THEN** the host stages bounded audio without unrelated source metadata, publishes the reader with routing and retains the private file until safe cleanup

#### Scenario: Correct a refused sample

- **WHEN** the captured source changed or the supplied authorization does not match the request
- **THEN** the host refuses the insertion without replacing the sounding rack
- **AND** a fresh eligible correction can be applied without restarting the performance

### Requirement: Apply an explicit shared Orchestra revision

The host SHALL admit only a matching shared Orchestra companion and use the current session, shared Score and Mixer identities when applying a qualified body change.

#### Scenario: A held note crosses an instrument update

- **WHEN** a supported source replacement is acknowledged during a held Clip
- **THEN** the original voice continues and eligible later attacks use the replacement
- **AND** the Mixer remains after the instrument voices in the same shared performance

#### Scenario: Declined or superseded request

- **WHEN** preparation is refused, belongs to another graph or is cancelled before publication
- **THEN** it is not recorded as the sounding body
- **AND** ambiguous results cannot trigger unverified retries

#### Scenario: Playback continues after adoption

- **WHEN** a later operation needs the sounding Orchestra version
- **THEN** it uses the confirmed revision including any observed initialization rollback

### Requirement: Adopt sparse shared voices independently

The host SHALL maintain independent confirmed source state for each admitted numeric shared target, preserving the existing launcher and Mixer revision guards.

#### Scenario: Independent changes

- **WHEN** one target is replaced and a different target is selected
- **THEN** the later attack on each target follows its own last confirmed body and releases already in progress continue

#### Scenario: Reject or roll back one target

- **WHEN** a candidate fails or the native engine reports a prior initialization failure
- **THEN** only the affected voice is reconciled and an uncorrelated reply cannot become a successful edit

### Requirement: Withdraw and restore a shared Orchestra assignment

The host SHALL retire or reactivate a matching shared assignment independently of its last confirmed instrument body and other admitted targets.

#### Scenario: Disable a sounding assignment

- **WHEN** an eligible owner withdrawal is confirmed
- **THEN** later attacks cannot claim the withdrawn owner while the previous note finishes and the other sources keep sounding

#### Scenario: Restore the original identity

- **WHEN** history restores the same owner and route
- **THEN** the reactivated target uses its last confirmed body for future notes without applying unpublished text

#### Scenario: Reject another owner

- **WHEN** a different assignment reuses the number or a stale request is received
- **THEN** the host refuses the transition without installing the unconfirmed source

### Requirement: Move a shared assignment into a reserved number

A qualified shared-number move SHALL preserve original owner and writer identity, pending drafts and old releases and either install the known source atomically or leave the confirmed state unchanged.

#### Scenario: Move and restore

- **WHEN** the admitted assignment is renumbered to its reserved, vacant and compatible target and subsequently restored
- **THEN** only the current public target admits new attacks, the existing releases continue and the Mixer remains after all voices

#### Scenario: Unproven transition

- **WHEN** a destination is occupied or unreserved, or an old event would silently change ownership
- **THEN** the operation cannot be reported as an applied move

### Requirement: Bind saved Subchannel level to the shared clock

An eligible saved Subchannel level SHALL follow the shared transport before the first audible block alongside both Send curves. Unsupported combinations SHALL fail admission without exposing an unintended manual value.

#### Scenario: Start and reposition

- **WHEN** a qualified project starts or changes position
- **THEN** the compiled level and both independently owned Sends use the current project beat

#### Scenario: Clock while parked

- **WHEN** managed input sounds before the first launch or after the shared transport parks
- **THEN** an explicitly negotiated lane follows the same Mixer beat as the Sends, while an unmarked candidate retains its existing Score-only behavior

#### Scenario: Competing update

- **WHEN** a refresh has a conflicting binding or attempts an unqualified write
- **THEN** the prior assignment remains protected or startup is refused before playback

### Requirement: Native media selection under an authorized folder

The host SHALL accept an explicitly selected recording through an equivalent Windows spelling of its approved folder while enforcing the current canonical grant and retaining the stricter resolution of project-supplied text.

#### Scenario: Short and long directory names

- **WHEN** the picker and approved root use different native spellings of the same folder
- **THEN** selection can resolve the same recording for relinking without a broader grant
- **AND** unrelated roots and targets escaping the grant remain unavailable

### Requirement: Disabled-by-default bounded external score command execution

The host SHALL refuse `External` commands by default (`EXTERNAL_DISABLED`) without creating temporary files or spawning processes, and when explicitly allowed SHALL execute them in a bounded, cancellable shell with exclusive temporary files and guaranteed cleanup.

#### Scenario: Disabled by default

- **WHEN** `Options.external` is `false`
- **THEN** execution fails with `EXTERNAL_DISABLED` and creates no temporary files or child processes

#### Scenario: Input and output substitution

- **WHEN** an allowed command uses implicit or explicit `$infile` and optional `$outfile`
- **THEN** the host creates exclusive `0o600` temporary files, writes the input text, backdates `$outfile` to detect untouched empty output, enforces the 1 MiB output limit, and deletes the temporary files on exit, error, cancellation, or timeout

#### Scenario: Timeout or cancellation

- **WHEN** a running command exceeds its timeout or the cancellation flag is set
- **THEN** the host terminates the child process group/tree, cleans up temporary files, and returns an error

### Requirement: Clojure libraries by permission

The host SHALL load a project's listed Clojure libraries only when Clojure is available and the user allowed that exact list.

#### Scenario: Allowed list

- **WHEN** the user allowed the list and a Clojure script runs
- **THEN** the libraries load once in the session before the script

#### Scenario: Not allowed

- **WHEN** the list was not allowed
- **THEN** the script fails with the reason and nothing is downloaded or started

#### Scenario: Library not found

- **WHEN** a library cannot be downloaded
- **THEN** the script fails with that library's name

### Requirement: Windows managed recording cleanup

The host SHALL remove only the pinned recording during private Windows engine cleanup and respect sharing restrictions.

#### Scenario: Stale recording name

- **WHEN** a different file occupies a registered recording path at cleanup
- **THEN** the replacement survives

#### Scenario: Reader prevents removal

- **WHEN** a reader denies delete sharing
- **THEN** cleanup leaves the recording intact and a subsequent verified removal can succeed after the reader closes

### Requirement: Installed opcode listing

Blue Engine SHALL list the opcode names, argument types and deprecated flags of the selected Csound library on request, without starting a performance or opening a device. The host SHALL request the listing only from an engine that reports the capability and SHALL limit its time and size.

#### Scenario: Supported engine

- **WHEN** the host requests the opcodes of an available Csound library
- **THEN** it receives the names and argument types that the library reports

#### Scenario: Ordinary probe

- **WHEN** the probe runs without the opcode option
- **THEN** its report contains no opcode list

#### Scenario: Older engine

- **WHEN** the engine does not report the opcode listing capability
- **THEN** the host reports the listing as unavailable and does not pass the option

#### Scenario: Unusable report

- **WHEN** the listing times out, exceeds the size limit or is malformed
- **THEN** the host rejects the whole listing and ends the engine process

### Requirement: Read-only project bindings in consoles

An authorized JavaScript, Python or Clojure console SHALL provide `blueData`, `blueProject` and `blueProjectDir` as a copy of the committed project data that Electron exposes.

#### Scenario: Read a property

- **WHEN** a user evaluates an expression that reads the project title
- **THEN** the console returns the committed title

#### Scenario: Change the copy

- **WHEN** a script changes a field of `blueData`
- **THEN** the project, its history and later evaluations are unchanged

#### Scenario: Project text that resembles code

- **WHEN** project text contains quotes, delimiters or a script expression
- **THEN** it arrives as text and nothing in it is evaluated

### Requirement: Wake a cancelled offline render

The desktop SHALL notify a waiting offline render worker when its job accepts cancellation without requiring the next periodic process poll. Cancellation SHALL preserve destination ownership and isolate subsequent jobs.

#### Scenario: Cancellation races the worker wait

- **WHEN** a job accepts cancellation just before or during its worker's process wait
- **THEN** the notification releases that wait and the worker retires its child and cleans staging before reuse
- **AND** the cancelled job does not publish or signal a later job

#### Scenario: Publication already owns the output

- **WHEN** the worker claims publication before a cancellation request
- **THEN** the request is declined and cannot interrupt publication

#### Scenario: Unix offline child writes to an idle progress stream

- **WHEN** new progress arrives while the Unix offline reader waits
- **THEN** the reader can receive the report without waiting for a periodic poll
- **AND** cancellation can release the reader even if a writer remains open
