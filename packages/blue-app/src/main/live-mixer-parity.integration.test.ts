import { execFile } from 'node:child_process';
import { createHash } from 'node:crypto';
import { existsSync } from 'node:fs';
import { mkdir, mkdtemp, readFile, rm, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { promisify } from 'node:util';
import {
  BlueData,
  Effect,
  GenericInstrument,
  Instance,
  Parameter,
  PianoRoll,
  Send,
  TimeDuration,
  prepareRuntimeScore,
  visitScoreGraph,
  type Mixer,
} from '@blue/data';
import {
  buildLiveMixerReference,
  buildSharedPlaybackReference,
  decodeWavFile,
  type PerformedTimelineAction,
} from '@blue/data/test-support';
import { expect, it, vi } from 'vite-plus/test';
import { createSharedPlaybackProject } from '../../../blue-data/src/test-support/shared-playback-project';
import {
  getMixerChannelSnapshotId,
  getMixerEntrySnapshotId,
  getRuntimeScoreSourceIdentity,
} from '../shared/project-editor/identity';
import { reconcileMixerWithArrangement, type ProjectDocumentPatch } from '../shared/project-editor';
import { ClipPlaybackController, prepareProjectClips } from './clip-playback';
import { ClipStretchPreparation } from './clip-stretch-preparation';
import { EngineBridge } from './engine-bridge';
import { EngineRuntimeService } from './engine-runtime';
import {
  compileLiveMixer,
  ensureMixerEditorIdentities,
  liveMixerStartup,
} from './live-mixer-project';
import type { LiveMixerIssue } from './live-mixer-reconciliation';
import { clearSettingsCache, setSettingsFilePathForTesting } from './program-settings-store';
import { ProjectHistory } from './project-history';
import { MockHistoryContext } from './project-history-test-support';
import {
  isMixerTopologyRuntimePatch,
  ProjectRuntimeReconciliation,
} from './project-runtime-reconciliation';
import { ProjectSession } from './project-session';
import { makeRuntimeScoreCandidate } from './runtime-score-candidate';
import { SharedProjectPlayback } from './shared-project-playback';

vi.mock('electron', () => ({
  app: { getPath: () => tmpdir() },
  BrowserWindow: class {},
  dialog: { showSaveDialog: vi.fn() },
  shell: { showItemInFolder: vi.fn() },
}));
vi.mock('./workbench-window-host', () => ({ broadcastToWorkbenchWindows: () => {} }));

const sidecar = process.env.BLUE_ENGINE_PATH;
const enabled =
  process.env.BLUE_REQUIRE_LIVE_MIXER_TESTS === '1' || (sidecar && existsSync(sidecar));
const root = fileURLToPath(new URL('../../../../', import.meta.url));
const options = ['-+rtaudio=null', '-odac', '-d', '-m0'];
const profiles = [
  'whole-CSD Score',
  'four-channel whole-CSD Score',
  'Runtime Score',
  'standalone Clips',
  'shared Score/Clips',
  'shared Score/Clips after startup effect retirement',
] as const;
const run = promisify(execFile);

interface CapturedEdit {
  outcome: string;
  sampleFrame: string;
  order: number;
  audibleRevision: string;
}

async function readEdits(path: string): Promise<CapturedEdit[]> {
  if (!existsSync(path)) return [];
  return (await readFile(path, 'utf8'))
    .split('\n')
    .filter(Boolean)
    .map((line) => JSON.parse(line) as CapturedEdit);
}

async function stock(directory: string, name: string, csd: string) {
  const input = join(directory, `${name}.csd`);
  const output = join(directory, `${name}.wav`);
  await writeFile(input, csd);
  await run('csound', ['-d', '-m0', '--format=wav:double', '-o', output, input], {
    cwd: directory,
    env: { ...process.env, CSOUND7RC: '' },
  });
  const decoded = decodeWavFile(output);
  await rm(output);
  return decoded;
}

async function capturedMaster(path: string, channels: number) {
  const bytes = await readFile(path);
  expect(bytes.subarray(0, 8).toString()).toBe('BLUEMAST');
  expect(bytes.readUInt32LE(8)).toBe(48_000);
  expect(bytes.readUInt32LE(12)).toBe(channels);
  const frames = (bytes.length - 16) / (channels * 8);
  expect(frames % 64).toBe(0);
  return {
    frames,
    samples: Float64Array.from({ length: frames * channels }, (_, index) =>
      bytes.readDoubleLE(16 + index * 8),
    ),
  };
}

function mismatch(actual: Float64Array, expected: Float64Array, channels: number): number {
  const index = actual.findIndex((sample, index) => sample !== expected[index]);
  return index < 0 ? -1 : Math.floor(index / channels);
}

function preparedFixture(automatedReturn: boolean, channels: number, standaloneClips: boolean) {
  const fixture = createSharedPlaybackProject();
  const data = BlueData.loadFromString(fixture.data.saveToString());
  reconcileMixerWithArrangement(data);
  const properties = data.getProjectProperties();
  properties.channels = properties.diskChannels = String(channels);
  data.getClips().launchQuantization = 'None';
  const fill = data
    .getClips()
    .getScene(fixture.sceneId)
    ?.cells.find((cell) => cell.kind === 'clip');
  if (fill?.kind !== 'clip') throw new Error('Missing authored fill.');
  if (!standaloneClips) {
    fill.item.setSubjectiveDuration(TimeDuration.beats(56));
    for (const assignment of data.getArrangement().getArrangement()) {
      if (assignment.instr instanceof GenericInstrument) {
        assignment.instr.setText(
          channels === 2
            ? 'aout oscili p5, p4\nblueMixerOut aout, aout'
            : 'aout oscili p5, p4\nblueMixerOut aout, aout, aout * -0.25, aout * 0.375',
        );
      }
    }
    visitScoreGraph(data, (node) => {
      if (node instanceof Instance) node.setSubjectiveDuration(TimeDuration.beats(56));
      if (!(node instanceof PianoRoll)) return;
      if (node.getInstrumentId() === '32') {
        node.setNotes([]);
        return;
      }
      node.setInstrumentId(node.getInstrumentId().split('.')[0]!);
      node.setNoteTemplate('i <INSTR_ID> <START> <DUR> <FREQ> 0.125');
      const notes = node.getNotes();
      for (let index = notes.length - 1; index > 0; index--) node.removeNote(index);
      if (notes[0]) {
        notes[0].start = 0;
        notes[0].duration = 56;
      }
      node.setSubjectiveDuration(TimeDuration.beats(56));
    });
  }
  data.setRenderStartTime(0);
  data.setRenderEndTime(56);
  const mixer = data.getMixer();
  mixer.setExtraRenderTime(0);
  const returned = mixer.getSubChannels()[0]!.getPreEffects()[0] as Effect;
  if (automatedReturn) {
    const wet = returned.getParameters()[0]!;
    wet.setResolution(0.125);
    wet.setFixedValue(0.125);
    wet.setPoints([
      { time: 0, value: 0.125 },
      { time: 1, value: 0.25 },
    ]);
  } else {
    returned.setParameters([]);
    returned.setCode('aout1 delay ain1 * 0.125, 0.003\naout2 delay ain2 * -0.125, 0.004');
  }
  const source = mixer.getChannels().find((channel) => channel.getAssociation() === '1')!;
  const chain = source.getPostEffects();
  const send = chain.find((entry) => entry instanceof Send)!;
  const echo = new Effect();
  echo.setName('Ringing source delay');
  const feedbackMultiplier = automatedReturn ? '<echoWet>' : '1';
  echo.setCode(
    'aDelay delayr 0.1\naTap deltap 0.01\ndelayw ain1 + aTap * 0.75\n' +
      `aout1 = ain1 + aTap * ${feedbackMultiplier}\naout2 = ain2 * 0.5`,
  );
  if (automatedReturn) {
    const wet = new Parameter();
    wet.setName('echoWet');
    wet.setUniqueId('owned-echo-wet');
    wet.setResolution(0.125);
    wet.setFixedValue(0.125);
    wet.setAutomationEnabled(true);
    wet.setPoints([
      { time: 0, value: 0.125 },
      { time: 2, value: 0.25 },
    ]);
    echo.addParameter(wet);
  }
  const shape = new Effect();
  shape.setName('Waveshaper');
  shape.setCode('aout1 = ain1 * ain1 * 2\naout2 = ain2 * ain2 * -1');
  chain.splice(chain.indexOf(send), 0, echo);
  chain.push(shape);
  if (channels === 4) {
    for (const effect of [echo, shape, returned]) {
      effect.setNumIns(4);
      effect.setNumOuts(4);
      effect.setCode(effect.getCode() + '\naout3 = ain3 * 0.625\naout4 = ain4 * -0.75');
    }
  }
  ensureMixerEditorIdentities(data);
  return { ...fixture, data, source, echo, shape, shapePosition: chain.indexOf(shape) };
}

function authoredSnapshots(fixture: ReturnType<typeof preparedFixture>): Mixer[] {
  const mixer = fixture.data.getMixer().deepCopy('history') as Mixer;
  const chain = mixer
    .getChannels()
    .find((channel) => channel.getAssociation() === '1')!
    .getPostEffects();
  const snapshots: Mixer[] = [];
  const remember = () => snapshots.push(mixer.deepCopy('history') as Mixer);
  const shape = chain.splice(fixture.shapePosition, 1)[0]!;
  chain.unshift(shape);
  remember();
  const index = chain.findIndex(
    (entry) => entry instanceof Effect && entry.getName() === fixture.echo.getName(),
  );
  const echo = chain.splice(index, 1)[0]!;
  remember();
  chain.splice(index, 0, echo);
  remember();
  chain.splice(index, 1);
  remember();
  return snapshots;
}

it.runIf(Boolean(enabled)).each(profiles)(
  'renders accepted mixer transitions exactly in %s',
  async (profile) => {
    if (!sidecar || !existsSync(sidecar))
      throw new Error('Set BLUE_ENGINE_PATH to a live-mixer sidecar.');
    const captureRoot = process.env.BLUE_LIVE_MIXER_TEST_CAPTURE_ROOT;
    if (captureRoot) await mkdir(captureRoot, { recursive: true });
    const directory = await mkdtemp(join(captureRoot ?? tmpdir(), 'blue-live-mixer-parity-'));
    const pcmPath = join(directory, 'native.bluemast');
    const editsPath = join(directory, 'edits.jsonl');
    vi.stubEnv('BLUE_LIVE_MIXER_CAPTURE_PATH', pcmPath);
    vi.stubEnv('BLUE_LIVE_MIXER_EDITS_PATH', editsPath);
    vi.stubEnv('BLUE_SHARED_PLAYBACK_TEST_PROFILE', '1');
    if (profile === 'Runtime Score') vi.stubEnv('BLUE_RUNTIME_SCORE_TEST_PROFILE', '1');
    setSettingsFilePathForTesting(join(directory, 'settings.json'));
    clearSettingsCache();
    const runtime = new EngineRuntimeService({
      isPackaged: false,
      repoRoot: root,
      resourcesPath: root,
      getSettingsEnginePath: () => sidecar,
      getCsoundLibraryPath: () => process.env.CSOUND_LIBRARY_PATH ?? '',
    });
    const window = {
      isDestroyed: () => false,
      webContents: { isDestroyed: () => false, send: vi.fn() },
    } as never;
    const bridge = new EngineBridge(window, sidecar, undefined, undefined, 'realtime', runtime);
    bridge.setOutputCallback((message, stream) => {
      if (stream === 'stderr') process.stderr.write(message);
    });
    const channels = profile === 'four-channel whole-CSD Score' ? 4 : 2;
    const wholeScore = profile === 'whole-CSD Score' || channels === 4;
    const verifyRetirement = profile === 'shared Score/Clips after startup effect retirement';
    const sharedScore = verifyRetirement || profile === 'shared Score/Clips';
    const standaloneClips = profile === 'standalone Clips';
    const fixture = preparedFixture(channels === 2 && !standaloneClips, channels, standaloneClips);
    const { data, sceneId, bassTrackId } = fixture;
    if (profile === 'Runtime Score' || profile === 'shared Score/Clips') {
      const ret = data.getMixer().getSubChannels()[0]!.getPreEffects()[0] as Effect;
      ret.getParameters()[0]!.setResolution(-1);
    }
    if (verifyRetirement) {
      const returned = data.getMixer().getSubChannels()[0]!.getPreEffects()[0] as Effect;
      returned.getParameters()[0]!.setAutomationEnabled(false);
      const points = (before: number, detached: number, after: number) => [
        { time: 0, value: before },
        { time: 14, value: before },
        { time: 18, value: detached },
        { time: 22, value: detached },
        { time: 24, value: after },
      ];
      const echoWet = fixture.echo.getParameters()[0]!;
      echoWet.setResolution(-1);
      echoWet.setPoints([
        { time: 0, value: 0.125 },
        { time: 2, value: 0.25 },
        ...points(0.25, 0.5, 0.75).slice(1),
      ]);
      const shapeWet = new Parameter();
      shapeWet.setName('shapeWet');
      shapeWet.setUniqueId('owned-shape-wet');
      shapeWet.setFixedValue(1);
      shapeWet.setResolution(0.125);
      shapeWet.setAutomationEnabled(true);
      shapeWet.setPoints(points(1, 0.5, 0.25));
      fixture.shape.addParameter(shapeWet);
      fixture.shape.setCode(
        'aout1 = ain1 * ain1 * 2 * <shapeWet>\naout2 = ain2 * ain2 * -1 * <shapeWet>',
      );
    }
    const original = data.deepCopy('history');
    const expected = authoredSnapshots(fixture);
    if (verifyRetirement) {
      const withoutShape = expected[3]!.deepCopy('history') as Mixer;
      const row = withoutShape
        .getChannels()
        .find((channel) => channel.getAssociation() === '1')!
        .getPostEffects();
      const shapeIndex = row.findIndex(
        (entry) => entry.getRuntimeIdentity() === fixture.shape.getRuntimeIdentity(),
      );
      expect(shapeIndex).toBeGreaterThanOrEqual(0);
      row.splice(shapeIndex, 1);
      expected.push(withoutShape, expected[3]!, expected[2]!);
    }
    const project = new ProjectSession();
    const initial = project.replace(data, join(directory, 'project.blue'));
    const documentId = initial.documentId!;
    const issues: LiveMixerIssue[] = [];
    const onIssue = (issue: LiveMixerIssue) => issues.push(issue);
    const media = new ClipStretchPreparation({
      executeCsound: (request, hooks) => runtime.executeCsound(request, hooks),
    });
    const shared = new SharedProjectPlayback({
      enabled: () => sharedScore,
      readProject: () => project.read(),
      bridge: () => bridge,
      projectDirectory: () => directory,
      engineOptions: () => [...options],
      prepareMedia: media,
      notify: () => {},
      onMixerIssue: onIssue,
    });
    const standalone = new ClipPlaybackController({
      read: () => project.read(),
      prepare: (candidate, selection, compiled, scope) =>
        prepareProjectClips(candidate, selection, directory, {
          compiled,
          scope,
          liveMixer: compileLiveMixer,
        }),
      async start(prepared, candidate, owner, isCurrent, onClipsStatus, onClipsReadersClosed) {
        const result = await bridge.playCSD(
          prepared.startup.csdText,
          prepared.startup.parameters,
          undefined,
          directory,
          [...options],
          undefined,
          undefined,
          {
            candidate,
            startBeat: 0,
            loop: null,
            documentId: owner,
            isCurrent,
            onClipsStatus,
            onClipsReadersClosed,
          },
          undefined,
          liveMixerStartup(prepared.startup.liveMixer, owner, initial.revision, onIssue, data),
        );
        if (!result.ok) throw new Error(result.runtimeFallbackReason ?? result.errorMessage);
      },
      async publish(candidate, current) {
        const result = await bridge.publishClipRevision(candidate, current);
        if (!result.ok) throw new Error(result.message);
      },
      async stop() {
        await bridge.stopEngine(false);
      },
      notify: () => {},
    });
    const history = new ProjectHistory({
      session: project,
      reconciliation: new ProjectRuntimeReconciliation({
        onLiveMixerCommit: ({ revision, patches }) =>
          bridge.reconcileLiveMixer(
            project.read().data!,
            documentId,
            revision,
            patches.every(isMixerTopologyRuntimePatch),
          ),
      }),
      publishUpdated: ({ revision }) => {
        shared.onProjectEdit();
        standalone.onProjectEdit(['mixer'], bridge.handledLiveMixerRevision(revision));
      },
    });
    const context = new MockHistoryContext('live-mixer-acoustic');
    const channelId = getMixerChannelSnapshotId(fixture.source);
    const shapeId = getMixerEntrySnapshotId(fixture.shape);
    const echoId = getMixerEntrySnapshotId(fixture.echo);
    const now = async () => {
      const reply = await bridge.getClient()!.getEngineState();
      if (!reply.ok || !reply.state) throw new Error(reply.message);
      return reply.state.sampleFrames;
    };
    const waitFrame = (target: number) =>
      vi.waitFor(async () => expect(await now()).toBeGreaterThanOrEqual(target), {
        interval: 5,
        timeout: 15_000,
      });

    let origin = 0n;
    let clipStart: bigint | undefined;
    let clipOrder = 0;
    try {
      expect(await bridge.probeLiveMixerRevisionSupport()).toBe(true);
      if (sharedScore) {
        shared.syncProject();
        expect(await shared.play()).toBe(true);
        await vi.waitFor(() => expect(shared.status().scoreParticipating).toBe(true));
        expect(
          await shared.command({ ...shared.status().fence!, type: 'launch', sceneId }),
        ).toEqual({ ok: true });
        await vi.waitFor(async () => {
          const snapshot = await shared.observe();
          if (!snapshot) throw new Error('Missing shared observation.');
          const applied = snapshot.records.map(({ result }) => result);
          const play = applied.find((row) => row.kind === 'play' && row.code === 'applied');
          const launch = applied.find((row) => row.kind === 'reserve' && row.code === 'applied');
          if (!play?.effective || !launch?.effective)
            throw new Error('Missing applied shared source controls.');
          origin = play.effective.frame;
          clipStart = launch.effective.frame;
          clipOrder = launch.effective.order;
        });
      } else if (profile === 'standalone Clips') {
        expect(
          await standalone.command({
            documentId,
            sessionId: initial.sessionId,
            revision: initial.revision,
            type: 'launch-scene',
            sceneId,
          }),
        ).toEqual({ ok: true });
        await vi.waitFor(
          async () => {
            const reply = await bridge.getClient()!.getRuntimeScoreClipsFeedback();
            if (!reply.ok) throw new Error(reply.message);
            const row = reply.feedback.rows.find((clip) => clip.state === 'active');
            if (!row) throw new Error('Missing active Clip.');
            clipStart = reply.feedback.frame - row.phaseFrames;
          },
          { interval: 5 },
        );
      } else {
        const prepared =
          profile === 'Runtime Score'
            ? prepareRuntimeScore(data, {
                getSourceIdentity: getRuntimeScoreSourceIdentity,
                liveMixer: compileLiveMixer,
              })
            : undefined;
        if (prepared && !prepared.eligible) throw new Error(prepared.reason);
        const render =
          prepared?.startup ??
          data.toRealtimePlaybackCSD(undefined, false, undefined, compileLiveMixer);
        const started = await bridge.playCSD(
          render.csdText,
          render.parameters,
          { renderStartTime: 0, tempoMap: data.getScore().getTimeContext().getTempoMap() },
          directory,
          [...options],
          undefined,
          undefined,
          prepared
            ? {
                candidate: makeRuntimeScoreCandidate(prepared, 1n, new Map()),
                startBeat: 0,
                loop: null,
                documentId,
                isCurrent: () => true,
              }
            : undefined,
          undefined,
          liveMixerStartup(render.liveMixer, documentId, initial.revision, onIssue, data),
        );
        expect(started, started.errorMessage ?? started.runtimeFallbackReason).toMatchObject({
          ok: true,
        });
        if (prepared) {
          const reply = await bridge.getClient()!.getRuntimeScoreStatus();
          if (!reply.ok) throw new Error(reply.message);
          origin = reply.status.result.effectiveFrame;
        }
      }
      const client = bridge.getClient()!;
      const session = bridge.getActiveSession();
      const adopted = async (index: number) => {
        await vi.waitFor(
          async () => {
            expect(issues).toEqual([]);
            expect(bridge.getActiveSession()).toBe(session);
            expect(await client.getMixerRevisionStatus()).toMatchObject({
              ok: true,
              status: { ready: true, audibleRevision: BigInt(index + 1) },
            });
            expect(await readEdits(editsPath)).toHaveLength(index + 1);
          },
          { interval: 5 },
        );
        const receipt = (await readEdits(editsPath))[index]!;
        await waitFrame(Number(receipt.sampleFrame) + 1024);
        return receipt;
      };
      const commit = async (label: string, patch: ProjectDocumentPatch) =>
        expect(
          await history.commit(
            context.nextCommitRequest(documentId, project.read().revision, label, [patch]),
          ),
        ).toMatchObject({ status: 'committed' });

      const i = fixture.shapePosition;
      await commit('Move effect across send', {
        mixer: {
          type: 'reorderChainEntry',
          channelId,
          chain: 'post',
          entryId: shapeId,
          from: i,
          to: 0,
        },
      });
      const moved = await adopted(0);
      await commit('Remove ringing effect', {
        mixer: { type: 'removeChainEntry', channelId, chain: 'post', entryId: echoId },
      });
      const detached = await adopted(1);
      if (verifyRetirement) {
        // The Score lane is still ramping when the audible echo detaches.
        expect(BigInt(detached.sampleFrame) - origin).toBeLessThan(48_000n);
      }
      if (profile === 'whole-CSD Score') {
        // Restore after the original automation has advanced beyond the 10 ms fade.
        expect(Number(detached.sampleFrame)).toBeLessThan(48_000);
        await waitFrame(48_000 + 64);
      }
      expect(
        await history.undo(context.nextUndoRequest(documentId, project.read().revision)),
      ).toMatchObject({ status: 'committed' });
      const restored = await adopted(2);
      if (profile === 'whole-CSD Score')
        expect(Number(restored.sampleFrame)).toBeGreaterThan(48_000);
      expect(
        await history.redo(context.nextRedoRequest(documentId, project.read().revision)),
      ).toMatchObject({ status: 'committed' });
      const retired = await adopted(3);
      // Include the standalone timing negative control at frame 33,025,
      // even when the last edit and its fade both finish much earlier.
      let finalFrame = Math.max(
        standaloneClips ? 48_000 : 0,
        Number(retired.sampleFrame) + 480 + 64,
      );
      if (verifyRetirement) {
        await commit('Remove history-free waveshaper', {
          mixer: { type: 'removeChainEntry', channelId, chain: 'post', entryId: shapeId },
        });
        const shapeRemoved = await adopted(4);
        finalFrame = Math.max(finalFrame, Number(shapeRemoved.sampleFrame) + 480 + 64);
        // Restore just before the late automation step at 11 seconds.
        await waitFrame(Math.max(finalFrame, Number(origin) + 480_000));
        expect(await client.getMixerRevisionStatus()).toMatchObject({
          ok: true,
          status: { audibleRevision: 5n, draining: 0, cold: true, coldOwned: 0 },
        });
        expect(
          await history.undo(context.nextUndoRequest(documentId, project.read().revision)),
        ).toMatchObject({ status: 'committed' });
        await adopted(5);
        expect(await client.getMixerRevisionStatus()).toMatchObject({
          ok: true,
          status: { coldOwned: 0 },
        });
        expect(
          await history.undo(context.nextUndoRequest(documentId, project.read().revision)),
        ).toMatchObject({ status: 'committed' });
        await adopted(6);
        expect(await client.getMixerRevisionStatus()).toMatchObject({
          ok: true,
          status: { coldOwned: 1 },
        });
        finalFrame = Number(origin) + 600_000;
      }
      await waitFrame(finalFrame);
      await bridge.stopEngine(false);

      const native = await capturedMaster(pcmPath, channels);
      expect(native.frames).toBeGreaterThanOrEqual(finalFrame);
      const records = await readEdits(editsPath);
      expect(records.map(({ outcome }) => outcome)).toEqual(expected.map(() => 'applied'));
      const changes = records.map(({ sampleFrame, order }, index) => ({
        kind: 'mixer' as const,
        frame: Number(BigInt(sampleFrame) - origin),
        order,
        mixer: expected[index]!,
        ...(verifyRetirement && index === 5
          ? { reactivated: [fixture.shape.getRuntimeIdentity()] }
          : {}),
      }));
      const reference = (edits: typeof changes, useStandaloneTiming = standaloneClips) => {
        if (wholeScore || profile === 'Runtime Score') {
          const tempo = data.getScore().getTimeContext().getTempoMap();
          return buildLiveMixerReference(
            original,
            edits.map((edit) => ({ ...edit, frame: edit.frame + Number(origin) })),
            undefined,
            profile === 'Runtime Score'
              ? {
                  endFrame: native.frames,
                  beatAtFrame: (frame) =>
                    Math.max(0, frame - Number(origin)) / 48_000 / (60 / tempo.getTempo()),
                }
              : undefined,
          );
        }
        const actions: PerformedTimelineAction[] = [...edits];
        if (clipStart !== undefined)
          actions.push({
            kind: 'source',
            frame: Number(clipStart - origin),
            order: clipOrder,
            changes: [
              {
                trackId: bassTrackId,
                source: { kind: 'clip', sceneId, clipId: fixture.bassFillClipId, entryBeat: 0 },
              },
            ],
          });
        actions.sort((a, b) => a.frame - b.frame || a.order - b.order);
        return buildSharedPlaybackReference(
          original,
          {
            initialBeat: 0,
            endFrame: native.frames - Number(origin),
            scoreParticipating: !standaloneClips,
            ...(useStandaloneTiming ? { clipTiming: 'standalone' as const } : {}),
            actions,
          },
          undefined,
          Number(origin),
        ).csdText;
      };

      const rendered = await stock(directory, 'performed', reference(changes));
      const excerpt = rendered.samples.subarray(0, native.samples.length);
      expect(excerpt.length).toBe(native.samples.length);
      expect(
        mismatch(native.samples, excerpt, channels),
        'first differing native/stock frame',
      ).toBe(-1);
      if (standaloneClips) {
        const wrongTiming = await stock(directory, 'shared-clip-timing', reference(changes, false));
        expect(mismatch(native.samples, wrongTiming.samples, channels)).toBe(33_025);
      }
      const pcmSha256 = (samples: Float64Array) =>
        createHash('sha256')
          .update(Buffer.from(samples.buffer, samples.byteOffset, samples.byteLength))
          .digest('hex');
      const nativeSha256 = pcmSha256(native.samples);
      expect(nativeSha256).toBe(pcmSha256(excerpt));
      if (verifyRetirement) {
        for (const [effectId, firstEdit, label] of [
          [fixture.shape.getRuntimeIdentity(), 5, 'held-restored-shape'],
          [fixture.echo.getRuntimeIdentity(), 6, 'held-restored-echo'],
        ] as const) {
          const held = changes.map((change, index) => {
            if (index < firstEdit) return change;
            const mixer = change.mixer.deepCopy('history') as Mixer;
            const effect = mixer
              .getChannels()
              .find((channel) => channel.getAssociation() === '1')!
              .getPostEffects()
              .find(
                (entry): entry is Effect =>
                  entry instanceof Effect && entry.getRuntimeIdentity() === effectId,
              )!;
            const parameter = effect.getParameters()[0]!;
            parameter.setAutomationEnabled(false);
            parameter.setFixedValue(0.5);
            return { ...change, mixer };
          });
          const frozen = await stock(directory, label, reference(held));
          const firstHeldDifference = mismatch(native.samples, frozen.samples, channels);
          expect(firstHeldDifference).toBeGreaterThanOrEqual(Number(origin) + 528_000);
          expect(firstHeldDifference).toBeLessThan(native.frames);
        }
      }
      await writeFile(
        join(directory, 'parity.json'),
        JSON.stringify(
          {
            profile,
            channels,
            frames: native.frames,
            editedPcmSha256: nativeSha256,
          },
          null,
          2,
        ) + '\n',
      );

      const omitted = await stock(directory, 'omit-move', reference(changes.slice(1)));
      expect(mismatch(native.samples, omitted.samples, channels)).toBeGreaterThanOrEqual(
        Number(moved.sampleFrame),
      );
      const delayed = await stock(
        directory,
        'late-move',
        reference(
          changes.map((entry, index) =>
            index === 0 ? { ...entry, frame: entry.frame + 64 } : entry,
          ),
        ),
      );
      expect(mismatch(native.samples, delayed.samples, channels)).toBe(Number(moved.sampleFrame));
      const wrongTapMixer = expected[0]!.deepCopy('history') as Mixer;
      const wrongTap = wrongTapMixer
        .getChannels()
        .find((channel) => channel.getAssociation() === '1')!
        .getPostEffects();
      const sendIndex = wrongTap.findIndex((entry) => entry instanceof Send);
      wrongTap.splice(sendIndex - 1, 0, wrongTap.splice(sendIndex, 1)[0]!);
      const wrongRoute = await stock(
        directory,
        'wrong-send-tap',
        reference(
          changes.map((entry, index) => (index === 0 ? { ...entry, mixer: wrongTapMixer } : entry)),
        ),
      );
      const firstMisroute = mismatch(native.samples, wrongRoute.samples, channels);
      expect(firstMisroute).toBeGreaterThanOrEqual(Number(moved.sampleFrame));

      if (profile === 'whole-CSD Score') {
        const savedPath = join(directory, 'saved.blue');
        await writeFile(savedPath, project.read().data!.saveToString());
        const reopened = BlueData.loadFromString(await readFile(savedPath, 'utf8'));
        expect(reopened.getMixer().saveAsXML().toXml()).toBe(expected.at(-1)!.saveAsXML().toXml());
        const fresh = await stock(directory, 'saved-fresh-start', reopened.toDiskCSD());
        const freshMismatch = mismatch(native.samples, fresh.samples, channels);
        expect(freshMismatch).toBeGreaterThanOrEqual(0);
        expect(freshMismatch).toBeLessThan(Number(moved.sampleFrame));
      }
    } finally {
      standalone.reset();
      await shared.dispose();
      await bridge.stopEngine(false);
      await media.dispose();
      vi.unstubAllEnvs();
      clearSettingsCache();
      if (!captureRoot) await rm(directory, { force: true, recursive: true });
    }
  },
  40_000,
);
