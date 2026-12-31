import assert from 'node:assert/strict';
import { compilePair } from './exercise.mjs';
import { processorFamilies } from './processor-execution.mjs';
import { referenceRequire } from './reference-build.mjs';

const {
  CompileData,
  getClipPlaybackProfile,
  initializeJavaScriptRuntime,
  Machine,
  TrackLayerGroup,
  prepareClipPlayback,
  prepareClipPlacement,
  readProjectXml,
  TimePosition,
} = referenceRequire('index.js');
const { createConstantPlaybackContext } = referenceRequire('time/time-context.js');
// JavaScript objects in the generated reference run in live QuickJS.
await initializeJavaScriptRuntime();

export function launcherReference(project) {
  const selection = project
    .getClips()
    .scenes.flatMap((row) =>
      row.cells.filter((c) => c.kind === 'clip').map((c) => ({ sceneId: row.id, clipId: c.id })),
    );
  const prepared = prepareClipPlayback(project, selection);
  assert.ok(prepared.eligible, JSON.stringify(prepared.reasons));
  const tracks = [...project.getScore()]
    .filter((group) => group instanceof TrackLayerGroup)
    .flatMap((group) => [...group].map((track) => [group.getUniqueId(), track.getUniqueId()]));
  return prepared.clips.map(({ clipId, groupId, trackId, durationBeats, loop, events }, index) => ({
    clipId,
    trackKey: tracks.findIndex(([group, track]) => group === groupId && track === trackId) + 1,
    instanceId: String(index + 1),
    lengthBeats: durationBeats,
    looping: loop,
    events: events.map(({ key, startBeat, endBeat, pfields }) => {
      const [source, sourceOrder] = JSON.parse(key);
      assert.equal(source, clipId);
      return {
        key: String(sourceOrder + 1),
        sourceOrder,
        startBeat,
        endBeat,
        pfields: [...pfields],
      };
    }),
  }));
}

/** Root Track events for the script-free Machine handoff fixture. */
export function launcherScoreReference(project) {
  const context = createConstantPlaybackContext(
    project.getScore().getTimeContext(),
    getClipPlaybackProfile(project).bpm,
  );
  const tracks = [...project.getScore()]
    .filter((group) => group instanceof TrackLayerGroup)
    .flatMap((group) => [...group]);
  const compile = new CompileData(project.getArrangement(), project.getTableSet());
  const attributed = [];
  for (const [index, track] of tracks.entries()) {
    const notes = track.generateForCSD(context, compile, 0, -1);
    for (const note of notes) {
      const startBeat = note.getStartTime();
      const duration = note.getSubjectiveDuration();
      const pfields = [Number(note.getPField(1)), startBeat, duration];
      for (let p = 4; p <= note.getPCount(); p++) pfields.push(Number(note.getPField(p)));
      const sourceOrder = attributed.length;
      attributed.push({
        trackKey: index + 1,
        event: {
          key: String(sourceOrder + 1),
          sourceOrder,
          startBeat,
          endBeat: startBeat + duration,
          pfields,
        },
      });
    }
  }
  assert.equal(attributed.length, 2);
  attributed.sort((a, b) => a.event.startBeat - b.event.startBeat);
  return {
    events: attributed.map((row) => row.event),
    scoreTrackKeys: attributed.map((row) => row.trackKey),
  };
}

/**
 * The launcher reference above only admits the objects Electron's launcher
 * accepts. Every other script-free object must sound as the Score generates it,
 * so this follows Track and Score generation in live TypeScript.
 */
export function generatedLauncherReference(project) {
  // The launcher hears one constant tempo, whatever the time base of a length.
  const context = createConstantPlaybackContext(
    project.getScore().getTimeContext(),
    getClipPlaybackProfile(project).bpm,
  );
  const groups = [...project.getScore()].filter((group) => group instanceof TrackLayerGroup);
  const tracks = groups.flatMap((group) =>
    [...group].map((track) => ({ group: group.getUniqueId(), track })),
  );
  // Private Audio voices reserve successive numbers after the authored
  // arrangement. The same allocation scope serves every cell of this graph.
  const voices = new CompileData(project.getArrangement(), project.getTableSet());
  const clips = [];
  for (const row of project.getClips().scenes) {
    for (const cell of row.cells.filter((c) => c.kind === 'clip')) {
      const trackKey =
        tracks.findIndex(
          ({ group, track }) => group === cell.groupId && track.getUniqueId() === cell.trackId,
        ) + 1;
      const length = cell.item.getSubjectiveDuration().toBeats(context);
      const compileData =
        cell.item instanceof Machine && cell.item.getOutputMode() === 'AUDIO'
          ? voices
          : CompileData.createEmptyCompileData();
      let notes = cell.item.generateForCSD(context, compileData, 0, -1);
      notes = tracks[trackKey - 1].track.getNoteProcessorChain().apply(notes);
      notes = project.getScore().getNoteProcessorChain().apply(notes);
      const events = [...notes].map((note, sourceOrder) => {
        const startBeat = note.getStartTime();
        const end = startBeat + note.getSubjectiveDuration();
        const endBeat = Math.min(end, length);
        const pfields = [];
        for (let p = 1; p <= note.getPCount(); p++) pfields.push(Number(note.getPField(p)));
        pfields[1] = startBeat;
        pfields[2] = end > length ? length - startBeat : note.getSubjectiveDuration();
        return { key: String(sourceOrder + 1), sourceOrder, startBeat, endBeat, pfields };
      });
      assert.ok(events.length, `no notes for ${cell.id}`);
      events.sort((a, b) => a.startBeat - b.startBeat);
      if (compileData === voices) {
        // The Electron shared launcher uses a temporary p1 until a self
        // occurrence is bound. Compare that binding separately from the
        // concrete number produced by standalone Score generation above.
        const prepared = prepareClipPlayback(project, [{ sceneId: row.id, clipId: cell.id }], {
          privateMachines: true,
          liveOrchestra: {},
        });
        assert.ok(prepared.eligible, prepared.reason);
        const [cycle] = prepared.clips;
        const [occurrence] = cycle.privateMachinePlan.occurrences;
        assert.equal(cycle.clipId, cell.id);
        assert.equal(cycle.durationBeats, length);
        assert.equal(cycle.loop, cell.mode === 'loop');
        assert.equal(occurrence.trackId, cell.trackId);
        assert.equal(occurrence.originBeat, 0);
        assert.equal(occurrence.spanBeats, length);
        assert.equal(cycle.events.length, 1);
        const [event] = cycle.events;
        assert.deepEqual(event.target, { kind: 'self', occurrenceId: occurrence.id });
        assert.equal(event.trackTarget, undefined);
        assert.equal(event.startBeat, events[0].startBeat);
        assert.equal(event.endBeat, events[0].endBeat);
        assert.deepEqual(event.pfields.slice(1), events[0].pfields.slice(1));
      }
      clips.push({
        clipId: cell.id,
        trackKey,
        instanceId: String(clips.length + 1),
        lengthBeats: length,
        looping: cell.mode === 'loop',
        events,
      });
    }
  }
  return clips;
}

/** Every numbered instrument an example object may address. */
function numberedInstruments(study) {
  const instrument = /<instrumentAssignment[\s\S]*?<\/instrumentAssignment>/.exec(study)[0];
  return study.replace(
    instrument,
    Array.from({ length: 16 }, (_, i) =>
      instrument.replace('arrangementId="1"', `arrangementId="${i + 1}"`),
    ).join(''),
  );
}

export function launcherObjectCases({ add, study }) {
  const notes = 'i1 0 1 100 0.125 8.00\ni1 1 0.5 200 0.25 8.01\ni1 3 0.25 300 0.5 9.02';
  const object = (type, body, behavior = 2) =>
    `<soundObject type="blue.soundObject.${type}"><startTime>0</startTime>` +
    `<subjectiveDuration>4</subjectiveDuration><timeBehavior>${behavior}</timeBehavior>` +
    `${body}</soundObject>`;
  const score = object('GenericScore', `<score>${notes}</score>`);
  const orchestra = numberedInstruments(study);
  const low = /(<clip id="low"[^>]*>\s*)<soundObject[\s\S]*?<\/soundObject>/;
  const clip = (sound) => orchestra.replace(low, (_, head) => head + sound);
  const chain = (row) => `<noteProcessorChain>${row}</noteProcessorChain>`;
  const machine = (behavior) =>
    object(
      'Machine',
      '<outputMode>SCORE</outputMode>' +
        '<instrument type="blue.orchestra.BlueSynthBuilder"><name>Unused</name></instrument>' +
        '<scoreGeneration mode="CSOUND_SCORE" languageType="PYTHON">' +
        `<code>inactive</code><noteText>${notes}</noteText><commandLine/></scoreGeneration>` +
        '<comment/>',
      behavior,
    );
  const cases = [
    [
      'Machine private Audio',
      clip(
        machine(2)
          .replace('>SCORE<', '>AUDIO<')
          .replace(
            '<name>Unused</name>',
            '<name>Private</name><instrumentText>aTone poscil 0.12, 220\nouts aTone, aTone</instrumentText>',
          ),
      ),
    ],
    ['Machine literal Score', clip(machine(2)), { generated: false }],
    ['Machine scaled Score', clip(machine(1))],
    [
      'Machine root Track handoff',
      clip(score).replace(
        '<track name="Second" uniqueId="second"/>',
        `<track name="Second" uniqueId="second">${machine(2).replace(notes, 'i1 0.5 1.25 330 0.125\ni1 2 1 550 0.25')}</track>`,
      ),
      { launcherScore: true },
    ],
    ['GenericScore scaled', clip(object('GenericScore', `<score>${notes}</score>`, 1))],
    ['GenericScore repeated', clip(object('GenericScore', '<score>i1 0 1 100 0.125</score>', 0))],
    [
      'Instance',
      clip(object('Instance', '<soundObjectReference soundObjectLibraryID="0"/>')).replace(
        '<arrangement>',
        `<soundObjectLibrary>${score}</soundObjectLibrary><arrangement>`,
      ),
    ],
    [
      'JMask',
      clip(
        object(
          'JMask',
          '<seedUsed>true</seedUsed><seed>-327</seed><generationMode>2</generationMode><field>' +
            [1, 0.5, 0.25]
              .map(
                (v) =>
                  '<parameter name="value"><generator type="blue.soundObject.jmask.Constant">' +
                  `<value>${v}</value></generator></parameter>`,
              )
              .join('') +
            '<parameter name="value"><generator type="blue.soundObject.jmask.Random">' +
            '<min>200</min><max>500</max></generator></parameter></field>',
        ),
      ),
    ],
    [
      'TrackerObject',
      clip(
        object(
          'TrackerObject',
          '<stepsPerBeat>1</stepsPerBeat><trackList><steps>4</steps><track><name>Voices</name>' +
            '<instrumentId>1</instrumentId>' +
            '<noteTemplate>i &lt;INSTR_ID&gt; &lt;START&gt; &lt;DUR&gt; &lt;pitch&gt; &lt;gain&gt;</noteTemplate>' +
            '<columns><column><name>pitch</name><type>1</type><outputFrequency>true</outputFrequency>' +
            '<scale><baseFrequency>220</baseFrequency><ratios><ratio>1</ratio><ratio>1.5</ratio></ratios></scale></column>' +
            '<column><name>gain</name><type>4</type><usingRange>true</usingRange><rangeMin>0</rangeMin>' +
            '<rangeMax>1</rangeMax></column></columns><trackerNotes>' +
            ['8.0', '8.1', '9.0', '8.1']
              .map(
                (pitch) => `<trackerNote><field val="${pitch}"/><field val="0.20"/></trackerNote>`,
              )
              .join('') +
            '</trackerNotes></track></trackList>',
        ),
      ),
    ],
  ];
  for (const [kind, row] of processorFamilies) {
    cases.push([`object ${kind}`, clip(score.replace('<score>', chain(row) + '<score>'))]);
    cases.push([
      `Track ${kind}`,
      clip(score).replace(
        '<track name="First" uniqueId="first"/>',
        `<track name="First" uniqueId="first">${chain(row)}</track>`,
      ),
    ]);
  }
  cases.push([
    'Score Add',
    clip(score).replace(/<score>\s*<trackLayerGroup/, (found) =>
      found.replace('<score>', '<score>' + chain(processorFamilies[0][1])),
    ),
  ]);
  const timed = (type, body, duration, start = '<startTime>0</startTime>') =>
    `<soundObject type="blue.soundObject.${type}">${start}` +
    `<subjectiveDuration ${duration}</subjectiveDuration><timeBehavior>1</timeBehavior>` +
    `${body}</soundObject>`;
  const seconds = (value) => `type="SECONDS"><totalSeconds>${value}</totalSeconds>`;
  for (const [name, duration] of [
    ['seconds', seconds(4)],
    [
      'clock time',
      'type="TIME"><hours>0</hours><minutes>0</minutes><seconds>2</seconds><milliseconds>500</milliseconds>',
    ],
    ['frames', 'type="FRAME"><frameCount>88200</frameCount>'],
    ['bars', 'type="BBT"><bars>2</bars><beats>1</beats><ticks>0</ticks>'],
  ])
    cases.push([
      `${name} duration`,
      clip(timed('GenericScore', `<score>${notes}</score>`, duration)),
    ]);
  // A Track clip holds no PolyObject, so the one nesting is a library
  // reference, whose own seconds follow the launcher tempo too.
  cases.push([
    'nested seconds',
    clip(
      object('Instance', '<soundObjectReference soundObjectLibraryID="0"/>').replace(
        '<subjectiveDuration>4</subjectiveDuration>',
        `<subjectiveDuration ${seconds(4)}</subjectiveDuration>`,
      ),
    ).replace(
      '<arrangement>',
      `<soundObjectLibrary>${timed('GenericScore', `<score>${notes}</score>`, seconds(2))}` +
        '</soundObjectLibrary><arrangement>',
    ),
  ]);
  cases.push([
    'fractional instrument',
    clip(object('GenericScore', '<score>i1.5 0 1 100 0.125\ni1.25 1 2 200 0.25</score>')),
  ]);
  cases.push([
    'JavaScriptObject',
    clip(
      timed(
        'JavaScriptObject',
        '<javaScriptCode>score = "i1 0 " + blueDuration / 4 + " 100 0.125";</javaScriptCode>',
        seconds(4),
      ),
    ),
    { launcherScript: true },
  ]);
  for (const [name, xml, options] of cases) {
    assert.notEqual(xml, orchestra, name);
    add(`launcher generation ${name}`, xml, { launcher: true, generated: true, ...options });
  }
}

/** Adds the object held by a shipped example as the clip on the first Track. */
export function launcherExampleCases({ add, study, load, examples }) {
  for (const [name, type, xml] of examples) {
    // The shipped examples carry retired settings the loader warns about.
    const loaded = readProjectXml(xml, { kind: 'project', label: 'saved.blue' });
    assert.ok(loaded.ok, name);
    const source = loaded.value;
    const find = (node) => {
      if (node?.constructor?.name === type) return node;
      if (typeof node?.[Symbol.iterator] !== 'function') return null;
      for (const child of node) {
        const found = find(child);
        if (found) return found;
      }
      return null;
    };
    const sound = find(source.getScore());
    assert.ok(sound, `${name} has no ${type}`);
    const project = load(numberedInstruments(study));
    const copy = sound.deepCopy();
    copy.setStartTime(TimePosition.beats(0));
    project.getClips().getCell('loop', 'launcher', 'first').item = copy;
    const saved = project.saveToString().replace(/\s*<(timeUnit|duration)>[^<]*<\/\1>/g, '');
    add(`launcher generation ${name}`, saved, {
      launcher: true,
      generated: true,
    });
  }
}

function editGrid(grid, edit) {
  const { slot, sceneId, value } = edit;
  switch (edit.type) {
    case 'setLaunchMode':
      grid.launchMode = value;
      break;
    case 'setLaunchQuantization':
      grid.launchQuantization = value;
      break;
    case 'updateScene':
      Object.assign(grid.getScene(sceneId), { name: edit.name, color: edit.color });
      break;
    case 'setClipText':
      grid.getCell(slot.sceneId, slot.groupId, slot.trackId).item.setScoreText(edit.text);
      break;
    case 'updateClip':
      grid.getCell(slot.sceneId, slot.groupId, slot.trackId).mode = edit.mode;
      break;
    case 'moveScene':
      grid.moveScene(sceneId, edit.beforeSceneId ?? null);
      break;
    case 'setStop':
      grid.setCell(slot.sceneId, { groupId: slot.groupId, trackId: slot.trackId, kind: 'stop' });
      break;
    case 'clearCell':
      grid.clearCell(slot.sceneId, slot.groupId, slot.trackId);
      break;
    case 'removeScene':
      grid.removeScene(sceneId);
      break;
    default:
      throw new Error('Unknown grid edit ' + edit.type);
  }
}

export function clipsReference(project, edits, load) {
  const state = (p) => ({ xml: p.saveToString(), ...compilePair(p, () => p.saveToString()) });
  const before = state(project);
  const steps = edits.map((edit) => {
    const prior = project.saveToString();
    if (edit.place) {
      const { preview, placements } = prepareClipPlacement(project, edit.place);
      assert.deepEqual(preview.blockers, []);
      assert.ok(placements.length);
      for (const { track, item } of placements) track.push(item);
    } else editGrid(project.getClips(), edit);
    const next = state(project);
    return { changed: prior !== next.xml, ...next };
  });
  const { changed: _changed, ...saved } = steps.at(-1);
  assert.deepEqual(state(load(saved.xml)), saved);
  return { before, steps };
}
