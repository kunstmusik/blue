import { describe, expect, it } from 'vite-plus/test';
import { AudioClip } from '../score/audio/audio-clip';
import { TrackLayerGroup } from '../score/track/track-layer-group';
import { TimePosition } from '../time/time-position';
import { createAudioLayoutManifest } from '../score/audio/audio-layout';
import { TempoPoint } from '../time/tempo-point';
import { CurveType } from '../time/curve-type';
import { BlueData } from '../blue-data';
import { Channel } from '../mixer/channel';
import { GenericInstrument } from '../instruments/generic-instrument';
import { readAudioClipScoreTempo, readFinalAudioClipScoreTempo } from '../utilities/csd-render';
import { collectAudibleScoreAudioReaderUses } from './csd-audio-clip-score';

function createProjectWithMixer(): BlueData {
  const data = new BlueData();
  const mixer = data.getMixer();
  mixer.setEnabled(true);

  // Add source channel
  const ch0 = new Channel();
  ch0.setName('Track 1');
  ch0.setAssociation('track-1-layer-1');
  ch0.setOutChannel('Reverb');
  mixer.getChannels().push(ch0);

  // Add subchannel
  const sub = new Channel();
  sub.setName('Reverb');
  sub.setOutChannel('Master');
  mixer.getSubChannels().push(sub);

  // Add a generic instrument
  const instr = new GenericInstrument();
  instr.setName('Sine');
  instr.setText('a1 oscili 0.2, 440\n  outc a1, a1');
  data.getArrangement().addInstrument(instr, '1');

  return data;
}

describe('CSD meter emission and MeterBindingMap', () => {
  it('does not emit meter statements or binding map when emitMetering is false', () => {
    const data = createProjectWithMixer();

    const realtimeResult = data.toRealtimePlaybackCSD();
    expect(realtimeResult.meterBindingMap).toBeUndefined();
    expect(realtimeResult.csdText).not.toContain('bm_meter_');
    expect(realtimeResult.csdText).not.toContain('kMeterSamples');
    expect(realtimeResult.csdText).not.toContain('kMeterTrig');

    const liveResult = data.toBlueLiveCSD();
    expect(liveResult.meterBindingMap).toBeUndefined();
    expect(liveResult.csdText).not.toContain('bm_meter_');
    expect(liveResult.csdText).not.toContain('kMeterSamples');
  });

  it('emits meter init declarations, taps, and MeterBindingMap when emitMetering is true', () => {
    const data = createProjectWithMixer();

    const result = data.toRealtimePlaybackCSD(undefined, true);
    expect(result.meterBindingMap).toBeDefined();

    const map = result.meterBindingMap!;
    expect(map.nchnls).toBe(2);
    expect(map.entries.length).toBe(3); // 1 source, 1 sub, 1 master

    // Check source entry
    const sourceEntry = map.entries.find((e) => e.kind === 'source');
    expect(sourceEntry).toBeDefined();
    expect(sourceEntry!.stripId).toBe('track-1-layer-1');
    expect(sourceEntry!.displayName).toBe('Track 1');
    expect(sourceEntry!.csdKey).toBe('0');

    // Check sub entry
    const subEntry = map.entries.find((e) => e.kind === 'sub');
    expect(subEntry).toBeDefined();
    expect(subEntry!.stripId).toBe('Reverb');
    expect(subEntry!.displayName).toBe('Reverb');
    expect(subEntry!.csdKey).toBe('sub_Reverb');

    // Check master entry
    const masterEntry = map.entries.find((e) => e.kind === 'master');
    expect(masterEntry).toBeDefined();
    expect(masterEntry!.stripId).toBe('master');
    expect(masterEntry!.displayName).toBe('Master');
    expect(masterEntry!.csdKey).toBe('sub_Master');

    // Verify CSD text has declarations
    expect(result.csdText).toContain('chn_k\t"bm_meter_rms_0_0", 2');
    expect(result.csdText).toContain('chn_k\t"bm_meter_peak_0_0", 2');
    expect(result.csdText).toContain('chn_k\t"bm_meter_rms_sub_Reverb_0", 2');
    expect(result.csdText).toContain('chn_k\t"bm_meter_peak_sub_Reverb_0", 2');
    expect(result.csdText).toContain('chn_k\t"bm_meter_rms_sub_Master_0", 2');
    expect(result.csdText).toContain('chn_k\t"bm_meter_peak_sub_Master_0", 2');

    // Verify CSD text has sample window trigger in instr BlueMixer
    expect(result.csdText).toContain('kMeterSamples init 0');
    expect(result.csdText).toContain('kMeterWindow = sr / 30');
    expect(result.csdText).toContain('kMeterSamples += ksmps');
    expect(result.csdText).toContain('if kMeterSamples >= kMeterWindow then');

    expect(result.csdText).toContain('kMeterBlocks = kMeterSamples / ksmps');
    expect(result.csdText).toContain('sqrt(kMeter_sum_0 / kMeterBlocks)');
    expect(result.csdText).toMatch(
      /kMeter_power_\d+ downsamp ga_bluemix_0_0 \* ga_bluemix_0_0, ksmps/,
    );
    expect(result.csdText).toMatch(/kMeter_peak_\d+ maxk ga_bluemix_0_0, kMeterTrig, 1/);
    expect(result.csdText).toContain('chnset kMeter_rms_');
    expect(result.csdText).toContain('"bm_meter_rms_0_0"');
    expect(result.csdText).toContain('"bm_meter_peak_0_0"');
    expect(result.csdText).toContain('"bm_meter_rms_sub_Reverb_0"');
    expect(result.csdText).toContain('"bm_meter_peak_sub_Reverb_0"');
    expect(result.csdText).toContain('"bm_meter_rms_sub_Master_0"');
    expect(result.csdText).toContain('"bm_meter_peak_sub_Master_0"');
  });

  it('works identically in toBlueLiveCSD when emitMetering is true', () => {
    const data = createProjectWithMixer();
    const result = data.toBlueLiveCSD(undefined, true);

    expect(result.meterBindingMap).toBeDefined();
    expect(result.meterBindingMap!.entries.length).toBe(3);
    expect(result.csdText).toContain('bm_meter_rms_0_0');
    expect(result.csdText).toContain('kMeterWindow = sr / 30');
  });

  it('does not emit meter statements when mixer is disabled even if emitMetering is true', () => {
    const data = createProjectWithMixer();
    data.getMixer().setEnabled(false);

    const result = data.toRealtimePlaybackCSD(undefined, true);
    expect(result.meterBindingMap).toBeUndefined();
    expect(result.csdText).not.toContain('bm_meter_');
  });

  it('never emits meter statements in toDiskCSD regardless of project state', async () => {
    const data = createProjectWithMixer();
    const diskCsd = await data.toDiskCSD();

    expect(diskCsd).not.toContain('bm_meter_');
    expect(diskCsd).not.toContain('kMeterSamples');
    expect(diskCsd).not.toContain('kMeterTrig');
  });

  it('carries stable compile-time identity across duplicate names, renames, and reorders', () => {
    const data = createProjectWithMixer();
    const mixer = data.getMixer();

    // Add another source channel with the identical default name "Track 1"
    const channel2 = new Channel();
    channel2.setName('Track 1');
    channel2.setAssociation('track-2-layer-1');
    mixer.getChannels().push(channel2);

    // Add duplicate subchannel named "Reverb"
    const sub2 = new Channel();
    sub2.setName('Reverb');
    mixer.getSubChannels().push(sub2);

    const result = data.toRealtimePlaybackCSD(undefined, true);
    expect(result.meterBindingMap).toBeDefined();

    const map = result.meterBindingMap!;
    // 2 sources + 2 subs + 1 master = 5
    expect(map.entries.length).toBe(5);

    const sources = map.entries.filter((e) => e.kind === 'source');
    expect(sources.length).toBe(2);
    expect(sources[0].channelIndex).toBe(0);
    expect(sources[0].stripId).toBe('track-1-layer-1');
    expect(sources[0].csdKey).toBe('0');
    expect(sources[1].channelIndex).toBe(1);
    expect(sources[1].stripId).toBe('track-2-layer-1');
    expect(sources[1].csdKey).toBe('1');

    const subs = map.entries.filter((e) => e.kind === 'sub');
    expect(subs.length).toBe(2);
    expect(subs[0].channelIndex).toBe(0);
    expect(subs[0].csdKey).toBe('sub_Reverb');
    expect(subs[1].channelIndex).toBe(1);
    expect(subs[1].csdKey).toBe('sub_Reverb_2');
  });

  describe('legacy CSD snapshots and sync/async parity for mixer-disabled and mixer projects (T003)', () => {
    it('generates identical sync and async CSD for mixer-enabled legacy projects', async () => {
      const data = createProjectWithMixer();
      const syncCsd = data.toCSD();
      const asyncCsd = await data.toCSDAsync();
      expect(syncCsd).toBe(asyncCsd);
      expect(syncCsd).toContain('ga_bluemix_0_0');
      expect(syncCsd).toContain('ga_bluesub_Reverb_0');
      expect(syncCsd).toContain('ga_bluesub_Master_0');
    });

    it('generates identical sync and async CSD for mixer-disabled projects', async () => {
      const data = createProjectWithMixer();
      data.getMixer().setEnabled(false);
      const syncCsd = data.toCSD();
      const asyncCsd = await data.toCSDAsync();
      expect(syncCsd).toBe(asyncCsd);
      expect(syncCsd).not.toContain('ga_bluemix_');
    });
  });
});

describe('ordinary Score playback with a standalone Global Score tempo', () => {
  it.each([
    ['t 0 120', 60, 't 0 60.0'],
    ['t 0 60 4 120', 60, 't 0 60.0 2.5 87.27272727272727'],
  ])(
    'preserves %s as the only playback directive and leaves both directives in exports',
    async (authored, bpm, generated) => {
      const data = createProjectWithMixer();
      const tempo = data.getScore().getTimeContext().getTempoMap();
      tempo.setTempoPoint(0, 0, bpm, CurveType.LINEAR);
      if (authored === 't 0 60 4 120') tempo.setTempoPoint(1, 4, 120, CurveType.CONSTANT);
      tempo.setEnabled(true);
      data.setRenderEndTime(2.5);
      data.getProjectProperties().diskAlwaysRenderEntireProject = false;
      data.getGlobalOrcSco().setGlobalSco(authored);
      const xml = data.saveToString();
      const tempoLines = (csd: string) => csd.match(/^t .+$/gm);
      const playback = data.toRealtimePlaybackCSD().csdText;

      expect(tempoLines(playback)).toEqual([authored]);
      expect((await data.toRealtimePlaybackCSDAsync()).csdText).toBe(playback);
      expect(tempoLines(data.toCSD())).toEqual([authored, generated]);
      expect(tempoLines(await data.toCSDAsync())).toEqual([authored, generated]);
      expect(tempoLines(data.toDiskCSD())).toEqual([authored, generated]);
      expect(data.saveToString()).toBe(xml);
    },
  );

  it.each([
    ['t 0 120\nf 1 0 4096 10 1', ''],
    ['t 0 120 $TEMPO_END', ''],
    ['t 0 60 4 90 2 120', ''],
    ['t 0 120', 't 0 90'],
  ])(
    'preserves mixed or unqualified tempo text in playback (%s, %s)',
    (authored, instrumentScore) => {
      const data = createProjectWithMixer();
      data.getScore().getTimeContext().getTempoMap().setEnabled(true);
      data.getGlobalOrcSco().setGlobalSco(authored);
      const instrument = data.getArrangement().getInstrument(0);
      if (!(instrument instanceof GenericInstrument))
        throw new Error('Expected a GenericInstrument');
      instrument.setGlobalSco(instrumentScore);
      expect(data.toRealtimePlaybackCSD().csdText).toBe(data.toCSD());
    },
  );
});

describe('bounded AudioClip effective Score clock', () => {
  it('ignores commented tempo and preserves comments when rebasing the actual statement', () => {
    const { data, manifest } = fittedScore();
    data.getGlobalOrcSco().setGlobalSco('/* documentation\nt 0 240\n*/ t 0 120 // active');
    const scoreText = data.toDiskCSD(undefined, manifest).split('<CsScore>')[1]!;
    expect(scoreText).toContain('/* documentation\nt 0 240\n*/');
    expect(scoreText).toMatch(/^t 0 120\.0/m);
    expect(scoreText).not.toContain('*/ t 0 120');
  });

  it.each(['c ignored /*', '/* heading */ c ignored /*', '/* heading\n*/ c ignored /*'])(
    'does not mask later tempo after a c line with a block opener',
    (comment) => {
      expect(readAudioClipScoreTempo(comment + '\nt 0 123')?.clock.getTempo()).toBe(123);
    },
  );

  it.each(['a 0 1', 'b2', 'v 2', '{ 2 loop', '}', 'e 2', 'w 0 90', 'x'])(
    'declines dynamic Score clock control %s',
    (control) => {
      expect(readAudioClipScoreTempo(`t 0 60\n${control}`)).toBeNull();
      expect(readAudioClipScoreTempo(`// ${control}\nt 0 60`)?.clock.getTempo()).toBe(60);
    },
  );

  it('uses only the clock of the section that receives generated AudioClip notes', async () => {
    const { data, score, clip, manifest } = fittedScore();
    clip.editTiming(score.getTimeContext(), { kind: 'excerpt', startSeconds: 0, endSeconds: 2 });
    const global = 't 0 90\nf0 1.5\ns /* previous section ends\n  t 0 240\n*/ t 0 120';
    data.getGlobalOrcSco().setGlobalSco(global);
    const expected = ['t 0 90', '  t 0 240', 't 0 120.0'];
    const text = data.toDiskCSD(undefined, manifest);
    expect(text.match(/^[ \t]*t .*$/gm)).toEqual(expected);
    expect(await data.toDiskCSDAsync(undefined, undefined, manifest)).toBe(text);
    expect(readAudioClipScoreTempo(global)).toBeNull();
    const final = readFinalAudioClipScoreTempo(global);
    expect(final.tempo?.clock.getTempo()).toBe(120);
    expect(data.getGlobalOrcSco().getGlobalSco()).toBe(global);
    data.getProjectProperties().diskAlwaysRenderEntireProject = false;
    data.setRenderStartTime(6);
    expect(collectAudibleScoreAudioReaderUses(data, true)).toMatchObject([
      { clip, outputSeconds: 2, entrySeconds: 1 },
    ]);
  });

  it.each([
    's\nt 0 $BPM',
    's[1+2]\nt 0 120',
    's\nt 0 120\nt 0 60',
    's\nt 0 120\nB 1',
    's\nt 0 120\ne',
  ])('names the Original-speed clip when the final section is ambiguous (%s)', (text) => {
    const { data, score, clip, manifest } = fittedScore();
    clip.editTiming(score.getTimeContext(), { kind: 'excerpt', startSeconds: 0, endSeconds: 2 });
    data.getGlobalOrcSco().setGlobalSco(text);
    expect(() => data.toDiskCSD(undefined, manifest)).toThrow(
      /Four beats.*final Global Score section/,
    );
  });

  it('names the Original-speed clip when instrument Global Score contributes a later section', () => {
    const { data, score, clip, manifest } = fittedScore();
    clip.editTiming(score.getTimeContext(), { kind: 'excerpt', startSeconds: 0, endSeconds: 2 });
    const instrument = new GenericInstrument();
    instrument.setGlobalSco('s\nt 0 120');
    data.getArrangement().addInstrument(instrument, '60');
    expect(() => data.toDiskCSD(undefined, manifest)).toThrow(
      /Four beats.*instrument Global Score/,
    );
  });

  function fittedScore() {
    const data = new BlueData();
    data.getMixer().setEnabled(false);
    const score = data.getScore();
    const group = new TrackLayerGroup();
    const track = group.newLayerAt(0);
    score.push(group);
    const clip = new AudioClip();
    clip.setName('Four beats');
    clip.setAudioFile('source.wav');
    clip.setAudioDuration(10);
    clip.setStartTime(TimePosition.beats(4));
    clip.editTiming(score.getTimeContext(), {
      kind: 'fitBpm',
      bpm: 120,
      startSeconds: 6,
      endSeconds: 8,
    });
    track.push(clip);
    const manifest = createAudioLayoutManifest({
      'source.wav': {
        filePath: 'source.wav',
        status: 'verified',
        channels: 2,
        sampleRate: 44100,
        duration: 10,
      },
    });
    return { data, score, track, clip, manifest };
  }

  it('accepts a step at the left edge and excludes a step at the right edge', () => {
    const { data, score, manifest } = fittedScore();
    const map = score.getTimeContext().getTempoMap();
    map.setEnabled(true);
    map.addTempoPoint(new TempoPoint(4, 90, CurveType.CONSTANT));
    map.addTempoPoint(new TempoPoint(6, 90, CurveType.CONSTANT));
    map.addTempoPoint(new TempoPoint(8, 150, CurveType.CONSTANT));
    expect(data.toDiskCSD(undefined, manifest)).toContain('BlueAudioClipRead');
    data.setRenderStartTime(6);
    data.setRenderEndTime(-1);
    const sought = data.toDiskCSD(undefined, manifest);
    expect(sought).toContain('t 0 90.0');
  });

  it('rejects an audible ramp even when the points lie outside the clip', () => {
    const { data, score, track, manifest } = fittedScore();
    const map = score.getTimeContext().getTempoMap();
    map.setEnabled(true);
    map.setTempoPoint(0, 0, 90, CurveType.LINEAR);
    map.addTempoPoint(new TempoPoint(12, 150, CurveType.CONSTANT));
    expect(() => data.toDiskCSD(undefined, manifest)).toThrow(/Four beats.*constant tempo/);
    track.setMuted(true);
    expect(data.toDiskCSD()).not.toContain('BlueAudioClipRead');
    track.setMuted(false);
    data.setRenderStartTime(9);
    expect(data.toDiskCSD()).not.toContain('BlueAudioClipRead');
  });

  it('rebases the active Global Score statement on seek with project tempo disabled', () => {
    const { data, manifest } = fittedScore();
    data.getGlobalOrcSco().setGlobalSco('t 0 60 4 60 4 90 8 90 8 150');
    data.setRenderStartTime(6);
    data.setRenderEndTime(8);
    const text = data.toDiskCSD(undefined, manifest);
    expect(text.match(/^t .*$/gm)).toEqual(['t 0 90.0 2.0 90.0']);
    expect(text).toContain('BlueAudioClipRead');
  });
});
