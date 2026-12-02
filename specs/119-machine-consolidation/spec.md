# Feature Specification: Machine Consolidation

**Feature Branch**: `codex/machine-consolidation`

**Created**: 2026-11-04

**Status**: Complete (2026-12-01). See the [closeout and acceptance record](quickstart.md#closeout-2026-12-01).

**Input**: Consolidate Sound and ObjectBuilder into one Machine with explicit Audio, Score and Both output choices. Generated notes can address the embedded instrument, other instruments, or both. Preserve supported projects and resources, the corrected per-occurrence envelopes, and the simple one-off sound workflow. Based on the owner-reviewed Machines research and subsequent decisions in this chat.

## User Scenarios & Testing _(mandatory)_

### User Story 1 - Open existing projects as Machines (Priority: P1)

A composer opens a project or reusable resource containing Sounds and ObjectBuilders. Each appears as a Machine with the same name, controls, presets, code, placement, references, and musical behavior. Saving and reopening preserves this content.

**Why this priority**: Existing compositions and libraries must remain usable when the two authoring concepts become one.

**Independent Test**: Open the legacy Sound and ObjectBuilder acceptance projects, inspect the converted objects, generate and render their output, save, reopen, and compare musical events and audible routing against the current TypeScript baseline.

**Acceptance Scenarios**:

1. **Given** a Sound with an embedded instrument and local curves, **When** loaded, **Then** it becomes an Audio Machine producing one note for its duration, with its existing clipping and controls.
2. **Given** an ObjectBuilder with a generator, presets, processors and repeat settings, **When** loaded, **Then** it becomes a Score Machine with no allocated private instrument and retains the existing order of score processing.
3. **Given** two library Instances of the same object, **When** their target is converted, **Then** both keep referencing the same authored Machine and retain their independent placements and runtime envelopes.
4. **Given** a standalone resource, library entry, BlueShare payload, frozen original, or Live Space object, **When** imported, **Then** the same acceptance and conversion rules apply without requiring a project version.
5. **Given** conflicting historical and current values or unexpected meaningful content, **When** loaded, **Then** an actionable diagnostic identifies the resource and field and the active project and library remain intact.

### User Story 2 - Make one sound with one editor (Priority: P1)

A composer adds a Machine, edits its sound and controls, and auditions it from the score selection. One note covers the clip duration by default. Its interface, private instrument, presets, comments, and automation belong to one editor.

**Why this priority**: Consolidation should reduce the concepts needed to create a one-off sound.

**Independent Test**: Add a Machine to a SoundLayer and a Track, edit its instrument and a control, preview it, then save and reopen.

**Acceptance Scenarios**:

1. **Given** a new Machine, **When** placed and played, **Then** its default Audio output produces one note of the object duration without requiring a generator script or executing retained generator code.
2. **Given** a Machine edit, **When** committed, undone and redone, **Then** names, identities, values, code, dirty state, references and required running-audio reconciliation are restored correctly.
3. **Given** an audition, **When** stopped or cancelled, **Then** temporary compilation and preview state is released and the canonical project matches its committed state.
4. **Given** a Machine with authored instrument and generator content, **When** its output is changed between Audio, Score and Both, **Then** the selected paths are active, the inactive content remains available, and undo/redo and save/reopen preserve the choice and content.

### User Story 3 - Generate patterns with a private sound (Priority: P1)

A composer selects Both output and adds a generator to a Machine's private instrument to create a multi-note pattern, granular texture, or other algorithmic passage. The passage can also contain notes directed to other instruments. The generated passage controls the embedded instrument's triggers; it does not receive an additional automatic clip-length note.

**Why this priority**: Combining these existing capabilities is the central new musical capability.

**Independent Test**: Create a hybrid emitting at least three self-directed notes and one ordinary note, place it on a SoundLayer and a Track, and verify both destinations and its envelope.

**Acceptance Scenarios**:

1. **Given** self-directed generated notes, **When** played, **Then** they use that Machine occurrence's private instrument.
2. **Given** an ordinary authored instrument target such as instrument 1, **When** a private instrument is added, **Then** the target keeps its existing SoundLayer or Track meaning.
3. **Given** a Machine on a Track with an assigned instrument, **When** it emits self-directed and ordinary notes together, **Then** only the ordinary notes are assigned to the Track instrument.
4. **Given** multiple notes within one hybrid occurrence, **When** they overlap, **Then** they share that occurrence's clip envelope. Each new occurrence has independent state.
5. **Given** a Track containing a private-instrument Machine, **When** audio is mixed, **Then** its ordinary mixer output follows that Track's strip while authored direct outputs and named sends keep their defined destinations.
6. **Given** a generator configured with only self targets, only ordinary targets, or a mixture, **When** rendered, **Then** it can drive the embedded instrument, other instruments, or both without rewriting ordinary targets into self targets.

### User Story 4 - Reuse and transform Machine occurrences (Priority: P1)

A composer reuses a Machine through Instances, repeats it, moves and scales containers, and starts playback partway through the result. The Machine's local envelope follows each actual occurrence.

**Why this priority**: Reuse is only dependable when placements cannot overwrite one another's sound state.

**Independent Test**: Reuse one library Machine in overlapping Instances on different Tracks, exercise scaling and both repetition behaviors inside nested containers, and compare full and selected-range playback.

**Acceptance Scenarios**:

1. **Given** overlapping Instances or overlapping repetitions, **When** rendered, **Then** their private instruments, envelopes, and mixer associations are independent.
2. **Given** a scaled placement, **When** played, **Then** its clip envelope stretches with the placement.
3. **Given** a shortened final repetition, **When** played, **Then** the envelope retains its speed and plays only the corresponding part.
4. **Given** playback beginning inside an occurrence, **When** started, **Then** the initial envelope value matches that position in full playback.
5. **Given** a library object mixing Machine and file-audio content, **When** scaled or partially played, **Then** the audio retains correct duration and seek position.

### User Story 5 - Execute and reuse Machines across hosts (Priority: P2)

A composer saves a Machine to a library, freezes and restores it, previews it, or compiles it through the desktop or CLI. Score-only Machines remain usable in Live Space.

**Why this priority**: A shared concept must reach all existing authoring and rendering entry points.

**Independent Test**: Transfer, preview, freeze, restore and compile representative Machines through the available hosts, including a project requiring the Java helper.

**Acceptance Scenarios**:

1. **Given** supported generator code requiring a host runtime, **When** compiled with that runtime available, **Then** it executes with the existing project-directory, language-state and external-command bindings.
2. **Given** an unavailable runtime or a failing generator, **When** compilation is attempted, **Then** it fails visibly and preserves the project, source and prior output file.
3. **Given** a score-only Machine in Live Space, **When** triggered, **Then** it retains existing ObjectBuilder trigger behavior.
4. **Given** a Machine requiring a private instrument, **When** offered to Live Space in this feature, **Then** placement or a mode change is rejected with a reason before committing an unsupported object.

### Edge Cases

- Empty generators, muted clips, filtered notes and empty Instances produce no orphan private resources. A hybrid that requests private-envelope scaling/repetition with no positive source span fails explicitly.
- Fractional, negative and named ordinary instrument targets retain their existing meaning.
- Enabling a private instrument must never reinterpret ordinary instrument 1 as self.
- Generator controls resolve to values, while private-instrument automation remains dynamic during performance.
- Repeated generation, copy, history, save/reload and overlapping renders must not mutate shared templates.
- Invalid mode combinations, missing self targets, recursive references and malformed generated notes fail explicitly.
- Switching modes must retain authored code and private-instrument content for switching back and undo.
- Selecting Score retains the inactive embedded instrument without compiling its global sections, opcodes, automation or always-on code. Selecting Audio retains the inactive generator without executing it or its local processor chain.
- Both with no self-directed notes is valid and allocates no private instrument; Both with empty output is silent. There is no fallback automatic note. Muting uses the existing clip mute control.
- Malformed or unsupported serialized content must not be silently discarded during conversion.
- Multiple local instruments with conflicting opcode names must retain valid references after compilation.

## Requirements _(mandatory)_

### Functional Requirements

- **FR-001**: The application MUST present Machine as the creation and editing concept replacing Sound and ObjectBuilder in all applicable authoring menus and resource workflows.
- **FR-002**: A Machine MUST expose an explicit Audio / Score / Both output choice. Audio MUST play the embedded instrument with one automatic clip-duration note and leave custom generation inactive. Score MUST run the generator with no embedded-instrument emission. Both MUST run the generator with embedded self targeting available alongside ordinary instrument targeting, without adding an automatic clip-duration note. Audio refers to the Machine's embedded synthesis path; Score notes may produce sound through other instruments.
- **FR-003**: New Machines MUST default to Audio, the one-note private-instrument workflow. Output selection MUST be independent of choosing note text or a script language, and MUST retain all inactive instrument and generator content. Existing clip muting MUST remain available independently.
- **FR-004**: Machines MUST share one authored interface, preset collection, comments and shared authoring-permission setting, while preserving the distinct interface layout-edit state across generator and private-instrument editing. The editor MUST hide Score in Audio and hide Instrument, Automation and UDO in Score; Both exposes all tabs. Interface and Comments remain available in every mode. A hidden active tab falls back to Interface without changing authored content. The editor restores that tab when it becomes available again unless the user has selected another tab. The shared Edit code control MUST appear inside Score, Instrument and UDO toolbars rather than the top-level header.
- **FR-005**: Machines MUST retain the four existing ObjectBuilder execution languages and add authored note-text generation. Script compatibility MUST retain current supported score parsing behavior. New note text MUST diagnose unsupported statements instead of silently dropping them.
- **FR-006**: Generators MUST support embedded-only, other-instrument-only and mixed note destinations within one generated passage, distinguishing explicit self targets from ordinary instrument targets. The editor MUST explain target forms through an info icon in the Score toolbar: ordinary numeric/named targets in Score, plus embedded self targets and mixed passages in Both, without persistent guidance text. Self targeting without an active private instrument MUST fail clearly.
- **FR-007**: Track assignment MUST operate on each generated note's target intent, preserving self-directed notes and existing ordinary-note assignment behavior.
- **FR-008**: Private-instrument audio MUST retain Track mixer association and authored direct-output and named-send behavior.
- **FR-009**: ObjectBuilder imports MUST preserve widget-value substitution, language bindings, processor order, scale/repeat behavior and one final placement offset. Sound imports MUST preserve their one-note window behavior.
- **FR-010**: Each audible Machine occurrence MUST own independent private instrument and local automation state. Notes generated within one hybrid occurrence MUST share that state.
- **FR-011**: Container and Instance placement, scaling and repetition MUST place and transform occurrence envelopes consistently. Partial repetitions and seeks MUST preserve phase and envelope speed.
- **FR-012**: Note transformations, including host-backed processors, MUST retain explicit target intent and occurrence ownership for surviving and copied notes. Removing all self-directed notes MUST release unused private resources.
- **FR-013**: Supported legacy projects and independently serialized resources MUST load into the canonical Machine representation and save/reload without meaningful loss.
- **FR-014**: Canonical saves MUST use a Machine representation. Supported legacy aliases MUST remain readable. Library and Instance references, widget and parameter identities, significant whitespace, time units and presets MUST survive conversion.
- **FR-015**: Invalid or conflicting data MUST yield source-, path-, member-, severity- and recovery-specific diagnostics before the candidate is activated. Runtime unavailability MUST not invalidate otherwise supported saved content.
- **FR-016**: All durable edits, including output selection, score-source changes, control changes, code and curve edits, MUST participate in project undo/redo with semantic labels and correct dirty state and runtime reconciliation.
- **FR-017**: Preview, freeze/restore, library transfer, clipboard, editor popouts and compilation MUST use the same authoritative Machine content and acceptance rules.
- **FR-018**: Desktop and CLI compilation MUST preserve required runtime preparation, error reporting, generated tables, opcode resolution and deterministic resource allocation.
- **FR-019**: Live Space MUST preserve score-only ObjectBuilder behavior and MUST reject private-instrument Machine placements or changes through every insertion and mutation route until live resource installation is separately implemented.
- **FR-020**: Generator scripts MUST execute once per source generation request. Repetition and range selection MUST transform generated output without reevaluating scripts to discover durations or targets.

### Existing Behavior & Data Compatibility _(mandatory when applicable)_

- **Reference Behavior**: Java Sound, ObjectBuilder, Instance, standalone resource/library and BlueShare loading, and the current TypeScript occurrence and resource tests provide the baseline. Precise revisions and historical evidence are recorded in research.md.
- **Compatibility Requirements**: Preserve supported current and historical fields, control and preset identity, code whitespace, processor order, targets and routing. A saved canonical Machine may require TypeScript Blue to reopen it. Java is not required to understand the new extension.
- **Migration Boundaries**: Each legacy root converts at the shared SoundObject loading boundary after the existing concrete loader validates its own historical shape. Project structural migrators retain ownership of existing graph migrations. Class-local conversion must be available independently of project version and must be stable on canonical reload.
- **Intentional Divergences**: Machine is a new authoring and serialization concept. The owner-approved per-occurrence envelope correction applies to all projects without a compatibility setting. The Java source-envelope timing bug must not be reintroduced. Script-note text mode and hybrid generation extend existing capabilities.
- **State Ownership**: The main-process project document owns authored Machine state in project XML and approved library resources. Hosts own runtime sessions. Generated instruments, occurrence bindings, variable names and preview state are disposable.
- **Undo/Redo Impact**: Creation, mode and instrument changes, interface/preset edits, score and orchestra edits, comments, curves and resource insertion use project history. Verify commit, undo and redo against canonical content, stable references, dirty state and running-audio reconciliation. Loading a detached candidate is not a user edit.

### Key Entities _(include if feature involves data)_

- **Machine** — one authored clip/resource containing an Audio / Score / Both output choice, shared controls and presets, retained score-generation settings, retained private-instrument content and local curves.
- **Machine occurrence** — one placed execution of a Machine, with its transformed envelope and private resources shared by its generated self-directed notes.
- **Generated note target** — either the owning Machine occurrence or an ordinary instrument target subject to existing placement rules.
- **Library reference** — a stable link from an Instance to one authored Machine, independent of runtime resources.
- **Legacy input resource** — an accepted Sound or ObjectBuilder declaration converted through documented loading rules.

## Success Criteria _(mandatory)_

### Measurable Outcomes

- **SC-001**: Every resource in the acceptance inventory loads, saves and reloads with zero meaningful content loss, preserved links and no unintended target, timing or routing changes relative to the corrected baseline.
- **SC-002**: A new one-off sound can be added and auditioned without authoring a score script or manually adding an orchestra instrument.
- **SC-003**: One hybrid clip produces at least three self-directed notes and one ordinary note with correct destinations on both supported layer types.
- **SC-004**: Two overlapping Instances on different Tracks and at least three repetitions each retain independent envelopes and destinations in full and selected-range playback.
- **SC-005**: Every new durable edit class passes commit/undo/redo checks for content, identity, references, dirty state and required runtime reconciliation.
- **SC-006**: All tested invalid-resource and runtime-failure scenarios preserve the active document, destination library, source file and prior render output.
- **SC-007**: A counting generator is evaluated exactly once per source generation request under the repeat, scale and selected-range acceptance scenarios.
- **SC-008**: All three output choices pass playback, switch-away/switch-back, save/reopen and undo/redo checks. Audio does not execute the custom generator, Score emits no private resources, and Both adds no automatic note to its generated passage.

## Assumptions

- This feature consolidates clip/resource authoring. Arrangement and Track instruments remain their existing concepts.
- First-release private-instrument content is one existing BSB-style instrument with its global sections, always-on text and local opcodes. Arbitrary multi-instrument ensembles are outside this feature.
- Both uses generator-controlled embedded-instrument triggering, as selected by the owner. Additional trigger policies, such as adding an automatic clip note alongside custom score, are future design work along with possible multiple embedded instruments.
- Generation-time curve sampling by scripts is a future extension. The initial feature retains literal control substitution for generators and performance-time curves for private instruments.
- Private-instrument installation during Live Space triggering is a separate feature. Score-only Machines remain eligible here.
- Existing runtime, history, serialization and occurrence modules provide the starting implementation. No new dependencies or persistence stores are required.
- Existing performance budgets continue to apply. This feature adds deterministic evaluation/resource-count checks rather than inventing new timing targets.
