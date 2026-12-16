import { describe, expect, it } from 'vite-plus/test';
import { BlueX7 } from './instruments/blue-x7';
import { BlueSynthBuilder } from './instruments/blue-synth-builder';
import { AudioClip } from './score/audio/audio-clip';
import { TrackLayerGroup } from './score/track/track-layer-group';
import { JavaScriptObject } from './sound-objects/javascript-object';
import type { TrackItem } from './score/track/track';
import { Channel } from './mixer/channel';
import { OpcodeDefinition } from './opcodes/opcode-definition';
import { createTrackFixture } from './score/track/track-test-fixtures';
import { LineObject } from './sound-objects/line-object';
import { Sound } from './sound-objects/sound';
import { Machine } from './sound-objects/machine';
import { TimeBehavior } from './sound-objects/time-behavior';
import { TimeDuration } from './time/time-duration';

describe('score-generated CSD resources', () => {
  it('compiles the same realtime and disk CSD with dormant scripts and offline media', async () => {
    const { data, track } = createTrackFixture({ includeClip: false });
    const group = data
      .getScore()
      .find((entry): entry is TrackLayerGroup => entry instanceof TrackLayerGroup)!;
    const before = data.toCSD();
    const realtime = data.toRealtimePlaybackCSD().csdText;
    const js = new JavaScriptObject();
    js.setJavaScriptCode('throw new Error("Do not execute a dormant clip")');
    const offline = new AudioClip();
    offline.setAudioFile('missing-dormant-audio.wav');
    for (const [index, item] of ([js, offline] satisfies TrackItem[]).entries()) {
      item.setSubjectiveDuration(TimeDuration.beats(2));
      const row = data.getClips().addScene();
      data.getClips().setCell(row.id, {
        kind: 'clip',
        id: `dormant-${index}`,
        groupId: group.getUniqueId(),
        trackId: track.getUniqueId(),
        mode: 'oneShot',
        item,
      });
    }
    expect(data.toCSD()).toBe(before);
    expect(await data.toCSDAsync()).toBe(before);
    expect(data.toRealtimePlaybackCSD().csdText).toBe(realtime);
  });
  it('collects conflicting hybrid UDOs and late tables while preserving Track, named send and direct outputs', async () => {
    const { data, track } = createTrackFixture({ includeClip: false, includeSoundObject: false });
    data.getMixer().setPanningEnabled(false);
    const strip = new Channel();
    strip.setName('Machine Track');
    strip.setAssociation(track.getUniqueId());
    data.getMixer().getChannels().push(strip);
    const bus = new Channel();
    bus.setName('Bus');
    data.getMixer().getSubChannels().push(bus);
    for (const multiplier of [0.2, 0.4]) {
      const machine = new Machine();
      machine.setOutputMode('BOTH');
      machine.setScoreMode('CSOUND_SCORE');
      machine.setTimeBehavior(TimeBehavior.NONE);
      machine.setSubjectiveDuration(TimeDuration.beats(2));
      machine.setNoteText('i<MACHINE_ID> 0 1\ni<MACHINE_ID> 1 1');
      const instrument = machine.getBlueSynthBuilder();
      instrument.setInstrumentText(
        'aout localTone\nblueMixerOut aout, aout\nblueMixerOut "Bus", aout, aout\nouts aout, aout',
      );
      const opcode = new OpcodeDefinition();
      opcode.setName('localTone');
      opcode.setOutTypes('a');
      opcode.setInTypes('0');
      opcode.setCode(`aout init ${multiplier}\nxout aout`);
      instrument.getOpcodeList().addOpcode(opcode);
      track.push(machine);
    }
    const line = new LineObject();
    line.setSubjectiveDuration(TimeDuration.beats(1));
    line.addLine({
      varName: 'lateTable',
      color: 0,
      points: [
        { x: 0, y: 0 },
        { x: 1, y: 1 },
      ],
    });
    track.push(line);
    const before = data.saveToString();
    const csd = data.toCSD();
    expect(await data.toCSDAsync()).toBe(csd);
    expect(csd).toMatch(/opcode localTone,/);
    expect(csd).toMatch(/opcode uniqueUDO\d+,/);
    expect(csd).toMatch(/aout uniqueUDO\d+/);
    expect(csd).toMatch(/ga_bluemix_0_0\s*\+=\s*aout/);
    expect(csd).toMatch(/ga_bluesub_Bus_0\s*\+=\s*aout/);
    expect(csd).toContain('outs aout, aout');
    expect(csd).toMatch(/^f\d+ 0 16384 -7 0 16384 1$/m);
    expect(data.saveToString()).toBe(before);
  });

  it('includes Sound UDOs and LineObject tables beside BlueX7 instruments', async () => {
    const { data, track } = createTrackFixture({ includeClip: false, includeSoundObject: false });
    data.getMixer().setPanningEnabled(false);
    data.getArrangement().addInstrument(new BlueX7(), '1');
    data.getGlobalOrcSco().setGlobalOrc('gi_reserved ftgen 1, 0, 1024, 10, 1');
    const sound = new Sound();
    sound.setSubjectiveDuration(TimeDuration.beats(1));
    const bsb = sound.getBlueSynthBuilder();
    bsb.setInstrumentText('aout embeddedTone\nblueMixerOut aout, aout');
    const opcode = new OpcodeDefinition();
    opcode.setName('embeddedTone');
    opcode.setOutTypes('a');
    opcode.setInTypes('0');
    opcode.setCode('aout oscili 0.1, 440\nxout aout');
    bsb.getOpcodeList().addOpcode(opcode);
    track.push(sound);
    const line = new LineObject();
    line.setSubjectiveDuration(TimeDuration.beats(1));
    line.addLine({
      varName: 'line',
      color: -8355712,
      points: [
        { x: 0, y: 0 },
        { x: 1, y: 1 },
      ],
    });
    track.push(line);
    const sourceXml = data.saveToString();

    for (const [sync, asyncRender] of [
      [data.toCSD(), await data.toCSDAsync()],
      [data.toDiskCSD(), await data.toDiskCSDAsync()],
    ]) {
      expect(asyncRender).toBe(sync);
      expect(sync).toMatch(/opcode embeddedTone,\s*a,\s*0/);
      expect(sync.match(/opcode embeddedTone,/g)).toHaveLength(1);
      const table = sync.match(/^f(\d+) 0 16384 -7 0 16384 1$/m);
      expect(table).not.toBeNull();
      expect(sync).toMatch(new RegExp(`^i3\\s+0\\.0\\s+1\\s+0\\s+1\\s+${table![1]}$`, 'm'));
      expect(Number(table![1])).toBeGreaterThan(1);
    }
    expect(data.saveToString()).toBe(sourceXml);
  });

  it('uses allocated Sound ids in global code and routes always-on code by Track association', async () => {
    const { data, track } = createTrackFixture({ includeClip: false, includeSoundObject: false });
    data.getMixer().setPanningEnabled(false);
    const channel = new Channel();
    channel.setName('Renamed strip');
    channel.setAssociation(track.getUniqueId());
    data.getMixer().getChannels().push(channel);
    for (let index = 0; index < 2; index++) {
      const sound = new Sound();
      sound.setSubjectiveDuration(TimeDuration.beats(1));
      const bsb: BlueSynthBuilder = sound.getBlueSynthBuilder();
      bsb.setInstrumentText('aout init 0\nblueMixerOut aout, aout');
      bsb.setGlobalOrc('gi_sound_<INSTR_NAME> init <INSTR_ID>');
      bsb.setGlobalSco('i<INSTR_ID> 0 1');
      bsb.setAlwaysOnInstrumentText('aL, aR blueMixerIn\nblueMixerOut aL, aR');
      track.push(sound);
    }
    const csd = data.toCSD();
    expect(await data.toCSDAsync()).toBe(csd);
    expect(csd).toContain('gi_sound_1 init 1');
    expect(csd).toContain('gi_sound_2 init 2');
    expect(csd).not.toContain(`gi_sound_${track.getUniqueId()}`);
    expect(csd).not.toContain('blueMixerIn');
    expect(csd.match(/aL = ga_bluemix_0_0/g)).toHaveLength(2);
    expect(csd.match(/ga_bluemix_0_0\s*=\s*aL/g)).toHaveLength(2);
    expect(csd).toMatch(/instr 3\s*;/);
    expect(csd).toMatch(/instr 4\s*;/);
  });
});
