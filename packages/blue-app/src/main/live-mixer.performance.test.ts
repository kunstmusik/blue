import { spawnSync } from 'node:child_process';
import { existsSync, mkdirSync, mkdtempSync, readFileSync, writeFileSync } from 'node:fs';
import { isAbsolute, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { expect, it } from 'vite-plus/test';
import { BlueData as AppProject } from '@blue/data';
import { reconcileMixerWithArrangement } from '../shared/project-editor';
import { BlueData } from '../../../blue-data/src/blue-data';
import { buildLiveMixerReference } from '../../../blue-data/src/blue-data/csd-performed-mixer';
import {
  buildSharedPlaybackReference,
  type PerformedTimelineAction,
} from '../../../blue-data/src/blue-data/shared-playback-reference';
import { createSharedPlaybackStemWav } from '../../../blue-data/src/test-support/shared-playback-project';
import { decodeWavFile } from '../../../blue-data/src/test-support/csd-render-fixtures';
import {
  verifyLiveMixerCapture,
  verifyLiveMixerEdits,
  verifyRoutingApply,
  type LiveMixerDeviceEdit,
} from '../test-support/live-mixer-device-edits';
import {
  routingApplyBody,
  acceptedMixerSnapshots,
  acceptedRouteSnapshots,
  routeGestures,
  coldStereoEffect,
  liveMixerWorkload,
  mixerGestures,
} from '../test-support/live-mixer-workload';
import {
  attachedEvidence,
  decimal,
  Inconclusive,
  masterFile,
  maximum,
  measureDriver,
  measurement,
  percentile99,
  readEvidence,
  requireEvidence,
  sha256,
  verifyNativeCpu,
  type DriverTrace,
} from '../test-support/device-performance-evidence';

const routing = process.env.BLUE_LIVE_MIXER_ROUTING === '1';
const sampleRate = routing && process.env.BLUE_LIVE_MIXER_DEVICE_RATE === '44100' ? 44100 : 48000;
const gestures = routing ? routeGestures : mixerGestures;
const snapshotsFor = routing ? acceptedRouteSnapshots : acceptedMixerSnapshots;
const pairsPerBuffer = routing ? 8 : 4;
const block = 64;
const profiles = ['score', 'clips', 'shared'] as const;
const lifetimes = ['renderOnPlay', 'alwaysOn'] as const;
const tags = ['performance', 'real-engine'];

interface DeviceProfile {
  platform: string;
  arch: string;
  os: string;
  cpu: string;
  csound: string;
  device: string;
  backend: string;
  build: string;
  installerSha256: string;
  smallestBuffer: number;
  rawCalibration: string;
}

type SourceEvent = Exclude<PerformedTimelineAction, { kind: 'revision' | 'mixer' }>;

interface Observation {
  profile: string;
  lifetime: string;
  variant: string;
  projectSha256: string;
  captureGeneration: string;
  sampleRate: number;
  ksmps: number;
  bufferFrames: number;
  startupInserts: number;
  rawThreadTrace: string;
  cpuClock: string;
  steadyStartFrame: number;
  steadyEndFrame: number;
  steadyThreadCpuNs: string;
  peakResidentBytes: number;
  rawResourceTrace: string;
  retainedOwnersAtStart: number;
  retainedOwnersAfterDrain: number;
  peakRetainedOwners: number;
  /** Frame-zero mapping recorded by the source transport, independent of the audio samples. */
  warmupFrames: number;
  endFrame: number;
  initialBeat: number;
  sourceEvents: SourceEvent[];
  sourceTrace: string;
}

class MeasuredFailure extends Error {}

const coreAudioConverter = fileURLToPath(
  new URL('../../../../scripts/performance/convert-coreaudio-fixture.mjs', import.meta.url),
);

function verifyCoreAudioCapture(trial: string, expectedBuffer: number) {
  const verified = spawnSync(
    process.execPath,
    [coreAudioConverter, trial, '--verify', String(expectedBuffer)],
    { encoding: 'utf8' },
  );
  if (verified.status === 2) throw new MeasuredFailure(verified.stderr.trim());
  requireEvidence(verified.status === 0, verified.stderr?.trim() || 'Invalid raw AUHAL capture.');
  const report = JSON.parse(verified.stdout) as {
    sampleRate: number;
    bufferFrames: number;
    closeFade: { startFrame: number; endFrame: number } | null;
  };
  requireEvidence(
    report.sampleRate === sampleRate && report.bufferFrames === expectedBuffer,
    'The captured AUHAL format differs from this physical trial.',
  );
  return report.closeFade;
}

function rootDirectory() {
  const path = process.env.BLUE_LIVE_MIXER_DEVICE_EVIDENCE_DIR;
  if (!path || !isAbsolute(path)) throw new Error('Set an absolute mixer evidence path.');
  return path;
}

function prepare(directory: string) {
  mkdirSync(directory, { recursive: true });
  const project = AppProject.loadFromString(liveMixerWorkload(sampleRate).saveToString());
  reconcileMixerWithArrangement(project);
  const xml = project.saveToString();
  const stem = createSharedPlaybackStemWav(sampleRate);
  if (routing)
    writeFileSync(join(directory, 'apply.orc'), routingApplyBody(BlueData.loadFromString(xml)));
  writeFileSync(join(directory, 'fixture.blue'), xml);
  writeFileSync(join(directory, 'stem.wav'), stem);
  writeFileSync(join(directory, 'cold-crossfeed.xml'), coldStereoEffect().saveAsXML().toXml());
  writeFileSync(join(directory, 'direct.csd'), project.toDiskCSD());
  writeFileSync(
    join(directory, 'workload.json'),
    JSON.stringify(
      { projectSha256: sha256(xml), stemSha256: sha256(stem), gestures, sampleRate },
      null,
      2,
    ),
  );
  expect(snapshotsFor(BlueData.loadFromString(xml))).toHaveLength(gestures.length);
}

function readAppliedEdits(directory: string, observation: Observation) {
  const lines = readFileSync(attachedEvidence(directory, 'edits.jsonl'), 'utf8').trim().split('\n');
  const rows = lines.map((line) => JSON.parse(line) as LiveMixerDeviceEdit);
  return verifyLiveMixerEdits(
    rows,
    observation.captureGeneration,
    observation.steadyEndFrame,
    block,
    routing,
  );
}

function compareAudio(
  directory: string,
  data: BlueData,
  profile: (typeof profiles)[number],
  observation: Observation,
  applied: readonly LiveMixerDeviceEdit[],
  stem: Uint8Array,
) {
  const master = masterFile(join(directory, 'master.bluemast'), sampleRate);
  const snapshots = snapshotsFor(data);
  const edits = applied.map((row, index) => ({
    kind: 'mixer' as const,
    frame: Number(row.sampleFrame) - observation.warmupFrames,
    order: row.order,
    mixer: snapshots[index]!,
  }));
  const actions = [...observation.sourceEvents, ...edits].sort(
    (a, b) => a.frame - b.frame || a.order - b.order,
  );
  requireEvidence(
    actions.every(
      (action) =>
        Number.isSafeInteger(action.frame) &&
        action.frame >= 0 &&
        action.frame < observation.endFrame &&
        action.frame % block === 0 &&
        Number.isSafeInteger(action.order),
    ),
    'The performed actions do not fall inside the measured performance.',
  );
  let csd: string;
  if (profile === 'score') {
    requireEvidence(
      !observation.warmupFrames && observation.sourceEvents.length === 0,
      'Capture whole-CSD Score from its first block.',
    );
    csd = buildLiveMixerReference(data, edits);
  } else {
    requireEvidence(
      observation.sourceEvents.some(
        (a) => a.kind === 'source' && a.changes.some((change) => change.source.kind === 'clip'),
      ),
      'Record an actual accepted clip launch and its entry phase.',
    );
    csd = buildSharedPlaybackReference(
      data,
      {
        initialBeat: observation.initialBeat,
        scoreParticipating: profile === 'shared',
        ...(profile === 'clips' ? { clipTiming: 'standalone' as const } : {}),
        endFrame: observation.endFrame,
        actions,
      },
      undefined,
      observation.warmupFrames,
    ).csdText;
  }
  const replay = mkdtempSync(join(directory, 'stock-replay-'));
  writeFileSync(join(replay, 'stem.wav'), stem);
  writeFileSync(join(replay, 'performed.csd'), csd);
  const stock = spawnSync(
    'csound',
    ['-d', '-m0', '--format=wav:double', '-o', 'performed.wav', 'performed.csd'],
    { cwd: replay, encoding: 'utf8' },
  );
  writeFileSync(join(replay, 'stock.log'), (stock.stdout ?? '') + (stock.stderr ?? ''));
  requireEvidence(
    stock.status === 0,
    'Stock Csound replay failed. See ' + join(replay, 'stock.log'),
  );
  verifyLiveMixerCapture(
    decodeWavFile(join(replay, 'performed.wav')),
    master,
    observation.warmupFrames + observation.endFrame,
  );
  return {
    frames: master.frames,
    referenceSha256: sha256(readFileSync(join(replay, 'performed.wav'))),
  };
}

function verify(
  root: string,
  profile: (typeof profiles)[number],
  lifetime: (typeof lifetimes)[number],
) {
  const work = join(root, 'workload');
  const original = readFileSync(attachedEvidence(work, 'fixture.blue'), 'utf8');
  // Reproduce the application’s source-strip summing order for existing device fixtures, too.
  const openedProject = AppProject.loadFromString(original);
  reconcileMixerWithArrangement(openedProject);
  const loadedXml = openedProject.saveToString();
  const stem = readFileSync(attachedEvidence(work, 'stem.wav'));
  const manifest = readEvidence<{
    projectSha256: string;
    stemSha256: string;
    gestures: string[];
    sampleRate?: number;
  }>(join(work, 'workload.json'));
  requireEvidence(
    JSON.stringify(manifest.gestures) === JSON.stringify(gestures) &&
      (manifest.sampleRate ?? 48000) === sampleRate &&
      sha256(original) === manifest.projectSha256 &&
      sha256(stem) === manifest.stemSha256 &&
      stem.equals(createSharedPlaybackStemWav(sampleRate)),
    'Original workload bytes changed.',
  );
  const directory = join(root, profile + '-' + lifetime);
  const machine = readEvidence<DeviceProfile>(join(directory, 'profile.json'));
  requireEvidence(
    machine.platform === process.platform &&
      machine.arch === process.arch &&
      ['darwin', 'linux', 'win32'].includes(machine.platform) &&
      Number.isSafeInteger(machine.smallestBuffer) &&
      machine.smallestBuffer > 0 &&
      machine.smallestBuffer <= 512 &&
      /^[a-f0-9]{64}$/.test(machine.installerSha256) &&
      [
        machine.os,
        machine.cpu,
        machine.csound,
        machine.device,
        machine.backend,
        machine.build,
      ].every((v) => typeof v === 'string' && v.trim()) &&
      !/\b(null|dummy)\b/i.test(machine.backend),
    'Record this packaged build, physical output and negotiated buffer settings.',
  );
  attachedEvidence(directory, machine.rawCalibration);
  const stock = spawnSync('csound', ['--version'], { encoding: 'utf8' });
  requireEvidence(
    stock.status === 0 &&
      /Csound version 7\..*\(double samples\)/.test(stock.stdout + stock.stderr),
    'Use a stock double Csound 7 CLI.',
  );
  const passes = [];
  const failures: string[] = [];
  let missing = 0;
  for (const buffer of new Set([512, machine.smallestBuffer])) {
    const pairs: number[] = [];
    let lastEnd = -1n;
    for (let pair = routing ? 0 : 1; pair <= pairsPerBuffer; pair++) {
      const cpu: Record<string, number> = {};
      const variants = pair % 2 ? ['direct', 'interactive'] : ['interactive', 'direct'];
      if (routing) variants.splice(1, 0, 'unchanged');
      for (const variant of variants) {
        const trial = join(directory, String(buffer), 'pair-' + pair, variant);
        if (!existsSync(join(trial, 'observation.json'))) {
          missing++;
          continue;
        }
        const o = readEvidence<Observation>(join(trial, 'observation.json'));
        requireEvidence(
          o.profile === profile &&
            o.lifetime === lifetime &&
            o.variant === variant &&
            o.projectSha256 === manifest.projectSha256 &&
            o.sampleRate === sampleRate &&
            o.ksmps === block &&
            o.bufferFrames === buffer &&
            o.startupInserts === 48 &&
            !!o.cpuClock &&
            /^\d+$/.test(o.captureGeneration) &&
            Number.isSafeInteger(o.endFrame) &&
            o.endFrame > 0 &&
            Number.isSafeInteger(o.warmupFrames) &&
            o.warmupFrames >= 0 &&
            Array.isArray(o.sourceEvents) &&
            Number.isSafeInteger(o.steadyStartFrame) &&
            o.steadyStartFrame >= o.warmupFrames &&
            Number.isSafeInteger(o.steadyEndFrame) &&
            o.steadyEndFrame - o.steadyStartFrame >= sampleRate &&
            Number.isSafeInteger(o.peakResidentBytes) &&
            o.peakResidentBytes > 0 &&
            [o.retainedOwnersAtStart, o.retainedOwnersAfterDrain, o.peakRetainedOwners].every(
              (n) => Number.isSafeInteger(n) && n >= 0,
            ) &&
            o.peakRetainedOwners >= o.retainedOwnersAtStart,
          'Missing matched load, steady CPU interval, active source, generation or resource observations.',
        );
        verifyNativeCpu(attachedEvidence(trial, o.rawThreadTrace), o, machine.platform);
        attachedEvidence(trial, o.rawResourceTrace);
        attachedEvidence(trial, o.sourceTrace);
        const edits =
          variant === 'interactive'
            ? readAppliedEdits(trial, o)
            : { rows: [], readyMs: [], appliedMs: [], readyToAppliedFrames: [] };
        const concurrent =
          routing && variant === 'interactive'
            ? verifyRoutingApply(
                edits.rows,
                readEvidence(attachedEvidence(trial, 'apply.json')),
                sha256(routingApplyBody(BlueData.loadFromString(loadedXml))),
                o.warmupFrames + o.endFrame,
                block,
              )
            : undefined;
        const capture = compareAudio(
          trial,
          BlueData.loadFromString(loadedXml),
          profile,
          o,
          edits.rows,
          stem,
        );
        let coreAudioCloseFade: ReturnType<typeof verifyCoreAudioCapture> | undefined;
        if (machine.platform === 'darwin' && existsSync(join(trial, 'coreaudio.trace'))) {
          try {
            coreAudioCloseFade = verifyCoreAudioCapture(trial, buffer);
          } catch (error) {
            // A physical PCM gap can prevent generation of driver.json. Keep
            // the failure and prior observations even if later trials stop.
            if (!(error instanceof MeasuredFailure)) throw error;
            failures.push(trial + ': ' + error.message);
            continue;
          }
        }
        const trace = readEvidence<DriverTrace>(join(trial, 'driver.json'));
        attachedEvidence(trial, trace.rawTrace);
        const driver = measureDriver(trace, sampleRate, buffer, capture.frames);
        requireEvidence(
          driver.startNs > lastEnd && o.steadyStartFrame >= 0 && o.steadyEndFrame < capture.frames,
          'Physical runs must alternate on one clock and cover the measured steady interval.',
        );
        lastEnd = driver.endNs;
        const cpuNs = decimal(o.steadyThreadCpuNs);
        requireEvidence(
          cpuNs > 0n,
          'Capture elapsed performing-thread CPU time for the steady interval.',
        );
        cpu[variant] =
          (Number(cpuNs) / (((o.steadyEndFrame - o.steadyStartFrame) * 1e9) / sampleRate)) * 100;
        if (driver.missed || driver.xruns || driver.discontinuities)
          failures.push(trial + ': audio deadline, xrun or gap.');
        if (edits.rows.length) {
          requireEvidence(
            capture.frames - Number(edits.rows.at(-1)!.sampleFrame) >=
              Math.max(2, Math.round(sampleRate * 0.01)) + block,
            'Capture the completed fade and one control block for processor release after Redo.',
          );
          if (o.retainedOwnersAfterDrain > o.retainedOwnersAtStart + 1)
            failures.push(trial + ': superseded owners outlived the retirement interval.');
        }
        passes.push({
          pair,
          variant,
          buffer,
          ...capture,
          steadyCorePercent: cpu[variant],
          coreAudioCloseFade,
          p99CallbackNs: percentile99(driver.durations),
          worstCallbackNs: maximum(driver.durations),
          missed: driver.missed,
          xruns: driver.xruns,
          gaps: driver.discontinuities,
          maxTimestampGapNs: driver.maxTimestampGapNs,
          requestToReadyMs: edits.readyMs,
          readyToReceiptMs: edits.appliedMs,
          readyToAppliedFrames: edits.readyToAppliedFrames,
          appliedFrames: edits.rows.map((row) => row.sampleFrame),
          concurrentApply: concurrent,
          peakResidentBytes: o.peakResidentBytes,
          peakRetainedOwners: o.peakRetainedOwners,
        });
      }
      const dynamic = routing ? cpu.unchanged : cpu.interactive;
      if (pair > 0 && dynamic !== undefined && cpu.direct !== undefined) {
        pairs.push(dynamic - cpu.direct);
      }
    }
    if (pairs.length !== pairsPerBuffer) continue;
    const meanDelta = pairs.reduce((sum, v) => sum + v, 0) / pairs.length;
    if (sampleRate === 48000 && meanDelta > 2)
      failures.push(
        buffer +
          ' frames: paired steady CPU overhead ' +
          meanDelta +
          ' percentage points exceeds 2.',
      );
  }
  return {
    machine,
    passes,
    status: failures.length ? 'failed' : missing ? 'inconclusive' : 'passed',
    reasons: [
      ...failures,
      ...(missing ? [`Missing observations for ${missing} planned trials.`] : []),
    ],
  };
}

if (process.env.BLUE_LIVE_MIXER_DEVICE_MODE === 'prepare') {
  it('prepares the shared 48-insert mixer project and original input', { tags }, () => {
    const directory = join(rootDirectory(), 'workload');
    prepare(directory);
    measurement({ profile: 'live-mixer', status: 'prepared', directory });
  });
} else {
  for (const profile of profiles)
    for (const lifetime of lifetimes) {
      it('measures ' + profile + ' ' + lifetime + ' during mixer edits', { tags }, () => {
        try {
          measurement({
            profile: profile + '-' + lifetime,
            ...verify(rootDirectory(), profile, lifetime),
          });
        } catch (error) {
          if (!(error instanceof Inconclusive) && !(error instanceof MeasuredFailure)) throw error;
          measurement({
            profile: profile + '-' + lifetime,
            status: error instanceof MeasuredFailure ? 'failed' : 'inconclusive',
            reasons: [error.message],
          });
        }
      });
    }
}
