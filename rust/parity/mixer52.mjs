import { readFileSync } from 'node:fs';
import assert from 'node:assert/strict';
import { compilePair } from './exercise.mjs';
import { playbackReference } from './playback4.mjs';
import { applyReferenceDefinition, opcodeListReference } from './project-opcodes.mjs';
import { referenceRequire } from './reference-build.mjs';

const {
  BSBGroup,
  BSBKnob,
  BSBTextField,
  Channel,
  Effect,
  METER_PROFILE_KEYS,
  Send,
  TrackLayerGroup,
  UDOStyle,
  computeMixerGateStateForMixer,
  isMeterProfileKey,
  projectLiveRoutingMixer,
  readProjectXml,
  sortSubChannelsForRendering,
  validateLiveRouting,
} = referenceRequire('index.js');

export const routingCaseName = 'mixer output and subchannel topology edits';

export const effectCopyCaseName = 'project effect creation and independent copies';

export const sendCaseName = 'mixer send amount, transfer and cross-strip placement';

const sendEditTypes = new Set([
  'addSend',
  'setSendDestination',
  'setSendAmount',
  'moveSend',
  'moveEntryTo',
  'duplicateSend',
  'pasteSend',
  'pasteChainEntries',
]);

function addTwoTapCase(add) {
  const taps = readProjectXml(
    readFileSync(new URL('../fixtures/live-two-tap.blue', import.meta.url), 'utf8'),
    { kind: 'project', label: 'two-tap' },
  );
  assert.ok(taps.ok, JSON.stringify(taps.diagnostics));
  const mixer = taps.value.getMixer();
  for (const [index, { channel }] of channelsOf(mixer).entries()) {
    setChannelParameterIds(channel, `strip-${index}`);
    channel.getSends().forEach((send, slot) => {
      send.getLevelParameter().setUniqueId(`send-${index}-${slot}`);
    });
  }
  const graph = projectLiveRoutingMixer(mixer);
  assert.deepEqual(validateLiveRouting(graph), []);
  const sends = graph.flatMap((strip) => strip.sends);
  assert.equal(new Set(sends.map((send) => send.id)).size, 3);
  assert.deepEqual(
    sends.map(({ tap, destination, amount, enabled }) => [tap, destination, amount, enabled]),
    [
      ['pre', 'Room', 0.5, true],
      ['post', 'Room', 0.25, true],
      ['post', 'Master', 0.125, false],
    ],
  );
  add('two-tap source and disabled return Send', taps.value.saveToString());
  const second = new Send();
  second.setSendChannel('Delay');
  second.setLevel(0.375);
  second.setEnabled(true);
  second.getLevelParameter().setUniqueId('second-pre');
  mixer.getChannels()[0].getPreEffects().push(second);
  const paired = projectLiveRoutingMixer(mixer);
  assert.deepEqual(validateLiveRouting(paired), []);
  assert.deepEqual(
    paired.flatMap((strip) => strip.sends).map((send) => [send.tap, send.destination]),
    [
      ['pre', 'Room'],
      ['pre', 'Delay'],
      ['post', 'Room'],
      ['post', 'Master'],
    ],
  );
  add('paired Pre Sends and parallel Post Send', taps.value.saveToString());
}

export function mixerCases({ add }) {
  addTwoTapCase(add);
  const filtered = readProjectXml(
    readFileSync(new URL('../fixtures/live-private-filter.blue', import.meta.url), 'utf8'),
    { kind: 'project', label: 'private filter' },
  );
  assert.ok(filtered.ok, JSON.stringify(filtered.diagnostics));
  for (const [index, { channel }] of channelsOf(filtered.value.getMixer()).entries())
    setChannelParameterIds(channel, 'filter-strip-' + index);
  add('private filter on Master Post', filtered.value.saveToString(), {
    csdIncludes: [
      'opcode BlueLibraryFixtureFilter,a,ak',
      'aWet butterlp aInput, kCutoff',
      'aout1 BlueLibraryFixtureFilter ain1, 800',
      'aout2 = ain2',
    ],
  });
  const filter = filtered.value.getMixer().getMaster().getPostEffects()[0];
  const scale = '$BlueLibraryFixtureFilter';
  filtered.value.getGlobalOrcSco().setGlobalOrc('#define BlueLibraryFixtureFilter #0.5#');
  filter
    .getOpcodeList()
    .getOpcode(0)
    .setCode('aInput, kCutoff xin\naWet butterlp aInput, kCutoff\nxout aWet * ' + scale);
  filter.setCode('aout1 BlueLibraryFixtureFilter ain1, 1500\naout2 = ain2 * ' + scale);
  add('private filter and same-named project macro', filtered.value.saveToString(), {
    csdIncludes: [
      '#define BlueLibraryFixtureFilter #0.5#',
      'opcode BlueLibraryFixtureFilter,a,ak',
      'xout aWet * $BlueLibraryFixtureFilter',
      'aout1 BlueLibraryFixtureFilter ain1, 1500',
      'aout2 = ain2 * $BlueLibraryFixtureFilter',
    ],
  });
  filtered.value.getGlobalOrcSco().setGlobalOrc('');
  const master = filtered.value.getMixer().getMaster();
  master.getPostEffects().pop();
  const direct = new Effect();
  direct.setName('Two filter memories');
  direct.setCode('aout1 butterlp ain1, 800\naout2 butterlp ain2, 250');
  master.getPreEffects().push(direct);
  add('stereo low-pass on Master Pre', filtered.value.saveToString(), {
    csdIncludes: ['    aout1 butterlp ain1, 800', '    aout2 butterlp ain2, 250'],
  });
  for (const [control, fixture] of [
    ['knob', new URL('../fixtures/live-selector.blue', import.meta.url)],
    ['slider', new URL('../fixtures/live-selector-slider.blue', import.meta.url)],
  ]) {
    const selectorStudy = readFileSync(fixture, 'utf8');
    for (const label of ['old.wav', 'new.wav']) {
      const selected = readProjectXml(selectorStudy.replace('old.wav', label), {
        kind: 'project',
        label: 'selector',
      });
      assert.ok(selected.ok, JSON.stringify(selected.diagnostics));
      for (const [index, { channel }] of channelsOf(selected.value.getMixer()).entries())
        setChannelParameterIds(channel, 'selector-strip-' + index);
      add('literal effect selector ' + label + ' ' + control, selected.value.saveToString(), {
        selectorLiteral: label,
        csdIncludes: ['kDiff strcmpk "' + label + '", "new.wav"'],
      });
    }
  }
  const sampleStudy = readFileSync(
    new URL('../fixtures/live-mixer-sample.blue', import.meta.url),
    'utf8',
  );
  for (const filename of ['present.wav', 'missing sample.wav']) {
    const sample = readProjectXml(sampleStudy.replace('present.wav', filename), {
      kind: 'project',
      label: 'mixer sample request',
    });
    assert.ok(sample.ok, JSON.stringify(sample.diagnostics));
    for (const [index, { channel }] of channelsOf(sample.value.getMixer()).entries())
      setChannelParameterIds(channel, 'sample-strip-' + index);
    // The current TS exporter writes an unquoted operand. Pin that fact,
    // but never execute it. The Rust model retains the XML and refuses to
    // generate a file reader until a host has supplied private media.
    const xml = sample.value.saveToString();
    for (const output of [sample.value.toCSD(), sample.value.toDiskCSD()])
      assert.deepEqual(
        output.split('\n').filter((line) => line.startsWith('aSample diskin2 ')),
        ['aSample diskin2 ' + filename + ', 1, 0, 1'],
      );
    assert.equal(sample.value.saveToString(), xml);
    add('mixer sample request ' + filename, xml, { requiresHost: true });
  }
  const delayed = readProjectXml(
    readFileSync(new URL('../fixtures/live-delay.blue', import.meta.url), 'utf8'),
    { kind: 'project', label: 'live delay' },
  );
  assert.ok(delayed.ok, JSON.stringify(delayed.diagnostics));
  for (const [index, { channel }] of channelsOf(delayed.value.getMixer()).entries())
    setChannelParameterIds(channel, 'delay-strip-' + index);
  const post = delayed.value.getMixer().getMaster().getPostEffects();
  assert.equal(post.length, 3);
  assert.notEqual(post[0], post[2]);
  assert.equal(post[0].getCode(), post[2].getCode());
  add('ringing delay startup order', delayed.value.saveToString());
  post.splice(1, 0, ...post.splice(0, 1));
  add('ringing delay saved move', delayed.value.saveToString());
  const gain = readProjectXml(
    readFileSync(new URL('../fixtures/automation-gain.blue', import.meta.url), 'utf8'),
    { kind: 'project', label: 'automation' },
  );
  assert.ok(gain.ok, JSON.stringify(gain.diagnostics));
  for (const [index, { channel }] of channelsOf(gain.value.getMixer()).entries())
    setChannelParameterIds(channel, 'study-' + index);
  gain.value.getMixer().getMaster().getLevelParameter().setUniqueId('study-gain');
  add('score automation gain history', gain.value.saveToString(), { automation: true });
  add('score joint automation range and placement history', gain.value.saveToString(), {
    automation: true,
    automationJoint: true,
  });
  gain.value.getMixer().getMaster().getLevelParameter().setResolutionText('0.25');
  add('score automation point and range history', gain.value.saveToString(), {
    automation: true,
    automationPointSteps: [
      { type: 'insertPoint', index: 1, time: 1, value: 0.19 },
      { type: 'movePoint', index: 1, time: 1.5, value: 0.44 },
      { type: 'deletePoint', index: 1 },
      { type: 'scaleRange', start: 0, end: 6, anchor: 0, factor: 0.5 },
      { type: 'moveRange', start: 0, end: 3, delta: 1 },
      { type: 'shiftRangeValues', start: 1.5, end: 2.5, delta: 0.19 },
      { type: 'moveRange', start: 0, end: 3, delta: 0 },
    ],
  });
  const study = readFileSync(
    new URL('../fixtures/mixer-insert-study.blue', import.meta.url),
    'utf8',
  );
  const sourcePre = [
    '<effectsChain bin="pre">',
    '<effect><name>Pass</name><enabled>true</enabled><numIns>2</numIns><numOuts>2</numOuts>',
    '<code>aout1 = ain1\naout2 = ain2</code></effect>',
    '<send><sendChannel>Bus</sendChannel><level>0.125</level><enabled>true</enabled>',
    '<parameter name="Send Amount" uniqueId="source-send-bus" min="0" max="1" value="0.125" bdresolution="-1"/>',
    '</send></effectsChain>',
  ].join('');
  const xml = study.replace(
    '<effectsChain bin="pre"/><effectsChain bin="post"/>',
    sourcePre + '<effectsChain bin="post"/>',
  );
  assert.notEqual(xml, study);
  const input = readProjectXml(xml, { kind: 'project', label: 'mixer study' });
  assert.ok(input.ok, JSON.stringify(input.diagnostics));
  // Fill the omitted channel IDs once so every oracle uses the same authored parameters.
  for (const [index, { channel }] of channelsOf(input.value.getMixer()).entries()) {
    setChannelParameterIds(channel, `mixer-channel-${index}`);
  }
  const move = (target, tap, index) => ({ type: 'moveEntry', target, tap, index });
  const bypass = (target, enabled) => ({ type: 'setEntryEnabled', target, enabled });
  const remove = (target) => ({ type: 'removeEntry', target });
  const canonical = input.value.saveToString();
  // Repeat the same order changes through the public native and WASM
  // operations in a project with a Pre effect and a Send already present.
  const serial = readProjectXml(canonical, { kind: 'project', label: 'delay history' });
  assert.ok(serial.ok);
  const effects = serial.value.getMixer().getMaster().getPostEffects();
  effects.push(post[1].deepCopy(), post[2].deepCopy());
  add('ringing delay order history', serial.value.saveToString(), {
    mixerSteps: [
      { op: move('second', 'post', 2), changed: true },
      { op: move('second', 'post', 2), changed: false },
      { op: move('second', 'post', 3), changed: true },
      { op: move('second', 'post', 0), changed: true },
    ],
  });
  addEffectOpcodeCase(add, canonical);
  addEffectCopyCase(add, canonical);
  addRoutingCase(add, canonical);
  addSendCase(add, canonical);
  const legacyMeters = canonical
    .replace('<enableMeters>false</enableMeters>', '')
    .replace('<meterProfile>peak-rms-linear-plus-6</meterProfile>', '');
  assert.notEqual(legacyMeters, canonical);
  add('mixer meter preferences with legacy absence and independent saved profile', legacyMeters, {
    mixerSteps: [
      { op: { type: 'setMetersEnabled', enabled: false }, changed: false },
      { op: { type: 'setMetersEnabled', enabled: true }, changed: true },
      ...[
        ...METER_PROFILE_KEYS.filter((key) => key !== 'peak-rms-linear-plus-6'),
        'peak-rms-linear-plus-6',
      ].map((profile) => ({
        op: { type: 'setMeterProfile', profile },
        changed: true,
      })),
      {
        op: { type: 'setMeterProfile', profile: 'unknown' },
        changed: false,
        rejected: true,
      },
      { op: { type: 'setMetersEnabled', enabled: false }, changed: true },
      { op: { type: 'setMeterProfile', profile: 'k14-rms-peak' }, changed: true },
      { op: { type: 'setMeterProfile', profile: 'k14-rms-peak' }, changed: false },
    ],
  });
  add(
    'mixer XML trims line-wrapped meter profile tokens',
    canonical.replace(
      '<meterProfile>peak-rms-linear-plus-6</meterProfile>',
      '<meterProfile>\n \uFEFFk14-rms-peak\t </meterProfile>',
    ),
    {
      mixerSteps: [
        { op: { type: 'setMeterProfile', profile: 'k14-rms-peak' }, changed: false },
        {
          op: { type: 'setMeterProfile', profile: ' k14-rms-peak ' },
          changed: false,
          rejected: true,
        },
        { op: { type: 'setMetersEnabled', enabled: true }, changed: true },
      ],
    },
  );
  add('mixer entry edits across both taps', canonical, {
    mixerSteps: [
      { op: { type: 'setEnabled', enabled: false }, changed: true },
      { op: { type: 'setEnabled', enabled: false }, changed: false },
      { op: { type: 'setEnabled', enabled: true }, changed: true },
      { op: bypass('first', false), changed: true },
      { op: move('first', 'post', 1), changed: true },
      { op: move('first', 'post', 1), changed: false },
      { op: move('first', 'post', 2), changed: false },
      { op: move('first', 'post', 3), changed: false, rejected: true },
      { op: bypass('first', true), changed: true },
      { op: move('first', 'post', 0), changed: true },
      { op: remove('second'), changed: true },
      { op: remove('second'), changed: false, rejected: true },
      { op: move('send', 'post', 0), changed: true },
      { op: bypass('send', false), changed: true },
    ],
  });

  const effect = (...edits) => ({ type: 'editEffect', target: 'first', edits });
  const value = {
    type: 'widget',
    edit: { type: 'setValue', widget: 'pre-knob', value: 0.5 },
  };
  const definition = {
    type: 'definition',
    name: 'Trimmed Gain',
    inputs: 2,
    outputs: 2,
    modern: true,
    code: '; Revised trim\naout1 = ain1 * <gain> * 0.5\naout2 = ain2 * <gain> * 0.5',
    comments: '  Gain & trim\n\tBoth channels  ',
  };
  add('project effect edits across same-name mixer inserts', canonical, {
    mixerSteps: [
      { op: effect(value), changed: true },
      { op: move('first', 'post', 1), changed: true },
      { op: effect(definition), changed: true },
      { op: effect(value, definition), changed: false },
    ],
  });
  add('project effect resolves local UDO names supplied by text widgets', canonical, {
    mixerSteps: [
      {
        op: {
          type: 'editEffect',
          target: 'second',
          edits: [
            {
              type: 'widget',
              edit: { type: 'addWidget', kind: 'textField', widget: 'x', x: 0, y: 0 },
            },
            { type: 'widget', edit: { type: 'setText', widget: 'x', value: 'PostScale' } },
            {
              type: 'definition',
              name: 'Gain',
              inputs: 2,
              outputs: 2,
              modern: false,
              // PostScale and PreScale have identical bodies, so the generated
              // effect must call the retained PreScale definition.
              code: 'kGain <bsbObj1> 1, <gain>\naout1 = ain1 * kGain\naout2 = ain2 * kGain',
              comments: 'Master Post gain. Same display name, independent instance.',
            },
          ],
        },
        changed: true,
      },
    ],
  });

  const gates = (target, flags) => ({
    op: { type: 'setChannelGates', target: 'channel:' + target, ...flags },
    changed: true,
  });
  const linkedXml = xml
    .replace('<score>', '<score trackLayerMuteSoloMode="audio">')
    .replace(
      '<channelList list="channels">',
      `<channelListGroups>
        <channelList listName="Tracks" association="grp-1">
          <channel association="trk-1"><name></name><outChannel>Master</outChannel><level>0</level><muted>false</muted><solo>false</solo>
            <effectsChain bin="pre"/><effectsChain bin="post"/>
          </channel>
        </channelList>
      </channelListGroups><channelList list="channels">`,
    )
    .replace(
      '  </score>',
      `  <trackLayerGroup name="Tracks" uniqueId="grp-1"><tracks>
        <track name="Track One" uniqueId="trk-1" muted="true"/>
      </tracks></trackLayerGroup>
      </score>`,
    );
  const linkedInput = readProjectXml(linkedXml, { kind: 'project', label: 'mixer linked study' });
  assert.ok(linkedInput.ok, JSON.stringify(linkedInput.diagnostics));
  for (const [index, { channel }] of channelsOf(linkedInput.value.getMixer()).entries()) {
    setChannelParameterIds(channel, `linked-channel-${index}`);
  }
  const linkedCanonical = linkedInput.value.saveToString();
  add('linked tracks and wet-only muted-solo gates', linkedCanonical, {
    mixerSteps: [
      gates('bus', { solo: true }),
      gates('bus', { muted: true }),
      gates('source', { muted: true }),
      gates('source', { muted: false }),
      { op: bypass('send', false), changed: true },
      { op: bypass('send', true), changed: true },
      gates('track', { solo: true }),
      gates('track', { muted: true }),
      gates('bus', { muted: false }),
      gates('master', { muted: true }),
      { ...gates('master', { muted: false, solo: false }), changed: false, rejected: true },
      { op: { type: 'setEnabled', enabled: false }, changed: true },
      { ...gates('track', { muted: false }), changed: false, rejected: true },
      { op: { type: 'setEnabled', enabled: true }, changed: true },
      gates('track', { muted: false }),
      { op: { type: 'renameGroup', association: 'grp-1', name: 'Renamed Tracks' }, changed: true },
      { op: { type: 'setExtraRenderTime', beats: 0.75 }, changed: true },
      { op: { type: 'setExtraRenderTime', beats: -1 }, changed: false, rejected: true },
    ],
  });
  const mixer = linkedInput.value.getMixer();
  const automatedTrack = mixer
    .getAllSourceChannels()
    .find((channel) => channel.getAssociation() === 'trk-1');
  assert.ok(automatedTrack);
  const automatedLevel = automatedTrack.getLevelParameter();
  automatedLevel.setAutomationEnabled(true);
  automatedLevel.addPoint(0, -9);
  automatedLevel.addPoint(0.5, -18);
  const level = (target, level, changed = true, rejected = false) => ({
    op: { type: 'setChannelLevel', target: 'channel:' + target, level },
    changed,
    rejected,
  });
  add(
    'manual and automated mixer levels across bypass and reload',
    linkedInput.value.saveToString(),
    {
      mixerSteps: [
        level('source', -12),
        level('source', -12, false),
        level('bus', -96),
        level('master', 12),
        level('master', 12.01, false, true),
        level('bus', -96.01, false, true),
        level('track', -6, false, true),
        { op: { type: 'setEnabled', enabled: false }, changed: true },
        level('source', -7.125),
        level('track', 0, false, true),
        { op: { type: 'setEnabled', enabled: true }, changed: true },
        level('bus', -4.375),
      ],
    },
  );
  const automatedWidth = automatedTrack.getPanWidthParameter();
  automatedWidth.setAutomationEnabled(true);
  automatedWidth.addPoint(0, 0.8);
  automatedWidth.addPoint(0.5, 0.4);
  const panValue = (target, control, value, changed = true, rejected = false) => ({
    op: { type: 'setPanValue', target: 'channel:' + target, control, value },
    changed,
    rejected,
  });
  const panMode = (target, mode) => ({
    op: { type: 'setPanMode', target: 'channel:' + target, mode },
    changed: true,
  });
  add('mixer panning settings, modes and stored controls', linkedInput.value.saveToString(), {
    mixerSteps: [
      { op: { type: 'setPanningEnabled', enabled: true }, changed: true },
      ...[0, -3, -4.5, -6].map((db) => ({ op: { type: 'setPanLaw', db }, changed: true })),
      { op: { type: 'setPanLaw', db: -1 }, changed: false, rejected: true },
      { op: { type: 'setPanBoost', enabled: true }, changed: true },
      panMode('source', 'stereoPan'),
      panValue('source', 'position', 0.25),
      panValue('source', 'width', 0.625),
      panValue('source', 'width', 0.625, false),
      panMode('source', 'dualPan'),
      panValue('source', 'left', 0.9),
      panValue('source', 'right', 0.1),
      panValue('bus', 'position', -0.01, false, true),
      panValue('master', 'right', 1.01, false, true),
      panMode('track', 'stereoPan'),
      panValue('track', 'width', 0.2, false, true),
      { op: { type: 'setPanningEnabled', enabled: false }, changed: true },
      panValue('track', 'width', 0.2, false, true),
      panMode('source', 'balance'),
      panMode('source', 'stereoPan'),
      { op: { type: 'setPanningEnabled', enabled: true }, changed: true },
    ],
  });
  add('muted solo four-gate wet-only return', canonical, {
    mixerSteps: [
      { op: { type: 'setChannelGates', target: 'channel:bus', solo: true }, changed: true },
      { op: { type: 'setChannelGates', target: 'channel:bus', muted: true }, changed: true },
    ],
  });
  for (const destination of ['Aux 1', 'Aux_1']) {
    const renamedBus = canonical
      .replace('<name>Bus</name>', '<name>Aux 1</name>')
      .replace('<sendChannel>Bus</sendChannel>', '<sendChannel>Aux 1</sendChannel>')
      .replace('<outChannel>Master</outChannel>', `<outChannel>${destination}</outChannel>`);
    assert.notEqual(renamedBus, canonical);
    add('solo policy with named output ' + destination, renamedBus, {
      mixerSteps: [{ op: bypass('send', false), changed: true }, gates('bus', { solo: true })],
    });
    if (destination === 'Aux_1') {
      const sourceCase = readProjectXml(renamedBus, { kind: 'project', label: 'source route' });
      assert.ok(sourceCase.ok, JSON.stringify(sourceCase.diagnostics));
      const namedSource = new Channel();
      namedSource.setName('Aux_1');
      namedSource.setSolo(true);
      setChannelParameterIds(namedSource, 'alias-source');
      sourceCase.value.getMixer().getChannels().unshift(namedSource);
      add(
        'solo policy resolves source names before Csound aliasing',
        sourceCase.value.saveToString(),
        {
          mixerSteps: [{ op: bypass('send', false), changed: true }],
        },
      );
    }
  }
  input.value.getMixer().getMaster().setOutChannel('Bus');
  add('solo policy includes the authored Master output', input.value.saveToString(), {
    mixerSteps: [
      { op: bypass('send', false), changed: true },
      gates('bus', { solo: true, muted: true }),
    ],
  });
}

function channelParameters(channel) {
  return [
    channel.getLevelParameter(),
    channel.getPanParameter(),
    channel.getPanWidthParameter(),
    channel.getDualPanLeftParameter(),
    channel.getDualPanRightParameter(),
  ];
}

function setChannelParameterIds(channel, prefix) {
  channelParameters(channel).forEach((parameter, slot) =>
    parameter.setUniqueId(`${prefix}-${slot}`),
  );
}

function addEffectCopyCase(add, canonical) {
  const input = readProjectXml(canonical, { kind: 'project', label: effectCopyCaseName });
  assert.ok(input.ok, JSON.stringify(input.diagnostics));
  const master = input.value.getMixer().getMaster();
  const original = master.getPreEffects()[0];
  const sibling = master.getPostEffects()[0];
  const root = original.getGraphicInterface().getRootGroup();
  root.id = 'pre-root';
  const nested = new BSBGroup();
  nested.id = 'pre-inner';
  for (const child of root.getChildren()) nested.addChild(child);
  root.clearChildren();
  root.addChild(nested);
  const processing = 'kGain PreScale 1, <gain>\naout1 = ain1 * kGain\naout2 = ain2 * kGain';
  original.setCode(processing);
  sibling.setCode('; Independent opcode definition\n' + processing);
  const competing = sibling.getOpcodeList().getOpcode(0);
  competing.setName('PreScale');
  competing.setCode('kValue, kGain xin\nxout kValue * kGain * 0.5');

  const definition = (code, name = 'Gain') => ({
    type: 'definition',
    name,
    inputs: 2,
    outputs: 2,
    modern: false,
    code,
    comments: 'Transfer study\n  Preserve significant whitespace. ',
  });
  const addEmpty = {
    type: 'addEffect',
    channel: 'channel:bus',
    tap: 'pre',
    edits: [{ ...definition('aout1 = ain1\naout2 = ain2', 'New Effect'), modern: true }],
  };
  const paste = {
    type: 'pasteEffect',
    channel: 'channel:source',
    tap: 'post',
    effect: 'first',
  };
  const alter = (target, scale) => ({
    type: 'editEffect',
    target,
    edits: [definition(processing.replaceAll('* kGain', '* kGain * ' + scale))],
  });
  add(effectCopyCaseName, input.value.saveToString(), {
    mixerSteps: [
      {
        op: { ...addEmpty, edits: [{ ...addEmpty.edits[0], outputs: 257 }] },
        changed: false,
        rejected: true,
      },
      { op: addEmpty, changed: true, bind: 'created' },
      { op: { type: 'duplicateEffect', target: 'send' }, changed: false, rejected: true },
      { op: { type: 'duplicateEffect', target: 'first' }, changed: true, bind: 'duplicate' },
      { op: paste, changed: true, bind: 'pasted' },
      { op: alter('first', 0.75), changed: true },
      { op: { ...paste, after: 'second' }, changed: false, rejected: true },
      { op: { ...paste, after: 'pasted' }, changed: true, bind: 'pasted-again' },
      { op: alter('duplicate', 0.5), changed: true },
      { op: alter('pasted', 0.25), changed: true },
      { op: alter('pasted-again', 0.75), changed: true },
      {
        op: { ...paste, type: 'pasteEffectBefore', before: 'second' },
        changed: false,
        rejected: true,
      },
      {
        op: { ...paste, type: 'pasteEffectBefore', before: 'pasted' },
        changed: true,
        bind: 'prepended',
      },
      { op: alter('prepended', 0.5), changed: true },
    ],
  });
}

function addRoutingCase(add, canonical) {
  const input = readProjectXml(canonical, { kind: 'project', label: routingCaseName });
  assert.ok(input.ok, JSON.stringify(input.diagnostics));
  const mixer = input.value.getMixer();
  const source = mixer.getChannels()[0];
  const bus = mixer.getSubChannels()[0];
  bus.setLevel(-9);
  const monitor = new Channel();
  monitor.setName('Monitor');
  setChannelParameterIds(monitor, 'routing-monitor');
  mixer.getSubChannels().push(monitor);
  const addSend = (channel, tap, id, amount, enabled) => {
    const send = new Send();
    send.setSendChannel('Bus');
    send.setLevel(amount);
    send.setEnabled(enabled);
    send.getLevelParameter().setUniqueId(id);
    const chain = tap === 'pre' ? channel.getPreEffects() : channel.getPostEffects();
    chain.push(send);
  };
  addSend(source, 'post', 'routing-post', 0.125, true);
  addSend(monitor, 'post', 'routing-dormant', 0, false);
  const output = (target, destination, changed = true, rejected = false) => ({
    op: { type: 'setOutput', target, destination },
    changed,
    rejected,
  });
  add(routingCaseName, input.value.saveToString(), {
    mixerSteps: [
      { op: { type: 'addSubchannel' }, changed: true, bind: 'channel:added' },
      output('channel:bus', 'channel:monitor', false, true),
      output('channel:added', 'channel:bus'),
      output('channel:added', 'channel:bus', false),
      output('channel:source', 'channel:added'),
      // JS whitespace folds BOM but preserves NEL in bus aliases.
      {
        op: { type: 'renameSubchannel', target: 'channel:bus', name: 'Wide\ufeffBus' },
        changed: true,
      },
      {
        op: { type: 'renameSubchannel', target: 'channel:bus', name: 'Wide\u0085Bus' },
        changed: true,
      },
      { op: { type: 'removeSubchannel', target: 'channel:bus' }, changed: true },
      { op: { type: 'addSubchannel' }, changed: true, bind: 'channel:replacement' },
      {
        op: { type: 'renameSubchannel', target: 'channel:replacement', name: 'Wide Bus' },
        changed: true,
      },
    ],
  });
}

function addSendCase(add, canonical) {
  const input = readProjectXml(canonical, { kind: 'project', label: sendCaseName });
  assert.ok(input.ok, JSON.stringify(input.diagnostics));
  const mixer = input.value.getMixer();
  const source = mixer.getChannels()[0];
  const bus = mixer.getSubChannels()[0];
  const pass = source.getPreEffects()[0];
  const original = source.getPreEffects()[1];
  assert.ok(original instanceof Send);
  const parameter = original.getLevelParameter();
  parameter.setLabel(' Wet & dry ');
  original.setLevel(0.27);
  original.setEnabled(false);
  parameter.setFixedValue(0.51);
  parameter.setAutomationEnabled(true);
  parameter.addPoint(0, 0.83);
  parameter.addPoint(0.5, 0.43);
  source.setLevel(-24);
  source.getPostEffects().push(pass.deepCopy());
  bus.setSolo(true);
  const monitor = new Channel();
  monitor.setName('Monitor');
  monitor.getPostEffects().push(pass.deepCopy());
  setChannelParameterIds(monitor, 'send-monitor');
  mixer.getSubChannels().push(monitor);

  const entries = [
    { type: 'effect', effect: 'pass' },
    { type: 'send', send: 'send' },
    { type: 'effect', effect: 'pass' },
    { type: 'send', send: 'send' },
  ];
  const group = { type: 'pasteChainEntries', channel: 'channel:source', tap: 'pre', entries };
  add('ordered mixed Mixer paste between existing entries', input.value.saveToString(), {
    mixerSteps: [
      { op: { ...group, channel: 'channel:bus' }, changed: false, rejected: true },
      { op: { type: 'setEntryEnabled', target: 'send', enabled: true }, changed: true },
      { op: { ...group, after: 'pass' }, changed: true },
    ],
  });

  const place = (target, channel, tap, index, changed = true, rejected = false) => ({
    op: { type: 'moveEntryTo', target, channel, tap, index },
    changed,
    rejected,
  });
  add('mixer positions effects and automated Sends across strips', input.value.saveToString(), {
    mixerSteps: [
      place('first', 'channel:source', 'pre', 1),
      place('first', 'channel:source', 'pre', 2, false),
      place('first', 'channel:source', 'pre', 3),
      place('second', 'channel:monitor', 'post', 0),
      place('send', 'channel:monitor', 'post', 1),
      place('send', 'channel:bus', 'pre', 0, false, true),
      place('send', 'channel:source', 'post', 0),
      place('first', 'channel:master', 'post', 0),
      place('second', 'channel:master', 'post', 1),
      {
        op: { type: 'setSendAmount', target: 'send', amount: 0.5 },
        changed: false,
        rejected: true,
      },
    ],
  });

  const insert = {
    type: 'addSend',
    channel: 'channel:source',
    tap: 'pre',
    destination: 'channel:bus',
  };
  const amount = (value, changed = true, rejected = false, target = 'manual') => ({
    op: { type: 'setSendAmount', target, amount: value },
    changed,
    rejected,
  });
  const move = (target, channel, tap, changed = true, rejected = false) => ({
    op: { type: 'moveSend', target, channel, tap },
    changed,
    rejected,
  });
  const destination = (target, destination) => ({
    op: { type: 'setSendDestination', target, destination },
    changed: true,
  });
  const paste = { type: 'pasteSend', channel: 'channel:source', tap: 'post', send: 'send' };
  add(sendCaseName, input.value.saveToString(), {
    mixerSteps: [
      { op: { ...insert, channel: 'channel:master' }, changed: false, rejected: true },
      { op: insert, changed: true, bind: 'manual' },
      amount(0.625),
      amount(0.625, false),
      amount(1.01, false, true),
      amount(0.625, false, true, 'send'),
      move('manual', 'channel:source', 'pre', false),
      move('manual', 'channel:source', 'post'),
      amount(0),
      amount(0.625),
      move('manual', 'channel:source', 'pre'),
      destination('manual', 'channel:monitor'),
      destination('manual', 'channel:bus'),
      { op: { type: 'duplicateSend', target: 'send' }, changed: true, bind: 'duplicate' },
      { op: paste, changed: true, bind: 'copied' },
      amount(0.4, true, false, 'copied'),
      {
        op: { type: 'renameSubchannel', target: 'channel:bus', name: 'Wet Return' },
        changed: true,
      },
      { op: { ...paste, after: 'copied' }, changed: true, bind: 'copied-after-rename' },
      { op: { type: 'setEntryEnabled', target: 'send', enabled: true }, changed: true },
      move('send', 'channel:monitor', 'post'),
      move('send', 'channel:bus', 'post', false, true),
    ],
  });
}

function editSend(mixer, op, channels, aliases, copied, bind, rejected) {
  const { entry, channel } = aliases[op.target] ?? {};
  const owner = channels[op.channel] ?? channel;
  const pre = channel?.getPreEffects();
  const oldChain = pre?.includes(entry) ? pre : channel?.getPostEffects();
  const chain = op.tap === 'pre' ? owner?.getPreEffects() : owner?.getPostEffects();
  const destination = channels[op.destination];

  // Validate a candidate against the same in-tree TypeScript graph policy used by Electron.
  function route(send, strip, target, replacing = false) {
    const proposal = projectLiveRoutingMixer(mixer).map((row) => {
      const id = send.getRuntimeIdentity();
      const sends = replacing ? row.sends.filter((value) => value.id !== id) : row.sends;
      return {
        ...row,
        sends:
          row.id === strip.getRuntimeIdentity()
            ? [
                ...sends,
                { id, destination: target, amount: send.getLevel(), enabled: send.isEnabled() },
              ]
            : sends,
      };
    });
    const issues = validateLiveRouting(proposal);
    if (rejected) assert.ok(issues.length, 'Expected invalid send proposal: ' + op.type);
    else assert.deepEqual(issues, []);
  }

  switch (op.type) {
    case 'addSend': {
      const send = new Send();
      send.setSendChannel(destination.getName());
      route(send, owner, send.getSendChannel());
      if (!rejected) {
        chain.push(send);
        aliases[bind] = { entry: send, channel: owner };
      }
      break;
    }
    case 'setSendAmount': {
      const parameter = entry.getLevelParameter();
      assert.equal(
        rejected,
        !Number.isFinite(op.amount) ||
          op.amount < 0 ||
          op.amount > 1 ||
          parameter.isAutomationEnabled(),
      );
      if (!rejected) {
        entry.setLevel(op.amount);
        assert.equal(parameter.getFixedValue(), op.amount);
      }
      break;
    }
    case 'setSendDestination':
      route(entry, owner, destination.getName(), true);
      if (!rejected) entry.setSendChannel(destination.getName());
      break;
    case 'moveEntryTo': {
      if (entry instanceof Send) route(entry, owner, entry.getSendChannel(), true);
      if (rejected) break;
      const index = oldChain.indexOf(entry);
      assert.ok(index >= 0 && op.index <= chain.length);
      oldChain.splice(index, 1);
      chain.splice(chain === oldChain && index < op.index ? op.index - 1 : op.index, 0, entry);
      aliases[op.target].channel = owner;
      break;
    }
    case 'moveSend':
      route(entry, owner, entry.getSendChannel(), true);
      if (!rejected && chain !== oldChain) {
        oldChain.splice(oldChain.indexOf(entry), 1);
        chain.push(entry);
        aliases[op.target].channel = owner;
      }
      break;
    case 'pasteChainEntries': {
      const copies = op.entries.map((member) => {
        if (member.type === 'effect')
          return Effect.loadFromXML(aliases[member.effect].entry.saveAsXML()).deepCopy();
        const original = Send.loadFromXML(aliases[member.send].entry.saveAsXML());
        const send = original.deepCopy();
        send.getLevelParameter().setAutomationEnabled(false);
        send.setLevel(original.getLevel());
        route(send, owner, send.getSendChannel());
        return send;
      });
      const slot = op.after ? chain.indexOf(aliases[op.after].entry) + 1 : chain.length;
      assert.ok(!op.after || slot > 0);
      if (!rejected) chain.splice(slot, 0, ...copies);
      break;
    }
    case 'duplicateSend':
    case 'pasteSend': {
      const paste = op.type === 'pasteSend';
      let original = entry;
      let targetName = entry?.getSendChannel();
      if (paste) {
        const source = aliases[op.send].entry;
        if (!copied.has(op.send)) {
          const targets = [...mixer.getSubChannels(), mixer.getMaster()];
          const name = source.getSendChannel() || Channel.MASTER;
          const target = targets.find((channel) => channel.getName() === name);
          assert.ok(target);
          copied.set(op.send, { xml: source.saveAsXML(), target });
        }
        const clipboard = copied.get(op.send);
        assert.ok(
          clipboard.target === mixer.getMaster() ||
            mixer.getSubChannels().includes(clipboard.target),
        );
        original = Send.loadFromXML(clipboard.xml);
        targetName = clipboard.target.getName();
      }
      const send = original.deepCopy();
      send.getLevelParameter().setAutomationEnabled(false);
      send.setLevel(original.getLevel());
      send.setSendChannel(targetName);
      route(send, owner, targetName);
      const list = paste ? chain : oldChain;
      const anchor = paste ? aliases[op.after]?.entry : entry;
      const slot = anchor ? list.indexOf(anchor) + 1 : list.length;
      assert.ok(!anchor || slot > 0);
      list.splice(slot, 0, send);
      aliases[bind] = { entry: send, channel: owner };
      break;
    }
    default:
      assert.fail('Unknown send operation ' + op.type);
  }
}

function editRouting(mixer, op, aliases, bind, rejected) {
  const target = aliases[op.target];
  switch (op.type) {
    case 'setOutput': {
      const destination = aliases[op.destination];
      assert.ok(target && destination);
      const graph = projectLiveRoutingMixer(mixer);
      const candidate = graph.map((strip) =>
        strip.id === target.getRuntimeIdentity()
          ? { ...strip, output: destination.getName() }
          : strip,
      );
      const issues = validateLiveRouting(candidate);
      if (rejected) assert.equal(issues[0]?.code, 'cycle');
      else {
        assert.deepEqual(issues, []);
        target.setOutChannel(destination.getName());
      }
      break;
    }
    case 'addSubchannel': {
      const returns = mixer.getSubChannels();
      const used = new Set(returns.map((channel) => channel.getName()));
      let index = used.size + 1;
      while (used.has(`SubChannel${index}`)) index++;
      const channel = new Channel();
      channel.setName(`SubChannel${index}`);
      returns.push(channel);
      aliases[bind] = channel;
      break;
    }
    case 'renameSubchannel':
    case 'removeSubchannel': {
      const returns = mixer.getSubChannels();
      const slot = returns.indexOf(target);
      assert.ok(slot >= 0);
      const previous = target.getName();
      const replacement = op.type === 'renameSubchannel' ? op.name : Channel.MASTER;
      if (op.type === 'renameSubchannel') target.setName(replacement);
      else returns.splice(slot, 1);
      for (const { channel } of channelsOf(mixer)) {
        if (channel.getOutChannel() === previous) channel.setOutChannel(replacement);
        for (const send of channel.getSends()) {
          if (send.getSendChannel() === previous) send.setSendChannel(replacement);
        }
      }
      break;
    }
    default:
      assert.fail('Unknown routing operation ' + op.type);
  }
  assert.deepEqual(validateLiveRouting(projectLiveRoutingMixer(mixer)), []);
}

function isRoutingEdit(op) {
  return ['setOutput', 'addSubchannel', 'renameSubchannel', 'removeSubchannel'].includes(op.type);
}

function channelsOf(mixer) {
  return [
    ...mixer.getAllSourceChannels().map((channel) => ({ kind: 'source', channel })),
    ...mixer.getSubChannels().map((channel) => ({ kind: 'submix', channel })),
    { kind: 'master', channel: mixer.getMaster() },
  ];
}

function describe(entries, sendAware) {
  return Array.from(entries, (entry) => {
    assert.ok(entry instanceof Effect || entry instanceof Send);
    return {
      kind: entry instanceof Effect ? 'effect' : 'send',
      name: entry instanceof Effect ? entry.getName() : entry.getSendChannel(),
      enabled: entry.isEnabled(),
      ...(sendAware &&
        entry instanceof Send && {
          send: {
            amount: entry.getLevel(),
            amountAutomated: entry.getLevelParameter().isAutomationEnabled(),
            parameterId: entry.getLevelParameter().getUniqueId(),
          },
        }),
    };
  });
}

function routeIndicators(indicator, kind) {
  const {
    soloAvailable = kind !== 'master',
    soloEffective = false,
    outputIncluded = false,
    outputExcludedBySolo = false,
    hasIncludedSend = false,
    hasAudibleRoute = false,
    reachesAudibleOutput = false,
  } = indicator ?? {};
  return {
    soloAvailable,
    soloEffective,
    outputIncluded,
    outputExcludedBySolo,
    hasIncludedSend,
    hasAudibleRoute,
    reachesAudibleOutput,
  };
}

function linkedTrackState(project) {
  const score = project.getScore();
  const track = Array.from(score)
    .filter((candidate) => candidate instanceof TrackLayerGroup)
    .flatMap((group) => Array.from(group))
    .find((track) => track.getUniqueId() === 'trk-1');
  if (!track) return [];
  const mixer = project.getMixer();
  const channel =
    mixer.isEnabled() && score.trackLayerMuteSoloMode === 'audio'
      ? mixer.getAllSourceChannels().find((channel) => channel.getAssociation() === 'trk-1')
      : undefined;
  return [
    {
      name: track.getName(),
      muted: (channel ?? track).isMuted(),
      solo: (channel ?? track).isSolo(),
      muteSoloAuthority: channel ? 'audio' : 'event',
    },
  ];
}

function addEffectOpcodeCase(add, canonical) {
  const edit = (target, edits, changed = true) => ({
    op: { type: 'editEffect', target, edits },
    changed,
  });
  const opcode = (edit, fields = {}) => ({ type: 'opcode', edit, ...fields });
  const definition = {
    type: 'definition',
    name: 'Gain',
    inputs: 2,
    outputs: 2,
    modern: false,
    code: 'kScaled PreScale <gain>, 1\naout1 = ain1 * kScaled\naout2 = ain2 * kScaled',
    comments: 'Use the local UDO for this instance.',
  };
  const code = 'kValue, kGain xin\nxout kValue * kGain * 0.5';
  add('mixer effect UDO batches and stable instance ownership', canonical, {
    mixerSteps: [
      {
        ...edit(
          'first',
          [definition, opcode({ kind: 'edit', id: 0, code }, { opcodeOwner: 'second' })],
          false,
        ),
        rejected: true,
      },
      edit('first', [
        definition,
        opcode({ kind: 'edit', id: 0, code }),
        opcode({ kind: 'duplicate', id: 0 }, { createdName: 'PreScaleCopy' }),
        opcode({ kind: 'edit', id: 'effect-opcode@2', comments: 'Only this copy' }),
        opcode({ kind: 'move', id: 'effect-opcode@2', to: 0 }),
      ]),
      {
        ...edit('first', [opcode({ kind: 'remove', id: 'effect-opcode@2' })], false),
        rejected: true,
      },
      edit('first', [opcode({ kind: 'edit', id: 1, code })], false),
      edit('second', [
        opcode({ kind: 'edit', id: 0, code: 'kValue, kGain xin\nxout kValue * kGain * 0.75' }),
      ]),
      { op: { type: 'moveEntry', target: 'first', tap: 'post', index: 1 }, changed: true },
      edit('first', [
        opcode({ kind: 'edit', id: 1, code: 'kValue, kGain xin\nxout kValue * kGain * 0.25' }),
      ]),
    ],
  });
}

function editEffectOpcode(list, command, index, aliases) {
  const edit = { ...command.edit };
  const before = list.getOpcodes();
  for (const key of ['id', 'after']) {
    if (typeof edit[key] === 'string') {
      const slot = before.indexOf(aliases.get(edit[key]));
      assert.ok(slot >= 0, 'Unknown effect batch alias ' + edit[key]);
      edit[key] = slot;
    }
  }
  applyReferenceDefinition(list, { ...command, edit }, referenceRequire('index.js'));
  if (edit.kind === 'add' || edit.kind === 'duplicate') {
    const created = list.getOpcodes().find((opcode) => !before.includes(opcode));
    assert.ok(created);
    aliases.set('effect-opcode@' + index, created);
  } else if (edit.kind === 'edit' || edit.kind === 'convert') {
    for (const [alias, target] of aliases) {
      if (target === before[edit.id]) aliases.set(alias, list.getOpcode(edit.id));
    }
  }
}

function editEffect(entry, edits) {
  assert.ok(entry instanceof Effect);
  const aliases = new Map();
  for (const [index, edit] of edits.entries()) {
    switch (edit.type) {
      case 'definition':
        entry.setName(edit.name);
        entry.setNumIns(edit.inputs);
        entry.setNumOuts(edit.outputs);
        entry.setStyle(edit.modern ? UDOStyle.MODERN : UDOStyle.CLASSIC);
        entry.setCode(edit.code);
        entry.setComments(edit.comments);
        break;
      case 'opcode':
        editEffectOpcode(entry.getOpcodeList(), edit, index, aliases);
        break;
      case 'widget': {
        const { type, widget, value } = edit.edit;
        const root = entry.getGraphicInterface().getRootGroup();
        if (type === 'addWidget') {
          assert.equal(edit.edit.kind, 'textField');
          const control = new BSBTextField();
          control.id = widget;
          control.objectName = 'bsbObj1';
          control.x = edit.edit.x;
          control.y = edit.edit.y;
          root.addChild(control);
          break;
        }
        const control = root.getChildren().find(({ id }) => id === widget);
        if (type === 'setText') {
          assert.ok(control instanceof BSBTextField);
          control.textValue = value;
          break;
        }
        assert.equal(type, 'setValue');
        assert.ok(control instanceof BSBKnob);
        const parameter = entry
          .getParameters()
          .find((item) => item.getName() === control.objectName);
        assert.ok(parameter);
        // Electron's performance edit updates both the control and its fixed parameter.
        control.setValue(value);
        parameter.setFixedValue(value);
        break;
      }
      default:
        assert.fail('Unknown effect edit ' + edit.type);
    }
  }
}

export function mixerReference(name, xml, edits, load) {
  const input = readProjectXml(xml, { kind: 'project', label: name });
  assert.ok(input.ok, JSON.stringify(input.diagnostics));
  const project = input.value;
  const mixer = project.getMixer();
  const master = mixer.getMaster();
  const source = mixer.getChannels().find((channel) => channel.getName() === '1');
  assert.ok(source);
  const aliases = {
    first: { entry: master.getPreEffects()[0], channel: master },
    second: { entry: master.getPostEffects()[0], channel: master },
    pass: { entry: source.getPreEffects()[0], channel: source },
    send: { entry: source.getPreEffects()[1], channel: source },
  };
  const channelAliases = {
    'channel:source': source,
    'channel:track': mixer
      .getAllSourceChannels()
      .find((channel) => channel.getAssociation() === 'trk-1'),
    'channel:bus': mixer.getSubChannels()[0],
    'channel:monitor': mixer.getSubChannels().find((channel) => channel.getName() === 'Monitor'),
    'channel:master': master,
  };
  const gateAware = edits.some(({ op }) =>
    ['setChannelGates', 'renameGroup', 'setExtraRenderTime'].includes(op.type),
  );
  const levelAware = edits.some(({ op }) => op.type === 'setChannelLevel');
  const effectOpcodeAware = edits.some(({ op }) => op.edits?.some(({ type }) => type === 'opcode'));
  const sendAware = edits.some(({ op }) => sendEditTypes.has(op.type));
  const routingAware = sendAware || edits.some(({ op }) => isRoutingEdit(op));
  assert.equal(aliases.first.entry.getName(), aliases.second.entry.getName());
  assert.notEqual(aliases.first.entry.getCode(), aliases.second.entry.getCode());
  assert.ok(aliases.send.entry instanceof Send);

  function snapshot(project) {
    const m = project.getMixer();
    const gateState = gateAware ? computeMixerGateStateForMixer(m) : null;
    const channelEntries = channelsOf(m);
    const groups = m.getChannelListGroups();
    const routeOrder = [
      ...m.getAllSourceChannels(),
      ...sortSubChannelsForRendering(Array.from(m.getSubChannels())),
      m.getMaster(),
    ];
    const indicators = new Map(
      gateState?.channels.map((indicator, index) => [routeOrder[index], indicator]),
    );
    const levelParameters = levelAware
      ? playbackReference(project)
          .realtimePlayback.parameters.filter(({ name }) => name === 'Volume')
          .map(({ uniqueId, value, automationEnabled }) => ({ uniqueId, value, automationEnabled }))
      : null;
    if (levelParameters)
      assert.equal(levelParameters.length, m.isEnabled() ? channelEntries.length : 0);
    const routingPlayback = routingAware ? playbackReference(project).realtimePlayback : null;
    return {
      state: {
        enabled: m.isEnabled(),
        metersEnabled: m.isEnableMeters(),
        meterProfile: m.getMeterProfileKey(),
        outputChannels: Number(project.getProjectProperties().channels),
        panningEnabled: m.isPanningEnabled(),
        panLawDb: m.getPanLawDb(),
        panOffCenterBoost: m.isPanOffCenterBoost(),
        ...(gateAware && { extraRenderTime: m.getExtraRenderTime() }),
        ...(gateAware && {
          groups: groups.map((g) => ({
            association: g.getAssociation(),
            name: g.getListName(),
          })),
        }),
        ...(gateAware && { gates: gateState.gates, linkedTracks: linkedTrackState(project) }),
        channels: channelEntries.map(({ kind, channel }) => ({
          kind,
          name: channel.getName(),
          ...(routingAware && { output: channel.getOutChannel() }),
          level: channel.getLevel(),
          levelAutomated: channel.getLevelParameter().isAutomationEnabled(),
          panMode: channel.getStereoPanMode(),
          pan: channel.getPan(),
          panWidth: channel.getPanWidth(),
          dualPanLeft: channel.getDualPanLeft(),
          dualPanRight: channel.getDualPanRight(),
          panAutomated: channelParameters(channel)
            .slice(1)
            .map((parameter) => parameter.isAutomationEnabled()),
          ...(gateAware && {
            muted: channel.isMuted(),
            solo: channel.isSolo(),
            ...routeIndicators(indicators.get(channel), kind),
          }),
          pre: describe(channel.getPreEffects(), sendAware),
          post: describe(channel.getPostEffects(), sendAware),
        })),
      },
      xml: project.saveToString(),
      csd: compilePair(project, () => project.saveToString()),
      ...(effectOpcodeAware && {
        effectUdos: channelEntries
          .flatMap(({ channel }) => [...channel.getPreEffects(), ...channel.getPostEffects()])
          .filter((entry) => entry instanceof Effect)
          .map((entry) => opcodeListReference(entry.getOpcodeList())),
      }),
      ...(levelAware && { levelParameters }),
      ...(routingPlayback && {
        routingPlayback: {
          parameters: routingPlayback.parameters,
          mixerGateBindings: routingPlayback.mixerGateBindings,
        },
      }),
    };
  }

  const before = snapshot(project);
  let previous = before;
  const copied = new Map();
  const copiedSends = new Map();
  const steps = edits.map(({ op, changed, rejected = false, bind }) => {
    if (isRoutingEdit(op)) {
      editRouting(mixer, op, channelAliases, bind, rejected);
    } else if (sendEditTypes.has(op.type)) {
      editSend(mixer, op, channelAliases, aliases, copiedSends, bind, rejected);
    } else if (op.type === 'setChannelLevel') {
      const channel = channelAliases[op.target];
      assert.ok(channel);
      const parameter = channel.getLevelParameter();
      // The native editor protects an automation-owned parameter. Electron's
      // setter only provides the reference for eligible manual updates.
      assert.equal(rejected, parameter.isAutomationEnabled() || op.level < -96 || op.level > 12);
      if (!rejected) {
        const ids = channelParameters(channel).map((p) => p.getUniqueId());
        channel.setLevel(op.level);
        assert.equal(parameter.getFixedValue(), op.level);
        assert.deepEqual(
          channelParameters(channel).map((p) => p.getUniqueId()),
          ids,
        );
      }
    } else if (op.type === 'setMeterProfile') {
      assert.equal(rejected, !isMeterProfileKey(op.profile));
      if (!rejected) mixer.setMeterProfileKey(op.profile);
    } else if (op.type === 'setPanLaw') {
      assert.equal(rejected, ![0, -3, -4.5, -6].includes(op.db));
      if (!rejected) mixer.setPanLawDb(op.db);
    } else if (op.type === 'setPanValue') {
      const channel = channelAliases[op.target];
      assert.ok(channel);
      const control = {
        position: [channel.getPanParameter(), (value) => channel.setPan(value)],
        width: [channel.getPanWidthParameter(), (value) => channel.setPanWidth(value)],
        left: [channel.getDualPanLeftParameter(), (value) => channel.setDualPanLeft(value)],
        right: [channel.getDualPanRightParameter(), (value) => channel.setDualPanRight(value)],
      }[op.control];
      assert.ok(control);
      const [parameter, set] = control;
      assert.equal(rejected, parameter.isAutomationEnabled() || op.value < 0 || op.value > 1);
      if (!rejected) {
        const ids = channelParameters(channel).map((p) => p.getUniqueId());
        set(op.value);
        assert.equal(parameter.getFixedValue(), op.value);
        assert.deepEqual(
          channelParameters(channel).map((p) => p.getUniqueId()),
          ids,
        );
      }
    } else if (!rejected) {
      if (op.type === 'setPanningEnabled') {
        mixer.setPanningEnabled(op.enabled);
      } else if (op.type === 'setPanBoost') {
        mixer.setPanOffCenterBoost(op.enabled);
      } else if (op.type === 'setPanMode') {
        const channel = channelAliases[op.target];
        assert.ok(channel);
        channel.setStereoPanMode(op.mode);
      } else if (op.type === 'setEnabled') {
        mixer.setEnabled(op.enabled);
      } else if (op.type === 'setMetersEnabled') {
        mixer.setEnableMeters(op.enabled);
      } else if (op.type === 'setExtraRenderTime') {
        mixer.setExtraRenderTime(op.beats);
      } else if (op.type === 'renameGroup') {
        const group = mixer
          .getChannelListGroups()
          .find((candidate) => candidate.getAssociation() === op.association);
        assert.ok(group);
        group.setListName(op.name);
        const scoreGroup = project
          .getScore()
          .find(
            (candidate) =>
              typeof candidate.getUniqueId === 'function' &&
              candidate.getUniqueId() === op.association,
          );
        assert.ok(scoreGroup);
        scoreGroup.setName(op.name);
      } else if (op.type === 'setChannelGates') {
        const channel = channelAliases[op.target];
        assert.ok(channel);
        if (op.muted !== undefined) channel.setMuted(op.muted);
        if (op.solo !== undefined) channel.setSolo(op.solo);
      } else if (['addEffect', 'pasteEffect', 'pasteEffectBefore'].includes(op.type)) {
        const channel = channelAliases[op.channel];
        assert.ok(channel);
        const chain = op.tap === 'pre' ? channel.getPreEffects() : channel.getPostEffects();
        let entry;
        let slot = chain.length;
        if (op.type === 'addEffect') {
          entry = new Effect();
          editEffect(entry, op.edits);
        } else {
          const { entry: original } = aliases[op.effect];
          if (!copied.has(op.effect)) copied.set(op.effect, original.saveAsXML());
          entry = Effect.loadFromXML(copied.get(op.effect)).deepCopy();
          if (op.type === 'pasteEffectBefore') {
            slot = chain.indexOf(aliases[op.before].entry);
            assert.ok(slot >= 0);
          } else if (op.after) {
            const anchor = chain.indexOf(aliases[op.after].entry);
            assert.ok(anchor >= 0);
            slot = anchor + 1;
          }
        }
        chain.splice(slot, 0, entry);
        aliases[bind] = { entry, channel };
      } else {
        const { entry, channel } = aliases[op.target];
        const pre = channel.getPreEffects();
        const post = channel.getPostEffects();
        const chain = pre.includes(entry) ? pre : post;
        const index = chain.indexOf(entry);
        assert.ok(index >= 0);
        switch (op.type) {
          case 'setEntryEnabled':
            entry.setEnabled(op.enabled);
            break;
          case 'moveEntry': {
            const destination = op.tap === 'pre' ? pre : post;
            assert.ok(op.index <= destination.length);
            chain.splice(index, 1);
            const slot = chain === destination && index < op.index ? op.index - 1 : op.index;
            destination.splice(slot, 0, entry);
            break;
          }
          case 'removeEntry':
            chain.splice(index, 1);
            break;
          case 'duplicateEffect': {
            assert.ok(entry instanceof Effect);
            const copy = entry.deepCopy();
            chain.splice(index + 1, 0, copy);
            aliases[bind] = { entry: copy, channel };
            break;
          }
          case 'editEffect':
            editEffect(entry, op.edits);
            break;
          default:
            assert.fail('Unknown mixer edit ' + op.type);
        }
      }
    }
    const current = snapshot(project);
    assert.equal(current.xml !== previous.xml, changed, op.type);
    if (['setMetersEnabled', 'setMeterProfile'].includes(op.type))
      assert.deepEqual(current.csd, previous.csd);
    if (['editEffect', 'setChannelLevel'].includes(op.type)) {
      for (const method of ['toCSD', 'toDiskCSD'])
        assert.equal(
          current.csd[method] !== previous.csd[method],
          changed && (op.type === 'editEffect' || mixer.isEnabled()),
          method,
        );
    }
    previous = current;
    return { ...current, changed };
  });
  const reopened = snapshot(load(previous.xml));
  assert.deepEqual(reopened, previous);
  return {
    report: { ok: input.ok, diagnostics: input.diagnostics },
    copiesEffects: edits.some(
      ({ op }) => op.type === 'pasteEffect' || op.type === 'pasteEffectBefore',
    ),
    routingAdditions:
      routingAware &&
      edits.map(({ op, changed }) => {
        if (op.type === 'addSubchannel') return 5;
        if (op.type === 'pasteChainEntries')
          return changed ? op.entries.filter(({ type }) => type === 'send').length : 0;
        if (['addSend', 'duplicateSend', 'pasteSend'].includes(op.type)) {
          return Number(changed);
        }
        return 0;
      }),
    mixer: { before, steps, reopened, diagnostics: [] },
  };
}

function compareEffectCopies(initialXml) {
  // Numbers are scoped to this producer across the entire edit sequence.
  // Reassigning even a single ID after an unrelated edit must fail parity.
  const identity = /\buniqueId="([^"]+)"/g;
  const original = new Set([...initialXml.matchAll(identity)].map((match) => match[1]));
  const aliases = new Map();
  return (snapshot) => {
    const seen = new Set();
    const xml = snapshot.xml.replace(/<effect>[\s\S]*?<\/effect>/g, (effect) =>
      effect.replace(identity, (attribute, id) => {
        if (original.has(id)) return attribute;
        assert.ok(!seen.has(id), 'Duplicate transferred effect identity ' + id);
        seen.add(id);
        if (!aliases.has(id)) aliases.set(id, aliases.size);
        // Compare-only token outside the set of well-formed XML attributes.
        return 'uniqueId=<' + aliases.get(id) + '>';
      }),
    );
    return { ...snapshot, xml };
  };
}

function routingComparison(initialXml) {
  const identity = /\buniqueId="([^"]+)"/g;
  const known = new Map([...initialXml.matchAll(identity)].map((match) => [match[1], match[1]]));
  let allocated = 0;
  return (snapshot, added = 0) => {
    let fresh = 0;
    const seen = new Set();
    const xml = snapshot.xml.replace(identity, (_attribute, id) => {
      assert.ok(!seen.has(id), 'Duplicate routing parameter identity ' + id);
      seen.add(id);
      if (!known.has(id)) {
        known.set(id, `__new-mixer-control-${++allocated}`);
        fresh++;
      }
      return `uniqueId="${known.get(id)}"`;
    });
    assert.equal(fresh, added, 'Unexpected fresh mixer parameter identities');
    const key = (id) => known.get(id) ?? id;
    const normalizeIdentity = (name) => {
      for (const prefix of ['channel:sub:', 'output:', 'send:']) {
        if (name.startsWith(prefix)) return prefix + key(name.slice(prefix.length));
      }
      return name;
    };
    const { parameters, mixerGateBindings } = snapshot.routingPlayback;
    const signature = JSON.parse(mixerGateBindings.signature);
    for (const node of signature.nodes) node.identity = normalizeIdentity(node.identity);
    for (const edge of signature.edges) {
      edge.sourceIdentity = normalizeIdentity(edge.sourceIdentity);
      edge.targetIdentity = normalizeIdentity(edge.targetIdentity);
      edge.entryIdentity = normalizeIdentity(edge.entryIdentity);
    }
    const gates = mixerGateBindings.gates.map(({ locator, ...gate }) => ({
      ...gate,
      locator: {
        ...locator,
        channelIdentity: normalizeIdentity(locator.channelIdentity),
        entryIdentity: normalizeIdentity(locator.entryIdentity),
      },
    }));
    return {
      ...snapshot,
      xml,
      state: {
        ...snapshot.state,
        channels: snapshot.state.channels.map((channel) => {
          const normalize = (entries) =>
            entries.map((entry) =>
              entry.send
                ? { ...entry, send: { ...entry.send, parameterId: key(entry.send.parameterId) } }
                : entry,
            );
          return { ...channel, pre: normalize(channel.pre), post: normalize(channel.post) };
        }),
      },
      routingPlayback: {
        parameters: parameters.map((parameter) => ({
          ...parameter,
          uniqueId: key(parameter.uniqueId),
        })),
        mixerGateBindings: { ...mixerGateBindings, signature, gates },
      },
    };
  };
}

export function verifyMixer(result, reference, label) {
  assert.deepEqual(result.report, reference.report, label);
  const { mixer: actual } = result;
  const { mixer: expected } = reference;
  assert.deepEqual(actual.diagnostics, expected.diagnostics, label + ' reload diagnostics');
  assert.deepEqual(actual.before, expected.before, label + ' before edits');
  assert.equal(actual.steps.length, expected.steps.length, label);
  const comparator = () => {
    if (reference.routingAdditions) return routingComparison(expected.before.xml);
    return reference.copiesEffects
      ? compareEffectCopies(expected.before.xml)
      : (snapshot) => snapshot;
  };
  const fromRust = comparator();
  const fromReference = comparator();
  for (const [index, snapshot] of actual.steps.entries()) {
    assert.deepEqual(
      fromRust(snapshot, reference.routingAdditions?.[index]),
      fromReference(expected.steps[index], reference.routingAdditions?.[index]),
      label + ' edit ' + (index + 1),
    );
  }
  assert.deepEqual(
    fromRust(actual.reopened),
    fromReference(expected.reopened),
    label + ' after reload',
  );
}
