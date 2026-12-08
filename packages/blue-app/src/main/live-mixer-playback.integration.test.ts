import { existsSync } from 'node:fs';
import { mkdtemp, rm, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import {
  BlueData,
  Effect,
  GenericInstrument,
  PianoRoll,
  prepareRuntimeScore,
  visitScoreGraph,
} from '@blue/data';
import { expect, it, vi } from 'vite-plus/test';
import { createSharedPlaybackProject } from '../../../blue-data/src/test-support/shared-playback-project';
import {
  getMixerChannelSnapshotId,
  getMixerEntrySnapshotId,
  getRuntimeScoreSourceIdentity,
} from '../shared/project-editor/identity';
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
import { reconcileMixerWithArrangement } from '../shared/project-editor/snapshot-mixer-orchestra';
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

const enginePath = process.env.BLUE_ENGINE_PATH;
const requireLiveMixer = process.env.BLUE_REQUIRE_LIVE_MIXER_TESTS === '1';
const root = fileURLToPath(new URL('../../../../', import.meta.url));
const options = ['-+rtaudio=null', '-odac', '-d', '-m0'];
const window = {
  isDestroyed: () => false,
  webContents: { isDestroyed: () => false, send: vi.fn() },
} as never;

const profiles = [
  'whole-CSD Score',
  'Runtime Score',
  'standalone Clips',
  'shared Score/Clips',
  'Always On parked',
] as const;

it.runIf(Boolean(requireLiveMixer || enginePath)).each(profiles)(
  'publishes a live move and reattaches a removal in %s without replacing the engine',
  async (profile) => {
    if (!enginePath || !existsSync(enginePath))
      throw new Error('Set BLUE_ENGINE_PATH to a live-mixer sidecar.');
    const directory = await mkdtemp(join(tmpdir(), 'blue-live-mixer-'));
    setSettingsFilePathForTesting(join(directory, 'settings.json'));
    clearSettingsCache();
    vi.stubEnv('BLUE_SHARED_PLAYBACK_TEST_PROFILE', '1');
    const runtime = new EngineRuntimeService({
      isPackaged: false,
      repoRoot: root,
      resourcesPath: root,
      getSettingsEnginePath: () => enginePath,
      getCsoundLibraryPath: () => process.env.CSOUND_LIBRARY_PATH ?? '',
    });
    const bridge = new EngineBridge(window, enginePath, undefined, undefined, 'realtime', runtime);
    const fixture = createSharedPlaybackProject();
    bridge.setOutputCallback((message, stream) => {
      if (stream === 'stderr') process.stderr.write(message);
    });
    const { sceneId, bassTrackId } = fixture;
    const data = BlueData.loadFromString(fixture.data.saveToString());
    reconcileMixerWithArrangement(data);
    data.getClips().launchQuantization = 'None';
    if (profile === 'Runtime Score') {
      visitScoreGraph(data, (node) => {
        if (node instanceof PianoRoll) {
          node.setInstrumentId(node.getInstrumentId().split('.')[0]!);
          node.setNoteTemplate('i <INSTR_ID> <START> <DUR> <FREQ> 0.1');
        }
      });
      for (const assignment of data.getArrangement().getArrangement()) {
        if (assignment.instr instanceof GenericInstrument) {
          assignment.instr.setText('aout oscili p5, p4\nblueMixerOut aout, aout');
        }
      }
    }
    const master = data.getMixer().getMaster();
    const masterId = getMixerChannelSnapshotId(master);
    const effect = new Effect();
    effect.setName('Attenuated delay');
    effect.setCode('aout1 delay ain1 * 0.5, 0.1\naout2 delay ain2 * 0.5, 0.1');
    master.getPreEffects().push(effect);
    const effectId = getMixerEntrySnapshotId(effect);
    ensureMixerEditorIdentities(data);
    const project = new ProjectSession();
    const initial = project.replace(data, join(directory, 'project.blue'));
    const documentId = initial.documentId!;
    const issues: LiveMixerIssue[] = [];
    const onIssue = (issue: LiveMixerIssue) => issues.push(issue);
    const media = new ClipStretchPreparation({
      executeCsound: (request, hooks) => runtime.executeCsound(request, hooks),
    });
    const shared = new SharedProjectPlayback({
      enabled: () => profile === 'shared Score/Clips' || profile === 'Always On parked',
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
          liveMixerStartup(prepared.startup.liveMixer, owner, initial.revision, onIssue),
        );
        if (!result.ok) throw new Error(result.runtimeFallbackReason ?? result.errorMessage);
      },
      async publish(revision, isCurrent) {
        const result = await bridge.publishClipRevision(revision, isCurrent);
        if (!result.ok) throw new Error(result.message);
      },
      async stop() {
        await bridge.stopEngine(false);
      },
      notify: () => {},
    });
    const reconciliation = new ProjectRuntimeReconciliation({
      onLiveMixerCommit: ({ revision, patches }) =>
        bridge.reconcileLiveMixer(
          project.read().data!,
          documentId,
          revision,
          patches.every(isMixerTopologyRuntimePatch),
          patches.flatMap(({ mixer }) =>
            mixer?.type === 'moveChainEntryAcrossChains' ? [mixer.entryId] : [],
          ),
        ),
    });
    const history = new ProjectHistory({
      session: project,
      reconciliation,
      publishUpdated: ({ revision }) => {
        shared.onProjectEdit();
        standalone.onProjectEdit(['mixer'], bridge.handledLiveMixerRevision(revision));
      },
    });
    const context = new MockHistoryContext('live-mixer-profile');
    const moveToPost = () =>
      history.commit(
        context.nextCommitRequest(documentId, project.read().revision, 'Move Mixer Effect', [
          {
            mixer: {
              type: 'moveChainEntryAcrossChains',
              fromChannelId: masterId,
              fromChain: 'pre',
              entryId: effectId,
              toChannelId: masterId,
              toChain: 'post',
            },
          },
        ]),
      );
    let earlyMoveCommitted = false;
    let finishPreparation: (() => void) | undefined;

    try {
      expect(await bridge.probeLiveMixerRevisionSupport()).toBe(true);
      if (profile === 'shared Score/Clips' || profile === 'Always On parked') {
        shared.syncProject();
        if (profile === 'Always On parked') {
          expect(
            await shared.command({
              ...shared.status().fence!,
              type: 'set-lifetime',
              lifetime: 'alwaysOn',
            }),
          ).toEqual({ ok: true });
          await vi.waitFor(() => expect(bridge.hasLiveMixerRevision()).toBe(true));
        } else {
          expect(
            await shared.command({ ...shared.status().fence!, type: 'launch', sceneId }),
          ).toEqual({ ok: true });
          await vi.waitFor(() =>
            expect(
              shared.status().tracks.find(({ trackId }) => trackId === bassTrackId)?.source,
            ).toBe('clip'),
          );
        }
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
      } else {
        const runtimeScore =
          profile === 'Runtime Score'
            ? prepareRuntimeScore(data, {
                getSourceIdentity: getRuntimeScoreSourceIdentity,
                liveMixer: compileLiveMixer,
              })
            : undefined;
        if (runtimeScore && !runtimeScore.eligible) throw new Error(runtimeScore.reason);
        if (profile === 'whole-CSD Score')
          finishPreparation = bridge.beginMixerPreparation(documentId);
        const render =
          runtimeScore?.startup ??
          data.toRealtimePlaybackCSD(undefined, false, undefined, compileLiveMixer);
        if (profile === 'whole-CSD Score') {
          expect(bridge.hasLiveMixerRevision()).toBe(false);
          expect(await moveToPost()).toMatchObject({ status: 'committed' });
          earlyMoveCommitted = true;
        }
        const started = await bridge.playCSD(
          render.csdText,
          render.parameters,
          undefined,
          directory,
          [...options],
          undefined,
          undefined,
          runtimeScore
            ? {
                candidate: makeRuntimeScoreCandidate(runtimeScore, 1n, new Map()),
                startBeat: runtimeScore.startBeat,
                loop: null,
                documentId,
                isCurrent: () => project.read().documentId === documentId,
              }
            : undefined,
          undefined,
          liveMixerStartup(render.liveMixer, documentId, initial.revision, onIssue),
        );
        expect(started, started.errorMessage ?? started.runtimeFallbackReason).toMatchObject({
          ok: true,
        });
      }

      const session = bridge.getActiveSession();
      expect(bridge.hasLiveMixerRevision()).toBe(true);
      const client = bridge.getClient()!;
      const expectRevision = (audibleRevision: bigint) =>
        vi.waitFor(async () => {
          expect(issues).toEqual([]);
          expect(await client.getMixerRevisionStatus()).toMatchObject({
            ok: true,
            status: { ready: true, audibleRevision },
          });
          expect(bridge.getActiveSession()).toBe(session);
        });

      if (!earlyMoveCommitted) expect(await moveToPost()).toMatchObject({ status: 'committed' });
      await expectRevision(1n);
      if (profile === 'Always On parked') {
        expect(await shared.play()).toBe(true);
        expect(bridge.getActiveSession()).toBe(session);
      }

      expect(
        await history.commit(
          context.nextCommitRequest(documentId, project.read().revision, 'Remove Mixer Effect', [
            {
              mixer: {
                type: 'removeChainEntry',
                channelId: masterId,
                chain: 'post',
                entryId: effectId,
              },
            },
          ]),
        ),
      ).toMatchObject({ status: 'committed' });
      await expectRevision(2n);
      expect(
        await history.undo(context.nextUndoRequest(documentId, project.read().revision)),
      ).toMatchObject({ status: 'committed' });
      await expectRevision(3n);

      const add = async (entryId: string, code: string, enabled = true) => {
        const effect = new Effect();
        effect.setName(entryId);
        effect.setCode(code);
        effect.setEnabled(enabled);
        expect(
          await history.commit(
            context.nextCommitRequest(documentId, project.read().revision, 'Add Mixer Effect', [
              {
                mixer: {
                  type: 'addEffectFromLibrary',
                  channelId: masterId,
                  chain: 'pre',
                  entryId,
                  libraryEffectId: 'test-effect',
                  effectXml: effect.saveAsXML().toXml(),
                },
              },
            ]),
          ),
        ).toMatchObject({ status: 'committed' });
      };

      await add('disabled-effect', 'aout1 opcodeThatIsUnavailable ain1\naout2 = ain2', false);
      await expectRevision(3n);

      const filterCode = 'aout1 butterlp ain1, 800\naout2 butterlp ain2, 800';
      if (profile === 'whole-CSD Score') {
        // The stock Csound check distinguishes a prohibited live install from
        // genuinely invalid authored code.
        const stock = project.read().data!.historyCopy();
        const filter = new Effect();
        filter.setCode(filterCode);
        stock.getMixer().getMaster().getPreEffects().push(filter);
        const csdPath = join(directory, 'valid-stock-filter.csd');
        await writeFile(csdPath, stock.toDiskCSD());
        expect(
          await runtime.executeCsound({
            kind: 'performance',
            operationId: 'live-mixer-valid-stock-filter',
            args: ['-n', '-d', '-m0', csdPath],
            cwd: directory,
          }),
        ).toMatchObject({ state: 'completed', exitCode: 0 });
      }
      expect(await client.getMixerRevisionStatus()).toMatchObject({
        ok: true,
        status: { cold: false },
      });
      await add('cold-filter', filterCode);
      await vi.waitFor(() => expect(issues.at(-1)?.owners).toContain('cold-filter'));
      expect(
        await history.commit(
          context.nextCommitRequest(documentId, project.read().revision, 'Duplicate Mixer Effect', [
            {
              mixer: {
                type: 'duplicateChainEntry',
                channelId: masterId,
                chain: 'pre',
                entryId: 'cold-filter',
                newEntryId: 'cold-filter-copy',
              },
            },
          ]),
        ),
      ).toMatchObject({ status: 'committed' });
      await add('rejected-effect', 'aout1 opcodeThatIsUnavailable ain1\naout2 = ain2');
      expect(
        project
          .read()
          .data!.getMixer()
          .getMaster()
          .getPreEffects()
          .map((entry) => getMixerEntrySnapshotId(entry)),
      ).toEqual(['disabled-effect', 'cold-filter', 'cold-filter-copy', 'rejected-effect']);
      expect(await client.getMixerRevisionStatus()).toMatchObject({
        ok: true,
        status: { audibleRevision: 3n },
      });

      // The valid warm owner can still move independently of the deferred chain.
      expect(
        await history.commit(
          context.nextCommitRequest(documentId, project.read().revision, 'Move Mixer Effect', [
            {
              mixer: {
                type: 'moveChainEntryAcrossChains',
                fromChannelId: masterId,
                fromChain: 'post',
                entryId: effectId,
                toChannelId: masterId,
                toChain: 'pre',
              },
            },
          ]),
        ),
      ).toMatchObject({ status: 'committed' });
      await vi.waitFor(async () => {
        expect(await client.getMixerRevisionStatus()).toMatchObject({
          ok: true,
          status: { audibleRevision: 4n },
        });
      });
      expect(issues.at(-1)?.owners).toContain('cold-filter');
      expect(bridge.getActiveSession()).toBe(session);
      if (profile === 'Always On parked') {
        expect(await shared.stop()).toBe(true);
        expect(bridge.getActiveSession()).toBe(session);
        expect(await shared.command({ ...shared.status().fence!, type: 'audio-off' })).toEqual({
          ok: true,
        });
        expect(bridge.getActiveSession()).toBeNull();
        expect(issues.at(-1)?.detail).toBeNull();
      }
    } finally {
      finishPreparation?.();
      standalone.reset();
      await shared.dispose();
      await bridge.stopEngine(false);
      await media.dispose();
      vi.unstubAllEnvs();
      clearSettingsCache();
      await rm(directory, { force: true, recursive: true });
    }
  },
  20_000,
);
