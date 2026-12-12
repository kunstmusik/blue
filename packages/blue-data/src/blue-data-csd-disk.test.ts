import { spawnSync } from 'node:child_process';
import { mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { beforeAll, describe, expect, it } from 'vite-plus/test';

import { Arrangement } from './arrangement';
import { Parameter } from './automation/parameter';
import { BlueData } from './blue-data';
import { GenericInstrument } from './instruments/generic-instrument';
import { Channel } from './mixer/channel';
import { AudioClip } from './score/audio/audio-clip';
import { Track } from './score/track/track';
import { TrackLayerGroup } from './score/track/track-layer-group';
import { initializeJavaScriptRuntime } from './javascript-runtime';
import { TimeDuration } from './time/time-duration';
import { TimePosition } from './time/time-position';
import {
  assertExactRenderAudio,
  decodeWavFile,
  extractCsdSection,
  extractScoreEvents,
  normalizeWhitespace,
} from './test-support/csd-render-fixtures';
import {
  createSharedPlaybackProject,
  createSharedPlaybackStemWav,
} from './test-support/shared-playback-project';

class AutomationFixtureInstrument extends GenericInstrument {
  constructor(private readonly parameters: Parameter[]) {
    super();
  }

  getParameters(): Parameter[] {
    return [...this.parameters];
  }

  override deepCopy(): AutomationFixtureInstrument {
    const copy = new AutomationFixtureInstrument(
      this.parameters.map((parameter) => parameter.deepCopy() as Parameter),
    );
    copy.setName(this.getName());
    copy.setText(this.getText());
    copy.setGlobalOrc(this.getGlobalOrc() ?? '');
    copy.setGlobalSco(this.getGlobalSco() ?? '');
    return copy;
  }
}

function createAutomationProject(diskAlwaysRenderEntireProject: boolean): BlueData {
  const data = new BlueData();
  data.getMixer().setPanningEnabled(false);
  data.setRenderStartTime(4);
  data.setRenderEndTime(-1);

  const props = data.getProjectProperties();
  props.sampleRate = '48000';
  props.ksmps = '128';
  props.channels = '2';
  props.useZeroDbFS = true;
  props.zeroDbFS = '0.5';
  props.diskSampleRate = '96000';
  props.diskKsmps = '32';
  props.diskChannels = '6';
  props.diskUseZeroDbFS = true;
  props.diskZeroDbFS = '1';
  props.diskAlwaysRenderEntireProject = diskAlwaysRenderEntireProject;

  const parameter = new Parameter();
  parameter.setName('gain');
  parameter.setAutomationEnabled(true);
  parameter.addPoint(0, 0.2);
  parameter.addPoint(8, 0.8);

  const instrument = new AutomationFixtureInstrument([parameter]);
  instrument.setName('Automation Fixture');
  instrument.setText('aout oscili 0.1, 440\nout aout');

  const arrangement = new Arrangement();
  arrangement.addInstrument(instrument, '1');
  data.setArrangement(arrangement);

  return data;
}

function createRenderWindowProject(diskAlwaysRenderEntireProject: boolean): BlueData {
  const data = new BlueData();
  data.getMixer().setPanningEnabled(false);
  data.setRenderStartTime(4);
  data.setRenderEndTime(-1);

  const props = data.getProjectProperties();
  props.diskAlwaysRenderEntireProject = diskAlwaysRenderEntireProject;

  const layer = new Track();
  const clip = new AudioClip();
  clip.setAudioFile('/tmp/render-window.wav');
  clip.setStartTime(TimePosition.beats(4));
  clip.setSubjectiveDuration(TimeDuration.beats(2));
  clip.setLooping(null, false);
  layer.push(clip);

  const layerGroup = new TrackLayerGroup();
  layerGroup.push(layer);
  data.getScore().push(layerGroup);

  const channel = new Channel();
  channel.setName('Render Window Audio');
  channel.setAssociation(layer.getUniqueId());
  data.getMixer().getChannels().push(channel);

  return data;
}

beforeAll(async () => {
  await initializeJavaScriptRuntime();
});

describe('disk CSD parity', () => {
  it('uses disk project properties for the CsInstruments header', () => {
    const data = createAutomationProject(false);
    const realtime = data.toCSD();
    const disk = data.toDiskCSD();

    expect(realtime).toContain('sr=48000');
    expect(realtime).toContain('ksmps=128');
    expect(realtime).toContain('nchnls=2');
    expect(realtime).toContain('0dbfs=0.5');

    expect(disk).toContain('sr=96000');
    expect(disk).toContain('ksmps=32');
    expect(disk).toContain('nchnls=6');
    expect(disk).toContain('0dbfs=1');
  });

  it('omits realtime channel export lines from disk init statements', () => {
    const data = createAutomationProject(false);
    const disk = data.toDiskCSD();

    expect(disk).not.toContain('chnexport');
  });

  it('honors diskAlwaysRenderEntireProject when building score notes', () => {
    const renderWindowProject = createRenderWindowProject(false);
    const fullProject = createRenderWindowProject(true);

    const renderWindowEvents = extractScoreEvents(renderWindowProject.toDiskCSD()).filter((line) =>
      /^i\d+\t/.test(line),
    );
    const fullProjectEvents = extractScoreEvents(fullProject.toDiskCSD()).filter((line) =>
      /^i\d+\t/.test(line),
    );

    expect(renderWindowEvents[0]).toMatch(/^i\d+\t0(\.0+)?\t/);
    expect(fullProjectEvents[0]).toMatch(/^i\d+\t4(\.0+)?\t/);
  });

  it('strictly omits mixer metering taps and chn_k statements from toDiskCSD and toCSD', () => {
    const data = createRenderWindowProject(false);
    const disk = data.toDiskCSD();
    const screen = data.toCSD();

    expect(disk).not.toContain('bm_meter_');
    expect(disk).not.toContain('kMeter');
    expect(disk).not.toContain('maxk');

    expect(screen).not.toContain('bm_meter_');
    expect(screen).not.toContain('kMeter');
    expect(screen).not.toContain('maxk');
  });

  it('generates byte-identical toDiskCSD regardless of meter presentation settings (T022)', () => {
    const data = createRenderWindowProject(false);
    const baselineDisk = data.toDiskCSD();

    data.getMixer().setEnableMeters(false);
    expect(data.toDiskCSD()).toBe(baselineDisk);

    data.getMixer().setEnableMeters(true);
    for (const key of [
      'peak-rms-linear-plus-6',
      'peak-rms-mixing-plus-6',
      'k20-rms-peak',
      'k14-rms-peak',
      'k12-rms-peak',
    ] as const) {
      data.getMixer().setMeterProfileKey(key);
      expect(data.toDiskCSD()).toBe(baselineDisk);
    }
  });

  it('generates byte-identical toDiskCSD across all 5 profiles and both visibility values from legacy fixture (T037)', () => {
    const legacyXml = [
      '<blueData version="2.8.0">',
      '  <projectProperties>',
      '    <title>Legacy Disk CSD Parity</title>',
      '    <sampleRate>48000</sampleRate>',
      '    <ksmps>64</ksmps>',
      '    <channels>2</channels>',
      '    <useZeroDbFS>true</useZeroDbFS>',
      '    <zeroDbFS>1</zeroDbFS>',
      '    <diskSampleRate>96000</diskSampleRate>',
      '    <diskKsmps>32</diskKsmps>',
      '    <diskChannels>2</diskChannels>',
      '    <diskUseZeroDbFS>true</diskUseZeroDbFS>',
      '    <diskZeroDbFS>1</diskZeroDbFS>',
      '    <diskAlwaysRenderEntireProject>false</diskAlwaysRenderEntireProject>',
      '  </projectProperties>',
      '  <arrangement>',
      '    <instrumentAssignment arrangementId="1">',
      '      <instrument type="blue.orchestra.GenericInstrument">',
      '      <name>Sine</name>',
      '      <comment>Simple sine</comment>',
      '      <instrumentText>aout oscili 0.2, 440\nout aout, aout</instrumentText>',
      '      </instrument>',
      '    </instrumentAssignment>',
      '  </arrangement>',
      '  <mixer>',
      '    <enabled>true</enabled>',
      '    <channelList list="channels">',
      '      <channel association="1">',
      '        <name>Sine</name>',
      '        <outChannel>Master</outChannel>',
      '        <level>0.0</level>',
      '      </channel>',
      '    </channelList>',
      '    <channelList list="subChannels"/>',
      '    <channel><name>Master</name><level>0.0</level></channel>',
      '  </mixer>',
      '  <score>',
      '      <soundObject type="blue.soundObject.PolyObject">',
      '        <soundLayer>',
      '          <soundObject type="blue.soundObject.GenericScore">',
      '            <name>Note</name>',
      '            <startTime>0.0</startTime>',
      '            <subjectiveDuration>2.0</subjectiveDuration>',
      '            <scoreText>i 1 0 2</scoreText>',
      '          </soundObject>',
      '        </soundLayer>',
      '      </soundObject>',
      '  </score>',
      '</blueData>',
    ].join('\n');

    const data = BlueData.loadFromString(legacyXml);
    expect(data.getMixer().isEnableMeters()).toBe(false);
    expect(data.getMixer().getMeterProfileKey()).toBe('peak-rms-linear-plus-6');

    const baselineDisk = data.toDiskCSD();

    const profiles = [
      'peak-rms-linear-plus-6',
      'peak-rms-mixing-plus-6',
      'k20-rms-peak',
      'k14-rms-peak',
      'k12-rms-peak',
    ] as const;

    for (const enabled of [false, true]) {
      data.getMixer().setEnableMeters(enabled);
      for (const profile of profiles) {
        data.getMixer().setMeterProfileKey(profile);
        expect(data.toDiskCSD()).toBe(baselineDisk);
      }
    }
  });
});

describe('ordinary Disk controls for shared playback', () => {
  // Spec 124 research pins Java CSDRender at 3ca3f405: project tempo, selected-range
  // rebasing and end event, and extra render time on the mixer and automation.
  it('keeps the complete Score, the two-second mixer tail, and canonical XML', () => {
    const { data, bassFillDefinitionId, sceneId, groupId, bassTrackId } =
      createSharedPlaybackProject();
    const xml = data.saveToString();
    const disk = data.toDiskCSD();
    const events = extractScoreEvents(disk).map(normalizeWhitespace);
    expect(extractCsdSection(disk, 'CsScore').split('\n').map(normalizeWhitespace)).toContain(
      't 0 120',
    );
    expect(events.filter((line) => line.startsWith('i1.125 '))).toHaveLength(39);
    expect(events).toEqual(
      expect.arrayContaining([
        'i1.125 0 0.75 55 0.14',
        'i1.125 0 0.125 104 0.19',
        'i1.125 15.9998 0.25 87 0.075',
        'i1.125 16.0002 0.375 91 0.075',
        'i32 14 12 181 0.04',
        'i"BlueMixer" 0 36',
      ]),
    );
    expect(disk).toContain('reverbsc ain1, ain2, 0.78, 6400');
    expect(disk).not.toContain('event "e"');
    expect(events).not.toContain('i1.125 0 0.75 107 0.15'); // The fill is authored in Clips.
    expect(data.saveToString()).toBe(xml);
    expect(createSharedPlaybackProject().data.saveToString()).toBe(xml);

    const reopened = BlueData.loadFromString(xml);
    expect(reopened.getClips().getCell(sceneId, groupId, bassTrackId)).toMatchObject({
      kind: 'clip',
    });
    expect(reopened.getSoundObjectLibrary().getObjectById(bassFillDefinitionId)?.getName()).toBe(
      'Bass Fill',
    );
    expect(reopened.saveToString()).toBe(xml);
    expect(reopened.toDiskCSD()).toBe(disk);
  });

  it('preserves selected-range rebasing and the render end as an independent Disk control', () => {
    const { data } = createSharedPlaybackProject();
    const full = data.toDiskCSD();
    data.setRenderStartTime(16);
    data.setRenderEndTime(24);
    const ranged = data.toDiskCSD();
    const events = extractScoreEvents(ranged).map(normalizeWhitespace);
    expect(events).toContain('i1.125 0 0.75 71 0.14');
    expect(events).toContain('i1.125 0 0.125 104 0.19');
    expect(events).not.toContain('i1.125 0 0.75 79 0.14');
    expect(events).not.toContain('i32 30.75 1.25 277 0.075');
    expect(events).toContain('i33 8 0.1');
    expect(events).toContain('i"BlueMixer" 0 20');
    expect(ranged).toContain('event "e", 0, 0, 0.1');

    data.getProjectProperties().diskAlwaysRenderEntireProject = true;
    expect(data.toDiskCSD()).toBe(full);
  });

  const version = spawnSync('csound', ['--version'], { encoding: 'utf8' });
  const stockDouble =
    version.status === 0 &&
    /Csound version 7\.0 \(double samples\)/.test(version.stdout + version.stderr);
  it.runIf(stockDouble || process.env.BLUE_REQUIRE_CSOUND_AUDIO_TESTS === '1')(
    'renders the original stereo stem, shared reverb and final tail through stock double Csound',
    () => {
      expect(stockDouble, version.stdout + version.stderr).toBe(true);
      const directory = mkdtempSync(join(tmpdir(), 'blue-shared-disk-'));
      try {
        const stemPath = join(directory, 'stereo-stem.wav');
        writeFileSync(stemPath, createSharedPlaybackStemWav());
        const { data } = createSharedPlaybackProject({ stemPath });
        const layout = {
          observations: new Map(),
          playbackPaths: new Map([
            [stemPath, process.platform === 'win32' ? stemPath.replaceAll('\\', '/') : stemPath],
          ]),
        };
        const disk = data.toDiskCSD(undefined, layout);
        expect(disk).toContain('diskin2');
        expect(disk).toContain('stereo-stem.wav');
        const input = join(directory, 'ordinary.csd');
        const output = join(directory, 'ordinary.wav');
        const perform = (csd: string) => {
          writeFileSync(input, csd);
          const run = spawnSync(
            'csound',
            ['-d', '-m0', '--format=wav:double', '-o', output, input],
            {
              cwd: directory,
              encoding: 'utf8',
            },
          );
          expect(run.status, run.stdout + run.stderr).toBe(0);
          return decodeWavFile(output);
        };
        const first = perform(disk);

        expect(first).toMatchObject({
          sampleRate: 48000,
          channels: 2,
          bitsPerSample: 64,
          isFloat: true,
        });
        expect(first.samples.length).toBe(18 * 48000 * 2);
        expect(
          first.samples
            .subarray(0, 48000)
            .some((sample, i, block) => i % 2 === 0 && sample !== block[i + 1]),
        ).toBe(true);
        expect(first.samples.subarray(17 * 48000 * 2).some((sample) => sample !== 0)).toBe(true);
        assertExactRenderAudio(
          first,
          perform(BlueData.loadFromString(data.saveToString()).toDiskCSD(undefined, layout)),
        );

        data.setRenderStartTime(16);
        data.setRenderEndTime(24);
        const selected = perform(data.toDiskCSD(undefined, layout));
        expect(selected.samples.length / 2).toBe(4 * 48000 + 64); // Includes the render-end block.
      } finally {
        rmSync(directory, { recursive: true, force: true });
      }
    },
  );
});
