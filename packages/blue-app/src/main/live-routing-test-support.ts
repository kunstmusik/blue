import { execFile } from 'node:child_process';
import { promisify } from 'node:util';
import { decodeWavFile } from '@blue/data/test-support';
import { BlueData, BlueSynthBuilder } from '@blue/data';
import { generateRealtimePlaybackCsd } from './csd-generation';
import { mkdir, mkdtemp, rm, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { expect, vi, type Mock } from 'vite-plus/test';
import { useFixedMixerPeer } from './fixed-mixer-test-support';
import { EngineRuntimeService } from './engine-runtime';
import { EngineBridge } from './engine-bridge';
import { reconcileLiveMixerCommit } from './live-mixer-commit';
import type { LiveMixerIssue } from './live-mixer-reconciliation';
import { ProjectSession } from './project-session';
import { ProjectHistory } from './project-history';
import { MockHistoryContext } from './project-history-test-support';
import { buildRuntimeBindingRegistry } from './runtime-parameter-sync';
import { ProjectRuntimeReconciliation } from './project-runtime-reconciliation';
import { SharedProjectPlayback } from './shared-project-playback';
import { ClipStretchPreparation } from './clip-stretch-preparation';
import { clearSettingsCache, setSettingsFilePathForTesting } from './program-settings-store';

const engine = process.env.BLUE_ENGINE_PATH;
const root = fileURLToPath(new URL('../../../../', import.meta.url));

export async function session(
  data: BlueData,
  leadId: string,
  {
    capture = false,
    bindControls = false,
    fixedMixer = false,
  }: {
    capture?: boolean;
    bindControls?: boolean;
    fixedMixer?: boolean;
  } = {},
) {
  if (!engine) throw Error('Set BLUE_ENGINE_PATH to a staged sidecar.');
  const evidenceRoot = capture ? process.env.BLUE_SHARED_TEST_CAPTURE_ROOT : undefined;
  if (evidenceRoot) await mkdir(evidenceRoot, { recursive: true });
  const dir = await mkdtemp(join(evidenceRoot || tmpdir(), 'blue-live-routing-'));
  const master = join(dir, 'audio.raw');
  if (capture) vi.stubEnv('BLUE_SHARED_PLAYBACK_CAPTURE_PATH', master);
  vi.stubEnv('BLUE_SHARED_PLAYBACK_TEST_PROFILE', '1');
  setSettingsFilePathForTesting(join(dir, 'settings.json'));
  clearSettingsCache();
  const runtime = new EngineRuntimeService({
    isPackaged: false,
    repoRoot: root,
    resourcesPath: root,
    getSettingsEnginePath: () => engine,
    getCsoundLibraryPath: () => process.env.CSOUND_LIBRARY_PATH ?? '',
  });
  if (fixedMixer) useFixedMixerPeer(runtime);
  const bridge = new EngineBridge(
    {
      isDestroyed: () => false,
      webContents: { isDestroyed: () => false, send: vi.fn() },
    } as never,
    engine,
    undefined,
    undefined,
    'realtime',
    runtime,
  );
  const media = new ClipStretchPreparation({
    executeCsound: (request, hooks) => runtime.executeCsound(request, hooks),
  });
  const project = new ProjectSession();
  project.replace(data, join(dir, 'session.blue'));
  const stock: Mock<
    (
      ...args: Parameters<typeof generateRealtimePlaybackCsd>
    ) => Promise<Awaited<ReturnType<typeof generateRealtimePlaybackCsd>>>
  > = vi.fn(async (...args: Parameters<typeof generateRealtimePlaybackCsd>) =>
    generateRealtimePlaybackCsd(...args),
  );
  const restart: Mock = vi.fn();
  const notifyOrchestra: Mock = vi.fn();
  const mixerIssue: Mock<(issue: LiveMixerIssue) => void> =
    vi.fn<(issue: LiveMixerIssue) => void>();
  let diagnostics = '';
  bridge.setOutputCallback((message) => {
    diagnostics = (diagnostics + message).slice(-4096);
  });
  const reconciliation = new ProjectRuntimeReconciliation({
    previewLiveRoute: (key, value, current) => bridge.previewLiveRoute(key, value, current),
    onLiveMixerCommit: (commit) => reconcileLiveMixerCommit(bridge, () => project.read(), commit),
    onLiveOrchestraCommit: (commit) => shared.onOrchestraCommit(commit),
    getLiveOrchestraHistoryBytes: (ids) => shared.getOrchestraHistoryBytes(ids),
  });
  const shared = new SharedProjectPlayback({
    registerRuntimePerformance: bindControls
      ? (installed, render, engine, current) => {
          reconciliation.registerPerformance(
            'timeline',
            1,
            {
              async applyOperation(operation) {
                if (!current() || operation.kind !== 'channel-value') return { status: 'rejected' };
                const reply = await engine.setChannel(operation.channel, operation.value);
                return reply.ok
                  ? { status: 'applied' }
                  : { status: 'rejected', message: reply.message };
              },
            },
            buildRuntimeBindingRegistry(
              installed,
              render.parameters,
              render.blueX7Bindings,
              render.pannerBindings,
            ),
            { sharedScoreOwned: true },
          );
          return () => reconciliation.stopPerformance('timeline');
        }
      : undefined,
    onMixerIssue: mixerIssue,
    prepareStockScore: stock,
    restartStockLoop: restart,
    notifyOrchestra,
    enabled: () => true,
    bridge: () => bridge,
    projectDirectory: () => dirname(project.read().filePath!),
    readProject: () => project.read(),
    prepareMedia: media,
    engineOptions: () => ['-+rtaudio=null', '-odac', '-d', '-m0'],
    notify: () => {},
  });
  const history = new ProjectHistory({
    session: project,
    reconciliation,
    publishUpdated: () => shared.onProjectEdit(),
  });
  const ctx = new MockHistoryContext('live');
  const request = () => [project.read().documentId!, project.read().revision] as const;
  const edit = async (text: string) => {
    const patch =
      data.getArrangement().getInstrumentById(leadId) instanceof BlueSynthBuilder
        ? { instrumentText: text }
        : { text };
    const result = await history.commit(
      ctx.nextCommitRequest(...request(), 'Edit Instrument', [
        { orchestra: { type: 'updateInstrument', assignmentId: leadId, patch } },
      ]),
    );
    expect(result.status).toBe('committed');
  };
  const row = () => shared.readLiveOrchestra()!.owners.find((o) => o.publicId === leadId)!;
  const apply = () => {
    const snap = shared.readLiveOrchestra()!;
    return shared.applyLiveOrchestra({
      owner: row().owner,
      expectedVersion: row().authored.version,
      documentId: snap.documentId,
      generation: snap.generation,
      correlation: 'apply-' + project.read().revision,
    });
  };
  const accepted = async () => {
    await vi.waitFor(() => expect(row().pendingCorrelation).toBeNull(), {
      interval: 5,
      timeout: 5000,
    });
    expect(row().state, row().reason?.message).toBe('current');
    expect(row().accepted).toEqual(row().authored);
  };

  const dispose = async () => {
    await shared.dispose();
    await bridge.stopEngine(false);
    await media.dispose();
    vi.unstubAllEnvs();
    clearSettingsCache();
    if (!evidenceRoot) await rm(dir, { force: true, recursive: true });
  };
  return {
    shared,
    bridge,
    project,
    history,
    reconciliation,
    ctx,
    request,
    edit,
    row,
    apply,
    accepted,
    stock,
    restart,
    notifyOrchestra,
    mixerIssue,
    master,
    dir,
    diagnostics: () => diagnostics,
    dispose,
  };
}

export async function renderStock(directory: string, name: string, csdText: string) {
  const stockDir = join(directory, name);
  await mkdir(stockDir);
  await writeFile(join(stockDir, 'render.csd'), csdText);
  await promisify(execFile)(
    'csound',
    ['-d', '-m0', '--format=wav:double', '-o', 'render.wav', 'render.csd'],
    { cwd: stockDir, env: { ...process.env, CSOUND7RC: '' } },
  );
  return decodeWavFile(join(stockDir, 'render.wav'));
}
