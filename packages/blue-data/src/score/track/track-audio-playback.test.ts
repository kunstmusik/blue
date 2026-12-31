import { describe, expect, it } from 'vite-plus/test';
import { Channel } from '../../mixer/channel';
import { BlueData } from '../../blue-data';
import { prepareClipPlacement } from '../../clips/scene-placement';
import { CompileData } from '../../compile-data';
import { Mixer } from '../../mixer/mixer';
import { AudioClip } from '../audio/audio-clip';
import { TimeDuration } from '../../time/time-duration';
import { TimePosition } from '../../time/time-position';
import { TimeContext } from '../../time/time-context';
import { CurveType } from '../../time/curve-type';
import {
  generateTrackAudioPlaybackNotes,
  prepareClipAudioReaders,
  registerPreparedClipAudio,
} from './track-audio-playback';
import { sharedPlaybackCompilations } from '../runtime-score-provenance';
import { TrackLayerGroup } from './track-layer-group';
import { createAudioLayoutManifest, AudioLayoutCompileError } from '../audio/audio-layout';
import { getAudioClipRenderedEntry } from '../audio/audio-clip-timing';

function makeClip(path = '/fixtures/test.wav'): AudioClip {
  const clip = new AudioClip();
  clip.setAudioFile(path);
  clip.setStartTime(TimePosition.beats(0));
  clip.setSubjectiveDuration(TimeDuration.beats(1));
  return clip;
}

describe('shared reader output entry', () => {
  it.each([44_100, 48_000])(
    'uses authored fade phase and native output frames at %s Hz',
    (rate) => {
      expect(
        getAudioClipRenderedEntry({
          outputSampleRate: rate,
          durationSeconds: 4,
          enteredSeconds: 1.5,
        }),
      ).toEqual({
        renderedStart: 0,
        renderedEnd: rate * 4,
        entryFrame: rate * 1.5,
        remainingFrames: rate * 2.5,
        fadePhaseSeconds: 1.5,
      });
      expect(
        getAudioClipRenderedEntry({
          outputSampleRate: rate,
          durationSeconds: 4,
          enteredSeconds: 4,
        }),
      ).toBeNull();
      expect(
        getAudioClipRenderedEntry({
          outputSampleRate: rate,
          durationSeconds: 4,
          enteredSeconds: 4 - 1 / rate,
        })?.remainingFrames,
      ).toBe(1);
    },
  );

  it('keeps the authored entry when a selected end shortens the audible reader', () => {
    const clip = makeClip('/audio/stem.wav');
    clip.setSubjectiveDuration(TimeDuration.beats(16));
    clip.setFileStartTime(0.125);
    clip.setFadeIn(2);
    clip.setFadeOut(1);
    clip.setLooping(null, false);
    const context = new TimeContext();
    const compileData = new CompileData();
    const filename = clip.getAudioFile();
    compileData.setAudioLayoutManifest({
      ...createAudioLayoutManifest([
        [filename, { filePath: filename, status: 'verified', channels: 2, sampleRate: 44_100 }],
      ]),
      playbackPaths: new Map([[filename, filename]]),
    });
    sharedPlaybackCompilations.add(compileData);
    prepareClipAudioReaders(compileData, ['track'], context, 0.5);
    const notes = generateTrackAudioPlaybackNotes('track', [clip], context, compileData, 4, 8);
    const reader = notes.getNote(0);
    expect(reader.getSubjectiveDuration()).toBe(4);
    expect(reader.getPField(5)).toBe('0.125');
    expect(reader.getPField(6)).toBe('2');
    expect(reader.getPField(7)).toBe('8');
    const orchestra = getInstrumentText(compileData, reader.getPField(1)!);
    expect(orchestra).toContain('ioffset = p6');
    expect(compileData.getGlobalOrc()).toContain(
      ';@blue-shared-prepared-readers ' + reader.getPField(1) + '\n',
    );
    expect(orchestra).toMatch(
      /ifileStart = istart \+ ioffset\s+ichannels blueSharedReaderInfo ifileStart, iwrap/,
    );
    expect(orchestra).toMatch(/a0, a1 blueSharedReader ifileStart, iwrap\s+a0 \*= iClipGain/);
    expect(orchestra).toMatch(
      /a0, a1 blueSharedReader ifileStart, iwrap\s+a0, a1 BlueAudioClipCondition/,
    );
    expect(orchestra).not.toMatch(/diskin2|filenchnls|Saudio_file/);

    const standalone = new CompileData();
    standalone.setAudioLayoutManifest(compileData.getAudioLayoutManifest());
    prepareClipAudioReaders(standalone, ['track'], context, 0.5);
    const standaloneNote = generateTrackAudioPlaybackNotes(
      'track',
      [clip],
      context,
      standalone,
      4,
      8,
    ).getNote(0);
    const standaloneOrchestra = getInstrumentText(standalone, standaloneNote.getPField(1)!);
    expect(standaloneOrchestra).toContain('ioffset = max(p6, p7 - p3)');
    expect(standaloneOrchestra).toContain('diskin2 Saudio_file, 1, ifileStart, iwrap');
    expect(standaloneOrchestra).not.toContain('blueSharedReader');
    expect(standalone.getGlobalOrc()).not.toContain(';@blue-shared-prepared-readers');
  });

  it.each([
    { mode: 'original', channels: 1, reverse: false },
    { mode: 'sync', channels: 2, reverse: true },
    { mode: 'repitch', channels: 1, reverse: true },
  ] as const)(
    'keeps the $mode crop and fade phase at cursor, Return, seek and wrap',
    ({ mode, channels, reverse }) => {
      const filename = '/audio/beat-markers.wav';
      const clip = makeClip(filename);
      clip.setAudioDuration(5);
      clip.setNumChannels(channels);
      const context = new TimeContext();
      context.getTempoMap().setTempoPoint(0, 0, 120, CurveType.CONSTANT);
      context.getTempoMap().setEnabled(true);
      clip.editTiming(
        context,
        mode === 'original'
          ? { kind: 'excerpt', startSeconds: 0.5, endSeconds: 4.5 }
          : { kind: 'fitBpm', startSeconds: 0.5, endSeconds: 4.5, bpm: 120, mode },
      );
      clip.setReverse(reverse);
      clip.setFadeIn(1.25);
      clip.setFadeOut(0.75);
      const compileData = new CompileData();
      compileData.setAudioLayoutManifest({
        ...createAudioLayoutManifest([
          [
            filename,
            {
              filePath: filename,
              status: 'verified',
              channels,
              sampleRate: 44_100,
              frameCount: 220_500,
            },
          ],
        ]),
        playbackPaths: new Map([[filename, filename]]),
      });
      sharedPlaybackCompilations.add(compileData);
      prepareClipAudioReaders(compileData, ['track'], context, 0.5);
      if (mode !== 'original')
        registerPreparedClipAudio(compileData, clip, '/cache/prepared-pass.wav');
      for (const [beat, enteredSeconds] of [
        [2, 1],
        [4, 2],
        [0, 0],
      ] as const) {
        const notes = generateTrackAudioPlaybackNotes(
          'track',
          [clip],
          context,
          compileData,
          beat,
          beat + 1,
        );
        expect(notes).toHaveLength(1);
        const note = notes.getNote(0);
        expect(note.getPField(5)).toBe(mode === 'original' ? '0.5' : '0');
        expect(note.getPField(6)).toBe(String(enteredSeconds));
        expect(note.getPField(7)).toBe('4');
        expect(note.getPField(9)).toBe('1.25');
        expect(note.getPField(11)).toBe('0.75');
      }
      expect(
        generateTrackAudioPlaybackNotes('track', [clip], context, compileData, 8, 9),
      ).toHaveLength(0);
    },
  );
});

function getInstrumentText(compileData: CompileData, noteInstrumentId: string): string {
  const instrument = compileData.getArrangement().getInstrumentById(noteInstrumentId);
  expect(instrument).toBeDefined();
  return instrument!.generateInstrument();
}

describe('track-audio-playback with panning context (T013, T017, T020)', () => {
  it('quotes the file for full and prefix placements and preserves their remaining score fields', () => {
    const data = new BlueData();
    const group = new TrackLayerGroup();
    const track = group.newLayerAt(0);
    data.getScore().push(group);
    const item = makeClip('media/Kick $Take "Room".wav');
    item.setSubjectiveDuration(TimeDuration.beats(3));
    item.setFileStartTime(0.625);
    const row = data.getClips().addScene();
    data.getClips().setCell(row.id, {
      kind: 'clip',
      id: 'audio',
      groupId: group.getUniqueId(),
      trackId: track.getUniqueId(),
      mode: 'loop',
      item,
    });
    const { placements } = prepareClipPlacement(data, {
      sceneId: row.id,
      startBeat: 8,
      durationBeats: 4,
    });
    const context = data.getScore().getTimeContext();
    const notes = generateTrackAudioPlaybackNotes(
      track.getUniqueId(),
      placements.map(({ item }) => item as AudioClip),
      context,
      new CompileData(),
      8,
      12,
    );
    expect(notes).toHaveLength(2);
    const whole = notes.getNote(0);
    const prefix = notes.getNote(1);
    expect(prefix.getStartTime()).toBe(3);
    expect(prefix.getSubjectiveDuration()).toBe(1);
    const fileField = '"media/Kick \\$Take \\"Room\\".wav"';
    expect(whole.toScoreText()).toContain(fileField + '\t0.625\t0\t3\t0\t0\t0\t0\t1');
    expect(prefix.toScoreText()).toContain(fileField + '\t0.625\t0\t1\t0\t0\t0\t0\t1');
  });

  it('quotes an ordinary Track item and keeps its file and render-window offsets separate', () => {
    const clip = makeClip('media\\Tom "Room".wav');
    const compileData = new CompileData();
    compileData.setAudioLayoutManifest({
      ...createAudioLayoutManifest(),
      playbackPaths: new Map([[clip.getAudioFile(), 'media/Tom "Room".wav']]),
    });
    clip.setSubjectiveDuration(TimeDuration.beats(3));
    clip.setFileStartTime(0.625);
    clip.setLooping(null, false);
    const notes = generateTrackAudioPlaybackNotes(
      'track',
      [clip],
      new TimeContext(),
      compileData,
      1,
      2,
    );
    expect(notes).toHaveLength(1);
    expect(notes.getNote(0).toScoreText()).toContain(
      '"media/Tom \\"Room\\".wav"\t0.625\t1\t3\t0\t0\t0\t0\t0',
    );
  });

  it('rejects literal backslashes without a host-resolved Windows spelling', () => {
    const file = 'Kick\\Room.wav';
    const compileData = new CompileData();
    expect(() =>
      generateTrackAudioPlaybackNotes(
        'track',
        [makeClip(file)],
        new TimeContext(),
        compileData,
        0,
        -1,
      ),
    ).toThrow(/literal backslash.*relink/i);
  });
  it('preserves legacy instrument generation when panningEnabled is false', () => {
    const compileData = new CompileData();
    compileData.setPanningEnabled(false);
    compileData.setMixerEnabled(true);
    const channel = new Channel();
    channel.setAssociation('track-1');
    compileData.getChannelIdAssignments().set(channel, 1);

    const notes = generateTrackAudioPlaybackNotes(
      'track-1',
      [makeClip()],
      new TimeContext(),
      compileData,
      0,
      -1,
    );

    expect(notes).toHaveLength(1);
    const text = getInstrumentText(compileData, notes.getNote(0).getPField(1)!);
    expect(text).not.toContain('a_upmix = a0 / sqrt(2)');
    expect(text).toContain(Mixer.getChannelVar(1, 0));
  });

  it('throws MISSING_AUDIO_LAYOUT when panningEnabled is true and manifest is missing observation', () => {
    const compileData = new CompileData();
    compileData.setPanningEnabled(true);

    expect(() =>
      generateTrackAudioPlaybackNotes(
        'track-1',
        [makeClip('/audio/unobserved.wav')],
        new TimeContext(),
        compileData,
        0,
        -1,
      ),
    ).toThrow(AudioLayoutCompileError);

    try {
      generateTrackAudioPlaybackNotes(
        'track-1',
        [makeClip('/audio/unobserved.wav')],
        new TimeContext(),
        compileData,
        0,
        -1,
      );
    } catch (e) {
      expect(e).toBeInstanceOf(AudioLayoutCompileError);
      expect((e as AudioLayoutCompileError).code).toBe('MISSING_AUDIO_LAYOUT');
      expect((e as AudioLayoutCompileError).filePath).toBe('/audio/unobserved.wav');
    }
  });

  it('throws UNREADABLE_AUDIO_FILE when panningEnabled is true and file observation is unreadable', () => {
    const compileData = new CompileData();
    compileData.setPanningEnabled(true);
    const manifest = createAudioLayoutManifest([
      [
        '/audio/corrupt.wav',
        { filePath: '/audio/corrupt.wav', channels: 'unsupported', status: 'unreadable' },
      ],
    ]);
    compileData.setAudioLayoutManifest(manifest);

    try {
      generateTrackAudioPlaybackNotes(
        'track-1',
        [makeClip('/audio/corrupt.wav')],
        new TimeContext(),
        compileData,
        0,
        -1,
      );
      expect.fail('Expected to throw');
    } catch (e) {
      expect(e).toBeInstanceOf(AudioLayoutCompileError);
      expect((e as AudioLayoutCompileError).code).toBe('UNREADABLE_AUDIO_FILE');
      expect((e as AudioLayoutCompileError).filePath).toBe('/audio/corrupt.wav');
    }
  });

  it('throws UNSUPPORTED_SOURCE_CHANNELS when source has more than 2 channels', () => {
    const compileData = new CompileData();
    compileData.setPanningEnabled(true);
    const manifest = createAudioLayoutManifest([
      [
        '/audio/surround.wav',
        { filePath: '/audio/surround.wav', channels: 'unsupported', status: 'unsupported' },
      ],
    ]);
    compileData.setAudioLayoutManifest(manifest);

    try {
      generateTrackAudioPlaybackNotes(
        'track-1',
        [makeClip('/audio/surround.wav')],
        new TimeContext(),
        compileData,
        0,
        -1,
      );
      expect.fail('Expected to throw');
    } catch (e) {
      expect(e).toBeInstanceOf(AudioLayoutCompileError);
      expect((e as AudioLayoutCompileError).code).toBe('UNSUPPORTED_SOURCE_CHANNELS');
    }
  });

  it('throws UNSUPPORTED_OUTPUT_CHANNELS when nchnls > 2 and panningEnabled is true', () => {
    const compileData = new CompileData();
    compileData.setPanningEnabled(true);
    compileData.setNchnls(4);
    const manifest = createAudioLayoutManifest([
      ['/audio/mono.wav', { filePath: '/audio/mono.wav', channels: 1, status: 'verified' }],
    ]);
    compileData.setAudioLayoutManifest(manifest);

    try {
      generateTrackAudioPlaybackNotes(
        'track-1',
        [makeClip('/audio/mono.wav')],
        new TimeContext(),
        compileData,
        0,
        -1,
      );
      expect.fail('Expected to throw');
    } catch (e) {
      expect(e).toBeInstanceOf(AudioLayoutCompileError);
      expect((e as AudioLayoutCompileError).code).toBe('UNSUPPORTED_OUTPUT_CHANNELS');
    }
  });

  it('generates panning-enabled playback instrument routing mono clips with sqrt(2) upmix for nchnls = 2', () => {
    const compileData = new CompileData();
    compileData.setPanningEnabled(true);
    compileData.setMixerEnabled(true);
    compileData.setNchnls(2);
    const manifest = createAudioLayoutManifest([
      ['/audio/mono.wav', { filePath: '/audio/mono.wav', channels: 1, status: 'verified' }],
    ]);
    compileData.setAudioLayoutManifest(manifest);

    const channel = new Channel();
    channel.setAssociation('track-stereo');
    compileData.getChannelIdAssignments().set(channel, 2);

    const notes = generateTrackAudioPlaybackNotes(
      'track-stereo',
      [makeClip('/audio/mono.wav')],
      new TimeContext(),
      compileData,
      0,
      -1,
    );

    expect(notes).toHaveLength(1);
    const text = getInstrumentText(compileData, notes.getNote(0).getPField(1)!);
    expect(text).not.toContain('aBlueClipMask');
    expect(text).toContain('a_upmix = a0 / sqrt(2)');
    expect(text).toContain(Mixer.getChannelVar(2, 0));
    expect(text).toContain(Mixer.getChannelVar(2, 1));
  });

  it('generates mono playback instrument for nchnls = 1', () => {
    const compileData = new CompileData();
    compileData.setPanningEnabled(true);
    compileData.setMixerEnabled(true);
    compileData.setNchnls(1);
    const manifest = createAudioLayoutManifest([
      ['/audio/stereo.wav', { filePath: '/audio/stereo.wav', channels: 2, status: 'verified' }],
    ]);
    compileData.setAudioLayoutManifest(manifest);

    const channel = new Channel();
    channel.setAssociation('track-mono');
    compileData.getChannelIdAssignments().set(channel, 3);

    const notes = generateTrackAudioPlaybackNotes(
      'track-mono',
      [makeClip('/audio/stereo.wav')],
      new TimeContext(),
      compileData,
      0,
      -1,
    );

    expect(notes).toHaveLength(1);
    const text = getInstrumentText(compileData, notes.getNote(0).getPField(1)!);
    expect(text).toContain('a_mono = (a0 + a1) * 0.5');
    expect(text).toContain(Mixer.getChannelVar(3, 0));
    expect(text).not.toContain(Mixer.getChannelVar(3, 1));
  });

  it.each([1, 2] as const)('bounds each %i-channel Original stream independently', (channels) => {
    const context = new TimeContext();
    context.getTempoMap().setEnabled(false);
    const compileData = new CompileData();
    const filePath = '/audio/take.wav';
    compileData.setAudioLayoutManifest(
      createAudioLayoutManifest({
        [filePath]: { filePath, channels, sampleRate: 48000, duration: 2, status: 'verified' },
      }),
    );
    const first = makeClip(filePath);
    first.setAudioDuration(2);
    first.editTiming(context, { kind: 'excerpt', startSeconds: 0.25, endSeconds: 0.75 });
    const next = AudioClip.copyFrom(first);
    next.setStartTime(TimePosition.beats(0.5));
    const notes = generateTrackAudioPlaybackNotes(
      'track',
      [first, next],
      context,
      compileData,
      0.125,
      -1,
    );
    expect(notes).toHaveLength(2);
    const entry = notes.getNote(0);
    const adjacent = notes.getNote(1);
    expect(entry.getPField(1)).toBe(adjacent.getPField(1));
    expect([5, 6, 7].map((p) => entry.getPField(p))).toEqual(['0.25', '0.125', '0.5']);
    expect(adjacent.getPField(6)).toBe('0');
    const text = getInstrumentText(compileData, entry.getPField(1)!);
    expect(text).toContain('diskin2 "/audio/take.wav", 1, p5 + p6, 0');
    expect(text).toContain('iBlueClipEntry = floor(p6 * sr + 0.5)');
    expect(text).toContain('aBlueClipMask cmp aBlueClipPosition, "<", floor(p7 * sr + 0.5)');
    expect(text).toContain('aBlueClipLeft *= aBlueClipMask');
    expect(text.includes('aBlueClipRight *= aBlueClipMask')).toBe(channels === 2);
  });

  it('generates repitch and audio processing instruments for bounded AudioClips', () => {
    const compileData = new CompileData();
    compileData.setPanningEnabled(true);
    compileData.setMixerEnabled(false);
    compileData.setNchnls(2);
    const manifest = createAudioLayoutManifest([
      [
        '/audio/loop.wav',
        {
          filePath: '/audio/loop.wav',
          channels: 2,
          sampleRate: 48000,
          frameCount: 96000,
          status: 'verified',
        },
      ],
    ]);
    compileData.setAudioLayoutManifest(manifest);

    const clip = makeClip('/audio/loop.wav');
    clip.setAudioDuration(2);
    const context = new TimeContext();
    clip.editTiming(context, {
      kind: 'fitBpm',
      bpm: 120,
      startSeconds: 0,
      endSeconds: 2,
      mode: 'repitch',
    });
    clip.setGainDb(-6);
    clip.setInvertPolarity(true);
    clip.setReverse(true);
    clip.setChannelMode('swap');

    const notes = generateTrackAudioPlaybackNotes('track-1', [clip], context, compileData, 0, -1);
    expect(notes).toHaveLength(1);
    const text = getInstrumentText(compileData, notes.getNote(0).getPField(1)!);
    expect(text).not.toContain('aBlueClipMask');
    expect(text).toContain('BlueAudioClipRepitchRead');
    expect(text).toContain('aBlueClipOutL = aBlueClipRight * (aBlueClipFade * -');
    expect(text).toContain('aBlueClipOutR = aBlueClipLeft * (aBlueClipFade * -');
  });
});
