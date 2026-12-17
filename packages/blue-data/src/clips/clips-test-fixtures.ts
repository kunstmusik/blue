import type { SharedScorePreparation } from '../score/runtime-score';
import type { ClipPlaybackPreparation } from './clip-playback';
import { BlueData } from '../blue-data';
import { Track } from '../score/track/track';
import { TrackLayerGroup } from '../score/track/track-layer-group';
import { AudioClip } from '../score/audio/audio-clip';
import { GenericScore } from '../sound-objects/generic-score';
import { Instance } from '../sound-objects/instance';
import { PianoRoll } from '../sound-objects/piano-roll';
import { PianoNote } from '../sound-objects/piano-roll/piano-note';
import { TimeDuration } from '../time/time-duration';
import { TimePosition } from '../time/time-position';

export function clipStartupFromScore(
  score: Extract<SharedScorePreparation, { eligible: true }>,
): Extract<ClipPlaybackPreparation, { eligible: true }> {
  if (score.tempo.length !== 1) throw new Error('Expected a constant tempo.');
  return { ...score, tempo: [score.tempo[0]], clips: [] };
}

export function clipFixture() {
  const data = new BlueData();
  const [group, other] = ['g1', 'g2'].map((id) => {
    const owner = new TrackLayerGroup();
    owner.setUniqueId(id);
    owner.setName('Band');
    const track = new Track();
    track.setName('Pulse');
    track.setUniqueId('t-' + id);
    owner.push(track);
    data.getScore().push(owner);
    return owner;
  });
  const roll = new PianoRoll();
  roll.setSubjectiveDuration(TimeDuration.beats(4));
  roll.addNote(new PianoNote());
  const audio = new AudioClip();
  audio.setAudioFile('samples/pulse.wav');
  audio.setSubjectiveDuration(TimeDuration.seconds(2));
  audio.setFileStartTime(0.125);
  audio.setNumChannels(2);
  audio.setAudioDuration(8);
  audio.setLooping(null, false);
  audio.setFadeIn(0.125);
  audio.setFadeOut(0.25);
  audio.setBackgroundColor(-16711936);
  const definition = new GenericScore();
  definition.setScoreText('  i1 0 1\n; keep this spacing  \n');
  data.getSoundObjectLibrary().addObject(definition);
  const instance = new Instance();
  instance.setSoundObject(definition);
  instance.setSubjectiveDuration(TimeDuration.beats(2));
  const malformed = new Instance();
  malformed.setSoundObject(new GenericScore());
  return { data, group: group!, other: other!, roll, audio, definition, instance, malformed };
}

export function authoredClipsFixture() {
  const fixture = clipFixture();
  const { data, instance } = fixture;
  instance.setStartTime(TimePosition.beats(0));
  const clips = data.getClips();
  clips.scenes.push(
    { id: 'empty', name: 'Empty', color: '#404040', cells: [] },
    {
      id: 'verse',
      name: 'Verse',
      color: '#536e91',
      cells: [
        { kind: 'stop', groupId: 'g2', trackId: 't-g2' },
        {
          kind: 'clip',
          groupId: 'g1',
          trackId: 't-g1',
          id: 'clip-a',
          mode: 'loop',
          item: instance,
        },
      ],
    },
  );
  return fixture;
}
