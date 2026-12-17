# Feature Specification: Shared Machine playback and ScoreObject audition

**Feature Branch**: `codex/134-shared-machine-playback`

**Created**: 2026-12-16

**Status**: Draft

**Input**: “Spec 134 for shared Machine playback and object audition based on your proposal.”

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Hear a selection without cycling Power (Priority: P1)

As a composer I want to hear a phrase in isolation while the mixer and my live performance keep running. I need to trust that a failed preview will leave the music alone.

**Why this priority**: This removes a transport interruption even in projects without Machines.

**Independent Test**: Hold a keyboard note over a delay, queue a Clip and audition two Piano Rolls four beats apart on a muted layer while the Score plays.

**Acceptance Scenarios**

1. **Given** running or paused Score and Clips, **When** the selection is ready, **Then** the old sequenced notes enter release, queued launches and returns disappear, the two attacks stay four beats apart and the keyboard and delay continue.
2. **Given** an idle powered project, **When** I audition twice, **Then** each selection plays once and a replacement takes over only when ready. On completion the project stays powered and stopped.
3. **Given** a working performance, **When** media is missing or a slow request loses to a newer request, **Then** no partial preview starts. A failure identifies its source and the superseded request stays silent.
4. **Given** a preview and a later Score edit, **When** I stop or let it finish and press Play, **Then** I hear the latest valid Score from the project anchor. Previous Clips stay stopped.

### User Story 2 - Play a note-generating Machine (Priority: P1)

As a composer I can put a Score Machine on a layer or Track, play it alongside other objects, and audition it without starting a second performance.

**Why this priority**: Existing note generators should work regardless of whether I press Power or Play first.

**Independent Test**: Compare a Score Machine with its ordinary render on a layer and an assigned Track. Repeat with a scripted source, a disabled broken instrument and an unavailable active generator.

**Acceptance Scenarios**

1. **Given** the same supported project, **When** I use either startup order, **Then** Score, live input and audition are available and the notes have the expected timing, processing and destinations.
2. **Given** a playing Score, **When** I add, move or remove a Machine ahead of the playhead, **Then** future attacks follow the accepted edit exactly once. A failed revision leaves the previous music intact.
3. **Given** an unavailable required generator, **When** I request playback, **Then** Blue identifies the Machine and the missing capability. An unused generator or private instrument cannot prevent playback.

### User Story 3 - Hear each Machine's own sound (Priority: P1)

As a sound designer I want Audio and Both Machines to keep their embedded instruments, routing and evolving controls when I repeat them or use linked Instances.

**Why this priority**: Replacing the embedded sound or sharing the wrong envelope changes the composition.

**Independent Test**: Overlap two Instances on different Tracks, offset their starts and compare playback and selection audition with an ordinary render. Use two self notes and one ordinary note in Both mode.

**Acceptance Scenarios**

1. **Given** an Audio Machine, **When** I play or audition it, **Then** one automatic note follows the object's window and local controls even with an invalid inactive generator.
2. **Given** a Both Machine, **When** the passage plays, **Then** the self notes follow one local curve per occurrence, the ordinary note follows its placement, and no extra note sounds. Empty output stays silent.
3. **Given** overlapping and repeated placements, **When** I seek into the second or cross a loop, **Then** each retains its own phase, routing and release. A bad embedded sound in a proposed replacement leaves the current one playing.

### User Story 4 - Change sound during a performance (Priority: P1)

As a performer I want to adjust controls immediately, experiment with code safely and tell which sound is active.

**Why this priority**: Live editing must be predictable during sustained sounds and recoverable when preparation fails.

**Independent Test**: Sustain a Machine, change a control and a preset, type a change to its instrument, apply it, play another note, then undo and redo.

**Acceptance Scenarios**

1. **Given** voices sharing an authored control and an unrelated Machine, **When** I recall a preset, **Then** matching live controls change together without another attack. Unrelated voices and the local curve position are unchanged.
2. **Given** a sustained sound, **When** I type and then choose Apply to Audio, **Then** typing alone leaves audio unchanged. After success new attacks use the new sound while the sustained voice completes with its original definition.
3. **Given** broken code or a dependency requiring restart, **When** I apply it, **Then** Blue identifies the cause, keeps the working version audible and lets me correct and retry. Undo and redo distinguish pending source from applied sound.

### User Story 5 - Perform Machines from Blue Live and Clips (Priority: P2)

As a performer I can trigger Machines from Blue Live and launch them from Clips alongside the Score.

**Why this priority**: These surfaces have distinct timing and repetition rules and can be enabled after Score and audition have been verified.

**Independent Test**: Run each mode from Blue Live with Repeat and from a Clip as both a one-shot and a loop. Audition a selection while both are sounding.

**Acceptance Scenarios**

1. **Given** a Blue Live cell, **When** a trigger or Repeat tick is accepted, **Then** it produces one fresh performance with the intended destinations. A missed tick produces no late burst.
2. **Given** a synchronized Clip, **When** it launches, repeats, is edited or returns to Score, **Then** each accepted cycle uses its own local timing, follows the launched loop mode and respects Track ownership. A failed update keeps the valid cycle.
3. **Given** both sources, **When** I audition, **Then** Clip sequencing stops and independent Blue Live input and Repeat continue.

### Edge Cases

- Empty, duplicate, stale or out-of-project selections fail before takeover. Selecting a parent and child includes the child once. A valid silent phrase retains its duration.
- A selected object may be muted by its layer, nested in a scaled repeat, or preceded by silence. Unselected generators may have side effects. Preserve the original placement while evaluating only the selected material and required dependencies.
- If Stop wins during preparation, cancel the request and honor Stop for the current transport. Changing the selection alone never triggers another audition.
- A failed device close, exhausted voice resources, unavailable language, unsafe shared initialization or incompatible engine must leave a clear recovery action. Cancellation cannot resurrect audio after project replacement.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001** Blue MUST offer one-shot shared audition for existing shared-playable ScoreObjects and supported Machines, including mixed selections, from idle, playing, paused and auditioning states.
- **FR-002** Audition MUST use the earliest selected placement as its origin and preserve relative rests, nested timing and repeats, tempo changes, processors, Track assignments, local automation, selected render window and mixer tail. Clear layer mute and solo only for the isolated selection. Do not loop it or run unrelated generators.
- **FR-003** At one playback boundary after successful preparation, Blue MUST release prior Score, Clip and preview voices, cancel queued launches and returns and start the new timeline without reopening audio. No old sequenced attack may escape at the boundary.
- **FR-004** Blue MUST preserve independent MIDI, Blue Live, Repeat, Piano Roll input, always-on processing, mixer state and natural releases. Audition must never invoke global All Notes Off.
- **FR-005** Blue MUST identify the pending and sounding preview separately. Only the newest valid request may take over. Cancellation or failure before takeover must preserve the current performance unless a separate action explicitly stops it.
- **FR-006** Stop and completion MUST leave the transport stopped, preserve the project anchor, range, loop and selection and make the latest valid project Score available for the next Play. No automatic resume. Play during audition must prepare the project before replacing the preview.
- **FR-007** Supported projects MUST allow both Play first and Power first. Explicit Power and Always On persist after audition. Render on Play must release after the final use and tail. Power off, device change and project replacement cancel old work. A failed close blocks another audio session until release succeeds.
- **FR-008** Score mode MUST generate ordinary notes once per requested source evaluation from note text or any supported script with the usual execution permissions. Preserve source and outer processing, timing and Track rules. Ignore the disabled instrument and reject unresolved self notes.
- **FR-009** Audio mode MUST produce its single automatic private note per occurrence using the normal duration and range rules. Skip inactive generation and its local processors.
- **FR-010** Both mode MUST direct explicit self notes to the occurrence's embedded instrument and retain ordinary targets under normal placement rules. Preserve explicit processor retargeting and distinguish coincident numeric targets. Allocate no embedded sound when no self notes survive.
- **FR-011** Self notes within an occurrence MUST share its local controls. Repeats, linked Instances, overlapping placements and independent performance sources must retain distinct envelope phases and routes through range cropping, seek, loop and release.
- **FR-012** Add, edit, move, mode change and delete MUST reconcile future playback under existing Score rules for sounding notes. Never replay missed attacks. An active audition keeps its captured phrase while later edits prepare the project for Play.
- **FR-013** Live-capable control and preset changes MUST reach matching sounding voices without retriggering or rewinding automation. Edits to enabled automation curves MUST take effect at each voice’s current local position. Preserve existing automation precedence. A direct timeline Machine MUST show the local playback position and reflect automated values in performance mode. Generation-only values affect the next generation. Show which changes need regeneration, application or restart.
- **FR-014** In a running session, instrument source changes MUST require Apply to Audio. Publish successful changes only for future attacks and retain prior definitions through releases. Show pending, preparing, applied, failed and restart-required outcomes. A fresh session uses current authored content.
- **FR-015** Blue MUST prepare dependent notes, sounds, controls, curves, media and routing as a unit. Reject unsafe changes to shared resources before affecting audio. Identify the object, failing dependency and corrective action. Offer an exclusive render only by explicit choice when audio can safely be yielded.
- **FR-016** Blue MUST preserve authored edits through normal undo and redo, including linked identities, dirty state and audible reconciliation. Undo of unapplied typing stays pending where it differs from the active sound. Audition and applying already-authored content create no project edits.
- **FR-017** Blue Live MUST support all three modes with fresh evaluation per accepted trigger, existing Repeat timing, input release and no catch-up burst.
- **FR-018** Clips MUST support all three modes with existing launch quantization, one-shot or loop choice, cycle refresh, stop, scene and return rules. Failed preparation must not partially replace a scene or cycle.
- **FR-019** Blue MUST preserve saved projects, standalone objects and ordinary render results across the change, including inactive content and unavailable runtimes.
- **FR-020** When Play, Power or a cold object audition starts a session, Blue MUST install supported Machine-owned function tables once per canonical owner with surviving private attacks. Linked placements share that bank across Tracks. Independent Machines may use the same authored identifiers. Skip inactive or filtered owners and preserve authored widget values, XML and ordinary rendering.
- **FR-021** Each private attack MUST own its temporary tables through release. Allow bounded automatic allocation and direct, in-range initialization writes as defined in [generation](contracts/generation.md). Reject unproven operations before adoption. A private voice must never write to the startup bank, a project table or another voice's allocation.
- **FR-022** Reuse the installed bank for Score revisions, Clips, Blue Live, audition and compatible Apply operations. For a file selector that supplies a deferred GEN01 sample, a compatible file choice MUST take effect on future attacks and loop passes without Apply or an engine restart. Keep active voices on their original recording, preserve unrelated drafts and restore the accepted binding on undo and redo. Other changes to a bank or a missing bank require a fresh compatible startup. Reject the candidate with recovery guidance and keep the accepted sound. Report provable file offsets past the recording end before opening the device, naming the Machine and recording. Never silently adjust the sample offset.

### Existing Behavior & Data Compatibility

- **Reference Behavior**: Java Blue at `3ca3f405`, RealtimeRenderManager audition, Sound, ObjectBuilder and Instance load, save and generation. [Machine generation](../119-machine-consolidation/contracts/generation.md) defines consolidated modes. [Shared playback](../129-shared-score-clips-playback/spec.md) and [Project Audio](../133-share-bluelive-audio/spec.md) define transport and input behavior.
- **Compatibility Requirements**: Allow valid Audio and Both Machines in Blue Live cells, including imported Sound. Preserve current Machines, historical Sound and ObjectBuilder forms, defaults, references and inactive programs across project, disk, library and BlueShare entry points. Keep existing diagnostic and safe-save rules. Reject malformed content without partial changes. Missing execution support permits editing and saving valid content.
- **Migration Boundaries**: No new saved fields, settings, migrations or changes to canonical output. Existing class-local conversions and project reference handling remain in force.
- **Intentional Divergences**: Java stops rendering before audition. Blue prepares first and keeps the live session running to protect an ongoing performance. The existing combined Machine remains a Blue extension.
- **State Ownership**: BlueData owns authored content in the project. Existing preferences own lifetime. The active performance owns temporary selections, audible versions, controls and releases. Editor focus and selection remain local.
- **Undo/Redo Impact**: Each durable action uses one named history entry. Undo and redo restore authored values and references, reconcile eligible changes and keep source application explicit. Temporary playback state never enters history.

### Key Entities

- **Audition** — a one-shot selection with original timing, an owner, a request order and a saved project return position.
- **Machine occurrence** — one placed or triggered use, with its own time origin, duration, route and related notes.
- **Audible version** — the last accepted sound and dependencies for future attacks. Older versions may still serve releasing voices.
- **Performance source** — Score, Clip, audition or independent live input, determining which notes a transport action releases.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001** In all four starting states in FR-001, a musician can play the two-Piano-Roll example once, hear exactly four beats between attacks, keep one session and hear uninterrupted held input and delay. Zero old queued attacks occur after takeover.
- **SC-002** For both startup orders and both lifetime preferences, Stop and natural completion return to the original anchor, with zero unwanted restarts, selection changes, dirty-state changes or history entries. The next Play uses the latest valid edits.
- **SC-003** All deterministic examples across three modes, two placement kinds and overlapping Instances match ordinary rendering in attack count, destination, musical onset, control phase and release within one audio processing block. Each active source runs once per requested evaluation and inactive sources run zero times.
- **SC-004** In the edit sequence in Stories 2–4 there are zero duplicate attacks, unrelated control changes or premature voice cuts. A performer can identify the audible version, correct a rejected change and retry without toggling Power.
- **SC-005** Every failure and cancellation case above produces zero unintended takeovers or second device opens. After 100 successive preview replacements and final release, no preview resources remain held.
- **SC-006** Each of the three modes passes Blue Live trigger and Repeat, Clip one-shot, loop and scene return with exactly the expected attacks. An audition preserves every independent input while ending Clip sequencing.
- **SC-007** All current and historical compatibility examples round-trip with the same authored meaning and ordinary render results. Invalid examples retain their diagnostics and never partially replace a project.
- **SC-008** With two linked placements and an independent Machine using identical table names, exactly two banks are installed. Overlapping attacks have independent writable data and release it on retirement. The startup source remains available. A file-backed granular Machine produces finite, non-silent captured output on Play-first, Power-first and cold audition with a valid offset. An invalid offset gives the relevant source diagnostic.

## Assumptions

- “Stop current notes” applies to sequenced material. A global solo or panic policy, changes to Piano Roll gesture audition and new transport preferences are outside scope.
- An isolated selection follows its own tempo map. Full Score and Clip playback retain their existing tempo eligibility. Existing executable-source permissions, schedulable note forms, supported media and device limits apply. Arbitrary shared initialization, new generator languages and universal live replacement of unrelated object types are outside scope.
- The project anchor is the existing user-set playback start. A deliberate user change to it while previewing wins. The selection is captured on request. Later requests supersede earlier ones.
- The first deliverable is Story 1 with existing supported material. Score Machines follow, then private sounds and editing, then separate Blue Live and Clip acceptance.
