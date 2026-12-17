import { describe, expect, it } from 'vite-plus/test';
import { BlueData } from './blue-data';
import { Arrangement } from './arrangement';
import { BlueSynthBuilder } from './instruments/blue-synth-builder';
import { GenericInstrument } from './instruments/generic-instrument';
import { prepareRuntimeScore } from './score/runtime-score';
import { GenericScore } from './sound-objects/generic-score';
import { PianoRoll } from './sound-objects/piano-roll';
import { PianoNote } from './sound-objects/piano-roll/piano-note';
import { PolyObject } from './sound-objects/poly-object';
import { TimeBehavior } from './sound-objects/time-behavior';
import { Track } from './score/track/track';
import { TrackLayerGroup } from './score/track/track-layer-group';
import { AudioClip } from './score/audio/audio-clip';
import { TimeDuration } from './time/time-duration';
import { TimePosition } from './time/time-position';
import { Channel } from './mixer/channel';

function extractScoreEvents(csd: string): string[] {
  const match = csd.match(/<CsScore>([\s\S]*?)<\/CsScore>/);
  if (!match) {
    return [];
  }

  return match[1]
    .split(/\r?\n/)
    .map((line) => line.trim())
    .filter((line) => line.startsWith('i'));
}

describe('BlueData scheduling parity', () => {
  it.each(['blueMixerOut limit(aL, -1, 1), aR, aC', 'blueMixerOut(limit(aL, -1, 1), aR, aC)'])(
    'routes multichannel always-on expressions: %s',
    (output) => {
      const data = new BlueData();
      data.getProjectProperties().channels = '3';
      data.getMixer().setPanningEnabled(false);
      const instrument = new BlueSynthBuilder();
      instrument.setInstrumentText('aout init 0\nblueMixerOut aout, aout, aout');
      instrument.setAlwaysOnInstrumentText(output);
      data.getArrangement().addInstrument(instrument, '1');
      const channel = new Channel();
      channel.setName('1');
      data.getMixer().getChannels().push(channel);

      const alwaysOn = data.toCSD().match(/\tinstr 2\s*;[^\n]*\n([\s\S]*?)\tendin/)?.[1];
      expect(alwaysOn).toMatch(/ga_bluemix_0_0\s*\+=\s*limit\(aL, -1, 1\)/);
      expect(alwaysOn).toMatch(/ga_bluemix_0_1\s*\+=\s*aR\s*\n/);
      expect(alwaysOn).toMatch(/ga_bluemix_0_2\s*\+=\s*aC\s*\n/);
    },
  );

  it.each([
    ['blueMixerOut aL, aR', true],
    ['blueMixerOut(aL, aR)', true],
    ['blueMixerOut aL, aR', false],
    ['blueMixerOut(aL, aR)', false],
  ])('routes always-on output to its source channel: %s (input: %s)', (output, hasInput) => {
    const data = new BlueData();
    const instrument = new BlueSynthBuilder();
    instrument.setInstrumentText('aout oscili 0.1, 440\nblueMixerOut aout, aout');
    instrument.setAlwaysOnInstrumentText(
      `${hasInput ? 'aL, aR blueMixerIn' : 'aL init 0\naR init 0'}\n${output}`,
    );
    data.getArrangement().addInstrument(instrument, '1');
    const channel = new Channel();
    channel.setName('1');
    data.getMixer().getChannels().push(channel);

    const csd = data.toCSD();
    const alwaysOn = csd.match(/\tinstr 2\s*;[^\n]*\n([\s\S]*?)\tendin/)?.[1];
    expect(alwaysOn).toBeDefined();
    if (hasInput) {
      expect(alwaysOn).toMatch(/aL\s*=\s*ga_bluemix_0_0/);
      expect(alwaysOn).toMatch(/aR\s*=\s*ga_bluemix_0_1/);
      expect(alwaysOn).toMatch(/ga_bluemix_0_0\s*=\s*aL/);
      expect(alwaysOn).toMatch(/ga_bluemix_0_1\s*=\s*aR/);
    } else {
      expect(alwaysOn).toMatch(/ga_bluemix_0_0\s*\+=\s*aL/);
      expect(alwaysOn).toMatch(/ga_bluemix_0_1\s*\+=\s*aR/);
    }
  });

  it('schedules a helper after numeric aliases and routes its named subchannel', () => {
    const data = new BlueData();
    const instrument = new BlueSynthBuilder();
    instrument.setAlwaysOnInstrumentText('blueMixerOut "Room", aL, aR');
    data.getArrangement().addInstrument(instrument, '2, 7');
    const room = new Channel();
    room.setName('Room');
    data.getMixer().getSubChannels().push(room);

    const csd = data.toCSD();
    expect(extractScoreEvents(csd).some((line) => line.startsWith('i8\t0'))).toBe(true);
    expect(data.toBlueLiveCSD().csdText).toContain('i8 0 36000');
    expect(csd).toMatch(/ga_bluesub_Room_0\s*\+=\s*aL/);
    expect(csd).toMatch(/ga_bluesub_Room_1\s*\+=\s*aR/);

    data.getMixer().setEnabled(false);
    expect(data.toCSD()).toMatch(/outc\s+aL,\s*aR/);
  });

  it('addresses a named alias list with one Always On target in both scores', () => {
    const data = new BlueData();
    const instrument = new BlueSynthBuilder();
    instrument.setInstrumentText('aMain init 0');
    instrument.setAlwaysOnInstrumentText('aExtra init 0');
    data.getArrangement().addInstrument(instrument, 'Pad, Bell');

    const standard = data.toCSD();
    expect(standard).toContain('instr Pad_alwaysOn');
    expect(extractScoreEvents(standard)).toContainEqual(
      expect.stringMatching(/^i"Pad_alwaysOn"\s+0/),
    );
    const live = data.toBlueLiveCSD().csdText;
    expect(live).toContain('instr Pad_alwaysOn');
    expect(live).toContain('i "Pad_alwaysOn" 0 36000');
  });

  it.each([
    ['Pad, Pad_alwaysOn', '', 'Pad_alwaysOn_1'],
    ['+Pad, Bell', 'Pad_alwaysOn, +Pad_alwaysOn_1', '+Pad_alwaysOn_2'],
    ['+ Pad, Bell', '+ Pad_alwaysOn, + Pad_alwaysOn_1', '+Pad_alwaysOn_2'],
  ])('avoids occupied Always On names for %s in both scores', (id, occupied, helper) => {
    const data = new BlueData();
    const instrument = new BlueSynthBuilder();
    instrument.setInstrumentText('aMain init 0');
    instrument.setAlwaysOnInstrumentText('aExtra init 0');
    data.getArrangement().addInstrument(instrument, id);
    if (occupied) {
      const other = new GenericInstrument();
      other.setText('aOther init 0');
      data.getArrangement().addInstrument(other, occupied);
    }

    for (const csd of [data.toCSD(), data.toBlueLiveCSD().csdText]) {
      expect(csd).toContain('instr ' + helper + '\t');
      const target = helper.replace(/^\+/, '');
      expect(extractScoreEvents(csd)).toContainEqual(
        expect.stringMatching(new RegExp('^i\\s*"' + target + '"\\s+0')),
      );
    }
  });

  it('schedules always-on instruments using source arrangement ids', () => {
    const data = new BlueData();

    const arrangement = new Arrangement();

    const numericAlwaysOn = new BlueSynthBuilder();
    numericAlwaysOn.setName('Numeric');
    numericAlwaysOn.setInstrumentText('aout oscili 0.1, 440\nblueMixerOut aout, aout');
    numericAlwaysOn.setAlwaysOnInstrumentText('aout oscili 0.05, 220\nblueMixerOut aout, aout');

    const namedAlwaysOn = new BlueSynthBuilder();
    namedAlwaysOn.setName('Named');
    namedAlwaysOn.setInstrumentText('aout oscili 0.1, 660\nblueMixerOut aout, aout');
    namedAlwaysOn.setAlwaysOnInstrumentText('aout oscili 0.05, 330\nblueMixerOut aout, aout');

    arrangement.addInstrument(numericAlwaysOn, '10');
    arrangement.addInstrument(namedAlwaysOn, 'PadBus');
    data.setArrangement(arrangement);

    const csd = data.toCSD();
    const scoreEvents = extractScoreEvents(csd);

    expect(scoreEvents.some((line) => line.startsWith('i11\t0'))).toBe(true);
    expect(scoreEvents.some((line) => line.startsWith('i"PadBus_alwaysOn"\t0'))).toBe(true);
    expect(prepareRuntimeScore(data)).toMatchObject({ eligible: false });
    expect(data.toCSD()).toBe(csd);
  });

  it('replaces audio-layer placeholder ids with compile-time instrument ids', () => {
    const data = new BlueData();
    data.getMixer().setPanningEnabled(false);

    const layer = new Track();
    const clip = new AudioClip();
    clip.setAudioFile('/tmp/kick.wav');
    clip.setStartTime(TimePosition.beats(0));
    clip.setSubjectiveDuration(TimeDuration.beats(2));
    clip.setLooping(null, false);
    layer.push(clip);

    const layerGroup = new TrackLayerGroup();
    layerGroup.push(layer);
    data.getScore().push(layerGroup);

    const channel = new Channel();
    channel.setName('Audio Layer');
    channel.setAssociation(layer.getUniqueId());
    data.getMixer().getChannels().push(channel);

    const csd = data.toCSD();
    const diskCsd = data.toDiskCSD();
    const xml = data.saveToString();
    const scoreEvents = extractScoreEvents(csd);

    expect(csd).toContain('blue_fade');
    expect(csd).not.toContain('INSTR_ID');
    expect(scoreEvents.some((line) => /^i\d+/.test(line))).toBe(true);
    expect(prepareRuntimeScore(data)).toMatchObject({ eligible: false });
    expect(data.saveToString()).toBe(xml);
    expect(data.toCSD()).toBe(csd);
    expect(data.toDiskCSD()).toBe(diskCsd);
  });

  it('rejects held/tied notes and named/string instruments without altering XML, history, or static CSD', () => {
    const data = new BlueData();
    const instrument = new GenericInstrument();
    instrument.setText('aout oscili p5, p4\nouts aout, aout');
    data.getArrangement().addInstrument(instrument, 'Lead');

    const heldScore = new GenericScore();
    heldScore.setScoreText('i "Lead" 0 -1 440 0.2\ni "Lead" 0 1 440 0.2');
    (data.getScore()[0] as PolyObject)[0]!.push(heldScore);

    const xml = data.saveToString();
    const historyXml = data.historyCopy().saveToString();
    const csd = data.toCSD();
    const diskCsd = data.toDiskCSD();

    expect(prepareRuntimeScore(data)).toMatchObject({ eligible: false });
    expect(data.saveToString()).toBe(xml);
    expect(data.historyCopy().saveToString()).toBe(historyXml);
    expect(data.toCSD()).toBe(csd);
    expect(data.toDiskCSD()).toBe(diskCsd);
    for (const marker of ['runtimeScore', 'preparedRevision', 'trigger', 'runtimeStatus']) {
      expect(data.saveToString()).not.toContain(marker);
      expect(data.historyCopy().saveToString()).not.toContain(marker);
    }
  });
  it('keeps startup infrastructure, static Score rendering and project XML independently reproducible', () => {
    const data = new BlueData();
    const track = new Track();
    const instrument = new GenericInstrument();
    instrument.setText('aout oscili p5, p4\nblueMixerOut aout, aout');
    track.setInstrument(instrument);
    const roll = new PianoRoll();
    roll.setTimeBehavior(TimeBehavior.NONE);
    const pianoNote = new PianoNote();
    pianoNote.initFields(roll.getFieldDefinitions());
    roll.addNote(pianoNote);
    track.push(roll);

    const group = new TrackLayerGroup();
    group.push(track);
    data.getScore().push(group);
    const channel = new Channel();
    channel.setName('Piano');
    channel.setAssociation(track.getUniqueId());
    data.getMixer().getChannels().push(channel);

    data.setRenderEndTime(2);
    data.getMixer().setExtraRenderTime(1.5);
    const realtime = data.toCSD();
    const offline = data.toDiskCSD();
    const before = data.saveToString();
    const runtime = prepareRuntimeScore(data);

    if (!runtime.eligible) throw new Error(runtime.reason);
    expect(runtime.events).toHaveLength(1);
    expect(runtime).toMatchObject({ endBeat: 2, tailSeconds: 1.5 });
    expect(extractScoreEvents(runtime.startup.csdText)).toEqual(['i"BlueMixer"\t0.0\t-1']);
    expect(runtime.startup.csdText).toContain('f 0 z');
    expect(runtime.startup.csdText).toContain(';@blue-score-host-v1');
    expect(runtime.startup.csdText).toMatch(/;@blue-score-voice \d+\n[\s\S]*?;@blue-score-end/);
    for (const text of [realtime, offline, before]) expect(text).not.toContain(';@blue-score-');
    expect(runtime.startup.mixerGateBindings?.gates[0]?.initial).toBe(1);
    expect(extractScoreEvents(realtime)).toContainEqual(expect.stringMatching(/^i1\s/));
    expect(extractScoreEvents(offline)).toContainEqual(expect.stringMatching(/^i1\s/));

    channel.setMuted(true);
    const muted = prepareRuntimeScore(data);
    if (!muted.eligible) throw new Error(muted.reason);
    expect(muted.events).toEqual(runtime.events);
    expect(muted.startup.mixerGateBindings?.gates[0]?.initial).toBe(0);
    expect(muted.startup.csdText).not.toBe(runtime.startup.csdText);
    expect(muted.startupDependencySignature).toBe(runtime.startupDependencySignature);
    channel.setMuted(false);
    expect(data.saveToString()).toBe(before);
    expect(data.toCSD()).toBe(realtime);
    expect(data.toDiskCSD()).toBe(offline);

    const reloaded = BlueData.loadFromString(before);
    expect(reloaded.saveToString()).toBe(before);
    expect(reloaded.toCSD()).toBe(realtime);
    expect(reloaded.toDiskCSD()).toBe(offline);
    const restored = prepareRuntimeScore(reloaded);
    if (!restored.eligible) throw new Error(restored.reason);
    expect(restored.events.map((event) => event.pfields)).toEqual(
      runtime.events.map((event) => event.pfields),
    );
  });
});
