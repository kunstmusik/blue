import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { referenceRequire } from './reference-build.mjs';

const blue = referenceRequire('index.js');
const { prepareTriggerBatch } = referenceRequire('live/blue-live-trigger.js');

const load = (xml) => {
  const result = blue.readProjectXml(xml, { kind: 'project', label: 'saved.blue' });
  assert.ok(result.ok, JSON.stringify(result.diagnostics));
  return result.value;
};

function applyEdit(project, edit) {
  const live = project.getLiveData();
  const cell = () => live.getLiveObjectBins().getLiveObjectByUniqueId(edit.id);
  switch (edit.kind) {
    case 'setEnabled':
      cell().setEnabled(edit.enabled);
      break;
    case 'setTempo':
      live.setTempo(edit.tempo);
      break;
    case 'setScoreText':
      cell().getSoundObject().setScoreText(edit.text);
      break;
    default:
      throw new Error('Unexpected Blue Live parity edit: ' + edit.kind);
  }
}

// Electron's preparation is asynchronous and the suite is not. Every expected
// batch comes from it, one isolated project for each request.
async function batches(xml, selectedId, edits) {
  const read = async (mode, id) => {
    const project = load(xml);
    for (const edit of edits) applyEdit(project, edit);
    const result = await prepareTriggerBatch(project, mode, id);
    // GPUI submits managed input only, so a batch that Electron could send
    // only as score text fails here.
    if (result.kind === 'failure' || result.batch?.managedError) return { failed: true };
    if (result.kind === 'empty') return [];
    return result.batch.rows.map((row) => ({
      instrument: row.instrument,
      onsetSeconds: row.startSeconds,
      durationSeconds: row.durationSeconds,
      pfields: [...row.pfields],
    }));
  };
  return { selected: await read('selected', selectedId), enabled: await read('enabled') };
}

const at = (object, name, start = 0, duration = 4) => {
  object.setName(name);
  object.setStartTime(blue.TimePosition.beats(start));
  object.setSubjectiveDuration(blue.TimeDuration.beats(duration));
  return object;
};

function score(name, text, start = 0, duration = 4) {
  const object = at(new blue.GenericScore(), name, start, duration);
  object.setScoreText(text);
  return object;
}

function pattern(text) {
  const object = at(new blue.PatternObject(), 'pattern', 1);
  const row = new blue.Pattern(16);
  row.patternScore = text;
  row.values[0] = row.values[3] = row.values[5] = true;
  object.addPattern(row);
  return object;
}

function pianoRoll(instrument) {
  const object = at(new blue.PianoRoll(), 'piano', 0.5);
  object.setInstrumentId(instrument);
  object.setNoteTemplate('i <INSTR_ID> <START> <DUR> <FREQ> 0.2');
  for (const [start, duration, degree] of [
    [1, 0.5, 4],
    [0, 1, 0],
  ]) {
    const note = new blue.PianoNote();
    note.setStart(start);
    note.setDuration(duration);
    note.setOctave(8);
    note.setScaleDegree(degree);
    object.addNote(note);
  }
  return object;
}

function jmask() {
  const object = at(new blue.JMask(), 'jmask', 0.25, 3);
  object.setSeedUsed(true);
  object.setSeed('42');
  return object;
}

function tracker() {
  const object = at(new blue.TrackerObject(), 'tracker', 2);
  const track = new blue.Track();
  track.setNoteTemplate('i <INSTR_ID> <START> <DUR> <db>');
  track.setInstrumentId('1');
  const tracks = new blue.TrackList();
  tracks.addTrack(track);
  tracks.setSteps(8);
  for (const step of [0, 2, 3]) track.getTrackerNote(step).setValue(1, `8.0${step}`);
  for (const step of [0, 2, 3]) track.getTrackerNote(step).setValue(2, '-12');
  object.setTracks(tracks);
  object.setStepsPerBeat(2);
  return object;
}

function polyObject() {
  const poly = at(new blue.PolyObject(true), 'poly', 3, 2);
  const layer = new blue.SoundLayer();
  layer.push(score('late', 'i1 0 1 440\ni1 1 1 550', 2, 4));
  layer.push(score('early', 'i2 0 2 660', 0, 1));
  poly.push(layer);
  return poly;
}

function processed() {
  const object = score('processed', 'i1 0 1 100 8.00\ni1 1 -1 200 8.04\ni1 2 1 300 8.07', 1);
  const add = new blue.AddProcessor();
  add.setPfield(4);
  add.setVal(5);
  const pitch = new blue.PchAddProcessor();
  pitch.setPfield(5);
  pitch.setVal(3);
  object.getNoteProcessorChain().addProcessor(add);
  object.getNoteProcessorChain().addProcessor(pitch);
  object.getNoteProcessorChain().addProcessor(new blue.RetrogradeProcessor());
  return object;
}

// A 2 by 2 grid. The adapter exercise needs the last slot to stay empty.
function project(tempo, cells, library = []) {
  const data = new blue.BlueData();
  data.getLiveData().setTempo(tempo);
  for (const object of library) data.getSoundObjectLibrary().addObject(object);
  const bins = new blue.LiveObjectBins(2, 2);
  cells.forEach(([id, enabled, object], index) => {
    const cell = new blue.LiveObject();
    cell.setUniqueId(id);
    cell.setEnabled(enabled);
    cell.setSoundObject(object);
    bins.setLiveObject(Math.floor(index / 2), index % 2, cell);
  });
  data.getLiveData().setLiveObjectBins(bins);
  return data.saveToString();
}

function fixedCase() {
  const fixed = readFileSync(
    new URL('../fixtures/scheduled-piano-roll.blue', import.meta.url),
    'utf8',
  );
  const cell = (id, enabled, start, text) =>
    `<liveObject uniqueId="${id}"><enabled>${enabled}</enabled><soundObject type="blue.soundObject.GenericScore"><name>${id}</name><startTime type="BEATS"><csoundBeats>${start}</csoundBeats></startTime><subjectiveDuration type="BEATS"><csoundBeats>1</csoundBeats></subjectiveDuration><timeBehavior>0</timeBehavior><score>${text}</score></soundObject></liveObject>`;
  const grid =
    '<liveObjectBins columns="2" rows="2"><bin>' +
    cell('first', false, 2, 'i1.06 1 2 220 0.12\ni1.06 + . . .') +
    cell('second', true, 0, 'i1 3 -1.19 330 0.2') +
    '</bin><bin>' +
    cell('third', true, 0.25, 'i1 0.5 0.25 440 0.25') +
    '<null/></bin></liveObjectBins>';
  const live =
    '<liveData><commandLineEnabled>false</commandLineEnabled><commandLineOverride>false</commandLineOverride><tempo>120</tempo>' +
    grid +
    '</liveData>';
  return [
    'Blue Live fixed synth batch and canonical reload',
    fixed.replace('</blueData>', live + '</blueData>'),
    [
      { kind: 'setEnabled', id: 'first', enabled: true },
      { kind: 'setTempo', tempo: 30 },
      { kind: 'setScoreText', id: 'first', text: 'i1.06 2 0.2 275 0.05\n' },
    ],
  ];
}

// Keep the numbered assignment and the grid of the fixed synth study.
// The first Machine starts disabled and the third is part of both batches.
function machineCase(selfTarget = false) {
  const [, projectXml, edits] = fixedCase();
  const machine = (start, notes) =>
    `<soundObject type="blue.soundObject.Machine"><name>Literal</name><startTime>${start}</startTime>` +
    '<subjectiveDuration>12</subjectiveDuration><timeBehavior>1</timeBehavior>' +
    '<outputMode>SCORE</outputMode>' +
    '<instrument type="blue.orchestra.BlueSynthBuilder"><name>Unused</name></instrument>' +
    '<scoreGeneration mode="CSOUND_SCORE" languageType="PYTHON">' +
    `<code>inactive</code><noteText>${notes}</noteText><commandLine/></scoreGeneration>` +
    '<comment/></soundObject>';
  const target = selfTarget ? '&lt;MACHINE_ID&gt;' : '1';
  const xml = projectXml
    .replace(
      /<soundObject [^>]*><name>first<\/name>[\s\S]*?<\/soundObject>/,
      machine(2, 'i1.25 1 2 330 0.1 "hello world" "semi; // literal"'),
    )
    .replace(
      /<soundObject [^>]*><name>third<\/name>[\s\S]*?<\/soundObject>/,
      machine(0, `i${target} 0 1 550 0.1`),
    );
  assert.equal(xml.match(/blue\.soundObject\.Machine/g)?.length, 2);
  const name = selfTarget
    ? 'Blue Live literal Machine self target rejects the enabled batch'
    : 'Blue Live literal Machine selection and enabled batch';
  return [name, xml, edits.slice(0, 2)];
}

// Each generator is the selected cell, then part of a multiple-target batch.
function generatedCase(name, object, library) {
  const xml = project(
    90,
    [
      ['first', false, object],
      ['second', true, score('plain', 'i"Lead" 0 1 "a b" 2\ni3 1 2 440', 0.5)],
      ['third', true, object.deepCopy()],
    ],
    library,
  );
  return [
    'Blue Live ' + name,
    xml,
    [
      { kind: 'setEnabled', id: 'first', enabled: true },
      { kind: 'setTempo', tempo: 45 },
    ],
  ];
}

const source = score('source', 'i1 1 1 440\ni1 2 2 550', 4, 3);
const instance = at(new blue.Instance(), 'instance', 2, 6);
instance.setSoundObject(source);
const scaled = score('scaled', 'i1 0 1\ni1 1 1', 1, 8);
scaled.setTimeBehavior(blue.TimeBehavior.SCALE);

const cases = [
  fixedCase(),
  machineCase(),
  machineCase(true),
  generatedCase('PatternObject', pattern('i1 0 .25 90\ni1 .125 .125 91')),
  generatedCase('PianoRoll', pianoRoll('1')),
  generatedCase('named PianoRoll', pianoRoll('Lead')),
  generatedCase('JMask', jmask()),
  generatedCase('Tracker', tracker()),
  generatedCase('PolyObject', polyObject()),
  generatedCase('Instance', instance, [source]),
  generatedCase('note processors', processed()),
  generatedCase('ignores the target time behavior', scaled),
  [
    'Blue Live batch with one failing cell',
    project(60, [
      ['first', false, score('good', 'i1 0 1')],
      ['second', true, score('good', 'i1 0 1')],
      ['third', true, score('bad', 'i0 0 1')],
    ]),
    [],
  ],
];

// Keyed by the case object, which the suite passes back with its project.
const expected = new Map();
for (const [name, xml, edits] of cases) {
  expected.set(
    { selectedId: 'first', edits },
    {
      name,
      xml,
      states: {
        before: await batches(xml, 'first', []),
        after: await batches(xml, 'first', edits),
      },
    },
  );
}

function moveLiveNote(project, { selectedId, rollMove }) {
  const bins = project.getLiveData().getLiveObjectBins();
  const cell = bins.getLiveObjectByUniqueId(selectedId);
  const roll = cell.getSoundObject();
  assert.ok(roll instanceof blue.PianoRoll);
  const { index, start, octave, scaleDegree } = rollMove.op;
  const note = roll.getNotes()[index];
  note.setStart(start);
  note.setOctave(octave);
  note.setScaleDegree(scaleDegree);
}

async function directRollCase() {
  const xml = readFileSync(
    new URL('../fixtures/blue-live-piano-roll.blue', import.meta.url),
    'utf8',
  );
  const request = {
    selectedId: 'two',
    edits: [],
    rollMove: {
      slot: { column: 0, row: 1 },
      op: { type: 'moveNote', index: 0, start: 1, octave: 8, scaleDegree: 4 },
    },
  };
  const before = await batches(xml, request.selectedId, []);
  const project = load(xml);
  moveLiveNote(project, request);
  const after = await batches(project.saveToString(), request.selectedId, []);
  assert.equal(before.selected[0].onsetSeconds, 0.5);
  assert.equal(after.selected[0].onsetSeconds, 1);
  assert.notDeepEqual(after.selected[0].pfields, before.selected[0].pfields);
  assert.equal(before.enabled.length, 2);
  assert.deepEqual(after.enabled, before.enabled);
  expected.set(request, {
    name: 'Blue Live direct disabled PianoRoll edit and selected trigger',
    xml,
    states: { before, after },
  });
}

function paintLivePattern(project, { selectedId, patternEdit }) {
  const bins = project.getLiveData().getLiveObjectBins();
  const pattern = bins.getLiveObjectByUniqueId(selectedId).getSoundObject();
  assert.ok(pattern instanceof blue.PatternObject);
  const { cells, enabled } = patternEdit.op;
  for (const { row, step } of cells) pattern.getPattern(row).values[step] = enabled;
}

async function directPatternCase() {
  const xml = readFileSync(new URL('../fixtures/blue-live-pattern.blue', import.meta.url), 'utf8');
  const request = {
    selectedId: 'two',
    edits: [],
    patternEdit: {
      slot: { column: 0, row: 1 },
      op: {
        type: 'setSteps',
        cells: [
          { row: 0, step: 0 },
          { row: 0, step: 4 },
        ],
        enabled: true,
      },
    },
  };
  const before = await batches(xml, request.selectedId, []);
  const project = load(xml);
  paintLivePattern(project, request);
  const after = await batches(project.saveToString(), request.selectedId, []);
  assert.equal(before.selected.length, 2);
  assert.equal(after.selected.length, 4);
  assert.deepEqual(after.enabled, before.enabled);
  expected.set(request, {
    name: 'Blue Live disabled PatternObject paint and selected trigger',
    xml,
    states: { before, after },
  });
}

// Electron discovery scans Score and Clips. Compare its underlying AudioFile
// setter and canonical XML directly, leaving the disabled source untriggered.
function relinkTake(data, repair) {
  const bins = data.getLiveData().getLiveObjectBins();
  const take = bins.getLiveObjectByUniqueId('take').getSoundObject();
  assert.ok(take instanceof blue.AudioFile);
  assert.equal(take.getSoundFileName(), repair.originalPath);
  take.setSoundFileName(repair.replacementPath);
}

async function disabledAudioCase() {
  const take = at(new blue.AudioFile(), 'Live take');
  take.setSoundFileName('gone.wav');
  take.setCsoundPostCode('outs aChannel1, aChannel1');
  const xml = project(60, [
    ['first', true, score('Plain', 'i1 0 1')],
    ['take', false, take],
  ]);
  const audioRepair = {
    originalPath: 'gone.wav',
    replacementPath: 'media/take.wav',
    durationSeconds: 4,
    channels: 1,
  };
  const before = await batches(xml, 'first', []);
  const edited = load(xml);
  relinkTake(edited, audioRepair);
  const after = await batches(edited.saveToString(), 'first', []);
  assert.deepEqual(after, before);
  expected.set(
    { selectedId: 'first', edits: [], audioRepair },
    {
      name: 'Blue Live relink a disabled AudioFile without changing the sounding cell',
      xml,
      states: { before, after },
    },
  );
}

await disabledAudioCase();
await directPatternCase();
await directRollCase();

export function blueLiveCases({ add }) {
  for (const [blueLiveCase, { name, xml }] of expected) add(name, xml, { blueLiveCase });
}

export function blueLiveReference(project, blueLiveCase) {
  if (blueLiveCase.audioRepair) relinkTake(project, blueLiveCase.audioRepair);
  if (blueLiveCase.patternEdit) paintLivePattern(project, blueLiveCase);
  if (blueLiveCase.rollMove) moveLiveNote(project, blueLiveCase);
  for (const edit of blueLiveCase.edits) applyEdit(project, edit);
  return { ...expected.get(blueLiveCase).states, xml: project.saveToString() };
}
