// A host can ignore its signal or settle after close. Observe its eventual
// rejection even if cancellation already won, and detach listeners on success.
async function interruptible(signal, work) {
  signal.throwIfAborted();
  let cancel;
  const aborted = new Promise((_, reject) => {
    cancel = () => reject(signal.reason);
    signal.addEventListener('abort', cancel, { once: true });
  });
  try {
    return await Promise.race([
      aborted,
      Promise.resolve().then(() => {
        signal.throwIfAborted();
        return work();
      }),
    ]);
  } finally {
    signal.removeEventListener('abort', cancel);
  }
}

// Validate the opt-in API before superseding a running compile. Keep the
// legacy string-returning API's option handling for existing callers.
function bindingOptions(input) {
  if (input === null || typeof input !== 'object' || Array.isArray(input)) {
    throw new TypeError('CSD options must be a record');
  }
  const prototype = Object.getPrototypeOf(input);
  if (prototype !== null && Object.getPrototypeOf(prototype) !== null) {
    throw new TypeError('CSD options must be a record');
  }
  const options = Object.create(null);
  for (const key of Reflect.ownKeys(input)) {
    if (
      !['emitMetering', 'disk', 'pythonProcessor', 'signal', 'openSession', 'audioLayout'].includes(
        key,
      )
    ) {
      throw new TypeError('Unknown CSD option ' + String(key));
    }
    const value = input[key];
    if (value === undefined) continue;
    if (key === 'signal') {
      AbortSignal.prototype.throwIfAborted.call(value);
    } else if (key === 'openSession') {
      if (typeof value !== 'function') throw new TypeError('openSession must be a function');
    } else if (key !== 'audioLayout' && typeof value !== 'boolean') {
      throw new TypeError(key + ' must be a boolean');
    }
    options[key] = value;
  }
  return options;
}

// A command must stay a data record when crossing the JSON boundary. Never
// re-evaluate a property getter while copying a target or an edit.
function commandDataField(record, key) {
  const field = Object.getOwnPropertyDescriptor(record, key);
  if (!field || !('value' in field)) {
    throw new TypeError('Project command changed during serialization');
  }
  return field.value;
}

function opcodeDefinitionFields(record, numberField, nestedField, copyNested) {
  if (!record || typeof record !== 'object' || Array.isArray(record)) {
    throw new TypeError('Expected a project opcode definition record');
  }
  const fields = Object.create(null);
  for (const key of Reflect.ownKeys(record)) {
    const value = commandDataField(record, key);
    if (key === nestedField) {
      fields[key] = copyNested(value);
    } else if (
      typeof key !== 'string' ||
      (key === numberField ? !Number.isInteger(value) : typeof value !== 'string')
    ) {
      throw new TypeError('Invalid project opcode definition field ' + String(key));
    } else {
      fields[key] = value;
    }
  }
  return fields;
}

function copyOpcodeDefinitions(definitions) {
  if (
    !Array.isArray(definitions) ||
    Reflect.ownKeys(definitions).length !== definitions.length + 1
  ) {
    throw new TypeError('Expected an ordered list of UDO definitions');
  }
  return Array.from({ length: definitions.length }, (_, index) =>
    opcodeDefinitionFields(commandDataField(definitions, index)),
  );
}

function copyOpcodeIds(ids) {
  if (!Array.isArray(ids) || Reflect.ownKeys(ids).length !== ids.length + 1) {
    throw new TypeError('Expected a dense array of UDO IDs');
  }
  return Array.from({ length: ids.length }, (_, index) => {
    const id = commandDataField(ids, index);
    if (typeof id !== 'string') throw new TypeError('Expected a string UDO ID');
    return id;
  });
}

function copyOpcodeEdit(edit) {
  if (edit && Object.hasOwn(edit, 'ids')) {
    return opcodeDefinitionFields(edit, undefined, 'ids', copyOpcodeIds);
  }
  return opcodeDefinitionFields(edit, 'to', 'definitions', copyOpcodeDefinitions);
}

export function parseOpcodeXml(bindings, xml) {
  if (typeof xml !== 'string') throw new TypeError('Blue UDO XML must be a string');
  return JSON.parse(bindings.parseOpcodeXml(xml));
}

export function parseCsoundOpcodes(bindings, source) {
  if (typeof source !== 'string') throw new TypeError('Csound UDO source must be a string');
  return JSON.parse(bindings.parseCsoundOpcodes(source));
}

export function writeOpcodeXml(bindings, definition) {
  return bindings.writeOpcodeXml(JSON.stringify(opcodeDefinitionFields(definition)));
}

export function formatOpcodeDefinitionSource(bindings, definition) {
  return bindings.formatOpcodeDefinitionSource(JSON.stringify(opcodeDefinitionFields(definition)));
}

function copyScopedOpcodeEdit(command) {
  return opcodeDefinitionFields(command, undefined, 'edit', copyOpcodeEdit);
}

function effectOpcodePositions(op) {
  const edits = op?.edits;
  const positions = [];
  if (Array.isArray(edits)) {
    for (let index = 0; index < edits.length; index++) {
      if (edits[index]?.type === 'opcode') positions.push(index);
    }
  }
  return positions;
}

function copyEffectOpcodePatch(patch, positions) {
  return opcodeDefinitionFields(patch, 'revision', 'op', (op) =>
    opcodeDefinitionFields(op, undefined, 'edits', (edits) => {
      if (!Array.isArray(edits)) throw new TypeError('Expected an effect edit list');
      const opcodeIndexes = new Set(positions);
      return Array.from({ length: edits.length }, (_, index) => {
        const edit = commandDataField(edits, index);
        return opcodeIndexes.has(index) ? copyScopedOpcodeEdit(edit) : edit;
      });
    }),
  );
}

function encodeAudioLayout(layout) {
  if (typeof layout !== 'object' || layout === null) {
    throw new TypeError('Host audio layout must be a record of path channel counts');
  }
  const prototype = Object.getPrototypeOf(layout);
  if (prototype !== null && Object.getPrototypeOf(prototype) !== null) {
    throw new TypeError('Host audio layout must be a record of path channel counts');
  }
  const counts = Object.create(null);
  for (const path of Reflect.ownKeys(layout)) {
    const channels = layout[path];
    if (
      typeof path !== 'string' ||
      path.length === 0 ||
      path.includes('\0') ||
      !Number.isInteger(channels) ||
      channels < 1 ||
      channels > 0xffffffff
    ) {
      throw new TypeError('Host audio layout requires valid paths and positive channel counts');
    }
    counts[path] = channels;
  }
  return JSON.stringify(counts);
}

async function withSession(
  handle,
  disk,
  openSession,
  signal,
  pythonProcessor,
  audioLayout,
  options,
) {
  // Await acquisition even after cancellation. A session arriving late is
  // still ours to dispose, but must never touch the document.
  const session = await openSession(signal);
  try {
    const replies = [];
    while (true) {
      const input = '[' + replies.join(',') + ']';
      signal.throwIfAborted();
      const step = JSON.parse(
        handle.compileStep(disk, input, pythonProcessor, audioLayout, options),
      );
      if (typeof step.csd === 'string') {
        const result = { csdText: step.csd };
        if (step.meterBindingMap !== undefined) result.meterBindingMap = step.meterBindingMap;
        return result;
      }
      if (!step.request) throw new Error('Invalid WASM compilation step');
      const reply = await interruptible(signal, () => session.resolve(step.request, signal));
      signal.throwIfAborted();
      // Host sessions can reuse mutable note buffers. Capture each answer
      // once so later requests cannot rewrite an earlier replay step.
      const captured = JSON.stringify(reply);
      if (captured === undefined) throw new Error('Invalid host reply');
      replies.push(captured);
    }
  } finally {
    await session.dispose();
  }
}

function validatePianoEdit(key, value) {
  if (value === null && key !== 'noteTemplate') throw new TypeError('Unexpected null piano field');
  if (typeof value === 'number' && !Number.isFinite(value)) {
    throw new TypeError('Piano roll edits require finite numbers');
  }
  // JSON can also coerce boxed values. Inheritance requires an explicit null.
  if (key === 'noteTemplate' && value !== null && typeof value !== 'string') {
    throw new TypeError('Piano roll note template must be a string or null');
  }
  return value;
}

// JSON coerces non-finite numbers to null, which would silently omit these fields.
function validateOptionalEditString(key, value) {
  if (
    (key === 'insertAfter' ||
      key === 'after' ||
      key === 'comment' ||
      key === 'globalOrc' ||
      key === 'globalSco' ||
      key === 'alwaysOn') &&
    value !== null &&
    value !== undefined &&
    typeof value !== 'string'
  ) {
    throw new TypeError(key + ' must be a string or null');
  }
  return value;
}

// Copy plain command data before JSON serialization. A getter or toJSON hook
// must never turn a rejected change into a partial project settings update.
function projectEditData(input, depth = 0, validate, field = '') {
  if (depth > 5) throw new TypeError('Invalid project edit nesting');
  // A command-specific validator may permit an explicit null, such as
  // a pasted note that inherits its template. Other commands reject null.
  if (validate && validate(field, input) === null) return null;
  if (typeof input === 'string' || typeof input === 'boolean' || Number.isFinite(input))
    return input;
  if (!input || typeof input !== 'object') throw new TypeError('Expected project edit data');
  if (Array.isArray(input)) {
    if (Reflect.ownKeys(input).length !== input.length + 1)
      throw new TypeError('Expected a dense edit list');
    return Array.from({ length: input.length }, (_, i) =>
      projectEditData(commandDataField(input, i), depth + 1, validate, i),
    );
  }
  const record = Object.create(null);
  for (const key of Reflect.ownKeys(input)) {
    if (typeof key !== 'string') throw new TypeError('Expected named edit fields');
    record[key] = projectEditData(commandDataField(input, key), depth + 1, validate, key);
  }
  return record;
}

export class BlueProject {
  #handle;
  #active;

  constructor(bindings) {
    this.#handle = new bindings.Project();
  }

  #current() {
    if (!this.#handle) throw new Error('Project is closed');
    return this.#handle;
  }

  load(xml, label, idPrefix) {
    try {
      return JSON.parse(this.#current().loadXml(xml, label, idPrefix));
    } finally {
      this.#active?.abort();
    }
  }

  inspect() {
    return JSON.parse(this.#current().inspect());
  }

  instrumentTargets() {
    return JSON.parse(this.#current().instrumentTargets());
  }

  instrumentOpcodeState(target) {
    if (typeof target !== 'string') throw new TypeError('Instrument target must be a string');
    return JSON.parse(this.#current().instrumentOpcodeState(target));
  }

  bsbInterface(target) {
    return JSON.parse(this.#current().bsbInterface(target));
  }

  exportBsbPreset(target, path) {
    return this.#current().exportBsbPreset(target, JSON.stringify(path));
  }

  copyBsbWidgets(target, widgets) {
    return this.#current().copyBsbWidgets(target, JSON.stringify(widgets));
  }

  copyInstrument(target) {
    return JSON.parse(this.#current().copyInstrument(target));
  }

  copyLibraryInstrument(target) {
    return JSON.parse(this.#current().copyLibraryInstrument(target));
  }

  applyArrangement(patch) {
    const opcode = patch?.op?.type === 'opcode';
    const input = opcode
      ? JSON.stringify(opcodeDefinitionFields(patch, 'revision', 'op', copyScopedOpcodeEdit))
      : JSON.stringify(patch, (key, value) => {
          validateOptionalEditString(key, value);
          if (typeof value === 'number' && !Number.isFinite(value)) {
            throw new TypeError('Arrangement edits require finite numbers');
          }
          return value;
        });
    // Getters, boxed strings and toJSON can change the discriminator between
    // inspection and serialization. Only validated fields may reach this edit.
    if ((JSON.parse(input)?.op?.type === 'opcode') !== opcode) {
      throw new TypeError('Arrangement command changed during serialization');
    }
    const change = JSON.parse(this.#current().applyArrangement(input));
    if (change !== null) this.#active?.abort();
    return change;
  }

  projectProperties() {
    return JSON.parse(this.#current().projectProperties());
  }

  applyProjectProperties(patch) {
    const changed = this.#current().applyProjectProperties(JSON.stringify(projectEditData(patch)));
    if (changed) this.#active?.abort();
    return changed;
  }

  scratchPad() {
    return JSON.parse(this.#current().scratchPad());
  }

  applyScratchPad(patch) {
    const changed = this.#current().applyScratchPad(JSON.stringify(projectEditData(patch)));
    if (changed) this.#active?.abort();
    return changed;
  }

  midiInput() {
    return JSON.parse(this.#current().midiInput());
  }

  applyMidiInput(patch) {
    const changed = this.#current().applyMidiInput(JSON.stringify(projectEditData(patch)));
    if (changed) this.#active?.abort();
    return changed;
  }

  mapMidiInput(key, velocity) {
    return JSON.parse(this.#current().mapMidiInput(key, velocity));
  }

  midiInputTarget() {
    return this.#current().midiInputTarget();
  }

  blueLive() {
    return JSON.parse(this.#current().blueLive());
  }

  applyBlueLive(patch) {
    const changed = this.#current().applyBlueLive(JSON.stringify(projectEditData(patch)));
    if (changed) this.#active?.abort();
    return changed;
  }

  prepareBlueLiveTrigger(request) {
    return JSON.parse(
      this.#current().prepareBlueLiveTrigger(JSON.stringify(projectEditData(request))),
    );
  }

  clipsSnapshot() {
    return JSON.parse(this.#current().clipsSnapshot());
  }

  clipsClipText(slot, id) {
    if (typeof id !== 'string') throw new TypeError('Expected a clip ID');
    return this.#current().clipsClipText(JSON.stringify(projectEditData(slot)), id);
  }

  copyClipXml(slot, id) {
    if (typeof id !== 'string') throw new TypeError('Expected a clip ID');
    return this.#current().copyClipXml(JSON.stringify(projectEditData(slot)), id);
  }

  applyClips(patch) {
    const changed = this.#current().applyClips(JSON.stringify(projectEditData(patch)));
    if (changed) this.#active?.abort();
    return changed;
  }

  previewClipsPlacement(request) {
    const {
      document,
      revision,
      request: input,
      ...preview
    } = JSON.parse(this.#current().previewClipsPlacement(JSON.stringify(projectEditData(request))));
    return { ...preview, patch: { document, revision, request: input } };
  }

  applyClipsPlacement(patch) {
    const changed = this.#current().applyClipsPlacement(JSON.stringify(projectEditData(patch)));
    if (changed) this.#active?.abort();
    return changed;
  }

  scoreTiming() {
    return JSON.parse(this.#current().scoreTiming());
  }

  applyScoreTiming(patch) {
    const changed = this.#current().applyScoreTiming(JSON.stringify(projectEditData(patch)));
    if (changed) this.#active?.abort();
    return changed;
  }

  projectCode(field) {
    if (typeof field !== 'string') throw new TypeError('Expected a project code field');
    return this.#current().projectCode(field);
  }

  applyProjectCode(patch) {
    if (!patch || typeof patch !== 'object' || Array.isArray(patch)) {
      throw new TypeError('Expected a project code patch');
    }
    const fields = Object.create(null);
    for (const key of Reflect.ownKeys(patch)) {
      if (!['document', 'revision', 'field', 'text'].includes(key))
        throw new TypeError('Unknown project code field');
      const value = patch[key];
      if (typeof value !== (key === 'revision' ? 'number' : 'string'))
        throw new TypeError('Invalid project code patch field ' + key);
      fields[key] = value;
    }
    const changed = this.#current().applyProjectCode(JSON.stringify(fields));
    if (changed) this.#active?.abort();
    return changed;
  }

  projectOpcodeState() {
    return JSON.parse(this.#current().projectOpcodeState());
  }

  applyProjectOpcode(patch) {
    // Validate the flat patch before JSON can drop a field or invoke toJSON.
    if (!patch || typeof patch !== 'object' || Array.isArray(patch)) {
      throw new TypeError('Expected a project opcode patch');
    }
    const fields = Object.create(null);
    for (const [key, value] of Object.entries(patch)) {
      if (typeof value !== (key === 'revision' ? 'number' : 'string')) {
        throw new TypeError('Invalid project opcode patch field ' + key);
      }
      fields[key] = value;
    }
    const changed = this.#current().applyProjectOpcode(JSON.stringify(fields));
    if (changed) this.#active?.abort();
    return changed;
  }

  applyProjectOpcodeDefinition(patch) {
    // Copy primitive fields before JSON can discard values or invoke toJSON.
    const fields = opcodeDefinitionFields(patch, 'revision', 'edit', copyOpcodeEdit);
    const changed = this.#current().applyProjectOpcodeDefinition(JSON.stringify(fields));
    if (changed) this.#active?.abort();
    return changed;
  }

  formatProjectOpcodeSource(draft) {
    const fields = opcodeDefinitionFields(draft);
    const { name, style, outTypes, inputs, code } = fields;
    const values = [name, style, outTypes, inputs, code];
    if (
      Object.keys(fields).length !== values.length ||
      values.some((value) => value === undefined)
    ) {
      throw new TypeError('Expected name, style, outTypes, inputs and code for project UDO source');
    }
    if (style !== 'CLASSIC' && style !== 'MODERN') {
      throw new TypeError('Expected CLASSIC or MODERN UDO style');
    }
    return this.#current().formatProjectOpcodeSource(name, style, outTypes, inputs, code);
  }

  scoreTargets() {
    return JSON.parse(this.#current().scoreTargets());
  }

  scoreTimeline() {
    return JSON.parse(this.#current().scoreTimeline());
  }

  keyedScoreTimeline() {
    return JSON.parse(this.#current().keyedScoreTimeline());
  }

  transport() {
    return JSON.parse(this.#current().transport());
  }

  applyTransport(patch) {
    const inverse = this.#current().applyTransport(JSON.stringify(patch));
    this.#active?.abort();
    return JSON.parse(inverse);
  }

  mixerSnapshot() {
    return JSON.parse(this.#current().mixerSnapshot());
  }

  effectSnapshot(target) {
    return JSON.parse(this.#current().effectSnapshot(target));
  }

  effectOpcodeState(target) {
    if (typeof target !== 'string') throw new TypeError('Effect target must be a string');
    return JSON.parse(this.#current().effectOpcodeState(target));
  }

  copyEffectWidgets(target, widgets) {
    return this.#current().copyEffectWidgets(target, JSON.stringify(widgets));
  }

  copyEffect(target) {
    return JSON.parse(this.#current().copyEffect(target));
  }

  copySend(target) {
    return JSON.parse(this.#current().copySend(target));
  }

  mixerSendMoveChoices(target) {
    return JSON.parse(this.#current().mixerSendMoveChoices(target));
  }

  automationSnapshot() {
    return JSON.parse(this.#current().automationSnapshot());
  }

  previewAutomationPoints(patch) {
    return JSON.parse(this.#current().previewAutomationPoints(JSON.stringify(patch)));
  }

  applyAutomation(patch) {
    const changed = this.#current().applyAutomation(JSON.stringify(patch));
    if (changed) this.#active?.abort();
    return changed;
  }

  previewAutomationRange(patch) {
    return JSON.parse(this.#current().previewAutomationRange(JSON.stringify(patch)));
  }

  applyAutomationRange(patch) {
    const changed = this.#current().applyAutomationRange(JSON.stringify(patch));
    if (changed) this.#active?.abort();
    return changed;
  }

  applyMixer(patch) {
    const originalOp = patch?.op;
    const opcodePositions = effectOpcodePositions(originalOp);
    const opcodeOwnerType = opcodePositions.length ? originalOp.type : null;
    const candidate = opcodePositions.length
      ? copyEffectOpcodePatch(patch, opcodePositions)
      : patch;
    const input = JSON.stringify(candidate, (key, value) => {
      validateOptionalEditString(key, value);
      if (typeof value === 'number' && !Number.isFinite(value)) {
        throw new TypeError('Mixer edits require finite numbers');
      }
      return value;
    });
    // A getter, boxed string or toJSON must not introduce or shift a command
    // into a position that was serialized without opcode field validation.
    const encodedOp = JSON.parse(input)?.op;
    const encodedPositions = effectOpcodePositions(encodedOp);
    if (
      opcodePositions.length !== encodedPositions.length ||
      (opcodePositions.length && opcodeOwnerType !== encodedOp.type) ||
      opcodePositions.some((position, index) => position !== encodedPositions[index])
    ) {
      throw new TypeError('Effect opcode commands changed during serialization');
    }
    const changed = this.#current().applyMixer(input);
    if (changed) this.#active?.abort();
    return changed;
  }

  markerState() {
    return JSON.parse(this.#current().markerState());
  }

  applyMarker(patch) {
    const changed = this.#current().applyMarker(JSON.stringify(patch));
    if (changed) this.#active?.abort();
    return changed;
  }

  applyPlacement(patch) {
    const changed = this.#current().applyPlacement(JSON.stringify(patch));
    if (changed) this.#active?.abort();
    return changed;
  }

  editableScoreLayers() {
    return JSON.parse(this.#current().editableScoreLayers());
  }

  applyStructure(patch) {
    const changed = this.#current().applyStructure(JSON.stringify(patch));
    if (changed) this.#active?.abort();
    return changed;
  }

  scoreLayerTargets() {
    return JSON.parse(this.#current().scoreLayerTargets());
  }

  applyLayer(patch) {
    const changed = this.#current().applyLayer(JSON.stringify(patch));
    if (changed) this.#active?.abort();
    return changed;
  }

  copyScoreSelection(targets) {
    return JSON.parse(this.#current().copyScoreSelection(JSON.stringify(targets)));
  }

  projectSoundObjects() {
    return JSON.parse(this.#current().projectSoundObjects());
  }

  projectSoundObjectXml(id) {
    return this.#current().projectSoundObjectXml(id);
  }

  detachedProjectSoundObjectXml(id) {
    return this.#current().detachedProjectSoundObjectXml(id);
  }

  placedSoundObjectXml(target) {
    return this.#current().placedSoundObjectXml(target);
  }

  applySelection(patch) {
    const changed = JSON.parse(this.#current().applySelection(JSON.stringify(patch)));
    if (changed !== null) this.#active?.abort();
    return changed;
  }

  noteProcessorChain(target) {
    return JSON.parse(this.#current().noteProcessorChain(JSON.stringify(target)));
  }

  noteProcessorCount(target) {
    return this.#current().noteProcessorCount(JSON.stringify(target));
  }

  noteProcessorPresets() {
    return JSON.parse(this.#current().noteProcessorPresets());
  }

  applyNoteProcessors(patch) {
    const input = JSON.stringify(patch, (_key, value) => {
      if (typeof value === 'number' && !Number.isFinite(value)) {
        throw new TypeError('Note processor edits require finite numbers');
      }
      return value;
    });
    const changed = this.#current().applyNoteProcessors(input);
    if (changed) this.#active?.abort();
    return changed;
  }

  scoreObjectProperties(target) {
    return JSON.parse(this.#current().scoreObjectProperties(target));
  }

  scoreObjectPropertiesTargets() {
    return JSON.parse(this.#current().scoreObjectPropertiesTargets());
  }

  applyScoreObjectProperties(patch) {
    const changed = this.#current().applyScoreObjectProperties(JSON.stringify(patch));
    if (changed) this.#active?.abort();
    return changed;
  }

  machineSound(target) {
    return JSON.parse(this.#current().machineSound(target));
  }

  soundObjectContent(target) {
    return JSON.parse(this.#current().soundObjectContent(target));
  }

  applySoundObject(patch) {
    const machineOpcode = (op) => op?.type === 'machine' && op.edit?.type === 'opcode';
    const scoped = machineOpcode(patch?.op);
    const input = scoped
      ? JSON.stringify(
          opcodeDefinitionFields(patch, 'revision', 'op', (op) =>
            opcodeDefinitionFields(op, undefined, 'edit', copyScopedOpcodeEdit),
          ),
        )
      : JSON.stringify(patch);
    if (machineOpcode(JSON.parse(input)?.op) !== scoped) {
      throw new TypeError('Machine opcode command changed during serialization');
    }
    const changed = this.#current().applySoundObject(input);
    if (changed) this.#active?.abort();
    return changed;
  }

  repairableAudioPaths() {
    return JSON.parse(this.#current().repairableAudioPaths());
  }

  applyAudioRepair(patch) {
    const changed = this.#current().applyAudioRepair(JSON.stringify(patch));
    if (changed) this.#active?.abort();
    return changed;
  }

  applyAudioClip(patch) {
    const input = JSON.stringify(patch, (_key, value) => {
      if (typeof value === 'number' && !Number.isFinite(value)) {
        throw new TypeError('AudioClip edits require finite numbers');
      }
      return value;
    });
    const changed = this.#current().applyAudioClip(input);
    if (changed) this.#active?.abort();
    return changed;
  }

  patternGrid(target) {
    return JSON.parse(this.#current().patternGrid(target));
  }

  patternSourceGrid(row, target) {
    return JSON.parse(this.#current().patternSourceGrid(row, target));
  }

  applyPatternSourceGrid(patch) {
    const changed = this.#current().applyPatternSourceGrid(JSON.stringify(patch));
    if (changed) this.#active?.abort();
    return changed;
  }

  patternGridTargets() {
    return JSON.parse(this.#current().patternGridTargets());
  }

  applyPatternGrid(patch) {
    const changed = this.#current().applyPatternGrid(JSON.stringify(patch));
    if (changed) this.#active?.abort();
    return changed;
  }

  pianoRoll(target) {
    return JSON.parse(this.#current().pianoRoll(target));
  }

  patternSourcePianoRoll(row, target) {
    return JSON.parse(this.#current().patternSourcePianoRoll(row, target));
  }

  applyPatternSourcePianoRoll(patch) {
    const handle = this.#current();
    const input = JSON.stringify(projectEditData(patch, 0, validatePianoEdit));
    const changed = handle.applyPatternSourcePianoRoll(input);
    if (changed) this.#active?.abort();
    return changed;
  }

  clipsPianoRoll(slot, target) {
    if (typeof target !== 'string') throw new TypeError('Expected a clip ID');
    const input = JSON.stringify(projectEditData(slot));
    return JSON.parse(this.#current().clipsPianoRoll(input, target));
  }

  applyClipsPianoRoll(patch) {
    const handle = this.#current();
    const input = JSON.stringify(projectEditData(patch, 0, validatePianoEdit));
    const changed = handle.applyClipsPianoRoll(input);
    if (changed) this.#active?.abort();
    return changed;
  }

  blueLivePatternGrid(slot, target) {
    if (typeof target !== 'string') throw new TypeError('Expected a Blue Live object ID');
    const input = JSON.stringify(projectEditData(slot));
    return JSON.parse(this.#current().blueLivePatternGrid(input, target));
  }

  applyBlueLivePatternGrid(patch) {
    const handle = this.#current();
    const input = JSON.stringify(projectEditData(patch));
    const changed = handle.applyBlueLivePatternGrid(input);
    if (changed) this.#active?.abort();
    return changed;
  }

  blueLivePianoRoll(slot, target) {
    if (typeof target !== 'string') throw new TypeError('Expected a Blue Live object ID');
    const input = JSON.stringify(projectEditData(slot));
    return JSON.parse(this.#current().blueLivePianoRoll(input, target));
  }

  applyBlueLivePianoRoll(patch) {
    const handle = this.#current();
    const input = JSON.stringify(projectEditData(patch, 0, validatePianoEdit));
    const changed = handle.applyBlueLivePianoRoll(input);
    if (changed) this.#active?.abort();
    return changed;
  }

  pianoRollTargets() {
    return JSON.parse(this.#current().pianoRollTargets());
  }

  applyPianoRoll(patch) {
    const handle = this.#current();
    const input = JSON.stringify(projectEditData(patch, 0, validatePianoEdit));
    const changed = handle.applyPianoRoll(input);
    if (changed) this.#active?.abort();
    return changed;
  }

  revision() {
    return this.#current().revision();
  }

  patch(target, change) {
    const input = JSON.stringify(change, validateOptionalEditString);
    return JSON.parse(this.#current().patch(target, input));
  }

  applyPatch(patch) {
    const input = JSON.stringify(patch, validateOptionalEditString);
    const inverse = this.#current().applyPatch(input);
    this.#active?.abort();
    return JSON.parse(inverse);
  }

  saveXml() {
    return this.#current().saveXml();
  }

  edit(change) {
    const input = JSON.stringify(change, validateOptionalEditString);
    const inverse = this.#current().edit(input);
    this.#active?.abort();
    return JSON.parse(inverse);
  }

  prepareClipScore() {
    return JSON.parse(this.#current().prepareClipScore());
  }

  prepareScheduledScore() {
    return JSON.parse(this.#current().prepareScheduledScore());
  }

  prepareTrackScore(resolveAudio) {
    const replies = [];
    const seen = new Set();
    let step = JSON.parse(this.#current().prepareTrackScoreStep());
    while (step.request) {
      const { document, revision, request } = step;
      if (request.kind !== 'audio' || replies.length >= 64 || seen.has(request.path))
        throw new Error('Unexpected or repeated Track audio request.');
      const path = request.path;
      seen.add(path);
      // Encode once so a later callback cannot mutate a replayed reply.
      replies.push(JSON.stringify([document, revision, path, resolveAudio(request)]));
      step = JSON.parse(this.#current().prepareTrackScoreStep('[' + replies.join(',') + ']'));
    }
    return step.score;
  }

  async compile(options = {}) {
    return (await this.#compile(options)).csdText;
  }

  async compileWithBindings(options = {}) {
    const validated = bindingOptions(options);
    return this.#compile(validated, validated.emitMetering);
  }

  async #compile(
    { disk = false, openSession, signal, pythonProcessor = false, audioLayout } = {},
    emitMetering = false,
  ) {
    let layout;
    if (audioLayout !== undefined) {
      if (!openSession) throw new TypeError('Host audio layout requires an openSession callback');
      layout = encodeAudioLayout(audioLayout);
    }
    // A caller-owned layout getter may have synchronously closed the project.
    const handle = this.#current();
    const csdOptions = emitMetering && !disk ? JSON.stringify({ emitMetering }) : undefined;
    if (csdOptions !== undefined && typeof handle.toRealtimeCSD !== 'function') {
      throw new TypeError('Project bindings do not support metered compilation');
    }
    const previous = this.#active;
    const owner = new AbortController();
    const active = signal ? AbortSignal.any([owner.signal, signal]) : owner.signal;
    // Install the new owner first. A previous host's synchronous abort
    // listener may itself start another compile, edit or close the project.
    this.#active = owner;
    try {
      previous?.abort();
      const result = await interruptible(active, () => {
        if (openSession) {
          return withSession(
            handle,
            disk,
            openSession,
            active,
            pythonProcessor,
            layout,
            csdOptions,
          );
        }
        if (csdOptions !== undefined) return JSON.parse(handle.toRealtimeCSD(csdOptions));
        return { csdText: disk ? handle.toDiskCSD() : handle.toCSD() };
      });
      active.throwIfAborted();
      return result;
    } finally {
      if (this.#active === owner) this.#active = undefined;
    }
  }

  close() {
    const handle = this.#handle;
    if (!handle) return;
    this.#handle = undefined;
    this.#active?.abort();
    handle.free();
  }
}
