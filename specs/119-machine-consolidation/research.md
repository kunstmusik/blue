# Machine Consolidation Research

**Date**: 2026-11-04

**Repository baseline**: `8c88872e`

**Java reference**: `3ca3f40579c48a023299a68130d8ab6b9e950974`

## Scope and evidence

The input was the owner's local `.tmp-research/MACHINES_PLAN.md` and the decisions in this chat. That file remains in the original checkout's ignored research directory. The maintained decisions needed for implementation are recorded here and in the spec. Read-only research covered serialization and historical Java writers separately from generation, occurrence grouping and host workflows.

The current baseline already includes the November 1 fixes for deferred Sound resources, Instance envelopes, UDO/table finalization, Track ID separation, Python metadata, CLI preparation and Java-backed compilation. Earlier research statements describing eager instrument allocation or missing Java support are superseded by the current source.

## 1. Canonical authored template

**Decision** — Machine always owns one existing BlueSynthBuilder template. One outputMode enum (AUDIO, SCORE, BOTH) controls activation independently of the retained custom source kind (CSOUND_SCORE or SCRIPT) and language. Shared interface, presets, local parameters and instrument content have one owner.

The owner's 2026-11-04 follow-up makes the output choices explicit. AUDIO preserves Sound's automatic duration note and skips custom generation. SCORE preserves ObjectBuilder's ordinary/Track-targeted generator and skips private instrument emission. BOTH runs custom generation with per-note self or ordinary destinations and no automatic duration note. The owner selected generator-controlled triggering for BOTH. Additional trigger policies and multiple embedded instruments are deferred.

These decisions replace the earlier unimplemented instrumentEnabled plus SINGLE_NOTE source proposal. Derive activation capabilities from outputMode rather than storing redundant flags. Existing clip mute remains independent. Source selection cannot implicitly change output, and all inactive source/template content remains authored data. BOTH with only ordinary or empty output allocates no private resources; there is no fallback automatic note.

**Rationale** — Sound already has a full BSB; ObjectBuilder already has its interface and presets. Delegation to one template removes duplicated state and retains disabled content when modes change.

**Alternatives considered** — A Machine-root interface plus a second interface in its optional BSB permits disagreement. Separate Sound/ObjectBuilder models beneath a renamed editor preserve the conceptual split and duplicate behavior. Extracting a broad generator framework creates an unnecessary interface.

**Preservation details** — Machine comment is separate from embedded BSB name/comment. BSB authoring `editEnabled` and graphic-interface layout `editEnabled` are distinct persisted flags. Nested BSB `enabled` is instrument metadata, and must not determine Machine outputMode. Current Sound still registers its BSB when that nested value is false.

Sources include `packages/blue-data/src/instruments/blue-synth-builder.ts`, `sound-objects/{sound,object-builder}.ts` and the corresponding Java classes.

## 2. Historical XML and ingress ownership

**Decision** — Concrete legacy readers first validate the known historical shape. Shared SoundObject dispatch converts the accepted value to Machine before publishing it or recording reference identities. Canonical Machine XML has one nested BSB and one score-generation declaration. No project-version-dependent resource conversion is introduced.

**Rationale** — Standalone and library resources do not reliably carry a project version. Current entry points already converge on `loadSoundObjectFromXML` or `readResourceXml`.

| Accepted form                               | Writer/loader evidence                                                                                                                                               | Mapping                                                                                                       |
| ------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------- |
| Sound plain `instrumentText`                | Java commit `2631a9511b76323f0e3c6f3cb6b4bb95687ec067`, 2016-07-06, replaces the preceding writer's plain text with BSB. Current loader names pre-2.6 compatibility. | Existing Sound reader produces the BSB template; select AUDIO with retained empty SCRIPT/PYTHON source.       |
| Sound nested BSB instrument                 | Same commit and current writer at the Java reference revision.                                                                                                       | Preserve supported subtree and identities unchanged.                                                          |
| ObjectBuilder `isExternal` and `syntaxType` | Parent of `e5f762edafca0173a1504a87f3b3b57cecf65596`, 2017-10-12, writes both. Current loader retains pre-2.7.2 `isExternal`.                                        | Preserve current PYTHON/EXTERNAL mapping and existing warning for redundant supported Python syntax metadata. |
| ObjectBuilder `languageType`                | `e5f762ed…` introduces PYTHON, JAVASCRIPT, CLOJURE and EXTERNAL.                                                                                                     | Preserve language, command, code, controls and processing settings; select SCORE/SCRIPT.                      |

Historical source before the Maven migration is under `blue-core/src/blue/soundObject/`. Current source is under `blue-core/src/main/java/blue/soundObject/`.

Direct sources are [Sound](https://github.com/kunstmusik/blue/blob/3ca3f40579c48a023299a68130d8ab6b9e950974/blue-core/src/main/java/blue/soundObject/Sound.java), [ObjectBuilder](https://github.com/kunstmusik/blue/blob/3ca3f40579c48a023299a68130d8ab6b9e950974/blue-core/src/main/java/blue/soundObject/ObjectBuilder.java), [Sound BSB transition](https://github.com/kunstmusik/blue/commit/2631a9511b76323f0e3c6f3cb6b4bb95687ec067) and [ObjectBuilder language transition](https://github.com/kunstmusik/blue/commit/e5f762edafca0173a1504a87f3b3b57cecf65596).

Relevant current routes include `resource-xml-policy.ts`, `sound-object-library.ts`, `libraries/library-payload-adapters.ts`, frozen originals and Live objects, and the app's unified-library editor/import adapters. The finite XML allowlist and reader registry both need Machine. Library loading must register exactly the converted object, retaining explicit and supported positional reference IDs and existing cycle detection.

Java independent roots include `ImportSoundObjectAction.java` using `ObjectUtilities.loadFromXML`, `SoundObjectLibrary`, and BlueShare `SoundObjectExportPane.java` and its remote import path. These confirm that class-local acceptance must work without BlueData.

**Alternatives considered** — A project-only migrator leaves independent imports broken. Converting after reference publication leaves Instances pointing at stale objects. Unknown XML bags and last-value-wins merging violate existing contracts.

## 3. BSB copy prerequisite

**Decision** — Accepted BSB parameter entries remain authoritative through conversion, parameter access, history copy and save. Synchronization can add missing widget parameters; it cannot silently remove accepted unmatched entries. An explicit widget deletion can remove its identified owned parameter mappings as part of the same history patch.

**Rationale** — `BlueSynthBuilder.loadFromXML` retains loaded entries, but `syncParametersFromWidgets` currently rebuilds the list from widget-backed names. `getParameters` and the copy constructor reach that synchronization. A superficial deep copy during migration could discard supported data.

Verify unmatched loaded parameters, bank and XY component names, exact decimal resolution and automation on controls whose automationAllowed flag is false. Preserve current conflict rejection for `parameterList` versus `bsbParameterList`. Imported ObjectBuilder controls can receive new parameter identities once on conversion; previously authored identities must not be regenerated. Subsequent save/reload persists the new identities. Actual user duplication still creates fresh identities through the existing copy mode.

**Alternatives considered** — Treating every current deepCopy as preservation is unsafe. Retaining raw XML beside the model would create shadow state. Rejecting all existing unmatched parameters would unnecessarily narrow supported input.

The current basic writer omits timing/repeat fields when getTimeBehavior returns NOT_SUPPORTED. Canonical Machine serialization and history must use a typed view of the stored authored fields, independently of legacy Sound/effective AUDIO getters. This preserves inactive settings across output switches and avoids raw-value shadow state. Add the BOTH/SCRIPT(REPEAT + repeatPoint) → AUDIO → save/reload → BOTH regression, plus a legacy Sound adapter case.

## 4. Explicit self targeting

**Decision** — Recognize `[-]<MACHINE_ID>[.digits]` only in the generated p1 token after literal widget substitution and script execution. Attach explicit self intent before replacing it with a reserved numeric surrogate used by existing processors. Preserve ordinary numeric, fractional, negative and named targets.

Reserve widget objectName `MACHINE_ID` in BOTH. AUDIO does not use this custom score token, so importing a Sound with that widget name remains valid. Existing SCORE resources with that widget name keep literal substitution. A conflicting change to BOTH is rejected until the name is changed through history. A SCORE Machine emitting an unresolved self target fails explicitly.

Per-note destinations already support the owner's requested generator configuration: self-only output drives the embedded instrument, ordinary-only output retains ObjectBuilder behavior, and mixed output does both within one passage. Apply the contract to authored note text and all four script languages. Explain both forms in the Score view rather than adding an implicit whole-generator p1 rewrite.

**Rationale** — Inferring self from i1 or from equality to the reserved number changes authored ordinary notes. Replacing tokens throughout source code also corrupts quoted program data or other pfields.

A processor changing the integral p1 component removes the private binding. Sign and fraction changes can retain it. An ordinary note can never acquire self ownership merely by matching a numeric surrogate. Reuse `replaceTrackInstrumentP1` for final numeric rebinding.

**Alternatives considered** — Implicit i1 binding breaks legacy generators. Numeric-equality inference is ambiguous. A separate wire protocol to Java for self targeting is unnecessary because the score text can carry the marker.

## 5. Grouped occurrence resources

**Decision** — Extend the existing deferred lifecycle with a render-only occurrence identity shared by self notes from one hybrid source. Group at finalization and allocate one private BSB and parameter set for each surviving group. Fork identities once per repetition using a group remapping table.

**Rationale** — Current `SoundOccurrence` is attached per note, `Note.setStartTime` shifts that note's envelope, and `finalizeSoundInstruments` allocates a BSB for each note. Applying it directly to a hybrid would produce three instruments and three independently restarted envelopes for three notes.

Batch placement and scaling transform each shared descriptor once. Both repetition branches, including the individual-note final branch of REPEAT_CLASSIC, fork groups consistently. Two Instances get different identities even if they share a template, time and reserved numeric properties. Do not infer identity from those values.

A hybrid's individual p2/p3 edits operate inside its clip envelope. AUDIO preserves the current Sound follow-note behavior. This distinction derives from outputMode and is transient; it is not a compatibility switch.

Define the source envelope span before Machine-local time behavior. AUDIO uses authored duration. Hybrid NONE uses authored duration and holds endpoints for generated tails. Hybrid SCALE, REPEAT and REPEAT_CLASSIC use the processed source batch objective span before time behavior, then apply the existing placement and repetition order. A shorter repeatPoint clips the window without compressing the full curve. Processors execute before the time-behavior operation, with source span measured from their resulting source batch for those modes. Empty or nonpositive spans with no surviving self notes allocate nothing. Invalid timing is an explicit generation error.

Sources include `sound-occurrences.ts`, `note.ts`, `utilities/score.ts`, `instance.ts`, `poly-object.ts`, and `python-processor.ts`. Python metadata IDs must preserve group identity across copy/reorder/filter and preserve the single-note versus hybrid timing rules. Rendering still finalizes after the outermost score processor, before collecting private UDOs and automation.

**Alternatives considered** — Per-note resources lose clip semantics. Per-prototype resources make overlapping placements interfere. Reevaluating a script to discover range bounds or repeated durations changes stateful/random output and violates the one-execution rule.

## 6. Track, runtime and Live Space behavior

**Decision** — Mark self notes as preserve and ordinary notes as assignable before Track/Instance processing. Use a propagated Machine descriptor with explicit per-note metadata. Track ID selects mixer association; private instrument ID controls substitutions in orchestra, global sections and own notes.

Only active generation language and active processor chains require Java. AUDIO does not execute the retained generator or Machine-local processor chain. SCORE does not compile the retained private instrument, global sections, UDOs, always-on text or local automation. These inactive fields remain saveable and do not themselves demand a runtime. Reuse existing CLI and desktop initialization, project sessions, external execution and audio preflight. Synchronous Machine generation must throw when execution requires Java instead of returning a silent empty list.

SCORE Live Machines retain ObjectBuilder behavior, including while retaining an inactive private template. AUDIO/BOTH Live Machines remain ineligible until a separate resource-installation feature. Validate actual state through Instance and library references on every load, insertion and output mutation, including editing a library object already referenced from Live bins. Use the existing export capability checks when a destination demands Java-readable XML, with explicit failure rather than a lossy downgrade.

Sources include `runtime-policy.ts`, `score-generation-options.ts`, `score/track/track.ts`, app `score-object-test.ts`, `contract.ts` and `patch-mixer-bluelive.ts`, `live/blue-live-trigger.ts`, and unified-library export adapters.

**Alternatives considered** — A class-name allowlist cannot distinguish score-only and private Machines. Enabling private machines in Live with only score injection produces notes whose instruments are absent.

## 7. Public constructors and editor seam

**Decision** — Keep deprecated Sound and ObjectBuilder constructor/method adapters over canonical Machine storage. Preserve their distinct defaults and public method results. They serialize as Machine. Shared registry loads return Machine; public legacy readers may wrap validated canonical state in the matching thin adapter where required for source compatibility. No duplicate parser or authored fields.

Use one typed Machine editor payload and patch union, with outputMode independent of custom source/language. Reuse BSBInterfaceEditor, the private instrument editor views, selected code editor, preset operations, normalized curve controls and existing test action. Keep Score and Instrument separate named tabs, explain self/ordinary target forms, and preserve machine comments separately from nested instrument metadata. Remove duplicate production editor paths after validation.

Sources include app `editor-registry.tsx`, `SoundEditor.tsx`, `ObjectBuilderScoreObjectEditor.tsx`, project-editor `snapshot-score.ts`, `patch-score.ts`, `identity.ts` and resource `editor-adapters.ts`. Freeze already stores a copied original and renders a disposable project; preserve that route and update classification.

**Alternatives considered** — Aliasing both exported constructor names directly to Machine changes ObjectBuilder's default behavior. A second document bridge or runtime manager duplicates ownership.

## 8. Validation, provenance and remaining uncertainty

The spec acceptance inventory and quickstart identify exact correctness work. Existing per-occurrence tests remain regression requirements, extended for shared hybrid groups. Local `partikkel_sound.blue` and Java CSD are supplemental evidence; CI must use original self-contained fixtures. Supplied example artifacts retain their existing GPL and file-specific notices and stay in their current scope.

The design uses original code within the existing MIT data/CLI and GPL app scopes. Java GPL source and history were read as behavioral/format evidence only. No Java source translation, new dependency, bundled example redistribution or native protocol change is planned. Runtime Java remains in its existing separately distributed scope.

No design question remains unresolved. Implementation evidence, native Windows execution and any opt-in performance observations remain future acceptance work. This plan does not claim those runs have already passed.

## Implementation setup license review

Reviewed `LICENSING.md`, data and CLI license texts and third-party notices, app and example notices, package metadata, and representative affected file headers before implementation. The existing MIT data/CLI and GPL app scopes remain as described above. No external source, dependency, generated asset or example is being incorporated by this setup work; Java GPL sources remain behavioral evidence only. Any later incorporation requires its own scope and provenance check.
