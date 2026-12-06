import { reportPerformance } from '../test-support/performance';
import { execFileSync, spawn } from 'node:child_process';
import { existsSync } from 'node:fs';
import { mkdtemp, rm } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import * as path from 'node:path';
import { afterEach, beforeEach, describe, expect, it } from 'vite-plus/test';
import {
  BlueData,
  Channel,
  CurveType,
  GenericInstrument,
  PianoNote,
  PianoRoll,
  PolyObject,
  TrackLayerGroup,
  resolveMixerGateIntent,
  TimeBehavior,
  TimeDuration,
  TimePosition,
  prepareRuntimeScore,
  type RuntimeScorePreparation,
} from '@blue/data';
import { decodeWavFile } from '@blue/data/test-support';
import {
  AutomationCurveCode,
  type EngineClient,
  type RuntimeScoreCandidate,
  type RuntimeScoreOwner,
  type RuntimeScoreRejection,
} from '@blue/engine-client';
import { allocateTcpEndpointPair } from './engine-endpoints';
import { developmentEnginePath } from './engine-runtime';
import { EngineSession } from './engine-session';
import { MixerGatePublisher } from './mixer-mute-solo-runtime';
import { ProjectHistory } from './project-history';
import { ProjectRuntimeReconciliation } from './project-runtime-reconciliation';
import { ProjectSession } from './project-session';
import { RuntimeScorePublisher } from './runtime-score-publication';
import { createProjectEditorSnapshot } from '../shared/project-editor';
import { getRuntimeScoreSourceIdentity } from '../shared/project-editor/identity';
import type { MeterFramePayload } from '../shared/meter-types';

const TEST_AUDIO_OPTIONS = ['-+rtaudio=null', '-odac', '-d'];
const RUNTIME_SCORE_DUE_BURST_COUNT = 64;

function findRepositoryRoot(): string {
  let current = process.cwd();
  while (true) {
    if (existsSync(path.join(current, 'native', 'blue-engine'))) return current;
    const parent = path.dirname(current);
    if (parent === current) return process.cwd();
    current = parent;
  }
}

function resolveAcceptanceEnginePath(): string | null {
  const repositoryRoot = findRepositoryRoot();
  const configuredPath = process.env.BLUE_ENGINE_PATH?.trim();
  const executableName = process.platform === 'win32' ? 'blue-engine.exe' : 'blue-engine';
  const candidates = [
    configuredPath
      ? path.isAbsolute(configuredPath)
        ? configuredPath
        : path.resolve(repositoryRoot, configuredPath)
      : null,
    developmentEnginePath(repositoryRoot, process.platform, process.arch),
    path.join(
      repositoryRoot,
      'native',
      'blue-engine',
      `build-${process.platform}-${process.arch}-release`,
      executableName,
    ),
    path.join(
      repositoryRoot,
      'native',
      'blue-engine',
      `build-${process.platform}-${process.arch}-debug`,
      executableName,
    ),
    path.join(
      repositoryRoot,
      'native',
      'blue-engine',
      `build-${process.platform}-${process.arch}`,
      executableName,
    ),
  ].filter((candidate): candidate is string => candidate !== null);

  return candidates.find((candidate) => existsSync(candidate)) ?? null;
}

function isTrackedRuntimeScoreEngineReady(candidatePath: string | null): boolean {
  if (!candidatePath) return false;
  try {
    const stdout = execFileSync(candidatePath, ['--probe-csound', '--json'], {
      encoding: 'utf8',
      stdio: ['ignore', 'pipe', 'ignore'],
      timeout: 5000,
    });
    const parsed = JSON.parse(stdout) as {
      ready?: unknown;
      engine?: { features?: string[] };
      csound?: { runtimeScoreHost?: string };
    };
    return (
      parsed.ready === true &&
      Boolean(parsed.engine?.features?.includes('runtime-score-v6')) &&
      Boolean(parsed.engine?.features?.includes('runtime-score-channel-order-v1')) &&
      Boolean(parsed.engine?.features?.includes('mixer-metering-v1')) &&
      parsed.csound?.runtimeScoreHost === 'available'
    );
  } catch {
    return false;
  }
}

const enginePath = resolveAcceptanceEnginePath();
const isTrackedRuntimeScoreReady = isTrackedRuntimeScoreEngineReady(enginePath);

if (process.env.BLUE_REQUIRE_TRACKED_PERFORMANCE_ENGINE === '1' && !isTrackedRuntimeScoreReady) {
  throw new Error(
    'Performance setup failure: Build Blue Engine with the Csound 7 plugin SDK and select a compatible stock library (runtimeScoreHost=available).',
  );
}

function extractCsdSections(csdText: string): {
  orchestra: string;
  score: string;
} {
  const orcMatch = /<CsInstruments>([\s\S]*?)<\/CsInstruments>/.exec(csdText);
  const scoMatch = /<CsScore>([\s\S]*?)<\/CsScore>/.exec(csdText);
  return {
    orchestra: orcMatch?.[1]?.trim() ?? '',
    score: scoMatch?.[1]?.trim() ?? '',
  };
}

function makeWireCandidate(
  prepared: Extract<RuntimeScorePreparation, { eligible: true }>,
  owner: RuntimeScoreOwner,
  revision: bigint,
  expectedAppliedRevision: bigint,
  keys: Map<string, bigint>,
): RuntimeScoreCandidate {
  const events = prepared.events.map((event) => {
    let key = keys.get(event.key);
    if (key === undefined) {
      key = BigInt(keys.size + 1);
      keys.set(event.key, key);
    }
    return {
      key,
      startBeat: event.startBeat,
      endBeat: event.endBeat,
      pfields: event.pfields,
    };
  });
  return {
    owner,
    revision,
    expectedAppliedRevision,
    endBeat: prepared.endBeat,
    tailSeconds: prepared.tailSeconds,
    tempo: prepared.tempo,
    events,
    automations: [],
  };
}

async function waitForCondition(
  predicate: () => boolean | Promise<boolean>,
  timeoutMs: number,
  intervalMs = 1,
): Promise<void> {
  const deadline = performance.now() + timeoutMs;
  while (performance.now() < deadline) {
    if (await predicate()) return;
    await new Promise((resolve) => setTimeout(resolve, intervalMs));
  }
  if (!(await predicate())) {
    throw new Error(`Timed out after ${timeoutMs} ms waiting for Runtime Score condition`);
  }
}

async function verifyBoundaryRejection(client: EngineClient, candidate: RuntimeScoreCandidate) {
  const { owner, expectedAppliedRevision } = candidate;
  const before = await client.getRuntimeScoreStatus(owner);
  if (!before.ok) throw new Error(before.message);
  expect(before.status.frame).toBeGreaterThan(0n);
  const commandId = before.status.lastCommandId + 1n;
  const loop = { startBeat: 0, endBeat: 1 / 48000 };
  const control = {
    owner,
    commandId,
    requiredAppliedRevision: expectedAppliedRevision,
    kind: 'set-loop' as const,
    loop,
  };
  expect(await client.controlRuntimeScore(control)).toMatchObject({
    ok: true,
    result: { code: 'admitted' },
  });
  const rejectedCommand = { code: 'rejected', effectiveFrame: 0n, identity: commandId };
  await waitForCondition(async () => {
    const lookup = await client.getRuntimeScoreStatus(owner, commandId);
    if (!lookup.ok) throw new Error(lookup.message);
    if (lookup.status.result.code === 'admitted') return false;
    expect(lookup.status.frame).toBeGreaterThanOrEqual(before.status.frame);
    expect(lookup.status.result).toEqual(rejectedCommand);
    return true;
  }, 5000);
  expect(await client.controlRuntimeScore(control)).toMatchObject({
    ok: true,
    result: rejectedCommand,
  });

  const delayedSeek = {
    owner,
    commandId: commandId + 1n,
    requiredAppliedRevision: expectedAppliedRevision,
    kind: 'seek' as const,
    positionBeat: 4,
  };
  const unseen = { identity: delayedSeek.commandId, code: 'not-seen', effectiveFrame: 0n };
  expect(await client.getRuntimeScoreStatus(owner, delayedSeek.commandId)).toMatchObject({
    ok: true,
    status: { lastCommandId: commandId, result: unseen },
  });
  expect(await client.resolveRuntimeScoreCommand(owner, delayedSeek.commandId)).toMatchObject({
    ok: true,
    status: { lastCommandId: delayedSeek.commandId, result: unseen },
  });
  expect(await client.controlRuntimeScore(delayedSeek)).toMatchObject({
    ok: true,
    result: { ...unseen, code: 'rejected' },
  });
  expect(await client.resolveRuntimeScoreCommand(owner, delayedSeek.commandId)).toMatchObject({
    ok: true,
    status: { result: unseen },
  });

  const revision = { ...candidate, loop: { ...loop, enabled: true } };
  expect(await client.publishRuntimeScore(revision)).toMatchObject({
    ok: true,
    result: { code: 'admitted' },
  });
  await waitForCondition(async () => {
    const retry = await client.publishRuntimeScore(revision);
    if (!retry.ok) throw new Error(retry.message);
    if (retry.result.code === 'admitted') return false;
    expect(retry.result).toEqual({
      identity: revision.revision,
      code: 'rejected',
      effectiveFrame: 0n,
      rejection: { kind: 'invalid-transport' },
    });
    return true;
  }, 5000);
  const resolve = async (id: bigint, code: string) => {
    expect(await client.resolveRuntimeScorePublication(owner, id)).toMatchObject({
      ok: true,
      status: { owner, appliedRevision: expectedAppliedRevision, result: { identity: id, code } },
    });
  };
  await resolve(revision.revision, 'rejected');
  await resolve(expectedAppliedRevision, 'applied');
  const abandoned = revision.revision + 1n;
  await resolve(abandoned, 'not-seen');
  expect(await client.publishRuntimeScore({ ...candidate, revision: abandoned })).toMatchObject({
    ok: true,
    result: { identity: abandoned, code: 'dependency' },
  });
  const rejectionCases: [Partial<RuntimeScoreCandidate>, RuntimeScoreRejection][] = [
    [
      {
        revision: abandoned + 1n,
        automations: [
          {
            name: 'unbound_gain',
            curve: AutomationCurveCode.LINEAR,
            enabled: true,
            resolutionDecimal: '-1',
            points: [
              { time: 0, value: 0 },
              { time: 1, value: 1 },
            ],
          },
        ],
      },
      { kind: 'missing-channel', channel: 'unbound_gain' },
    ],
    [
      {
        revision: abandoned + 2n,
        events: Array.from({ length: 65 }, (_, index) => ({
          key: BigInt(index + 1),
          startBeat: 4,
          endBeat: 5,
          pfields: [1, 0, 1, 440, 0],
        })),
      },
      { kind: 'starts-per-block', limit: 64 },
    ],
  ];
  for (const [changes, rejection] of rejectionCases) {
    const edit = { ...candidate, ...changes };
    // Drop the delivered reply. Recovery must identify the original failure from the sidecar.
    await client.publishRuntimeScore(edit);
    const result = { identity: edit.revision, code: 'rejected', effectiveFrame: 0n, rejection };
    expect(await client.resolveRuntimeScorePublication(owner, edit.revision)).toMatchObject({
      ok: true,
      status: { owner, appliedRevision: expectedAppliedRevision, transport: 'playing', result },
    });
    expect(await client.publishRuntimeScore(edit)).toMatchObject({ ok: true, result });
  }
  await resolve(abandoned, 'not-seen');
  expect(await client.getRuntimeScoreStatus(owner)).toMatchObject({
    ok: true,
    status: { appliedRevision: expectedAppliedRevision, transport: 'playing' },
  });
}

describe.skipIf(!isTrackedRuntimeScoreReady)(
  'Runtime Score real-engine scheduling & live edit performance (T038)',
  () => {
    let activeSession: EngineSession | null = null;
    let previousTestProfileEnv: string | undefined;

    beforeEach(() => {
      previousTestProfileEnv = process.env.BLUE_RUNTIME_SCORE_TEST_PROFILE;
      if (process.platform !== 'darwin' || process.arch !== 'arm64') {
        process.env.BLUE_RUNTIME_SCORE_TEST_PROFILE = '1';
      }
    });

    afterEach(async () => {
      if (activeSession) {
        try {
          await activeSession.shutdown('runtime-score-perf-cleanup');
        } catch {
          // Best-effort cleanup
        }
        activeSession = null;
      }
      if (previousTestProfileEnv === undefined) {
        delete process.env.BLUE_RUNTIME_SCORE_TEST_PROFILE;
      } else {
        process.env.BLUE_RUNTIME_SCORE_TEST_PROFILE = previousTestProfileEnv;
      }
    });

    function createReferenceProject() {
      const data = new BlueData();
      const props = data.getProjectProperties();
      props.sampleRate = '48000';
      props.ksmps = '64';
      props.useZeroDbFS = true;
      props.zeroDbFS = '1';
      data.setRenderStartTime(0);
      data.setRenderEndTime(60);

      const mixer = data.getMixer();
      mixer.setEnabled(true);
      const channel = new Channel();
      channel.setName('1');
      channel.setAssociation('1');
      channel.setOutChannel('Master');
      channel.setLevel(0);
      mixer.getChannels().push(channel);

      const instrument = new GenericInstrument();
      instrument.setName('RuntimeScorePerfOsc');
      instrument.setText('aout oscili p5, p4\nblueMixerOut aout, aout');
      data.getArrangement().addInstrument(instrument, '1');

      data.getScore().length = 0;
      const group = new PolyObject(true);
      const layer = group.newLayerAt(0);
      const roll = new PianoRoll();
      roll.setName('RuntimeScorePerfRoll');
      roll.setInstrumentId('1');
      roll.setTimeBehavior(TimeBehavior.NONE);
      roll.setStartTime(TimePosition.beats(0));
      roll.setSubjectiveDuration(TimeDuration.beats(60));
      roll.setNoteTemplate('i <INSTR_ID> <START> <DUR> 440 0');

      const note = new PianoNote();
      note.initFields(roll.getFieldDefinitions());
      note.setOctave(8);
      note.setScaleDegree(0);
      note.setStart(0);
      note.setDuration(60);
      note.setNoteTemplate('i <INSTR_ID> <START> <DUR> 440 0');
      roll.addNote(note);

      layer.push(roll);
      data.getScore().push(group);
      return { data, roll, instrument };
    }

    async function spawnRealtimeEngine(profileBlocks: boolean): Promise<EngineSession> {
      const transport = process.platform === 'win32' ? 'tcp' : 'ipc';
      const endpointPair =
        transport === 'tcp' ? await allocateTcpEndpointPair({ basePort: 48000 }) : null;
      const session = new EngineSession(
        {
          kind: 'realtime',
          enginePath: enginePath!,
          transport,
          port: endpointPair?.controlPort,
          pubPort: endpointPair?.pubPort,
          extraArgs: [
            '--disable-shared-memory',
            '--disable-channel-mirroring',
            '--disable-thread-priority-elevation',
          ],
        },
        {
          spawn: (command, args, options) =>
            spawn(command, args, {
              ...options,
              env: { ...process.env, BLUE_RUNTIME_SCORE_PROFILE_BLOCKS: profileBlocks ? '1' : '0' },
            }),
        },
      );
      await session.spawn();
      const ready = await session.awaitReady();
      if (ready.status !== 'ready') {
        throw new Error(ready.errorMessage ?? 'Blue Engine did not become ready');
      }
      activeSession = session;
      return session;
    }

    async function renderNoteOnset(
      wavPath: string,
      csd: string,
      prepared?: Extract<RuntimeScorePreparation, { eligible: true }>,
    ): Promise<number> {
      const session = await spawnRealtimeEngine(false);
      const client = session.getClient()!;
      try {
        const outputPath = wavPath.replaceAll('\\', '/').replaceAll('"', '\\"');
        const options = prepared ? TEST_AUDIO_OPTIONS : ['-W', '-f', `-o"${outputPath}"`];
        for (const option of options) {
          expect(await client.setOption(option)).toMatchObject({ ok: true });
        }
        const { orchestra, score } = extractCsdSections(csd);
        // The qualified runtime uses the null DAC. Record its final output at every k-cycle.
        const capture = `\ninstr TempoCapture\naLeft, aRight monitor\nfout "${outputPath}", 16, aLeft, aRight\nendin`;
        expect(await client.compileOrc(prepared ? orchestra + capture : orchestra)).toMatchObject({
          ok: true,
        });
        expect(
          await client.readScore(prepared ? 'i"TempoCapture" 0 -1\n' + score : score),
        ).toMatchObject({
          ok: true,
        });
        if (prepared) {
          const readiness = await client.getRuntimeScoreStatus();
          if (!readiness.ok) throw new Error(readiness.message);
          const owner = { sessionId: 1n, generation: readiness.status.owner.generation };
          const candidate = makeWireCandidate(prepared, owner, 1n, 0n, new Map());
          expect(await client.publishRuntimeScore(candidate)).toMatchObject({
            ok: true,
            result: { code: 'admitted' },
          });
          expect(
            await client.controlRuntimeScore({
              owner,
              commandId: 1n,
              requiredAppliedRevision: 1n,
              kind: 'play',
              positionBeat: prepared.startBeat,
            }),
          ).toMatchObject({ ok: true, result: { code: 'admitted' } });
        }
        expect(await client.start()).toMatchObject({ ok: true });
        await waitForCondition(async () => {
          const state = await client.getEngineState();
          return state.ok && state.state?.running === false;
        }, 5000);
      } finally {
        await session.shutdown('tempo-render-complete');
        activeSession = null;
      }
      const wav = decodeWavFile(wavPath);
      expect(wav.sampleRate).toBe(48000);
      const firstSample = wav.samples.findIndex((sample) => Math.abs(sample) > 0.001);
      expect(firstSample).toBeGreaterThanOrEqual(0);
      return Math.floor(firstSample / wav.channels);
    }

    it.each([
      {
        name: 'conflicting project map',
        global: 't 0 120',
        project: 60,
        start: 0,
        note: 2,
        seconds: 1,
        eligible: false,
      },
      {
        name: 'ramp from a nonzero start',
        global: 't 0 60 4 120',
        start: 2,
        note: 4,
        seconds: 1.75,
        eligible: false,
      },
      {
        name: 'disordered points',
        global: 't 0 60 4 90 2 120',
        start: 0,
        note: 2,
        seconds: 2,
        eligible: false,
      },
      {
        name: 'ordered matching maps',
        global: 't 0 60 4 120',
        project: 'ramp',
        start: 0,
        note: 2,
        seconds: 1.75,
        eligible: true,
      },
      {
        name: 'matching constant maps',
        global: 't 0 120',
        project: 120,
        start: 0,
        note: 2,
        seconds: 1,
        eligible: true,
      },
      {
        name: 'ordered global ramp',
        global: 't 0 60 4 120',
        start: 0,
        note: 2,
        seconds: 1.75,
        eligible: true,
      },
      {
        name: 'constant tempo from a nonzero start',
        global: 't 0 120',
        start: 2,
        note: 4,
        seconds: 1,
        eligible: true,
      },
      {
        name: 'project tempo window starting in a ramp',
        project: 'ramp',
        start: 2,
        end: 4.5,
        note: 4,
        seconds: 7 / 6,
      },
      {
        name: 'project tempo window ending in a ramp',
        project: 'ramp',
        start: 0,
        end: 2,
        note: 1,
        seconds: 11 / 12,
      },
      {
        name: 'project tempo window bounded inside a ramp',
        project: 'ramp',
        start: 1,
        end: 3,
        note: 2,
        seconds: 26 / 35,
      },
      {
        name: 'project tempo window covering the full ramp',
        project: 'ramp',
        start: 0,
        end: 4,
        note: 2,
        seconds: 1.75,
        eligible: true,
      },
      {
        name: 'project tempo window at constant 90 BPM',
        project: 90,
        start: 1,
        end: 3,
        note: 2,
        seconds: 2 / 3,
        eligible: true,
      },
      {
        name: 'project tempo window with a legacy zero end',
        project: 'ramp',
        start: 0,
        end: 0,
        note: 2,
        seconds: 2,
        eligible: true,
      },
    ])(
      'qualifies $name against the first audible whole-CSD sample',
      async (fixture) => {
        const { data, roll, instrument } = createReferenceProject();
        data.getMixer().setEnabled(false);
        instrument.setText('aout oscili p5, p4\nouts aout, aout');
        data.setRenderStartTime(fixture.start);
        data.setRenderEndTime(fixture.end ?? fixture.note + 0.5);
        data.getGlobalOrcSco().setGlobalSco(fixture.global ?? '');
        const tempo = data.getScore().getTimeContext().getTempoMap();
        if (fixture.project) {
          tempo.setEnabled(true);
          if (fixture.project === 'ramp') {
            tempo.setTempoPoint(0, 0, 60, CurveType.LINEAR);
            tempo.setTempoPoint(1, 4, 120, CurveType.CONSTANT);
          } else if (typeof fixture.project === 'number') {
            tempo.setTempoPoint(0, 0, fixture.project, CurveType.CONSTANT);
          }
        }
        const note = roll.getNotes()[0]!;
        note.setStart(fixture.note);
        note.setDuration(0.25);
        note.setNoteTemplate('i <INSTR_ID> <START> <DUR> 440 0.1');

        // An ordinary marker edit normalizes zero to -1. Historical files can retain zero.
        const project =
          fixture.end === 0
            ? BlueData.loadFromString(
                data
                  .saveToString()
                  .replace('<renderEndTime>-1</renderEndTime>', '<renderEndTime>0</renderEndTime>'),
              )
            : data;
        expect(project.getRenderEndTime()).toBe(fixture.end ?? fixture.note + 0.5);
        const directory = await mkdtemp(path.join(tmpdir(), 'blue-score-tempo-'));
        try {
          const baseline = await renderNoteOnset(
            path.join(directory, 'whole.wav'),
            project.toRealtimePlaybackCSD().csdText,
          );
          expect(Math.abs(baseline - fixture.seconds * 48000)).toBeLessThanOrEqual(64);
          const prepared = prepareRuntimeScore(project);
          if (prepared.eligible) {
            const runtime = await renderNoteOnset(
              path.join(directory, 'runtime.wav'),
              prepared.startup.csdText,
              prepared,
            );
            expect(
              Math.abs(runtime - baseline),
              `First audible frame: whole CSD ${baseline}, Runtime Score ${runtime}`,
            ).toBeLessThanOrEqual(64);
          } else {
            expect(prepared.reason).toMatch(/tempo/i);
          }
          if (fixture.eligible !== undefined) expect(prepared.eligible).toBe(fixture.eligible);
        } finally {
          await rm(directory, { recursive: true, force: true });
        }
      },
      15000,
    );

    it('plays a 32,767-field PianoRoll note and retriggers a change to its last field on stock Csound', async () => {
      const { data, roll, instrument } = createReferenceProject();
      const oscillator = 'aout oscili p32767, p4';
      instrument.setText(oscillator + '\nblueMixerOut aout, aout');
      const prefix = [
        'i <INSTR_ID> <START> <DUR> 440',
        ...Array<string>(32_767 - 5).fill('0'),
      ].join(' ');
      const prepare = (amplitude: number) => {
        roll.getNotes()[0]!.setNoteTemplate(`${prefix} ${amplitude}`);
        const prepared = prepareRuntimeScore(data);
        if (!prepared.eligible) throw new Error(prepared.reason);
        return prepared;
      };
      const initial = prepare(0.125);
      const { orchestra, score } = extractCsdSections(initial.startup.csdText);
      const client = (await spawnRealtimeEngine(false)).getClient()!;
      for (const option of TEST_AUDIO_OPTIONS)
        expect(await client.setOption(option)).toMatchObject({ ok: true });
      // Expose the field count and value observed at instrument initialization.
      expect(orchestra).toContain(oscillator);
      const instrumented = orchestra.replace(
        oscillator,
        'chnset pcount(), "wide-count"\nchnset p32767, "wide-last"\n' + oscillator,
      );
      expect(
        await client.compileOrc(instrumented + '\nchn_k "wide-count", 3\nchn_k "wide-last", 3'),
      ).toMatchObject({ ok: true });
      expect(await client.readScore(score)).toMatchObject({ ok: true });
      const ready = await client.getRuntimeScoreStatus();
      if (!ready.ok) throw new Error(ready.message);
      const owner = { sessionId: 1n, generation: ready.status.owner.generation };
      const keys = new Map<string, bigint>();
      const publish = async (prepared: typeof initial, revision: bigint) => {
        const candidate = makeWireCandidate(prepared, owner, revision, revision - 1n, keys);
        expect(await client.publishRuntimeScore(candidate)).toMatchObject({
          ok: true,
          result: { code: 'admitted' },
        });
      };
      await publish(initial, 1n);
      expect(
        await client.controlRuntimeScore({
          owner,
          commandId: 1n,
          requiredAppliedRevision: 1n,
          kind: 'play',
          positionBeat: 0,
        }),
      ).toMatchObject({ ok: true, result: { code: 'admitted' } });
      expect(await client.start()).toMatchObject({ ok: true });
      const expectLastField = async (value: number) => {
        await expect
          .poll(() => client.getChannel('wide-last'), { timeout: 5000 })
          .toMatchObject({ ok: true, value });
        expect(await client.getChannel('wide-count')).toMatchObject({ ok: true, value: 32_767 });
      };
      await expectLastField(0.125);
      const editedAmplitude = 0.25000000000000006;
      await publish(prepare(editedAmplitude), 2n);
      await expectLastField(editedAmplitude);
      expect(await client.getRuntimeScoreStatus(owner)).toMatchObject({
        ok: true,
        status: { appliedRevision: 2n, failedDispatchCount: 0n },
      });
    }, 15000);

    async function runRuntimeScoreWorkload(measure: boolean): Promise<void> {
      const { data } = createReferenceProject();
      const initialPrepared = prepareRuntimeScore(data, {
        emitMetering: true,
        getSourceIdentity: getRuntimeScoreSourceIdentity,
      });
      expect(initialPrepared.eligible).toBe(true);
      if (!initialPrepared.eligible) {
        throw new Error(initialPrepared.reason);
      }
      const startupCsdText = initialPrepared.startup.csdText;
      const meterBindingMap = initialPrepared.startup.meterBindingMap;
      expect(meterBindingMap).toBeDefined();
      const sourceCsdKey = meterBindingMap!.entries.find(
        (entry) => entry.kind === 'source',
      )?.csdKey;
      expect(sourceCsdKey).toBeDefined();

      const engineSession = await spawnRealtimeEngine(measure);
      const client = engineSession.getClient()!;

      let latestPeak = 0;
      const meterListeners = new Set<(peak: number, at: number) => void>();
      const unsubscribeMeters = client.onEngineMeters((frame: MeterFramePayload) => {
        const channel = frame.channels.find((entry) => entry.csdKey === sourceCsdKey);
        if (!channel) return;
        latestPeak = channel.peak[0] ?? 0;
        const now = performance.now();
        for (const listener of meterListeners) {
          listener(latestPeak, now);
        }
      });

      const { orchestra, score } = extractCsdSections(startupCsdText);
      for (const option of TEST_AUDIO_OPTIONS) {
        expect((await client.setOption(option)).ok).toBe(true);
      }
      // An init-rate counter in the generated instrument witnesses each actual Csound start.
      const oscillator = 'aout oscili p5, p4';
      expect(orchestra.split(oscillator)).toHaveLength(2);
      const countedOrchestra = orchestra.replace(
        oscillator,
        [
          'iPerfStarts chnget "runtime-perf-starts"',
          'chnset iPerfStarts + 1, "runtime-perf-starts"',
          oscillator,
        ].join('\n'),
      );
      expect(
        (await client.compileOrc(countedOrchestra + '\nchn_k "runtime-perf-starts", 3')).ok,
      ).toBe(true);
      expect((await client.readScore(score)).ok).toBe(true);

      const readiness = await client.getRuntimeScoreStatus();
      expect(readiness.ok).toBe(true);
      if (!readiness.ok) throw new Error(readiness.message);
      expect(readiness.status.readiness).toBe('ready');

      const owner: RuntimeScoreOwner = {
        sessionId: 1n,
        generation: readiness.status.owner.generation,
      };
      const keys = new Map<string, bigint>();
      let engineRevision = 1n;
      const initialCandidate = makeWireCandidate(initialPrepared, owner, engineRevision, 0n, keys);
      const initialPublish = await client.publishRuntimeScore(initialCandidate);
      expect(initialPublish.ok && initialPublish.result.code === 'admitted').toBe(true);

      const playControl = await client.controlRuntimeScore({
        owner,
        commandId: 1n,
        requiredAppliedRevision: engineRevision,
        kind: 'play',
        positionBeat: 0,
      });
      expect(playControl.ok && playControl.result.code === 'admitted').toBe(true);
      expect((await client.start()).ok).toBe(true);

      await waitForCondition(async () => {
        const status = await client.getRuntimeScoreStatus(owner);
        return (
          status.ok && status.status.appliedRevision === 1n && status.status.transport === 'playing'
        );
      }, 5000);

      const initialStatus = await client.getRuntimeScoreStatus(owner);
      expect(initialStatus.ok).toBe(true);
      if (!initialStatus.ok) throw new Error(initialStatus.message);
      expect(initialStatus.status.sampleRate).toBe(48000);
      expect(initialStatus.status.ksmps).toBe(64);
      expect(initialStatus.status.limits.dueEventsPerBlock).toBe(RUNTIME_SCORE_DUE_BURST_COUNT);
      // The first transport boundary can be observed before Csound initializes the carrier.
      await waitForCondition(async () => {
        const starts = await client.getChannel('runtime-perf-starts');
        return starts.ok && starts.value === 1;
      }, 5000);

      const publicationSamples: number[] = [];
      const measuredRevisions: bigint[] = [];
      const adoptionWarmups = 2;
      const adoptionMeasured = 8;
      for (let idx = 0; idx < adoptionWarmups + adoptionMeasured; idx += 1) {
        const statusBefore = await client.getRuntimeScoreStatus(owner);
        expect(statusBefore.ok).toBe(true);
        if (!statusBefore.ok) throw new Error(statusBefore.message);

        const nextRevision = ++engineRevision;
        const expectedApplied = statusBefore.status.appliedRevision;
        const burstBeat = statusBefore.status.positionBeat + 0.1;
        const burstEvents = Array.from(
          { length: RUNTIME_SCORE_DUE_BURST_COUNT },
          (_, burstIdx) => ({
            key: BigInt(10_000 + idx * RUNTIME_SCORE_DUE_BURST_COUNT + burstIdx),
            startBeat: burstBeat,
            endBeat: burstBeat + 0.005,
            pfields: [1, burstBeat, 0.005, 440, 0.001],
          }),
        );
        const burstCandidate: RuntimeScoreCandidate = {
          owner,
          revision: nextRevision,
          expectedAppliedRevision: expectedApplied,
          endBeat: 60,
          tailSeconds: 0,
          tempo: [{ beat: 0, bpm: 60, linear: false }],
          events: [...initialCandidate.events, ...burstEvents].sort(
            (left, right) => left.startBeat - right.startBeat,
          ),
          automations: [],
        };

        const startedAt = performance.now();
        const published = await client.publishRuntimeScore(burstCandidate);
        if (!published.ok || published.result.code !== 'admitted') {
          throw new Error(
            `Burst publish failed (idx=${idx}, burstBeat=${burstBeat}, initialStarts=${initialCandidate.events.map((e) => e.startBeat).join(',')}): ${JSON.stringify(published, (_, v) => (typeof v === 'bigint' ? v.toString() : v))}`,
          );
        }
        await waitForCondition(async () => {
          const currentStatus = await client.getRuntimeScoreStatus(owner);
          return currentStatus.ok && currentStatus.status.appliedRevision === nextRevision;
        }, 5000);
        const adoptionElapsedMs = performance.now() - startedAt;

        await waitForCondition(async () => {
          const currentStatus = await client.getRuntimeScoreStatus(owner);
          return currentStatus.ok && currentStatus.status.positionBeat > burstBeat + 0.002;
        }, 5000);
        expect(await client.getChannel('runtime-perf-starts')).toEqual({
          ok: true,
          value: 1 + (idx + 1) * RUNTIME_SCORE_DUE_BURST_COUNT,
        });
        const afterBurst = await client.getRuntimeScoreStatus(owner);
        expect(afterBurst.ok && afterBurst.status.failedDispatchCount === 0n).toBe(true);

        if (idx >= adoptionWarmups) {
          publicationSamples.push(adoptionElapsedMs);
          measuredRevisions.push(nextRevision);
        }
      }

      // Restore single quiet carrier before ProjectHistory + RuntimeScorePublisher burst measurements.
      const restoreRevision = ++engineRevision;
      const restoreCandidate = makeWireCandidate(
        initialPrepared,
        owner,
        restoreRevision,
        restoreRevision - 1n,
        keys,
      );
      expect((await client.publishRuntimeScore(restoreCandidate)).ok).toBe(true);
      await waitForCondition(async () => {
        const currentStatus = await client.getRuntimeScoreStatus(owner);
        return currentStatus.ok && currentStatus.status.appliedRevision === restoreRevision;
      }, 5000);

      // Connect canonical ProjectSession + ProjectHistory + RuntimeScorePublisher.
      const projectSession = new ProjectSession();
      projectSession.replace(data, '/tmp/runtime-score-performance.blue', {
        documentId: 'doc-runtime-score-perf',
      });
      const snap = createProjectEditorSnapshot(
        data,
        '/tmp/runtime-score-performance.blue',
        projectSession.read().sessionId,
        projectSession.read().documentId ?? undefined,
      );
      const rollTarget = {
        selectionId: snap.score!.layerGroups[0]!.layers[0]!.items[0]!.objectId,
        selectedObjectType: 'PianoRoll',
        editorObjectType: 'PianoRoll',
        ownerKind: 'timeline' as const,
        displayContext: 'timeline' as const,
        location: { rootGroupIndex: 0, containerPath: [], layerIndex: 0, objectIndex: 0 },
        supportsTimeBehavior: true,
        supportsRepeatPoint: true,
        supportsNoteProcessorChain: true,
      };

      const publisher = new RuntimeScorePublisher();
      const reconciliation = new ProjectRuntimeReconciliation({
        onRuntimeScoreCommit: ({ documentId, revision }) => {
          publisher.onCommit(documentId, revision);
        },
      });
      const history = new ProjectHistory({ session: projectSession, reconciliation });
      history.setSavedStateId(projectSession.read().stateId);

      let latestReportedRevision = 1n;
      let latestDiagnostic: { kind: string; reason: string } | undefined;

      publisher.start({
        documentId: 'doc-runtime-score-perf',
        revision: 1n,
        prepare() {
          const current = projectSession.read().data;
          if (!current) return { ok: false, reason: 'Missing project data' };
          const prepared = prepareRuntimeScore(current, {
            emitMetering: true,
            getSourceIdentity: getRuntimeScoreSourceIdentity,
          });
          if (!prepared.eligible) return { ok: false, reason: prepared.reason };
          if (prepared.startup.csdText !== startupCsdText) {
            let diffAt = 0;
            while (
              diffAt < startupCsdText.length &&
              startupCsdText[diffAt] === prepared.startup.csdText[diffAt]
            ) {
              diffAt += 1;
            }
            return {
              ok: false,
              reason: `Startup CSD changed at ${diffAt}: ${JSON.stringify(startupCsdText.slice(Math.max(0, diffAt - 30), diffAt + 50))} vs ${JSON.stringify(prepared.startup.csdText.slice(Math.max(0, diffAt - 30), diffAt + 50))}`,
            };
          }
          return { ok: true, snapshot: prepared };
        },
        async submit(prepared, isCurrent) {
          if (!isCurrent()) return { ok: false, message: 'Stale publication' };
          const statusBefore = await client.getRuntimeScoreStatus(owner);
          if (!statusBefore.ok) return { ok: false, message: statusBefore.message };
          const expectedApplied = statusBefore.status.appliedRevision;
          const nextRev = ++engineRevision;
          const candidate = makeWireCandidate(prepared, owner, nextRev, expectedApplied, keys);
          const reply = await client.publishRuntimeScore(candidate);
          if (!reply.ok || (reply.result.code !== 'admitted' && reply.result.code !== 'applied')) {
            return {
              ok: false,
              message: reply.ok ? `Rejected: ${reply.result.code}` : reply.message,
            };
          }
          await waitForCondition(async () => {
            const st = await client.getRuntimeScoreStatus(owner);
            return st.ok && st.status.appliedRevision === nextRev;
          }, 5000);
          return { ok: true, appliedRevision: BigInt(projectSession.read().revision) + 1n };
        },
        report(revision, diagnostic) {
          latestReportedRevision = revision;
          latestDiagnostic = diagnostic;
        },
      });

      let contextSequence = 0;
      const commitNoteAmplitude = async (
        amplitude: number,
        label: string,
        expectedRevision = projectSession.read().revision,
      ): Promise<number> => {
        const opId = `rt-perf-${++contextSequence}`;
        const result = await history.commit({
          documentId: 'doc-runtime-score-perf',
          operationId: opId,
          expectedRevision,
          contextSequence,
          label,
          patches: [
            {
              score: {
                type: 'updateTypeSpecificEditor',
                target: rollTarget,
                patch: {
                  pianoRollNoteBatch: {
                    operations: [
                      {
                        kind: 'update',
                        noteIndex: 0,
                        note: {
                          octave: 8,
                          scaleDegree: 0,
                          start: 0,
                          duration: 60,
                          noteTemplate: `i <INSTR_ID> <START> <DUR> 440 ${amplitude}`,
                        },
                      },
                    ],
                  },
                },
              },
            },
          ],
        });
        expect(result.status).toBe('committed');
        return projectSession.read().revision;
      };

      const waitForDocRevisionApplied = async (docRevision: number): Promise<void> => {
        const target = BigInt(docRevision) + 1n;
        try {
          await waitForCondition(
            () => latestReportedRevision >= target && latestDiagnostic === undefined,
            5000,
          );
        } catch (error) {
          throw new Error(
            `${error instanceof Error ? error.message : String(error)} (target=${target}, reported=${latestReportedRevision}, diagnostic=${JSON.stringify(latestDiagnostic)})`,
          );
        }
      };

      // (b) Preparation-to-application time across off-thread edit bursts (5 rapid commits coalesced).
      const prepToAppliedSamples: number[] = [];
      const burstWarmups = 2;
      const burstMeasured = 8;
      for (let burst = 0; burst < burstWarmups + burstMeasured; burst += 1) {
        const startedAt = performance.now();
        const baseRevision = projectSession.read().revision;
        const commits = [0.01, 0.02, 0.03, 0.04, 0].map((amplitude, offset) =>
          commitNoteAmplitude(amplitude, `Burst Edit ${offset + 1}`, baseRevision + offset),
        );
        const revisions = await Promise.all(commits);
        const finalDocRevision = revisions[revisions.length - 1]!;
        await waitForDocRevisionApplied(finalDocRevision);
        const prepElapsedMs = performance.now() - startedAt;

        const st = await client.getRuntimeScoreStatus(owner);
        expect(st.ok && st.status.failedDispatchCount === 0n).toBe(true);
        if (burst >= burstWarmups) {
          prepToAppliedSamples.push(prepElapsedMs);
        }
      }

      // (c) Edit-to-audio time: silent (0) -> audible (0.5) observed at real-engine meter output.
      const editToAudioSamples: number[] = [];
      const audioWarmups = 2;
      const audioMeasured = 6;
      const waitForMeterThreshold = (predicate: (peak: number) => boolean, timeoutMs: number) =>
        new Promise<number>((resolve, reject) => {
          if (predicate(latestPeak)) {
            resolve(performance.now());
            return;
          }
          const timer = setTimeout(() => {
            meterListeners.delete(onFrame);
            reject(new Error(`Timed out waiting for meter threshold (last peak=${latestPeak})`));
          }, timeoutMs);
          const onFrame = (peak: number, at: number) => {
            if (!predicate(peak)) return;
            clearTimeout(timer);
            meterListeners.delete(onFrame);
            resolve(at);
          };
          meterListeners.add(onFrame);
        });

      for (let round = 0; round < audioWarmups + audioMeasured; round += 1) {
        await waitForMeterThreshold((peak) => peak < 0.01, 5000);
        const audiblePromise = waitForMeterThreshold((peak) => peak >= 0.2, 5000);
        const editStartedAt = performance.now();
        const audibleDocRev = await commitNoteAmplitude(0.5, 'Raise Note Amplitude');
        const audioObservedAt = await audiblePromise;
        await waitForDocRevisionApplied(audibleDocRev);
        const editToAudioMs = audioObservedAt - editStartedAt;

        if (round >= audioWarmups) {
          editToAudioSamples.push(editToAudioMs);
        }

        // Return note to silence and confirm canonical undo/redo on final round.
        if (round === audioWarmups + audioMeasured - 1) {
          const undoRes = await history.undo({
            documentId: 'doc-runtime-score-perf',
            operationId: `rt-perf-undo-${++contextSequence}`,
            expectedRevision: projectSession.read().revision,
            contextSequence,
          });
          expect(undoRes.status).toBe('committed');
          await waitForDocRevisionApplied(projectSession.read().revision);
          await waitForMeterThreshold((peak) => peak < 0.01, 5000);

          const redoRes = await history.redo({
            documentId: 'doc-runtime-score-perf',
            operationId: `rt-perf-redo-${++contextSequence}`,
            expectedRevision: projectSession.read().revision,
            contextSequence,
          });
          expect(redoRes.status).toBe('committed');
          await waitForDocRevisionApplied(projectSession.read().revision);
          await waitForMeterThreshold((peak) => peak >= 0.2, 5000);
        }
        const silentDocRev = await commitNoteAmplitude(0, 'Silence Note Amplitude');
        await waitForDocRevisionApplied(silentDocRev);
      }

      expect(publicationSamples).toHaveLength(adoptionMeasured);
      expect(prepToAppliedSamples).toHaveLength(burstMeasured);
      expect(editToAudioSamples).toHaveLength(audioMeasured);

      if (!measure) {
        await verifyBoundaryRejection(client, {
          ...initialCandidate,
          expectedAppliedRevision: engineRevision,
          revision: engineRevision + 1n,
        });
      }
      publisher.stop();
      unsubscribeMeters();
      const retired = await client.retireRuntimeScore(owner);
      expect(retired.ok && retired.result.code === 'applied').toBe(true);

      if (measure) {
        // Native records are written by the control thread after performance joins.
        await waitForCondition(
          () => engineSession.getStderr().includes('BLUE_SCORE_PROFILE_END'),
          2000,
        );
        const rows = [
          ...engineSession
            .getStderr()
            .matchAll(/^BLUE_SCORE_PROFILE (\d+) (-?\d+) (\d+) (\d+) (-?\d+)$/gm),
        ];
        const adoptionSamples: number[] = [];
        const dispatchSamples: number[] = [];
        const initSamples: number[] = [];
        for (const revision of measuredRevisions) {
          const matching = rows.filter((row) => BigInt(row[1]!) === revision);
          const adoptions = matching.filter((row) => Number(row[2]) >= 0);
          const bursts = matching.filter((row) => Number(row[3]) === RUNTIME_SCORE_DUE_BURST_COUNT);
          expect(adoptions).toHaveLength(1);
          expect(bursts).toHaveLength(1);
          adoptionSamples.push(Number(adoptions[0]![2]) / 1e6);
          dispatchSamples.push(Number(bursts[0]![4]) / 1e6);
          expect(Number(bursts[0]![5])).toBeGreaterThan(0);
          initSamples.push(Number(bursts[0]![5]) / 1e6);
        }
        reportPerformance('runtime-score native revision adoption', adoptionSamples);
        reportPerformance('runtime-score native 64-start submission', dispatchSamples);
        reportPerformance('runtime-score 64-voice Csound initialization', initSamples);
        reportPerformance(
          'runtime-score IPC publication to applied observation',
          publicationSamples,
        );
        reportPerformance(
          'runtime-score preparation-to-application (off-thread edit burst)',
          prepToAppliedSamples,
        );
        reportPerformance(
          'runtime-score edit-to-audio through meter observation',
          editToAudioSamples,
        );
      }

      await client.stop();
    }

    it.each([false, true])(
      'preserves both Track voices across Audio mute, undo and redo (lost switch reply %s)',
      async (loseReply) => {
        const { data, roll } = createReferenceProject();
        const group = new TrackLayerGroup();
        const track = group.newLayerAt(0);
        track.setInstrument(data.getArrangement().getInstrument(0));
        data.getArrangement().removeInstrumentById('1');
        const channel = data.getMixer().getChannels()[0]!;
        channel.setAssociation(track.getUniqueId());
        const otherTrack = group.newLayerAt(1);
        otherTrack.setInstrument(track.getInstrument()!.deepCopy());
        const otherChannel = new Channel();
        otherChannel.setName('Track B');
        otherChannel.setAssociation(otherTrack.getUniqueId());
        data.getMixer().getChannels().push(otherChannel);
        data.getScore().splice(0, data.getScore().length, group);
        data.getScore().trackLayerMuteSoloMode = 'audio';
        track.push(roll);
        const first = roll.getNotes()[0]!;
        first.setNoteTemplate('i <INSTR_ID> <START> <DUR> 750 0.1');
        const second = new PianoNote(first);
        second.setStart(0.5);
        second.setNoteTemplate('i <INSTR_ID> <START> <DUR> 1500 0.2');
        roll.addNote(second);
        const prepared = prepareRuntimeScore(data, { emitMetering: true });
        if (!prepared.eligible) throw new Error(prepared.reason);
        const catalog = prepared.startup.mixerGateBindings;
        if (!catalog) throw new Error('Track mixer gate catalog missing');
        const gate = catalog.gates.find(
          (entry) => entry.locator.association === track.getUniqueId(),
        );
        if (!gate) throw new Error('Track output gate missing');
        const session = await spawnRealtimeEngine(false);
        const client = session.getClient()!;
        const { orchestra, score } = extractCsdSections(prepared.startup.csdText);
        // Keep the oscillator and generated Track mixer. The init counter and
        // per-pitch ages witness the same activations across gate changes.
        const witnessed = orchestra.replace(
          'aout oscili p5, p4',
          [
            'iStarts chnget "starts"',
            'chnset iStarts + 1, "starts"',
            'Sage sprintf "age-%d", p4',
            'kAge timeinstk',
            'chnset kAge, Sage',
            'aout oscili p5, p4',
          ].join('\n'),
        );
        expect(witnessed).not.toBe(orchestra);
        for (const option of TEST_AUDIO_OPTIONS)
          expect((await client.setOption(option)).ok).toBe(true);
        expect(
          (
            await client.compileOrc(
              witnessed +
                [
                  '',
                  'chn_k "starts", 3',
                  'chn_k "age-750", 3',
                  'chn_k "age-1500", 3',
                  'chn_k "low", 3',
                  'chn_k "high", 3',
                  'chn_k "power", 3',
                  'instr T074Monitor',
                  'aLeft, aRight monitor',
                  // One and two integral cycles per block: each projection
                  // isolates its pitch in the actual post-mixer output.
                  'aLow oscili 1, 750',
                  'aHigh oscili 1, 1500',
                  'kLow downsamp aLeft * aLow, 64',
                  'kHigh downsamp aLeft * aHigh, 64',
                  'kPower downsamp aLeft * aLeft, 64',
                  'chnset kLow, "low"',
                  'chnset kHigh, "high"',
                  'chnset kPower, "power"',
                  'endin',
                ].join('\n'),
            )
          ).ok,
        ).toBe(true);
        expect((await client.readScore('i"T074Monitor" 0 -1\n' + score)).ok).toBe(true);
        const readiness = await client.getRuntimeScoreStatus();
        if (!readiness.ok) throw new Error(readiness.message);
        const owner = { sessionId: 1n, generation: readiness.status.owner.generation };
        const candidate = makeWireCandidate(prepared, owner, 1n, 0n, new Map());
        expect(candidate.events).toHaveLength(2);
        expect(await client.publishRuntimeScore(candidate)).toMatchObject({
          ok: true,
          result: { code: 'admitted' },
        });
        expect(
          await client.controlRuntimeScore({
            owner,
            commandId: 1n,
            kind: 'play',
            positionBeat: 0,
            requiredAppliedRevision: 1n,
          }),
        ).toMatchObject({ ok: true });
        expect((await client.start()).ok).toBe(true);

        const project = new ProjectSession();
        const documentId = 'doc-runtime-track-gates';
        project.replace(data, null, { documentId });
        // Drop the response after the sidecar receives A's switch. Reject B's
        // commit atomically at the sidecar after the inactive bank has been staged.
        let hideEcho = loseReply;
        let rejectNextSwitch = false;
        const readGates = async (names: readonly string[]) =>
          hideEcho
            ? { ok: false as const, message: 'Echo unavailable' }
            : client.getChannels(names);
        const publisher = new MixerGatePublisher({
          getChannels: readGates,
          async setChannels(entries) {
            const commit = entries.find((entry) => entry.name === catalog.commitChannel);
            if (commit && rejectNextSwitch) {
              rejectNextSwitch = false;
              return client.setChannels(
                [...entries, { name: 'unbound_gate_for_rejection', value: 1 }],
                { orderedGateWrite: true },
              );
            }
            const result = await client.setChannels(entries, { orderedGateWrite: true });
            if (result.ok && commit && hideEcho)
              return { ok: false, message: 'Lost switch reply', ambiguous: true as const };
            return result;
          },
        });
        publisher.setBindings('timeline', catalog, { generation: 1 });
        const reconciliation = new ProjectRuntimeReconciliation({
          resolveMixerGates: () => resolveMixerGateIntent(project.read().data!.getMixer()),
        });
        reconciliation.registerPerformance(
          'timeline',
          1,
          {
            async applyOperation(operation) {
              if (operation.kind !== 'mixer-gates')
                throw new Error('Expected only a Track gate change');
              const reply = await publisher.publish(
                'timeline',
                operation.signature,
                operation.values,
                operation.expectedGeneration,
              );
              return reply.ok
                ? { status: 'applied' }
                : { status: 'rejected', message: reply.message };
            },
          },
          new Map([['mixer-gates::gates', { kind: 'mixer-gates', signature: catalog.signature }]]),
          { runtimeScoreOwned: true },
        );
        const history = new ProjectHistory({ session: project, reconciliation });
        const read = async (name: string) => {
          const value = await client.getChannel(name);
          if (!value.ok) throw new Error('Cannot read ' + name);
          return value.value;
        };
        await waitForCondition(async () => (await read('low')) > 0.01, 5000);
        const singleTone = await read('low');
        expect(Math.abs(await read('high'))).toBeLessThan(1e-8);
        const firstAge = await read('age-750');
        expect(await read('starts')).toBe(1);
        const mute = await history.commit({
          documentId,
          operationId: 'mute',
          expectedRevision: 0,
          contextSequence: 1,
          label: 'Mute Channel',
          patches: [
            {
              mixer: {
                type: 'updateChannel',
                channelId: track.getUniqueId(),
                patch: { muted: true },
                headerIntent: { expectedMode: 'audio', association: track.getUniqueId() },
              },
            },
          ],
        });
        if (loseReply) {
          expect(mute).toMatchObject({
            status: 'committed',
            runtimeOutcomes: [{ status: 'failed' }],
          });
          hideEcho = false;
          await waitForCondition(async () => (await read(catalog.appliedChannel)) === 1, 5000);
          const aMuted = resolveMixerGateIntent(project.read().data!.getMixer())!;
          const otherGate = catalog.gates.find(
            (entry) => entry.locator.association === otherTrack.getUniqueId(),
          );
          if (!otherGate) throw new Error('Track B output gate missing');
          const muteBoth = [...aMuted.values];
          muteBoth[otherGate.ordinal] = 0;
          rejectNextSwitch = true;
          expect(await publisher.publish('timeline', catalog.signature, muteBoth, 1)).toMatchObject(
            { ok: false, message: expect.stringContaining('unbound_gate_for_rejection') },
          );
          await waitForCondition(async () => (await read(otherGate.bankSymbols[0])) === 0, 1000);
          expect(await read(catalog.appliedChannel)).toBe(1);
          const active = await client.getChannels(
            catalog.gates.map((entry) => entry.bankSymbols[1]),
          );
          expect(active).toMatchObject({ ok: true, values: aMuted.values });
          expect(await read(otherGate.bankSymbols[1])).toBe(1);
        } else {
          expect(mute).toMatchObject({
            status: 'committed',
            runtimeOutcomes: [{ status: 'applied' }],
          });
        }
        expect(await read(catalog.appliedChannel)).toBe(1);
        expect(await read(gate.bankSymbols[1])).toBe(0);
        await waitForCondition(async () => (await read('power')) === 0, 5000);
        expect(await read('starts')).toBe(1);
        await waitForCondition(async () => (await read('age-1500')) > 0, 5000);
        const secondAge = await read('age-1500');
        expect(await read('power')).toBe(0);
        expect(await read('starts')).toBe(2);
        expect(
          await history.undo({
            documentId,
            operationId: 'undo',
            expectedRevision: 1,
            contextSequence: 2,
          }),
        ).toMatchObject({ status: 'committed', runtimeOutcomes: [{ status: 'applied' }] });
        expect(await read(catalog.appliedChannel)).toBe(2);
        expect(await read(gate.bankSymbols[0])).toBe(1);
        await waitForCondition(
          async () => Math.abs((await read('high')) - 2 * singleTone) < 1e-8,
          5000,
        );
        expect(await read('low')).toBeCloseTo(singleTone, 8);
        expect(await read('age-750')).toBeGreaterThan(firstAge);
        expect(await read('age-1500')).toBeGreaterThan(secondAge);
        expect(
          await history.redo({
            documentId,
            operationId: 'redo',
            expectedRevision: 2,
            contextSequence: 3,
          }),
        ).toMatchObject({ status: 'committed', runtimeOutcomes: [{ status: 'applied' }] });
        expect(await read(catalog.appliedChannel)).toBe(3);
        expect(await read(gate.bankSymbols[1])).toBe(0);
        await waitForCondition(async () => (await read('power')) === 0, 5000);
        expect(await read('starts')).toBe(2);
        expect(await client.getRuntimeScoreStatus(owner)).toMatchObject({
          ok: true,
          status: { appliedRevision: 1n, failedDispatchCount: 0n },
        });
      },
      15000,
    );

    it(
      'verifies Runtime Score scheduling, off-thread edit bursts, due-event burst, and audible edit response on 48 kHz/64-frame engine',
      { timeout: 60_000 },
      () => runRuntimeScoreWorkload(false),
    );

    it(
      'measures Runtime Score native adoption/dispatch, preparation-to-application, and edit-to-audio on 48 kHz/64-frame engine',
      { tags: ['performance', 'real-engine'], timeout: 60_000 },
      () => runRuntimeScoreWorkload(true),
    );
  },
);
