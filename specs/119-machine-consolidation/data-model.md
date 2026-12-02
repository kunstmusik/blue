# Machine Data Model

## Authored entities

### Machine

Machine implements the existing SoundObject contract and retains the existing basic name, placement, duration, time-unit, color, processor and repeat fields. It owns these additional values.

| Field          | Meaning                                 | Rule                                                                             |
| -------------- | --------------------------------------- | -------------------------------------------------------------------------------- |
| `template`     | One BlueSynthBuilder authored template  | Always present, including when private emission is disabled.                     |
| `outputMode`   | AUDIO, SCORE or BOTH                    | Factory default AUDIO. Sole owner of audio/custom-score activation.              |
| `scoreMode`    | CSOUND_SCORE or SCRIPT                  | Used in SCORE/BOTH; retained in AUDIO. New retained default SCRIPT.              |
| `languageType` | PYTHON, JAVASCRIPT, CLOJURE or EXTERNAL | Used only in SCRIPT. New inactive setting reuses ObjectBuilder's PYTHON default. |
| `code`         | Script source                           | Retained exactly when inactive.                                                  |
| `noteText`     | Authored Csound note text               | Retained exactly when inactive. Distinct from script source.                     |
| `commandLine`  | Existing external/Java script binding   | Retained even when the selected mode does not execute it.                        |
| `comment`      | Clip-level comments                     | Separate from template name/comment.                                             |

The template owns exactly one graphic interface, preset collection, parameter list, private-instrument text, global orchestra/score, always-on text, opcode list, instrument metadata and authoring lock. GraphicInterface retains its separate layout-edit lock. Machine accessors delegate controls and presets to this owner.

No active/inactive mode creates a second controls list. Retaining an inactive instrument definition or source program is real authored content used when switching back and undoing edits. It is not an unknown-XML or legacy shadow payload.

### Output selection and score sources

Output selection is independent of the retained custom score source and script language.

| `outputMode` | Embedded synthesis path | Custom score source | Trigger behavior                                                                                                        |
| ------------ | ----------------------- | ------------------- | ----------------------------------------------------------------------------------------------------------------------- |
| AUDIO        | Active                  | Inactive            | One automatic self note for the clip duration, preserving Sound behavior.                                               |
| SCORE        | Inactive                | Active              | Generator emits ordinary instrument targets using existing ObjectBuilder placement rules. Unresolved self output fails. |
| BOTH         | Available to self notes | Active              | Generator may emit self targets, ordinary targets, or both. No automatic clip-length note is added.                     |

Derive private-instrument capability from AUDIO/BOTH and custom-score capability from SCORE/BOTH. Do not store independent instrumentEnabled/scoreEnabled flags or a SINGLE_NOTE source mode. Existing clip mute handles silence without a fourth output choice. Nested BSB enabled metadata remains independent and retains its legacy meaning.

Audio names the embedded synthesis path, not whether the whole project is audible: Score notes can drive other audible instruments. BOTH with only ordinary notes allocates no private resources. Empty custom output remains empty. It never falls back to the Audio automatic note.

There is exactly one embedded instrument. Additional trigger policies, including adding an automatic clip note alongside generated output, and multiple embedded instruments are future design work rather than extra settings in this feature.

### Timing and processors

AUDIO emits the authored object duration and uses Sound's existing window behavior. Its own custom generator, note processors and scale/repeat controls remain inactive, as they are for Sound. Outer Instance/container and Track/score processors still apply. Imported basic values are retained even when inactive.

SCORE and BOTH execute the selected SCRIPT or CSOUND_SCORE source, then apply the existing source processor chain, time behavior, repeat point and final object offset in that order. Preserve the single authored time-behavior/repeat/processor fields while changing outputs or sources. A transition from AUDIO with an unsupported timing sentinel to SCORE/BOTH selects SCALE atomically and is fully undoable. A transition back to AUDIO does not erase authored generator settings.

For hybrid envelopes, NONE uses authored clip duration. SCALE and repeat modes use the processed source batch's objective span before time behavior, then apply the same placement and repetition transformations. Negative/tied note conventions follow the existing score model. Generated tails under NONE hold envelope endpoints. A hybrid SCALE/repeat source requesting private resources must have a finite positive source envelope span; otherwise generation fails explicitly. No timing compatibility flag is persisted.

Canonical serialization, conversion and history read the stored authored timing fields independently of effective generation behavior. The existing getBasicXML helper omits time behavior and repeat point when an effective getter returns NOT_SUPPORTED. The Machine writer must therefore use an explicit typed authored-timing view over the same canonical fields. It must not infer saved values from an AUDIO or deprecated Sound adapter's effective getters. No duplicate raw-value or presence state is needed. Include accepted inherited timing values when converting legacy Sound data even if those fields were inactive during Sound playback.

### Legacy constructors

The exported Sound and ObjectBuilder interfaces remain thin deprecated adapters over Machine storage. `new Sound()` retains its historical name and single-note AUDIO behavior. `new ObjectBuilder()` retains its historical name, SCORE output and SCRIPT/PYTHON source. Their public method adapters delegate to the template and score settings. Writers emit canonical Machine XML. Production classification and authoring menus use Machine.

### Parameter and preset identities

Accepted BSB parameters are authoritative, including names not currently backed by a widget. Synchronization merges missing widget mappings without discarding accepted definitions. Explicit widget deletion removes only the mappings identified by that edit. Copy/snapshot/save must not accidentally reinterpret absence of a widget as permission to discard data.

Legacy Sound conversion preserves BSB widget, parameter, preset, dropdown and selected-preset identities. Legacy ObjectBuilder conversion preserves existing interface and preset identities, creates any previously absent parameter identities once, and persists them. History copies preserve IDs. Actual duplication uses the existing duplication rules and rewrites internal preset/widget references consistently.

### Resource and library identity

An Instance references one authored Machine in its existing library. Conversion finishes before the library publishes reference identities. All Instances retain that same converted object. Machine runtime identity never substitutes for library identity. Reference-map and cycle policies remain the existing explicit acceptance contract.

## Transient rendering entities

### Generated target

A generated note has either an ordinary target or an explicitly self-directed target. Ordinary numeric/name targets keep their authored p1 and existing assignable Track behavior. A self target carries an occurrence identity and original reserved numeric surrogate, with preserve Track behavior.

A changed integral p1 component clears self binding while preserving the processor-selected destination. Sign or fractional changes preserve binding. Numeric equality cannot create binding. Exact syntax and rejection rules are in [generation.md](contracts/generation.md).

### Machine occurrence

A source generation produces an occurrence descriptor with a fresh identity. Self notes from one hybrid refer to it.

| Property                   | Meaning                                                           |
| -------------------------- | ----------------------------------------------------------------- |
| `identity`                 | Fresh render-only identity for one occurrence                     |
| `template`                 | Detached instrument definition and normalized curves              |
| `reservedInstrumentNumber` | Numeric processor-compatible placeholder allocated by CompileData |
| `trackId`                  | Optional mixer association, separate from instrument identity     |
| `sourceEnvelopeDuration`   | Full duration before short-repeat or render clipping              |
| `placement`                | Transformed origin and scale for the clip envelope                |
| `audibleExtent`            | Occurrence window after repetition and render clipping            |
| `bindingBehavior`          | Derived single-note-follow-note or shared-hybrid-clip semantics   |

There is one private parameter set per surviving occurrence. Its normalized curves are projected onto the final absolute beat timeline and bounded for evaluation. Individual notes may have different starts/durations inside that span. Clipping the final repetition or render range never compresses the full envelope duration.

An Instance generates a fresh source descriptor. Repetition forks descriptors once per copied group. Ordinary note copies within a source group keep sharing its descriptor; group repetition remaps all members consistently. Canonical Machine IDs, timestamps and numeric p1 values cannot substitute for occurrence identity.

### Compiled resources

The finalizer groups surviving self-bound notes, samples/clips their occurrence envelope and allocates one private BSB, parameter set and string-channel set per group. It binds the final instrument number in each member note and associates the instrument with its Track. It allocates nothing for a group whose notes were removed or retargeted.

Global sections, UDOs and existing always-on scheduling are emitted once per allocated private instrument using existing lifetimes. The Machine occurrence boundary does not newly clip imported always-on text. Global `<INSTR_ID>`/`<INSTR_NAME>` use the allocated instrument identity. Track association controls routing only.

All these values live in render snapshots and CompileData. They are excluded from XML, presets, library records and history mementos. Their lifetime ends with compilation/performance teardown.

## State transitions and validation

| Operation                       | Accepted result                                                                           | Failure rule                                                                                                                     |
| ------------------------------- | ----------------------------------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------- |
| New Machine                     | AUDIO, retained SCRIPT/PYTHON source, default shared controls                             | Existing creation history transaction                                                                                            |
| Legacy Sound load               | AUDIO, original content/identities                                                        | Reject malformed/conflicting legacy shapes before conversion                                                                     |
| Legacy ObjectBuilder load       | SCORE/SCRIPT, original language and content                                               | Preserve existing historical validation and defaults                                                                             |
| Change output                   | AUDIO, SCORE or BOTH; retain all source/template content and make timing valid atomically | Reject reserved-name conflict in BOTH or incompatible referenced Live placement; dynamic self errors are diagnosed at generation |
| Change custom score source      | Retain output selection and inactive sources                                              | Reject unsupported source kind/language before mutation; source changes never silently enable a path                             |
| Change a shared library Machine | All Instances reference updated authored data                                             | Validate every dependent placement before committing                                                                             |
| Duplicate                       | Fresh authored identities with repaired internal references                               | No mutable aliases to original XML or model                                                                                      |
| Preview                         | Disposable candidate with isolated runtimes/resources                                     | Cancellation restores committed canonical/runtime state                                                                          |

Self markers in dynamic scripts cannot always be validated statically. A SCORE script may be saved as valid authored text and must fail with a generation diagnostic if its output contains unresolved self targeting. Switching to SCORE must not strip or retarget such notes. A failed preview or render does not discard that source.

No new state store, Java protocol payload, engine protocol message or legacy timing flag is introduced.
