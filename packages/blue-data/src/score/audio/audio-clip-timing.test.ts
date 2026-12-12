import { describe, expect, it } from 'vite-plus/test';
import { Element } from '../../serialization/xml-reader';
import { AudioClip } from './audio-clip';
import { TimeBase } from '../../time/time-base';
import { TimeContext } from '../../time/time-context';
import { TimeDuration } from '../../time/time-duration';
import { TimePosition } from '../../time/time-position';

function audioFixture() {
  const context = new TimeContext();
  context.getTempoMap().setTempo(120);
  context.getTempoMap().setEnabled(true);
  const clip = new AudioClip();
  clip.setAudioDuration(8);
  clip.setFileStartTime(2);
  clip.setStartTime(TimePosition.beats(4));
  clip.setSubjectiveDuration(TimeDuration.seconds(2));
  clip.setLooping(null, false);
  return { clip, context };
}

describe('AudioClip source and project timing', () => {
  it('advances one half source second for a one-beat left trim at beat four and 120 BPM', () => {
    const { clip, context } = audioFixture();
    expect(clip.getResizeLeftLimits(context)).toEqual([-4, 4]);
    expect(clip.getResizeRightLimits(context)).toEqual([-4, 8]);
    clip.resizeLeft(context, 5);
    expect(clip.getFileStartTime()).toBe(2.5);
    expect(clip.getSubjectiveDuration().getTimeBase()).toBe(TimeBase.SECONDS);
    expect(clip.getSubjectiveDuration().toSeconds(context)).toBe(1.5);
  });

  it('fits by beats or BPM using one calibration and retains it in Original', () => {
    const { clip, context } = audioFixture();
    const byBpm = AudioClip.copyFrom(clip);
    clip.editTiming(context, { kind: 'fitBeats', beats: 4, startSeconds: 2, endSeconds: 4 });
    byBpm.editTiming(context, { kind: 'fitBpm', bpm: 120, startSeconds: 2, endSeconds: 4 });
    expect(clip.saveAsXML().toXml()).toBe(byBpm.saveAsXML().toXml());
    clip.editTiming(context, { kind: 'mode', mode: 'original' });
    expect(clip.getExcerpt()).toEqual({ mode: 'original', endSeconds: 4, sourceBpm: 120 });
    expect(clip.getSubjectiveDuration().getTimeBase()).toBe(TimeBase.SECONDS);
    clip.editTiming(context, { kind: 'mode', mode: 'sync' });
    expect(clip.saveAsXML().toXml()).toBe(byBpm.saveAsXML().toXml());
  });

  it('trims and slips at the authored rate and refuses invalid edits atomically', () => {
    const { clip, context } = audioFixture();
    clip.editTiming(context, { kind: 'fitBeats', beats: 6, startSeconds: 2, endSeconds: 4 });
    clip.resizeLeft(context, 5.5);
    clip.resizeRight(context, 8.5);
    clip.editTiming(context, { kind: 'slip', startSeconds: 3 });
    const saved = clip.saveAsXML().toXml();
    expect(clip.getExcerpt()).toEqual({ mode: 'sync', endSeconds: 4, sourceBpm: 180 });
    expect(clip.getSubjectiveDuration().toBeats(context)).toBe(3);
    for (const startSeconds of [NaN, Infinity, -1, 7.00000001]) {
      expect(() => clip.editTiming(context, { kind: 'slip', startSeconds })).toThrow();
      expect(clip.saveAsXML().toXml()).toBe(saved);
    }
    clip.editTiming(context, { kind: 'slip', startSeconds: 7 });
    expect(clip.getExcerpt()?.endSeconds).toBe(8);
  });

  it('supports repitch mode with the same beat calibration and preserves processing through copy and XML', () => {
    const { clip, context } = audioFixture();
    clip.editTiming(context, {
      kind: 'fitBpm',
      bpm: 120,
      startSeconds: 2,
      endSeconds: 4,
      mode: 'repitch',
    });
    expect(clip.getExcerpt()).toEqual({ mode: 'repitch', endSeconds: 4, sourceBpm: 120 });
    expect(clip.getSubjectiveDuration().getTimeBase()).toBe(TimeBase.BEATS);
    expect(clip.getSubjectiveDuration().toBeats(context)).toBe(4);
    expect(clip.getTimelineDurationBeats(context)).toBe(4);
    clip.resizeRight(context, 7);
    expect(clip.getExcerpt()).toEqual({ mode: 'repitch', endSeconds: 3.5, sourceBpm: 120 });
    clip.editTiming(context, { kind: 'mode', mode: 'sync' });
    expect(clip.getExcerpt()?.mode).toBe('sync');
    clip.editTiming(context, { kind: 'mode', mode: 'repitch' });

    clip.setGainDb(-6.5);
    clip.setTransposeSemitones(5);
    clip.setDetuneCents(-25);
    clip.setReverse(true);
    clip.setInvertPolarity(true);
    clip.setChannelMode('swap');
    expect(clip.hasNonDefaultProcessing()).toBe(true);
    expect(clip.getPitchRatio()).toBeCloseTo(2 ** (4.75 / 12), 10);

    const copy = AudioClip.copyFrom(clip);
    const saved = copy.saveAsXML();
    expect(saved.getElement('audioTiming')?.getAttribute('mode')).toBe('repitch');
    expect(saved.getElement('audioProcessing')?.getAttribute('gainDb')).toBe('-6.5');
    const loaded = AudioClip.loadFromXML(Element.parse(saved.toXml()));
    expect(loaded.getExcerpt()).toEqual({ mode: 'repitch', endSeconds: 3.5, sourceBpm: 120 });
    expect(loaded.getGainDb()).toBe(-6.5);
    expect(loaded.getTransposeSemitones()).toBe(5);
    expect(loaded.getDetuneCents()).toBe(-25);
    expect(loaded.isReverse()).toBe(true);
    expect(loaded.isInvertPolarity()).toBe(true);
    expect(loaded.getChannelMode()).toBe('swap');
  });

  it('rejects out-of-range audio processing values cleanly', () => {
    const clip = new AudioClip();
    expect(() => clip.setGainDb(25)).toThrow(RangeError);
    expect(() => clip.setGainDb(-49)).toThrow(RangeError);
    expect(() => clip.setTransposeSemitones(1.5)).toThrow(RangeError);
    expect(() => clip.setTransposeSemitones(49)).toThrow(RangeError);
    expect(() => clip.setDetuneCents(101)).toThrow(RangeError);
    expect(() => clip.setChannelMode('quad' as unknown as 'stereo')).toThrow(RangeError);
    expect(clip.hasNonDefaultProcessing()).toBe(false);
  });
});
