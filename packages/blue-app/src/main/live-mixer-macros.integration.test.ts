import { existsSync } from 'node:fs';
import { mkdtemp, rm, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { BlueData, Effect, GenericInstrument } from '@blue/data';
import { buildLiveMixerReference, decodeWavFile } from '@blue/data/test-support';
import { expect, it, vi } from 'vite-plus/test';
import {
  getMixerChannelSnapshotId,
  reconcileMixerWithArrangement,
  type MixerPatch,
} from '../shared/project-editor';
import { masterFile } from '../test-support/device-performance-evidence';
import { EngineBridge } from './engine-bridge';
import { EngineRuntimeService } from './engine-runtime';
import { reconcileLiveMixerCommit } from './live-mixer-commit';
import { ensureMixerEditorIdentities, liveMixerStartup } from './live-mixer-project';
import type { LiveMixerIssue } from './live-mixer-reconciliation';
import {
  clearSettingsCache,
  getSettingsFilePath,
  setSettingsFilePathForTesting,
} from './program-settings-store';
import { ProjectHistory } from './project-history';
import { MockHistoryContext } from './project-history-test-support';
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
const required =
  process.env.BLUE_REQUIRE_LIVE_MIXER_TESTS === '1' ||
  process.env.BLUE_REQUIRE_LIVE_MIXER_COLD_TESTS === '1';
const root = fileURLToPath(new URL('../../../../', import.meta.url));

it.runIf(Boolean(required || enginePath)).each([
  { source: '', macroOption: [], label: 'unshadowed' },
  { source: '#define M_PI #2#', macroOption: ['--omacro:M_PI=3'], label: 'source override' },
  { source: '', macroOption: ['--omacro:M_PI=2.5'], label: 'option override' },
])(
  'matches stock $label constants when adding an effect with default Mixer panning',
  async ({ source, macroOption, label }) => {
    if (!enginePath || !existsSync(enginePath))
      throw new Error('Set BLUE_ENGINE_PATH to a live-mixer sidecar.');
    const directory = await mkdtemp(join(tmpdir(), 'blue-live-mixer-macros-'));
    const pcmPath = join(directory, 'native.bluemast');
    vi.stubEnv('BLUE_LIVE_MIXER_CAPTURE_PATH', pcmPath);
    const priorSettingsPath = getSettingsFilePath();
    setSettingsFilePathForTesting(join(directory, 'settings.json'));
    clearSettingsCache();
    const runtime = new EngineRuntimeService({
      isPackaged: false,
      repoRoot: root,
      resourcesPath: root,
      getSettingsEnginePath: () => enginePath,
      getCsoundLibraryPath: () => process.env.CSOUND_LIBRARY_PATH ?? '',
    });
    const bridge = new EngineBridge(
      {
        isDestroyed: () => false,
        webContents: { isDestroyed: () => false, send: vi.fn() },
      } as never,
      enginePath,
      undefined,
      undefined,
      'realtime',
      runtime,
    );
    try {
      const data = new BlueData();
      const properties = data.getProjectProperties();
      properties.sampleRate = properties.diskSampleRate = '48000';
      properties.ksmps = properties.diskKsmps = '64';
      properties.channels = properties.diskChannels = '2';
      properties.useZeroDbFS = properties.diskUseZeroDbFS = true;
      const voice = new GenericInstrument();
      voice.setText('aVoice poscil 0.125, 350\nblueMixerOut aVoice, aVoice');
      data.getArrangement().addInstrumentWithId(voice, '1');
      data.getGlobalOrcSco().setGlobalOrc(`${source}\n#define BLUE_UNPROVEN #(2 + 3)#\n`);
      data.getGlobalOrcSco().setGlobalSco('i 1 0 4');
      const mixer = data.getMixer();
      mixer.setEnabled(true);
      expect(mixer.isPanningEnabled()).toBe(true);
      reconcileMixerWithArrangement(data);
      const masterId = getMixerChannelSnapshotId(mixer.getMaster());
      ensureMixerEditorIdentities(data);
      const base = data.historyCopy();
      const project = new ProjectSession();
      const initial = project.replace(data, join(directory, 'project.blue'));
      const documentId = initial.documentId!;
      const reconciliation = new ProjectRuntimeReconciliation({
        onLiveMixerCommit: (commit) =>
          reconcileLiveMixerCommit(bridge, () => project.read(), commit),
      });
      const history = new ProjectHistory({ session: project, reconciliation });
      const context = new MockHistoryContext('mixer-constant-add');
      const add = async (id: string, name: string, expression: string) => {
        const effect = new Effect();
        effect.setName(name);
        effect.setCode(`aout1 = ain1 * ${expression}\naout2 = ain2`);
        const patch: MixerPatch = {
          type: 'addEffectFromLibrary',
          channelId: masterId,
          chain: 'pre',
          entryId: id,
          libraryEffectId: '__new__',
          effectXml: effect.saveAsXML().toXml(),
        };
        const response = await history.commit(
          context.nextCommitRequest(documentId, project.read().revision, 'Add Mixer Effect', [
            { mixer: patch },
          ]),
        );
        expect(response.status).toBe('committed');
        return effect;
      };

      expect(await bridge.probeLiveMixerRevisionSupport()).toBe(true);
      const render = data.toRealtimePlaybackCSD(
        undefined,
        false,
        undefined,
        bridge.getLiveMixerCompileOptions(),
      );
      expect(render.csdText).toContain(
        "#define BLUE_MIXER_CALC_PAN_GAINS(POS'LEFT'RIGHT'LAW'BOOST)",
      );
      expect(render.csdText).toContain('$BLUE_MIXER_CALC_PAN_GAINS(');
      const issues: LiveMixerIssue[] = [];
      const playing = await bridge.playCSD(
        render.csdText,
        render.parameters,
        undefined,
        directory,
        ['-+rtaudio=null', '-odac', '-d', '-m0', ...macroOption],
        undefined,
        undefined,
        undefined,
        undefined,
        liveMixerStartup(
          render.liveMixer,
          documentId,
          initial.revision,
          (issue) => issues.push(issue),
          data,
        ),
      );
      if (!playing.ok) throw new Error(playing.errorMessage);
      const session = bridge.getActiveSession();
      const client = bridge.getClient()!;

      await add('unproven', 'Unverified Curve', '$BLUE_UNPROVEN');
      await vi.waitFor(() =>
        expect(issues.at(-1)).toMatchObject({
          owners: ['unproven'],
          detail: expect.stringMatching(/Unverified Curve.*\$BLUE_UNPROVEN.*undo the edit/),
        }),
      );
      expect(await client.getMixerRevisionStatus()).toMatchObject({
        status: { audibleRevision: 0n },
      });

      const effect = await add('verified', 'Stock Constant Gain', '$M_PI');
      // At 48 kHz the first 64-frame block contains only part of the 10 ms fade.
      const fadeFrames = 480;
      let frame: bigint | undefined;
      await vi.waitFor(
        async () => {
          const status = await client.getMixerRevisionStatus();
          if (!status.ok) throw new Error(status.message);
          expect(status.status.audibleRevision).toBe(1n);
          frame = status.status.snapshot?.lastApplied?.sampleFrame;
          expect(frame).toBeDefined();
          expect(status.status.frame).toBeGreaterThan(frame! + BigInt(fadeFrames + 64));
        },
        { timeout: 5000 },
      );
      expect(bridge.getActiveSession()).toBe(session);
      expect(issues.at(-1)?.owners).toEqual(['unproven']);
      await bridge.stopEngine(false);

      const adopted = base.historyCopy().getMixer();
      adopted.getMaster().getPreEffects().push(effect);
      const sampleFrame = Number(frame);
      const csdPath = join(directory, 'reference.csd');
      const wavPath = join(directory, 'reference.wav');
      await writeFile(
        csdPath,
        buildLiveMixerReference(base, [{ frame: sampleFrame, order: 0, mixer: adopted }]),
      );
      expect(
        await runtime.executeCsound({
          kind: 'performance',
          operationId: `mixer-macro-${label}`,
          args: ['-d', '-m0', '--format=wav:double', '-o', wavPath, ...macroOption, csdPath],
          cwd: directory,
        }),
      ).toMatchObject({ state: 'completed', exitCode: 0 });
      const { samples } = decodeWavFile(wavPath);
      const capture = masterFile(pcmPath, 48000);
      expect(capture.samples.length).toBeGreaterThan((sampleFrame + fadeFrames + 64) * 2);
      expect(capture.samples.findIndex((sample, index) => sample !== samples[index])).toBe(-1);

      const first = sampleFrame * 2;
      expect(first).toBeGreaterThanOrEqual(128);
      const difference = (start: number, threshold: number) =>
        capture.samples
          .slice(start, start + 128)
          .some(
            (sample, index) =>
              index % 2 === 0 && Math.abs(sample - capture.samples[start + index + 1]!) > threshold,
          );
      expect(difference(first - 128, 0)).toBe(false);
      expect(difference(first, 0)).toBe(true);
      expect(difference(first + fadeFrames * 2, 0.025)).toBe(true);
    } finally {
      await bridge.stopEngine(false);
      await rm(directory, { recursive: true, force: true });
      vi.unstubAllEnvs();
      setSettingsFilePathForTesting(priorSettingsPath);
      clearSettingsCache();
    }
  },
  15_000,
);
