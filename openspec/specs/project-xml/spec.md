# Project XML Specification

## Purpose

Read and save supported Blue projects and standalone items with one host-neutral Rust model shared by native and WASM callers. The [compatibility evidence](evidence.md) defines the supported forms and migration owners.

## Requirements

### Requirement: Atomic document replacement

The caller-owned document MUST start empty and publish only a fully validated candidate. The reader SHALL index original paths before migration and reject DTDs, namespaces, excessive nesting, unknown shapes and conflicting values. Diagnostics MUST identify the source, severity, code, path, message and recovery, with member and value where applicable and parser coordinates for syntax errors.

#### Scenario: Failure following a migration warning

- **WHEN** a replacement produces a warning and then fails validation
- **THEN** diagnostics retain original locations, earlier XML remains available for recovery, and all document compilation stays blocked until a successful replacement.

### Requirement: Canonical project round trips

The reader MUST migrate project structure on the raw tree before hydration. The typed writer SHALL preserve significant text, metadata, identities and reference relationships, emit canonical names and return detached XML. Missing parameter IDs MUST use the caller's fresh namespace and skip reserved keys. Duplicate authored IDs within a required uniqueness scope MUST fail except for the documented BSB widget identity repair.

#### Scenario: Sparse project with omitted mixer

- **WHEN** the caller loads the [sine example](../../../skills/blue-projects/assets/example.blue)
- **THEN** the default disabled mixer receives distinct parameter IDs in Volume, Pan, Width, Dual Left, Dual Right order, and reopening the save preserves those IDs and produces byte-identical XML.

#### Scenario: Historical object references

- **WHEN** a sound-object library item lacks an ID and nested instances use its original index
- **THEN** the loader assigns a free ID and remaps those references, rejecting unresolved references or cycles.

### Requirement: Standalone resources

A standalone call MUST accept one supported instrument, effect, sound object, UDO, preset or preset group with its source label and origin. It SHALL use the same class-local migrations as project loading, independent of project version. Hosts supply the XML. Readers MUST keep code inert and perform no file or network access.

#### Scenario: Conflicting opcode signatures

- **WHEN** a disk, library or BlueShare item contains conflicting nonempty signature forms
- **THEN** the reader reports the conflict with source attribution and returns no resource.

### Requirement: Historical tempo placement

The reader SHALL migrate documented root and score tempo forms before deserializing the project. It MUST diagnose conflicting representations before publication and preserve effective timing across a canonical save.

#### Scenario: Older project

- **WHEN** a supported root PolyObject and tempo map precede the Score layout
- **THEN** the score owns the migrated time data and timing and CSD match the supported reference after reload

#### Scenario: Contradictory sources

- **WHEN** legacy and current tempo definitions conflict
- **THEN** the reader reports the offending original location and leaves the active project and source bytes intact

### Requirement: Historical ruler and timeline data

The timing owner MUST recognize documented inline pixelSecond values and retain a positive Java integer timeUnit as historical metadata independently of snap and application zoom. It MUST report unused ruler metadata and reject malformed values.

#### Scenario: Legacy ruler

- **WHEN** a supported time state contains a timeUnit of 5
- **THEN** a warning explains the inactive ruler field and copies and canonical saves retain 5 without altering snap

#### Scenario: Invalid integer

- **WHEN** the field is negative or outside Java integer range
- **THEN** validation fails at the owning field without publishing a partial document

### Requirement: Historical defaults and identities

The reader SHALL migrate historical shared PolyObject heights and supported legacy label fonts. It MUST validate and warn before omitting the exact inactive LADSPA default or empty widget naming helper. It MUST reject populated or conflicting forms.

#### Scenario: Shared layer height

- **WHEN** a versionless shared height of 2 is loaded with no conflicting layer height
- **THEN** the default and each layer save with index 1 and any explicit custom height survives

#### Scenario: Absent historical IDs

- **WHEN** supported widgets, presets or Live objects lack IDs
- **THEN** the reader assigns collision-free IDs in the owning collection without changing an existing ID or binding an unresolved reference to a generated ID

### Requirement: Bounded XML diagnostics

The native and WASM readers MUST bound both parsed node count and expansion of indexed diagnostic paths. They MUST reject excessive input atomically.

#### Scenario: Excessive repeated paths

- **WHEN** a wide tree below the parser node limit exceeds the aggregate indexed path budget
- **THEN** loading fails with a diagnostic and the last valid document remains available

### Requirement: Bundled project interchange

The portable reader SHALL support the historical and current forms needed by the bundled project inventory. Typed owners MUST preserve dropdowns, Subchannel dropdowns, file selectors, line widgets, line and tracker objects, ObjectBuilder and Sound migrations, tuning, Python and switch processors, ordered layer parameter IDs and empty arrangements. Reusable class rules MUST also apply to standalone loads. Readers MUST validate members before publication and never execute embedded code.

#### Scenario: Bundled originals

- **WHEN** native and WASM clients read the original bundled projects without a preparatory conversion
- **THEN** the validated projects survive history copy and canonical save and reopen, and the TypeScript reference can read and save the same content

#### Scenario: Zero instruments

- **WHEN** a valid arrangement contains no assignments
- **THEN** it stays empty through reload and callers requiring an instrument can detect absence without fabricating a project entry

#### Scenario: Invalid nested data

- **WHEN** a widget, processor or object contains an unexpected member or invalid typed value
- **THEN** the reader identifies the original location, rejects the candidate and preserves the prior document

### Requirement: Reloadable discrete piano fields

The XML reader SHALL round discrete piano note values to nearest with half ties toward positive infinity and validate the resulting number against the field bounds before publishing a project.

#### Scenario: A default cannot be materialized safely

- **WHEN** a field has range [0, 0.75], a default of 0.75 and every existing note explicitly specifies 0
- **THEN** loading and saving are permitted and creating a note that would materialize 1 fails atomically
- **AND** loading a note that omits this field or supplies 0.75 fails with a diagnostic at the affected note or field

#### Scenario: A number immediately below a half tie

- **WHEN** a discrete field in range [0, 1] supplies 0.49999999999999994 as its value or inherited default
- **THEN** the canonical note stores 0 and can be read back unchanged

### Requirement: Multi-value BlueSynthBuilder widgets

Rust SHALL retain horizontal and vertical slider banks and XY controllers in the shared interface, using Electron-compatible canonical XML.

#### Scenario: Save and reload a bank

- **WHEN** a supported nested bank or controller is loaded and saved
- **THEN** canonical reload preserves its member order and values, authored ranges and supported widget metadata

#### Scenario: Invalid member

- **WHEN** a child has an unsupported shape
- **THEN** the reader reports the invalid content before publishing the document

### Requirement: Unnamed Track mixer sources

A project SHALL preserve an explicitly empty channel name on a uniquely linked, grouped Track source. Derived display captions SHALL stay outside XML.

#### Scenario: Unnamed tracks in two lists

- **WHEN** native and WASM callers load a project with associated Track lists and empty source names, edit another field, save and reload
- **THEN** the empty names, associations and list order survive and the numbered fallback caption never becomes the authored name

#### Scenario: Invalid name in another role

- **WHEN** a required name is absent, the empty name has no resolved Track association or the empty name belongs to an Orchestra channel, Subchannel or Master
- **THEN** loading reports the affected channel and cannot replace the previous accepted document

### Requirement: Preserve automation-bearing instruments

Project and applicable standalone instrument readers SHALL accept supported Track-owned instruments and BlueX7 parameter forms. Saving MUST retain identity, voice, fixed and automated state, exact resolution and assignment relationships independently of playback support.

#### Scenario: Track with mixed content

- **WHEN** a Track contains its own supported instrument, ordered automation IDs, SoundObjects and interleaved AudioClips, and an unrelated field is changed
- **THEN** native and WASM save and reload the same associations, enabled state, selected index, clip order and instrument data without resolving media or running scripts

#### Scenario: Automated BlueX7 and historical voice

- **WHEN** a current BlueX7 parameter list with an enabled line or a supported historical voice without that list is loaded, copied and reloaded
- **THEN** canonical output agrees with live TypeScript for descriptor domains, voice reconciliation, identities and automation, and an independent copy cannot mutate the original

#### Scenario: Reject malformed parameter ownership

- **WHEN** the instrument shape, identity, descriptor, bounds, point or exact resolution violates the supported format
- **THEN** the reader reports the failing member, preserves the last accepted document for recovery and prevents partial publication

#### Scenario: Preserve the selected parameter across readers

- **WHEN** a layer uses IDs such as `param-1` and `param_2` and a persisted selected index
- **THEN** supported reordering and reload in Rust and the live reference select the same semantic ID, and uncertain mappings cannot silently retarget edits

### Requirement: Preserve Zak lines and frozen originals

The shared reader SHALL accept the short and fully qualified ZakLineObject and FrozenSoundObject tags in supported project and standalone SoundObject positions. It SHALL preserve typed values on canonical reload without executing nested content or reading wave files.

#### Scenario: Numbered Zak lines

- **WHEN** a Zak object contains ordered unique nonnegative channel numbers and historical or current line points
- **THEN** its Zak space, channels, bounds, resolution, color, flags and points survive saving as version-two lines without variable names

#### Scenario: Ambiguous Zak timing

- **WHEN** competing behavior fields or duplicate repeat positions occur on a Zak object
- **THEN** refuse to choose between them and leave the active project unchanged.

#### Scenario: Explicit historical Zak timing

- **WHEN** a Zak object explicitly supplies `-1` or `NOT_SUPPORTED` for its time behavior
- **THEN** retain the sentinel and any repeat point across saves. Zak generation continues to use placement coordinates.

#### Scenario: Frozen original

- **WHEN** a frozen object has an optional positive channel count, wave filename and at most one nested original
- **THEN** save preserves the filename text and optional fields, recursively applies the owning readers and validates nested library references without offering the original as an active placement

#### Scenario: Failed replacement

- **WHEN** a load contains negative, missing, named or repeated Zak channels, invalid frozen channel counts, conflicting children or invalid nested data
- **THEN** the reader reports the offending input and preserves the active document

#### Scenario: Unsupported rendering

- **WHEN** a render requests a Zak or Frozen object outside the supported generation profile
- **THEN** the compiler reports the limitation, preserves the model and never substitutes a hidden original. XML loading alone neither authorizes media access nor rules out generation of supported placements

### Requirement: Recover historical PianoRoll scale placeholders

The PianoRoll loader SHALL recognize exactly two scale elements when the first has no attributes, child elements or non-whitespace text and the second contains child elements. It MUST report warning `SL-H10` at the first path, validate the second normally and save only the resulting scale. This rule SHALL apply to embedded and standalone PianoRoll objects independently of project version.

#### Scenario: Recover a stored tuning

- **WHEN** the first scale is a historical placeholder and the second holds a valid tuning
- **THEN** the canonical save retains the populated tuning once and reopens unchanged without the placeholder warning

#### Scenario: Conflicting scales

- **WHEN** the first scale contains data, the second has no children or there are more than two scales
- **THEN** duplicate scales fail with a cardinality diagnostic at the second scale and leave any published document unchanged

#### Scenario: Invalid tuning after a placeholder

- **WHEN** the populated scale fails validation after a recognized placeholder
- **THEN** the first warning and the validation error retain their original indexed paths and no partial result is published

### Requirement: Structured JMask parameters

Blue SHALL load and save the authored generator, mask, quantizer and accumulator settings as typed values.

#### Scenario: Configured parameter

- **WHEN** a field includes an oscillator, segment, list or probability generator
- **THEN** its valid settings including inactive controls survive canonical save and reload

#### Scenario: Bad field

- **WHEN** a nested element is malformed
- **THEN** reject atomically with a location

#### Scenario: Exact seed

- **WHEN** the seed is a signed 64-bit integer beyond the safe numeric range of a JavaScript number
- **THEN** XML and typed editing preserve its exact decimal value and reject out-of-range values

### Requirement: Random, line and time warp processor XML

Blue SHALL load and write supported RandomAdd, RandomMultiply, LineAdd, LineMultiply and TimeWarp settings in active chains and named presets using the Electron XML contract.

#### Scenario: Seed flag off

- **WHEN** a valid random processor has a stored seed with seeding disabled
- **THEN** the saved chain retains the seed and its disabled state

#### Scenario: Line text

- **WHEN** a supported time or value line contains significant whitespace
- **THEN** loading and saving preserve the line text

### Requirement: Historical Audio Layer Groups

The loader SHALL normalize Score audioLayerGroup elements to typed trackLayerGroup elements, preserving existing unambiguous identities, default height, Track metadata, parameters, clips and canonical Track contents. Invalid legacy shapes MUST fail before publication.

#### Scenario: Mixed transitional containers

- **WHEN** a group contains tracks, audioLayers and direct audioLayer or layer children
- **THEN** canonical entries precede wrapped legacy entries followed by direct entries, preserving order within each set and producing stable XML on reload.

#### Scenario: Identity allocation

- **WHEN** a legacy ID is empty or already reserved
- **THEN** the loader assigns the first available migrated-group-N or migrated-track-N using separate counters starting at one after reserving canonical Score IDs, later authored identities and mixer associations. Ambiguous linked duplicates fail before publication.

#### Scenario: Unrepresentable legacy content

- **WHEN** a legacy layer carries a nonempty processor chain or a wrapper contains unknown data
- **THEN** the candidate fails at the original path and the previous document remains intact.

#### Scenario: Existing Rust Track extensions

- **WHEN** a typed Track contains an AudioFile or nested timeline directly or via an Instance
- **THEN** Rust preserves it and warns about the Electron restriction. Launcher cells retain their separate acceptance rules.

### Requirement: Preserve explicit Java BSB envelope traversal

The shared BSB loaders SHALL retain explicit version 2 linePoint traversal in source order and diagnose descending x at its owning line. The diagnostic MUST explain the risk to older readers. Ordinary unordered Score and Zak lines MUST remain errors.

#### Scenario: Descending segment

- **WHEN** a Java BSB widget contains an explicitly encoded descending segment
- **THEN** the typed points and signed relative displacement survive canonical reload with a warning and without sorting or clamping in Rust and the maintained TypeScript implementation.

#### Scenario: Rehydrate a reported envelope

- **WHEN** an internal editor copy encounters the known traversal warning on a previously admitted envelope
- **THEN** retain authored points and color bytes, leaving unrelated diagnostics fatal.

#### Scenario: Invalid mixed format

- **WHEN** a widget also carries compact legacy points
- **THEN** the load fails atomically.

### Requirement: Historical Score containers and project settings

The raw project migrator SHALL wrap direct pre-2.3 Pattern rows in order, retain inactive Csound text and move validated historical Score panning to its current Mixer owner.

#### Scenario: Competing layer sequences

- **WHEN** direct beta rows and a populated wrapper coexist
- **THEN** fail with a conflict instead of merging ambiguous sequences.

#### Scenario: Mixed panning ownership

- **WHEN** both locations carry different valid values for one field
- **THEN** retain the Mixer value with a warning and migrate missing fields, keeping an omitted Mixer disabled.

#### Scenario: Commented full scale

- **WHEN** an old global orchestra contains only a commented assignment
- **THEN** preserve the comment without enabling either profile.

### Requirement: Reusable processor and PolyObject aliases

The typed loaders SHALL normalize documented processor aliases, named chains and historical PolyObject attributes without overwriting unequal authored forms.

#### Scenario: Named chains

- **WHEN** a legacy chain and its wrapped counterpart share a name
- **THEN** merge only equivalent canonical contents and reject same-form duplicates.

#### Scenario: PolyObject timing

- **WHEN** an attribute and a child disagree in value or authored time base
- **THEN** reject the candidate before publishing it.

#### Scenario: Direct historical TimeUnit

- **WHEN** a SoundObject contains a direct BeatTime, TimeValue or FrameValue through startTimeUnit, subjectiveDurationUnit or durationUnit
- **THEN** preserve its authored coordinate in the canonical position or duration. Refuse unsupported types, nested wrappers and unequal aliases.

### Requirement: Historical Equals and SubList values

The XML reader SHALL retain Equals text and signed 32-bit SubList starts. The editor MUST preserve imported rows on unrelated edits while applying current validation to newly authored values.

#### Scenario: Signed slice

- **WHEN** an imported start precedes the first note
- **THEN** store the signed value unchanged and slice safely from the first note.

#### Scenario: Literal replacement

- **WHEN** an imported Equals value is nonnumeric
- **THEN** keep the exact XML text on save and refuse unsafe numeric generation without executing it.

### Requirement: Historical library reference integrity

The loader SHALL resolve authored references against the source library and MUST NOT bind a stale reference to an identifier generated during migration.

#### Scenario: Unresolved target matches a future identifier

- **WHEN** an anonymous library object would acquire an ID already named by an unresolved Instance
- **THEN** reject the load at the reference and retain the prior project.

#### Scenario: Historical source aliases

- **WHEN** a reference identifies an anonymous library object uniquely
- **THEN** retain that target through canonical save and reload, and refuse an ambiguous source reference before publication.

### Requirement: Ordered project format upgrades

The portable loader SHALL select each strictly newer upgrade exactly once in increasing target-version order from the original source version. It MUST finish applicable raw structural migrations before hydration. The project writer and Csound importer SHALL use the same explicit project format version, independent of runtime and CSD generator versions.

#### Scenario: Before a release boundary

- **WHEN** a missing, short, beta, development or release version is read
- **THEN** missing components are zero, a preview precedes the corresponding release, and the 2.1.10 and 2.3.0 upgrades run only for applicable inputs.

#### Scenario: Modern project with an older subtree

- **WHEN** project timing, legacy Audio Layers or panning need graph normalization in a current file
- **THEN** the shape-based migration still runs. Shared class migrations also work on standalone resources without requiring a project version.

#### Scenario: Save or reject after multiple steps

- **WHEN** a migration succeeds or a later step conflicts
- **THEN** a successful save emits the current project version and is stable on reload. A rejected replacement preserves the active project and reports its original source location.

### Requirement: Historical script class names

The shared instrument and SoundObject readers MUST map the two documented fully qualified Rhino class names to JavaScriptInstrument and JavaScriptObject before model publication. Loading SHALL preserve code as inert data without granting execution.

#### Scenario: Canonical script reload

- **WHEN** Blue loads a project or a standalone resource with a Java Rhino class
- **THEN** saving uses the corresponding JavaScript type with the same script content. Reopening does not reapply the alias or lose text.

#### Scenario: Unknown class

- **WHEN** an input has a similar unsupported class or an unexpected script member
- **THEN** loading fails before replacing any project or resource.

### Requirement: Shared BSB metadata migration

The widget reader SHALL preserve supported historical id and groupName forms and parameterName independently of project version. It MUST diagnose contradictory identities and unsafe conversions before publishing the widget.

#### Scenario: Nested interface

- **WHEN** an instrument or effect contains nested groups and controls with historical IDs or parameter metadata
- **THEN** the normalized identifiers, names, parameters and authored values survive saving and canonical reload through the shared class loader.

#### Scenario: Conflicting input

- **WHEN** competing legacy and current IDs refer to different values
- **THEN** the reader refuses the input with the original source path and retains the previous project.

### Requirement: Embedded CSD object retention

The Score and standalone XML readers MUST accept the Electron CSDSoundObject type in short and blue.soundObject qualified form, retain the complete typed text and shared fields, and write the canonical short type. They MUST NOT execute embedded content as part of loading.

#### Scenario: Inert object with authored text

- **WHEN** a project or resource contains an embedded CSD with significant whitespace or escaped XML
- **THEN** saving and reloading preserves its text, timing and supported references, without granting execution. An active object requiring unsupported compilation reports a diagnostic.

#### Scenario: Removing an imported object

- **WHEN** a standalone or independent shared copy is placed and the project is reopened
- **THEN** the user can copy, remove, undo and redo that placement while its stored text and processor chain stay out of unsupported editors.

#### Scenario: Historical timing in retained content

- **WHEN** the embedded CSD uses either the named unsupported behavior or its numeric negative-one equivalent
- **THEN** preserve the explicit behavior and any repeat point without enabling compilation.

#### Scenario: Malformed payload

- **WHEN** a duplicate, nested or unknown payload field is encountered or the timing value is outside the supported forms
- **THEN** reject the input with a source diagnostic and preserve the active document.

### Requirement: Project migration coverage and release gate

Project compatibility evidence SHALL map each historical upgrade and reusable loader to its Rust owner, order, tested representations and unresolved cases. A known supported input that loses authored data or cannot load MUST block a parity claim until resolved or explicitly dispositioned by the owner.

#### Scenario: Independent legacy input

- **WHEN** a Java or TypeScript supported artifact fails outside the bundled corpus
- **THEN** record a reproducible case, first failing path and follow-on diagnostics, then verify the correction on original and reloaded data across Rust targets.

#### Scenario: Combined upgrades

- **WHEN** a project mixes graph upgrades with historical standalone content
- **THEN** test graph ordering, shared class normalization, identity and reference preservation, failure atomicity and repeat-save stability independently of playback.

#### Scenario: Reference output cannot reopen unchanged

- **WHEN** a positive widget font would round to zero or an automation Line point would change again on reload
- **THEN** preserve the exact positive size and refuse an unstable automation conversion at its source before publication. A rejected edit or replacement leaves the active project and history intact.

### Requirement: Reciprocal widget font persistence

The maintained writers SHALL retain a positive BSB font size exactly when integral rounding would produce zero.

#### Scenario: Small positive font

- **WHEN** a nested Group and Label with 0.25 point fonts pass through both writers
- **THEN** both sizes remain positive and exact after two saves and invalid zero inputs remain errors.

### Requirement: Preserve the separate historical channel scalar

Rust SHALL migrate the legacy mixer volume independently of channel level. Rust and the maintained TypeScript writer SHALL retain its non-unity value through saves, copies and edits. This metadata MUST NOT change gain or control assignments.

#### Scenario: Historical volume and level

- **WHEN** an old attribute-enabled mixer has a channel with explicit level and non-unity volume
- **THEN** retain both through two saves, edits and history while applying the same gain as the equivalent channel with no legacy scalar.

#### Scenario: Ambiguous scalar

- **WHEN** a scalar is malformed, competes with another representation or has no level
- **THEN** reject the input before replacing the open project.

### Requirement: Recover early mixer parameter forms

The portable mixer reader SHALL recover historical Volume and Send Amount parameters when their owner, units and precision semantics are established. It MUST reject ambiguous representations and any conversion that changes effective behavior.

#### Scenario: Historical manual controls

- **WHEN** a legacy mixer channel or Send contains a supported unquantized parameter with its level and dormant points
- **THEN** keep the manual level, enablement, point order, bounds, and curve through the current canonical format and reloading in both applications.

#### Scenario: Single active override

- **WHEN** one point at zero overrides a different manual level
- **THEN** preserve the manual level separately, use the fixed override in Blue Live, and keep the original history intact when copying a disabled Send.

#### Scenario: Unsafe conversion

- **WHEN** metadata, ownership or precision cannot be recovered losslessly
- **THEN** report the original member and leave the active project, revision and history unchanged.

### Requirement: Historical SoundObject library hierarchy

Native library migration SHALL preserve the hierarchy and sibling order of verified Java SoundObject library folder forms under the fixed library root. The maintained readers MUST restore mixed order on current export when the database retains distinct source indices. The top-level resource kind MUST continue to control validation and publication.

#### Scenario: Nested resource categories

- **WHEN** a supported historical folder appears inside a SoundObject category
- **THEN** preserve its descendants and names through import, export and reopening in a current reader.

#### Scenario: Manual import of a new branch

- **WHEN** two SoundObject folders share a name and no matching destination existed before the current source
- **THEN** keep both as independent siblings. Retain the normal preview and conflict rules for existing destinations.

#### Scenario: Invalid folder or cross-kind data

- **WHEN** a category structure violates the approved historical form, would change a nested name or exceeds the native limit of 128 SoundObject folders on a path
- **THEN** reject the category structure without partial publication, renaming or modification of the original.

### Requirement: Bounded historical identity allocation

The portable and maintained reference loaders SHALL preserve explicit identities and find a free generated key even after the largest exactly incrementable suffix. Allocation MUST leave ambiguous ordinal targets unresolved and fail atomically on conflicting input.

#### Scenario: Occupied endpoints

- **WHEN** existing IDs occupy suffixes at both ends of the supported cursor range
- **THEN** the next generated key skips occupied values and is stable on reload without changing references.

#### Scenario: Automation ID collides with a generated control

- **WHEN** an imported arrangement, Track or Mixer needs a synthesized ID that already occurs as an explicit control or an unresolved automation reference
- **THEN** keep the authored identity and choose a different generated ID. A missing target MUST stay available for intentional cleanup.

#### Scenario: Unsupported coordinates

- **WHEN** project time metadata or coordinates would require unsupported rounding or a conflicting time base
- **THEN** loading fails with a diagnostic and the prior document remains intact.

### Requirement: Explicit historical Score timing

The maintained writer SHALL preserve an explicitly unsupported timing mode and any authored repeat point on named lines, Zak lines and embedded CSD objects through load, copy and repeated saves. A reader that cannot represent this combination safely MUST diagnose it before replacing the project.

#### Scenario: Retained value in properties

- **WHEN** an imported LineObject or ZakLineObject has an explicit unsupported mode
- **THEN** identify the retained state without presenting it as an available edit. Allow a normal mode change with undo back to the retained state.

#### Scenario: Sentinel and repeat point

- **WHEN** a numeric or named unsupported mode and a typed repeat point are present
- **THEN** the writer emits the equivalent sentinel and repeat position on each save.

#### Scenario: No explicit override

- **WHEN** an object uses its normal default behavior
- **THEN** normal timing behavior and the existing default encoding remain intact.

#### Scenario: Fixed Comment and AudioFile timing

- **WHEN** Comment or AudioFile declares the historical unsupported mode or the scalar disabled repeat marker
- **THEN** the native and WASM readers preserve fixed timing and canonicalize those markers away. Refuse any actual repeat position or editable timing mode before publication.

#### Scenario: Empty line name

- **WHEN** a line has neither name attribute, or its name or equivalent historical alias is explicitly empty
- **THEN** generate the indexed default before collision checks and use the same name in XML and CSD. Reject a conflict with another control before replacement.

#### Scenario: Named control line in a clipped range

- **WHEN** an imported named control line has explicitly unsupported timing and an inactive repeat position
- **THEN** preserve its control points and placement. Generate the same events over the requested range as a line with the ordinary default.

### Requirement: Inactive Machine timing

An Audio Machine and its historical Sound form MUST retain explicitly unsupported timing and the authored repeat coordinate through migration, standalone transfer and repeated project saves. Inactive score content MUST remain inactive during Audio generation.

#### Scenario: Load inactive timing

- **WHEN** either supported Audio form carries numeric negative one or the named unsupported mode with a repeat point
- **THEN** save the equivalent Audio Machine and repeat coordinate with no change to its Audio events.

#### Scenario: Repeated pattern occurrences

- **WHEN** an Audio Machine with inactive timing and private parameters appears in a pattern
- **THEN** generate the same events, initial control values and independent occurrence channels as its ordinary Audio equivalent.

#### Scenario: Activate score output and undo

- **WHEN** a configuration edit changes such a Machine to Score or Both
- **THEN** use Scale without losing the repeat point. Undo restores the original mode and output. Redo restores the activated configuration.

#### Scenario: Rejected transformation

- **WHEN** the input supplies an unsupported transform on active score output or an invalid configuration is submitted
- **THEN** report the error without replacing the current project, altering the stored timing or advancing history.

### Requirement: Preservation of unmatched arrangement and mixer channels

Blue SHALL retain authored Mixer channels and their effects when the Arrangement lacks a counterpart, and SHALL NOT infer destructive repair from project activation.

#### Scenario: Unmatched strip

- **WHEN** a project contains a channel with no corresponding assignment
- **THEN** save and canonical reload preserve its name, effects, parameters and output route

#### Scenario: Unmatched instrument

- **WHEN** an assignment using Mixer output has no corresponding strip
- **THEN** the generation result is checked against the reference and no unrelated channel is renamed or removed

### Requirement: Repair duplicate BSB widget identities

The shared project and standalone resource reader SHALL keep the first addressable occurrence of an explicit widget identity within one interface and assign deterministic free IDs to later occurrences, including nested groups and slider bank children. It MUST reserve all authored IDs before allocating, warn at each repaired source and preserve authored names, bindings, presets, parameter and automation identities.

#### Scenario: Later explicit ID overlaps a repair candidate

- **WHEN** a repeated widget ID precedes a widget with an explicit allocator-shaped ID
- **THEN** the reader retains both original first occurrences, reports R-BSB-IDENTITY for the repeated occurrence and saves a unique replacement that loads without another repair.

#### Scenario: A repeated ID has conflicting aliases

- **WHEN** a widget repeats an earlier ID but its own aliases disagree
- **THEN** loading fails at the offending source without replacing the current document.

#### Scenario: Interface container and child share an ID

- **WHEN** an explicit interface root ID also occurs on a child control
- **THEN** the reader retains both IDs without a duplicate warning, addresses the child for edits and reserves the root ID when generating missing IDs.

### Requirement: Musical tempo positions

The portable project codec SHALL retain BBT, BBST and BBF tempo positions with their authored fields and resolve them against the declared meter before validating the tempo sequence.

#### Scenario: Save and reopen a musical ramp

- **WHEN** a project mixes beat positions with bar-relative tempo changes
- **THEN** canonical save and reload retain each position, BPM and curve and reproduce the same resolved timing with the map enabled or disabled

#### Scenario: Reject conflicting positions

- **WHEN** a position conflicts with a legacy beat, exceeds the active meter, duplicates or precedes its predecessor, or requires an unsupported elapsed-time clock
- **THEN** loading fails at the offending input without replacing the active document
