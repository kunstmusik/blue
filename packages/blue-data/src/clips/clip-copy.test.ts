import { describe, it, expect } from 'vite-plus/test';
import { clipFixture } from './clips-test-fixtures';
import { assertClipItem, copyClipItem } from './clip-copy';
import { AudioClip } from '../score/audio/audio-clip';
import { AudioFile } from '../sound-objects/audio-file';
import { PolyObject } from '../sound-objects/poly-object';
import { Instance } from '../sound-objects/instance';
import { PianoRoll } from '../sound-objects/piano-roll';
import { TimePosition } from '../time/time-position';
import { TimeDuration } from '../time/time-duration';

describe('clip admission and copying', () => {
  it('owns independent local copies with original durations, file metadata and library references', () => {
    const { data, roll, audio, instance, definition } = clipFixture();
    for (const source of [roll, audio, instance, definition]) {
      source.setStartTime(TimePosition.beats(9));
      const copy = copyClipItem(data, source);
      expect(copy).not.toBe(source);
      expect(copy.getStartTime().toBeats(data.getScore().getTimeContext())).toBe(0);
      expect(source.getStartTime().toBeats(data.getScore().getTimeContext())).toBe(9);
      expect(copy.getSubjectiveDuration()).toEqual(source.getSubjectiveDuration());
      copy.setName('Copy');
      expect(source.getName()).not.toBe('Copy');
      if (copy instanceof AudioClip)
        expect([copy.getAudioFile(), copy.getNumChannels(), copy.getFileStartTime()]).toEqual([
          'samples/pulse.wav',
          2,
          0.125,
        ]);
      if (copy instanceof AudioClip) {
        expect([
          copy.getAudioDuration(),
          copy.isLooping(),
          copy.getFadeIn(),
          copy.getFadeOut(),
          copy.getBackgroundColor(),
        ]).toEqual([8, false, 0.125, 0.25, -16711936]);
      }
      if (copy instanceof PianoRoll) {
        const note = copy.getNotes()[0]!;
        note.octave = 3;
        expect(roll.getNotes()[0]!.octave).toBe(8);
      }
      if (copy instanceof Instance) expect(copy.getSoundObject()).toBe(definition);
    }
  });
  it('rejects incompatible, unresolved and cyclic sources without generating material', () => {
    const { data, instance, audio, malformed, roll } = clipFixture();
    for (const item of [new AudioFile(), new PolyObject(), new Instance(), malformed]) {
      expect(() => assertClipItem(data, item)).toThrow();
    }
    audio.setAudioFile(' ');
    expect(() => assertClipItem(data, audio)).toThrow(/file/i);
    roll.setSubjectiveDuration(TimeDuration.beats(0));
    expect(() => assertClipItem(data, roll)).toThrow(/duration/i);
    data.getSoundObjectLibrary().addObject(instance);
    instance.setSoundObject(instance);
    expect(() => assertClipItem(data, instance)).toThrow(/cycl/i);
  });
  it('trials direct and indirect library replacements without modifying canonical references', () => {
    const { data, instance, definition, roll } = clipFixture();
    data.getSoundObjectLibrary().addObject(instance);
    const wrapper = new Instance();
    wrapper.setSoundObject(instance);
    expect(() => assertClipItem(data, wrapper, { previous: definition, next: roll })).not.toThrow();
    expect(() =>
      assertClipItem(data, wrapper, { previous: definition, next: new PolyObject() }),
    ).toThrow(/Track/);
    expect(() => assertClipItem(data, wrapper, { previous: definition, next: instance })).toThrow(
      /cyclic/,
    );
    expect(instance.getSoundObject()).toBe(definition);
  });
});
