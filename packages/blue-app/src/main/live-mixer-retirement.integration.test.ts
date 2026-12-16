import { existsSync } from 'node:fs';
import { mkdtemp, readFile, rm, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { BlueData, Effect, GenericInstrument } from '@blue/data';
import type { MixerRevisionFence, MixerRevisionReply } from '@blue/engine-client';
import { expect, it, vi } from 'vite-plus/test';
import {
  getMixerChannelSnapshotId,
  getMixerEntrySnapshotId,
} from '../shared/project-editor/identity';
import { reconcileMixerWithArrangement } from '../shared/project-editor/snapshot-mixer-orchestra';
import { EngineBridge } from './engine-bridge';
import { EngineRuntimeService } from './engine-runtime';
import { useFixedMixerPeer } from './fixed-mixer-test-support';
import { reconcileLiveMixerCommit } from './live-mixer-commit';
import { ensureMixerEditorIdentities, liveMixerStartup } from './live-mixer-project';
import { clearSettingsCache, setSettingsFilePathForTesting } from './program-settings-store';
import { ProjectHistory } from './project-history';
import { createDeferred, MockHistoryContext } from './project-history-test-support';
import { ProjectRuntimeReconciliation } from './project-runtime-reconciliation';
import { ProjectSession } from './project-session';

vi.mock('electron', () => ({
  app: { getPath: () => tmpdir() },
  BrowserWindow: class {},
  dialog: { showSaveDialog: vi.fn() },
  shell: { showItemInFolder: vi.fn() },
}));
vi.mock('./workbench-window-host', () => ({ broadcastToWorkbenchWindows: () => {} }));

const enginePath = process.env.BLUE_ENGINE_PATH;
const repository = fileURLToPath(new URL('../../../../', import.meta.url));
const window = {
  isDestroyed: () => false,
  webContents: { isDestroyed: () => false, send: vi.fn() },
} as never;

it.runIf(Boolean(enginePath || process.env.BLUE_REQUIRE_LIVE_MIXER_TESTS === '1'))(
  'reopens the Mixer after losing the sidecar with a delayed removal receipt',
  async () => {
    if (!enginePath || !existsSync(enginePath))
      throw new Error('Set BLUE_ENGINE_PATH to the Mixer sidecar.');
    const directory = await mkdtemp(join(tmpdir(), 'blue-mixer-reopen-'));
    setSettingsFilePathForTesting(join(directory, 'settings.json'));
    clearSettingsCache();
    const runtime = new EngineRuntimeService({
      isPackaged: false,
      repoRoot: repository,
      resourcesPath: repository,
      getSettingsEnginePath: () => enginePath,
      getCsoundLibraryPath: () => process.env.CSOUND_LIBRARY_PATH ?? '',
    });
    useFixedMixerPeer(runtime);
    const bridge = new EngineBridge(window, enginePath, undefined, undefined, 'realtime', runtime);
    const project = new ProjectSession();
    const history = new ProjectHistory({
      session: project,
      reconciliation: new ProjectRuntimeReconciliation({
        onLiveMixerCommit: (commit) =>
          reconcileLiveMixerCommit(bridge, () => project.read(), commit),
      }),
    });
    const context = new MockHistoryContext('live-mixer-reopen');
    const data = new BlueData();
    data.getMixer().setEnabled(true);
    const signal = new GenericInstrument();
    signal.setText('aTone poscil 0.25, 440\nblueMixerOut aTone, aTone');
    data.getArrangement().addInstrumentWithId(signal, '1');
    reconcileMixerWithArrangement(data);
    data.getGlobalOrcSco().setGlobalSco('i 1 0 8');
    const effect = new Effect();
    effect.setName('Project Delay');
    effect.setCode('aout1 delay ain1, 0.02\naout2 delay ain2, 0.02');
    const master = data.getMixer().getMaster();
    master.getPreEffects().push(effect);
    const effectId = getMixerEntrySnapshotId(effect);
    const masterId = getMixerChannelSnapshotId(master);
    const path = join(directory, 'retirement.blue');
    const original = project.replace(data, path);
    const originalDocumentId = original.documentId!;
    const inFlight = createDeferred<MixerRevisionFence>();
    const delayed = createDeferred<MixerRevisionReply>();
    const startCurrentProject = async () => {
      const { data, documentId, revision } = project.read();
      if (!data || !documentId) throw new Error('No current project.');
      ensureMixerEditorIdentities(data);
      const render = data.toRealtimePlaybackCSD(
        undefined,
        false,
        undefined,
        bridge.getLiveMixerCompileOptions(),
      );
      const result = await bridge.playCSD(
        render.csdText,
        render.parameters,
        undefined,
        directory,
        ['-+rtaudio=null', '-odac', '-d', '-m0'],
        undefined,
        undefined,
        undefined,
        undefined,
        liveMixerStartup(render.liveMixer, documentId, revision, undefined, data),
      );
      expect(result, result.errorMessage).toMatchObject({ ok: true });
      expect(bridge.hasLiveMixerRevision()).toBe(true);
    };
    try {
      expect(await bridge.probeLiveMixerRevisionSupport()).toBe(true);
      await startCurrentProject();
      const oldSession = bridge.getActiveSession()!;
      const oldClient = bridge.getClient()!;
      const publish = oldClient.publishMixerRevision.bind(oldClient);
      const publication = vi
        .spyOn(oldClient, 'publishMixerRevision')
        .mockImplementation(async (fence, canSend) => {
          const reply = await publish(fence, canSend);
          expect(reply.ok).toBe(true);
          inFlight.resolve(fence);
          return delayed.promise;
        });
      expect(
        await history.commit(
          context.nextCommitRequest(
            originalDocumentId,
            project.read().revision,
            'Remove Mixer Effect',
            [
              {
                mixer: {
                  type: 'removeChainEntry',
                  channelId: masterId,
                  chain: 'pre',
                  entryId: effectId,
                },
              },
            ],
          ),
        ),
      ).toMatchObject({ status: 'committed' });
      await vi.waitFor(() => expect(publication).toHaveBeenCalledOnce());
      const fence = await inFlight.promise;
      let adoption: MixerRevisionReply | undefined;
      await vi.waitFor(async () => {
        adoption = await oldClient.inspectMixerRevision(fence);
        expect(adoption).toMatchObject({ ok: true, receipt: { outcome: 'applied' } });
        expect(await oldClient.getMixerRevisionStatus()).toMatchObject({
          ok: true,
          status: { audibleRevision: 1n },
        });
      });
      await writeFile(path, project.read().data!.saveToString());
      // End the old sidecar before the host can consume the removal receipt.
      expect(oldSession.getChildProcess()?.kill()).toBe(true);
      await oldSession.awaitExit();
      await vi.waitFor(() => expect(bridge.getActiveSession()).toBeNull());
      const reopened = project.replace(BlueData.loadFromString(await readFile(path, 'utf8')), path);
      expect(reopened.documentId).not.toBe(originalDocumentId);
      expect(reopened.data!.getMixer().getMaster().getPreEffects()).toHaveLength(0);
      await startCurrentProject();
      const newClient = bridge.getClient()!;
      const newSession = bridge.getActiveSession();
      const status = await newClient.getMixerRevisionStatus();
      expect(status).toMatchObject({ ok: true, status: { audibleRevision: 0n, draining: 0 } });
      if (!status.ok) throw new Error(status.message);
      expect(status.status.engineGeneration).not.toBe(fence.engineGeneration);
      delayed.resolve(adoption!);
      await expect(newClient.publishMixerRevision(fence)).resolves.toMatchObject({
        ok: true,
        receipt: { outcome: 'session-ended', audibleRevision: 0n },
      });
      expect(await newClient.getMixerRevisionStatus()).toMatchObject({
        ok: true,
        status: {
          engineGeneration: status.status.engineGeneration,
          audibleRevision: 0n,
          draining: 0,
        },
      });
      expect(bridge.getActiveSession()).toBe(newSession);
    } finally {
      delayed.resolve({ ok: false, message: 'test cleanup' });
      await bridge.stopEngine(false);
      clearSettingsCache();
      await rm(directory, { force: true, recursive: true });
    }
  },
  12_000,
);
