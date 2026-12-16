import { spawnSync } from 'node:child_process';
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { isAbsolute, join } from 'node:path';
import { expect, it } from 'vite-plus/test';
import { BlueData as AppProject } from '@blue/data';
import { BlueData } from '../../../blue-data/src/blue-data';
import {
  buildSharedPlaybackReference,
  type PerformedScoreTimeline,
  type PerformedTimelineAction,
} from '../../../blue-data/src/blue-data/shared-playback-reference';
import {
  makeLiveOrchestraFixture,
  orchestraTestBodies,
} from '../../../blue-data/src/blue-data/live-orchestra-test-fixtures';
import { GenericInstrument } from '../../../blue-data/src/instruments/generic-instrument';
import { Effect } from '../../../blue-data/src/mixer/effect';
import { prepareSharedScore } from '../../../blue-data/src/score/runtime-score';
import { GenericScore } from '../../../blue-data/src/sound-objects/generic-score';
import { TimeBehavior } from '../../../blue-data/src/sound-objects/time-behavior';
import { TimeDuration } from '../../../blue-data/src/time/time-duration';
import {
  assertExactRenderAudio,
  decodeWavFile,
} from '../../../blue-data/src/test-support/csd-render-fixtures';
import { reconcileMixerWithArrangement } from '../shared/project-editor';
import {
  attachedEvidence,
  decimal,
  Inconclusive,
  masterFile,
  maximum,
  measurement,
  percentile99,
  readEvidence,
  requireEvidence,
  sha256,
  verifyAttachedCoreAudio,
  verifyNativeCpu,
  type DriverTrace,
} from '../test-support/device-performance-evidence';
import { writeCoreAudioFixture } from '../test-support/coreaudio-device-fixture';
import {
  OrchestraMeasurementFailure,
  verifyOrchestraDeviceEdits,
  verifyOrchestraDriver,
  type OrchestraDeviceEdit,
  type OrchestraDeviceGesture,
} from '../test-support/live-orchestra-device-evidence';

const rates = [44100, 48000] as const;
const lifetimes = ['renderOnPlay', 'alwaysOn'] as const;
const profiles = ['score', 'clips', 'shared'] as const;
const tags = ['performance', 'real-engine'];
const block = 64;
const inserts = 48;
const passesPerBuffer = 8;
const coldBody = 'aCold oscili p5, p4\nblueMixerOut aCold, aCold * -0.25';
const invalidBody = 'aInvalid qualificationMissingOpcode p4\nblueMixerOut aInvalid, aInvalid';
const gestures: readonly OrchestraDeviceGesture[] = [
  { gesture: 'cold-install', outcome: 'applied', target: 3, sourceSha256: sha256(coldBody) },
  {
    gesture: 'apply',
    outcome: 'applied',
    target: 2,
    sourceSha256: sha256(orchestraTestBodies.revision),
  },
  { gesture: 'invalid', outcome: 'compile-failure', target: 2 },
  {
    gesture: 'undo',
    outcome: 'applied',
    target: 2,
    sourceSha256: sha256(orchestraTestBodies.lead),
    restores: 'startup',
  },
  {
    gesture: 'redo',
    outcome: 'applied',
    target: 2,
    sourceSha256: sha256(orchestraTestBodies.revision),
    restores: 'apply',
  },
  { gesture: 'retire', outcome: 'applied', target: 3 },
  { gesture: 'cancel', outcome: 'cancelled', target: 2 },
];

type Rate = (typeof rates)[number];
type Profile = (typeof profiles)[number];
type Lifetime = (typeof lifetimes)[number];
type Variant = 'unchanged' | 'edited';
type SourceAction = Exclude<PerformedTimelineAction, { kind: 'orchestra' | 'mixer' | 'revision' }>;

interface DeviceMachine {
  platform: NodeJS.Platform;
  arch: string;
  os: string;
  hardware: string;
  powerMode: string;
  displayLoad: string;
  driver: string;
  device: string;
  priority: string;
  plugins: string[];
  build: string;
  installerSha256: string;
  /** Exact text printed by the same stock binary used to render the reference. */
  csoundVersion: string;
  smallestBuffer: number;
  rawCalibration: string;
}

interface Manifest {
  version: 1;
  sampleRate: Rate;
  projectSha256: string;
  reservations: NonNullable<PerformedScoreTimeline['orchestraReservations']>;
  gestures: readonly OrchestraDeviceGesture[];
}

interface CapturedActions {
  version: 1;
  complete: boolean;
  overflow: boolean;
  orchestra: Array<
    Omit<Extract<PerformedTimelineAction, { kind: 'orchestra' }>, 'frame'> & { frame: string }
  >;
}

interface Observation {
  projectSha256: string;
  installerSha256: string;
  profile: Profile;
  lifetime: Lifetime;
  variant: Variant;
  sampleRate: Rate;
  ksmps: number;
  bufferFrames: number;
  deviceGeneration: string;
  startupLeadVersion: string;
  startupInserts: number;
  sourceCount: number;
  masterFrames: number;
  warmupFrames: number;
  endFrame: number;
  initialBeat: number;
  rawThreadTrace: string;
  rawPreparationTrace: string;
  rawSourceTrace: string;
  rawResourceTrace: string;
  cpuClock: string;
  steadyStartFrame: number;
  steadyEndFrame: number;
  steadyThreadCpuNs: string;
  peakResidentBytes: number;
  peakPrograms: number;
  peakCompiledSourceBytes: number;
  drainingAfterTail: number;
  releaseTailFrames: number;
  sourceActions: Array<
    | SourceAction
    | { kind: 'revision'; frame: number; order: number; revision: string; project: string }
  >;
  mixerActions: Array<{ frame: number; order: number; project: string }>;
}

function rootDirectory() {
  const path = process.env.BLUE_LIVE_ORCHESTRA_DEVICE_EVIDENCE_DIR;
  if (!path || !isAbsolute(path)) throw new Error('Set an absolute Orchestra evidence directory.');
  return path;
}

function scoreItem(text: string, duration: number) {
  const item = new GenericScore();
  item.setTimeBehavior(TimeBehavior.NONE);
  item.setSubjectiveDuration(TimeDuration.beats(duration));
  item.setScoreText(text);
  return item;
}

function makeWorkload(rate: Rate) {
  const { data, drumTrack, leadTrack, sceneId, drumClipId, leadClipId, group } =
    makeLiveOrchestraFixture({ statefulMixer: false });
  const properties = data.getProjectProperties();
  properties.sampleRate = properties.diskSampleRate = String(rate);
  data.setRenderEndTime(32);
  data.getMixer().setExtraRenderTime(2);
  const drum = (beat: number) => `i1 ${beat} 0.5 0.0625 0`;
  const lead = (beat: number) => `i2.125 ${beat} 2 220 0.125`;
  drumTrack.clearScoreObjects();
  drumTrack.push(
    scoreItem(Array.from({ length: 64 }, (_, index) => drum(index / 2)).join('\n'), 32),
  );
  leadTrack.clearScoreObjects();
  leadTrack.push(
    scoreItem(Array.from({ length: 16 }, (_, index) => lead(index * 2)).join('\n'), 32),
  );
  const cells = data.getClips();
  const setLoop = (clipId: string, trackId: string, score: string) =>
    cells.setCell(sceneId, {
      kind: 'clip',
      id: clipId,
      mode: 'loop',
      trackId,
      groupId: group.getUniqueId(),
      item: scoreItem(score, 4),
    });
  setLoop(drumClipId, drumTrack.getUniqueId(), [drum(0), drum(1), drum(2), drum(3)].join('\n'));
  setLoop(leadClipId, leadTrack.getUniqueId(), [lead(0), lead(2)].join('\n'));
  cells.scenes.push({
    id: 'qualification-cold',
    name: 'Play the cold instrument',
    color: '#536e91',
    cells: [],
  });
  cells.setCell('qualification-cold', {
    id: 'qualification-cold-clip',
    kind: 'clip',
    mode: 'oneShot',
    trackId: leadTrack.getUniqueId(),
    groupId: group.getUniqueId(),
    item: scoreItem('i3.125 0 1.5 440 0.0625', 2),
  });
  const channels = data.getMixer().getChannels();
  const chains = [channels[0]!, channels[1]!, data.getMixer().getMaster()].flatMap((channel) => [
    channel.getPreEffects(),
    channel.getPostEffects(),
  ]);
  chains.forEach((chain, lane) => {
    for (let index = 0; index < inserts / chains.length; index++) {
      const lag = (32 + index * 4 + lane) / rate;
      const effect = new Effect();
      effect.setName(`Qualification delay ${lane + 1}.${index + 1}`);
      effect.setCode(
        [
          `aTapLeft delay ain1, ${lag}`,
          `aTapRight delay ain2, ${lag + 8 / rate}`,
          'aout1 = ain1 * .875 + aTapLeft * .125',
          'aout2 = ain2 * .875 + aTapRight * .125',
        ].join('\n'),
      );
      chain.push(effect);
    }
  });
  const project = AppProject.loadFromString(data.saveToString());
  reconcileMixerWithArrangement(project);
  return BlueData.loadFromString(project.saveToString());
}

function prepare(root: string, rate: Rate) {
  const directory = join(root, 'workload', String(rate));
  mkdirSync(directory, { recursive: true });
  const project = makeWorkload(rate);
  const xml = project.saveToString();
  const prepared = prepareSharedScore(project, {
    liveMixer: { coldBank: true, coldInstrumentBank: true },
    liveOrchestra: { coldSources: true, coldTrackSources: true },
  });
  if (!prepared.eligible || !prepared.startup.liveOrchestra)
    throw new Error('Prepared workload needs a viable shared Orchestra layout.');
  const reservations = prepared.startup.liveOrchestra.definitions
    .filter(({ dormant }) => dormant)
    .map(({ publicId, owner }) => ({
      publicId,
      ...(owner.kind === 'track' ? { trackId: owner.trackId } : {}),
    }));
  const count = prepared.startup.liveMixer?.sites
    .flatMap(({ entries }) => entries)
    .filter((entry) => entry.kind === 'effect' && entry.slot !== null).length;
  expect(count).toBe(inserts);
  expect(
    reservations.some(({ publicId, trackId }) => publicId === 3 && trackId === undefined),
  ).toBe(true);
  const cold = new GenericInstrument();
  cold.setName('Qualification cold instrument');
  cold.setText(coldBody);
  const manifest: Manifest = {
    version: 1,
    sampleRate: rate,
    projectSha256: sha256(xml),
    reservations,
    gestures,
  };
  writeFileSync(join(directory, 'fixture.blue'), xml);
  writeFileSync(join(directory, 'cold-instrument.xml'), cold.saveAsXML().toXml());
  writeFileSync(join(directory, 'apply.orc'), orchestraTestBodies.revision);
  writeFileSync(join(directory, 'invalid.orc'), invalidBody);
  writeFileSync(join(directory, 'direct.csd'), project.toDiskCSD());
  writeFileSync(join(directory, 'manifest.json'), JSON.stringify(manifest, null, 2));
  return directory;
}

function verifyMachine(directory: string) {
  const machine = readEvidence<DeviceMachine>(join(directory, 'machine.json'));
  requireEvidence(
    machine.platform === process.platform &&
      machine.arch === process.arch &&
      ((machine.platform === 'darwin' && machine.arch === 'arm64') ||
        (['linux', 'win32'].includes(machine.platform) && machine.arch === 'x64')) &&
      Number.isSafeInteger(machine.smallestBuffer) &&
      machine.smallestBuffer > 0 &&
      machine.smallestBuffer <= 512 &&
      /^[a-f0-9]{64}$/.test(machine.installerSha256) &&
      !/\b(null|dummy)\b/i.test(machine.driver) &&
      [
        machine.os,
        machine.hardware,
        machine.powerMode,
        machine.displayLoad,
        machine.driver,
        machine.device,
        machine.priority,
        machine.build,
        machine.csoundVersion,
      ].every((value) => typeof value === 'string' && value.trim()) &&
      Array.isArray(machine.plugins),
    'Record the packaged build, physical output, operating conditions, and smallest supported buffer.',
  );
  attachedEvidence(directory, machine.rawCalibration);
  const stock = spawnSync('csound', ['--version'], { encoding: 'utf8' });
  const version = (stock.stdout + stock.stderr).match(
    /Csound version 7\..*\(double samples\).*/,
  )?.[0];
  requireEvidence(
    stock.status === 0 && version === machine.csoundVersion,
    'Use the recorded stock double Csound 7 build for the independent replay.',
  );
  return machine;
}

function loadActions(trial: string, observation: Observation, manifest: Manifest) {
  const raw = readEvidence<CapturedActions>(join(trial, 'master.bluemast.actions.json'));
  requireEvidence(
    raw.version === 1 && !raw.overflow && Array.isArray(raw.orchestra),
    'The native applied action record is incomplete.',
  );
  let edits: ReturnType<typeof verifyOrchestraDeviceEdits> | undefined;
  if (observation.variant === 'edited') {
    attachedEvidence(trial, observation.rawPreparationTrace);
    edits = verifyOrchestraDeviceEdits(
      readEvidence<OrchestraDeviceEdit[]>(join(trial, 'edits.json')),
      manifest.gestures,
      observation.deviceGeneration,
      observation.startupLeadVersion,
      observation.masterFrames,
      block,
    );
    requireEvidence(
      observation.mixerActions.length > 0,
      'Record the accepted mixer action during Orchestra edits.',
    );
  }
  requireEvidence(
    raw.orchestra.length === (edits?.applied.length ?? 0),
    'The edit receipts do not correspond to the native recorded changes.',
  );
  const actions: PerformedTimelineAction[] = [];
  raw.orchestra.forEach((change, index) => {
    const row = edits!.applied[index]!;
    const frame = Number(decimal(String(change.frame)));
    if (
      frame !== row.frame ||
      change.order !== row.order ||
      change.publicId !== row.target ||
      (change.operation === 'withdraw' ? undefined : sha256(change.body)) !== row.sourceSha256
    )
      throw new OrchestraMeasurementFailure(
        'The captured sound version did not match its native receipt.',
      );
    const onset = frame - observation.warmupFrames;
    requireEvidence(
      onset >= 0 && onset < observation.endFrame,
      'Each Orchestra edit must occur during the recorded performance.',
    );
    actions.push({ ...change, frame: onset });
  });
  const revisions = new Map<bigint, BlueData>();
  const loadProject = (name: string) =>
    BlueData.loadFromString(readFileSync(attachedEvidence(trial, name), 'utf8'));
  for (const action of observation.sourceActions) {
    if (action.kind === 'revision') {
      const revision = decimal(action.revision);
      revisions.set(revision, loadProject(action.project));
      actions.push({ kind: 'revision', frame: action.frame, order: action.order, revision });
    } else actions.push(action);
  }
  for (const { frame, order, project } of observation.mixerActions)
    actions.push({ kind: 'mixer', frame, order, mixer: loadProject(project).getMixer() });
  actions.sort((a, b) => a.frame - b.frame || a.order - b.order);
  const clipLaunch = actions.some(
    (action) =>
      action.kind === 'source' && action.changes.some(({ source }) => source.kind === 'clip'),
  );
  requireEvidence(
    (observation.profile !== 'score') === clipLaunch,
    'The captured source controls do not describe the selected Score and Clips profile.',
  );
  return { edits, actions, revisions };
}

function replayOrchestraTrial(
  trial: string,
  observation: Observation,
  manifest: Manifest,
  xml: string,
  master: ReturnType<typeof masterFile>,
) {
  const { edits, actions, revisions } = loadActions(trial, observation, manifest);
  const reference = buildSharedPlaybackReference(
    BlueData.loadFromString(xml),
    {
      initialBeat: observation.initialBeat,
      scoreParticipating: observation.profile !== 'clips',
      endFrame: observation.endFrame,
      actions,
      revisions,
      orchestraReservations: manifest.reservations,
    },
    undefined,
    observation.warmupFrames,
  );
  if (
    observation.variant === 'edited' &&
    !reference.notes.some(({ target }) => Math.trunc(target) === 3)
  )
    throw new OrchestraMeasurementFailure('The installed cold instrument had no accepted attack.');
  const replay = mkdtempSync(join(trial, 'stock-replay-'));
  writeFileSync(join(replay, 'performed.csd'), reference.csdText);
  const stock = spawnSync(
    'csound',
    ['-d', '-m0', '--format=wav:double', '-o', 'performed.wav', 'performed.csd'],
    { cwd: replay, encoding: 'utf8' },
  );
  writeFileSync(join(replay, 'csound.log'), (stock.stdout ?? '') + (stock.stderr ?? ''));
  requireEvidence(stock.status === 0, `Independent stock render failed in ${replay}.`);
  const wave = join(replay, 'performed.wav');
  assertExactRenderAudio(decodeWavFile(wave), master);
  return { edits, referenceSha256: sha256(readFileSync(wave)) };
}

function verifyTrial(
  trial: string,
  expected: { profile: Profile; lifetime: Lifetime; variant: Variant; rate: Rate; buffer: number },
  machine: Pick<DeviceMachine, 'platform' | 'installerSha256'>,
  manifest: Manifest,
  xml: string,
  previousEndNs: bigint,
) {
  const observation = readEvidence<Observation>(join(trial, 'observation.json'));
  const { profile, lifetime, variant, rate, buffer } = expected;
  requireEvidence(
    observation.projectSha256 === manifest.projectSha256 &&
      observation.installerSha256 === machine.installerSha256 &&
      observation.profile === profile &&
      observation.lifetime === lifetime &&
      observation.variant === variant &&
      observation.sampleRate === rate &&
      observation.ksmps === block &&
      observation.bufferFrames === buffer &&
      observation.startupInserts === inserts &&
      observation.sourceCount === 2 &&
      /^\d+$/.test(observation.deviceGeneration) &&
      /^\d+$/.test(observation.startupLeadVersion) &&
      [
        observation.warmupFrames,
        observation.endFrame,
        observation.masterFrames,
        observation.steadyStartFrame,
        observation.steadyEndFrame,
        observation.releaseTailFrames,
      ].every((frame) => Number.isSafeInteger(frame) && frame >= 0 && frame % block === 0) &&
      observation.endFrame > 0 &&
      observation.releaseTailFrames >= rate / 5 &&
      observation.masterFrames >=
        observation.warmupFrames + observation.endFrame + observation.releaseTailFrames &&
      observation.steadyStartFrame >= observation.warmupFrames &&
      observation.steadyEndFrame - observation.steadyStartFrame >= rate &&
      observation.steadyEndFrame < observation.masterFrames &&
      Array.isArray(observation.sourceActions) &&
      Array.isArray(observation.mixerActions) &&
      [
        observation.peakResidentBytes,
        observation.peakPrograms,
        observation.peakCompiledSourceBytes,
        observation.drainingAfterTail,
      ].every((value) => Number.isSafeInteger(value) && value >= 0),
    'The observation does not match the authored fixture, paired device profile or measured frame interval.',
  );
  if (
    observation.drainingAfterTail ||
    observation.peakPrograms > 1024 ||
    observation.peakCompiledSourceBytes > 16 * 1024 * 1024
  )
    throw new OrchestraMeasurementFailure(
      'A private source exceeded its resource budget or outlived the measured tail.',
    );
  attachedEvidence(trial, observation.rawSourceTrace);
  attachedEvidence(trial, observation.rawResourceTrace);
  verifyNativeCpu(
    attachedEvidence(trial, observation.rawThreadTrace),
    observation,
    machine.platform,
  );
  const master = masterFile(join(trial, 'master.bluemast'), rate, block);
  requireEvidence(
    master.frames === observation.masterFrames,
    'The native master frame count differs from the source trace.',
  );
  const { devicePcmFailure } = verifyAttachedCoreAudio(trial, machine.platform, buffer);
  if (devicePcmFailure) {
    try {
      replayOrchestraTrial(trial, observation, manifest, xml, master);
    } catch (error) {
      throw new OrchestraMeasurementFailure(
        `${devicePcmFailure}\nStock comparison: ${String(error)}`,
      );
    }
    throw new OrchestraMeasurementFailure(devicePcmFailure);
  }
  const trace = readEvidence<DriverTrace>(join(trial, 'driver.json'));
  attachedEvidence(trial, trace.rawTrace);
  const driver = verifyOrchestraDriver(trace, rate, buffer, master.frames);
  requireEvidence(
    driver.startNs > previousEndNs,
    'Measure alternating passes on one advancing hardware clock.',
  );
  const { edits, referenceSha256 } = replayOrchestraTrial(
    trial,
    observation,
    manifest,
    xml,
    master,
  );
  return {
    clockEnd: driver.endNs,
    steadyCorePercent:
      (Number(decimal(observation.steadyThreadCpuNs)) * rate * 100) /
      ((observation.steadyEndFrame - observation.steadyStartFrame) * 1e9),
    frames: master.frames,
    referenceSha256,
    masterSha256: sha256(readFileSync(join(trial, 'master.bluemast'))),
    p99CallbackNs: percentile99(driver.durations),
    worstCallbackNs: maximum(driver.durations),
    maxTimestampGapNs: driver.maxTimestampGapNs,
    preparationMs: edits?.preparationMs ?? [],
    confirmationMs: edits?.confirmationMs ?? [],
    appliedFrames: edits?.applied.map(({ frame }) => frame) ?? [],
    peakResidentBytes: observation.peakResidentBytes,
    peakPrograms: observation.peakPrograms,
    peakCompiledSourceBytes: observation.peakCompiledSourceBytes,
  };
}

function verify(root: string, rate: Rate, profile: Profile, lifetime: Lifetime) {
  const work = join(root, 'workload', String(rate));
  const xml = readFileSync(attachedEvidence(work, 'fixture.blue'), 'utf8');
  const manifest = readEvidence<Manifest>(join(work, 'manifest.json'));
  requireEvidence(
    manifest.version === 1 &&
      manifest.sampleRate === rate &&
      sha256(xml) === manifest.projectSha256 &&
      JSON.stringify(manifest.gestures) === JSON.stringify(gestures),
    'The prepared Orchestra workload changed.',
  );
  const directory = join(root, String(rate), profile, lifetime);
  const machine = verifyMachine(directory);
  const trials: Array<
    Omit<ReturnType<typeof verifyTrial>, 'clockEnd'> & {
      buffer: number;
      pass: number;
      variant: Variant;
    }
  > = [];
  const failures: string[] = [];
  const missing: string[] = [];
  for (const buffer of new Set([512, machine.smallestBuffer])) {
    const path = join(directory, String(buffer));
    const attempt = (label: string, f: () => void) => {
      try {
        f();
      } catch (error) {
        (error instanceof Inconclusive ? missing : failures).push(
          `${buffer}/${label} ${String(error)}`,
        );
      }
    };
    attempt('cold-start', () => {
      attachedEvidence(path, 'cold-start.json');
    });
    attempt('warmup', () => {
      attachedEvidence(path, 'warmup.json');
    });
    let previousEndNs = -1n;
    const cpu: Array<Partial<Record<Variant, number>>> = [];
    for (let pass = 1; pass <= passesPerBuffer; pass++) {
      const pair = Math.floor((pass - 1) / 2);
      const variant = (pass + pair) % 2 ? 'unchanged' : 'edited';
      const label = `pass-${pass}-${variant}`;
      attempt(label, () => {
        const { clockEnd, ...result } = verifyTrial(
          join(path, label),
          { profile, lifetime, variant, buffer, rate },
          machine,
          manifest,
          xml,
          previousEndNs,
        );
        previousEndNs = clockEnd;
        (cpu[pair] ??= {})[variant] = result.steadyCorePercent;
        trials.push({ buffer, pass, variant, ...result });
      });
    }
    const pairs = cpu.filter(
      ({ unchanged, edited }) => unchanged !== undefined && edited !== undefined,
    );
    if (pairs.length === passesPerBuffer / 2) {
      const delta =
        pairs.reduce((sum, pair) => sum + pair.edited! - pair.unchanged!, 0) / pairs.length;
      if (delta > 2)
        failures.push(`${buffer} paired steady CPU overhead is ${delta} percentage points.`);
    }
  }
  return {
    machine,
    trials,
    status: failures.length ? 'failed' : missing.length ? 'inconclusive' : 'passed',
    reasons: [...failures, ...missing],
  };
}

it('keeps a raw Orchestra dropout failure without a normalized driver record', () => {
  const trial = mkdtempSync(join(tmpdir(), 'blue-orchestra-device-'));
  try {
    const rate = 48000;
    const buffer = 512;
    const frames = 65536;
    const installerSha256 = sha256('synthetic build');
    const projectSha256 = sha256('synthetic project');
    const expected = {
      profile: 'score',
      lifetime: 'renderOnPlay',
      variant: 'unchanged',
      rate,
      buffer,
    } as const;
    const nativeCpu = {
      clock: 'CLOCK_THREAD_CPUTIME_ID',
      sampleRate: rate,
      ksmps: block,
      requestedStartFrame: 0,
      requestedEndFrame: rate,
      complete: true,
      samples: [
        { frame: 0, threadCpuNs: '100' },
        { frame: rate, threadCpuNs: '10000100' },
      ],
    };
    const observation: Observation = {
      profile: expected.profile,
      lifetime: expected.lifetime,
      variant: expected.variant,
      installerSha256,
      projectSha256,
      sampleRate: rate,
      ksmps: block,
      bufferFrames: buffer,
      deviceGeneration: '1',
      startupLeadVersion: '1',
      startupInserts: inserts,
      sourceCount: 2,
      masterFrames: frames,
      warmupFrames: 0,
      endFrame: rate,
      initialBeat: 0,
      rawThreadTrace: 'cpu.json',
      rawPreparationTrace: 'preparation.json',
      rawSourceTrace: 'source.json',
      rawResourceTrace: 'resource.json',
      cpuClock: nativeCpu.clock,
      steadyStartFrame: 0,
      steadyEndFrame: rate,
      steadyThreadCpuNs: '10000000',
      peakResidentBytes: 1,
      peakPrograms: 1,
      peakCompiledSourceBytes: 1,
      drainingAfterTail: 0,
      releaseTailFrames: 9600,
      sourceActions: [],
      mixerActions: [],
    };
    writeFileSync(join(trial, 'observation.json'), JSON.stringify(observation));
    writeFileSync(join(trial, observation.rawThreadTrace), JSON.stringify(nativeCpu));
    writeFileSync(join(trial, observation.rawSourceTrace), '{}');
    writeFileSync(join(trial, observation.rawResourceTrace), '{}');
    const { insertSilentCallback } = writeCoreAudioFixture(trial, rate, buffer, frames);
    const machine = { platform: 'darwin', installerSha256 } as const;
    const manifest: Manifest = {
      version: 1,
      sampleRate: rate,
      projectSha256,
      reservations: [],
      gestures,
    };
    const verify = () => verifyTrial(trial, expected, machine, manifest, '', -1n);
    expect(verify).toThrow(Inconclusive);

    insertSilentCallback();
    expect(verify).toThrow(OrchestraMeasurementFailure);
    expect(verify).toThrow(
      /PCM anchors shifted by 512 frames[\s\S]*Stock comparison:[^\n]*master\.bluemast\.actions\.json/,
    );
  } finally {
    rmSync(trial, { recursive: true, force: true });
  }
});

if (process.env.BLUE_LIVE_ORCHESTRA_DEVICE_MODE === 'prepare') {
  it.each(rates)('prepares the %i Hz Orchestra workload', { tags }, (rate) => {
    measurement({
      profile: String(rate),
      status: 'prepared',
      directory: prepare(rootDirectory(), rate),
    });
  });
} else {
  for (const rate of rates)
    for (const lifetime of lifetimes)
      for (const profile of profiles)
        it(`verifies ${rate} Hz ${profile} ${lifetime} Orchestra playback`, { tags }, () => {
          const name = `${rate}-${profile}-${lifetime}`;
          try {
            measurement({ profile: name, ...verify(rootDirectory(), rate, profile, lifetime) });
          } catch (error) {
            if (!(error instanceof Inconclusive)) throw error;
            measurement({ profile: name, status: 'inconclusive', reasons: [error.message] });
          }
        });
}
