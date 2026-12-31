// Opt-in companion to export_welcome_exchange and receive_welcome_exchange.
// Electron here means the live TypeScript model, session and editor commands.
// This is not a second UI authoring run or a desktop playback check.
import assert from 'node:assert/strict';
import { readFileSync, realpathSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { basename, dirname, join } from 'node:path';
import { compareAudio } from './welcome-audio.mjs';
import { data, electronReference } from './electron-reference.mjs';

const stage = process.argv[2];
assert.ok(['prepare', 'verify', 'measure'].includes(stage), 'Expected prepare, verify or measure');
const root = realpathSync(process.env.BLUE_WELCOME_EXCHANGE_DIR);
assert.equal(dirname(root), realpathSync(tmpdir()));
assert.match(basename(root), /^blue-welcome-[\w-]+$/);
const media = 'media/source.wav';
function input(file) {
  const path = join(root, file);
  assert.equal(realpathSync(path), path);
  return readFileSync(path);
}
const read = (file) => input(file).toString('utf8');
const save = (file, text) => writeFileSync(join(root, file), text, { flag: 'wx' });

function check(project, edited, second = 2) {
  const score = project.getScore();
  const timing = score.getTimeContext();
  assert.deepEqual(
    timing
      .getMeterMap()
      .getEntries()
      .map(({ measure, meter }) => [measure, meter.numBeats, meter.beatLength]),
    [
      [1, 3, 4],
      [2, 7, 8],
    ],
  );
  const tempo = timing.getTempoMap();
  assert.deepEqual(
    tempo.getTempoPoints().map((_, i) => [tempo.getBeat(i), tempo.getTempo(i)]),
    [
      [0, 120],
      [2, 60],
    ],
  );
  const [[rhythm, melody], [track]] = score;
  const pattern = rhythm[0].getPattern(0);
  assert.equal(pattern.patternScore, 'i2 0 0.125 550');
  assert.equal(
    pattern.values.map(Number).join(''),
    edited ? '0000000000001110' : '0000000000001010',
  );
  const master = project.getMixer().getMaster().getLevelParameter();
  assert.deepEqual(rhythm.getAutomationParameters().getIds(), [master.getUniqueId()]);
  assert.ok(master.isAutomationEnabled());
  assert.equal(master.getCurve(), 'LINEAR');
  const points = master.getPoints();
  assert.deepEqual(
    points.map((p) => p.time),
    [0, 2, 3],
  );
  for (const [i, db] of [0, edited ? -3 : -6, 0].entries())
    assert.ok(Math.abs(points[i].value - db) < 0.001, JSON.stringify(points));
  const notes = melody[0][0][0].getNotes();
  assert.deepEqual(
    notes.map((n) => [n.getStart(), n.getDuration(), n.getOctave(), n.getScaleDegree()]),
    [
      [0.5, 0.5, 8, 0],
      [second, 0.5, 8, 7],
    ],
  );
  assert.equal(track.length, 1);
  const clip = track[0];
  assert.equal(clip.getAudioFile(), media);
  assert.equal(clip.getStartTime().toBeats(score.getTimeContext()), 4);
  assert.equal(clip.getFileStartTime(), 0.125);
  assert.equal(clip.getExcerpt().endSeconds, 0.625);
  assert.equal(clip.getExcerpt().mode, 'original');
}

async function edit(vite, project) {
  const { ProjectSession } = await vite.ssrLoadModule('/src/main/project-session.ts');
  const { createProjectHistory } = await vite.ssrLoadModule('/src/main/project-history.ts');
  const { MockHistoryContext } = await vite.ssrLoadModule(
    '/src/main/project-history-test-support.ts',
  );
  const { assignScoreObjectId } = await vite.ssrLoadModule(
    '/src/shared/project-editor/identity.ts',
  );
  const session = new ProjectSession();
  const { documentId } = session.replace(project, join(root, 'rust.blue'));
  const history = createProjectHistory({ session });
  const context = new MockHistoryContext('welcome');
  const live = () => session.read().data;
  const request = async (method, ...args) => {
    const next = { commit: 'nextCommitRequest', undo: 'nextUndoRequest', redo: 'nextRedoRequest' }[
      method
    ];
    const result = await history[method](
      context[next](documentId, session.read().revision, ...args),
    );
    assert.equal(result.status, 'committed', JSON.stringify(result));
  };
  function patch(type, changes) {
    const nested = type === 'PianoRoll';
    const group = live().getScore()[0];
    const object = nested ? group[1][0][0][0] : group[0][0];
    const target = {
      selectionId: assignScoreObjectId(object),
      selectedObjectType: type,
      editorObjectType: type,
      ownerKind: 'timeline',
      displayContext: 'timeline',
      supportsTimeBehavior: true,
      supportsRepeatPoint: true,
      supportsNoteProcessorChain: true,
      location: {
        rootGroupIndex: 0,
        layerIndex: 0,
        objectIndex: 0,
        containerPath: nested ? [{ layerIndex: 1, objectIndex: 0 }] : [],
      },
    };
    return { score: { type: 'updateTypeSpecificEditor', target, patch: changes } };
  }
  history.checkpointSave();
  const original = live().saveToString();
  save('electron-original.blue', original);
  const master = live().getMixer().getMaster().getLevelParameter();
  const points = master.getPoints();
  points[1].value = -3;
  await request('commit', 'Edit pattern and Master volume', [
    patch('PatternObject', { toggleStep: { patternIndex: 0, stepIndex: 13 } }),
    { score: { type: 'setAutomationPoints', parameterId: master.getUniqueId(), points } },
  ]);
  check(live(), true);
  const edited = live().saveToString();
  assert.ok(history.isDirty());
  await request('undo');
  assert.equal(live().saveToString(), original);
  assert.ok(!history.isDirty());
  await request('redo');
  assert.equal(live().saveToString(), edited);
  save('electron-edited.blue', edited);
  history.checkpointSave();
  await request('commit', 'Move nested note', [
    patch('PianoRoll', {
      pianoRollNoteBatch: { operations: [{ kind: 'update', noteIndex: 1, note: { start: 2.25 } }] },
    }),
  ]);
  check(live(), true, 2.25);
  const moved = live().saveToString();
  for (const method of ['undo', 'redo', 'undo']) {
    await request(method);
    assert.equal(history.isDirty(), method === 'redo');
    assert.equal(live().saveToString(), method === 'redo' ? moved : edited);
  }
  console.log(
    'Electron typed history restored the saved composition after nested note Undo/Redo/Undo.',
  );
}

async function exchange(vite) {
  const { readProjectXml, createAudioLayoutManifest } = await vite.ssrLoadModule(data);
  function open(file, edited) {
    const parsed = readProjectXml(read(file + '.blue'));
    assert.ok(parsed.ok, JSON.stringify(parsed.diagnostics));
    check(parsed.value, edited);
    return parsed.value;
  }
  const project = open('rust', false);
  if (stage === 'prepare') await edit(vite, project);
  const original = open('electron-original', false);
  const edited = open('electron-edited', true);
  assert.equal(original.saveToString(), read('electron-original.blue'));
  assert.equal(edited.saveToString(), read('electron-edited.blue'));
  assert.equal(read('rust.blue'), read('electron-original.blue'));
  if (stage === 'prepare') return;
  const returned = open('rust-return', true);
  assert.equal(returned.saveToString(), edited.saveToString());
  assert.equal(read('rust-return.blue'), read('electron-edited.blue'));
  const layout = createAudioLayoutManifest({
    [media]: { filePath: media, status: 'verified', channels: 2, sampleRate: 48_000, duration: 1 },
  });
  for (const profile of ['realtime', 'disk']) {
    const generate = (doc) =>
      profile === 'disk' ? doc.toDiskCSD(undefined, layout) : doc.toCSD(undefined, layout);
    const before = generate(original);
    const after = generate(edited);
    assert.equal(generate(project), before);
    assert.equal(generate(returned), after);
    assert.notEqual(before, after);

    const rust = (name) => read(name + '-' + profile + '.csd');
    assert.equal(rust('rust-original'), rust('rust'));
    assert.equal(rust('rust-received'), rust('rust-return'));
    assert.notEqual(rust('rust'), rust('rust-return'));
    function events(text, track) {
      const lines = text
        .split('<CsScore>')[1]
        .split('</CsScore>')[0]
        .trim()
        .split(/\r?\n/)
        .filter(Boolean);
      const isTrack = (line) => /^i3\s/.test(line);
      assert.deepEqual(
        lines.filter(isTrack).map((line) => line.split(/\s+/).slice(1).map(Number)),
        [track],
      );
      return lines.filter((line) => !isTrack(line));
    }
    // Electron reserves p4 = 0, then writes source-in, elapsed entry
    // seconds and output duration in p5–p7. Rust uses p4–p6 for source
    // skip, elapsed time and the excerpt-duration gate.
    const tsTrack = [4, 0.5, 0, 0.125, 0, 0.5, 0, 0, 0, 0, 0];
    const rustTrack = [4, 0.5, 0.125, 0, 0.5];
    assert.deepEqual(events(before, tsTrack), events(rust('rust'), rustTrack));
    assert.deepEqual(events(after, tsTrack), events(rust('rust-return'), rustTrack));
    if (profile === 'disk') {
      // Replace just the absolute generated Track reference. Execute only
      // the resulting pinned bytes, never the caller's free-form CSD.
      const source = join(root, media).replaceAll('\\', '/');
      const relocate = (csd) => {
        assert.ok(csd.includes('"' + source + '"'));
        return csd.replace('"' + source + '"', '"' + media + '"');
      };
      await compareAudio(
        input(media),
        {
          original: [before, relocate(rust('rust'))],
          edited: [after, relocate(rust('rust-return'))],
        },
        stage === 'measure'
          ? { original: input('rust.blue'), edited: input('rust-return.blue') }
          : undefined,
      );
    }
  }
}

const vite = await electronReference();
try {
  await exchange(vite);
} finally {
  await vite.close();
}
