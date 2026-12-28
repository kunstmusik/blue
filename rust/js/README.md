# @blue/project-wasm

This private ESM wrapper accepts initialized Blue WASM bindings. It has no runtime dependencies and bundles neither WASM nor a script engine. Existing TypeScript consumers keep their current implementation. Use a modern browser or Node 22+ with `AbortSignal.any`.

## Open a document

With the generated Node bindings, run the following from this directory in an ESM application. The application supplies `xml`. In a browser, serve the web bindings and their matching WASM, import the web module as a namespace, then `await bindings.default()` before constructing a project.

```js
import { BlueProject } from './index.mjs';
import bindings from '../target/node/blue_data_wasm.js';

const project = new BlueProject(bindings);
try {
  const report = project.load(xml, 'song.blue', crypto.randomUUID());
  if (!report.ok) throw new Error(JSON.stringify(report.diagnostics));
  console.log(project.inspect().title);
  const undo = project.applyPatch(project.patch(null, { title: 'Study' }));
  const redo = project.applyPatch(undo);
  project.applyPatch(redo);
  const saved = project.saveXml();
  const csd = await project.compile({ disk: true });
} finally {
  project.close();
}
```

Use `instrumentTargets()` for detached snapshots in arrangement order. Each entry includes the assignment’s `arrangementId`, `enabled` flag and stable document-local `id`, plus its instrument name and class. GenericInstrument and BlueSynthBuilder entries have editable `text`, `comment`, `globalOrc` and `globalSco` strings and read-only `udoCode` for inspection. Entries for other instrument classes report `null` for these fields. A BlueSynthBuilder also exposes `alwaysOn`, including an empty string.

Pass the stable ID in `project.patch(null, { instrument: { target: id, text } })`. Omit `comment`, `globalOrc`, `globalSco` and `alwaysOn` or pass `null` to retain their current values. To edit a score in the same transaction, supply its target in place of `null` and include `scoreText` alongside `instrument`. Apply with `applyPatch()` and keep the returned inverse for undo at its expected revision.

Use `applyArrangement({ document, revision, op })` to add a GenericInstrument, change an assignment’s enabled state, renumber, rename, remove or paste. Capture `document` and `revision` with `patch(null, {})`. Use stable IDs in `op.target` and `op.insertAfter`. Renumbering preserves the stable ID. Use `copyInstrument(target)` to capture a GenericInstrument with its authored opcodes. Paste allocates a fresh assignment ID and stable target and accepts an optional insertion anchor. The arrangement method returns `{ target, action }` for a commit or `null` when unchanged. Rejected and unchanged commands preserve the revision and pending compilation.

### Project UDOs

Use `projectOpcodeState()` to read the detached project UDO list in authored order. Each row has an opaque `id`, name, style, output types, active input declaration, code and comments. Overloads have distinct IDs. Pass the captured `document`, `revision` and row `id` to `applyProjectOpcode({ document, revision, id, code?, comments? })`. Supply at least one text field. Omit a field to retain it or use an empty string to clear it. Code and comments preserve whitespace. A commit returns `true` and cancels pending compilation. Identical edits return `false`, and malformed or stale requests throw. Both leave the revision and pending compilation intact. Read a fresh snapshot after a change or reload.

Use `applyProjectOpcodeDefinition({ document, revision, edit })` to author the list. Read the document, revision and stable IDs from `projectOpcodeState()`.

| `edit.kind`  | Fields and behavior                                                                                                                                                |
| ------------ | ------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| `add`        | Optional `style` (`MODERN` by default). Insert after the optional `after` target, or append.                                                                       |
| `edit`       | Target `id` and one or more of `name`, `inputs`, `outTypes`, `code` and `comments`. The fields commit together. `inputs` describes the existing declaration style. |
| `convert`    | Target `id` and destination `style`. Retains the callable signature and target ID.                                                                                 |
| `duplicate`  | Target `id`. Insert a copy with a new name and ID immediately after the source.                                                                                    |
| `move`       | Target `id` and final zero-based slot `to`. The definition keeps its ID.                                                                                           |
| `moveMany`   | A dense array of distinct row `ids` and `direction` (`up` or `down`). Shift one row in authored order, with no change at the boundary.                             |
| `removeMany` | A dense array of distinct row `ids`. Check callers against the complete surviving list.                                                                            |
| `remove`     | Target `id`.                                                                                                                                                       |

A committed command returns `true` and cancels pending compilation. No-ops return `false`. Rejected requests throw. Both leave the revision and pending compilation intact. Refresh the snapshot after a commit.

Use `formatProjectOpcodeSource({ name, style, outTypes, inputs, code })` to format a detached draft as Csound source. Pass all five fields, including empty strings when applicable. Use `CLASSIC` or `MODERN` for `style`. This uses the CSD declaration formatter and leaves project state and pending compilation intact. Conversion is a separate command and rejects a change that would lose authored information such as a default argument.

### UDO exchange

Import the standalone helpers `parseOpcodeXml(bindings, xml)` or `parseCsoundOpcodes(bindings, source)` from the JS package. They return a detached definition or an ordered list and throw if parsing fails. Use `writeOpcodeXml(bindings, definition)` for lossless Blue UDO exchange. Use `formatOpcodeDefinitionSource(bindings, definition)` for a Csound declaration. Each definition carries its name, style, output types, active input declaration, code and comments.

To import or paste, use `{ kind: 'insert', definitions, after? }` with the current owner and revision. Use document-local `after` to insert after that row or omit it to append. The entire list commits together and receives fresh keys. Identical callable signatures are rejected. When an effect batch refers to a UDO created by an earlier insert in the same batch, use `effect-opcode@<edit index>:<row offset>`. Both indexes are zero-based. Use the committed snapshot for actual definition IDs after the batch.

### Instrument UDOs

Use `instrumentOpcodeState(target)` for a GenericInstrument or BlueSynthBuilder assignment. Get the stable assignment `target` from `instrumentTargets()`. Submit its document, revision and local UDO key through `applyArrangement({ document, revision, op: { type: 'opcode', target, edit } })`. The `edit` variants match project definition edits. Read the current list after each commit. A commit returns `{ target, action: 'opcode' }` and cancels pending compilation. Identical edits return `null`. The definition key stays with the assignment across renumbering. A pasted instrument receives independent definition keys.

### Effect UDOs

Use `effectOpcodeState(target)` to read the local UDO list of a mixer effect. Get the effect entry key from `mixerSnapshot()` and the document, revision and local definition IDs from the effect's UDO snapshot. Submit `{ type: 'opcode', edit }` inside the `edits` array of an `editEffect` Mixer operation. The same batch can include definition and widget changes. It commits once or rejects as a whole. To address a definition created earlier in the same batch by add or duplicate, use `effect-opcode@<index>` in `id` or `after`. The zero-based index counts every effect edit, including definition and widget changes. Read the committed snapshot for the new stable ID. Batch handles expire with that batch. A no-op returns `false`. Rejected and unchanged batches preserve pending compilation.

### Other project edits

Use `bsbInterface(target)` to inspect a BlueSynthBuilder by its stable assignment ID. The snapshot includes nested widgets, bound parameter IDs and fixed values, available Subchannels and authored presets. Use widget or preset IDs from that snapshot when editing. For example, submit a changed knob value with the current document and revision.

```js
const { document, revision } = project.patch(null, {});
project.applyArrangement({
  document,
  revision,
  op: { type: 'bsb', target, edit: { type: 'setValue', widget, value: 0.75 } },
});
```

Use `{ type: 'setX', widget, value }` or `{ type: 'setY', widget, value }` for a single XY axis. A paired `{ type: 'setXy', widget, x, y }` edit writes both bindings. Use the single-axis form when the other coordinate must retain an independent fixed value or automation curve.

Use `{ type: 'recall', preset }` as the edit to recall a preset in one operation. Reads and no-ops leave pending compilation intact. A successful edit returns `{ target, action: 'bsb' }`, invalidates pending compilation and is reflected in the next compile or save. A new load requires a fresh assignment target and revision.

Design operations use the same `bsb` envelope. Read `grid` and `widgets` from `bsbInterface(target)`. Use `addWidget` with an unused ID and an optional parent group, `moveWidgets` with one sibling list, `resize` for stored dimensions or `resizeFrom` to move the origin in the same edit. `setGrid`, `setProperty`, `renameWidget` and `removeWidgets` validate their typed payloads before publication. Keep the authored dimensions separate from the visual bounds of controls, labels and nested groups. Resolve references before removing or renaming a linked control.

Use `makeGroup` and `breakGroup` to reparent controls with one history entry. Call `copyBsbWidgets(target, widgetIds)` to take a detached snapshot. Supply that string unchanged to `pasteWidgets` as `xml`, with the destination `parent`, local `x` and `y` and a fresh `seed`. Copies get independent parameters, widget IDs, slider members and choices. Automation curves and preset settings stay with the source. Conflicting references and unavailable Subchannels are rejected.

Read the ordered `presetTree` from `bsbInterface(target)`. Paths index each node's combined `children` array in the current revision, starting with `[]` for the root. Folder names may repeat. Use `{ type: 'presets', edit: { kind: 'addPreset', parent: [], name: 'Soft', id } }` with a fresh ID to capture the current settings. Move uses a destination index from before removal. Refresh the tree after each edit. `exportBsbPreset(target, path)` returns standalone XML. Use `{ kind: 'import', parent, xml, seed }` with a fresh seed to insert a copy with independent IDs. The host owns file access.

Use `automationSnapshot()` for the authored layer order and parameters. Choose a current layer and an eligible parameter in scope, then call `project.applyAutomation({ document, revision, layer: row.id, op: { type: 'assign', owner: parameter.owner, id: parameter.id, enable: true } })` with the snapshot's document and revision. Reload the snapshot after a change. `assign` moves an existing reference and assigns a destination color. `move` requires the source layer ID in `from` and preserves color. `select`, `color` (packed RGB) and `remove` require both owner and parameter ID. `clear` and `cleanup` take only the type and apply to the addressed layer. Cleanup removes missing references and leaves disabled owners intact. Removal retains the curve. A no-op returns false and a stale or invalid request throws.

Use `mixerSnapshot()` for the ordered channel and insert lists. Pass a current `{ document, revision, op }` to `applyMixer()`. Entry IDs belong to a single document. `moveEntry` stays on the same channel and takes a `pre` or `post` insertion slot counted before removing the selected entry. Use `moveEntryTo` with the destination `channel` ID, `tap`, `index` and original `target` entry ID to move an effect or Send within or between strips. It uses the same slot convention and preserves the entry and automation identities. A successful change invalidates compiled output. Refresh the snapshot after edits, undo, redo and load. Use `{ type: 'setMetersEnabled', enabled }` and `{ type: 'setMeterProfile', profile }` to edit the saved preferences independently. The snapshot includes `metersEnabled`, `meterProfile` and the authored realtime `outputChannels`. The host decides when to request meter bindings through `compileWithBindings`.

Send entries include a `send` view with the destination key, routing issue, authored amount, parameter ID and automation ownership. Read eligible destinations once per owner from `channel.outputChoices`. Use `addSend` with an owner, tap and destination key, and `setSendDestination` to retarget an entry. `setSendAmount` accepts a finite linear amount from 0 through 1 on a manually controlled send. `mixerSendMoveChoices(entryId)` reports eligible owners and unavailable reasons for `moveSend`, which preserves the entry and parameter IDs. `duplicateSend` and `pasteSend` allocate new IDs and preserve the authored amount and inactive curve. Obtain a project-scoped transfer from `copySend(entryId)`. A transfer follows a renamed Subchannel by its key and becomes stale if that Subchannel is deleted.

Create a project effect with `{ type: 'addEffect', channel, tap, edits }`. Duplicate an insert with `{ type: 'duplicateEffect', target }`. For a transfer within the same open project, use `effect = project.copyEffect(target)` and `{ type: 'pasteEffect', channel, tap, after, effect }`. `after` must be an entry ID in that destination chain. Omit it or use `null` to append. To insert immediately before any existing entry, use `{ type: 'pasteEffectBefore', channel, tap, before, effect }` with its required destination entry ID. Reloading invalidates transfers. Each insertion creates new entry and binding identities.

To paste a chain segment in one revision, pass `{ type: 'pasteChainEntries', channel, tap, after, entries }` to the same Mixer patch as its `op`. Use a nonempty array in execution order, for example `[{ type: 'effect', effect: project.copyEffect(effectId) }, { type: 'send', send: project.copySend(sendId) }]`. Omit `after` or pass `null` to append. Each occurrence is an independent copy. An invalid anchor or transfer rejects the entire edit.

For routing, each strip reports its saved `output` name, resolved `outputTarget` key and `outputIssue`, plus `outputChoices` with destination keys and any rejection reason. Use `{ type: 'setOutput', target: stripId, destination: destinationId }` to assign an output. Add a Subchannel with `addSubchannel` and discover its key in the refreshed snapshot. `renameSubchannel` and `removeSubchannel` target that key and update incoming routes atomically. Master has no output chooser.

Read one project effect using `effectSnapshot(entryId)`. The result includes the interface and a read-only `udoCode` preview. Pass `{ type: 'editEffect', target: entryId, edits }` to the mixer patch. The ordered batch accepts full definition fields and widget operations. Author new port counts from 0 through 256. Copy selections with `copyEffectWidgets(entryId, widgetIds)`. Effects have no preset tree. Instrument preset operations, sends and stale keys are rejected. Use the current revision and reload the detached snapshot after a change.

Use `scoreTimeline()` for a detached snapshot of groups, layers and objects. Each object's `kind` is its fully qualified type and `color` is a signed 32-bit integer. Nested PolyObject layers use local beats. Track layers report audio clip counts and pattern layers show each source once. Only GenericScores have a non-null `target`. Match it to a `scoreTargets()` ID for text or pass it to `patch()`. Refresh the snapshot after a successful load.

Supply a fresh ID prefix per load. A failed replacement preserves the last good XML for inspection and recovery. Load valid XML again before compiling. Keep the original input for fallback. The first assignment fields `arrangementId` and `instrumentText` are null if there are no instruments. A title edit works even when `scoreTargets()` is empty. Use `scoreTargets()` for detached snapshots of all timeline GenericScores in depth-first order, including nested PolyObjects. Select by opaque `id` even when names repeat. A successful load replaces the IDs.

The legacy `edit()` returns an unbound `ProjectEdit`. Score text targets the first editable GenericScore each time `edit()` is called, including when applying its inverse. If that phrase has been deleted, applying the inverse can overwrite the next one. Drop legacy inverses after any intervening edit or load.

Capture the revision when a draft starts with `const draft = project.patch(target.id, { scoreText: target.text })`. Update `draft.edit.scoreText` locally, then commit with `const undo = project.applyPatch(draft)`. Use a null target for title-only changes. A successful patch cancels outstanding compilation and returns an inverse for the new revision. Rejected patches preserve pending compilation and document state. Apply the inverse to redo or undo at its expected revision. For a linear history stack, refresh the revision of the next trusted inverse after each undo or redo with `inverse.revision = project.revision()`. Never refresh a pending draft. Clear history on replacement and discard the redo stack after a new commit.

Use `markerState()` to read markers in authored order with their `sourceIndex`, resolved beat, and the project’s snap and marker-row settings. A retained position that cannot be resolved has a null beat. Pass the snapshot’s `document` and `revision` with an `op` to `applyMarker()`. Refresh the snapshot after any document change before starting another edit. The method returns true for a committed change and cancels pending compilation. An identical edit returns false. A rejection throws. Both leave the revision and pending compilation intact.

Use `applyPlacement({ document, revision, target, op })` to move or resize a GenericScore. Read its opaque target from `scoreTimeline()` or `scoreTargets()` and obtain the document and revision from `patch(target, {})` when the edit begins. Pass local Csound beats as `{ type: 'move', start }`, `{ type: 'resizeLeft', start }` or `{ type: 'resizeRight', end }`. A move preserves the authored duration. A resize anchors the opposite edge and retains the authored timing units. A committed change returns true and cancels pending compilation. An identical edit returns false, and a rejection throws. Both preserve the revision and pending compilation.

Use `editableScoreLayers()` to find layers that accept new GenericScores, including empty layers. The paths contain a group and layer index followed by object and layer pairs for nested layers. Get the document and revision from `patch(null, {})` for `applyStructure({ document, revision, op })`. Use `create`, `createPianoRoll`, `createPatternObject` or `createPolyObject` with a stable `layer` key and `start` in local Csound beats. PolyObjects can be placed on sound layers. Tracks also accept GenericScores, PianoRolls and PatternObjects. An edit can be rejected when the layer lacks room for the object's XML.

For GenericScore `duplicate` and `delete`, pass its text `target` from `scoreTimeline()` or `scoreTargets()`. A duplicate is appended to the same layer at the source's end. For `delete` of a PianoRoll, PatternObject or PolyObject pass the object's placement `key` from `keyedScoreTimeline()`. Deleting a PolyObject also deletes its nested layers and objects. A PolyObject with linked automation cannot be deleted.

Score Manager edits use `addGroup` with a `groupType` of `polyObject`, `track` or `patterns` and an insertion `index`. Use `moveGroup`, `renameGroup`, `removeGroup` and `addLayer` with a `group` key. Use `moveLayer` and `removeLayer` with a top-level `layer` key. Read keys from `keyedScoreTimeline()`. Move and add indices are zero-based. Moves use the final index, and `addLayer` uses the insertion index. Track creation can require mixer provisioning. Removal rejects linked structures. A change returns true and cancels pending compilation. A no-op returns false. A rejection throws. Both preserve the revision and pending compilation.

Use `scoreLayerTargets()` for detached layer properties and opaque target IDs, including nested layers and pattern rows. Get the document and revision from `patch(null, {})` when starting an edit. Submit a named `op` through `applyLayer({ document, revision, target: id, op })` to rename a row or change its mute, solo, height or color. Sound layers and tracks support integer heights from 22 through 660 logical pixels and a reset to `defaultHeight`. Pattern rows have a fixed height of 22 and a null `defaultHeight`. Supply a signed or unsigned 32-bit color value. The snapshot reports it as opaque signed ARGB.

`muteSoloAuthority` describes the owner of the projected flags. With event authority, the flags belong to the score layer. With audio authority, they belong to the associated mixer channel. Mute and solo edits on a track with unlinked audio authority throw. A committed edit returns true and cancels pending compilation. An identical edit returns false, and a rejection throws. Both preserve the revision and pending compilation.

Use `keyedScoreTimeline()` for document-local group, row, placement and clip keys. A row exposes `objects` in object-only order and `clips` with authored slots among both item kinds. Clip beat bounds use the project timing context and are null if it cannot resolve the authored timing. Keys survive edits and history within the open document. Reloading the XML assigns new keys.

Use `copyScoreSelection(targets)` to capture compatible SoundObjects on one Score surface. Use the GenericScore target when available and the opaque placement key otherwise. A clipboard containing Instances requires the same `linkedDocument`. This leaves XML, revision and pending compilation intact. Submit `applySelection({ document, revision, op })` with a document and revision from `patch(null, {})`. A move takes `{ type: 'move', moves: [{ target, layer }], delta }` with one delta in local beats and a common displacement between source and destination rows. Remove takes `{ type: 'remove', targets }`. Paste takes `{ type: 'paste', clipboard, layer, start }`, aligning the earliest beat and topmost row to the supplied local beat and destination layer. Read destination IDs from `editableScoreLayers()`.

To measure a selection use `setSubjectiveDurationToObjective` with `targets`. Use `replaceWithBuffer` with `targets` and a single-entry `clipboard` to retain destination timing. Use `pasteAsPolyObject` with a clipboard, layer and start to wrap the copies. `convertToMachine` takes one Python or External placement `target`. Use `copyLibraryInstrument(id)` to capture a detached BSB and supply it as `clipboard` to `pasteBsbAsMachine` with a layer and start.

A committed selection operation returns `{ type, targets }` and cancels pending compilation. The result includes the new placement IDs when `type` is `'added'` (conversion to Machine retains its placement key) and existing IDs when it is `'moved'` or `'removed'`. A no-op returns null. A rejected batch throws and preserves the project and pending compilation. For cut, capture a clipboard and publish it to your UI after the remove succeeds.

Use `scoreObjectPropertiesTargets()` to find placed GenericScores, PolyObjects, PatternObjects and PianoRolls, including nested items. Use the returned placement ID with `scoreObjectProperties(id)` to read a detached snapshot. Start, duration and repeat point report local beats and the authored unit. An absent repeat point is `null`.

Submit `applyScoreObjectProperties({ document, revision, target: id, op })` with the document and revision from `patch(null, {})`. Timing edits use local beats and the requested time base. `SMPTE` input is stored as `TIME`. In Repeat or Repeat Classic, enabling the repeat point uses the authored duration, and disabling it or entering zero clears it. A dormant repeat point survives a behavior change. A committed edit returns true and cancels pending compilation. An identical edit returns false, and a rejected edit throws. Both leave the revision and pending compilation intact.

For a Pattern Layer Group, find the layer key (`row`) and its first object's key (`target`) in `keyedScoreTimeline()`. If the source is a PatternObject, use `patternSourceGrid(row, target)` to read its grid and `applyPatternSourceGrid({ document, revision, row, target, op })` to edit it with the same operations as a placed grid. Both keys must still identify the same source. These calls edit the inner grid and leave the outer trigger cells intact.

Use `patternGridTargets()` to find directly placed PatternObjects. `patternGrid(id)` returns a detached snapshot with the authored dimensions and rows. Each row includes its name, score, mute and solo flags and a string of `0` and `1` step values. Submit `applyPatternGrid({ document, revision, target: id, op })` with the document and revision from `patch(null, {})`. The `setSteps` edit sets one value for all supplied zero-based `{ row, step }` cells. Use `{ type: 'setRowMute', row, muted }`, `{ type: 'setRowName', row, name }` or `{ type: 'setRowScore', row, score }` to edit one zero-based row. Both text edits preserve whitespace. Invalid coordinates or characters forbidden in XML 1.0 reject the entire edit. Only a committed change advances the revision and cancels pending compilation.

Use `{ type: 'addRow' }` to append a row named `pattern` with an empty score and inactive steps. Use `{ type: 'removeRow', row }` to remove a row, or `{ type: 'moveRow', row, to }` to move it to its final zero-based index. `{ type: 'setBeats', beats }` and `{ type: 'setSubdivisions', subdivisions }` accept integers from 1 through 64. Changing beats keeps the existing step prefix and fills new steps with zeroes. Changing subdivisions clears every row's steps. Read a fresh snapshot and revision after each committed edit.

For a PianoRoll directly owned by a Pattern layer, read `patternSourcePianoRoll(row, target)`
using the row and source keys from `keyedScoreTimeline()`. Submit
`applyPatternSourcePianoRoll({ document, revision, row, target, op })` with the same
operations as a placed roll. Each enabled step uses the edited local notes.
Both keys are required, including after a row moves. Nested objects inside
a source cannot be addressed this way.

For a direct Clips bin PianoRoll, read `clipsPianoRoll(slot, target)` with the
`{ sceneId, groupId, trackId }` address and the clip ID from `clipsSnapshot()`.
Submit `applyClipsPianoRoll({ document, revision, slot, target, op })` using
the same snapshot and local note operations as a placed roll. After moving or
replacing a clip, read its new address and ID before editing.

For a direct Blue Live PatternObject, use `blueLivePatternGrid(slot, target)`
and `applyBlueLivePatternGrid({ document, revision, slot, target, op })`.
Use the Live cell ID as target and the same edits as a placed grid.
Preparation reads committed changes even if the cell is disabled and selected explicitly.

For a direct Blue Live PianoRoll, use the cell's `{ column, row }` slot and
object ID from `blueLive()` with `blueLivePianoRoll(slot, target)`. Submit
`applyBlueLivePianoRoll({ document, revision, slot, target, op })` from that
snapshot. Both the slot and ID must still match. Editing a disabled cell leaves
it disabled. To inspect its updated notes without starting playback, call
`prepareBlueLiveTrigger({ kind: 'selected', id: target })`.

Use `pianoRollTargets()` to find directly placed PianoRolls. `pianoRoll(id)` returns the notes in authored order and the roll's pitch and grid settings. Submit `applyPianoRoll({ document, revision, target: id, op })` with a document and revision from `patch(null, {})`. Use `{ type: 'moveNote', index, start, octave, scaleDegree }` to set one note's start in local Csound beats and its pitch, or `{ type: 'resizeNote', index, start, duration }` to set one note's local start and duration together. Use `{ type: 'addNote', start, duration, octave, scaleDegree }` to append one note with the roll's field defaults and inherited template. The local start must be nonnegative, and the duration must advance the end. Use `{ type: 'removeNote', index }` to remove one note. The zero-based index addresses the authored order at the patch revision. A committed edit advances the revision and cancels pending compilation. An unchanged move or resize returns `false`. Invalid requests throw and leave the document and pending compilation intact.

Use `{ type: 'moveNotes', notes }` with named `{ index, start, octave, scaleDegree }` records, or `{ type: 'resizeNotes', notes }` with named `{ index, start, duration }` records. Use `{ type: 'removeNotes', indices }` to remove notes by their indices at the patch revision, in any order. A group requires at least one note and unique indices. All members are validated before the edit takes effect. A group change advances the revision once and cancels pending compilation. An unchanged group returns `false`. Rejections and unchanged groups leave the revision and pending compilation intact.

Use `{ type: 'pasteNotes', notes }` to append a nonempty ordered phrase. Each record requires `start`, `duration`, `octave`, `scaleDegree`, `fieldValues` and `noteTemplate`. Starts and durations are nonnegative and use local Csound beats. Supply `fieldValues` in the destination roll's field-definition order. Use an empty array for all defaults, or a shorter array to use defaults for the remaining fields. Use `noteTemplate: null` to inherit the roll's template. The entire paste commits at one revision or fails without cancelling pending compilation.

Use `{ type: 'setSnap', enabled, value }` to set the local snap toggle and catalog step together. Pass the current toggle when selecting a step and pass the current step when toggling. `snapBeats` is the local interval in Csound beats, or `null` when disabled. Use `{ type: 'setRuler', useGlobalRuler, primaryTimeDisplay, secondaryRulerEnabled, secondaryTimeDisplay }` with `BEATS`, `BBT`, `BBST`, `BBF`, `TIME`, `SMPTE`, `SECONDS` or `FRAME`. The projection retains the local formats while following the project ruler. Read `effectivePrimaryTimeDisplay` and `effectiveSecondaryTimeDisplay` for the resolved rows. A `null` second row means it is disabled. A changed edit cancels pending compilation. An unchanged edit returns `false` and an invalid or stale edit throws.

The piano roll projection also returns `instrumentId`, `scaleName`, `template`, `baseFrequency`, `pchGenerationMethod` and `transposition`. Use `{ type: 'setProperties', instrumentId, template, baseFrequency, pchGenerationMethod, transposition }` to update all five editable values in one operation. Supply a positive finite base frequency, method 0 for Frequency, 1 for PCH or 2 for MIDI, and a signed 32-bit transposition in scale degrees. Scale name and ratios are retained. A roll template that matches an explicit note override is rejected to keep the override intact through reload. A committed edit cancels pending compilation. Rejected or unchanged values leave it active.

Use `{ type: 'importScale', text }` with Scala file contents, or `{ type: 'resetScale' }` for the default 12TET tuning. Both set the base frequency to 261.625565 Hz and retain the notes' authored octaves and degrees. A committed change advances the revision and cancels pending compilation. An identical tuning returns `false`, and invalid text throws. Both leave the revision and pending compilation intact.

The projection's ordered `fieldDefinitions` contain `fieldName`, `fieldType` (`CONTINUOUS` or `DISCRETE`), `minValue`, `maxValue` and `defaultValue`. Pass a complete `definition` to `addField` or `updateField`. Updates and `removeField` take a zero-based `index` at the patch revision. `moveField` takes an `index` and the final zero-based position `to`. New fields initialize every existing note to their default. Updating a default affects future notes. Keep the exact loaded name when editing a legacy field. New or renamed fields must satisfy the current name rules, including the ban on control characters. Templates and instrument IDs retain their original separators. Renaming, reordering and removal preserve the values of surviving fields. Edits that would break a template reference or change an existing value through clamping or rounding throw. Unchanged requests return `false`. Only a committed change cancels pending compilation.

`noteDetails` uses the same indices as `notes`. Each entry contains `noteTemplate` (`null` means inheritance) and `fieldValues` in field-definition order. To edit a single template, use `{ type: 'setNoteTemplate', index, template }`. Supplying an empty string or the exact roll template restores inheritance. To edit one definition on one or more notes, use `{ type: 'setFieldValues', field, values: [{ index, value }] }`. The field and note indices are zero-based at the patch revision. Supply a nonempty batch with distinct note indices and finite values in range. Discrete values must be integers. An unchanged edit returns `false`. A rejected batch preserves every value. Only a committed change advances the revision and cancels pending compilation.

`saveXml()` checks the XML reader limits before returning content for publication. If a large edit exceeds those limits, keep the previous file and reduce the score before retrying.

The caller owns persistence, playback and history. Only `applyPatch()` and `applyTransport()` return public inverses bound to the document and revision. Marker, placement, structure, layer, score object property, pattern grid and piano roll operations return a change flag.

## Interface limits

The [private wrapper](index.d.ts) owns handle lifetime, detached data and cancellation. Raw [WASM Project bindings](../crates/blue-data-wasm/src/project.rs) additionally expose `toRealtimePlaybackCSD`, `toBlueLiveCSD`, `toRuntimeScoreCSD` and `tableNumbers`. Those calls require direct binding lifetime management. The wrapper does not own the desktop undo stack.

`transport()` serializes the patch, markers and score end. Native tempo, ruler and coordinate conversion methods remain in the Rust [transport](../crates/blue-data/src/project/transport.rs). Read snap and marker settings through `markerState()`. See the [operation map](../README.md#editing-commands-and-target-identity) for the contracts at each layer.

## Optional execution

Without a host, compilation uses the synchronous WASM compiler inside an asynchronous API. Projects that require external execution or assets can fail. Only enable trusted capabilities explicitly. A host decides which languages, scripts and resource paths are allowed, enforces execution limits and must stop work on abort.

```js
const csd = await project.compile({
  signal: controller.signal,
  async openSession(signal) {
    const runtime = await createTrustedRuntime(signal);
    return {
      resolve(request, active) {
        if (request.kind !== 'script') throw new Error('Audio unavailable');
        return runtime.evaluate(request, active).then((text) => ({ kind: 'text', text }));
      },
      dispose: () => runtime.close(),
    };
  },
});
```

The application provides `controller` and `createTrustedRuntime`. Keep runtime state within one session. The compiler requests scripts or audio metadata in order. See [the declarations](index.d.ts) for exact shapes. The wrapper sends prior replies back to WASM on each step, so long request sequences incur additional copying.

Each document owns one WASM handle. A successful edit, any replacement attempt, another compile, external abort or close cancels the pending result. Cancellation cannot preempt synchronous WASM. A cancelled caller may see rejection before host cleanup finishes. Late acquisitions are disposed without using the document. Hosts must tolerate disposal during pending requests and clean up their own partially initialized resources if opening fails. A completed session is disposed once before success. Ordinary host and disposal errors reject the compilation. Closing is synchronous and idempotent. Further use requires a new document.

An optional `audioLayout` record maps authored Track paths to verified channel counts for the same compile session. For example, use `project.compile({ openSession, audioLayout: { "later.wav": 1 } })` to classify a track with another mono clip outside the render range. Missing observations keep the stereo layout. The session still supplies each rendered clip's audio reply. New observations supersede initial counts. Conflicting replies for the same file fail generation.

The `pythonProcessor: true` compile option tells Rust that the supplied session can process Python notes. A `pythonProcessor` request carries the code and a list of `{ pfields, subjectiveDuration, tied }` records. P-fields are strings including p1, p2 and p3. Reply with `{ kind: 'notes', notes }`. Use the separate duration and tie fields for timing. Both lists are limited to 8,192 numeric notes. A session without this option retains the original preflight diagnostic. No interpreter or process is built into WASM. See the [live TypeScript comparison](../parity/java-host.mjs) and [native helper](../README.md#trusted-java-projects).

The [tested QuickJS example](../parity/quickjs-host.mjs) takes an initialized `quickjs-emscripten` module. Pass `openSession: quickJSHost(module)` only for trusted scripts. In a browser, host long-running script work in a worker so the UI can still cancel it. The built-in step protocol replays the pure Rust compiler with at most 256 replies and 8 MiB of serialized replies. External effects occur once per request. The protocol is intended for short sessions.

## Optional mixer meter bindings

The new method accepts a plain options record. Only the documented compile options
and `emitMetering` are accepted. Invalid fields fail before opening a host session
or interrupting an active compilation.

`compileWithBindings({ emitMetering: true })` returns `{ csdText, meterBindingMap? }` for
the standalone realtime score. Pass `openSession`, `audioLayout`, `pythonProcessor` or a
cancellation signal as you would for `compile()`. CSD text and bindings come from the same
compilation, including when a host resolves requests.

```js
const { csdText, meterBindingMap } = await project.compileWithBindings({
  emitMetering: true,
  openSession,
});
```

The map contains `nchnls` output lanes and ordered `entries` with `kind` (`source`, `sub`,
or `master`), `displayName`, and a compiled `csdKey`. A source or Subchannel has a zero-based
`channelIndex` in its respective authored strip list. Master has no index. Use the result
with the exact CSD and project snapshot that produced it. For each lane from zero through
`nchnls - 1`, Csound exposes `bm_meter_rms_<csdKey>_<lane>` and
`bm_meter_peak_<csdKey>_<lane>`. The portable compiler accepts up to 32,768 strip-output pairs per metered request
to bound the additional generated DSP code. An oversized request fails without
changing the project. Unmetered and disk requests retain their existing limits.

Both values are linear Csound signal amplitudes. Divide by
the CSD's `0dbfs` to normalize them to full scale. RMS and sample peak use the same window of
whole control blocks, approximately 1/30 second.

Raw WASM calls `toRealtimeCSD`, `toRealtimePlaybackCSD`, and `toBlueLiveCSD` accept an
optional JSON options string, such as `'{"emitMetering":true}'`. Parse the returned JSON
for `csdText` and, when present, `meterBindingMap`. The same options string can be passed
as the fifth argument to the raw `compileStep` protocol, whose final result keeps its
`csd` field. Default calls, disabled mixers, and disk renders omit the meter map and taps.
`compile()`, `toCSD()`, and `toDiskCSD()` still return unmetered CSD strings.

## Checks

Run `node --test *.test.mjs` here. The real binding test runs when the Node artifact exists. Set `BLUE_WASM_REQUIRED=1` to require it. Check declarations with `../../node_modules/.bin/tsc --noEmit --strict --module nodenext --target es2022 types.test.ts`.
