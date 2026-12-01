# Machine XML and Resource Acceptance Contract

## Canonical shape

The canonical SoundObject type is `blue.soundObject.Machine`, a TypeScript Blue extension. The exact short alias `Machine` is also readable. Arbitrary package-prefix aliases are rejected. Existing owning library/reference-envelope metadata is consumed at its established boundary before the model is validated.

```xml
<soundObject type="blue.soundObject.Machine">
  <!-- existing supported basic SoundObject fields -->
  <outputMode>AUDIO</outputMode>
  <instrument type="blue.orchestra.BlueSynthBuilder" editEnabled="true">
    <!-- existing validated BSB schema, including its one interface/preset/parameter owner -->
  </instrument>
  <scoreGeneration mode="SCRIPT" languageType="PYTHON">
    <code></code>
    <noteText></noteText>
    <commandLine></commandLine>
  </scoreGeneration>
  <comment></comment>
</soundObject>
```

The example omits the detailed existing basic fields and BSB members for readability. Their current loaders and diagnostics remain authoritative. Machine serialization reads typed authored timing independently of effective AUDIO/legacy-adapter getters. Existing getBasicXML omission under NOT_SUPPORTED must not discard retained time behavior or repeat point. The canonical writer uses existing element ordering/number formatting within those subtrees and writes the Machine-specific fields in the order shown.

`outputMode`, `instrument`, `scoreGeneration` and outer `comment` are each required exactly once in canonical Machine input. outputMode is exactly AUDIO, SCORE or BOTH. scoreGeneration requires one mode attribute (CSOUND_SCORE or SCRIPT), one supported languageType attribute, and exactly one each of code, noteText and commandLine. Empty text is valid. Unknown attributes, extra children, duplicate members and invalid enums are rejected.

AUDIO derives automatic single-note playback; it does not execute the retained scoreGeneration source. SCORE/BOTH activate scoreGeneration, with private self targeting available only in BOTH. SCRIPT requires one of the four existing languages. CSOUND_SCORE accepts authored note text through the documented note-text grammar. Inactive code and command fields remain readable and saveable even without a runtime. The template is present in SCORE so output changes can retain content. All three outputs and both source kinds are valid together; selecting a source cannot silently change outputMode.

No redundant instrumentEnabled/scoreEnabled fields or SINGLE_NOTE source mode are serialized. Those belonged to the unimplemented earlier design and have no historical input compatibility contract. Nested BSB enabled metadata remains preserved independently.

The root does not also accept graphicInterface, presetGroup, parameterList, isExternal or legacy instrumentText alongside canonical members. Legacy types are accepted through their own schemas, not by mixing both shapes into one reader.

## Legacy mappings

| Input type                                     | Validated fields                                                                                                      | Canonical mapping                                                                                                                                                                          |
| ---------------------------------------------- | --------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| Sound / blue.soundObject.Sound                 | Current Sound shape, plain historical instrumentText or nested BSB                                                    | AUDIO, retained empty SCRIPT/PYTHON source, outer comment and complete supported template. Keep nested BSB enabled metadata independently.                                                 |
| ObjectBuilder / blue.soundObject.ObjectBuilder | Code, commandLine, graphicInterface, presetGroup, editEnabled, comment, languageType and supported historical members | SCORE/SCRIPT. Move the interface/presets into the sole template without changing their IDs. Map top-level editEnabled to template authoring lock and preserve its independent layout lock. |

The old concrete readers own historical defaults and conflict diagnostics. For Sound, competing plain and nested representations must be equivalent under the existing rule. For ObjectBuilder, isExternal and languageType must agree. Only the already-supported historical Python syntax hint is safely warned/normalized. For BSB, simultaneous parameterList and bsbParameterList remain a conflict.

Existing library positional-ID normalization and project graph migrations retain their current scope and ordering. The owner of Sound/ObjectBuilder-to-Machine conversion is shared SoundObject resource dispatch, after concrete acceptance and before an object is returned or bound into the reference map. The public legacy constructor/read adapters reuse that mapping.

## Losslessness and idempotence

Preserve supported basic fields, original time bases, all code/comment whitespace, BSB metadata and distinct locks, controls, presets, parameter entries, exact decimal resolution and existing identities. BSB access/copy must retain accepted unmatched parameters. Conversion cannot depend on ordinary duplication which regenerates IDs.

ObjectBuilder parameters absent from its old schema may be created once from controls using existing model rules. Keep their new IDs on save/reload. This must not replace literal script substitutions with automation variable names or activate runtime automation unexpectedly.

Loading canonical output again does not create another template, regenerate IDs, duplicate parameters/presets or change source text. Supported old resource → Machine → canonical save → reload → history copy → save is the required composition sequence.

## Entry points and atomic publication

Project scores, SoundObjectLibrary, standalone files, generic resource loading, unified library payloads, clipboard/drag insertion, BlueShare imports, frozen originals and LiveData nested objects all use the same acceptance path. Inputs require no enclosing BlueData or project version.

The Unified Library repository upgrades existing SQLite databases at startup through ordered migrations tracked by `PRAGMA user_version`. The version 1 to 2 migration reclassifies supported SoundObject rows containing a legacy Sound or ObjectBuilder, including nested objects, through the shared resource loader. It updates the stored type, preview, and canonical content hash when the projection changes. XML, raw hashes, node revisions, identities, and import provenance are preserved. Unrelated rows and rejected payloads retain their previous contents. The write transaction commits the new version and metadata together, so a failed upgrade can be retried on reopen.

Publish the accepted graph only after all resource conversion and reference validation succeeds. Failed acceptance leaves active documents, libraries and source files unchanged. Diagnostics identify source, element path, offending member/value, severity and recovery. Runtime absence is not an XML rejection.

Canonical exports are TypeScript Machine resources. Java cannot be assumed to load them. A destination explicitly requiring Java-compatible resources must receive an unsupported-format diagnostic through the existing export capability policy, with no silent stripping or hybrid downgrade. Incoming supported Java/BlueShare resources remain supported.

## Required contract tests

- Both legacy type spellings and canonical type/short alias.
- Plain/nested Sound forms, old and modern ObjectBuilder language fields, missing documented legacy defaults and all current conflict cases.
- Differing outer/inner names and comments, BSB authoring/layout locks, nested enabled=false, unmatched parameters, bank/XY mappings and exact resolution.
- Shared library references, explicit/positional IDs, frozen and standalone roots, cycle rejection and composed project migrations.
- Canonical idempotence, history copy identity, deliberate duplication identity and no mutable XML aliases.
- BOTH/SCRIPT with REPEAT and a repeat point → AUDIO → canonical save/reload → BOTH retains its source and timing settings. Deprecated Sound adapter serialization also retains accepted authored timing.
- AUDIO/SCORE/BOTH each round-trip independently of CSOUND_SCORE/SCRIPT and retained language. Inactive source/template content, whitespace and identities survive output changes.
- Unexpected elements, attributes, duplicate children and meaningful invalid values fail before publication.
