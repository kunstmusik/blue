import { describe, expect, it } from 'vite-plus/test';
import { execFileSync } from 'node:child_process';
import { fileURLToPath } from 'node:url';
import { GenericInstrument } from '../instruments/generic-instrument';
import { BlueSynthBuilder } from '../instruments/blue-synth-builder';
import { OpcodeDefinition } from '../opcodes/opcode-definition';
import { BSBFileSelector } from '../instruments/blue-synth-builder/bsb-file-selector';
import { BSBKnob } from '../instruments/blue-synth-builder/bsb-knob';
import { Channel } from '../mixer/channel';
import { resolveMixerGateIntent } from '../mixer/mute-solo-policy';
import { AudioClip } from '../score/audio/audio-clip';
import { Track } from '../score/track/track';
import { GenericScore } from '../sound-objects/generic-score';
import { TimeBehavior } from '../sound-objects/time-behavior';
import { TimeDuration } from '../time/time-duration';
import { prepareClipPlayback } from '../clips/clip-playback';
import { PianoRoll } from '../sound-objects/piano-roll';
import { prepareSharedScore } from '../score/runtime-score';
import { makeLiveOrchestraFixture, orchestraTestBodies } from './live-orchestra-test-fixtures';
import { prepareLiveOrchestraCandidate } from './live-orchestra-plan';
import { qualifyFixedCode } from './live-orchestra-fixed-bsb';

function prepare(data: ReturnType<typeof makeLiveOrchestraFixture>['data']) {
  const result = prepareSharedScore(data, { liveOrchestra: {} });
  if (!result.eligible) throw new Error(result.reason);
  return result;
}

function addNoteTrack(fixture: ReturnType<typeof makeLiveOrchestraFixture>) {
  const { data, group, sceneId } = fixture;
  const track = new Track();
  track.setName('More drums');
  track.setUniqueId('live-orchestra-added-track');
  const item = new GenericScore();
  item.setTimeBehavior(TimeBehavior.NONE);
  item.setSubjectiveDuration(TimeDuration.beats(1));
  item.setScoreText('i1 0 0.25 0.125 0');
  track.push(item);
  group.unshift(track);
  const strip = new Channel();
  strip.setAssociation(track.getUniqueId());
  strip.setName(track.getName());
  data.getMixer().getChannels().unshift(strip);
  const clipId = 'live-orchestra-added-track-clip';
  data.getClips().setCell(sceneId, {
    kind: 'clip',
    id: clipId,
    mode: 'oneShot',
    groupId: group.getUniqueId(),
    trackId: track.getUniqueId(),
    item: item.deepCopy(),
  });
  return { track, strip, clipId };
}

describe('scheduled live Orchestra layout', () => {
  it.each([
    { mixing: false, sparse: false },
    { mixing: true, sparse: false },
    { mixing: true, sparse: true },
  ])(
    'reserves bounded dormant sources without changing the authored project ($mixing, $sparse)',
    ({ mixing, sparse }) => {
      const { data } = makeLiveOrchestraFixture({ mixing, sparse, includeLead: sparse });
      const xml = data.saveAsXML().toString();
      const disk = data.toDiskCSD();
      const result = prepareSharedScore(data, { liveOrchestra: { coldSources: true } });
      if (!result.eligible) throw new Error(result.reason);
      const plan = result.startup.liveOrchestra!;
      const slots = plan.definitions.filter((definition) => definition.dormant);
      expect(slots.map(({ publicId }) => publicId)).toEqual(
        sparse ? [101, 102, 103, 104] : [2, 3, 4, 5],
      );
      for (const [index, slot] of slots.entries()) {
        expect(slot.firstPrivateAddress).toBe(slot.startupAddress + 1);
        expect(slot.startupAddress).toBeGreaterThan(
          index ? slots[index - 1]!.lastPrivateAddress : 0,
        );
        expect(slot.route).toEqual(mixing ? ['ga_bluesub_Master_0', 'ga_bluesub_Master_1'] : null);
        expect(result.startup.csdText).toContain(`;@blue-live-orchestra-cold ${slot.publicId} `);
        expect(result.instrumentNumbers.has(slot.publicId)).toBe(false);
      }
      const voice = new GenericInstrument();
      voice.setText(orchestraTestBodies.lead);
      const [first, second] = slots;
      expect(first!.owner).not.toEqual(second!.owner);
      expect(prepareLiveOrchestraCandidate(plan, first!.publicId, voice)).toBe(
        prepareLiveOrchestraCandidate(plan, second!.publicId, voice.deepCopy()),
      );
      const repeated = prepareSharedScore(data, {
        liveOrchestra: { coldSources: slots.map(({ publicId }) => publicId) },
      });
      if (!repeated.eligible) throw new Error(repeated.reason);
      expect(repeated.startupDependencySignature).toBe(result.startupDependencySignature);
      expect(repeated.startup.liveOrchestra!.fixedProgram).toBe(plan.fixedProgram);
      expect(data.saveAsXML().toString()).toBe(xml);
      expect(data.toDiskCSD()).toBe(disk);
    },
  );

  it('reserves disabled rows with associated strips independently of display names', () => {
    const { data } = makeLiveOrchestraFixture({ includeLead: false });
    const arrangement = data.getArrangement();
    for (const id of ['2', '3', '4']) {
      arrangement.addInstrumentWithId(new GenericInstrument(), id);
      arrangement.getArrangement().at(-1)!.enabled = false;
      if (id === '4') continue;
      const channel = new Channel();
      channel.setName(id === '2' ? id : 'Renamed');
      channel.setAssociation(id);
      data.getMixer().getChannels().push(channel);
    }
    const result = prepareSharedScore(data, { liveOrchestra: { coldSources: true } });
    if (!result.eligible) throw new Error(result.reason);
    const plan = result.startup.liveOrchestra!;
    expect(plan.definitions.find((d) => d.publicId === 2)).toMatchObject({
      dormant: true,
      route: ['ga_bluemix_1_0', 'ga_bluemix_1_1'],
    });
    expect(plan.definitions.find((d) => d.publicId === 3)).toMatchObject({
      dormant: true,
      route: ['ga_bluemix_2_0', 'ga_bluemix_2_1'],
    });
    expect(plan.definitions.find((d) => d.publicId === 4)).toBeUndefined();
    expect(plan.inactivePublicIds).toContain(4);
  });

  it('does not move the stock mixer across a sounding instrument to reserve a disabled label', () => {
    const { data, lead } = makeLiveOrchestraFixture({ includeLead: false });
    const arrangement = data.getArrangement();
    arrangement.addInstrumentWithId(new GenericInstrument(), '2');
    arrangement.getArrangement().at(-1)!.enabled = false;
    arrangement.addInstrumentWithId(lead, '3');
    const result = prepareSharedScore(data, { liveOrchestra: { coldSources: true } });
    if (!result.eligible) throw new Error(result.reason);
    const plan = result.startup.liveOrchestra!;
    expect(plan.definitions.some((d) => d.publicId === 2)).toBe(false);
    expect(plan.mixerAddress).toBeLessThan(
      plan.definitions.find((d) => d.publicId === 3)!.startupAddress,
    );
  });

  it('retains the existing scheduling layout if a reserved source cannot precede a pinned voice', () => {
    const { data, lead } = makeLiveOrchestraFixture({
      mixing: false,
      sparse: true,
      includeLead: false,
    });
    const obstacle = new BlueSynthBuilder();
    obstacle.setInstrumentText('aSignal = p4\nblueMixerOut aSignal, aSignal');
    obstacle.setAlwaysOnInstrumentText('aZero init 0\nblueMixerOut aZero, aZero');
    data.getArrangement().addInstrumentWithId(lead, '2');
    data.getArrangement().getArrangement().at(-1)!.enabled = false;
    data.getArrangement().addInstrumentWithId(obstacle, '77');
    const ordinary = prepare(data);
    const result = prepareSharedScore(data, { liveOrchestra: { coldSources: true } });
    if (!result.eligible) throw new Error(result.reason);
    expect(result.startup.csdText).toBe(ordinary.startup.csdText);
  });

  it('reserves an initially empty Track route without assigning its notes to the silent site', () => {
    const { data, drumTrack, drumId } = makeLiveOrchestraFixture({ includeLead: false });
    const channel = new Channel();
    channel.setName('Drum Track');
    channel.setAssociation(drumTrack.getUniqueId());
    data.getMixer().getChannels().push(channel);
    const initial = prepareSharedScore(data, {
      liveOrchestra: { coldSources: true, coldTrackSources: true },
    });
    if (!initial.eligible) throw new Error(initial.reason);
    const plan = initial.startup.liveOrchestra!;
    const slots = plan.definitions.filter((d) => d.dormant);
    const drumSlot = slots.find(
      (d) => d.owner.kind === 'track' && d.owner.trackId === drumTrack.getUniqueId(),
    );
    expect(drumSlot).toMatchObject({
      publicId: 6,
      dormant: true,
      route: ['ga_bluemix_1_0', 'ga_bluemix_1_1'],
    });
    for (const attack of initial.events.filter((e) => e.trackId === drumTrack.getUniqueId()))
      expect(attack.pfields[0]).toBe(Number(drumId));
    const revised = prepareSharedScore(data, {
      liveOrchestra: {
        coldSources: slots.flatMap((d) => (d.owner.kind === 'arrangement' ? [d.publicId] : [])),
        coldTrackSources: new Map(
          slots.flatMap((d) =>
            d.owner.kind === 'track' ? [[d.owner.trackId, d.publicId] as const] : [],
          ),
        ),
      },
    });
    if (!revised.eligible) throw new Error(revised.reason);
    expect(revised.startupDependencySignature).toBe(initial.startupDependencySignature);
  });

  it('retains only known startup Track reservations across removal and Undo', () => {
    const { data, group, drumTrack } = makeLiveOrchestraFixture({ includeLead: false });
    const id = drumTrack.getUniqueId();
    const initial = prepareSharedScore(data, { liveOrchestra: { coldTrackSources: true } });
    if (!initial.eligible) throw new Error(initial.reason);
    const slots = initial.startup.liveOrchestra!.definitions.filter((d) => d.dormant);
    const coldTrackSources = new Map(
      slots.flatMap((d) =>
        d.owner.kind === 'track' ? [[d.owner.trackId, d.publicId] as const] : [],
      ),
    );
    expect(coldTrackSources.has(id)).toBe(true);
    const replay = (startupTrackIds: string[]) =>
      prepareSharedScore(data, {
        startupTrackIds: initial.trackIds,
        liveOrchestra: { coldTrackSources, startupTrackIds },
      });
    const index = group.indexOf(drumTrack);
    group.splice(index, 1);
    expect(replay([])).toMatchObject({ eligible: false });
    const removed = replay([...initial.trackIds]);
    if (!removed.eligible) throw new Error(removed.reason);
    expect(removed.trackIds).not.toContain(id);
    expect(removed.startupDependencySignature).toBe(initial.startupDependencySignature);
    group.splice(index, 0, drumTrack);
    const restored = replay([...initial.trackIds]);
    if (!restored.eligible) throw new Error(restored.reason);
    expect(restored.trackIds).toContain(id);
    expect(restored.startupDependencySignature).toBe(initial.startupDependencySignature);
  });

  it('does not reserve fake Track identities in a project without Track groups', () => {
    const { data } = makeLiveOrchestraFixture({ includeLead: false });
    data.getScore().splice(0);
    const initial = prepareSharedScore(data, {
      liveOrchestra: { coldSources: true, coldTrackSources: true },
    });
    if (!initial.eligible) throw new Error(initial.reason);
    const plan = initial.startup.liveOrchestra!;
    expect(plan.definitions.filter(({ owner }) => owner.kind === 'track')).toEqual([]);
  });

  it('shares the native voice boundary list', () => {
    execFileSync(process.execPath, [
      fileURLToPath(new URL('../../scripts/generate-live-orchestra-scope.mjs', import.meta.url)),
      '--check',
    ]);
  });
  it('schedules a newly added note-only Track while keeping the startup reader and mixer bindings', () => {
    const fixture = makeLiveOrchestraFixture();
    const initial = prepare(fixture.data);
    const initialGates = resolveMixerGateIntent(fixture.data.getMixer());
    const clips = prepareClipPlayback(fixture.data, [], {});
    if (!clips.eligible) throw new Error(clips.reason);
    const { track, strip, clipId } = addNoteTrack(fixture);
    const options = { liveOrchestra: {}, startupTrackIds: initial.trackIds };
    const revised = prepareSharedScore(fixture.data, options);
    if (!revised.eligible) throw new Error(revised.reason);
    expect(revised.trackIds[0]).toBe(track.getUniqueId());
    expect(revised.events).toContainEqual(
      expect.objectContaining({ trackId: track.getUniqueId(), pfields: [1, 0, 0.25, 0.125, 0] }),
    );
    expect(revised.startupDependencySignature).toBe(initial.startupDependencySignature);
    expect(revised.startupGateIntent).toEqual(initialGates);
    expect(revised.startupGateIntent).not.toEqual(resolveMixerGateIntent(fixture.data.getMixer()));
    expect(revised.startup.liveOrchestra!.fixedProgram).toBe(
      initial.startup.liveOrchestra!.fixedProgram,
    );
    expect(fixture.data.getMixer().getChannels()[0]).toBe(strip);
    const launched = prepareClipPlayback(fixture.data, [{ sceneId: fixture.sceneId, clipId }], {
      startupTrackIds: initial.trackIds,
    });
    if (!launched.eligible) throw new Error(launched.reason);
    expect(launched.startupDependencySignature).toBe(clips.startupDependencySignature);
    expect(launched.clips[0]!.events[0]!.pfields).toEqual([1, 0, 0.25, 0.125, 0]);
    expect(prepare(fixture.data).startupDependencySignature).not.toBe(
      initial.startupDependencySignature,
    );
  });

  it('refuses a new Track with an audio reader, instrument or audible mixer control', () => {
    const fixture = makeLiveOrchestraFixture();
    const { trackIds } = prepare(fixture.data);
    const { track, strip } = addNoteTrack(fixture);
    const options = { startupTrackIds: trackIds };
    track.setInstrument(fixture.drums.deepCopy());
    expect(prepareSharedScore(fixture.data, options)).toMatchObject({
      eligible: false,
      reason: /track instrument/i,
    });
    track.setInstrument(null);
    track.push(new AudioClip());
    expect(prepareSharedScore(fixture.data, options)).toMatchObject({
      eligible: false,
      reason: /audio reader/i,
    });
    track.pop();
    strip.setLevel(-3);
    expect(prepareSharedScore(fixture.data, options)).toMatchObject({
      eligible: false,
      reason: /mixer routing/i,
    });
    strip.setLevel(0);
    strip.setName(fixture.drumId);
    expect(prepareSharedScore(fixture.data, options)).toMatchObject({
      eligible: false,
      reason: /mixer routing/i,
    });
  });

  it.each([32000, 44100, 48000, 88200, 96000, 192000])(
    'prepares live edits at the project rate of %d Hz',
    (rate) => {
      const { data } = makeLiveOrchestraFixture();
      data.getProjectProperties().sampleRate = String(rate);
      const startup = prepare(data).startup;
      expect(startup.liveOrchestraUnavailable).toBeUndefined();
      expect(startup.liveOrchestra?.definitions.length).toBeGreaterThan(0);
      expect(startup.csdText).toMatch(new RegExp(`sr\\s*=\\s*${rate}\\b`));
    },
  );

  it.each(['0', '-1', 'NaN', 'Infinity'])('declines invalid live rates (%s)', (rate) => {
    const { data } = makeLiveOrchestraFixture();
    data.getProjectProperties().sampleRate = rate;
    const startup = prepare(data).startup;
    expect(startup.liveOrchestra).toBeUndefined();
    expect(startup.liveOrchestraUnavailable).toMatch(/positive finite realtime sample rate/);
  });

  it.each([
    { channels: 1, ksmps: 17, mixing: true },
    { channels: 2, ksmps: 96, mixing: true },
    { channels: 4, ksmps: 100, mixing: true },
    { channels: 6, ksmps: 1536, mixing: false },
    { channels: 64, ksmps: 2048, mixing: true },
    { channels: 128, ksmps: 75, mixing: false },
    { channels: 256, ksmps: 96, mixing: true },
  ])('uses the project layout at 96 kHz (%o)', ({ channels, ksmps, mixing }) => {
    const { data, lead, leadId } = makeLiveOrchestraFixture({ mixing, statefulMixer: false });
    const props = data.getProjectProperties();
    props.sampleRate = '96000';
    props.channels = props.diskChannels = String(channels);
    props.ksmps = props.diskKsmps = String(ksmps);
    const prepared = prepareSharedScore(data, { liveOrchestra: { coldSources: true } });
    if (!prepared.eligible) throw new Error(prepared.reason);
    const plan = prepared.startup.liveOrchestra!;
    const voice = plan.definitions.find((d) => d.publicId === +leadId)!;
    const dormant = plan.definitions.find((d) => d.dormant)!;
    expect(voice.route?.length ?? null).toBe(mixing ? channels : null);
    expect(dormant.route?.length ?? null).toBe(mixing ? channels : null);
    // A stereo instrument uses only the available lanes on a mono bus, and
    // still has access to all project lanes when its body is replaced.
    const args = Array<string>(channels).fill('aSig').join(', ');
    lead.setText('aSig = p4\nblueMixerOut ' + args);
    const compiled = prepareLiveOrchestraCandidate(plan, +leadId, lead);
    expect(compiled).toBe(prepare(data).startup.liveOrchestra!.definitions[1]!.compiledBody);
    if (mixing) {
      expect(compiled.split('\n').slice(1)).toEqual(voice.route!.map((bus) => bus + ' += aSig'));
      expect(prepared.startup.csdText).toContain(
        `;@blue-live-orchestra-route ${leadId} ${voice.route!.join(' ')}\n`,
      );
    } else {
      expect(compiled).toContain('outc ' + args);
    }
  });

  it.each(['0', '-1', '1.5', 'NaN', 'Infinity', '1073741824'])(
    'declines invalid live ksmps (%s)',
    (value) => {
      const { data } = makeLiveOrchestraFixture();
      data.getProjectProperties().ksmps = value;
      expect(prepareSharedScore(data, { liveOrchestra: {} })).toMatchObject({
        eligible: false,
        reason: expect.stringContaining('positive integer ksmps'),
      });
    },
  );

  it.each(['0', '-1', '2.5', '257', 'invalid'])('declines invalid shared width (%s)', (value) => {
    const { data } = makeLiveOrchestraFixture();
    data.getProjectProperties().channels = value;
    expect(prepareSharedScore(data, { liveOrchestra: { coldSources: true } })).toMatchObject({
      eligible: false,
      reason: expect.stringContaining('1 to 256 output channels'),
    });
  });

  it('keeps large instrument bodies eligible for startup and live preparation', () => {
    const { data, lead, leadId } = makeLiveOrchestraFixture({ mixing: false });
    const plan = prepare(data).startup.liveOrchestra!;
    const body = 'iProbe = 0\n'.repeat(8000) + 'aSignal = p4\noutc aSignal';
    lead.setText('; ' + 'comment'.repeat(3000) + '\n' + body);
    expect(prepareLiveOrchestraCandidate(plan, +leadId, lead)).toBe(body);
    expect(prepare(data).startup.liveOrchestra!.definitions[1]!.compiledBody).toBe(body);
  });

  it('allows a single outch statement with 128 channel and signal pairs', () => {
    const { data, lead, leadId } = makeLiveOrchestraFixture({ mixing: false });
    data.getProjectProperties().channels = '128';
    const plan = prepare(data).startup.liveOrchestra!;
    lead.setText(
      'aSig = p4\noutch ' + Array.from({ length: 128 }, (_, i) => `${i + 1}, aSig`).join(', '),
    );
    expect(prepareLiveOrchestraCandidate(plan, +leadId, lead)).toBe(lead.getText());
  });

  it.each([16, 32, 64, 128])(
    'admits functional vco2 and mixer output at 44.1 kHz, ksmps %d',
    (ksmps) => {
      const { data, lead, leadId } = makeLiveOrchestraFixture();
      const props = data.getProjectProperties();
      props.sampleRate = '44100';
      props.ksmps = String(ksmps);
      lead.setText('asig = vco2(p5, p4)\nblueMixerOut(asig, asig)');
      const startup = prepare(data).startup;
      expect(startup.liveOrchestraUnavailable).toBeUndefined();
      const plan = startup.liveOrchestra!;
      expect(
        plan.definitions.find(({ publicId }) => publicId === Number(leadId))?.compiledBody,
      ).toMatch(/^asig = vco2\(p5, p4\)\nga_bluemix_\d+_0 \+= asig\nga_bluemix_\d+_1 \+= asig$/);
      expect(data.toDiskCSD()).not.toContain('blueMixerOut(asig');
    },
  );

  it.each([false, true])(
    'applies a self-contained BSB through the startup route (mixing %s)',
    (mixing) => {
      const { data } = makeLiveOrchestraFixture({ mixing });
      const row = data.getArrangement().getArrangement()[1]!;
      const generic = row.instr;
      const bsb = new BlueSynthBuilder();
      row.instr = bsb;
      bsb.setInstrumentText('aSignal = p4\nblueMixerOut aSignal, aSignal');
      const plan = prepare(data).startup.liveOrchestra!;
      expect(plan.definitions.find((d) => d.publicId === 2)?.sourceKind).toBe('blueSynthBuilder');
      expect(() => prepareLiveOrchestraCandidate(plan, 2, generic)).toThrow(/type/);
      bsb.setInstrumentText('aSignal = p4 * 0.5\nblueMixerOut aSignal, aSignal');
      const compiled = prepareLiveOrchestraCandidate(plan, 2, bsb);
      expect(compiled).toContain(mixing ? 'ga_bluemix_' : 'outc ');
      expect(prepare(data).startup.liveOrchestra!.fixedProgram).toBe(plan.fixedProgram);
      bsb.setAlwaysOnInstrumentText('aLeft, aRight blueMixerIn\nblueMixerOut aLeft, aRight');
      expect(() => prepareLiveOrchestraCandidate(plan, 2, bsb)).toThrow(/always-on/);
    },
  );

  it('applies unchanged BSB widgets with the compiled automation bindings', () => {
    const { data } = makeLiveOrchestraFixture({ includeLead: false, mixing: false });
    const bsb = new BlueSynthBuilder();
    const knob = new BSBKnob();
    knob.objectName = 'gain';
    knob.setValue(0.25);
    bsb.getGraphicInterface().getRootGroup().addChild(knob);
    bsb.setInstrumentText('aSignal = p4\nblueMixerOut aSignal, aSignal');
    data.getArrangement().getArrangement()[0]!.instr = bsb;
    const plan = prepare(data).startup.liveOrchestra!;
    bsb.setInstrumentText('aSignal = p4 * <gain>\nblueMixerOut aSignal, aSignal');
    const parameters = [...bsb.iterateStoredParameters()];
    const candidate = prepareLiveOrchestraCandidate(plan, 1, bsb);
    expect(candidate).toMatch(/aSignal = p4 \* gk_blue_auto\d+/);
    expect(candidate).toBe(prepare(data).startup.liveOrchestra!.definitions[0]!.compiledBody);
    expect([...bsb.iterateStoredParameters()]).toEqual(parameters);
    expect(prepare(data).startup.liveOrchestra!.fixedProgram).toBe(plan.fixedProgram);
    knob.objectName = 'other';
    expect(() => prepareLiveOrchestraCandidate(plan, 1, bsb)).toThrow(
      /changed.*widget substitutions/,
    );
  });

  it('reuses the compiled BSB string variable in a replacement', () => {
    const { data } = makeLiveOrchestraFixture({ includeLead: false, mixing: false });
    const bsb = new BlueSynthBuilder();
    const selector = new BSBFileSelector();
    selector.objectName = 'path';
    selector.setPresetValue('one.wav');
    bsb.getGraphicInterface().getRootGroup().addChild(selector);
    bsb.setInstrumentText('aSignal = p4\nout aSignal');
    data.getArrangement().getArrangement()[0]!.instr = bsb;
    const plan = prepare(data).startup.liveOrchestra!;
    bsb.setInstrumentText('SPath = <path>\naSignal = p4\nout aSignal');
    const candidate = prepareLiveOrchestraCandidate(plan, 1, bsb);
    expect(candidate).toContain('SPath = gS_blue_str0');
    expect(candidate).toBe(prepare(data).startup.liveOrchestra!.definitions[0]!.compiledBody);
    selector.setPresetValue('two.wav');
    expect(prepareLiveOrchestraCandidate(plan, 1, bsb)).toBe(candidate);
    selector.stringChannelEnabled = false;
    expect(() => prepareLiveOrchestraCandidate(plan, 1, bsb)).toThrow(
      /changed.*widget substitutions/,
    );
  });

  it('preserves startup globals, tables and local opcode aliases across instrument edits', () => {
    const { data, lead, leadId } = makeLiveOrchestraFixture({ mixing: false });
    data.getGlobalOrcSco().setGlobalOrc('giProjectGain init 0.25');
    data.getTableSet().setTables('f 11 0 8 -2 0.5');
    const opcode = (amount: number) => {
      const definition = new OpcodeDefinition();
      definition.setName('GainForThisNote');
      definition.setInTypes('i');
      definition.setOutTypes('i');
      definition.setCode('iAmp xin\nxout iAmp * ' + amount);
      return definition;
    };
    data.getOpcodeList().addOpcode(opcode(2));
    lead.getOpcodeList().addOpcode(opcode(3));
    lead.setGlobalOrc('giLeadGain init 0.125');
    lead.setGlobalSco('f 12 0 8 -2 0.75');
    lead.setText('iGain GainForThisNote giLeadGain\naLead = iGain\noutc aLead');
    const startup = prepare(data).startup;
    const plan = startup.liveOrchestra!;
    expect(startup.liveOrchestraUnavailable).toBeUndefined();
    expect(startup.csdText).toContain('f 12 0 8 -2 0.75');
    expect(startup.csdText).toContain('opcode uniqueUDO0');
    expect(startup.csdText).toContain('iGain uniqueUDO0 giLeadGain');
    const source =
      'iGain GainForThisNote giProjectGain\naLead = iGain * table:i(0, 11)\noutc aLead';
    lead.setText(source);
    const candidate = prepareLiveOrchestraCandidate(plan, +leadId, lead);
    expect(candidate).toContain('iGain uniqueUDO0 giProjectGain');
    expect(candidate).toBe(
      prepare(data).startup.liveOrchestra!.definitions.find(({ publicId }) => publicId === +leadId)
        ?.compiledBody,
    );
    expect(data.toDiskCSD()).toContain(candidate);
    lead.setGlobalSco('f 12 0 8 -2 0.5');
    expect(() => prepareLiveOrchestraCandidate(plan, +leadId, lead)).toThrow(
      /changed instrument global code, startup tables or UDO/,
    );
    lead.setGlobalSco('f 12 0 8 -2 0.75');
    lead.getOpcodeList().getOpcode(0)!.setCode('iAmp xin\nxout iAmp * 4');
    expect(() => prepareLiveOrchestraCandidate(plan, +leadId, lead)).toThrow(
      /changed instrument global code, startup tables or UDO/,
    );
  });

  it('keeps a BSB at its original address for fractional instance labels', () => {
    const { data, leadTrack } = makeLiveOrchestraFixture({ mixing: false });
    (leadTrack[0] as PianoRoll).getNotes()[0]!.setNoteTemplate('i 2.1 <START> <DUR> 220 0.125');
    for (const row of data.getArrangement().getArrangement()) {
      const bsb = new BlueSynthBuilder();
      bsb.setInstrumentText('aSignal = p4\nblueMixerOut aSignal, aSignal');
      row.instr = bsb;
    }
    const plan = prepare(data).startup.liveOrchestra!;
    expect(plan.pinnedInstrumentAddresses).toEqual([1, 2]);
    expect(plan.fixedSourceReasons?.[2]).toMatch(/fractional/);
  });

  it('preserves scheduling when an earlier BSB cannot reserve a bank before a fixed BSB', () => {
    const { data } = makeLiveOrchestraFixture();
    const rows = data.getArrangement().getArrangement();
    for (const row of rows) {
      const voice = new BlueSynthBuilder();
      voice.setInstrumentText('aSignal = p4\nblueMixerOut aSignal, aSignal');
      row.instr = voice;
    }
    (rows[1]!.instr as BlueSynthBuilder).setAlwaysOnInstrumentText(
      'aLeft, aRight blueMixerIn\nblueMixerOut aLeft, aRight',
    );
    const plan = prepare(data).startup.liveOrchestra!;
    expect(plan.pinnedInstrumentAddresses).toEqual([1, 2]);
    expect(plan.fixedSourceReasons?.[2]).toMatch(/always-on/);
  });

  it.each([false, true])(
    'retains fixed BSB voices and helpers with editable Generic %s',
    (generic) => {
      const { data } = makeLiveOrchestraFixture({ includeLead: generic });
      const rows = data.getArrangement().getArrangement();
      const bsb = new BlueSynthBuilder();
      bsb.setInstrumentText('aSignal = p4\nblueMixerOut aSignal, aSignal');
      bsb.setAlwaysOnInstrumentText('aLeft, aRight blueMixerIn\nblueMixerOut aLeft, aRight');
      rows[0]!.instr = bsb;
      const anchor = prepare(data).startup;
      expect(anchor.liveOrchestraUnavailable).toBeUndefined();
      const plan = anchor.liveOrchestra!;
      expect(plan.pinnedInstrumentAddresses).toEqual([1]);
      expect(plan.definitions.map(({ publicId }) => publicId)).toEqual(generic ? [2] : []);
      expect(plan.alwaysOnAddresses).toHaveLength(1);
      expect(anchor.liveOnlyAlwaysOnNotes).toBeUndefined();
      expect(anchor.csdText).toMatch(/^\s*instr 1\s*;[^\n]*\niBlueSharedClock = p2/m);
      expect(anchor.csdText).toMatch(
        new RegExp(`^;@blue-live-orchestra-helper [0-9]+ ${plan.alwaysOnAddresses[0]}$`, 'm'),
      );
      expect(anchor.csdText.match(/^i\s*\d+\s+0(?:\.0)?\s+-1$/gm)).toEqual([
        `i ${plan.mixerAddress} 0 -1`,
      ]);
      expect(plan.alwaysOnAddresses[0]).toBeLessThan(plan.mixerAddress!);
      bsb.setInstrumentText('aSignal = p4 * 0.5\nblueMixerOut aSignal, aSignal');
      expect(prepare(data).startup.liveOrchestra!.fixedProgram).not.toBe(plan.fixedProgram);
      bsb.setInstrumentText('event "i", 2, 0, 1\naSignal = p4\nblueMixerOut aSignal, aSignal');
      const fallback = prepare(data);
      expect(fallback.startup.liveOrchestraUnavailable).toMatch(/only addresses its own/);
      expect(fallback.startup.liveOnlyAlwaysOnNotes).toHaveLength(1);
      const helper = fallback.startup.liveOnlyAlwaysOnNotes![0]!;
      expect(fallback.startup.csdText).toContain(helper);
      expect(fallback.instrumentNumbers.has(Number(helper.split('\t')[0]!.slice(1)))).toBe(false);
    },
  );
  it('keeps ordinary scheduled playback when a private p1 would round its fractional tag', () => {
    const { data, leadTrack } = makeLiveOrchestraFixture({ mixing: false });
    const note = (leadTrack[0] as PianoRoll).getNotes()[0]!;
    note.setNoteTemplate('i 2.1 <START> <DUR> 220 0.125');
    const ordinary = prepareSharedScore(data);
    if (!ordinary.eligible) throw Error(ordinary.reason);
    const result = prepare(data);
    expect(result.startup.liveOrchestra).toBeUndefined();
    expect(result.startup.liveOrchestraUnavailable).toMatch(/fractional/);
    expect(result.startup.csdText).toBe(ordinary.startup.csdText);
    // A fixed source following a bank is also moved. Even if it cannot
    // receive an edit, dispatch must preserve its original fractional p1.
    (data.getArrangement().getInstrumentById('2') as GenericInstrument).setText(
      'asig = vco2(p5,p4)\nouts asig, asig',
    );
    expect(prepare(data).startup.liveOrchestraUnavailable).toMatch(/fractional/);
  });
  it('adjusts explicit fixed-voice clocks only in the live CSD and preserves literal text', () => {
    const { data } = makeLiveOrchestraFixture();
    const bsb = new BlueSynthBuilder();
    bsb.setInstrumentText(
      'Slabel = "timek:k()"\nkClock = timek:k()\naSignal = p4 * kClock\nblueMixerOut aSignal, aSignal',
    );
    data.getArrangement().getArrangement()[0]!.instr = bsb;
    const live = prepare(data).startup;
    expect(live.liveOrchestraUnavailable).toBeUndefined();
    expect(live.csdText).toContain('Slabel = "timek:k()"');
    expect(live.csdText).toContain('kClock = blueOrchestraClock:k()');
    expect(data.toDiskCSD()).toContain('kClock = timek:k()');
  });
  it.each([false, true])('pins the stock mixer relative to sparse=%s source numbers', (sparse) => {
    const { data, drumId, leadId } = makeLiveOrchestraFixture({ sparse });
    const diskText = data.toDiskCSD();
    const ordinary = prepareSharedScore(data);
    const live = prepare(data);
    const plan = live.startup.liveOrchestra!;
    expect(plan.definitions.map(({ publicId }) => publicId)).toEqual([+drumId, +leadId]);
    const [drum, lead] = plan.definitions;
    const mixer = plan.mixerAddress!;
    expect(drum!.lastPrivateAddress).toBeLessThan(mixer);
    if (sparse) expect(mixer).toBeLessThan(lead!.startupAddress);
    else expect(mixer).toBeGreaterThan(lead!.lastPrivateAddress);
    expect(live.startup.csdText).toContain(`;@blue-live-orchestra-mixer ${mixer}`);
    expect(live.startup.csdText).toContain('blueOrchestraVoice');
    expect(live.events.map((event) => event.pfields)).toEqual(
      ordinary.eligible && ordinary.events.map((event) => event.pfields),
    );
    expect(data.toDiskCSD()).toBe(diskText);
    expect(diskText).not.toContain('@blue-live-orchestra');
  });

  it('retains disabled addresses and measures default, renamed and embedded routing separately', () => {
    const { data, drums } = makeLiveOrchestraFixture({ renamedStrip: true });
    const hidden = new GenericInstrument();
    hidden.setText('not a valid orchestra body, but inactive');
    data.getArrangement().addInstrumentWithId(hidden, '3');
    data.getArrangement().getArrangement()[2]!.enabled = false;
    const plan = prepare(data).startup.liveOrchestra!;
    expect(plan.inactivePublicIds).toEqual([3]);
    expect(plan.definitions[1]!.route).toEqual(['ga_bluemix_1_0', 'ga_bluemix_1_1']);
    expect(plan.definitions[0]!.body).toBe(drums.getText());
    expect(plan.definitions[0]!.route?.[0]).toMatch(/^ga_bluemix_\d+_0$/);
    expect(Object.isFrozen(plan.definitions[0]!.route)).toBe(true);

    const embedded = makeLiveOrchestraFixture({ embeddedLead: true });
    const trackPlan = prepare(embedded.data).startup.liveOrchestra!;
    expect(trackPlan.definitions[1]).toMatchObject({
      owner: { kind: 'track', trackId: embedded.leadTrack.getUniqueId() },
      route: [
        expect.stringMatching(/^ga_bluemix_\d+_0$/),
        expect.stringMatching(/^ga_bluemix_\d+_1$/),
      ],
    });
  });

  it('pins generated audio readers and parameter instruments without taking the cold mixer bank', () => {
    const { data } = makeLiveOrchestraFixture({ sparse: true });
    const level = data.getMixer().getMaster().getLevelParameter();
    level.setAutomationEnabled(true);
    level.addPoint(0, 0);
    level.addPoint(3, -6);
    const prepared = prepareSharedScore(data, {
      liveOrchestra: {},
      liveMixer: { coldBank: true, coldInstrumentBank: true },
    });
    if (!prepared.eligible) throw new Error(prepared.reason);
    const { csdText, liveOrchestra, liveOrchestraUnavailable } = prepared.startup;
    expect(liveOrchestraUnavailable).toBeUndefined();
    expect(liveOrchestra).toBeDefined();
    expect(csdText).toMatch(/^;@blue-shared-prepared-readers 101 102$/m);
    expect(csdText).toMatch(/^;@blue-shared-automation-targets 103$/m);
    expect(
      [...csdText.matchAll(/^;@blue-live-orchestra-fixed (\d+) (\d+)$/gm)].map((entry) => entry[1]),
    ).toEqual(['101', '102', '103']);
    expect(csdText).toMatch(/^instr \+blueMixerColdRunner15$/m);
  });

  it('freezes approved definitions and compares the generated fixed program exactly', () => {
    const { data, lead, leadId } = makeLiveOrchestraFixture({ mixing: false });
    const original = prepare(data).startup.liveOrchestra!;
    const originalScore = prepare(data).startupDependencySignature;
    lead.setText(orchestraTestBodies.revision);
    const changed = prepare(data);
    expect(changed.startupDependencySignature).not.toBe(originalScore);
    expect(changed.startup.liveOrchestra!.fixedProgram).toBe(original.fixedProgram);
    expect(original.definitions[1]!.body).toBe(orchestraTestBodies.lead);
    expect(prepareLiveOrchestraCandidate(original, +leadId, lead)).toBe(
      changed.startup.liveOrchestra!.definitions[1]!.compiledBody,
    );
    expect(original.definitions[1]!.compiledBody).toContain('outc aLead, aLead * 0.5');
    data.getProjectProperties().zeroDbFS = '2';
    expect(prepare(data).startup.liveOrchestra!.fixedProgram).not.toBe(original.fixedProgram);
  });

  it('keeps typed local envelopes and compound assignments in the live and disk programs', () => {
    const { data, lead, leadId } = makeLiveOrchestraFixture();
    const envelope = 'asig *= linen:a(1, 0, p3, .02)';
    const body = 'asig = vco2(p5, p4)\n' + envelope + '\n\nblueMixerOut(asig, asig)';
    lead.setText(body);
    const startup = prepare(data).startup;
    expect(startup.liveOrchestraUnavailable).toBeUndefined();
    expect(startup.csdText).toContain(envelope);
    expect(data.toDiskCSD()).toContain(envelope);
    lead.setText(body.replace('vco2(', 'vco2:a(').replace('.02)', '.04)\nasig += p5\nasig -= .01'));
    const candidate = prepareLiveOrchestraCandidate(startup.liveOrchestra!, +leadId, lead);
    expect(candidate).toContain('asig *= linen:a(1, 0, p3, .04)\nasig += p5\nasig -= .01');
  });

  it.each([
    'asig = vco2(p5, p4)\nasig = zdf_ladder(asig, 800, 0.5)\nasig *= linen:a(1, 0, p3, .02)',
    'asig = moogladder(vco2(p5, p4), 1200, .5) / 2',
    'iHz[] fillarray 110, 220\niN = 0\nwhile iN < 2 do\niN += 1\nod\nasig oscili p5, iHz[0]',
    'asig = sin(p4)\nif p4 > 220 then\nasig /= 2\nendif',
    'iNyquist = sr / 2\niBlock = sr / kr\nasig = (0dbfs / nchnls) * p4',
    'if ksmps > 1 && nchnls_i != 0 then\nasig oscili 0dbfs * .1, A4\nendif',
    'iVal = 1\nNext:\nloop_lt iVal, 1, nchnls, Next\nasig = iVal',
    'asig = oscili:a(\n0dbfs * .1,\nA4)',
    'asig = unfinished',
  ])('leaves local expression syntax and typing to Csound (%s)', (source) => {
    const { data, lead, leadId } = makeLiveOrchestraFixture();
    const plan = prepare(data).startup.liveOrchestra!;
    lead.setText(source + '\nblueMixerOut(asig, asig)');
    expect(prepareLiveOrchestraCandidate(plan, +leadId, lead)).toContain(source);
    expect(
      prepare(data).startup.liveOrchestra?.definitions.find((d) => d.publicId === +leadId)
        ?.compiledBody,
    ).toContain(source);
  });

  it('preserves multichannel device statements without enabling them on mixer buses', () => {
    const { data, lead, leadId } = makeLiveOrchestraFixture({
      mixing: false,
      statefulMixer: false,
    });
    data.getMixer().setPanningEnabled(true);
    const props = data.getProjectProperties();
    props.channels = props.diskChannels = '8';
    props.ksmps = props.diskKsmps = '75';
    lead.setText('aSig = p4\noutch 1, aSig, 5, aSig\naRev = -aSig\noutch(3, aRev, 8, aRev)');
    const original = prepare(data).startup.liveOrchestra!;
    expect(original.definitions[1]!.compiledBody).toBe(lead.getText());
    expect(data.toDiskCSD()).toContain(lead.getText());
    expect(data.getMixer().isPanningEnabled()).toBe(true);
    lead.setText('aSig = p4\noutc(aSig, -aSig, aSig, -aSig)');
    expect(prepareLiveOrchestraCandidate(original, +leadId, lead)).toBe(lead.getText());
    const mixed = prepare(makeLiveOrchestraFixture().data).startup.liveOrchestra!;
    expect(() => prepareLiveOrchestraCandidate(mixed, +leadId, lead)).toThrow(/blueMixerOut/);
    lead.setText('aSig = p4\noutch(1, max(aSig, -aSig), 3)');
    expect(() => prepareLiveOrchestraCandidate(original, +leadId, lead)).toThrow(/outch/);
    lead.setText('aSig = p4\noutch 1, ga_bluemix_0_0');
    expect(() => prepareLiveOrchestraCandidate(original, +leadId, lead)).toThrow(/ga_bluemix/);
    lead.setText('aSig = p4\noutch 1, aSig\nevent_i "i", 2, 0, p3');
    expect(() => prepareLiveOrchestraCandidate(original, +leadId, lead)).toThrow(/Live Orchestra/);
  });

  it.each([
    'aLead = p5\nblueMixerOut "Return", aLead, aLead',
    'aLeft, aRight blueMixerIn\nblueMixerOut aLeft, aRight',
  ])('keeps a safe fixed mixer voice while other instruments can still Apply', (body) => {
    const { data, lead, leadId } = makeLiveOrchestraFixture({ mixing: true, statefulMixer: false });
    const bus = new Channel();
    bus.setName('Return');
    data.getMixer().getSubChannels().push(bus);
    lead.setText(body);
    const plan = prepare(data).startup.liveOrchestra;
    expect(plan?.fixedSourceReasons?.[+leadId]).toBeDefined();
    expect(plan?.definitions.some(({ publicId }) => publicId === 1)).toBe(true);
    lead.setText('ga_bluesub_Return_0 = p5\n' + body);
    expect(prepare(data).startup.liveOrchestra).toBeUndefined();
  });

  it('preserves an earlier Generic at its authored address before a pinned BSB', () => {
    const { data } = makeLiveOrchestraFixture({ mixing: false, includeLead: false });
    const fixed = new BlueSynthBuilder();
    fixed.setInstrumentText('aSignal = p4\nout aSignal');
    fixed.setAlwaysOnInstrumentText('aZero init 0\nout aZero');
    data.getArrangement().addInstrumentWithId(fixed, '77');
    const plan = prepare(data).startup.liveOrchestra;
    expect(plan?.pinnedInstrumentAddresses).toEqual(expect.arrayContaining([1, 77]));
    expect(plan?.fixedSourceReasons?.[1]).toMatch(/position before a fixed instrument/);
  });

  it('reserves a disabled Arrangement ID before allocating owned Track instruments', () => {
    const { data, leadTrack } = makeLiveOrchestraFixture({
      mixing: false,
      embeddedLead: true,
    });
    const disabled = new BlueSynthBuilder();
    disabled.setInstrumentText('aSignal = p4\nout aSignal');
    data.getArrangement().addInstrumentWithId(disabled, '2');
    data
      .getArrangement()
      .getArrangement()
      .find(({ arrangementId }) => arrangementId === '2')!.enabled = false;
    const plan = prepare(data).startup.liveOrchestra;
    expect(plan?.inactivePublicIds).toContain(2);
    expect(
      plan?.definitions.find(
        ({ owner }) => owner.kind === 'track' && owner.trackId === leadTrack.getUniqueId(),
      )?.publicId,
    ).toBe(3);
  });

  it('retains fixed Generic mixer writes only on the installed route', () => {
    const { data, lead, leadId } = makeLiveOrchestraFixture({ mixing: true });
    lead.setText('Slabel = "fixed"\naLead = p5\nblueMixerOut aLead, aLead');
    const plan = prepare(data).startup.liveOrchestra!;
    expect(plan.fixedSourceReasons?.[+leadId]).toMatch(/strings/);
    expect(plan.definitions.length).toBeGreaterThan(0);
    lead.setText('gaOther += p5\n' + lead.getText());
    expect(prepare(data).startup.liveOrchestra).toBeUndefined();
  });

  it('schedules a fixed voice while leaving other voices editable', () => {
    const { data, lead, leadId } = makeLiveOrchestraFixture();
    lead.setText('asig = vco2(p5,p4)\nouts asig, asig');
    const plan = prepare(data).startup.liveOrchestra!;
    expect(plan.definitions.map((d) => d.publicId)).toEqual([1]);
    expect(plan.fixedSourceReasons?.[+leadId]).toMatch(/blueMixerOut/);
    expect(plan.fixedProgram).toContain('outs asig, asig');
    expect(() => prepareLiveOrchestraCandidate(plan, +leadId, lead)).toThrow(/unqualified/);
  });

  it.each([
    'sr = 12000\nblueMixerOut aLead, aLead',
    'kr *= 2\nblueMixerOut aLead, aLead',
    'ksmps init 8\nblueMixerOut aLead, aLead',
    'nchnls += 1\nblueMixerOut aLead, aLead',
    'nchnls_i = 3\nblueMixerOut aLead, aLead',
    '0dbfs = 32768\nblueMixerOut aLead, aLead',
    'A4 = 442\nblueMixerOut aLead, aLead',
    '_set: nchnls:i init 4\nblueMixerOut aLead, aLead',
    'iX, 0dbfs init 1, 2\nblueMixerOut aLead, aLead',
    'iX[iY[0]], sr init 1, 2\nblueMixerOut aLead, aLead',
    'for iA, kr in iList do\nblueMixerOut aLead, aLead',
    'while iN < 1 do sr = 4\nblueMixerOut aLead, aLead',
    'else ksmps = 32\nblueMixerOut aLead, aLead',
    'if p4 > 0 then sr = 44100\nblueMixerOut aLead, aLead',
    'if p4 > 0 ithen p2 = 1\nblueMixerOut aLead, aLead',
    'if kVoice > 0 kthen gaSignal = 1\nblueMixerOut aLead, aLead',
    'elseif p4 > 0 then nchnls = 4\nblueMixerOut aLead, aLead',
    'loop_lt ((nchnls)), 1, 0, done\nblueMixerOut aLead, aLead',
    'Next: looplt:i(\n((nchnls)),\n1, 0, done)\nblueMixerOut aLead, aLead',
    'loopgt(A4, 1, 0, done)\nblueMixerOut aLead, aLead',
    'loop_le:i nchnls_i, 1, 4, done\nblueMixerOut aLead, aLead',
    'aLead = p5\np1 = 3\nblueMixerOut aLead, aLead',
    'aLead, p3 init 1, 2\nblueMixerOut aLead, aLead',
    'aLead[0], p3 init 1, 2\nblueMixerOut aLead[0], aLead[0]',
    'for iN in in() do\nod\nblueMixerOut p4, p5',
    'aLead = p5\naLead += iBlueSharedTarget\nblueMixerOut aLead, aLead',
    'aLead = p5\nouts aLead, aLead\nblueMixerOut aLead, aLead',
    'aLead = p5\nendin\ninstr 3\nblueMixerOut aLead, aLead',
    'asig = p5\nasig *= active:k(2)\nblueMixerOut(asig, asig)',
    '#define BODY #aLead = 0#\n$BODY\nblueMixerOut aLead, aLead',
    'instr 12\nblueMixerOut 0, 0\nendin',
    'gaOther = p4\nblueMixerOut p4, p4',
    'gk_blue_auto0 = p4\nblueMixerOut p4, p4',
    'event_i "i", 2, 0, 1\nblueMixerOut 0, 0',
    'aLead = p4\nblueMixerOut "Elsewhere", aLead, aLead',
    'aLead = p4\nblueMixerOut aLead, aLead\nturnoff',
    'aLead = p4\niValues[] fillarray 1, 2\ncopya2ftab iValues, 1\nblueMixerOut aLead, aLead',
    'aLead = p4\nkValues[] fillarray 1, 2\ncopy2ftab kValues, 1\nblueMixerOut aLead, aLead',
    'aLead = p4\nftset 1, 0.5\nblueMixerOut aLead, aLead',
  ])('refuses changes to the private voice boundary (%s)', (source) => {
    const { data, lead, leadId } = makeLiveOrchestraFixture();
    const plan = prepare(data).startup.liveOrchestra!;
    lead.setText(source);
    expect(() => prepareLiveOrchestraCandidate(plan, +leadId, lead)).toThrow(/live Orchestra/i);
  });

  it('bounds macro expansion work independently of fixed source size', () => {
    const longComment = ';' + 'x'.repeat(1_000_001) + '\n';
    expect(() => qualifyFixedCode(longComment + 'aSig = 0', 'generic')).not.toThrow();
    expect(() => qualifyFixedCode(longComment + 'sr = 1000', 'generic')).toThrow(/write to sr/);
    const macro = '#define MANY(x) #\n' + 'iVar = $x\n'.repeat(100) + '#\n';
    expect(() => qualifyFixedCode(macro + '$MANY(1)\n'.repeat(1100))).toThrow();
  });

  it('retains ordinary startup when global code or another address prevents qualification', () => {
    const { data, lead } = makeLiveOrchestraFixture();
    data.getGlobalOrcSco().setGlobalOrc('giHelper nstrnum("2")');
    const global = prepare(data).startup;
    expect(global.liveOrchestra).toBeUndefined();
    expect(global.liveOrchestraUnavailable).toMatch(/global|only addresses its own/i);
    expect(global.csdText).not.toContain('@blue-live-orchestra');

    data.getGlobalOrcSco().setGlobalOrc('');
    data.getArrangement().addInstrumentWithId(lead.deepCopy(), '2');
    const collision = prepare(data).startup;
    expect(collision.liveOrchestra).toBeUndefined();
    expect(collision.liveOrchestraUnavailable).toMatch(/address|duplicate/i);
    expect(collision.csdText).not.toContain('@blue-live-orchestra');
  });
});
