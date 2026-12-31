// Runs unchanged against Node CommonJS and the browser ES module.
import { BlueProject } from '../js/index.mjs';

const expectError = (fn) => {
  try {
    fn();
  } catch (error) {
    if (error instanceof Error && !(error instanceof WebAssembly.RuntimeError)) return error;
    throw error;
  }
  throw new Error('Expected a binding error');
};

export function exercise(TimingContext, cases) {
  for (const invalid of [
    '{',
    '{"unknown":5}',
    '{"sampleRate":0}',
    '{"points":[{"beat":0,"bpm":0,"curve":"LINEAR"}]}',
  ]) {
    expectError(() => new TimingContext(invalid));
  }
  const first = new TimingContext('{}');
  const other = new TimingContext('{"sampleRate":48000}');
  const input = '{"Position":{"Seconds":1}}';
  try {
    for (const invalid of [
      '{}',
      '{',
      '{"Position":{"Frame":9007199254740992}}',
      '{"Position":{"Frame":1.5}}',
    ]) {
      expectError(() => first.resolve(invalid));
    }
    if (
      JSON.parse(first.resolve(input)).frames !== 44100 ||
      JSON.parse(other.resolve(input)).frames !== 48000
    ) {
      throw new Error('Shared state or invalid context after rejected call');
    }
  } finally {
    other.free();
    first.free();
  }
  expectError(() => first.resolve(input));
  return cases.map(({ settings, input, rate, atBeat }) => {
    const context = new TimingContext(JSON.stringify(settings));
    try {
      if (atBeat !== undefined) return { Ok: JSON.parse(context.musicalPosition(atBeat)) };
      return { Ok: JSON.parse(context.resolve(JSON.stringify(input), rate)) };
    } catch (error) {
      if (
        !(error instanceof Error) ||
        error instanceof WebAssembly.RuntimeError ||
        error instanceof SyntaxError
      )
        throw error;
      return { Err: error.message };
    } finally {
      context.free();
    }
  });
}

export function measureCalls(TimingContext) {
  const ctx = new TimingContext(
    '{"sampleRate":48000,"enabled":true,"points":[{"beat":0,"bpm":120,"curve":"CONSTANT"}]}',
  );
  try {
    const input = '{"Position":{"Bbt":[2,1,480]}}';
    const calls = 10000;
    for (let i = 0; i < 1000; i++) ctx.resolve(input);
    const start = performance.now();
    for (let i = 0; i < calls; i++) ctx.resolve(input);
    return ((performance.now() - start) * 1000) / calls;
  } finally {
    ctx.free();
  }
}

// Run the same snapshot checks on the TypeScript oracle and both WASM hosts.
export function compilePair(project, save, reject = false, profiles = null) {
  const xml = save();
  const outputs = {};
  for (const method of ['toCSD', 'toDiskCSD']) {
    for (let i = 0; i < 2; i++) {
      if (reject) expectError(() => project[method]());
      else {
        const text = project[method]();
        if (i && text !== outputs[method]) throw new Error('Unstable ' + method);
        outputs[method] = text;
      }
      if (save() !== xml) throw new Error(method + ' changed project');
    }
  }
  if (!reject && profiles) {
    const first = profiles(project);
    if (save() !== xml) throw new Error('Playback changed project');
    if (JSON.stringify(first) !== JSON.stringify(profiles(project)) || save() !== xml)
      throw new Error('Unstable playback generation');
    Object.assign(outputs, first);
  }
  return outputs;
}

function exerciseClips(handle, edits, name, prefix) {
  expectError(() => handle.clipsClipText(JSON.stringify(['s', 'g', 'a']), 'c'));
  const scope = () => {
    const { document, revision } = JSON.parse(handle.clipsSnapshot());
    return { document, revision };
  };
  const state = () => ({ xml: handle.saveXml(), ...compilePair(handle, () => handle.saveXml()) });
  const before = state();
  const initial = scope();
  const slot = { sceneId: 's', groupId: 'g', trackId: 'a' };
  for (const op of [
    { type: 'clearCell', slot, expected: { kind: 'keep' } },
    { type: 'clearCell', slot: ['s', 'g', 'a'], expected: { kind: 'clip', clipId: 'c' } },
    { type: 'updateScene', sceneId: 's' },
    { type: 'updateClip', slot, clipId: 'c' },
    { type: 'createScene', restore: true },
    { type: 'restore' },
    { type: 'setClipText', slot, clipId: 'unknown', text: '' },
  ])
    expectError(() => handle.applyClips(JSON.stringify({ ...initial, op })));
  if (JSON.stringify(initial) !== JSON.stringify(scope()) || before.xml !== handle.saveXml())
    throw new Error('Rejected grid edit mutated the document');
  const steps = edits.map((edit) => {
    const { document, revision } = scope();
    const apply = edit.place ? (s) => handle.applyClipsPlacement(s) : (s) => handle.applyClips(s);
    if (edit.place) {
      const preview = JSON.parse(handle.previewClipsPlacement(JSON.stringify(edit.place)));
      if (
        preview.document !== document ||
        preview.revision !== revision ||
        preview.blockers.length ||
        !preview.placements.length
      )
        throw new Error('Unexpected placement preview');
    }
    const patch = JSON.stringify(
      edit.place ? { document, revision, request: edit.place } : { document, revision, op: edit },
    );
    const changed = apply(patch);
    const next = scope();
    if (next.document !== document || next.revision !== revision + Number(changed))
      throw new Error('Clips edit changed the wrong revision');
    if (changed) expectError(() => apply(patch));
    if (edit.place) {
      const blocked = JSON.parse(handle.previewClipsPlacement(JSON.stringify(edit.place)));
      if (!blocked.blockers.length) throw new Error('Expected occupied Track');
      expectError(() => apply(JSON.stringify({ ...scope(), request: edit.place })));
    }
    return { changed, ...state() };
  });
  const { changed: _changed, ...saved } = steps.at(-1);
  const old = { ...scope(), op: { type: 'createScene' } };
  if (
    !JSON.parse(handle.loadXml(saved.xml, name, prefix)).ok ||
    JSON.stringify(state()) !== JSON.stringify(saved)
  )
    throw new Error('Clips state changed after reload');
  expectError(() => handle.applyClips(JSON.stringify(old)));
  return { before, steps };
}

function exerciseScoreTiming(handle, edits, name, prefix) {
  const scope = () => {
    const { document, revision } = JSON.parse(handle.patch(null, '{}'));
    return { document, revision };
  };
  const state = () => ({
    timing: JSON.parse(handle.scoreTiming()),
    xml: handle.saveXml(),
    ...compilePair(handle, () => handle.saveXml()),
  });
  const before = state();
  const initial = scope();
  const tempoPoint = [0, 90, 'CONSTANT'];
  const validEdit = { type: 'setTempoEnabled', enabled: true };
  for (const invalid of [
    [initial.document, initial.revision, validEdit],
    { ...initial, edit: ['setTempoEnabled', true] },
    { ...initial, edit: { ...validEdit, restore: true } },
    { ...initial, edit: { type: 'replaceTempo', points: [tempoPoint] } },
    { ...initial, edit: { type: 'replaceTempo', points: [{ beat: 0, bpm: 0, curve: 'LINEAR' }] } },
    { ...initial, edit: { type: 'replaceMeters', entries: [[1, 3, 4]] } },
    {
      ...initial,
      edit: { type: 'replaceMeters', entries: [{ bar: 2, numerator: 3, denominator: 4 }] },
    },
    { ...initial, document: initial.document + '-other', edit: validEdit },
  ]) {
    expectError(() => handle.applyScoreTiming(JSON.stringify(invalid)));
  }
  if (
    JSON.stringify(scope()) !== JSON.stringify(initial) ||
    JSON.stringify(state()) !== JSON.stringify(before)
  )
    throw new Error('Rejected timing edit changed the project');

  const steps = edits.map((edit) => {
    const { document, revision } = scope();
    const patch = JSON.stringify({ document, revision, edit });
    const changed = handle.applyScoreTiming(patch);
    const next = scope();
    if (next.document !== document || next.revision !== revision + Number(changed))
      throw new Error('Timing edit changed the wrong revision');
    if (changed) expectError(() => handle.applyScoreTiming(patch));
    return { changed, ...state() };
  });
  const { changed: _changed, ...saved } = steps.at(-1);
  const old = { ...scope(), edit: validEdit };
  if (
    !JSON.parse(handle.loadXml(saved.xml, name, prefix)).ok ||
    JSON.stringify(state()) !== JSON.stringify(saved)
  )
    throw new Error('Timing state changed after reload');
  expectError(() => handle.applyScoreTiming(JSON.stringify(old)));
  return { before, steps };
}

function opcodeListSnapshot(handle, { opcodes }) {
  return {
    opcodes: opcodes.map(({ id: _id, ...fields }) => fields),
    source: opcodes.map(({ name, style, outTypes, inputs, code }) =>
      handle.formatProjectOpcodeSource(name, style, outTypes, inputs, code),
    ),
  };
}

function exerciseOpcodeExchange(bindings, { xml, csound, invalidCsound, invalidXml }) {
  const parseXml = (text) => JSON.parse(bindings.parseOpcodeXml(text));
  for (const invalid of invalidCsound) expectError(() => bindings.parseCsoundOpcodes(invalid));
  for (const invalid of invalidXml) expectError(() => parseXml(invalid));
  const definitions = [...JSON.parse(bindings.parseCsoundOpcodes(csound)), parseXml(xml)];
  const records = definitions.map((definition) => JSON.stringify(definition));
  const encoded = records.map((record) => bindings.writeOpcodeXml(record));
  if (JSON.stringify(encoded.map(parseXml)) !== JSON.stringify(definitions))
    throw new Error('Standalone UDO XML changed after reload');
  return {
    definitions,
    xml: encoded,
    source: records.map((record) => bindings.formatOpcodeDefinitionSource(record)),
  };
}

function exerciseProjectOpcodes(handle, edits, bindings) {
  const save = () => handle.saveXml();
  const read = () => JSON.parse(handle.projectOpcodeState());
  const snapshot = (state) => ({
    ...opcodeListSnapshot(handle, state),
    xml: save(),
    csd: compilePair(handle, save),
  });
  const initial = read();
  const knownIds = new Set(initial.opcodes.map(({ id }) => id));
  if (knownIds.has('') || knownIds.size !== initial.opcodes.length)
    throw new Error('Missing or duplicate project UDO key');
  const before = snapshot(initial);
  let state = initial;
  const steps = edits.map(({ index, code, comments, edit, order, reject, exchange }) => {
    const { document, revision, opcodes } = state;
    const exchanged = exchange && exerciseOpcodeExchange(bindings, exchange);
    let changed = false;
    if (edit) {
      const operation = { ...edit };
      if (exchanged) operation.definitions = exchanged.definitions;
      for (const key of ['id', 'after']) {
        if (typeof edit[key] === 'number') operation[key] = opcodes[edit[key]].id;
      }
      const apply = () =>
        handle.applyProjectOpcodeDefinition(
          JSON.stringify({ document, revision, edit: operation }),
        );
      if (reject) expectError(apply);
      else changed = apply();
    } else {
      changed = handle.applyProjectOpcode(
        JSON.stringify({ document, revision, id: opcodes[index].id, code, comments }),
      );
    }
    state = read();
    const expected = order ?? opcodes.map((_, index) => index);
    if (
      state.document !== document ||
      state.revision !== revision + Number(changed) ||
      state.opcodes.length !== expected.length
    )
      throw new Error('Project UDO edit advanced the wrong revision or changed list size');
    for (const [index, prior] of expected.entries()) {
      const { id } = state.opcodes[index];
      if (prior === null) {
        if (!id || knownIds.has(id)) throw new Error('Project UDO edit reused an allocated ID');
        knownIds.add(id);
      } else if (opcodes[prior].id !== id) {
        throw new Error('Project UDO edit changed an existing identity');
      }
    }
    return { changed, ...snapshot(state), ...(exchanged && { exchange: exchanged }) };
  });
  const xml = steps.at(-1).xml;
  const report = JSON.parse(handle.loadXml(xml, 'saved.blue', 'project-opcode-reload'));
  if (!report.ok || report.diagnostics.length || save() !== xml)
    throw new Error('Project UDO XML changed after reload');
  state = read();
  if (state.document === initial.document || state.opcodes.some(({ id }) => knownIds.has(id)))
    throw new Error('Project UDO reload reused runtime identity');
  return { before, steps, reopened: snapshot(state) };
}

function expectBlocked(handle) {
  expectError(() => handle.toCSD());
  expectError(() => handle.toDiskCSD());
  expectError(() => handle.toRealtimePlaybackCSD());
  expectError(() => handle.toBlueLiveCSD());
  expectError(() => handle.toRuntimeScoreCSD(false));
  expectError(() => handle.toRuntimeScoreCSD(true));
  expectError(() => handle.prepareScheduledScore());
}

function exerciseMarkers(handle, edits, priorCsd, reload) {
  const save = () => handle.saveXml();
  const read = () => JSON.parse(handle.markerState());
  const contents = ({ document: _document, revision: _revision, ...value }) => value;
  const apply = (patch) => handle.applyMarker(JSON.stringify(patch));
  const initial = read();
  const before = contents(initial);
  const { document } = initial;
  let { revision } = initial;
  const originalXml = save();
  expectError(() => apply({ document, revision, op: { type: 'restore', sourceIndex: 0 } }));
  expectError(() => apply([document, revision, { type: 'remove', sourceIndex: 0 }]));
  expectError(() => apply({ document, revision, op: ['remove', 0] }));
  if (save() !== originalXml) throw new Error('Rejected marker patch changed the project');
  const steps = edits.map((op) => {
    const patch = { document, revision, op };
    const changed = apply(patch);
    const next = read();
    if (next.document !== document || next.revision !== revision + Number(changed))
      throw new Error('Wrong marker revision');
    const xml = save();
    if (changed) {
      expectError(() => apply(patch));
      if (save() !== xml || handle.revision() !== next.revision)
        throw new Error('Stale marker patch changed the project');
    }
    revision = next.revision;
    return { changed, state: contents(next), xml };
  });
  const csd = compilePair(handle, save);
  if (csd.toCSD !== priorCsd.toCSD || csd.toDiskCSD !== priorCsd.toDiskCSD)
    throw new Error('Marker edits changed the CSD');
  reload(save());
  const reopened = contents(read());
  if (JSON.stringify(reopened) !== JSON.stringify(steps.at(-1).state))
    throw new Error('Marker state changed on reload');
  if (JSON.stringify(compilePair(handle, save)) !== JSON.stringify(csd))
    throw new Error('Marker CSD changed on reload');
  return { before, steps, csd, reopened };
}

function readTimeline(handle) {
  return {
    groups: JSON.parse(handle.scoreTimeline()),
    targets: JSON.parse(handle.scoreTargets()),
  };
}

function exercisePlacements(handle, edits, reload) {
  const save = () => handle.saveXml();
  const apply = (patch) => handle.applyPlacement(JSON.stringify(patch));
  const targets = handle.scoreTargets();
  const { id: target } = JSON.parse(targets)[1];
  const { document, revision } = JSON.parse(handle.patch(target, '{}'));
  const original = save();
  expectError(() => apply({ document, revision, target, op: { type: 'restore' } }));
  expectError(() => apply({ document, revision, target, op: ['move', 1] }));
  expectError(() => apply({ document, revision, target, op: { type: 'move', start: -1 } }));
  if (save() !== original || handle.revision() !== revision)
    throw new Error('Rejected placement patch changed the project');

  const steps = edits.map((op) => {
    const revision = handle.revision();
    const patch = { document, revision, target, op };
    const changed = apply(patch);
    const xml = save();
    if (changed) expectError(() => apply(patch));
    if (handle.revision() !== revision + Number(changed) || handle.scoreTargets() !== targets)
      throw new Error('Wrong placement revision or target');
    if (save() !== xml) throw new Error('Stale placement patch changed the project');
    return {
      xml,
      changed,
      csd: compilePair(handle, save),
      timeline: readTimeline(handle),
    };
  });
  reload(save());
  return {
    steps,
    reopened: { csd: compilePair(handle, save), timeline: readTimeline(handle) },
  };
}

function exerciseLayers(handle, edits, reload) {
  const save = () => handle.saveXml();
  const read = () => JSON.parse(handle.scoreLayerTargets());
  const apply = (patch) => handle.applyLayer(JSON.stringify(patch));
  const capture = () => {
    const xml = save();
    // Scripted instruments compile only with a language host.
    const scripted = /blue\.orchestra\.(Python|JavaScript)Instrument/.test(xml);
    return {
      layers: read(),
      patterns: JSON.parse(handle.keyedScoreTimeline())
        .filter((group) => group.kind === 'patterns')
        .map((group) => [
          group.patternBeatsLength,
          group.layers.map((row) => [row.activeSteps ?? [], row.patternEndBeat ?? 0]),
        ]),
      timeline: readTimeline(handle),
      xml,
      csd: scripted ? {} : compilePair(handle, save),
    };
  };
  const before = capture();
  const ids = JSON.stringify(before.layers.map(({ id }) => id));
  const targets = handle.scoreTargets();
  const { document, revision } = JSON.parse(handle.patch(undefined, '{}'));
  const target = before.layers[0].id;
  const op = { type: 'setMuted', muted: true };
  const patch = { document, revision, target, op };
  expectError(() => apply([document, revision, target, op]));
  expectError(() => apply({ ...patch, op: ['setMuted', true] }));
  expectError(() => apply({ ...patch, op: ['applyColorToAllClips'] }));
  expectError(() => apply({ ...patch, op: { type: 'applyColorToAllClips', color: 1 } }));
  expectError(() => apply({ ...patch, op: { type: 'restore' } }));
  expectError(() => apply({ ...patch, op: { ...op, history: true } }));
  expectError(() => apply({ ...patch, history: true }));
  expectError(() => apply({ ...patch, op: { type: 'setHeight', height: 22.5 } }));
  const groups = JSON.parse(handle.keyedScoreTimeline());
  const pattern = groups.find((group) => group.kind === 'patterns' && group.layers.length);
  if (pattern) {
    const layer = pattern.layers[0].key;
    const cell = { layer, index: 4, active: true };
    const paint = (updates) => ({ type: 'setPatternCells', updates });
    for (const invalid of [
      ['setPatternCells', [cell]],
      paint([[layer, 4, true]]),
      paint([{ ...cell, extra: true }]),
      paint([{ ...cell, index: -1 }]),
      paint([{ ...cell, index: 1_048_576 }]),
      paint([{ ...cell, active: 1 }]),
      { ...paint([cell]), extra: true },
      { type: 'restorePatternCells', updates: [cell] },
      { type: 'setPatternBeatsLength', length: 1.5 },
      { type: 'setPatternBeatsLength', length: 2, extra: true },
      { type: 'setPatternBeatsLength', length: 2_147_483_648 },
      { type: 'setPatternBeatsLength', length: 0 },
    ])
      expectError(() => apply({ ...patch, target: pattern.key, op: invalid }));
  }
  for (const update of [
    [target, 55],
    { target, height: 55, extra: true },
    { target, height: 22.5 },
  ]) {
    expectError(() => apply({ ...patch, op: { type: 'setHeights', updates: [update] } }));
  }
  expectError(() => apply({ ...patch, op: { type: 'resetHeights', layers: [target], extra: 1 } }));
  expectError(() =>
    apply({
      ...patch,
      target: groups[0].key,
      op: { type: 'setDefaultHeight', index: 1, extra: 1 },
    }),
  );
  expectError(() => apply({ ...patch, op: { type: 'restoreHeights', layers: [target] } }));
  expectError(() => apply({ ...patch, op: { type: 'setColor', color: 4294967296 } }));
  expectError(() => apply({ ...patch, target: JSON.parse(targets)[0].id }));
  if (save() !== before.xml || handle.revision() !== revision)
    throw new Error('Rejected layer patch changed the project');

  const steps = edits.map(({ path, op, code, rejected }) => {
    const current = handle.revision();
    const previous = save();
    const rowId = (slots) =>
      before.layers.find((layer) => layer.path.join('/') === slots.join('/')).id;
    const id = path.length === 1 ? groups[path[0]].key : rowId(path);
    if (op?.type === 'setPatternCells')
      op = { ...op, updates: op.updates.map((cell) => ({ ...cell, layer: rowId(cell.layer) })) };
    if (op?.type === 'setHeights')
      op = {
        ...op,
        updates: op.updates.map(({ target, height }) => ({ target: rowId(target), height })),
      };
    if (op?.type === 'resetHeights') op = { ...op, layers: op.layers.map(rowId) };
    const patch = { document, revision: current, target: id, op };
    let submit = () => apply(patch);
    if (code) {
      const [text, comment] = code;
      const input = handle.patch(
        undefined,
        JSON.stringify({ instrument: { target: id, text, comment } }),
      );
      submit = () => Boolean(handle.applyPatch(input));
    }
    let changed = false;
    if (rejected) expectError(submit);
    else changed = submit();
    const xml = save();
    if (changed) expectError(submit);
    const snapshot = capture();
    if (
      changed !== (xml !== previous) ||
      snapshot.xml !== xml ||
      handle.revision() !== current + Number(changed) ||
      handle.scoreTargets() !== targets ||
      JSON.stringify(snapshot.layers.map(({ id }) => id)) !== ids
    ) {
      throw new Error('Wrong layer revision, identity or save');
    }
    return { changed, ...snapshot };
  });
  reload(save());
  return { before, steps, reopened: capture() };
}

function exercisePatternGrid(handle, edits, sourceRow) {
  const save = () => handle.saveXml();
  const { document } = JSON.parse(handle.patch(undefined, '{}'));
  const source = sourceRow !== undefined;
  const rows = () => JSON.parse(handle.keyedScoreTimeline())[1].layers;
  function address() {
    const targets = JSON.parse(handle.patternGridTargets());
    if (source) {
      if (targets.length) throw new Error('Pattern sources appeared as placements');
      const row = rows()[sourceRow];
      return { row: row.key, target: row.objects[0].key };
    }
    const [{ id: target, name }, ...others] = targets;
    if (name !== 'Pattern C' || others.length || !target)
      throw new Error('Unexpected PatternObject targets');
    if (JSON.parse(handle.scoreObjectProperties(target)).kind !== 'patternObject')
      throw new Error('Missing common properties for PatternObject');
    return { target };
  }
  const initial = address();
  const apply = (patch) =>
    source
      ? handle.applyPatternSourceGrid(JSON.stringify(patch))
      : handle.applyPatternGrid(JSON.stringify(patch));
  const read = ({ row, target }) =>
    source ? handle.patternSourceGrid(row, target) : handle.patternGrid(target);
  const capture = (address) => {
    const { id, ...grid } = JSON.parse(read(address));
    if (id !== address.target) throw new Error('PatternObject snapshot changed identity');
    return { grid, xml: save(), csd: compilePair(handle, save) };
  };
  const before = capture(initial);
  if (source) {
    const revision = handle.revision();
    const { row, target } = initial;
    const op = { type: 'setRowName', row: 0, name: 'Rejected' };
    const patch = { document, revision, row, target, op };
    const [sibling, , generic] = rows();
    const wrongKind = { row: generic.key, target: generic.objects[0].key };
    expectError(() => read(wrongKind));
    expectError(() => handle.patternGrid(target));
    expectError(() => handle.scoreObjectProperties(target));
    expectError(() => handle.patternSourceGrid(sibling.key, target));
    expectError(() => handle.applyPatternGrid(JSON.stringify({ document, revision, target, op })));
    for (const invalid of [
      [document, revision, row, target, op],
      { document, revision, target, op },
      { ...patch, ...wrongKind },
      { ...patch, row: sibling.key },
      { ...patch, target: sibling.objects[0].key },
      { ...patch, extra: true },
      { ...patch, op: ['setRowName', 0, 'Rejected'] },
      { ...patch, op: { ...op, extra: true } },
      { ...patch, op: { type: 'restore' } },
    ])
      expectError(() => apply(invalid));
    if (handle.revision() !== revision || save() !== before.xml)
      throw new Error('Rejected Pattern source edit changed the project');
  }
  const rejectionMessages = {
    dimension: 'Pattern grid dimension must be between 1 and 64',
    row: 'Pattern row index outside the authored list',
    step: 'Pattern step index outside the authored row',
    text: 'Project text contains a character forbidden in XML 1.0',
  };
  let lastPatch;
  const steps = edits.map(({ op, invalid }) => {
    const revision = handle.revision();
    const patch = { document, revision, ...initial, op };
    let changed = false;
    if (invalid) {
      const error = expectError(() => apply(patch));
      if (error.message !== rejectionMessages[invalid]) throw error;
    } else {
      changed = apply(patch);
    }
    if (changed) {
      const stale = expectError(() => apply(patch));
      if (!/stale/i.test(stale.message)) throw stale;
    }
    const next = address();
    if (next.target !== initial.target || next.row !== initial.row)
      throw new Error('PatternObject targets changed after editing the grid');
    if (handle.revision() !== revision + Number(changed))
      throw new Error('Wrong pattern grid revision');
    lastPatch = patch;
    return { changed, ...capture(initial) };
  });

  const xml = save();
  const report = JSON.parse(handle.loadXml(xml, 'saved.blue', 'reload'));
  if (!report.ok || save() !== xml) throw new Error('PatternObject canonical reload failed');
  const reopened = address();
  if (reopened.target === initial.target)
    throw new Error('PatternObject ID survived document replacement');
  expectError(() => read(initial));
  const foreign = expectError(() => apply(lastPatch));
  if (!/wrong document/i.test(foreign.message)) throw foreign;
  return { before, steps, reopened: capture(reopened), diagnostics: report.diagnostics };
}

function exerciseClipRoll(handle, op) {
  const first = { sceneId: 'first', groupId: 'group', trackId: 'music' };
  const slot = { ...first, sceneId: 'second' };
  const { document, revision } = JSON.parse(handle.clipsSnapshot());
  const patch = { document, revision, slot, target: 'two', op };
  const apply = (edit) => handle.applyClipsPianoRoll(JSON.stringify(edit));
  function read(owner, target) {
    const roll = JSON.parse(handle.clipsPianoRoll(JSON.stringify(owner), target));
    if (roll.id !== target) throw new Error('Wrong Clips roll');
    return { notes: roll.notes, noteDetails: roll.noteDetails };
  }
  function capture() {
    return {
      rolls: [read(first, 'one'), read(slot, 'two')],
      xml: handle.saveXml(),
      launcher: JSON.parse(handle.prepareClipScore()).clips,
    };
  }
  const before = capture();
  expectError(() => read(first, 'two'));
  expectError(() => read({ ...first, trackId: 'other' }, 'text'));
  expectError(() => apply({ ...patch, slot: first }));
  expectError(() => apply({ ...patch, target: 'one' }));
  expectError(() => apply({ ...patch, op: { ...op, index: 1 } }));
  if (handle.revision() !== revision || handle.saveXml() !== before.xml)
    throw new Error('Rejected Clips edit changed the project');

  const changed = apply(patch);
  expectError(() => apply(patch));
  if (!changed || handle.revision() !== revision + 1) throw new Error('Wrong Clips roll revision');
  const after = capture();
  const report = JSON.parse(handle.loadXml(after.xml, 'saved.blue', 'reload'));
  if (!report.ok || handle.saveXml() !== after.xml) throw new Error('Clips roll reload failed');
  const foreign = expectError(() => apply({ ...patch, revision: handle.revision() }));
  if (!/wrong document/i.test(foreign.message)) throw foreign;
  return {
    before,
    steps: [{ changed, ...after }],
    reopened: capture(),
    diagnostics: report.diagnostics,
  };
}

function exercisePianoRoll(handle, edits, sourceRow) {
  const save = () => handle.saveXml();
  const { document } = JSON.parse(handle.patch(undefined, '{}'));
  const source = sourceRow !== undefined;
  const rows = () => JSON.parse(handle.keyedScoreTimeline())[1].layers;
  function targets() {
    const placed = JSON.parse(handle.pianoRollTargets());
    if (!source) return placed;
    const row = rows()[sourceRow];
    const id = row.objects[0].key;
    if (placed.length !== 1 || placed[0].id === id)
      throw new Error('Wrong placed PianoRoll targets for Pattern fixture');
    return [{ row: row.key, id }];
  }
  const originalTargets = targets();
  const [target] = originalTargets;
  const ids = originalTargets.map(({ id }) => id);
  if (ids.length !== (source ? 1 : 3) || new Set(ids).size !== ids.length)
    throw new Error('Unexpected PianoRoll targets');
  const apply = (patch) =>
    source
      ? handle.applyPatternSourcePianoRoll(JSON.stringify(patch))
      : handle.applyPianoRoll(JSON.stringify(patch));
  const capture = (currentTargets) => {
    const rolls = currentTargets.map(({ id, name, row }, index) => {
      if (source) {
        const { id: reported, ...roll } = JSON.parse(handle.patternSourcePianoRoll(row, id));
        if (reported !== id) throw new Error('Wrong PianoRoll source');
        return roll;
      }
      const { id: reported, ...roll } = JSON.parse(handle.pianoRoll(id));
      const props = JSON.parse(handle.scoreObjectProperties(id));
      if (
        reported !== id ||
        name !== 'PianoRoll' ||
        props.kind !== 'pianoRoll' ||
        props.start.beats !== [5, 0, 2][index]
      )
        throw new Error('Wrong PianoRoll placement');
      return roll;
    });
    return { rolls, xml: save(), csd: compilePair(handle, save) };
  };
  const before = capture(originalTargets);
  if (source) {
    const revision = handle.revision();
    const op = edits[0].op;
    const patch = { document, revision, target: target.id, op };
    const sibling = rows()[0];
    expectError(() => handle.pianoRoll(target.id));
    expectError(() => handle.applyPianoRoll(JSON.stringify(patch)));
    expectError(() => handle.patternSourcePianoRoll(sibling.key, target.id));
    expectError(() => apply(patch));
    expectError(() => apply({ ...patch, row: sibling.key }));
    expectError(() => apply({ ...patch, row: target.row, target: sibling.objects[0].key }));
    if (handle.revision() !== revision || save() !== before.xml)
      throw new Error('Rejected Pattern PianoRoll edit changed the project');
  }
  const messages = {
    empty: 'No piano roll notes selected',
    duplicate: 'Piano roll note index appears more than once',
    index: 'Piano roll note index outside the authored list',
    pitch: 'Piano roll note pitch outside the authored grid',
    time: 'Piano roll note start and end must be finite',
    start: 'Piano roll note start must be nonnegative',
    fieldDefault: 'Piano roll note field default is outside its declared range after conversion',
    fieldCount: 'Piano roll note has more fields than the target roll',
    definitionIndex: 'Piano roll field index outside the authored list',
    definitionName: 'Piano roll field name must be nonempty and usable in a template',
    definitionDuplicate: 'Piano roll field name already exists',
    definitionContents:
      'Piano roll field requires finite bounds and a default that fits its type and range',
    definitionReferenced: 'Piano roll field is referenced by a note template',
    fieldValue: 'Piano roll note field value is outside its declared range',
    template: 'Piano roll note template contains a character forbidden in XML 1.0',
    propertyText: 'Project text contains a character forbidden in XML 1.0',
    templateCollision: 'Piano roll template matches an explicit note override',
    scaleCount:
      'Scala scale must declare between 1 and 4096 intervals and contain all declared intervals',
    scaleCents: 'Invalid Scala cents',
    scaleRatio: 'Invalid Scala ratio',
    scaleInterval: 'Scala interval must produce a positive finite ratio',
    baseFrequency: 'Piano roll base frequency must be finite and positive',
    pitchMethod: 'Piano roll pitch generation method must be 0, 1, or 2',
    transposition: 'Piano roll transposition must be a signed 32-bit integer',
    snapValue: 'Unknown piano roll snap value',
    timeDisplay: 'Unknown piano roll time display',
    duration: 'Piano roll note duration must be positive and advance past start',
  };
  let lastPatch;
  const steps = edits.map(({ op, invalid }) => {
    const revision = handle.revision();
    const patch = { document, revision, row: target.row, target: target.id, op };
    let changed = false;
    if (invalid) {
      const error = expectError(() => apply(patch));
      if (error.message !== messages[invalid]) throw error;
    } else {
      changed = apply(patch);
    }
    if (changed) {
      const stale = expectError(() => apply(patch));
      if (!/stale/i.test(stale.message)) throw stale;
    }
    if (
      handle.revision() !== revision + Number(changed) ||
      JSON.stringify(targets()) !== JSON.stringify(originalTargets)
    )
      throw new Error('Wrong PianoRoll revision or target after an edit');
    lastPatch = patch;
    return { changed, ...capture(originalTargets) };
  });

  const xml = save();
  const report = JSON.parse(handle.loadXml(xml, 'saved.blue', 'reload'));
  if (!report.ok || save() !== xml) throw new Error('PianoRoll canonical reload failed');
  const reopenedTargets = targets();
  if (reopenedTargets.length !== ids.length || reopenedTargets.some(({ id }) => ids.includes(id)))
    throw new Error('PianoRoll targets survived document replacement');
  for (const id of ids) expectError(() => handle.pianoRoll(id));
  if (source) expectError(() => handle.patternSourcePianoRoll(target.row, target.id));
  const foreign = expectError(() => apply(lastPatch));
  if (!/wrong document/i.test(foreign.message)) throw foreign;
  return { before, steps, reopened: capture(reopenedTargets), diagnostics: report.diagnostics };
}

function exerciseObjectProperties(handle, edits, reload) {
  const save = () => handle.saveXml();
  const read = () => JSON.parse(handle.scoreObjectPropertiesTargets());
  const apply = (patch) => handle.applyScoreObjectProperties(JSON.stringify(patch));
  const capture = () => ({
    objects: read().map(({ id: _id, ...object }) => object),
    timeline: readTimeline(handle),
    xml: save(),
    csd: compilePair(handle, save),
  });
  const before = capture();
  const ids = read().map(({ id }) => id);
  if (new Set(ids).size !== ids.length || ids.some((id) => typeof id !== 'string' || !id)) {
    throw new Error('Missing or duplicate score object property target');
  }
  const { document, revision } = JSON.parse(handle.patch(undefined, '{}'));
  const target = ids[1];
  const op = { type: 'setStart', beats: 1, timeBase: 'FRAME' };
  const patch = { document, revision, target, op };
  const invalid = [
    [document, revision, target, op],
    { ...patch, op: ['setStart', 1, 'FRAME'] },
    { ...patch, op: { ...op, timeBase: 'TICKS' } },
    { ...patch, op: { type: 'setDuration', beats: 1, timeBase: { BBT: null } } },
    { ...patch, op: { type: 'setTimeBehavior', behavior: { REPEAT: null } } },
    { ...patch, op: { ...op, beats: null } },
    { ...patch, op: { ...op, history: true } },
    { ...patch, op: { type: 'restore' } },
    { ...patch, history: true },
    { ...patch, target: JSON.parse(handle.scoreTargets())[0].id },
  ];
  for (const candidate of invalid) expectError(() => apply(candidate));
  expectError(() => handle.scoreObjectProperties('missing'));
  if (JSON.stringify(capture()) !== JSON.stringify(before) || handle.revision() !== revision) {
    throw new Error('Invalid score object property patch changed the project');
  }

  const steps = edits.map(({ index, op, rejected }) => {
    const revision = handle.revision();
    const prior = save();
    const target = ids[index];
    const patch = { document, revision, target, op };
    let changed = false;
    if (rejected) expectError(() => apply(patch));
    else changed = apply(patch);
    const xml = save();
    if (changed) expectError(() => apply(patch));
    const objects = read();
    if (
      handle.revision() !== revision + Number(changed) ||
      changed !== (xml !== prior) ||
      save() !== xml ||
      !objects.every(({ id }, index) => id === ids[index]) ||
      objects.length !== ids.length ||
      JSON.stringify(JSON.parse(handle.scoreObjectProperties(target))) !==
        JSON.stringify(objects[index])
    ) {
      throw new Error('Wrong score object property revision, identity or save');
    }
    return { changed, ...capture() };
  });
  reload(save());
  expectError(() => apply(patch));
  expectError(() => handle.scoreObjectProperties(target));
  return { before, steps, reopened: capture() };
}

function exerciseSelection(handle, { group, row, delta = 2, transform, replacement }, reload) {
  const save = () => handle.saveXml();
  const readLayers = () => readTimeline(handle).groups[group].layers;
  const copy = (targets) => JSON.parse(handle.copyScoreSelection(JSON.stringify(targets)));
  const apply = (patch) => JSON.parse(handle.applySelection(JSON.stringify(patch)));
  const capture = () => ({
    xml: save(),
    timeline: readTimeline(handle),
    csd: compilePair(handle, save),
  });
  const before = capture();
  const { document, revision } = JSON.parse(handle.patch(undefined, '{}'));
  const base = { document, revision };
  if (transform || replacement) {
    const track = () => JSON.parse(handle.keyedScoreTimeline())[group].layers[row];
    const { objects, clips } = track();
    const object = objects[0].target;
    const { key: clip, slot } = clips[0];
    const other = readTimeline(handle).groups[0].layers[0].objects[0].target;
    const arrange = (targets) => ({
      ...base,
      op: replacement
        ? { type: 'replaceTrackAudio', targets, xml: replacement }
        : { type: 'transform', targets, transform },
    });
    for (const rejected of [
      [clip, clip],
      [object, clip, other],
    ]) {
      expectError(() => apply(arrange(rejected)));
    }
    if (replacement) {
      expectError(() => apply(arrange([clip, object])));
      const malformed = arrange([clip]);
      malformed.op.xml = '<audioClip/>';
      expectError(() => apply(malformed));
    } else {
      const invalid = arrange([clip, object]);
      invalid.op.transform = { kind: 'shift', beats: -2 };
      expectError(() => apply(invalid));
    }
    if (save() !== before.xml || handle.revision() !== revision || track().clips[0].key !== clip)
      throw new Error('Invalid Track selection changed the document');
    const edit = arrange(replacement ? [clip] : [clip, object]);
    const change = apply(edit);
    expectError(() => apply(edit));
    const moved = track();
    if (
      handle.revision() !== revision + 1 ||
      moved.objects[0].target !== object ||
      moved.clips[0].slot !== slot
    )
      throw new Error('Track selection lost a neighbor or committed more than once');
    if (replacement) {
      const key = moved.clips[0].key;
      if (
        change?.type !== 'added' ||
        key === clip ||
        change.targets.length !== 1 ||
        change.targets[0] !== key ||
        moved.clips[1].key !== clips[1].key
      )
        throw new Error('Track replacement must identify the new clip and retain its source');
    } else if (change?.type !== 'moved' || moved.clips[0].key !== clip)
      throw new Error('Track transform lost an identity');
    const snapshot = () => {
      const { startBeat, durationBeats } = track().clips[0];
      return { ...capture(), clip: { startBeat, durationBeats } };
    };
    const arranged = snapshot();
    reload(arranged.xml);
    return { before, arranged, reopened: snapshot() };
  }
  const layers = JSON.parse(handle.editableScoreLayers());
  const layer = (row) => layers.find(({ path }) => path.join('/') === group + '/' + row).id;
  const targets = [readLayers()[row].objects[0].target, readLayers()[row + 1].objects[0].target];
  const moves = (offset) =>
    targets.map((target, index) => ({ target, layer: layer(row + index + offset) }));
  const move = { type: 'move', moves: moves(1), delta };
  const patch = { ...base, op: move };
  expectError(() => apply([document, revision, move]));
  expectError(() => apply({ ...patch, op: ['move', moves(1), 2] }));
  expectError(() => apply({ ...patch, op: { type: 'restore' } }));
  expectError(() => apply({ ...patch, history: true }));
  expectError(() => apply({ ...patch, op: { ...move, history: true } }));
  expectError(() => apply({ ...patch, op: { ...move, moves: [[targets[0], layer(row + 1)]] } }));
  expectError(() =>
    apply({ ...patch, op: { ...move, moves: [{ ...moves(1)[0], destination: layer(row) }] } }),
  );
  expectError(() => apply({ ...base, op: { type: 'remove', targets: [targets[0], 'missing'] } }));
  expectError(() => copy([targets[0], 'missing']));
  expectError(() => copy([targets[0], targets[0]]));
  if (
    apply({ ...base, op: { type: 'move', moves: moves(0), delta: 0 } }) !== null ||
    save() !== before.xml ||
    handle.revision() !== revision
  )
    throw new Error('Rejected or no-op selection changed the document');

  const commit = (op) => {
    const revision = handle.revision();
    const patch = { document, revision, op };
    const previous = save();
    const result = apply(patch);
    const committed = save();
    expectError(() => apply(patch));
    if (
      !result ||
      previous === committed ||
      save() !== committed ||
      handle.revision() !== revision + 1
    )
      throw new Error('Selection did not commit exactly once');
    return result;
  };
  const verifyTargets = (result, type, expected) => {
    if (result.type !== type || JSON.stringify(result.targets) !== JSON.stringify(expected))
      throw new Error('Wrong selection change or targets');
  };
  const lastTargets = (start) =>
    readLayers()
      .slice(start, start + 2)
      .map(({ objects }) => objects.at(-1).target);

  verifyTargets(commit(move), 'moved', targets);
  if (JSON.stringify(lastTargets(row + 1)) !== JSON.stringify(targets))
    throw new Error('Move did not preserve the selected IDs');
  const moved = capture();

  const clipboard = copy(targets);
  if (
    handle.revision() !== revision + 1 ||
    save() !== moved.xml ||
    JSON.stringify(copy([...targets].reverse())) !== JSON.stringify(clipboard)
  )
    throw new Error('Copy changed the document or depended on selection order');
  verifyTargets(commit({ type: 'remove', targets }), 'removed', targets);
  const cut = capture();
  if (cut.timeline.targets.some(({ id }) => targets.includes(id)))
    throw new Error('Cut retained a removed ID');

  const paste = { type: 'paste', clipboard, layer: layer(row), start: 8 };
  const beforePaste = { document, revision: handle.revision(), op: paste };
  expectError(() => apply({ ...beforePaste, op: { ...paste, layer: layer(row + 2) } }));
  expectError(() =>
    apply({ ...beforePaste, op: { ...paste, clipboard: { ...clipboard, history: true } } }),
  );
  const forged = structuredClone(clipboard);
  forged.entries[1].xml = forged.entries[1].xml.replace(
    'blue.soundObject.GenericScore',
    'blue.soundObject.PolyObject',
  );
  expectError(() => apply({ ...beforePaste, op: { ...paste, clipboard: forged } }));
  const missing = structuredClone(clipboard);
  missing.entries[0].xml = missing.entries[0].xml.replace(/<score>[\s\S]*?<\/score>/, '');
  expectError(() => apply({ ...beforePaste, op: { ...paste, clipboard: missing } }));
  if (save() !== cut.xml || handle.revision() !== beforePaste.revision)
    throw new Error('Rejected paste changed the document');
  const added = commit(paste);
  verifyTargets(added, 'added', lastTargets(row));
  if (added.targets.some((id) => before.timeline.targets.some((target) => target.id === id)))
    throw new Error('Paste reused an existing project ID');
  const pasted = capture();
  reload(save());
  expectError(() => apply({ ...beforePaste, revision: handle.revision() }));
  return { before, moved, cut, pasted, reopened: capture() };
}

function exerciseStructure(handle, start, reload) {
  const save = () => handle.saveXml();
  const readLayers = () => handle.editableScoreLayers();
  const initialLayers = readLayers();
  const layer = JSON.parse(initialLayers).find(({ path }) => path.join('/') === '0/1');
  const snapshot = () => ({
    layers: JSON.parse(readLayers()),
    xml: save(),
    csd: compilePair(handle, save),
    timeline: readTimeline(handle),
  });
  const apply = (patch) => handle.applyStructure(JSON.stringify(patch));
  const { document, revision } = JSON.parse(handle.patch(undefined, '{}'));
  function submit(op) {
    const revision = handle.revision();
    const patch = { document, revision, op };
    if (apply(patch) !== true) throw new Error('Structure did not change');
    const xml = save();
    expectError(() => apply(patch));
    if (save() !== xml || handle.revision() !== revision + 1 || readLayers() !== initialLayers)
      throw new Error('Wrong structure revision, layer or save');
  }
  const original = save();
  const targets = () => JSON.parse(handle.scoreTargets());
  const [neighbor] = targets();
  const op = { type: 'create', layer: layer.id, start };
  expectError(() => apply([document, revision, op]));
  expectError(() => apply({ document, revision, op: ['create', layer.id, start] }));
  expectError(() => apply({ document, revision, op, history: true }));
  expectError(() => apply({ document, revision, op: { ...op, history: true } }));
  expectError(() => apply({ document, revision, op: { type: 'restore', target: neighbor.id } }));
  expectError(() => apply({ document, revision, op: { ...op, layer: neighbor.id } }));
  const remove = { type: 'removeLayers', layers: [layer.id], removeEmptyGroups: false };
  for (const invalid of [
    ['removeLayers', remove.layers, false],
    { ...remove, history: true },
    { ...remove, removeEmptyGroups: 0 },
    { type: 'removeLayers', layers: remove.layers },
    { type: 'restoreLayers', layers: remove.layers },
  ]) {
    expectError(() => apply({ document, revision, op: invalid }));
  }
  if (save() !== original || handle.revision() !== revision)
    throw new Error('Rejected structure patch changed the project');

  submit(op);
  const source = targets()[1];
  const created = snapshot();
  submit({ type: 'duplicate', target: source.id });
  const copy = targets()[2];
  if (copy.id === source.id || copy.text !== source.text)
    throw new Error('Duplicate lost identity or source text');
  const duplicated = snapshot();

  handle.applyPatch(handle.patch(copy.id, JSON.stringify({ scoreText: 'i1 0 2 550 0.2' })));
  const edited = snapshot();
  submit({ type: 'delete', target: source.id });
  const deleted = snapshot();
  const [remainingNeighbor, remainingCopy] = targets();
  if (remainingNeighbor.id !== neighbor.id || remainingCopy.id !== copy.id)
    throw new Error('Deleting a phrase changed a surviving target');
  const remainingRevision = handle.revision();
  expectError(() =>
    apply({ document, revision: remainingRevision, op: { type: 'delete', target: source.id } }),
  );
  if (save() !== deleted.xml || handle.revision() !== remainingRevision)
    throw new Error('A deleted target still accepts edits');
  reload(deleted.xml);
  return { created, duplicated, edited, deleted, reopened: snapshot() };
}

function exerciseAuthoring(handle, steps, name) {
  const save = () => handle.saveXml();
  const snapshot = () => ({
    layers: JSON.parse(handle.editableScoreLayers()),
    xml: save(),
    csd: compilePair(handle, save),
    timeline: readTimeline(handle),
  });
  const apply = (patch) => handle.applyStructure(JSON.stringify(patch));
  const snapshots = { before: snapshot() };
  for (const { name: stage, op, reject } of steps) {
    const { document, revision } = JSON.parse(handle.patch(undefined, '{}'));
    const keyedTimeline = handle.keyedScoreTimeline();
    const groups = JSON.parse(keyedTimeline);
    const row = (path, timeline = groups) => {
      let layer = timeline[path[0]].layers[path[1]];
      for (let i = 2; i < path.length; i += 2) layer = layer.objects[path[i]].layers[path[i + 1]];
      return layer;
    };
    const live = { ...op };
    if (Array.isArray(op.group))
      live.group = row(op.group.slice(0, -1)).objects[op.group.at(-1)].key;
    else if (op.group !== undefined) live.group = groups[op.group].key;
    if (op.layers) live.layers = op.layers.map((path) => row(path).key);
    if (op.layer) live.layer = row(op.layer).key;
    if (op.target) {
      const object = row(op.target.slice(0, -1)).objects[op.target.at(-1)];
      live.target = object.target ?? object.key;
    }
    const patch = { document, revision, op: live };
    if (!reject && !apply(patch)) throw new Error(name + ': no edit for ' + stage);
    const xml = save();
    expectError(() => apply(patch));
    if (save() !== xml || handle.revision() !== revision + Number(!reject))
      throw new Error(name + ': rejected or stale edit published for ' + stage);
    if (!reject && op.type === 'moveLayer') {
      const destination = [...op.layer.slice(0, -1), op.index];
      const moved = row(destination, JSON.parse(handle.keyedScoreTimeline()));
      if (JSON.stringify(moved) !== JSON.stringify(row(op.layer)))
        throw new Error(name + ': moving a layer changed its identity or contents at ' + stage);
    }
    if (reject && keyedTimeline !== handle.keyedScoreTimeline())
      throw new Error(name + ': rejected edit changed keyed timeline for ' + stage);
    snapshots[stage] = snapshot();
  }
  const final = snapshots[steps.at(-1).name];
  const report = JSON.parse(handle.loadXml(final.xml, 'saved.blue', 'reload'));
  if (!report.ok || report.diagnostics.length || save() !== final.xml)
    throw new Error('Unstable authoring save for ' + name + ': ' + JSON.stringify(report));
  snapshots.reopened = snapshot();
  return snapshots;
}

function exerciseArrangement(handle, edits) {
  const save = () => handle.saveXml();
  const targets = () => JSON.parse(handle.instrumentTargets());
  const includeOpcodes = edits.some(({ op }) => op?.type === 'opcode');
  const read = (target) => JSON.parse(handle.instrumentOpcodeState(target));
  const snapshot = () => ({
    targets: targets().map(({ id: _id, ...target }) => target),
    ...(includeOpcodes && {
      udoLists: {
        project: opcodeListSnapshot(handle, JSON.parse(handle.projectOpcodeState())),
        instruments: targets()
          .filter(({ kind }) =>
            [
              'blue.orchestra.GenericInstrument',
              'blue.orchestra.BlueSynthBuilder',
              'blue.orchestra.PythonInstrument',
              'blue.orchestra.JavaScriptInstrument',
            ].includes(kind),
          )
          .map(({ arrangementId, id }) => ({
            arrangementId,
            ...opcodeListSnapshot(handle, read(id)),
          })),
      },
    }),
    xml: save(),
    csd: compilePair(
      handle,
      save,
      targets().some(
        ({ kind, enabled }) =>
          enabled &&
          ['blue.orchestra.PythonInstrument', 'blue.orchestra.JavaScriptInstrument'].includes(kind),
      ),
    ),
  });
  const ids = new Map(targets().map(({ id, arrangementId }) => [arrangementId, id]));
  const apply = (input) => JSON.parse(handle.applyArrangement(JSON.stringify(input)));
  const patch = () => JSON.parse(handle.patch(undefined, '{}'));
  const before = snapshot();
  let previous = before;
  let replayLastPatch;
  const steps = edits.map(({ op, edit, copy, remember, outcome, reject, opcodeOwner }) => {
    const { document, revision } = patch();
    if (edit) {
      const identities = () =>
        JSON.stringify(targets().map(({ arrangementId, id }) => [arrangementId, id]));
      const beforeIds = identities();
      const checkIds = (stage) => {
        if (identities() !== beforeIds)
          throw new Error('Instrument identity changed after ' + stage);
      };
      const input = handle.patch(
        undefined,
        JSON.stringify({ instrument: { ...edit, target: ids.get(edit.target) } }),
      );
      const inverse = handle.applyPatch(input);
      checkIds('text edit');
      replayLastPatch = () => handle.applyPatch(input);
      const changed = snapshot();
      if (changed.xml === previous.xml) throw new Error('Instrument text patch made no change');
      const redo = handle.applyPatch(inverse);
      checkIds('text undo');
      if (JSON.stringify(snapshot()) !== JSON.stringify(previous))
        throw new Error('Instrument text inverse did not restore original content');
      handle.applyPatch(redo);
      checkIds('text redo');
      if (JSON.stringify(snapshot()) !== JSON.stringify(changed))
        throw new Error('Instrument text redo did not restore edited content');
    } else {
      const wire = { ...op };
      if (op.target !== undefined) wire.target = ids.get(op.target);
      if (op.insertAfter !== undefined) wire.insertAfter = ids.get(op.insertAfter);
      if (copy !== undefined) wire.clipboard = JSON.parse(handle.copyInstrument(ids.get(copy)));
      if (op.type === 'opcode') {
        const { opcodes } = read(ids.get(opcodeOwner ?? op.target));
        wire.edit = { ...op.edit };
        for (const key of ['id', 'after']) {
          if (typeof wire.edit[key] === 'number') wire.edit[key] = opcodes[wire.edit[key]].id;
        }
      }
      const input = { document, revision, op: wire };
      let change = null;
      if (reject) expectError(() => apply(input));
      else change = apply(input);
      if ((change?.action ?? null) !== outcome)
        throw new Error('Unexpected arrangement edit result for ' + op.type);
      if (handle.revision() !== revision + Number(outcome !== null))
        throw new Error('Incorrect arrangement revision after ' + op.type);
      if (remember) {
        if ([...ids.values()].includes(change.target))
          throw new Error('Arrangement edit reused a target key');
        ids.set(remember, change.target);
      } else if (change && change.target !== wire.target)
        throw new Error('Arrangement edit changed a different target');
      if (outcome !== null) {
        replayLastPatch = () => apply(input);
        expectError(replayLastPatch);
      }
      const present = new Set(targets().map(({ id }) => id));
      const affected = change?.target;
      if (affected && present.has(affected) === (op.type === 'remove'))
        throw new Error('Arrangement target did not survive or detach as expected');
    }
    const next = snapshot();
    if ((next.xml !== previous.xml) !== (outcome !== null))
      throw new Error('Incorrect XML after arrangement edit');
    if (outcome === null && JSON.stringify(next) !== JSON.stringify(previous))
      throw new Error('No-op arrangement edit changed the snapshot');
    previous = next;
    return { ...next, outcome: edit ? 'text' : outcome };
  });
  const report = JSON.parse(handle.loadXml(previous.xml, 'saved.blue', 'arrangement-reload'));
  if (!report.ok) throw new Error('Arrangement reload failed');
  expectError(replayLastPatch);
  const reopened = snapshot();
  if (JSON.stringify(reopened) !== JSON.stringify(previous))
    throw new Error('Arrangement XML reload changed the snapshot');
  if (targets().some(({ id }) => [...ids.values()].includes(id)))
    throw new Error('Arrangement reload reused a target key');
  return { before, steps, reopened, diagnostics: report.diagnostics };
}

function exerciseMixer(handle, edits) {
  const save = () => handle.saveXml();
  const read = () => JSON.parse(handle.mixerSnapshot());
  const gateAware = edits.some(({ op }) =>
    ['setChannelGates', 'renameGroup', 'setExtraRenderTime'].includes(op.type),
  );
  const levelAware = edits.some(({ op }) => op.type === 'setChannelLevel');
  const effectOpcodeAware = edits.some(({ op }) => op.edits?.some(({ type }) => type === 'opcode'));
  const readEffectOpcodes = (target) => JSON.parse(handle.effectOpcodeState(target));
  const sendAware = edits.some(({ op }) =>
    [
      'addSend',
      'moveSend',
      'moveEntryTo',
      'setSendDestination',
      'setSendAmount',
      'duplicateSend',
      'pasteSend',
      'pasteChainEntries',
    ].includes(op.type),
  );
  const routingAware =
    sendAware ||
    edits.some(({ op }) =>
      ['setOutput', 'addSubchannel', 'renameSubchannel', 'removeSubchannel'].includes(op.type),
    );
  const sendKeys = new Map();
  const snapshot = () => {
    const {
      enabled,
      extraRenderTime,
      metersEnabled,
      meterProfile,
      outputChannels,
      channels,
      panningEnabled,
      panLawDb,
      panOffCenterBoost,
    } = read();
    if (sendAware) {
      const destinations = new Map(
        channels.filter(({ kind }) => kind !== 'source').map(({ name, id }) => [name, id]),
      );
      const parameters = new Set();
      for (const { pre, post } of channels) {
        for (const { id, kind, name, send } of [...pre, ...post]) {
          if (kind !== 'send') continue;
          const destination = destinations.get(name || 'Master');
          if (!destination || send?.destination !== destination || send.issue !== null)
            throw new Error('Wrong destination key for mixer send to ' + name);
          const { parameterId } = send;
          if (!parameterId || parameters.has(parameterId))
            throw new Error('Missing or duplicate send amount parameter ' + parameterId);
          if (sendKeys.has(parameterId) && sendKeys.get(parameterId) !== id)
            throw new Error('Mixer send changed its entry key for ' + parameterId);
          parameters.add(parameterId);
          sendKeys.set(parameterId, id);
        }
      }
    }
    const describe = (entries) =>
      entries.map(({ kind, name, enabled, send }) => ({
        kind,
        name,
        enabled,
        ...(sendAware &&
          send && {
            send: {
              amount: send.amount,
              amountAutomated: send.amountAutomated,
              parameterId: send.parameterId,
            },
          }),
      }));
    const groups = [];
    let lastStart;
    for (const channel of channels) {
      if (channel.trackGroupStart !== null && channel.trackGroupStart !== lastStart) {
        lastStart = channel.trackGroupStart;
        groups.push({ association: channel.groupAssociation, name: channel.group });
      }
    }
    const playback =
      gateAware || levelAware || routingAware ? JSON.parse(handle.toRealtimePlaybackCSD()) : null;
    const gates = gateAware
      ? (playback.mixerGateBindings?.gates ?? []).map((g) => g.initial)
      : undefined;
    const linkedTracks = gateAware
      ? JSON.parse(handle.scoreLayerTargets())
          .filter(({ name }) => name === 'Track One')
          .map(({ name, muted, solo, muteSoloAuthority }) => ({
            name,
            muted,
            solo,
            muteSoloAuthority,
          }))
      : undefined;
    return {
      state: {
        enabled,
        metersEnabled,
        meterProfile,
        outputChannels,
        panningEnabled,
        panLawDb,
        panOffCenterBoost,
        ...(gateAware && { extraRenderTime, groups, gates, linkedTracks }),
        channels: channels.map(
          ({
            kind,
            name,
            output,
            level,
            levelAutomated,
            panMode,
            pan,
            panWidth,
            dualPanLeft,
            dualPanRight,
            panAutomated,
            muted,
            solo,
            pre,
            post,
            soloAvailable,
            soloEffective,
            outputIncluded,
            outputExcludedBySolo,
            hasIncludedSend,
            hasAudibleRoute,
            reachesAudibleOutput,
          }) => ({
            kind,
            name,
            ...(routingAware && { output }),
            level,
            levelAutomated,
            panMode,
            pan,
            panWidth,
            dualPanLeft,
            dualPanRight,
            panAutomated,
            ...(gateAware && {
              muted,
              solo,
              soloAvailable,
              soloEffective,
              outputIncluded,
              outputExcludedBySolo,
              hasIncludedSend,
              hasAudibleRoute,
              reachesAudibleOutput,
            }),
            pre: describe(pre),
            post: describe(post),
          }),
        ),
      },
      xml: save(),
      csd: compilePair(handle, save),
      ...(effectOpcodeAware && {
        effectUdos: channels
          .flatMap(({ pre, post }) => [...pre, ...post])
          .filter(({ kind }) => kind === 'effect')
          .map(({ id }) => opcodeListSnapshot(handle, readEffectOpcodes(id))),
      }),
      ...(routingAware && {
        routingPlayback: {
          parameters: playback.parameters,
          mixerGateBindings: playback.mixerGateBindings,
        },
      }),
      ...(levelAware && {
        levelParameters: playback.parameters
          .filter(({ name }) => name === 'Volume')
          .map(({ uniqueId, value, automationEnabled }) => ({
            uniqueId,
            value,
            automationEnabled,
          })),
      }),
    };
  };
  const ids = () =>
    read().channels.flatMap(({ pre, post }) => [...pre, ...post].map(({ id }) => id));
  const channelIds = () => read().channels.map(({ id }) => id);
  let expectedChannels = channelIds();
  const initialIds = ids();
  const seenIds = new Set([...initialIds, ...expectedChannels]);
  if (
    seenIds.size !== initialIds.length + expectedChannels.length ||
    [...seenIds].some((id) => typeof id !== 'string' || !id)
  )
    throw new Error('Missing or duplicate mixer target');
  const master = read().channels.find(({ kind }) => kind === 'master');
  const bus = read().channels.find(({ kind }) => kind === 'submix');
  const source = read().channels.find(({ name }) => name === '1');
  const track = read().channels.find(({ association }) => association === 'trk-1');
  const monitor = read().channels.find(({ name }) => name === 'Monitor');
  const targets = {
    first: master.pre[0].id,
    second: master.post[0].id,
    pass: source.pre[0].id,
    send: source.pre[1].id,
    'channel:source': source.id,
    'channel:track': track?.id,
    'channel:bus': bus.id,
    'channel:monitor': monitor?.id,
    'channel:master': master.id,
  };
  const apply = (patch) => handle.applyMixer(JSON.stringify(patch));
  const { document, revision } = JSON.parse(handle.patch(undefined, '{}'));
  const op = { type: 'moveEntry', target: targets.first, tap: 'post', index: 0 };
  const patch = { document, revision, op };
  const placed = { ...op, type: 'moveEntryTo', channel: source.id };
  const level = { type: 'setChannelLevel', target: source.id, level: -12 };
  const mode = { type: 'setPanMode', target: source.id, mode: 'dualPan' };
  const pan = { type: 'setPanValue', target: source.id, control: 'width', value: 0.7 };
  const before = snapshot();
  const original = handle.mixerSnapshot();
  const badTransfers = [];
  if (edits.some(({ op }) => op.type === 'pasteEffect' || op.type === 'pasteEffectBefore')) {
    const effect = JSON.parse(handle.copyEffect(targets.first));
    const pasting = { type: 'pasteEffect', channel: bus.id, tap: 'pre', effect };
    const invalidEffects = [
      Object.values(effect),
      { ...effect, version: 2 },
      { ...effect, effectXml: '<effect/>' },
      { ...effect, channelTargets: [{ name: 'Bus', target: source.id }] },
      { ...effect, channelTargets: [['Bus', bus.id]] },
      { ...effect, document: 'other' },
      { ...effect, history: true },
    ];
    badTransfers.push(
      ...invalidEffects.map((effect) => ({ ...patch, op: { ...pasting, effect } })),
      { ...patch, op: { ...pasting, after: targets.second } },
      {
        ...patch,
        op: {
          type: 'addEffect',
          channel: bus.id,
          tap: 'post',
          edits: [['definition', 'positional', 2, 2, true, '', '']],
        },
      },
      { ...patch, op: ['duplicateEffect', targets.first] },
      { ...patch, op: { type: 'detach', key: targets.first } },
    );
  }
  if (sendAware) {
    const target = targets.send;
    const send = JSON.parse(handle.copySend(target));
    const pasting = { type: 'pasteSend', channel: source.id, tap: 'pre', send };
    const amount = { type: 'setSendAmount', target, amount: 0.5 };
    badTransfers.push(
      ...[
        Object.values(send),
        { ...send, version: 2 },
        { ...send, destination: master.pre[0].id },
        { ...send, sendXml: '<effect/>' },
        { ...send, document: 'other' },
        { ...send, history: true },
      ].map((send) => ({ ...patch, op: { ...pasting, send } })),
      { ...patch, op: { ...pasting, after: targets.second } },
      { ...patch, op: [amount.type, target, amount.amount] },
      { ...patch, op: { ...amount, amount: null } },
      { ...patch, op: { ...amount, amount: '0.5' } },
      { ...patch, op: { ...amount, extra: true } },
      { ...patch, op: { ...amount, type: 'restoreSendAmount' } },
    );
  }
  for (const invalid of [
    [document, revision, op],
    { ...patch, op: ['moveEntry', targets.first, 'post', 0] },
    { ...patch, op: ['moveEntryTo', targets.first, source.id, 'post', 0] },
    { ...patch, op: { ...placed, channel: undefined } },
    { ...patch, op: { ...placed, index: undefined } },
    { ...patch, op: { ...placed, channel: targets.second } },
    { ...patch, op: { ...placed, target: source.id } },
    { ...patch, op: { ...placed, extra: true } },
    { ...patch, op: { ...op, index: 0.5 } },
    { ...patch, op: { ...op, tap: 'input' } },
    { ...patch, op: { ...op, tap: { post: null } } },
    { ...patch, op: { ...op, target: JSON.parse(handle.instrumentTargets())[0].id } },
    { ...patch, op: { ...op, extra: true } },
    { ...patch, op: ['setChannelLevel', source.id, -12] },
    { ...patch, op: { type: level.type, target: level.target } },
    { ...patch, op: { ...level, level: null } },
    { ...patch, op: { ...level, level: '-12' } },
    { ...patch, op: { ...level, target: targets.first } },
    { ...patch, op: { ...level, extra: true } },
    { ...patch, op: { ...level, type: 'restoreChannelLevel' } },
    { ...patch, op: ['setPanValue', source.id, 'width', 0.7] },
    { ...patch, op: { ...mode, mode: 'monoPan' } },
    { ...patch, op: { ...mode, mode: { dualPan: null } } },
    { ...patch, op: { ...pan, control: { width: null } } },
    { ...patch, op: { ...pan, control: 'center' } },
    { ...patch, op: { ...pan, value: null } },
    { ...patch, op: { ...pan, value: '0.7' } },
    { ...patch, op: { ...pan, extra: true } },
    { ...patch, op: { ...pan, type: 'restorePanValue' } },
    { ...patch, op: ['setMeterProfile', 'k14-rms-peak'] },
    { ...patch, op: { type: 'setMeterProfile', profile: null } },
    { ...patch, op: { type: 'setMeterProfile', profile: 'k14-rms-peak', extra: true } },
    { ...patch, op: { type: 'restoreMeterProfile', profile: 'k14-rms-peak' } },
    { ...patch, op: ['setMetersEnabled', true] },
    { ...patch, op: { type: 'setMetersEnabled', enabled: 'true' } },
    { ...patch, op: { type: 'setMetersEnabled', enabled: true, extra: true } },
    { ...patch, op: { type: 'restoreMetersEnabled', enabled: true } },
    { ...patch, op: { type: 'restore' } },
    { ...patch, extra: true },
    ...badTransfers,
  ])
    expectError(() => apply(invalid));
  if (
    handle.mixerSnapshot() !== original ||
    save() !== before.xml ||
    handle.revision() !== revision
  )
    throw new Error('Rejected mixer wire input changed the project');

  let previous = before;
  let lastPatch;
  let remaining = initialIds;
  const copied = new Map();
  const copiedSends = new Map();
  const steps = edits.map(({ op, changed, rejected, bind }) => {
    const rev = handle.revision();
    const beforeChannels = read().channels;
    const wire = { ...op };
    for (const field of ['target', 'channel', 'after', 'before', 'destination']) {
      if (typeof wire[field] === 'string') {
        if (!targets[wire[field]]) throw new Error('Unknown mixer alias ' + wire[field]);
        wire[field] = targets[wire[field]];
      }
    }
    if (op.type === 'pasteChainEntries') {
      wire.entries = op.entries.map(({ type, effect, send }) =>
        type === 'effect'
          ? { type, effect: JSON.parse(handle.copyEffect(targets[effect])) }
          : { type, send: JSON.parse(handle.copySend(targets[send])) },
      );
    }
    if (typeof op.effect === 'string') {
      if (!copied.has(op.effect))
        copied.set(op.effect, JSON.parse(handle.copyEffect(targets[op.effect])));
      wire.effect = copied.get(op.effect);
    }
    if (typeof op.send === 'string') {
      if (!copiedSends.has(op.send))
        copiedSends.set(op.send, JSON.parse(handle.copySend(targets[op.send])));
      wire.send = copiedSends.get(op.send);
    }
    if (op.type === 'editEffect' && effectOpcodeAware) {
      wire.edits = op.edits.map((command) => {
        if (command.type !== 'opcode') return command;
        const { opcodeOwner, createdName: _createdName, ...fields } = command;
        const { opcodes } = readEffectOpcodes(targets[opcodeOwner ?? op.target]);
        const edit = { ...command.edit };
        for (const key of ['id', 'after']) {
          if (typeof edit[key] === 'number') edit[key] = opcodes[edit[key]].id;
        }
        return { ...fields, edit };
      });
    }
    const patch = { document, revision: rev, op: wire };
    if (rejected) {
      const error = expectError(() => apply(patch));
      if (
        [
          'setOutput',
          'moveSend',
          'moveEntryTo',
          'setSendDestination',
          'pasteChainEntries',
        ].includes(op.type)
      ) {
        if (!/feedback|cycle/i.test(error.message)) throw error;
      } else if (op.type === 'addSend') {
        if (error.message !== 'Master cannot route to another mixer strip') throw error;
      } else if (op.type === 'setSendAmount') {
        const diagnostic =
          op.amount < 0 || op.amount > 1
            ? 'Mixer send amount must be a finite number from 0 to 1'
            : 'Mixer send amount is under automation';
        if (error.message !== diagnostic) throw error;
      } else if (op.type === 'setChannelLevel') {
        const diagnostic =
          op.level < -96 || op.level > 12
            ? 'Mixer channel level must be a finite number from -96 to +12 dB'
            : 'Mixer channel level is under automation';
        if (error.message !== diagnostic) throw error;
      } else if (op.type === 'setMeterProfile') {
        if (error.message !== 'Choose a supported mixer meter profile') throw error;
      } else if (op.type === 'setPanLaw') {
        if (error.message !== 'Mixer pan law must be 0, -3, -4.5 or -6 dB') throw error;
      } else if (op.type === 'setPanValue') {
        const diagnostic =
          op.value < 0 || op.value > 1
            ? 'Mixer pan value must be a finite number from 0 to 1'
            : 'Mixer pan control is under automation';
        if (error.message !== diagnostic) throw error;
      }
    } else if (apply(patch) !== changed) throw new Error('Wrong mixer outcome for ' + op.type);
    if (changed) {
      lastPatch = patch;
      const stale = expectError(() => apply(patch));
      if (!/stale/i.test(stale.message)) throw stale;
      if (op.type === 'removeEntry') remaining = remaining.filter((id) => id !== wire.target);
      if (op.type === 'removeSubchannel') {
        const removed = beforeChannels.find(({ id }) => id === wire.target);
        const removedEntries = new Set([...removed.pre, ...removed.post].map(({ id }) => id));
        expectedChannels = expectedChannels.filter((id) => id !== wire.target);
        remaining = remaining.filter((id) => !removedEntries.has(id));
      }
    }
    const current = snapshot();
    const liveIds = ids();
    if (bind && op.type === 'addSubchannel') {
      const slot = expectedChannels.length - 1;
      const { id, kind } = read().channels[slot];
      if (!changed || Object.hasOwn(targets, bind) || seenIds.has(id) || kind !== 'submix')
        throw new Error('Invalid mixer channel insertion key');
      expectedChannels.splice(slot, 0, id);
      seenIds.add(id);
      targets[bind] = id;
    } else if (changed && op.type === 'pasteChainEntries') {
      const fresh = liveIds.filter((id) => !remaining.includes(id));
      if (fresh.length !== op.entries.length) throw new Error('Wrong Mixer paste size');
      for (const id of fresh) {
        if (!id || seenIds.has(id)) throw new Error('Reused Mixer paste identity');
        seenIds.add(id);
      }
      remaining = [...remaining, ...fresh];
    } else if (bind) {
      const fresh = liveIds.filter((id) => !remaining.includes(id));
      if (!changed || Object.hasOwn(targets, bind) || fresh.length !== 1 || seenIds.has(fresh[0]))
        throw new Error('Invalid mixer insertion key after ' + op.type);
      targets[bind] = fresh[0];
      seenIds.add(fresh[0]);
      remaining = [...remaining, fresh[0]];
    }
    if (
      handle.revision() !== rev + Number(changed) ||
      (current.xml !== previous.xml) !== changed ||
      (!changed && JSON.stringify(current) !== JSON.stringify(previous)) ||
      JSON.stringify(channelIds()) !== JSON.stringify(expectedChannels) ||
      liveIds.length !== remaining.length ||
      remaining.some((id) => !liveIds.includes(id))
    )
      throw new Error('Wrong mixer revision, contents or identity after ' + op.type);
    previous = current;
    return { ...current, changed };
  });

  const report = JSON.parse(handle.loadXml(previous.xml, 'saved.blue', 'mixer-reload'));
  if (!report.ok || [...ids(), ...channelIds()].some((id) => seenIds.has(id)))
    throw new Error('Mixer reload failed or reused a channel or entry key');
  const stale = expectError(() => apply(lastPatch));
  if (!/wrong document/i.test(stale.message)) throw stale;
  sendKeys.clear();
  const reopened = snapshot();
  if (JSON.stringify(reopened) !== JSON.stringify(previous))
    throw new Error('Mixer reload changed the snapshot');
  return { before, steps, reopened, diagnostics: report.diagnostics };
}

function exerciseMeters(handle, name, diagnostics) {
  const saved = handle.saveXml();
  const revision = handle.revision();
  for (const malformed of ['{', 'null', '[]', '{"unknown":true}', '{"emitMetering":1}']) {
    expectError(() => handle.toRealtimeCSD(malformed));
    expectError(() => handle.toRealtimePlaybackCSD(malformed));
    expectError(() => handle.toBlueLiveCSD(malformed));
    expectError(() => handle.compileStep(true, '[]', undefined, undefined, malformed));
  }
  if (handle.saveXml() !== saved || handle.revision() !== revision)
    throw new Error(name + ': invalid meter options changed the project');
  const render = (options) => {
    const realtime = JSON.parse(handle.toRealtimeCSD(options));
    const disk = JSON.parse(handle.compileStep(true, '[]', undefined, undefined, options));
    const realtimePlayback = JSON.parse(handle.toRealtimePlaybackCSD(options));
    const blueLive = JSON.parse(handle.toBlueLiveCSD(options));
    const hosted = JSON.parse(handle.compileStep(false, '[]', undefined, undefined, options));
    const { csdText, ...bindings } = realtime;
    if (JSON.stringify(hosted) !== JSON.stringify({ csd: csdText, ...bindings }))
      throw new Error(name + ': host-free compile step differs from standalone realtime');
    if (disk.csd !== handle.toDiskCSD() || Object.keys(disk).length !== 1)
      throw new Error(name + ': disk render changed or returned meter metadata');
    if (handle.saveXml() !== saved) throw new Error(name + ': compiling changed the project');
    return { realtime, disk: { csdText: disk.csd }, realtimePlayback, blueLive };
  };
  const ordinary = render('{"emitMetering":false}');
  const defaults = {
    realtime: { csdText: handle.toCSD() },
    disk: { csdText: handle.toDiskCSD() },
    realtimePlayback: JSON.parse(handle.toRealtimePlaybackCSD()),
    blueLive: JSON.parse(handle.toBlueLiveCSD()),
  };
  if (JSON.stringify(ordinary) !== JSON.stringify(defaults))
    throw new Error(name + ': explicit false changed default generation');
  const emit = '{"emitMetering":true}';
  const metered = render(emit);
  const report = JSON.parse(handle.loadXml(saved, 'saved.blue', 'meter-reload'));
  if (!report.ok || JSON.stringify(report.diagnostics) !== JSON.stringify(diagnostics))
    throw new Error(name + ': reload changed the meter fixture diagnostics');
  if (JSON.stringify(render(emit)) !== JSON.stringify(metered))
    throw new Error(name + ': reload changed metered generation');
  if (JSON.stringify(render('{"emitMetering":false}')) !== JSON.stringify(ordinary))
    throw new Error(name + ': reload changed ordinary generation');
  return { ordinary, metered };
}

function exerciseAutomationPlayback(handle, TimingContext, name, prefix, { sampleTimes, clock }) {
  function state() {
    const { csdText: csd, parameters } = JSON.parse(handle.toRealtimePlaybackCSD());
    const profile = parameters.find((parameter) => parameter.uniqueId === 'study-gain');
    const { resolution } = JSON.parse(handle.automationSnapshot()).parameters.find(
      (parameter) => parameter.id === 'study-gain',
    );
    const beats = [];
    if (sampleTimes.length) {
      const start = JSON.parse(handle.transport()).patch.range.start;
      const timing = new TimingContext(JSON.stringify(clock));
      try {
        for (const time of sampleTimes) {
          const { beats: relativeBeat } = JSON.parse(
            timing.resolve(JSON.stringify({ Position: { Seconds: time } })),
          );
          beats.push(start + relativeBeat);
        }
      } finally {
        timing.free();
      }
    }
    return { csd, profile, resolution, beats };
  }
  const saved = handle.saveXml();
  const first = state();
  if (
    !JSON.parse(handle.loadXml(saved, name, prefix)).ok ||
    JSON.stringify(state()) !== JSON.stringify(first)
  )
    throw new Error(name + ': reloading changed automation playback');
  return first;
}

export const scheduledScoreSummary = ({
  startup,
  startupDependencySignature,
  instrumentNumbers,
  startBeat,
  endBeat,
  bounded,
  tailSeconds,
  tempo,
  events,
}) => {
  const suffix = /\n<ScheduledBindings>\n(.*)\n<\/ScheduledBindings>$/.exec(
    startupDependencySignature,
  );
  const bindings = suffix ? JSON.parse(suffix[1]) : undefined;
  if (bindings && !startup.csdText.includes(bindings.pop()))
    throw new Error('Scheduled Score signature does not match startup seeds.');
  if (
    bindings &&
    JSON.stringify(bindings) !==
      JSON.stringify([
        startup.parameters,
        startup.mixerGateBindings ?? null,
        startup.pannerBindings ?? null,
      ])
  )
    throw new Error('Scheduled Score signature does not match startup bindings.');
  return {
    startup: startup.csdText,
    startupDependencySignature: suffix
      ? startupDependencySignature.slice(0, suffix.index)
      : startupDependencySignature,
    instrumentNumbers: [...instrumentNumbers],
    startBeat,
    endBeat,
    bounded,
    tailSeconds,
    tempo,
    events: events.map(({ sourceOrder, startBeat, endBeat, pfields }) => ({
      sourceOrder,
      startBeat,
      endBeat,
      pfields,
    })),
    ...(bindings ? { bindings } : {}),
  };
};

function exerciseScheduledScore(Project, xml, name, prefix, moves) {
  const project = new BlueProject({ Project });
  try {
    const report = project.load(xml, name, prefix + '-wrapper');
    if (!report.ok) throw new Error(JSON.stringify(report.diagnostics));
    const initial = project.prepareScheduledScore();
    const byKey = new Map(initial.events.map((event) => [event.key, event]));
    const movedKey = initial.events[1].key;
    const states = [scheduledScoreSummary(initial)];
    const [{ id: target }] = project.pianoRollTargets();
    const note = project.pianoRoll(target).notes[1];
    for (const start of moves) {
      if (
        !project.applyPianoRoll({
          document: initial.document,
          revision: project.revision(),
          target,
          op: {
            type: 'moveNote',
            index: 1,
            start,
            octave: note.octave,
            scaleDegree: note.scaleDegree,
          },
        })
      )
        throw new Error('Scheduled Score note move did not publish.');
      const current = project.prepareScheduledScore();
      const seen = new Set();
      if (
        current.revision !== project.revision() ||
        current.events.length !== byKey.size ||
        current.events.some((event) => {
          const before = byKey.get(event.key);
          if (!before || seen.has(event.key) || !/^\d+$/.test(event.key)) return true;
          seen.add(event.key);
          return (
            event.note !== before.note ||
            event.placement !== before.placement ||
            event.startBeat !== (event.key === movedKey ? start : before.startBeat)
          );
        })
      )
        throw new Error('Scheduled Score changed occurrence identities in one document.');
      states.push(scheduledScoreSummary(current));
    }
    return states;
  } finally {
    project.close();
  }
}

function exercisePreparedTrack(Project, xml, name, prefix, source) {
  const project = new BlueProject({ Project });
  try {
    if (!project.load(xml, name, prefix).ok) throw new Error('Could not load prepared Track');
    if (name === 'prepared Track media selected range') {
      const single = xml.match(/<audioClip>[\s\S]*?<\/audioClip>/)[0];
      const multi = xml.replace(
        single,
        single + single + single.replace('source.wav', 'other.wav'),
      );
      if (!project.load(multi, name, prefix).ok)
        throw new Error('Could not load overlapping media.');
      const paths = [];
      const overlap = project.prepareTrackScore(({ path }) => {
        paths.push(path);
        return { ...source, path: '/verified/' + path };
      });
      const [a, b, c] = overlap.events;
      if (
        paths.join(',') !== 'source.wav,other.wav' ||
        overlap.event !== undefined ||
        overlap.events.length !== 3 ||
        a.key === b.key ||
        b.key === c.key ||
        a.key === c.key ||
        a.mediaId !== b.mediaId ||
        b.mediaId === c.mediaId ||
        c.path !== '/verified/other.wav'
      )
        throw new Error('Overlapping reader identity mismatch.');
      let calls = 0;
      expectError(() =>
        project.prepareTrackScore(({ path }) => {
          if (++calls === 2) project.load(multi, name, prefix);
          return { ...source, path: '/verified/' + path };
        }),
      );
      if (calls !== 2) throw new Error('Expected a stale reply from the second source.');
      for (const mode of ['sync', 'repitch']) {
        const stretched = xml
          .replace('<renderStartTime>1.25', '<renderStartTime>1')
          .replace(
            '</audioClip>',
            '<audioTiming version="1" mode="' +
              mode +
              '" endSeconds="0.5" sourceBpm="120"/></audioClip>',
          );
        if (!project.load(stretched, name, prefix).ok) throw new Error('Invalid calibrated Track.');
        const plan = project.prepareTrackScore(() => ({ ...source, frames: 32000 }));
        const recipe = plan.events[0].stretch;
        if (
          plan.event !== undefined ||
          recipe?.mode !== mode ||
          recipe.sourceStartFrame !== 4000 ||
          recipe.sourceEndFrame !== 16000 ||
          recipe.outputFrames !== 36000
        )
          throw new Error(
            'Prepared stretch must identify derived media and omit the raw reader alias.',
          );
      }
      if (!project.load(xml, name, prefix).ok) throw new Error('Could not restore prepared Track.');
    }
    const prepared = project.prepareTrackScore((request) => {
      if (request.kind !== 'audio' || request.path !== 'source.wav')
        throw new Error('Prepared Track requested a different source.');
      return source;
    });
    const { startup, event, events, startBeat, endBeat, bounded, tailSeconds, tempo } = prepared;
    if (events.length !== 1 || events[0].key !== event.key || !(event.mediaId > 0))
      throw new Error('Prepared Track lost singleton compatibility.');
    if (
      BigInt(event.key) <= 0n ||
      event.trackKey <= 0 ||
      startup.csdText.includes(event.path) ||
      startup.csdText.includes('diskin2')
    )
      throw new Error('Prepared Track lost its identity or embedded a file reader.');
    expectError(() =>
      project.prepareTrackScore(() => {
        project.load(xml, name, prefix);
        return source;
      }),
    );
    return {
      startBeat,
      endBeat,
      bounded,
      tailSeconds,
      tempo,
      event: {
        startBeat: event.startBeat,
        endBeat: event.endBeat,
        pfields: event.pfields,
        sourceOrder: event.sourceOrder,
        renderedStart: event.renderedStart,
        renderedEnd: event.renderedEnd,
        entryFrame: event.entryFrame,
      },
      gates:
        startup.mixerGateBindings?.gates.map((gate) => [gate.locator.association, gate.initial]) ??
        [],
    };
  } finally {
    project.close();
  }
}

export function exerciseProjects(Project, cases, { canonical, voice }, TimingContext, bindings) {
  const handle = new Project();
  const independent = new Project();
  try {
    const save = () => handle.saveXml();
    function tableNumbers() {
      const cursor = handle.tableNumbers();
      try {
        return Array.from({ length: 4 }, () => cursor.takeNext());
      } finally {
        cursor.free();
      }
    }
    expectError(tableNumbers);
    expectError(save);
    expectBlocked(handle);
    const malformed = JSON.parse(handle.loadXml('<broken>', 'bad.blue', 'bad'));
    if (malformed.ok) throw new Error('Malformed project accepted');
    expectError(() => handle.inspect());
    expectBlocked(handle);
    independent.loadXml(canonical, 'other.blue', 'other');
    handle.loadXml(canonical, 'initial.blue', 'initial');
    if (JSON.parse(handle.loadXml(voice.xml, voice.name, '\u0001')).ok || save() !== canonical) {
      throw new Error('Invalid BlueX7 parameter IDs must not be published');
    }
    expectBlocked(handle);
    const results = cases.map(
      ({
        name,
        xml,
        prefix,
        edit,
        instrumentText,
        compile,
        playback,
        runtime,
        scheduledScoreMoves,
        scheduledScoreFallback,
        launcher,
        launcherScore,
        launcherScript,
        preparedTrackMedia,
        requiresHost,
        nested,
        timeline,
        markerEdits,
        placementEdits,
        structureStart,
        authoringSteps,
        layerSteps,
        selectionCase,
        objectPropertySteps,
        patternGridSteps,
        patternSourceRow,
        clipRollMove,
        pianoRollSteps,
        arrangementSteps,
        projectCode,
        projectProperties,
        midiInputSteps,
        scratchPadEdits,
        blueLiveCase,
        clipsSteps,
        scoreTimingSteps,
        projectOpcodeSteps,
        automation,
        automationPointSteps,
        automationJoint,
        automationPlayback,
        mixerSteps,
        meters,
      }) => {
        const profiles = (p) => ({
          ...(playback && {
            realtimePlayback: JSON.parse(p.toRealtimePlaybackCSD()),
            blueLive: JSON.parse(p.toBlueLiveCSD()),
          }),
          ...(runtime && {
            scheduled: JSON.parse(p.toRuntimeScoreCSD(false)),
            shared: JSON.parse(p.toRuntimeScoreCSD(true)),
          }),
        });
        const previous = handle.saveXml();
        const report = JSON.parse(handle.loadXml(xml, name, prefix));
        if (!report.ok) {
          expectBlocked(handle);
          if (handle.saveXml() !== previous)
            throw new Error('Failed load changed project for ' + name);
          return { report };
        }
        if (launcherScript) {
          // The bindings have no script engine, so they refuse the launch.
          let refused = '';
          expectError(() => {
            try {
              handle.prepareClipScore();
            } catch (error) {
              refused = error.message;
              throw error;
            }
          });
          return { report, launcherRefused: refused };
        }
        if (launcher) {
          const { clips, events, scoreTrackKeys } = JSON.parse(handle.prepareClipScore());
          return {
            report,
            launcher: clips,
            ...(launcherScore && { launcherScore: { events, scoreTrackKeys } }),
          };
        }
        if (preparedTrackMedia)
          return {
            report,
            preparedTrack: exercisePreparedTrack(Project, xml, name, prefix, preparedTrackMedia),
          };
        if (scheduledScoreMoves)
          return {
            report,
            scheduledScore: exerciseScheduledScore(Project, xml, name, prefix, scheduledScoreMoves),
          };
        if (scheduledScoreFallback) {
          expectError(() => handle.prepareScheduledScore());
          return {
            report,
            scheduledScore: { ordinary: !!JSON.parse(handle.toRealtimePlaybackCSD()).csdText },
          };
        }
        if (authoringSteps)
          return { report, authoring: exerciseAuthoring(handle, authoringSteps, name) };
        if (patternGridSteps)
          return {
            report,
            patternGrid: exercisePatternGrid(handle, patternGridSteps, patternSourceRow),
          };
        if (clipRollMove) return { report, pianoRoll: exerciseClipRoll(handle, clipRollMove) };
        if (pianoRollSteps)
          return { report, pianoRoll: exercisePianoRoll(handle, pianoRollSteps, patternSourceRow) };
        if (arrangementSteps)
          return { report, arrangement: exerciseArrangement(handle, arrangementSteps) };
        if (clipsSteps) return { report, clips: exerciseClips(handle, clipsSteps, name, prefix) };
        if (scoreTimingSteps)
          return {
            report,
            scoreTiming: exerciseScoreTiming(handle, scoreTimingSteps, name, prefix),
          };
        if (blueLiveCase) {
          const { selectedId, edits } = blueLiveCase;
          const state = () => {
            const read = (request) => {
              try {
                return JSON.parse(handle.prepareBlueLiveTrigger(JSON.stringify(request))).notes;
              } catch {
                return { failed: true };
              }
            };
            return {
              selected: read({ kind: 'selected', id: selectedId }),
              enabled: read({ kind: 'enabled' }),
            };
          };
          const before = state();
          if (blueLiveCase.audioRepair) {
            const { document, revision } = JSON.parse(handle.blueLive());
            const replacement = blueLiveCase.audioRepair;
            const patch = JSON.stringify({ document, revision, replacements: [replacement] });
            const check = (path) => {
              if (handle.repairableAudioPaths() !== JSON.stringify([path]))
                throw new Error('Wrong Blue Live audio reference');
            };
            check(replacement.originalPath);
            if (!handle.applyAudioRepair(patch)) throw new Error('Missing Blue Live repair');
            expectError(() => handle.applyAudioRepair(patch));
            check(replacement.replacementPath);
            expectError(() =>
              handle.prepareBlueLiveTrigger(JSON.stringify({ kind: 'selected', id: 'take' })),
            );
          }
          if (blueLiveCase.patternEdit) {
            const { document, revision } = JSON.parse(handle.blueLive());
            const { slot, op } = blueLiveCase.patternEdit;
            const patch = { document, revision, slot, target: selectedId, op };
            const apply = (edit) => handle.applyBlueLivePatternGrid(JSON.stringify(edit));
            const read = () =>
              JSON.parse(handle.blueLivePatternGrid(JSON.stringify(slot), selectedId));
            expectError(() => apply({ ...patch, target: 'one' }));
            expectError(() => apply({ ...patch, slot: [0, 1] }));
            expectError(() => apply({ ...patch, op: { ...op, cells: [[0, 0]] } }));
            expectError(() => apply({ ...patch, op: { type: 'restoreRow', row: 0 } }));
            if (read().rows[0].steps[0] !== '0' || !apply(patch) || read().rows[0].steps[0] !== '1')
              throw new Error('Live grid did not accept a step');
            expectError(() => apply(patch));
          }
          if (blueLiveCase.rollMove) {
            const { document, revision } = JSON.parse(handle.blueLive());
            const { slot, op } = blueLiveCase.rollMove;
            const patch = { document, revision, slot, target: selectedId, op };
            const apply = (edit) => handle.applyBlueLivePianoRoll(JSON.stringify(edit));
            const read = (at, id) => JSON.parse(handle.blueLivePianoRoll(JSON.stringify(at), id));
            const other = { column: 0, row: 0 };
            const sibling = JSON.stringify(read(other, 'one'));
            const original = handle.saveXml();
            expectError(() => read(other, selectedId));
            expectError(() => read({ column: 1, row: 0 }, 'text'));
            expectError(() => read([0, 1], selectedId));
            expectError(() => apply({ ...patch, slot: other }));
            expectError(() => apply({ ...patch, target: 'one' }));
            expectError(() => apply({ ...patch, slot: [0, 1] }));
            expectError(() => apply({ ...patch, slot: { ...slot, extra: true } }));
            expectError(() => apply({ ...patch, op: { ...op, index: 1 } }));
            if (handle.revision() !== revision || handle.saveXml() !== original)
              throw new Error('Rejected Blue Live roll edit changed the document');
            if (!apply(patch) || handle.revision() !== revision + 1)
              throw new Error('Blue Live roll edit did not commit once');
            expectError(() => apply(patch));
            if (
              read(slot, selectedId).notes[0].start !== op.start ||
              JSON.stringify(read(other, 'one')) !== sibling
            )
              throw new Error('Blue Live roll edit reached the wrong cell');
          }
          for (const edit of edits) {
            const { document, revision } = JSON.parse(handle.blueLive());
            const patch = JSON.stringify({ document, revision, edit });
            if (!handle.applyBlueLive(patch)) throw new Error('Expected Blue Live edit');
            expectError(() => handle.applyBlueLive(patch));
          }
          const after = state();
          const xml = handle.saveXml();
          if (!JSON.parse(handle.loadXml(xml, name, prefix)).ok)
            throw new Error('Blue Live failed canonical reload');
          if (handle.saveXml() !== xml || JSON.stringify(state()) !== JSON.stringify(after))
            throw new Error('Blue Live changed on reload');
          // Exercise the typed adapters on the fixture's last empty slot.
          // Removing the replacement must restore the exact reference XML.
          const slot = { column: 1, row: 1 };
          const change = (edit) => {
            const { document, revision } = JSON.parse(handle.blueLive());
            if (!handle.applyBlueLive(JSON.stringify({ document, revision, edit })))
              throw new Error('Missing Live edit: ' + edit.kind);
          };
          const cell = () =>
            JSON.parse(handle.blueLive()).cells.find(
              (c) => c.slot.column === 1 && c.slot.row === 1,
            );
          change({ kind: 'createSoundObject', slot, objectType: 'pianoRoll', expectedId: null });
          const first = cell();
          if (!first || first.enabled || first.kind !== 'blue.soundObject.PianoRoll')
            throw new Error('Invalid new Live cell');
          const replace = {
            kind: 'replaceFromXml',
            slot,
            expectedId: first.id,
            xml: '<soundObject type="blue.soundObject.GenericScore"><score>i1 0 1</score></soundObject>',
          };
          change(replace);
          const { id } = cell();
          if (id === first.id) throw new Error('Reused Live identity');
          expectError(() => change(replace));
          change({ kind: 'rename', id, name: 'A\tB' });
          if (cell().name !== 'A\tB') throw new Error('Lossy Live name');
          change({ kind: 'cut', id });
          if (cell() || handle.saveXml() !== xml) throw new Error('Live cut changed other cells');
          return { report, live: { before, after, xml } };
        }
        if (midiInputSteps) {
          const state = () => ({
            snapshot: JSON.parse(handle.midiInput()),
            values: [
              [0, 0],
              [59, 1],
              [60, 64],
              [61, 90],
              [70, 126],
              [127, 127],
              [255, 255],
            ].map(([key, velocity]) => JSON.parse(handle.mapMidiInput(key, velocity))),
          });
          const before = state();
          const steps = midiInputSteps.map((edit) => {
            const { document, revision } = JSON.parse(handle.patch(null, '{}'));
            const patch = JSON.stringify({ document, revision, edit });
            if (!handle.applyMidiInput(patch)) throw new Error('Expected MIDI mapping edit');
            expectError(() => handle.applyMidiInput(patch));
            return state();
          });
          const xml = handle.saveXml();
          if (!JSON.parse(handle.loadXml(xml, name, prefix)).ok)
            throw new Error('MIDI mapping failed canonical reload');
          if (handle.saveXml() !== xml || JSON.stringify(state()) !== JSON.stringify(steps.at(-1)))
            throw new Error('MIDI mapping changed on reload');
          return { report, midiInput: { before, steps, xml } };
        }
        if (scratchPadEdits) {
          const state = () => JSON.parse(handle.scratchPad());
          const before = state();
          const steps = scratchPadEdits.map((edit) => {
            const old = state();
            const { document, revision } = JSON.parse(handle.patch(null, '{}'));
            const patch = JSON.stringify({ document, revision, edit });
            const changed = Object.entries(edit).some(([key, value]) => old[key] !== value);
            if (handle.applyScratchPad(patch) !== changed)
              throw new Error('Unexpected Scratch Pad history change');
            if (changed) expectError(() => handle.applyScratchPad(patch));
            return state();
          });
          const xml = handle.saveXml();
          if (!JSON.parse(handle.loadXml(xml, name, prefix)).ok || handle.saveXml() !== xml)
            throw new Error('Scratch Pad failed canonical reload');
          return { report, scratchPad: { before, steps, xml, reopened: state() } };
        }
        if (projectCode) {
          if (projectProperties) {
            const { document, revision } = JSON.parse(handle.patch(null, '{}'));
            if (
              !handle.applyProjectProperties(
                JSON.stringify({ document, revision, edit: projectProperties }),
              )
            )
              throw new Error('Rejected project properties');
            const settings = JSON.parse(handle.projectProperties());
            for (const [key, value] of Object.entries(projectProperties))
              if (settings[key] !== value) throw new Error('Unexpected project property ' + key);
          }
          for (const [field, text] of projectCode) {
            const { document, revision } = JSON.parse(handle.patch(null, '{}'));
            if (
              !handle.applyProjectCode(JSON.stringify({ document, revision, field, text })) ||
              handle.projectCode(field) !== text
            )
              throw new Error('Rejected project code ' + field);
          }
          const state = () => ({
            xml: handle.saveXml(),
            ...compilePair(handle, () => handle.saveXml()),
          });
          const projectSource = state();
          if (
            !JSON.parse(handle.loadXml(projectSource.xml, name, prefix)).ok ||
            JSON.stringify(state()) !== JSON.stringify(projectSource)
          )
            throw new Error('Changed project source after reload');
          return { report, projectSource };
        }
        if (projectOpcodeSteps)
          return {
            report,
            projectOpcodes: exerciseProjectOpcodes(handle, projectOpcodeSteps, bindings),
          };
        if (automationPlayback)
          return {
            report,
            automationPlayback: exerciseAutomationPlayback(
              handle,
              TimingContext,
              name,
              prefix,
              automationPlayback,
            ),
          };
        if (automation) {
          const state = () => ({
            xml: handle.saveXml(),
            ...compilePair(handle, () => handle.saveXml()),
          });
          const before = state();
          const { document, revision, layers, parameters } = JSON.parse(
            handle.automationSnapshot(),
          );
          const { owner, id } = parameters.find((p) => p.id === 'study-gain');
          if (
            !handle.applyAutomation(
              JSON.stringify({
                document,
                revision,
                layer: layers[0].id,
                op: { type: 'assign', owner, id, enable: true },
              }),
            )
          )
            throw new Error('No assignment');
          const states = [before, state()];
          const target = () =>
            JSON.parse(handle.automationSnapshot()).parameters.find((p) => p.id === id);
          for (const step of automationPointSteps ?? []) {
            const revision = handle.revision();
            const previous = states.at(-1);
            const patch = JSON.stringify({
              document,
              revision,
              layer: layers[0].id,
              op: { owner, id, ...step },
            });
            const preview = JSON.parse(handle.previewAutomationPoints(patch));
            if (handle.saveXml() !== previous.xml || handle.revision() !== revision)
              throw new Error('Automation preview published');
            const changed = JSON.stringify(preview) !== JSON.stringify(target().points);
            if (handle.applyAutomation(patch) !== changed)
              throw new Error('Automation point no-op mismatch');
            if (JSON.stringify(preview) !== JSON.stringify(target().points))
              throw new Error('Automation point preview differs from commit');
            if (changed) expectError(() => handle.previewAutomationPoints(patch));
            else if (handle.revision() !== revision)
              throw new Error('No-op automation point changed the revision');
            states.push(state());
          }
          if (automationJoint) {
            const [root] = JSON.parse(handle.keyedScoreTimeline());
            const phrase = root.layers[0].objects[0];
            const revision = handle.revision();
            const patch = JSON.stringify({
              document,
              revision,
              start: 0,
              end: phrase.durationBeats,
              rows: layers.map(({ id: layer }, i) => ({
                layer,
                lines: i === 0 ? [{ owner, id }] : [],
              })),
              placements: [phrase.key],
              transform: { type: 'scale', edge: 'right', factor: 0.5 },
            });
            const preview = JSON.parse(handle.previewAutomationRange(patch));
            if (handle.revision() !== revision || handle.saveXml() !== states.at(-1).xml)
              throw new Error('Joint automation preview published');
            if (!handle.applyAutomationRange(patch))
              throw new Error('Joint automation range was not applied');
            const [changed] = JSON.parse(handle.keyedScoreTimeline());
            const actual = changed.layers[0].objects[0];
            if (
              JSON.stringify(preview.lines[0].points) !== JSON.stringify(target().points) ||
              preview.placements[0].target !== actual.key ||
              preview.placements[0].durationBeats !== actual.durationBeats ||
              preview.placements[0].startBeat !== actual.startBeat
            )
              throw new Error('Joint automation preview differs from the project');
            expectError(() => handle.applyAutomationRange(patch));
            states.push(state());
          }
          const last = states.at(-1);
          if (
            !JSON.parse(handle.loadXml(last.xml, name, prefix)).ok ||
            JSON.stringify(state()) !== JSON.stringify(last)
          )
            throw new Error('Automation reload');
          return { report, automation: states };
        }
        if (mixerSteps) return { report, mixer: exerciseMixer(handle, mixerSteps) };
        if (meters) return { report, meters: exerciseMeters(handle, name, report.diagnostics) };
        let reopen;
        function reload(saved) {
          const status = JSON.parse(handle.loadXml(saved, 'saved.blue', 'reload'));
          reopen ??= status.diagnostics;
          if (
            !status.ok ||
            JSON.stringify(status.diagnostics) !== JSON.stringify(reopen) ||
            save() !== saved
          ) {
            throw new Error('Unstable save for ' + name + ' ' + JSON.stringify(status));
          }
        }
        const before = save();
        const projection = timeline ? readTimeline(handle) : null;
        const tables = tableNumbers();
        if (requiresHost) {
          expectError(() => handle.toCSD());
          expectError(() => handle.toDiskCSD());
          expectError(() => handle.toRealtimePlaybackCSD());
          if (save() !== before) throw new Error('Failed generation changed ' + name);
        }
        const csd = [];
        if (compile) {
          csd.push(compilePair(handle, save, false, profiles));
          reload(before);
          csd.push(compilePair(handle, save, false, profiles));
        }
        expectError(() => handle.edit(JSON.stringify({ title: 'rejected', scoreText: '\u0001' })));
        expectError(() => handle.edit('{"unknown":1}'));
        if (handle.saveXml() !== before) throw new Error('Rejected edit changed project');
        if (nested) {
          const { patch } = JSON.parse(handle.transport());
          const change = (range) => handle.applyTransport(JSON.stringify({ ...patch, range }));
          expectError(() => change({ start: 3, end: 1, looping: true }));
          expectError(() => change([1, 3, true]));
          expectError(() =>
            handle.applyTransport(JSON.stringify([patch.document, patch.revision, [1, 3, true]])),
          );
          const range = { start: 1, end: 3, looping: true };
          const inverse = change(range);
          expectError(() => change(range));
          if (JSON.stringify(JSON.parse(handle.transport()).patch.range) !== JSON.stringify(range))
            throw new Error('Transport mismatch');
          const copy = new Project();
          try {
            const selected = save();
            if (
              !JSON.parse(copy.loadXml(selected, 'selection.blue', 'selection')).ok ||
              copy.saveXml() !== selected ||
              (compile && copy.toCSD() !== handle.toCSD())
            ) {
              throw new Error('Transport changed on reload');
            }
          } finally {
            copy.free();
          }
          handle.applyTransport(inverse);
          if (save() !== before) throw new Error('Transport undo failed');
        }
        const apply = (patch) => (nested ? handle.applyPatch(patch) : handle.edit(patch));
        const instruments =
          instrumentText === undefined ? null : JSON.parse(handle.instrumentTargets());
        const update = JSON.stringify(
          instruments
            ? { ...edit, instrument: { target: instruments[1].id, text: instrumentText } }
            : edit,
        );
        const id = nested && JSON.parse(handle.scoreTargets())[1].id;
        const patch = nested ? handle.patch(id, update) : update;
        const undo = apply(patch);
        if (nested) expectError(() => apply(patch));
        const edited = handle.saveXml();
        if (compile) csd.push(compilePair(handle, save, compile === 'invalidEdit', profiles));
        const redo = apply(undo);
        if (handle.saveXml() !== before) throw new Error('Undo failed');
        if (
          (nested || instruments) &&
          JSON.stringify(compilePair(handle, save, false, profiles)) !== JSON.stringify(csd[0])
        )
          throw new Error('Undo CSD mismatch');
        apply(redo);
        if (nested && JSON.parse(handle.scoreTargets())[1].id !== id)
          throw new Error('Redo score target mismatch');
        if (
          (nested || instruments) &&
          JSON.stringify(compilePair(handle, save, false, profiles)) !== JSON.stringify(csd[2])
        )
          throw new Error('Redo CSD mismatch');
        if (handle.saveXml() !== edited) throw new Error('Redo failed');
        if (instruments && JSON.parse(handle.instrumentTargets())[1].id !== instruments[1].id)
          throw new Error('Redo instrument target mismatch');
        reload(edited);
        if (compile) csd.push(compilePair(handle, save, compile === 'invalidEdit', profiles));
        if (tableNumbers().some((n, i) => n !== tables[i]))
          throw new Error('Unstable table reservations for ' + name);
        const result = {
          report,
          before,
          edited,
          csd,
          tables,
          reopen,
          instruments,
          updated: instruments && JSON.parse(handle.instrumentTargets()),
          timeline: projection,
          view: JSON.parse(handle.inspect()),
        };
        if (markerEdits) result.markers = exerciseMarkers(handle, markerEdits, csd.at(-1), reload);
        if (placementEdits) result.placements = exercisePlacements(handle, placementEdits, reload);
        if (structureStart !== undefined)
          result.structure = exerciseStructure(handle, structureStart, reload);
        if (layerSteps) result.layers = exerciseLayers(handle, layerSteps, reload);
        if (selectionCase) result.selection = exerciseSelection(handle, selectionCase, reload);
        if (objectPropertySteps)
          result.objectProperties = exerciseObjectProperties(handle, objectPropertySteps, reload);
        return result;
      },
    );
    if (independent.saveXml() !== canonical) throw new Error('Projects interfered');
    return results;
  } finally {
    independent.free();
    handle.free();
    expectError(() => handle.inspect());
  }
}

export function exerciseResources(readResourceXml, cases) {
  return cases.map(({ xml, source }) => {
    const load = (text) => JSON.parse(readResourceXml(text, JSON.stringify(source)));
    const result = load(xml);
    if (result.ok) {
      const reload = load(result.xml);
      result.reopen = reload.diagnostics;
      if (!reload.ok || reload.xml !== result.xml || reload.opcodeCsd !== result.opcodeCsd)
        throw new Error('Unstable resource ' + source.label);
    }
    return result;
  });
}

export function exerciseSelected(wasm, { cases, projectCases, setup, resources }) {
  return {
    results: cases.length ? exercise(wasm.TimingContext, cases) : [],
    projects: projectCases.length
      ? exerciseProjects(wasm.Project, projectCases, setup, wasm.TimingContext, wasm)
      : [],
    resources: resources.length ? exerciseResources(wasm.readResourceXml, resources) : [],
  };
}
