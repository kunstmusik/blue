import { Parameter } from '../automation/parameter';
import { BlueData } from '../blue-data';
import { GenericInstrument } from '../instruments/generic-instrument';
import { Channel } from '../mixer/channel';
import { Effect } from '../mixer/effect';
import { Send } from '../mixer/send';
import { AudioClip } from '../score/audio/audio-clip';
import { Track } from '../score/track/track';
import { TrackLayerGroup } from '../score/track/track-layer-group';
import { Instance } from '../sound-objects/instance';
import { PianoRoll } from '../sound-objects/piano-roll';
import { PianoNote } from '../sound-objects/piano-roll/piano-note';
import type { PolyObject } from '../sound-objects/poly-object';
import { TimeBehavior } from '../sound-objects/time-behavior';
import { CurveType } from '../time/curve-type';
import { TimeDuration } from '../time/time-duration';
import { buildWavBytes } from './audio-fixtures';

const sampleRateDefault = 48000;
const projectBeats = 32;
const stemSeconds = 16;
type FixtureNote = readonly [start: number, duration: number, hz: number, amplitude: number];

function phrase(
  name: string,
  target: string,
  beats: number,
  notes: readonly FixtureNote[],
): PianoRoll {
  const roll = new PianoRoll();
  roll.setName(name);
  roll.setInstrumentId(target);
  roll.setTimeBehavior(TimeBehavior.NONE);
  roll.setSubjectiveDuration(TimeDuration.beats(beats));
  for (const [start, duration, hz, amplitude] of notes) {
    const note = new PianoNote();
    note.start = start;
    note.duration = duration;
    note.initFields(roll.getFieldDefinitions());
    note.setNoteTemplate(`i <INSTR_ID> <START> <DUR> ${hz} ${amplitude}`);
    roll.addNote(note);
  }
  return roll;
}

function addTrack(group: TrackLayerGroup, name: string, id: string): Track {
  const track = new Track();
  track.setName(name);
  track.setUniqueId(id);
  group.push(track);
  return track;
}

function identifyChannelParameters(channel: Channel, id: string): void {
  channel.getLevelParameter().setUniqueId(`fixture-${id}-level`);
  channel.getPanParameter().setUniqueId(`fixture-${id}-pan`);
  channel.getPanWidthParameter().setUniqueId(`fixture-${id}-width`);
  channel.getDualPanLeftParameter().setUniqueId(`fixture-${id}-left`);
  channel.getDualPanRightParameter().setUniqueId(`fixture-${id}-right`);
}

function addMixerChannel(data: BlueData, name: string, association: string): Channel {
  const channel = new Channel();
  channel.setName(name);
  channel.setAssociation(association);
  identifyChannelParameters(channel, association);
  data.getMixer().getChannels().push(channel);
  return channel;
}

/** Creates a fresh eight-bar authored project. Supply the original WAV path to include the stem. */
export function createSharedPlaybackProject({
  sampleRate = sampleRateDefault,
  stemPath,
}: { sampleRate?: 44100 | 48000; stemPath?: string } = {}) {
  const data = new BlueData();
  const properties = data.getProjectProperties();
  properties.title = 'Shared Playback Fixture';
  properties.sampleRate = properties.diskSampleRate = String(sampleRate);
  properties.ksmps = properties.diskKsmps = '64';
  properties.channels = properties.diskChannels = '2';
  properties.useZeroDbFS = properties.diskUseZeroDbFS = true;
  properties.zeroDbFS = properties.diskZeroDbFS = '1';
  properties.diskAlwaysRenderEntireProject = false;

  const tempo = data.getScore().getTimeContext().getTempoMap();
  tempo.setTempoPoint(0, 0, 120, CurveType.CONSTANT);
  tempo.setEnabled(true);

  for (const [id, name] of [
    ['1', 'Shared Bass and Drum Voice'],
    ['32', 'Independent Chime Voice'],
  ] as const) {
    const instrument = new GenericInstrument();
    instrument.setName(name);
    // Authored p1, p2 and p3 each leave a distinct trace in the resulting tone.
    instrument.setText(
      'aEnv linsegr 0, 0.006, 1, 0.18, 0\n' +
        'aTone oscili p5 * aEnv, p4 + p1 * 0.125 + p2 * 0.25 + p3\n' +
        'blueMixerOut aTone, aTone * 0.58',
    );
    data.getArrangement().addInstrument(instrument, id);
    const channel = addMixerChannel(data, id, id);
    if (id === '1') {
      const send = new Send();
      send.setSendChannel('Shared Reverb');
      send.setLevel(0.5);
      send.getLevelParameter().setUniqueId('fixture-reverb-send');
      channel.getPostEffects().push(send);
    }
  }

  const mixer = data.getMixer();
  mixer.setEnabled(true);
  mixer.setPanningEnabled(false);
  mixer.setExtraRenderTime(4); // Four score beats keep the ordinary Disk mixer alive for two seconds.
  identifyChannelParameters(mixer.getMaster(), 'master');
  const reverb = new Effect();
  reverb.setName('Shared Stereo Reverb');
  reverb.setCode(
    'aWetL, aWetR reverbsc ain1, ain2, 0.78, 6400\n' +
      'aout1 = aWetL * <wet>\n' +
      'aout2 = aWetR * <wet>',
  );
  const wet = new Parameter();
  wet.setUniqueId('fixture-reverb-wet');
  wet.setName('wet');
  wet.setAutomationEnabled(true);
  wet.addPoint(0, 0.15);
  wet.addPoint(12, 0.4);
  wet.addPoint(24, 0.22);
  wet.addPoint(32, 0.32);
  reverb.addParameter(wet);
  const reverbBus = new Channel();
  reverbBus.setName('Shared Reverb');
  identifyChannelParameters(reverbBus, 'reverb');
  reverbBus.getPreEffects().push(reverb);
  mixer.getSubChannels().push(reverbBus);

  const group = new TrackLayerGroup();
  group.setName('Shared Playback');
  group.setUniqueId('fixture-tracks');
  data.getScore().push(group);

  const launchBeat = 16;
  const returnBeat = 24;
  const bass = addTrack(group, 'Bass', 'fixture-bass');
  const drums = addTrack(group, 'Drums', 'fixture-drums');
  const bassNotes: FixtureNote[] = [];
  const drumNotes: FixtureNote[] = [];
  for (let beat = 0; beat < projectBeats; beat += 4) {
    bassNotes.push([beat, 0.75, 55 + beat, 0.14], [beat + 2.375, 0.5, 73 + beat, 0.09]);
    drumNotes.push([beat, 0.125, 104, 0.19], [beat + 2, 0.1875, 143, 0.12]);
  }
  bassNotes.push(
    [15, 4, 62, 0.1],
    [launchBeat - 0.0002, 0.25, 87, 0.075],
    [launchBeat + 0.0002, 0.375, 91, 0.075],
    [returnBeat - 0.0002, 0.25, 92, 0.075],
    [returnBeat + 0.0002, 0.375, 97, 0.075],
  );
  drumNotes.push([15.5, 2, 119, 0.075], [31.5, 0.5, 149, 0.12]);
  bass.push(phrase('Written Bass', '1.125', projectBeats, bassNotes));
  drums.push(phrase('Written Drums', '1.125', projectBeats, drumNotes));

  const scoreOnly = data.getScore()[0] as PolyObject;
  scoreOnly[0]!.push(
    phrase('Unscoped Chime', '32', projectBeats, [
      [1.125, 0.625, 293, 0.08],
      [14, 12, 181, 0.04],
      [30.75, 1.25, 277, 0.075],
    ]),
  );

  const bassFill = phrase('Bass Fill', '1.125', 8, [
    [0, 0.75, 107, 0.15],
    [0, 0.375, 167, 0.06],
    [1.375, 0.5, 113, 0.13],
    [4, 4, 83, 0.095],
  ]);
  const bassFillDefinitionId = data.getSoundObjectLibrary().addObject(bassFill);
  const clip = new Instance();
  clip.setSoundObject(bassFill);
  clip.setLibraryId(bassFillDefinitionId);
  clip.setSubjectiveDuration(TimeDuration.beats(8));
  clip.setTimeBehavior(TimeBehavior.NONE);
  const clips = data.getClips();
  clips.launchQuantization = '1 bar';
  const sceneId = 'fixture-scene';
  const bassFillClipId = 'fixture-bass-fill';
  clips.scenes.push({ id: sceneId, name: 'Fill', color: '#536e91', cells: [] });
  clips.setCell(sceneId, {
    kind: 'clip',
    id: bassFillClipId,
    groupId: group.getUniqueId(),
    trackId: bass.getUniqueId(),
    mode: 'loop',
    item: clip,
  });

  const stem = stemPath ? addTrack(group, 'Stereo Stem', 'fixture-stem') : undefined;
  if (stem && stemPath) {
    const audio = new AudioClip();
    audio.setName('Stereo Beat Markers');
    audio.setAudioFile(stemPath);
    audio.setAudioDuration(stemSeconds);
    audio.setNumChannels(2);
    audio.setSubjectiveDuration(TimeDuration.beats(projectBeats));
    audio.setFadeIn(1);
    audio.setFadeOut(6);
    audio.setLooping(null, false);
    stem.push(audio);
    addMixerChannel(data, stem.getName(), stem.getUniqueId());
  }

  return {
    data,
    groupId: group.getUniqueId(),
    bassTrackId: bass.getUniqueId(),
    drumsTrackId: drums.getUniqueId(),
    stemTrackId: stem?.getUniqueId(),
    sceneId,
    bassFillClipId,
    bassFillDefinitionId,
    launchBeat,
    returnBeat,
  };
}

/** Generates the original sixteen-second PCM16 stereo stem. The caller owns file creation. */
export function createSharedPlaybackStemWav(sampleRate = sampleRateDefault): Uint8Array {
  const frames = sampleRate * stemSeconds;
  const bytes = buildWavBytes(2, sampleRate, 16, frames);
  const view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
  const beatFrames = sampleRate / 2;
  for (let frame = 0; frame < frames; frame++) {
    const beat = Math.floor(frame / beatFrames);
    const withinBeat = frame % beatFrames;
    // Distinct pitched pulses identify both channel order and position after a mid-stem entry.
    const leftPulse = withinBeat < beatFrames / 4 ? 2 + (beat % 4) : 1;
    const rightPulse = withinBeat >= beatFrames / 2 ? 2 + Math.floor(beat / 4) : 1;
    const left = (32 - Math.abs((frame % 128) - 64)) * leftPulse * 19;
    const right = (21 - Math.abs((frame % 84) - 42)) * rightPulse * -23;
    view.setInt16(44 + frame * 4, left, true);
    view.setInt16(46 + frame * 4, right, true);
  }
  return bytes;
}
