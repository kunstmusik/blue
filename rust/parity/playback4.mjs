// TypeScript's Channel instance numbers change on every new project. Map
// these references to the persistent level IDs, including signature edges.
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { scheduledScoreSummary } from './exercise.mjs';
import { portableMap } from './meters63.mjs';
import { referenceRequire } from './reference-build.mjs';
const { sortSubChannelsForRendering } = referenceRequire('mixer/mute-solo-policy.js');
const { getTrackOwnerParameters } = referenceRequire('automation/project-parameter-catalog.js');
const { buildRuntimeScoreCSD } = referenceRequire('blue-data/csd-policy.js');
const { prepareSharedScore } = referenceRequire('score/runtime-score.js');

export function playback(result, project) {
  const start = project.getRenderStartTime();
  const mixer = project.getMixer();
  const stored = [...mixer.getAllSourceChannels(), ...mixer.getSubChannels(), mixer.getMaster()];
  const channels = [
    ...mixer.getAllSourceChannels(),
    ...sortSubChannelsForRendering([...mixer.getSubChannels()]),
    mixer.getMaster(),
  ];
  // Render snapshots clone parameters, minting fresh object IDs. Resolve each
  // compiled name to its authored owner through the same channel traversal.
  const owners = project
    .getArrangement()
    .getArrangement()
    .flatMap(({ enabled, instr }) => (enabled && instr ? (instr.getParameters?.() ?? []) : []));
  owners.push(...getTrackOwnerParameters(project.getScore()).map(({ parameter }) => parameter));
  if (mixer.isEnabled())
    for (const c of stored) {
      owners.push(
        ...[...c.getPreEffects(), ...c.getPostEffects()].flatMap((entry) => entry.getParameters()),
        c.getLevelParameter(),
      );
      if (mixer.isPanningEnabled())
        owners.push(
          c.getPanParameter(),
          c.getPanWidthParameter(),
          c.getDualPanLeftParameter(),
          c.getDualPanRightParameter(),
        );
    }
  // CompileData appends private voices after instruments and mixer controls.
  // Match their fresh UUIDs by compiled position.
  const ids = owners.map((p) => p.getUniqueId());
  if (result.parameters.length < ids.length)
    throw new Error('Missing authored playback parameters');
  for (let i = ids.length; i < result.parameters.length; i++) {
    let id = 'private:' + i;
    while (ids.includes(id)) id += '_';
    ids.push(id);
  }
  const parameters = result.parameters.map((p, i) => ({
    uniqueId: ids[i],
    name: p.getName(),
    compilationVarName: p.getCompilationVarName(),
    value: p.getValue(start),
    automationEnabled: p.isAutomationEnabled(),
    curve: p.getCurve(),
    resolution: p.getResolution(),
    points: p.getPoints().map(({ time, value }) => [time, value]),
  }));
  const blueX7Bindings = result.blueX7Bindings.map((b) => ({
    ...b,
    parameterChannels: Object.fromEntries(b.parameterChannels),
    directGlobalChannels: Object.fromEntries(b.directGlobalChannels),
  }));
  const { meterBindingMap, ...render } = result;
  const copy = JSON.parse(JSON.stringify({ ...render, parameters, blueX7Bindings }));
  for (const target of copy.midiInstrumentTargets ?? [])
    target.runtimeInstrumentId = String(target.runtimeInstrumentId);
  if (meterBindingMap) copy.meterBindingMap = portableMap(meterBindingMap);
  for (const binding of copy.pannerBindings?.channels ?? []) {
    binding.channelIdentity = channels[binding.channelOrdinal].getLevelParameter().getUniqueId();
  }
  const map = copy.mixerGateBindings;
  if (map) {
    const graph = JSON.parse(map.signature);
    const identities = new Map();
    const entries = new Map();
    for (const gate of map.gates) {
      const loc = gate.locator;
      if (loc.route === 'send') {
        const c = channels[loc.channelOrdinal];
        const chain = loc.chainKind === 'pre' ? c.getPreEffects() : c.getPostEffects();
        const owner = chain[loc.chainIndex].getParameters()[0];
        entries.set(loc.entryIdentity, 'send:' + owner.getUniqueId());
      }
      if (loc.association) {
        loc.entryIdentity = entries.get(loc.entryIdentity) ?? loc.entryIdentity;
        continue;
      }
      const id = channels[loc.channelOrdinal].getLevelParameter().getUniqueId();
      const identity = 'channel:' + loc.channelKind + ':' + id;
      identities.set(loc.channelIdentity, identity);
      if (loc.route === 'output') entries.set(loc.entryIdentity, 'output:' + id);
      loc.channelIdentity = identity;
      loc.entryIdentity = entries.get(loc.entryIdentity);
    }
    const canonical = (id) => identities.get(id) ?? id;
    for (const node of graph.nodes) node.identity = canonical(node.identity);
    for (const edge of graph.edges) {
      edge.sourceIdentity = canonical(edge.sourceIdentity);
      edge.targetIdentity = canonical(edge.targetIdentity);
      edge.entryIdentity = entries.get(edge.entryIdentity) ?? edge.entryIdentity;
    }
    map.signature = JSON.stringify(graph);
  }
  return copy;
}

export function playbackReference(p) {
  return {
    realtimePlayback: playback(p.toRealtimePlaybackCSD(), p),
    blueLive: playback(p.toBlueLiveCSD(), p),
  };
}

export const runtimeNames = new Set([
  'sparse',
  'canonical',
  'playback authored tempo precedence',
  'live grid and saved sets',
  'literal score Machine',
  'widget-controlled score Machine',
  'shared multiple targets',
  'shared full timeline with loop selection',
  'sequenced Machine',
  'Live Machine and saved triggers',
  'cropped render window',
  'disk ignores selected window',
  'shared always-on helper',
  'historical library cloned twice',
  'nested scale and chronological placement',
  'nested bounded render',
  'solo across groups',
  'piano roll frequency fields',
  'shared normalized library placements',
  'object layer group and score processors',
  'pattern grid solo and repeat',
  'project classic and modern opcodes',
  'embedded opcode alias and fresh name',
  'repeat and clip',
  'disabled assignment',
  'muted layer',
  'legacy live grid',
  'Machine combined template',
  'BlueX7 direct controls and inline algorithm',
  'BlueX7 shared module and offset controls',
]);

export function runtimeReference(p) {
  const compile = (shared) => {
    const r = buildRuntimeScoreCSD(p, () => {}, false, undefined, undefined, shared);
    return {
      startup: playback(r.startup, p),
      events: Array.from(r.events, (event) => event.toScoreText()),
      enabledTargets: [...r.enabledTargets],
      startupDependencySignature: r.startupDependencySignature,
    };
  };
  return { scheduled: compile(false), shared: compile(true) };
}

export function scheduledScoreReference(p, moves) {
  const prepare = () => {
    const prepared = prepareSharedScore(p);
    assert.ok(prepared.eligible, prepared.reason);
    const summary = scheduledScoreSummary(prepared);
    assert.equal(summary.tempo.length, 1);
    // Shared v1's scheduled mode requires a fixed point. With no successor
    // the TypeScript final segment flag has no tempo effect.
    summary.tempo = summary.tempo.map((point) => ({ ...point, linear: false }));
    // The broader TypeScript prepareSharedScore installs an unused clip
    // conditioner. This Score-only preparation has no readers or Clip targets.
    const conditioner = /^opcode BlueAudioClipCondition,[^\n]*\n[\s\S]*?^endop\n/m;
    for (const name of ['startup', 'startupDependencySignature']) {
      const body = summary[name].replace(conditioner, '');
      assert.ok(!body.includes('BlueAudioClipCondition'));
      summary[name] = body;
    }
    if (prepared.startup.parameters.length) {
      const { parameters, mixerGateBindings, pannerBindings } = playback(prepared.startup, p);
      summary.bindings = [parameters, mixerGateBindings ?? null, pannerBindings ?? null];
      if (mixerGateBindings) {
        // Electron reads the first gate bank at mixer init. This Rust graph
        // uses the same authored seed directly in the immutable startup.
        const gateInit = (text) =>
          text.replace(
            /^(kMixGateState_(\d+) init )i\(gk_blue_mixgate_\2_0\)$/gm,
            (_match, start, index) => start + mixerGateBindings.gates[Number(index)].initial,
          );
        summary.startup = gateInit(summary.startup);
        // Electron includes more mixer declarations in its structural
        // signature. Rust validates them against the CSD and binding tuple.
        summary.startupDependencySignature = gateInit(summary.startupDependencySignature).replace(
          /^ga_blue[^\n]+\n(?:ga_blue[^\n]+\n)*\n<MixerGateBindings>[^\n]+<\/MixerGateBindings>\n\n(?:gk_blue_(?:score_pan|pan_mode)[^\n]+\n)*\n?/m,
          '',
        );
      }
    }
    return { summary, keys: prepared.events.map(({ key }) => key) };
  };
  const initial = prepare();
  const states = [initial.summary];
  for (const start of moves) {
    p.getScore()[0][0][0].getNotes()[1].setStart(start);
    const state = prepare();
    assert.equal(state.keys.length, initial.keys.length);
    assert.deepEqual(new Set(state.keys), new Set(initial.keys));
    assert.equal(state.summary.events[state.keys.indexOf(initial.keys[1])].startBeat, start);
    states.push(state.summary);
  }
  return states;
}

export function playbackCases({ add, canonical, sparse, replace, rejectSubset }) {
  const scheduled = readFileSync(
    new URL('../fixtures/scheduled-piano-roll.blue', import.meta.url),
    'utf8',
  );
  add(
    'qualified scheduled piano roll',
    scheduled.replace(
      '</blueData>',
      '<renderStartTime>0</renderStartTime><renderEndTime>18</renderEndTime></blueData>',
    ),
    { scheduledScoreMoves: [11, 17, 9, 11] },
  );
  add(
    'qualified scheduled piano roll fixed authored tempo',
    scheduled.replace(
      '<arrangement>',
      '<globalOrcSco><globalSco>t 0 240</globalSco></globalOrcSco><arrangement>',
    ),
    { scheduledScoreMoves: [11] },
  );
  add(
    'scheduled score defers compact tempo to ordinary playback',
    scheduled.replace(
      '<arrangement>',
      '<globalOrcSco><globalSco>t0 132</globalSco></globalOrcSco><arrangement>',
    ),
    { scheduledScoreFallback: true },
  );
  add(
    'qualified scheduled piano roll fractional duration',
    scheduled.replace('<duration>0.5</duration>', '<duration>0.3333333333333333</duration>'),
    { scheduledScoreMoves: [11] },
  );
  const bound = readFileSync(
    new URL('../fixtures/scheduled-parameter-mixer.blue', import.meta.url),
    'utf8',
  );
  add('qualified scheduled piano roll with parameter and mixer bindings', bound, {
    scheduledScoreMoves: [11, 17],
  });
  add(
    'qualified scheduled piano roll with muted mixer source',
    bound.replace('<name>1</name>', '<name>1</name><muted>true</muted>'),
    { scheduledScoreMoves: [11] },
  );
  add(
    'scheduled score defers a seed below the Csound initializer precision',
    bound
      .replace('0.5</value>', '0.00000000001</value>')
      .replace('value="0.5"', 'value="0.00000000001"'),
    { scheduledScoreFallback: true },
  );
  add(
    'scheduled score defers a mixer render tail',
    bound.replace('<extraRenderTime>0', '<extraRenderTime>1'),
    { scheduledScoreFallback: true },
  );
  add(
    'scheduled score defers enabled mixer inserts',
    readFileSync(new URL('../fixtures/mixer-insert-study.blue', import.meta.url), 'utf8'),
    { scheduledScoreFallback: true },
  );
  add(
    'scheduled score defers reusable automation binding',
    readFileSync(new URL('../fixtures/automation-gain.blue', import.meta.url), 'utf8').replace(
      'automationEnabled="false"',
      'automationEnabled="true"',
    ),
    { scheduledScoreFallback: true },
  );
  const tempo = replace(
    canonical,
    '<tempoMap>\n        <enabled>false',
    '<tempoMap>\n        <enabled>true',
  );
  const globalScore = (s) => replace(tempo, /(<globalOrcSco>[\s\S]*?<globalSco>)/, '$1' + s);
  add('playback authored tempo precedence', globalScore('t 0 92 4 123 4 100'));
  add('playback compact tempo retains competing map', globalScore('t0 132'));
  add(
    'playback compact authored tempo',
    replace(canonical, /(<globalOrcSco>[\s\S]*?<globalSco>)/, '$1t0 132'),
  );
  add('playback invalid tempo retains map', globalScore('t 0 92 4 -1'));
  add('playback combined score retains map', globalScore('t 0 120&#10;f 1 0 16 10 1'));
  add('live named target', sparse.replace('arrangementId="1"', 'arrangementId="Bell"'));
  const cell =
    '<liveObject uniqueId="live-A"><enabled>true</enabled><midiTrigger>54</midiTrigger>' +
    '<keyTrigger>67</keyTrigger><soundObject type="blue.soundObject.GenericScore"><score>i1 0 2 220</score></soundObject></liveObject>';
  const grid = replace(
    canonical,
    /<liveObjectBins[\s\S]*?<\/liveObjectBins>/,
    '<liveObjectBins columns="2" rows="2"><bin><null/>' +
      cell +
      '</bin><bin><liveObject uniqueId="live-B"/><null/></bin></liveObjectBins>',
  );
  add(
    'live grid and saved sets',
    replace(
      grid,
      '<liveObjectSetList/>',
      '<liveObjectSetList><liveObjectSet name="A &amp; B"><liveObjectRef>live-B</liveObjectRef>' +
        '<liveObjectRef>live-A</liveObjectRef></liveObjectSet><liveObjectSet/></liveObjectSetList>',
    ),
  );
  add('legacy live grid', replace(sparse, '<score>', '<liveData>' + cell + '</liveData><score>'));
  add('duplicate live identity', replace(grid, 'live-B', 'live-A'), { reject: true });
  add('invalid live trigger', replace(grid, '>54</midiTrigger>', '>128</midiTrigger>'), {
    reject: true,
  });
  const machine =
    '<soundObject type="Machine"><outputMode>SCORE</outputMode>' +
    '<instrument type="blue.orchestra.BlueSynthBuilder" enabled="false"><name>Hidden</name>' +
    '<instrumentText> preserved </instrumentText><graphicInterface editEnabled="false"/></instrument>' +
    '<scoreGeneration mode="CSOUND_SCORE" languageType="JAVASCRIPT"><code> retained </code>' +
    '<noteText>i1 0 1 555 0.1</noteText><commandLine/></scoreGeneration><comment>notes</comment></soundObject>';
  const withMachine = replace(sparse, '</soundLayer>', machine + '</soundLayer>');
  add('literal score Machine', withMachine);
  const second =
    '<instrumentAssignment arrangementId="4" isEnabled="true"><instrument type="blue.orchestra.GenericInstrument"><name>Second</name><instrumentText>outs 0, 0</instrumentText></instrument></instrumentAssignment>';
  const helper = second
    .replace('GenericInstrument', 'BlueSynthBuilder')
    .replace(
      '</instrumentText>',
      '</instrumentText><alwaysOnInstrumentText>; helper for &lt;INSTR_ID&gt;</alwaysOnInstrumentText>',
    );
  add('shared always-on helper', replace(canonical, '</arrangement>', helper + '</arrangement>'));
  const multiple = replace(
    canonical,
    '</arrangement>',
    second +
      second.replace('"4"', '"8"').replace('isEnabled="true"', 'isEnabled="false"') +
      '</arrangement>',
  );
  add(
    'shared multiple targets',
    replace(multiple, 'i1 0 2 440 0.2', 'i1 0 1 440 0.2&#10;i4 1 1 330 0.12'),
  );
  add(
    'shared full timeline with loop selection',
    multiple
      .replace('<loopRendering>false', '<loopRendering>true')
      .replace('<renderStartTime>0', '<renderStartTime>0.25')
      .replace('<renderEndTime>-1', '<renderEndTime>1.25'),
  );
  const sequenced = machine
    .replace('<outputMode>', '<timeBehavior>2</timeBehavior><outputMode>')
    .replace(
      '<graphicInterface editEnabled="false"/>',
      '<graphicInterface><gridSettings><width>24</width><height>12</height><gridStyle>LINE</gridStyle></gridSettings></graphicInterface>',
    )
    .replace('i1 0 1 555 0.1', 'i1 0 0.5 555 0.1&#10;i1 0.5 1 660 0.2');
  add('sequenced Machine', replace(sparse, '</soundLayer>', sequenced + '</soundLayer>'));
  add(
    'Live Machine and saved triggers',
    replace(
      grid,
      /<soundObject type="blue.soundObject.GenericScore"><score>i1 0 2 220<\/score><\/soundObject>/,
      sequenced,
    ),
  );
  const controlled = sequenced
    .replace(
      '</graphicInterface>',
      '<bsbObject type="blue.orchestra.blueSynthBuilder.BSBTextField" uniqueId="widget-1"><objectName>hz</objectName><value>432</value><textFieldWidth>100</textFieldWidth></bsbObject></graphicInterface>',
    )
    .replace('555', '&lt;hz&gt;');
  add(
    'widget-controlled score Machine',
    replace(sparse, '</soundLayer>', controlled + '</soundLayer>'),
  );
  add('Machine requires host', replace(withMachine, 'CSOUND_SCORE', 'SCRIPT'), {
    requiresHost: true,
  });
  const audio = replace(withMachine, '>SCORE<', '>AUDIO<').replace(' preserved ', 'outs 0, 0');
  add('Machine audio template', audio);
  add(
    'Machine audio clipped',
    replace(
      audio,
      '</blueData>',
      '<renderStartTime>0.25</renderStartTime><renderEndTime>1.75</renderEndTime></blueData>',
    ),
  );
  const both = replace(withMachine, '>SCORE<', '>BOTH<').replace(' preserved ', 'outs 0, 0');
  add('Machine combined template', both);
  add('Machine self target', replace(both, 'i1 0 1 555', 'i&lt;MACHINE_ID&gt; 0 1 555'));
  add(
    'Machine fractional self targets and turnoff',
    replace(
      both,
      'i1 0 1 555 0.1',
      'i&lt;MACHINE_ID&gt;.01 0 1 440&#10;i&lt;MACHINE_ID&gt;.02 + .&#10;i-&lt;MACHINE_ID&gt;.01 + 0.01',
    ),
  );
  rejectSubset(
    'Machine unsupported template',
    replace(withMachine, 'blue.orchestra.BlueSynthBuilder', 'blue.orchestra.GenericInstrument'),
  );
}
