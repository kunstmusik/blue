import { describe, expect, it } from 'vite-plus/test';
import { BlueData } from './blue-data';
import { BlueSynthBuilder } from './instruments/blue-synth-builder';
import { GenericInstrument } from './instruments/generic-instrument';
import { OpcodeDefinition } from './opcodes/opcode-definition';
import { Channel } from './mixer/channel';
import { Send } from './mixer/send';
import { GenericScore } from './sound-objects/generic-score';
import { PolyObject } from './sound-objects/poly-object';
import { prepareSharedLiveOnly, prepareSharedScore } from './score/runtime-score';
import { TrackLayerGroup } from './score/track/track-layer-group';

function createProjectWithInstrument(): BlueData {
  const data = new BlueData();
  const instr = new GenericInstrument();
  instr.setName('TestInstr');
  instr.setText('aout oscili p4, p5\n  out aout');
  data.getArrangement().addInstrument(instr, '1');
  return data;
}

describe('Blue Live CSD generation', () => {
  it('generates a valid CSD from a minimal project', () => {
    const data = new BlueData();
    const result = data.toBlueLiveCSD();

    expect(result.csdText).toContain('<CsoundSynthesizer>');
    expect(result.csdText).toContain('</CsoundSynthesizer>');
    expect(result.csdText).toContain('<CsInstruments>');
    expect(result.csdText).toContain('</CsInstruments>');
    expect(result.csdText).toContain('<CsScore>');
    expect(result.csdText).toContain('</CsScore>');
  });

  it('uses 36000 second duration in the score', () => {
    const data = new BlueData();
    const result = data.toBlueLiveCSD();

    expect(result.csdText).toContain('e 36000');
  });

  it('includes always-on instruments in the score when present', () => {
    const data = new BlueData();
    const instr = new BlueSynthBuilder();
    instr.setName('AlwaysOnInstr');
    instr.setInstrumentText('aout oscili 0.25, 440\nout aout');
    instr.setAlwaysOnInstrumentText('aout oscili 0.25, 220\nblueMixerOut aout');
    data.getArrangement().addInstrument(instr, '1');

    const result = data.toBlueLiveCSD();
    expect(result.csdText).toContain('i2 0 36000');
  });

  it('includes blueAllNotesOff instrument in the orchestra', () => {
    const data = createProjectWithInstrument();
    const result = data.toBlueLiveCSD();

    expect(result.csdText).toContain('instr blueAllNotesOff');
    expect(result.csdText).toContain('turnoff2');
  });

  it('blueAllNotesOff turns off numeric instrument IDs', () => {
    const data = createProjectWithInstrument();
    const result = data.toBlueLiveCSD();

    expect(result.csdText).toMatch(/turnoff2 \d+, 0, 1/);
  });

  it('includes orchestra header with sr, ksmps, nchnls', () => {
    const data = new BlueData();
    const result = data.toBlueLiveCSD();

    expect(result.csdText).toMatch(/sr=/);
    expect(result.csdText).toMatch(/ksmps=/);
    expect(result.csdText).toMatch(/nchnls=/);
  });

  it('includes project UDOs in the orchestra', () => {
    const data = new BlueData();
    const udo = new OpcodeDefinition();
    udo.setName('myUDO');
    udo.setOutTypes('a');
    udo.setInTypes('a');
    udo.setCode('xin\n  xout = xin\n  xout');
    data.getOpcodeList().addOpcode(udo);

    const result = data.toBlueLiveCSD();
    expect(result.csdText).toContain('myUDO');
  });

  it('includes global orchestra and score text', () => {
    const data = new BlueData();
    data.getGlobalOrcSco().setGlobalOrc('giGlobal init 1');
    data.getGlobalOrcSco().setGlobalSco('f1 0 1024 10 1');

    const result = data.toBlueLiveCSD();
    expect(result.csdText).toContain('giGlobal init 1');
    expect(result.csdText).toContain('f1 0 1024 10 1');
  });

  it('keeps arrangement global orchestra text in CsInstruments, not CsScore', () => {
    const data = new BlueData();
    const instr = new GenericInstrument();
    instr.setName('HasGlobalOrc');
    instr.setText('aout oscili p4, p5\n  out aout');
    instr.setGlobalOrc('giArr init 2');
    data.getArrangement().addInstrument(instr, '1');

    const result = data.toBlueLiveCSD();
    const instruments =
      result.csdText.match(/<CsInstruments>([\s\S]*?)<\/CsInstruments>/)?.[1] ?? '';
    const score = result.csdText.match(/<CsScore>([\s\S]*?)<\/CsScore>/)?.[1] ?? '';

    expect(instruments).toContain('giArr init 2');
    expect(score).not.toContain('giArr init 2');
  });

  it('uses named always-on ids for non-numeric arrangement ids', () => {
    const data = new BlueData();
    const instr = new BlueSynthBuilder();
    instr.setName('NamedAlwaysOn');
    instr.setInstrumentText('aout oscili 0.25, 440\nout aout');
    instr.setAlwaysOnInstrumentText('aout oscili 0.25, 330\nblueMixerOut aout');
    data.getArrangement().addInstrument(instr, 'PadBus');

    const result = data.toBlueLiveCSD();
    expect(result.csdText).toContain('instr PadBus_alwaysOn');
    expect(result.csdText).toContain('i "PadBus_alwaysOn" 0 36000');
  });

  it('generates empty CSD for a default BlueData', () => {
    const data = new BlueData();
    const result = data.toBlueLiveCSD();

    expect(result.csdText).toBeDefined();
    expect(result.csdText.length).toBeGreaterThan(0);
    expect(result.parameters).toBeDefined();
    expect(result.stringChannels).toBeDefined();
  });
});
describe('Blue Live compiled MIDI target catalog', () => {
  it('returns a deterministic empty catalog when no instruments are enabled', () => {
    const data = new BlueData();
    const result = data.toBlueLiveCSD();
    expect(result.midiInstrumentTargets).toEqual([]);
  });

  it('includes enabled Orchestra assignments as orchestra targets and excludes disabled ones', () => {
    const data = new BlueData();
    const enabled = new GenericInstrument();
    enabled.setName('Enabled');
    enabled.setText('out aout');
    const other = new GenericInstrument();
    other.setName('Other');
    other.setText('out aout');
    data.getArrangement().addInstrument(enabled, '1');
    data.getArrangement().addInstrument(other, '2');
    // Disable the assignment (InstrumentAssignment.enabled), not the instrument.
    data.getArrangement().updateAssignment('2', { enabled: false });

    const result = data.toBlueLiveCSD();
    const targets = result.midiInstrumentTargets ?? [];
    const orch = targets.filter((t) => t.kind === 'orchestra');
    expect(orch).toHaveLength(1);
    expect(orch[0]).toMatchObject({ kind: 'orchestra', assignmentId: '1' });
    expect(targets.some((t) => t.kind === 'orchestra' && t.assignmentId === '2')).toBe(false);
  });

  it('does not mutate the canonical Arrangement or write target ids into saved XML', () => {
    const data = new BlueData();
    const instr = new GenericInstrument();
    instr.setText('out aout');
    data.getArrangement().addInstrument(instr, '1');
    const sizeBefore = data.getArrangement().size();
    const xmlBefore = data.saveToString();

    data.toBlueLiveCSD();

    expect(data.getArrangement().size()).toBe(sizeBefore);
    expect(data.saveToString()).toBe(xmlBefore);
    expect(data.saveToString()).not.toContain('midiInstrumentTargets');
    expect(data.saveToString()).not.toContain('track-instrument');
  });

  it('rebuilds the catalog without stale entries after instrument replacement', () => {
    const data = new BlueData();
    const first = new GenericInstrument();
    first.setText('out aout');
    data.getArrangement().addInstrument(first, '1');

    const firstResult = data.toBlueLiveCSD();
    expect(firstResult.midiInstrumentTargets).toHaveLength(1);

    data.getArrangement().replaceInstrument('1', new GenericInstrument());
    const replaced = data.toBlueLiveCSD();
    expect(replaced.midiInstrumentTargets).toHaveLength(1);
    expect(replaced.midiInstrumentTargets?.[0]).toMatchObject({
      kind: 'orchestra',
      assignmentId: '1',
    });
  });
});

// ─── Spec 118 T021: optimized send paths in BlueLive generation ───

describe('Blue Live mixer optimization parity (Spec 118 T021)', () => {
  function createLiveSendProject(): BlueData {
    const data = new BlueData();
    const mixer = data.getMixer();
    mixer.setEnabled(true);
    const bus = new Channel();
    bus.setName('Bus');
    bus.setOutChannel('Master');
    mixer.getSubChannels().push(bus);
    const source = new Channel();
    source.setName('Track 1');
    source.setAssociation('track-1');
    source.setOutChannel('Master');
    for (const [chain, level, pre] of [
      [source.getPreEffects(), 0.35, true],
      [source.getPostEffects(), 0.5, false],
    ] as const) {
      const send = new Send();
      send.setSendChannel('Bus');
      send.setLevel(level);
      chain.push(send);
    }
    mixer.getChannels().push(source);
    const instrument = new GenericInstrument();
    instrument.setName('Sine');
    instrument.setText('aL oscili 0.2, 440\naR oscili 0.2, 441\nblueMixerOut aL, aR');
    data.getArrangement().addInstrument(instrument, '1');
    return data;
  }

  it('uses combined send gains in BlueLive and stays deterministic across rebuilds', () => {
    const data = createLiveSendProject();
    const first = data.toBlueLiveCSD();
    const second = data.toBlueLiveCSD();
    expect(second.csdText).toBe(first.csdText);
    expect((first.csdText.match(/^kMixSendGain = /gm) ?? []).length).toBe(2);
    // One batched clear of the full accumulator set.
    const clearLines = first.csdText
      .split('\n')
      .map((line) => line.trim())
      .filter((line) => line.startsWith('clear '));
    expect(clearLines).toHaveLength(1);
    expect(clearLines[0]).toContain('ga_bluemix_0_0');
    expect(clearLines[0]).toContain('ga_bluesub_Master_1');
  });

  it('keeps gate ordinals consumed identically: combined statements do not shift gate numbering', () => {
    const data = createLiveSendProject();
    const result = data.toBlueLiveCSD();
    const gates = result.mixerGateBindings?.gates ?? [];
    expect(gates.map((gate) => gate.ordinal)).toEqual(gates.map((_gate, index) => index));
  });
});

describe('shared project audio preparation', () => {
  it('compiles numeric and named enabled targets in a zero-Track shared session', () => {
    const data = createProjectWithInstrument();
    const named = new GenericInstrument();
    named.setText('out 0');
    const disabled = new GenericInstrument();
    disabled.setText('out 0');
    data.getArrangement().addInstrument(named, 'Bell');
    data.getArrangement().addInstrument(disabled, 'Disabled');
    data.getArrangement().updateAssignment('Disabled', { enabled: false });

    data.setRenderEndTime(8);
    const result = prepareSharedScore(data);
    expect(result.eligible).toBe(true);
    if (!result.eligible) return;
    expect(result.events).toEqual([]);
    expect(result.trackIds).toEqual([]);
    expect(result.startup.csdText).toContain(';@blue-project-performance-targets Bell');
    expect(result.startup.csdText).toContain('instr 2 ; reserved disk render end');
    expect(result.startup.csdText).toMatch(/;@blue-clip-targets 1\n/);
    expect(result.startup.csdText).not.toContain('event "e"');
    expect(result.startup.csdText).toMatch(/instr Bell[^\n]*\n[\s\S]*?blueSharedVoice/);
    expect(result.startup.midiInstrumentTargets).toEqual([
      { kind: 'orchestra', assignmentId: '1', runtimeInstrumentId: '1' },
      { kind: 'orchestra', assignmentId: 'Bell', runtimeInstrumentId: 'Bell' },
    ]);
  });

  it('keeps stable Track MIDI identities in both shared preparations and excludes dormant reservations', async () => {
    const data = createProjectWithInstrument();
    const local = new GenericInstrument();
    local.setText('aOut init 0\nblueMixerOut aOut');
    const dormant = new GenericInstrument();
    dormant.setText('aOut init 0\nblueMixerOut aOut');
    data.getArrangement().addInstrument(dormant, '2');
    data.getArrangement().updateAssignment('2', { enabled: false });
    const group = new TrackLayerGroup();
    data.getScore().push(group);
    const track = group.newLayerAt(0);
    track.setInstrument(local);
    const shared = prepareSharedScore(data, {
      liveOrchestra: { coldSources: true, coldTrackSources: true },
    });
    const stopped = await prepareSharedLiveOnly(data);
    const expected = data.toBlueLiveCSD().midiInstrumentTargets;
    expect(expected).toContainEqual(
      expect.objectContaining({
        kind: 'track',
        trackId: track.getUniqueId(),
      }),
    );
    for (const prepared of [shared, stopped]) {
      expect(prepared).toMatchObject({
        eligible: true,
        startup: { midiInstrumentTargets: expected },
        trackIds: [track.getUniqueId()],
      });
    }
  });

  it('accounts for ordinary shared helpers without exposing them as note targets', () => {
    const data = createProjectWithInstrument();
    for (const id of ['2', 'Pad']) {
      const synth = new BlueSynthBuilder();
      synth.setInstrumentText('aSignal init 0');
      synth.setAlwaysOnInstrumentText('aMonitor init 0');
      data.getArrangement().addInstrumentWithId(synth, id);
    }
    const score = new GenericScore();
    score.setScoreText('i1 0 1 440 0.5');
    (data.getScore()[0] as PolyObject)[0]!.push(score);
    for (const liveOrchestra of [undefined, { coldSources: true }] as const) {
      const prepared = prepareSharedScore(data, { liveOrchestra });
      if (!prepared.eligible) throw new Error(prepared.reason);
      expect(prepared.startup.liveOrchestra).toBeUndefined();
      expect(prepared.startup.liveOnlyAlwaysOnNotes).toEqual([
        'i3\t0.0\t-1',
        'i"Pad_alwaysOn"\t0.0\t-1',
      ]);
      expect(prepared.instrumentNumbers.has(3)).toBe(false);
      expect(prepared.startup.csdText).toMatch(/^;@blue-clip-targets 1 2$/m);
    }
    score.setScoreText('i3 0 1 440 0.5');
    expect(prepareSharedScore(data)).toMatchObject({
      eligible: false,
      reason: expect.stringContaining('enabled instrument'),
    });
  });

  it('keeps Live-only helpers clear of the private disk end marker for named targets', async () => {
    const data = createProjectWithInstrument();
    data.setRenderEndTime(8);
    for (const id of ['2', 'Pad']) {
      const synth = new BlueSynthBuilder();
      synth.setInstrumentText('aSignal init 0');
      synth.setAlwaysOnInstrumentText('aMonitor init 0');
      data.getArrangement().addInstrumentWithId(synth, id);
    }

    const prepared = await prepareSharedLiveOnly(data);
    expect(prepared.eligible).toBe(true);
    if (!prepared.eligible) return;
    const { csdText, liveOnlyAlwaysOnNotes, midiInstrumentTargets } = prepared.startup;
    expect(csdText).toContain('instr 3 ; reserved disk render end');
    expect(csdText.match(/\binstr 3\b/g)).toHaveLength(1);
    expect(liveOnlyAlwaysOnNotes).toEqual(['i4\t0.0\t-1', 'i"Pad_alwaysOn"\t0.0\t-1']);
    expect(midiInstrumentTargets).toMatchObject(
      ['1', '2', 'Pad'].map((assignmentId) => ({ kind: 'orchestra', assignmentId })),
    );
  });

  it('starts only compatibility infrastructure once and uses the ordinary realtime project settings', async () => {
    const data = createProjectWithInstrument();
    data.getProjectProperties().sampleRate = '88200';
    data.getProjectProperties().advancedSettings = '--omacro:fromProject=1';
    const live = data.getLiveData();
    live.setCommandLine('-odiscarded --omacro:fromLive=1');
    live.setCommandLineEnabled(true);
    live.setCommandLineOverride(true);
    live.setLiveCodeText('giSavedCode init 97');
    data.getGlobalOrcSco().setGlobalOrc('giStartup init 17');
    data.getGlobalOrcSco().setGlobalSco('f15 0 16 10 1\ni1 0 1 200 343\ns\nf63 0 16 10 1');
    const instr = new BlueSynthBuilder();
    instr.setInstrumentText('out 0');
    instr.setAlwaysOnInstrumentText('aMonitor oscili 0.25, 220\nblueMixerOut aMonitor');
    data.getArrangement().addInstrument(instr, '2');
    const score = new GenericScore();
    score.setScoreText('i1 0 1 401337 120');
    (data.getScore()[0] as PolyObject)[0]!.push(score);

    const before = data.saveToString();
    expect(prepareSharedScore(data).eligible).toBe(false);
    const prepared = await prepareSharedLiveOnly(data);
    expect(prepared).toMatchObject({ eligible: true, liveOnly: true, events: [], trackIds: [] });
    if (!prepared.eligible) return;
    const csd = prepared.startup.csdText;
    expect(csd).toMatch(/sr=88200/);
    expect(csd).toContain(';@blue-score-shared-v1');
    expect(csd).not.toMatch(
      /;@blue-score-shared-stock-v1|blueAllNotesOff|fromLive|giSavedCode|401337|200 343/,
    );
    expect(csd.match(/giStartup init 17/g)).toHaveLength(1);
    expect(csd.match(/f15 0 16 10 1/g)).toHaveLength(1);
    expect(csd).not.toContain('f63');
    const helpers = csd.match(/^i3[\t ]+0(?:\.0)?[\t ]+-1$/gm);
    expect(helpers).toHaveLength(1);
    expect(prepared.startup.liveOnlyAlwaysOnNotes).toEqual(helpers);
    expect(data.getProjectProperties().getRealtimeCsoundOptions()).toContain(
      '--omacro:fromProject=1',
    );
    expect(data.getProjectProperties().getRealtimeCsoundOptions()).not.toContain(
      '--omacro:fromLive=1',
    );
    expect(data.saveToString()).toBe(before);
  });
});
