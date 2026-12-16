# Feature Specification: Runtime Score Scheduling

**Feature Branch**: `codex/clip-launcher`

**Created**: 2026-12-02

**Status**: Blue-owned implementation on stock Csound, 2026-12-03.

**Input**: Item 1 of the Clips roadmap. Build a shared musical clock, scheduled Score playback and source-scoped voice control. Give composers immediate value through supported edits during Score playback and give a future Track-based launcher a verified scheduling foundation.

## Closure

Blue Engine schedules the Score and tracks individual voices using the public Csound 7 plugin SDK. The original Score-only test profile uses stock double-precision Csound 7.0.0 on macOS arm64, stereo 48 kHz, 64-frame blocks and null DAC output. Desktop playback checks [shared engine readiness](../129-shared-score-clips-playback/contracts/engine.md) before falling back to standard Score playback. Blue Live MIDI, cell triggers and Repeat use their existing dedicated Csound performance. [Voice host](contracts/blue-score-voice-host.md) · [Qualification](quickstart.md#blue-owned-host-on-stock-csound)

The 97-task prototype was snapshotted at `044e21404`. The Blue-owned implementation supersedes its external Csound extension and the host API proposal in the original Runtime Score research. Its generated instrumentation is confined to private copies of explicitly eligible instruments. [Follow-up tasks](tasks.md#blue-owned-voice-host)

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Play the Score on a reliable musical clock (Priority: P1)

As a composer, I can play a supported Score from a selected position, pause, seek, or repeat a range while notes and automation follow the same project time.

**Why this priority**: Reliable Score playback establishes the clock a future launcher will use and provides a reference for audible edits.

**Independent Test**: Play a fixture with a tempo change and a meter change, start at a nonzero position, and loop a selected range. Compare the rendered or observed onsets and automation positions with the same fixture's established Score timing.

**Acceptance Scenarios**:

1. **Given** eligible material, **when** Play begins from a selected position, **then** events start at the expected project times and automation follows that position. The event source and destination instrument retain their musical meaning.
2. **Given** a finite Score note that extends past a half-open loop, **when** playback wraps, **then** the outgoing pass releases its sounding notes before the incoming pass plays its first onset. Release tails may ring across the boundary. Onsets at the loop start play once per pass, the loop end is exclusive, and repeated wraps keep their timing.
3. **Given** an eligible transport, **when** the composer pauses, seeks, resumes, or stops, **then** the position and audible state follow the announced transition, obsolete scheduled starts cannot fire, and unrelated live inputs stay outside Score voice control.
4. **Given** an empty or finite non-looping Score, **when** playback reaches its effective end, **then** dispatch ends, any permitted tails drain for a bounded interval, and the project reports completion. A new Play begins with clean project-owned performance state.

### User Story 2 - Hear supported Score edits while playback continues (Priority: P1)

As a composer, I can edit eligible notes during playback and hear the adopted revision without an engine restart or interruption to unrelated voices.

**Why this priority**: Editing during playback is a standalone benefit and exercises the individual voice control needed for Clips.

**Independent Test**: Play three overlapping events that share the same authored instrument. Delete the middle event, undo and redo, and compare voice and document state with the untouched events.

**Acceptance Scenarios**:

1. **Given** three sounding voices with the same authored instrument, **when** the composer deletes one note or excludes just its source through event mute or solo, **then** only the affected voice is asked to release and its future starts are cancelled.
2. **Given** an edit to eligible notes or their timing, **when** the change becomes ready, **then** all affected scopes and timing are applied together. Undo and redo use the same reconciliation and preserve the existing history behavior.
3. **Given** the latest edit cannot be prepared, **when** playback continues, **then** the last complete audible revision remains active and the composer is told which edit has yet to take effect. A later successful edit only clears that state when it includes every outstanding change.
4. **Given** an older replacement is still releasing, **when** its finish arrives after a newer start, **then** the newer voice remains under its own lifecycle. Closing or replacing the project makes obsolete work ineligible.
5. **Given** a sustained note on a mixer-routed Track in Audio mode, **when** the composer mutes the Track and unmutes it before the note ends, **then** the Track output and sends fall silent while muted and the same activation becomes audible at its current envelope position. Notes due during the mute start on schedule.

### User Story 3 - Keep existing projects playable (Priority: P1)

As a composer, I can open and play older, non-Track, or complex projects even when their event semantics or installed audio runtime exceed initial Runtime Score capabilities.

**Why this priority**: This is shared infrastructure for an optional playback path. Existing Score and Blue Live workflows need to remain available.

**Independent Test**: Open a saved project with legacy Blue Live Sets and a Score form outside initial runtime eligibility. Use ordinary Score playback, offline rendering, and Blue Live Trigger, Repeat and Stop before and after attempting realtime Score playback.

**Acceptance Scenarios**:

1. **Given** an older or incomplete host capability or an unsupported Score form, **when** playback begins, **then** Blue uses the established whole-Score path and reports why live edit application is unavailable.
2. **Given** active Runtime Score playback, **when** an edit requires a rebuild or an unsupported execution form, **then** Blue keeps the last valid playback state, identifies the affected edit, and offers recovery through the existing stop/restart workflow.
3. **Given** a non-Track or mixed project with Blue Live content, **when** either playback workflow is used, **then** Runtime Score takes no ownership of Blue Live Sets, Trigger, Repeat, or Stop and creates no project migration.

### Edge Cases

- A note or seek shares a boundary with a transport action, publication, tempo change, or loop wrap. Equal-time ordering is deterministic.
- A note begins before the new cursor. Initially, supported event playback schedules future onsets. Previously supported file-offset behavior needs qualification before file-backed events enter the runtime path.
- Duration lengthens after initialization, the endpoint moves earlier because tempo changes, or undo arrives while the old instance is releasing. Live editing never claims a previously finished sound has resumed.
- Several edits fail or complete out of order, a queue fills, acknowledgment is lost, or the engine restarts while adoption is pending. Each transition has a defined recovery outcome.
- A note can use the last numeric field stock Csound accepts. An edit to that field must reach the instrument. A note wider than the stock limit, a revision over the 4 MiB capacity, or a peer without the required field-count capability follows the existing fallback or live-edit rejection path.
- Held and tied events, explicit turnoffs, authored initialization events, complex preprocessing, and duration or time sensitive instruments need explicit eligibility decisions before runtime playback.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: Use one authoritative project position and a monotonic audio clock for runtime Score event timing and automation. Preserve existing tempo precedence, tempo curves and supported beat, meter, seconds and sample-frame conversions.
- **FR-002**: Schedule admitted events deterministically at the documented engine timing resolution. Support Play, pause/resume, seek, looping, Stop and completion. At each Score loop wrap, request normal release of every still-sounding Score activation owned by the outgoing pass before dispatching the incoming pass. Initialize finite notes with their normal tempo-mapped duration. Let release envelopes, mixer effects and independent sources continue across the wrap. The transport must distinguish active playback, draining and stopped states and publish position, actual adoption timing and loop pass.
- **FR-003**: Preserve authored targets, supplied event fields, dependency order and established generation semantics for every admitted form. An eligible note may carry up to 32,767 finite numeric p-fields including `p1`–`p3`, the stock Csound 7 numeric realtime event limit. Deliver every supplied `p4` onward in order and at binary64 precision. The qualified oscillator may use any of these fields for amplitude or frequency. Runtime eligibility must be an explicit allowlist of tested event, dependency and host capabilities. Unproven forms remain eligible for established playback under the existing rules.
- **FR-004**: Associate each scheduled event and each activation with its source. Cancel future dispatch and release a selected activation without altering the authored instrument identity or affecting other activations, including when they share the instrument and when an earlier activation is still releasing.
- **FR-005**: Apply committed Score edits and undo/redo as complete revisions, with all affected scheduling, timing, automation and event eligibility changes adopted together. When one edit changes both the Score and mixer gates, adopt both at the same boundary. Existing project edits remain authoritative during compilation and after a runtime failure.
- **FR-006**: For eligible finite notes, additions use future onsets. Removing a note or filtering a source through event mute or solo releases the affected sounding activations and cancels the affected future starts. A moved onset returns to normal scheduling at the new position. A supported target or field change may start a replacement for the remaining duration, with audible reinitialization. Earlier endpoints may request early release. Later endpoints cannot extend an initialized voice beyond its original engine deadline.
- **FR-007**: Track preparation, acceptance, application and failure independently. Show which revision is audible and why a change is pending, unavailable or failed. Preserve the last valid audible revision during failures and include unresolved changes in the next successful revision.
- **FR-008**: Reject obsolete work after a project or engine generation change. Bound pending work, voice tracking and retained results. Recover from exhaustion and ambiguous application outcomes without partial publication or duplicate audible operations.
- **FR-009**: Use established Score playback when runtime capability or project eligibility is insufficient at Play. If an active runtime revision cannot safely accept an edit, retain that revision and diagnose the need to correct the edit or restart. Offline rendering, generated CSD output and legacy Blue Live continue under their existing contracts.
- **FR-010**: Own Score and other event sources distinctly so a later launcher can schedule and cancel its own source groups alongside the Score. Initial delivery proves that boundary through Score and isolation tests. The Clips panel, scene commands, per-track takeover and Return to Score belong to later specs.
- **FR-011**: New projects default mixer-routed Track headers to Audio mute and solo. Muting silences the channel output and all its sends through the existing live mixer gates. Gate-only edits bypass Score preparation while note scheduling, sounding voices and effect processing continue. Track headers use Event behavior when Event is selected, when a legacy project lacks the mode setting, or while the mixer is disabled. [Mixer mute and solo contract](../111-mixer-mute-solo/spec.md)

### Existing Behavior & Data Compatibility *(mandatory when applicable)*

- **Reference Behavior**: Existing Blue CSD playback and rendering are the compatibility baseline. Java Blue commit `3ca3f40579c48a023299a68130d8ab6b9e950974` provides reference behavior for tempo conversion, score generation and processor ordering. Legacy Blue Live stays under [Spec 065](../065-blue-live-parity/spec.md).
- **Compatibility Requirements**: Supported current and historical projects and standalone resources retain their existing load, save, import and render behavior. Runtime eligibility is an execution decision. It does not alter accepted data or the outcome of loading and saving it.
- **Migration Boundaries**: The runtime uses disposable session identities. No project, library, disk, or BlueShare XML format change or migration is part of this feature.
- **Intentional Divergences**: Runtime Score playback can adopt a supported edit mid-performance. Overlapping generic notes started before a seek are not reconstructed. A supported retrigger reruns instrument initialization, and release follows the instrument's supported tail behavior. A documented compatible path remains available for projects that depend on static-score timing or initialization.
- **State Ownership**: The existing project and history own authored data. The playback session owns applied revisions, pending events, transport and voice lifetimes. Status is derived from session state.
- **Undo/Redo Impact**: Existing durable edits use their current history actions. Applying them to runtime playback introduces no new durable action. Verify canonical restoration, identity and dirty state, followed by reconciliation of the restored revision.

### Key Entities

- **Score Revision** — the accepted project state represented in playback and its relationship to the latest committed edit.
- **Project Transport** — project position, tempo and meter, loop range/pass, playback state, and the mapping to elapsed audio time.
- **Scheduled Event and Voice Activation** — the authored occurrence and an individual sounding or releasing activation derived from it.
- **Playback Source and Capability** — ownership boundaries between events, and the conditions under which a project form can use Runtime Score.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: In eligible fixtures with tempo or meter changes, all admitted onsets occur within one documented scheduling quantum of their expected time. Across at least 100 loop passes, start and end counts are exact, each still-sounding crossing activation receives one wrap release, and timing error remains within the same bound.
- **SC-002**: In the three-overlapping-voices fixture, 100% of targeted releases leave the other two voices and unrelated live input unaffected. A replay after Stop starts with clean project-owned sound state.
- **SC-003**: Across the edit, undo/redo, failed preparation, lost acknowledgment and project replacement scenarios, no partial revision is represented as applied, no obsolete start reaches a replacement project, and each failure has an actionable status.
- **SC-004**: Every unsupported or partially supported case in the initial capability matrix has an eligibility explanation and an established playback outcome. Covered legacy projects preserve Score rendering, saved data and Blue Live behavior.
- **SC-005**: A stock Csound instrument reports 32,767 supplied fields and reads the exact final value. A live edit to only `p32767` retriggers the affected sounding note with the new value. A 32,768-field note is rejected before dispatch.

## Assumptions

- Initial enablement is limited to qualified finite note events and a qualified instrument/dependency subset. Named targets, strings, file offsets and other forms may enter the allowlist only after their timing and voice-control behavior is verified.
- Runtime Score is a capability-gated path for the existing Score transport. Current edit controls, legacy Blue Live and offline rendering remain the entry points they are today.
- The first release uses the verified engine scheduling quantum. Intra-quantum precision, general held/tied editing, arbitrary dependency rebuilds during playback, and exact restoration of arbitrary instrument state after a seek are later work.
- Hardware-sensitive speed acceptance runs on a controlled desktop. The spec's timing, isolation and lifecycle correctness scenarios remain in ordinary correctness validation.
