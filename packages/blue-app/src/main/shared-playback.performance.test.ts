import { spawnSync } from 'node:child_process';
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { isAbsolute, join } from 'node:path';
import {
  type DriverCallback,
  type DriverTrace,
  Inconclusive,
  requireEvidence,
  readEvidence,
  attachedEvidence,
  decimal,
  measureDriver,
  sha256,
  measurement,
  masterFile,
  percentile99,
  maximum,
  verifyAttachedCoreAudio,
  coreAudioConverter,
} from '../test-support/device-performance-evidence';
import { writeCoreAudioFixture } from '../test-support/coreaudio-device-fixture';
import { expect, it } from 'vite-plus/test';
import { BlueData as AppBlueData } from '@blue/data';

import { BlueData as ReferenceBlueData } from '../../../blue-data/src/blue-data';
import {
  assertExactRenderAudio,
  decodeWavFile,
} from '../../../blue-data/src/test-support/csd-render-fixtures';
import {
  createSharedPlaybackProject,
  createSharedPlaybackStemWav,
} from '../../../blue-data/src/test-support/shared-playback-project';
import {
  buildSharedPlaybackReference,
  type PerformedScoreAction,
} from '../../../blue-data/src/blue-data/shared-playback-reference';
import { reconcileMixerWithArrangement } from '../shared/project-editor';

const rates = [44100, 48000] as const;
const lifetimes = ['renderOnPlay', 'alwaysOn'] as const;
const tag = ['performance', 'real-engine'];
const passesPerProfile = 8;
const blockFrames = 64;
const hardwareBuffer = 512;

type Rate = (typeof rates)[number];
type Lifetime = (typeof lifetimes)[number];

interface ProfileEvidence {
  version: 1;
  platform: string;
  architecture: string;
  os: string;
  blueBuild: string;
  installerSha256: string;
  csound: string;
  plugins: string[];
  device: string;
  backend: string;
  clock: string;
  powerMode: string;
  display: string;
  hardwareBufferFrames: number;
  actualCallbackFrames: number;
  sampleRate: number;
  ksmps: number;
  channels: number;
  zeroDbfs: number;
  adapter: { tool: string; version: string; validation: string };
}

interface ActionEvidence {
  version: 1;
  complete: boolean;
  overflow: boolean;
  trackKeys: Record<string, number>;
  clips: Array<{ instanceId: string; clipId: string; sceneId: string }>;
  records: Array<{
    sequence: string;
    result: {
      code: string;
      kind: string;
      runToken: string;
      effective?: { frame: string; order: number };
      members: Array<{
        trackKey: number;
        source: { kind: string; instanceId?: string };
        entryBeat: number;
      }>;
    };
  }>;
}

interface WorkloadEvidence {
  version: 1;
  projectSha256: string;
  stemSha256: string;
}

function makeWorkload(sampleRate: Rate) {
  const fixture = createSharedPlaybackProject({ sampleRate, stemPath: 'stem.wav' });
  fixture.data.setRenderEndTime(32);
  // Export the same authored channel list the normal workbench establishes
  // when opening a project. Floating-point mixer summation follows that order.
  const canonical = AppBlueData.loadFromString(fixture.data.saveToString());
  reconcileMixerWithArrangement(canonical);
  return { ...fixture, data: ReferenceBlueData.loadFromString(canonical.saveToString()) };
}

function loadWorkload(root: string, rate: Rate) {
  const directory = join(root, 'workload', String(rate));
  const manifest = readEvidence<WorkloadEvidence>(join(directory, 'manifest.json'));
  const authored = readFileSync(attachedEvidence(directory, 'fixture.blue'), 'utf8');
  const original = readFileSync(attachedEvidence(directory, 'stem.wav'));
  requireEvidence(
    manifest.version === 1 &&
      manifest.projectSha256 === sha256(authored) &&
      manifest.stemSha256 === sha256(original) &&
      original.equals(createSharedPlaybackStemWav(rate)),
    'The prepared project or original stem bytes changed.',
  );
  const fixture = { ...makeWorkload(rate), data: ReferenceBlueData.loadFromString(authored) };
  return { fixture, original };
}

function evidenceDirectory(): string {
  const path = process.env.BLUE_SHARED_PLAYBACK_DEVICE_EVIDENCE_DIR;
  if (!path || !isAbsolute(path))
    throw new Error('An absolute device evidence directory is required.');
  return path;
}

function readActions(
  path: string,
  fixture: ReturnType<typeof makeWorkload>,
  rate: Rate,
  lifetime: Lifetime,
) {
  const artifact = readEvidence<ActionEvidence>(path);
  requireEvidence(
    artifact.version === 1 && artifact.complete === true && artifact.overflow === false,
    'The native applied-action record is incomplete.',
  );
  requireEvidence(
    Array.isArray(artifact.records) && Array.isArray(artifact.clips) && artifact.trackKeys,
    'The applied-action record has no Track/Clip mapping.',
  );
  requireEvidence(
    artifact.records.every(({ sequence }, index) => decimal(sequence) === BigInt(index + 1)),
    'The applied records have gaps.',
  );
  const applied = artifact.records
    .map(({ result }) => result)
    .filter(({ code }) => code === 'applied');
  const plays = applied.filter(({ kind }) => kind === 'play');
  const switches = applied.filter(({ kind }) => kind === 'reserve');
  requireEvidence(
    plays.length === 1 && plays[0]?.effective && switches.length === 2,
    'Expected one Score start and two applied Track changes.',
  );
  const play = plays[0];
  const playFrame = Number(decimal(play.effective!.frame));
  requireEvidence(
    Number.isSafeInteger(playFrame) &&
      playFrame % blockFrames === 0 &&
      (lifetime === 'renderOnPlay' || playFrame >= hardwareBuffer),
    'Score start has no exact frame or the Always On warm prefix is shorter than one hardware buffer.',
  );
  const bassKey = artifact.trackKeys[fixture.bassTrackId];
  requireEvidence(
    Number.isSafeInteger(bassKey) && bassKey > 0,
    'The action record has no Bass Track key.',
  );
  const actions = switches.map((result, index): PerformedScoreAction => {
    const member = result.members[0];
    const beat = index === 0 ? fixture.launchBeat : fixture.returnBeat;
    const expectedFrame = Math.round((beat * rate) / (2 * blockFrames)) * blockFrames;
    requireEvidence(
      result.effective &&
        result.runToken === play.runToken &&
        result.members.length === 1 &&
        member?.trackKey === bassKey &&
        member.source.kind === (index === 0 ? 'clip' : 'score'),
      'An applied change did not belong to the expected Bass Track and musical run.',
    );
    const frame = Number(decimal(result.effective.frame)) - playFrame;
    if (frame !== expectedFrame)
      throw new Error(`Beat ${beat} applied at frame ${frame}, expected ${expectedFrame}.`);
    if (index === 1)
      return {
        frame,
        beat,
        changes: [{ trackId: fixture.bassTrackId, source: { kind: 'score' } }],
      };
    const clip = artifact.clips.find(({ instanceId }) => instanceId === member.source.instanceId);
    requireEvidence(
      clip?.clipId === fixture.bassFillClipId && clip.sceneId === fixture.sceneId,
      'The applied fill was not the authored fixture Clip.',
    );
    if (member.entryBeat !== 0) throw new Error('The fixture fill did not enter at its beginning.');
    return {
      frame,
      beat,
      changes: [
        {
          trackId: fixture.bassTrackId,
          source: {
            kind: 'clip',
            sceneId: clip.sceneId,
            clipId: clip.clipId,
            entryBeat: member.entryBeat,
          },
        },
      ],
    };
  });
  return { playFrame, actions };
}

function measureDevice(
  directory: string,
  platform: string,
  rate: Rate,
  callbackFrames: number,
  captureFrames: number,
) {
  const { coreAudio, devicePcmFailure } = verifyAttachedCoreAudio(
    directory,
    platform,
    callbackFrames,
  );
  if (devicePcmFailure) return { devicePcmFailure };
  const trace = readEvidence<DriverTrace>(join(directory, 'driver.json'));
  attachedEvidence(directory, trace.rawTrace);
  const driver = measureDriver(trace, rate, callbackFrames, captureFrames);
  if (!coreAudio) return { driver };
  requireEvidence(
    coreAudio.sampleRate === rate &&
      coreAudio.bufferFrames === callbackFrames &&
      coreAudio.matchedFrames === captureFrames &&
      coreAudio.callbackCount === driver.durations.length,
    'The raw AUHAL report does not match the reference format and aligned capture.',
  );
  return { driver, coreAudio };
}

function measureProfile(root: string, rate: Rate, lifetime: Lifetime) {
  const directory = join(root, `${rate}-${lifetime}`);
  const profile = readEvidence<ProfileEvidence>(join(directory, 'profile.json'));
  requireEvidence(
    profile.version === 1 &&
      ['darwin/arm64', 'win32/x64', 'linux/x64'].includes(
        `${profile.platform}/${profile.architecture}`,
      ) &&
      profile.sampleRate === rate &&
      profile.ksmps === blockFrames &&
      profile.channels === 2 &&
      profile.zeroDbfs === 1 &&
      profile.hardwareBufferFrames === hardwareBuffer &&
      profile.actualCallbackFrames === hardwareBuffer,
    'The machine and negotiated audio profile do not match the reference settings.',
  );
  requireEvidence(
    [
      profile.os,
      profile.blueBuild,
      profile.csound,
      profile.device,
      profile.backend,
      profile.clock,
      profile.powerMode,
      profile.display,
      profile.adapter?.tool,
      profile.adapter?.version,
    ].every((field) => typeof field === 'string' && field.trim().length > 0) &&
      /^([a-f0-9]{64})$/i.test(profile.installerSha256) &&
      Array.isArray(profile.plugins) &&
      profile.plugins.every((plugin) => typeof plugin === 'string') &&
      !/\b(null|dummy)\b/i.test(profile.backend),
    'Record the packaged build, native synthesis configuration, physical device, clock, adapter and machine conditions.',
  );
  attachedEvidence(directory, profile.adapter.validation);
  const stock = spawnSync('csound', ['--version'], { encoding: 'utf8' });
  requireEvidence(
    stock.status === 0 &&
      /Csound version 7\..*\(double samples\)/.test(stock.stdout + stock.stderr),
    'A stock double Csound 7 command is required for original-only replay.',
  );
  const { fixture, original } = loadWorkload(root, rate);
  const observed: Array<Record<string, unknown>> = [];
  const allDurations: number[] = [];
  const failures: string[] = [];
  const missing: string[] = [];
  let previousEnd = -1n;
  for (let ordinal = 1; ordinal <= passesPerProfile; ordinal++) {
    const pass = `pass-${String(ordinal).padStart(2, '0')}`;
    const passPath = join(directory, pass);
    try {
      const capturePath = join(passPath, 'master.bluemast');
      const actual = masterFile(capturePath, rate);
      const action = readActions(`${capturePath}.actions.json`, fixture, rate, lifetime);
      requireEvidence(
        actual.frames - action.playFrame >= 18 * rate - blockFrames,
        'The master did not include the full arrangement and tail.',
      );
      const { driver, coreAudio, devicePcmFailure } = measureDevice(
        passPath,
        profile.platform,
        rate,
        profile.actualCallbackFrames,
        actual.frames,
      );
      const observation = {
        pass,
        masterFrames: actual.frames,
        playFrame: action.playFrame,
        appliedFrames: action.actions.map(({ frame }) => frame + action.playFrame),
      };
      if (devicePcmFailure) {
        observed.push({ ...observation, devicePcmFailure });
        failures.push(`${pass}: ${devicePcmFailure}`);
      } else if (driver) {
        requireEvidence(
          driver.startNs > previousEnd,
          'The eight runs must be in chronological order on one device clock.',
        );
        previousEnd = driver.endNs;
        allDurations.push(...driver.durations);
        observed.push({
          ...observation,
          callbackCount: driver.durations.length,
          periodNs: driver.periodNs,
          p99CallbackNs: percentile99(driver.durations),
          maxCallbackNs: maximum(driver.durations),
          maxTimestampGapNs: driver.maxTimestampGapNs,
          missed: driver.missed,
          xruns: driver.xruns,
          discontinuities: driver.discontinuities,
          ...(coreAudio ? { coreAudio } : {}),
        });
        if (driver.missed || driver.xruns || driver.discontinuities) {
          failures.push(
            `${pass}: ${driver.missed} missed periods, ${driver.xruns} xruns, ${driver.discontinuities} discontinuities.`,
          );
        }
      }

      // Rebuild from authored material and effective actions. The clean directory contains only original input before replay.
      const replay = mkdtempSync(join(passPath, 'stock-replay-'));
      writeFileSync(join(replay, 'stem.wav'), original);
      const { csdText } = buildSharedPlaybackReference(
        fixture.data,
        action.actions,
        undefined,
        action.playFrame,
      );
      writeFileSync(join(replay, 'performed.csd'), csdText);
      const stockRender = spawnSync(
        'csound',
        ['-d', '-m0', '--format=wav:double', '-o', 'performed.wav', 'performed.csd'],
        { cwd: replay, encoding: 'utf8' },
      );
      writeFileSync(
        join(replay, 'csound.log'),
        `${stockRender.stdout ?? ''}\n${stockRender.stderr ?? ''}`,
      );
      requireEvidence(
        stockRender.status === 0,
        `Independent stock replay failed. See ${join(replay, 'csound.log')}.`,
      );
      assertExactRenderAudio(decodeWavFile(join(replay, 'performed.wav')), actual);
    } catch (error) {
      const message = `${pass}: ${error instanceof Error ? error.message : String(error)}`;
      (error instanceof Inconclusive ? missing : failures).push(message);
    }
  }
  return {
    configuration: profile,
    expectedPasses: passesPerProfile,
    observed,
    ...(allDurations.length
      ? { p99CallbackNs: percentile99(allDurations), maxCallbackNs: maximum(allDurations) }
      : {}),
    status: failures.length ? 'failed' : missing.length ? 'inconclusive' : 'passed',
    reasons: [...failures, ...missing],
  };
}

const preparing = process.env.BLUE_SHARED_PLAYBACK_DEVICE_MODE === 'prepare';
if (preparing) {
  it.each(rates)('builds the %i Hz packaged workload', { tags: tag }, (rate) => {
    const directory = join(evidenceDirectory(), 'workload', String(rate));
    mkdirSync(directory, { recursive: true });
    const authored = makeWorkload(rate).data.saveToString();
    const original = createSharedPlaybackStemWav(rate);
    const manifest: WorkloadEvidence = {
      version: 1,
      projectSha256: sha256(authored),
      stemSha256: sha256(original),
    };
    writeFileSync(join(directory, 'fixture.blue'), authored);
    writeFileSync(join(directory, 'stem.wav'), original);
    writeFileSync(join(directory, 'manifest.json'), JSON.stringify(manifest, null, 2));
    const reopened = loadWorkload(evidenceDirectory(), rate);
    expect(reopened.fixture.data.saveToString()).toBe(authored);
    measurement({ profile: String(rate), status: 'prepared', directory });
  });
} else {
  it.each(rates.flatMap((rate) => lifetimes.map((lifetime) => [rate, lifetime] as const)))(
    'verifies the %i Hz %s packaged device evidence',
    { tags: tag },
    (rate, lifetime) => {
      const profile = `${rate}-${lifetime}`;
      try {
        measurement({ profile, ...measureProfile(evidenceDirectory(), rate, lifetime) });
      } catch (error) {
        if (!(error instanceof Inconclusive)) throw error;
        measurement({ profile, status: 'inconclusive', reasons: [error.message] });
      }
    },
  );
}

it('separates physical callback misses, xruns and clock gaps in normalized evidence', () => {
  const row = (deviceFrame: string, deviceTimestampNs: string): DriverCallback => ({
    deviceFrame,
    frames: 512,
    deviceTimestampNs,
    callbackStartNs: String(Number(deviceTimestampNs) + 100),
    callbackEndNs: String(Number(deviceTimestampNs) + 500),
    deadlineNs: String(Number(deviceTimestampNs) + 10_666_667),
    xruns: 0,
    discontinuities: 0,
  });
  const trace: DriverTrace = {
    rawTrace: 'device.trace',
    complete: true,
    droppedEvents: 0,
    anchors: [
      { nativeFrame: '0', deviceFrame: '2048', evidence: 'first measured marker' },
      { nativeFrame: '1024', deviceFrame: '3072', evidence: 'final measured marker' },
    ],
    callbacks: [row('2048', '10000000'), row('2560', '20666667')],
  };
  expect(measureDriver(trace, 48000, 512, 1024)).toMatchObject({
    durations: [400, 400],
    missed: 0,
    xruns: 0,
    discontinuities: 0,
  });
  trace.anchors[0]!.deviceFrame = '2064';
  trace.anchors[1]!.deviceFrame = '3056';
  trace.anchors[1]!.nativeFrame = '992';
  expect(measureDriver(trace, 48000, 512, 992)).toMatchObject({ discontinuities: 0 });
  trace.anchors[1]!.deviceFrame = '3057';
  expect(() => measureDriver(trace, 48000, 512, 992)).toThrow('anchors disagree');
  trace.anchors[1]!.deviceFrame = '3056';
  trace.callbacks[1] = { ...row('2560', '31333334'), callbackEndNs: '43000000', xruns: 1 };
  expect(measureDriver(trace, 48000, 512, 992)).toMatchObject({
    missed: 1,
    xruns: 1,
    discontinuities: 1,
  });
  trace.droppedEvents = 1;
  expect(() => measureDriver(trace, 48000, 512, 992)).toThrow('incomplete');
});

it('checks attached AUHAL bytes even when the normalized callbacks are clean', () => {
  const directory = mkdtempSync(join(tmpdir(), 'blue-shared-device-'));
  try {
    const rate = 48000;
    const frames = 4 * hardwareBuffer;
    const { raw, insertSilentCallback } = writeCoreAudioFixture(
      directory,
      rate,
      hardwareBuffer,
      frames,
    );
    const driverPath = join(directory, 'driver.json');
    const normalized = spawnSync(process.execPath, [coreAudioConverter, directory], {
      encoding: 'utf8',
    });
    expect(normalized.status, normalized.stderr).toBe(0);
    const measure = () => measureDevice(directory, 'darwin', rate, hardwareBuffer, frames);
    expect(measure()).toMatchObject({
      driver: { missed: 0, xruns: 0, discontinuities: 0 },
      coreAudio: { matchedFrames: frames, callbackCount: 4, rawSha256: sha256(raw) },
    });

    const trace = readEvidence<DriverTrace>(driverPath);
    trace.callbacks[0]!.callbackEndNs = String(BigInt(trace.callbacks[0]!.callbackEndNs) + 1n);
    writeFileSync(driverPath, JSON.stringify(trace));
    expect(() => measure()).toThrow(Inconclusive);
    expect(() => measure()).toThrow('driver.json differs from the raw AUHAL capture');
    trace.callbacks[0]!.callbackEndNs = String(BigInt(trace.callbacks[0]!.callbackEndNs) - 1n);
    writeFileSync(driverPath, JSON.stringify(trace));

    // Insert one zero-filled period in the PCM and leave every callback row and
    // the normalized counters unchanged, like a device-side queue starvation.
    insertSilentCallback();
    const failed = {
      devicePcmFailure: expect.stringContaining('PCM anchors shifted by 512 frames'),
    };
    expect(measure()).toEqual(failed);

    // A fresh dropout prevents the converter from writing driver.json at all.
    rmSync(driverPath);
    expect(measure()).toEqual(failed);
  } finally {
    rmSync(directory, { recursive: true, force: true });
  }
});
