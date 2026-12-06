import { describe, expect, it } from 'vite-plus/test';
import { BlueSynthBuilder } from '../instruments/blue-synth-builder';
import { BSBKnob } from '../instruments/blue-synth-builder/bsb-knob';
import { OpcodeDefinition } from '../opcodes/opcode-definition';
import { GenericInstrument } from '../instruments/generic-instrument';
import { AudioClip } from '../score/audio/audio-clip';
import { Channel } from '../mixer/channel';
import { AddProcessor } from '../note-processors/add-processor';
import { PythonObject } from '../sound-objects/python-object';
import { TimeBehavior } from '../sound-objects/time-behavior';
import { TempoPoint } from '../time/tempo-point';
import { TimeDuration } from '../time/time-duration';
import { TimePosition } from '../time/time-position';
import { copyClipItem } from './clip-copy';
import { prepareClipPlayback, type ClipPlaybackSelection } from './clip-playback';
import { clipFixture } from './clips-test-fixtures';

function fixture() {
  const { data, group, other, roll, audio, definition, instance } = clipFixture();
  const track = group[0]!;
  const instrument = new GenericInstrument();
  instrument.setText('aTone oscili p5, p4\nblueMixerOut aTone, aTone');
  track.setInstrument(instrument);

  const scene = data.getClips().addScene();
  const audioScene = data.getClips().addScene();
  const rollSelection = { sceneId: scene.id, clipId: 'roll' };
  const audioSelection = { sceneId: audioScene.id, clipId: 'audio' };
  const instanceSelection = { sceneId: scene.id, clipId: 'instance' };
  definition.setScoreText('i1 0 1 440 .25');
  roll.getNotes()[0]!.initFields(roll.getFieldDefinitions());
  roll.getNotes()[0]!.start = 0.25;
  roll.getNotes()[0]!.duration = 0.5;
  roll.setTimeBehavior(TimeBehavior.NONE);
  data.getClips().setCell(scene.id, {
    kind: 'clip',
    id: rollSelection.clipId,
    groupId: group.getUniqueId(),
    trackId: track.getUniqueId(),
    mode: 'loop',
    item: copyClipItem(data, roll),
  });
  data.getClips().setCell(audioScene.id, {
    kind: 'clip',
    id: audioSelection.clipId,
    groupId: group.getUniqueId(),
    trackId: track.getUniqueId(),
    mode: 'oneShot',
    item: copyClipItem(data, audio),
  });
  data.getClips().setCell(scene.id, {
    kind: 'clip',
    id: instanceSelection.clipId,
    groupId: other.getUniqueId(),
    trackId: other[0]!.getUniqueId(),
    mode: 'oneShot',
    item: copyClipItem(data, instance),
  });
  return {
    data,
    group,
    track,
    instrument,
    scene,
    rollSelection,
    audioSelection,
    instanceSelection,
  };
}

const playbackPath = '/Media/Töm "$1".wav';
const manifest = {
  observations: new Map([
    [
      'samples/pulse.wav',
      { filePath: playbackPath, status: 'verified', channels: 2, duration: 8 } as const,
    ],
  ]),
  playbackPaths: new Map([['samples/pulse.wav', playbackPath]]),
};

function prepared(data: ReturnType<typeof fixture>['data'], clips: ClipPlaybackSelection[]) {
  const result = prepareClipPlayback(data, clips, { layoutManifest: manifest });
  if (!result.eligible) throw new Error(result.reason);
  return result;
}

describe('portable Clips playback', () => {
  it('compiles the authored PianoRoll through its Track processors at local zero without Score playback', () => {
    const { data, track, rollSelection } = fixture();
    const add = new AddProcessor();
    add.setPfield('4');
    add.setVal('7');
    track.getNoteProcessorChain().addProcessor(add);
    const unreachable = new PythonObject();
    track.push(unreachable);
    data.getGlobalOrcSco().setGlobalSco('t 0 60');
    data.setRenderStartTime(12);
    data.setRenderEndTime(24);
    const before = data.saveAsXML().toString();

    const { clips, startup, tempo } = prepared(data, [rollSelection]);
    expect(tempo).toEqual([{ beat: 0, bpm: 60, linear: false }]);
    expect(clips).toMatchObject([
      {
        clipId: 'roll',
        durationBeats: 4,
        loop: true,
        events: [{ startBeat: 0.25, endBeat: 0.75 }],
      },
    ]);
    expect(clips[0]!.events[0]!.pfields).toEqual([1, 0.25, 0.5, expect.closeTo(268.625565, 5), 1]);
    expect(startup.csdText).toContain(';@blue-score-host-v1\n;@blue-score-clips-v2');
    expect(startup.csdText).not.toMatch(/^i\d/m);
    expect(data.saveAsXML().toString()).toBe(before);
  });

  it('keeps one startup and routing when selected clips and verified media change', () => {
    const { data, track, rollSelection, audioSelection, instanceSelection, instrument } = fixture();
    data.getArrangement().addInstrument(instrument, '1');
    const channel = new Channel();
    channel.setAssociation(track.getUniqueId());
    data.getMixer().getChannels().push(channel);
    const map = data.getScore().getTimeContext().getTempoMap();
    const beforeTempoChange = prepared(data, []).startupDependencySignature;
    map.setTempo(120);
    map.setEnabled(true);

    const empty = prepared(data, []);
    const audio = prepared(data, [audioSelection]);
    const music = prepared(data, [rollSelection, instanceSelection]);
    expect(audio.startupDependencySignature).toBe(empty.startupDependencySignature);
    expect(empty.startupDependencySignature).not.toBe(beforeTempoChange);
    expect(music.startup.csdText).toBe(audio.startup.csdText);
    expect(audio.startup.csdText).not.toContain(playbackPath);
    expect(audio.startup.csdText).toContain('iByte pindex iField');
    expect(audio.startup.csdText).toContain('ioffset = max(p6, p7 - p3)');
    expect(audio.clips[0]).toMatchObject({ durationBeats: 4, loop: false, audioReader: true });
    expect(music.clips[0]!.audioReader).toBeUndefined();
    const reader = audio.clips[0]!.events[0]!;
    expect(reader).toMatchObject({ startBeat: 0, endBeat: 4 });
    expect(reader.pfields.slice(4, 12)).toEqual([0.125, 0, 2, 0, 0.125, 0, 0.25, 0]);
    expect(reader.pfields[3]).toBe(reader.pfields.slice(12, -2).length);
    expect(new TextDecoder().decode(new Uint8Array(reader.pfields.slice(12, -2)))).toBe(
      playbackPath,
    );
    expect(reader.pfields.slice(-2)).toEqual([0, 1]);
    expect(music.clips[1]!.events[0]!.pfields).toEqual([1, 0, 2, 440, 0.25]);
  });

  it('rejects missing media, unavailable instruments, nonlocal notes and changing tempo with recoverable diagnostics', () => {
    const { data, track, scene, rollSelection, audioSelection, instanceSelection } = fixture();
    expect(prepareClipPlayback(data, [audioSelection])).toMatchObject({
      eligible: false,
      reason: expect.stringContaining('relink'),
    });
    expect(prepareClipPlayback(data, [instanceSelection])).toMatchObject({
      eligible: false,
      reason: expect.stringContaining('choose an enabled Arrangement instrument for p1'),
    });
    const cell = data.getClips().getCell(scene.id, 'g1', track.getUniqueId());
    if (cell?.kind !== 'clip' || !('getNotes' in cell.item))
      throw new Error('Expected a PianoRoll.');
    cell.item.getNotes()[0]!.start = 5;
    expect(prepareClipPlayback(data, [rollSelection])).toMatchObject({
      eligible: false,
      reason: expect.stringContaining('end within the clip'),
    });
    const tempo = data.getScore().getTimeContext().getTempoMap();
    tempo.addTempoPoint(new TempoPoint(TimePosition.beats(4), 100));
    tempo.setEnabled(true);
    expect(prepareClipPlayback(data, [rollSelection])).toEqual({
      eligible: false,
      reason: 'Use a constant project tempo for Clips playback.',
    });
  });

  it('rejects empty cycles and oversized internal repeats before playback', () => {
    const { data, scene, track, rollSelection } = fixture();
    const cell = data.getClips().getCell(scene.id, 'g1', track.getUniqueId());
    if (cell?.kind !== 'clip' || !('getNotes' in cell.item))
      throw new Error('Expected a PianoRoll.');
    cell.item.setTimeBehavior(TimeBehavior.REPEAT);
    cell.item.setRepeatPoint(TimeDuration.beats(1 / 1024));
    cell.item.setSubjectiveDuration(TimeDuration.beats(100));
    expect(prepareClipPlayback(data, [rollSelection])).toMatchObject({
      eligible: false,
      reason: expect.stringContaining('capacity'),
    });
    cell.item.removeNote(cell.item.getNotes()[0]!);
    expect(prepareClipPlayback(data, [rollSelection])).toMatchObject({
      eligible: false,
      reason: expect.stringContaining('Add at least one playable event'),
    });
    const silent = prepared(data, [{ ...rollSelection, allowEmptyCycle: true }]);
    expect(silent.clips[0]).toMatchObject({ loop: true, events: [] });
  });

  it('uses the same BlueSynthBuilder control, UDO and instrument dependencies as Blue Live', async () => {
    const { data, track, rollSelection } = fixture();
    const synth = new BlueSynthBuilder();
    const cutoff = new BSBKnob();
    cutoff.objectName = 'CUTOFF';
    cutoff.maximum = 16000;
    cutoff.value = 1400;
    synth.getGraphicInterface().getRootGroup().addChild(cutoff);
    synth.setInstrumentText(
      'asig = vco2(p5, p4)\nasig = zdf2pole(asig, <CUTOFF>, 0.5)\nblueMixerOut(Shape(asig), asig)',
    );
    synth.setGlobalOrc('giSynth init 2');
    synth.setGlobalSco('f 31 0 128 10 1');
    synth.setAlwaysOnInstrumentText('chnset 1, "synth-always-on"');
    track.setInstrument(synth);
    data.getTableSet().setTables('f 32 0 128 10 1');
    data.getGlobalOrcSco().setGlobalOrc('giProject init 1');
    const effect = new GenericInstrument();
    effect.setText('chnset 1, "room-active"');
    data.getArrangement().addInstrument(effect, 'Room');
    data.getGlobalOrcSco().setGlobalSco('f 33 0 128 10 1\ni "Room" 0 -1');
    const udo = new OpcodeDefinition();
    udo.setName('Shape');
    udo.setInTypes('a');
    udo.setOutTypes('a');
    udo.setCode('ain xin\nxout tanh(ain)');
    data.getOpcodeList().addOpcode(udo);
    const before = data.saveToString();
    const live = await data.toBlueLiveCSDAsync();
    const { startup, clips } = prepared(data, [rollSelection]);
    const parameter = startup.parameters?.find((p) => p.getName() === 'CUTOFF');
    const binding = parameter?.getCompilationVarName();
    expect(binding).toBeTruthy();
    expect(parameter?.getValue(0)).toBe(1400);
    for (const csd of [startup.csdText, live.csdText]) {
      for (const dependency of [
        'zdf2pole(asig, ' + binding + ', 0.5)',
        'xout tanh(ain)',
        'giProject init 1',
        'giSynth init 2',
        'f 32 0 128 10 1',
        'f 33 0 128 10 1',
        'i "Room" 0 -1',
        'chnset 1, "synth-always-on"',
      ]) {
        expect(csd).toContain(dependency);
      }
      expect(csd).not.toContain('<CUTOFF>');
    }
    expect(startup.csdText).toContain('f 31 0 128 10 1');
    const target = clips[0]!.events[0]!.pfields[0];
    expect(startup.csdText).toContain(`instr ${target}\t;untitled\nblueClipVoice p1`);
    expect(data.saveToString()).toBe(before);
  });

  it('keeps a raw numeric target distinct from a generated Track or file-reader number', () => {
    const { data, instanceSelection, audioSelection, instrument } = fixture();
    prepared(data, [audioSelection]);
    expect(prepareClipPlayback(data, [instanceSelection])).toMatchObject({
      eligible: false,
      reason: expect.stringContaining('enabled Arrangement instrument'),
    });
    data.getArrangement().addInstrument(instrument, '1');
    data.getArrangement().getArrangement()[0]!.enabled = false;
    expect(prepareClipPlayback(data, [instanceSelection])).toMatchObject({ eligible: false });
  });

  it('launches a Track and arrangement voice with a band-limited oscillator, note-duration envelope and mixer call', () => {
    const { data, track, instrument, rollSelection, instanceSelection } = fixture();
    const channel = new Channel();
    channel.setAssociation(track.getUniqueId());
    data.getMixer().getChannels().push(channel);
    instrument.setText(
      [
        '; lead voice',
        'aLead = vco2(p5, p4)',
        '',
        'aLead *= linen:a(.8, .005, p3, .04) ; fade at the note boundary',
        'blueMixerOut(aLead, aLead)',
      ].join('\n'),
    );
    track.setInstrument(instrument);
    data.getArrangement().addInstrument(instrument.deepCopy(), '1');
    const before = data.saveToString();
    const { clips, startup } = prepared(data, [rollSelection, instanceSelection]);
    expect(clips[0]!.events[0]!.pfields).toEqual([2, 0.25, 0.5, expect.any(Number), 1]);
    expect(clips[1]!.events[0]!.pfields[0]).toBe(1);
    expect(startup.csdText).toContain('aLead = vco2(p5, p4)');
    expect(startup.csdText).toContain('aLead *= linen:a(.8, .005, p3, .04)');
    expect(startup.csdText).toMatch(/ga_bluemix_\d+_0\s*\+=\s*aLead/i);
    expect(data.saveToString()).toBe(before);
  });

  it('leaves optional p-fields, named helpers and instrument diagnostics to Csound', () => {
    const { data, track, instrument, rollSelection } = fixture();
    const body = [
      'pset 0, 0, 0, 440, 0.25, 1200',
      'schedule "Helper", 0, p3',
      ';@blue-score-end',
      'asig = moogladder(oscili:a(p5, p4), p6, .4)',
      'outs asig, asig',
    ].join('\n');
    instrument.setText(body);
    track.setInstrument(instrument);
    const helper = new GenericInstrument();
    helper.setText('chnset 1, "helper-ran"');
    data.getArrangement().addInstrument(helper, 'Helper');
    const { startup, clips } = prepared(data, [rollSelection]);
    expect(startup.csdText).toContain(body);
    expect(startup.csdText).toContain('instr Helper');
    expect(clips[0]!.events[0]!.pfields).toHaveLength(5);
    instrument.setText('asig = undefinedOpcode(<UNBOUND>)');
    track.setInstrument(instrument);
    expect(prepared(data, [rollSelection]).startup.csdText).toContain('undefinedOpcode(<UNBOUND>)');
  });

  it('initializes controls at beat zero even when they have timeline automation', () => {
    const { data, rollSelection } = fixture();
    const gain = data.getMixer().getMaster().getLevelParameter();
    gain.setPoints([
      { time: 0, value: -6 },
      { time: 2, value: -3 },
    ]);
    gain.setAutomationEnabled(true);
    const { startup } = prepared(data, [rollSelection]);
    const level = startup.parameters?.find(
      (p) => p.getName() === gain.getName() && p.getValue(0) === -6,
    );
    expect(level?.getCompilationVarName()).toBeTruthy();
  });
});

it('dispatches a detached synced derivative from output zero and keeps compilation stable', () => {
  const { data, track, group, audioSelection } = fixture();
  const cell = data
    .getClips()
    .getCell(audioSelection.sceneId, group.getUniqueId(), track.getUniqueId());
  if (cell?.kind !== 'clip' || !(cell.item instanceof AudioClip))
    throw new Error('Expected AudioClip');
  const context = data.getScore().getTimeContext();
  cell.item.editTiming(context, { kind: 'fitBpm', bpm: 120, startSeconds: 2, endSeconds: 4 });
  data.getGlobalOrcSco().setGlobalSco('t 0 120');
  const original = data.saveToString();
  const prepare = (file: string) =>
    prepareClipPlayback(data, [audioSelection], {
      layoutManifest: manifest,
      preparedAudioByClipId: new Map([[audioSelection.clipId, file]]),
    });
  expect(prepareClipPlayback(data, [audioSelection], { layoutManifest: manifest })).toMatchObject({
    eligible: false,
    reason: expect.stringContaining('Prepare the original recording'),
  });
  const first = prepare('/private/one.wav');
  const second = prepare('/private/two.wav');
  if (!first.eligible || !second.eligible) throw new Error('Clip preparation was rejected');
  expect(first.startupDependencySignature).toBe(second.startupDependencySignature);
  expect(first.startup.csdText).toBe(second.startup.csdText);
  const fields = first.clips[0]!.events[0]!.pfields;
  expect(fields.slice(4, 12)).toEqual([0, 0, 2, 0, 0.125, 0, 0.25, 0]);
  expect(new TextDecoder().decode(Uint8Array.from(fields.slice(12, -2)))).toBe('/private/one.wav');
  expect(fields.slice(-2)).toEqual([0, 1]);
  expect(data.saveToString()).toBe(original);
});

it('streams legacy playback controls and applies them once when the same clip needs a derivative', () => {
  const { data, track, group, audioSelection } = fixture();
  const cell = data
    .getClips()
    .getCell(audioSelection.sceneId, group.getUniqueId(), track.getUniqueId());
  if (cell?.kind !== 'clip' || !(cell.item instanceof AudioClip))
    throw new Error('Expected AudioClip');
  cell.item.setGainDb(-3);
  cell.item.setInvertPolarity(true);
  cell.item.setChannelMode('right');
  cell.item.setFileStartTime(0.5);
  cell.item.setLooping(data.getScore().getTimeContext(), true);
  data.getGlobalOrcSco().setGlobalSco('t 0 120');
  const streamed = prepared(data, [audioSelection]);
  const streamedFields = streamed.clips[0]!.events[0]!.pfields;
  expect(streamedFields[4]).toBe(0.5);
  expect(streamedFields[11]).toBe(1);
  expect(streamedFields.slice(-2)).toEqual([3, expect.closeTo(-(10 ** (-3 / 20)), 10)]);

  cell.item.setReverse(true);
  expect(prepareClipPlayback(data, [audioSelection], { layoutManifest: manifest })).toMatchObject({
    eligible: false,
    reason: expect.stringContaining('Prepare the original recording'),
  });
  const ok = prepareClipPlayback(data, [audioSelection], {
    layoutManifest: manifest,
    preparedAudioByClipId: new Map([[audioSelection.clipId, '/private/processed.wav']]),
  });
  expect(ok.eligible).toBe(true);
  if (!ok.eligible) throw new Error(ok.reason);
  const fields = ok.clips[0]!.events[0]!.pfields;
  expect(fields[4]).toBe(0.5);
  expect(fields[11]).toBe(1);
  expect(fields.slice(-2)).toEqual([0, 1]);
  expect(ok.startup.csdText).toBe(streamed.startup.csdText);
});

it('keeps multibyte filenames and processing distinct at the launcher path limit', () => {
  const { data, track, group, audioSelection } = fixture();
  const cell = data
    .getClips()
    .getCell(audioSelection.sceneId, group.getUniqueId(), track.getUniqueId());
  if (cell?.kind !== 'clip' || !(cell.item instanceof AudioClip))
    throw new Error('Expected AudioClip');
  const path = '/' + 'é'.repeat(2047) + 'a';
  const layoutManifest = { ...manifest, playbackPaths: new Map([['samples/pulse.wav', path]]) };
  cell.item.setChannelMode('swap');
  cell.item.setTransposeSemitones(1);
  cell.item.setDetuneCents(-100);
  const streamed = prepareClipPlayback(data, [audioSelection], { layoutManifest });
  cell.item.setDetuneCents(-99);
  const derived = prepareClipPlayback(data, [audioSelection], {
    layoutManifest,
    preparedAudioByClipId: new Map([[audioSelection.clipId, path]]),
  });
  for (const [result, channelMode] of [
    [streamed, 4],
    [derived, 0],
  ] as const) {
    if (!result.eligible) throw new Error(result.reason);
    const fields = result.clips[0]!.events[0]!.pfields;
    expect(fields[3]).toBe(4096);
    expect(fields.length).toBe(4110);
    expect(new TextDecoder().decode(Uint8Array.from(fields.slice(12, -2)))).toBe(path);
    expect(fields.slice(-2)).toEqual([channelMode, 1]);
  }
});
