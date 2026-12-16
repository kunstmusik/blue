import { execFile } from 'node:child_process';
import { createReadStream, existsSync } from 'node:fs';
import { cp, mkdir, mkdtemp, open, readFile, readdir, rm, stat, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { delimiter, dirname, isAbsolute, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { promisify, stripVTControlCharacters } from 'node:util';
import {
  initializeJavaScriptRuntime,
  JavaScriptSession,
  setExternalCommandExecutor,
  type BlueData,
} from '@blue/data';
import type { RuntimeScoreSharedSnapshot } from '@blue/engine-client';
import { expect, it, vi } from 'vite-plus/test';
import { createDefaultProgramSettings } from '../shared/program-settings';
import { preflightBlueEngineScoreAudioLayout } from './audio-layout-preflight';
import { ClipStretchPreparation } from './clip-stretch-preparation';
import { generateRealtimePlaybackCsd } from './csd-generation';
import { EngineBridge } from './engine-bridge';
import { EngineRuntimeService } from './engine-runtime';
import { createMainExternalExecutor } from './external-executor';
import { JavaRuntimeClient } from './java-runtime/java-runtime-client';
import { JavaRuntimeSessionManager } from './java-runtime/java-runtime-session';
import { clearSettingsCache, setSettingsFilePathForTesting } from './program-settings-store';
import { buildRealtimeEngineOptions } from './program-settings-usage';
import { prepareProjectXml } from './project-replacement-flow';
import { ProjectSession } from './project-session';
import { buildAutomationRuntimeTimingContext } from './score-automation-runtime-sync';
import { SharedProjectPlayback } from './shared-project-playback';

vi.mock('electron', () => ({ app: { getPath: () => tmpdir() }, BrowserWindow: class {} }));
vi.mock('./workbench-window-host', () => ({ broadcastToWorkbenchWindows: () => {} }));

const root = fileURLToPath(new URL('../../../../', import.meta.url));
const inventory = {
  source: join(root, 'examples'),
  bundled: join(root, 'packages/blue-app/assets/examples'),
};
const evidencePath = process.env.BLUE_EXAMPLE_AUDIO_EVIDENCE;
const csound = process.env.CSOUND_EXECUTABLE ?? 'csound';
const enginePath = process.env.BLUE_ENGINE_PATH;
const referenceOnly = process.env.BLUE_EXAMPLE_REFERENCE_ONLY === '1';
const diagnosticFile = process.env.BLUE_EXAMPLE_DIAGNOSTIC_FILE;
const shard = process.env.BLUE_EXAMPLE_SHARD ?? '1/1';
const [shardIndex = 0, shardCount = 0] = shard.split('/').map(Number);
const run = promisify(execFile);
const renderTimeout = 30 * 60_000;
const randomSeed = 8675309;
const authoredSeed = /^([ \t]*seed[ \t]+)0(?=[ \t;\r]|$)/gm;
const defaultPinkNoiseSeed = /^([ \t]*\w+[ \t]+pinkish[ \t]+\d+)([ \t]*(?:;[^\r\n]*)?)$/gm;
const timeRandomOpcodeSeed =
  /^([ \t]*\w+[ \t]+rand[hi][ \t]+[^,\r\n]+,[^,\r\n]+,[ \t]*)2(?=[ \t,;\r]|$)/gm;
const settings = createDefaultProgramSettings(process.platform);
const window = {
  isDestroyed: () => false,
  webContents: { isDestroyed: () => false, send: vi.fn() },
} as never;
type PrepareStockScore = NonNullable<
  ConstructorParameters<typeof SharedProjectPlayback>[0]['prepareStockScore']
>;

interface AudioSummary {
  sampleRate: number;
  channels: number;
  frames: number;
  peak: number;
}

interface ExampleOutcome {
  file: string;
  inventory: keyof typeof inventory;
  stage: string;
  warnings: string[];
  referenceDriver?: 'stock-command' | 'ordinary-engine';
  reference?: AudioSummary;
  shared?: AudioSummary;
  playFrame?: number;
  authoredLoop?: boolean;
  csoundSeed?: number;
  clojureSeed?: number;
  jythonSeed?: number;
  pythonSeed?: number;
  authoredSeedSmoke?: { reference: AudioSummary; shared: AudioSummary };
  error?: string;
}

function sampleDirectory(data: BlueData, directory: string): string | undefined {
  const mediaFolder = data.getProjectProperties().mediaFolder?.trim() || 'media';
  const media = isAbsolute(mediaFolder) ? mediaFolder : resolve(directory, mediaFolder);
  return existsSync(media) ? media : undefined;
}

async function summarizeRaw(
  filePath: string,
  sampleRate: number,
  channels: number,
  start = 0,
): Promise<AudioSummary> {
  if (
    !Number.isSafeInteger(channels) ||
    channels <= 0 ||
    !Number.isSafeInteger(sampleRate) ||
    sampleRate <= 0
  )
    throw new Error('Invalid audio capture format.');
  let count = 0;
  let peak = 0;
  for await (const packet of createReadStream(filePath, { start })) {
    const buffer: Buffer = packet;
    if (buffer.length % 8) throw new Error('Truncated double-precision audio capture.');
    for (let at = 0; at < buffer.length; at += 8) {
      const sample = buffer.readDoubleLE(at);
      if (!Number.isFinite(sample)) throw new Error('Audio capture contains a nonfinite sample.');
      peak = Math.max(peak, Math.abs(sample));
    }
    count += buffer.length / 8;
  }
  if (count % channels) throw new Error('Audio capture ends with an incomplete frame.');
  return { channels, sampleRate, frames: count / channels, peak };
}

async function compareAudio(
  reference: string,
  actual: string,
  referenceStart: number,
  actualStart: number,
  channels: number,
) {
  const left = await open(reference, 'r');
  const right = await open(actual, 'r');
  try {
    const expected = Buffer.alloc(64 * 1024);
    const observed = Buffer.alloc(expected.length);
    let cursor = 0;
    while (true) {
      const { bytesRead } = await left.read(expected, 0, expected.length, referenceStart + cursor);
      if (!bytesRead) return;
      const actualRead = await right.read(observed, 0, bytesRead, actualStart + cursor);
      if (actualRead.bytesRead !== bytesRead) throw new Error('The Shared capture ended early.');
      if (!expected.subarray(0, bytesRead).equals(observed.subarray(0, bytesRead))) {
        for (let offset = 0; offset < bytesRead; offset += 8) {
          const expectedSample = expected.readDoubleLE(offset);
          const actualSample = observed.readDoubleLE(offset);
          if (expectedSample === actualSample) continue;
          const sample = (cursor + offset) / 8;
          throw new Error(
            `Audio differs at frame ${Math.floor(sample / channels)}, channel ${sample % channels}: ${expectedSample} vs ${actualSample}.`,
          );
        }
      }
      cursor += bytesRead;
    }
  } finally {
    await right.close();
    await left.close();
  }
}

function audioOptions(data: BlueData, directory: string | null): string[] {
  const archiveOptions = buildRealtimeEngineOptions(data, directory, settings).filter(
    (option) => !/^(?:-[oiLMQ]|--(?:input|output)|-\+(?:rtaudio|rtmidi))/.test(option),
  );
  const sfDir = directory && sampleDirectory(data, directory);
  return [...archiveOptions, '-d', '-m0', ...(sfDir ? [`--env:SFDIR=${sfDir}`] : [])];
}

async function renderStockCommand(
  data: BlueData,
  directory: string,
  csd: string,
  csdPath: string,
  audioPath: string,
) {
  await writeFile(csdPath, csd);
  const result = await run(
    csound,
    [...audioOptions(data, directory), '--format=raw:double', '-o', audioPath, csdPath],
    {
      cwd: directory,
      timeout: renderTimeout,
      killSignal: 'SIGKILL',
      maxBuffer: 8 * 1024 * 1024,
    },
  );
  if (/[1-9]\d* errors in performance/.test(result.stderr + result.stdout))
    throw new Error(result.stderr + result.stdout);
  const props = data.getProjectProperties();
  return summarizeRaw(audioPath, Number(props.sampleRate), Number(props.channels));
}

async function readNativeMaster(masterPath: string, playFrame: number) {
  const file = await open(masterPath, 'r');
  const header = Buffer.alloc(16);
  try {
    if (
      (await file.read(header)).bytesRead !== header.length ||
      header.subarray(0, 8).toString('ascii') !== 'BLUEMAST'
    ) {
      throw new Error('The native audio capture header is invalid.');
    }
  } finally {
    await file.close();
  }
  const channels = header.readUInt32LE(12);
  const sampleRate = header.readUInt32LE(8);
  const start = header.length + playFrame * channels * 8;
  if ((await stat(masterPath)).size < start)
    throw new Error('The native capture ended before Play.');
  return { playFrame, start, audio: await summarizeRaw(masterPath, sampleRate, channels, start) };
}

function throwOnPerformanceError(output: string) {
  if (/[1-9]\d* errors in performance|note deleted\.|INIT ERROR/i.test(output))
    throw new Error(output);
}

async function renderOrdinary(
  service: EngineRuntimeService,
  data: BlueData,
  directory: string,
  masterPath: string,
  render: Awaited<ReturnType<typeof generateRealtimePlaybackCsd>>,
) {
  const bridge = new EngineBridge(window, enginePath, undefined, undefined, 'realtime', service, {
    liveMixerEnabled: false,
  });
  let output = '';
  let terminal: string | undefined;
  bridge.setOutputCallback((text) => {
    output = (output + text).slice(-16_384);
  });
  bridge.setPlaybackCompleteCallback((stopReason) => {
    terminal = stopReason;
  });
  try {
    vi.stubEnv('BLUE_EXAMPLE_MASTER_CAPTURE_PATH', masterPath);
    const playback = await bridge.playCSD(
      render.csdText,
      render.parameters,
      buildAutomationRuntimeTimingContext(data),
      directory,
      [...audioOptions(data, directory), '-+rtaudio=null', '-odac'],
    );
    if (!playback.ok)
      throw new Error(playback.errorMessage ?? 'Ordinary Score playback did not start.');
    await vi.waitFor(() => expect(terminal).toBeDefined(), { timeout: renderTimeout });
    if (terminal !== 'completed') throw new Error(`Ordinary Score ended with ${terminal}.`);
    throwOnPerformanceError(output);
    return await readNativeMaster(masterPath, 0);
  } catch (error) {
    throw new Error(`${diagnostic(error)}\n${output}`.trim());
  } finally {
    await bridge.dispose();
  }
}

async function renderShared(
  service: EngineRuntimeService,
  data: BlueData,
  projectPath: string,
  masterPath: string,
  seeded: boolean,
  prepareStockScore: PrepareStockScore,
  saveProgram?: (csd: string) => Promise<void>,
) {
  const directory = dirname(projectPath);
  let appliedPlay: RuntimeScoreSharedSnapshot['results'][number] | undefined;
  let output = '';
  class CaptureBridge extends EngineBridge {
    override async startSharedPlayback(
      options: Parameters<EngineBridge['startSharedPlayback']>[0],
    ) {
      const csd = seeded ? seedCsound(options.csd) : options.csd;
      await saveProgram?.(csd);
      const handle = await super.startSharedPlayback({ ...options, csd });
      return {
        ...handle,
        read: async () => {
          const snapshot = await handle.read();
          appliedPlay ??= snapshot.results.find(
            ({ kind, code }) => kind === 'play' && code === 'applied',
          );
          return snapshot;
        },
      };
    }
  }
  const bridge = new CaptureBridge(window, enginePath, undefined, undefined, 'realtime', service);
  bridge.setOutputCallback((text) => {
    output = (output + text).slice(-16_384);
  });
  const project = new ProjectSession();
  project.replace(data, projectPath);
  const prepareMedia = new ClipStretchPreparation({
    executeCsound: (request, hooks) => service.executeCsound(request, hooks),
  });
  const app = new SharedProjectPlayback({
    enabled: () => true,
    requireLiveMixer: true,
    readProject: () => project.read(),
    bridge: () => bridge,
    projectDirectory: () => directory,
    sampleDirectory: (source) => sampleDirectory(source, directory) ?? null,
    engineOptions: (source, dir) => [...audioOptions(source, dir), '-+rtaudio=null', '-odac'],
    prepareStockScore,
    automationTiming: buildAutomationRuntimeTimingContext,
    prepareMedia,
    notify: () => {},
  });
  try {
    vi.stubEnv('BLUE_EXAMPLE_MASTER_CAPTURE_PATH', masterPath);
    if ((await app.play()) !== true)
      throw new Error(app.status().reason ?? 'Shared Play did not start.');
    await vi.waitFor(
      () => {
        const status = app.status();
        expect(
          Boolean(status.reason) ||
            (status.transport === 'stopped' && bridge.getActiveSession() === null),
        ).toBe(true);
      },
      { timeout: renderTimeout },
    );
    if (app.status().reason) throw new Error(app.status().reason);
    if (!appliedPlay?.effective) throw new Error('The native Shared Play receipt was unavailable.');
    throwOnPerformanceError(output);
    return await readNativeMaster(masterPath, Number(appliedPlay.effective.frame));
  } catch (error) {
    throw new Error(`${diagnostic(error)}\n${output}`.trim());
  } finally {
    await app.dispose();
    await bridge.dispose();
    await prepareMedia.dispose();
  }
}

function seedCsound(program: string): string {
  return (
    program
      .replace(authoredSeed, (_match, prefix: string) => `${prefix}${randomSeed}`)
      .replace(defaultPinkNoiseSeed, `$1, 0, 0, ${randomSeed}$2`)
      // randh/randi seed from the clock for a seed above one.
      .replace(timeRandomOpcodeSeed, (_match, prefix: string) => `${prefix}${randomSeed / 2 ** 31}`)
  );
}

function diagnostic(error: unknown): string {
  const failure = error as { message?: string; stderr?: string; stdout?: string };
  return stripVTControlCharacters(
    [failure.stderr, failure.stdout, failure.message ?? String(error)].filter(Boolean).join('\n'),
  ).trim();
}

it.runIf(Boolean(evidencePath))(
  diagnosticFile
    ? `diagnoses ${diagnosticFile} in the source and bundled examples`
    : referenceOnly
      ? `captures the ordinary realtime reference for example shard ${shard}`
      : `qualifies source and bundled examples against ordinary realtime playback for shard ${shard}`,
  async () => {
    if (!/^\d+\/\d+$/.test(shard) || shardIndex < 1 || shardIndex > shardCount || shardCount > 67) {
      throw new Error('BLUE_EXAMPLE_SHARD must be a 1-based index/count with at most 67 shards.');
    }
    if (!referenceOnly)
      expect(
        enginePath && existsSync(enginePath),
        'Set BLUE_ENGINE_PATH to the built sidecar.',
      ).toBeTruthy();
    const scratch = await mkdtemp(join(tmpdir(), 'blue-shared-examples-'));
    const pythonPath = process.env.PYTHONPATH;
    const pythonSeedDirectory = join(scratch, 'seed-python');
    await mkdir(pythonSeedDirectory);
    // Seed AthenaCL's own Random instances while tempfile retains the original class.
    await writeFile(
      join(pythonSeedDirectory, 'sitecustomize.py'),
      [
        'import random, tempfile',
        'class _VerificationRandom(random.Random):',
        '    def seed(self, value=None, *args, **kwargs):',
        `        return super().seed(${randomSeed} if value is None else value, *args, **kwargs)`,
        'random.Random = _VerificationRandom',
        `random.seed(${randomSeed})`,
        '',
      ].join('\n'),
    );
    const outcomes: ExampleOutcome[] = [];
    const service = new EngineRuntimeService({
      isPackaged: false,
      repoRoot: root,
      resourcesPath: root,
      getSettingsEnginePath: () => enginePath ?? '',
      getCsoundLibraryPath: () => process.env.CSOUND_LIBRARY_PATH ?? '',
      probeTimeoutMs: 30_000,
    });
    const java = new JavaRuntimeSessionManager(
      { isPackaged: false, mainModuleDir: import.meta.dirname, userDataPath: scratch },
      { createClient: (options) => new JavaRuntimeClient({ ...options, timeout: 30_000 }) },
    );
    let projectDirectory: string | null = null;
    setExternalCommandExecutor(createMainExternalExecutor(() => projectDirectory));
    setSettingsFilePathForTesting(join(scratch, 'settings.json'));
    clearSettingsCache();
    vi.stubEnv('BLUE_SHARED_PLAYBACK_TEST_PROFILE', '1');
    vi.stubEnv('CSOUND7RC', '');
    try {
      await initializeJavaScriptRuntime();
      if (evidencePath) await mkdir(dirname(evidencePath), { recursive: true });
      for (const [kind, original] of Object.entries(inventory) as [
        keyof typeof inventory,
        string,
      ][]) {
        const staged = join(scratch, kind);
        await cp(original, staged, { recursive: true });
        const projects = (await readdir(staged, { recursive: true }))
          .filter((name) => name.endsWith('.blue'))
          .sort();
        expect(projects, `${kind} corpus inventory`).toHaveLength(67);
        const selected = diagnosticFile
          ? projects.filter((file) => file.replaceAll('\\', '/') === diagnosticFile)
          : projects.filter((_file, index) => index % shardCount === shardIndex - 1);
        for (const file of selected) {
          const project = join(staged, file);
          projectDirectory = dirname(project);
          const outcome: ExampleOutcome = {
            file: file.replaceAll('\\', '/'),
            inventory: kind,
            stage: 'load',
            warnings: [],
          };
          outcomes.push(outcome);
          const csdPath = join(scratch, 'reference.csd');
          const audioPath = join(scratch, 'reference.raw');
          const masterPath = join(scratch, 'shared.raw');
          const javascript = new JavaScriptSession();
          try {
            const xml = await readFile(project, 'utf8');
            const usesExternalPython = /\bpython\s+athenaPipe\.py\b/.test(xml);
            if (usesExternalPython) {
              outcome.pythonSeed = randomSeed;
              vi.stubEnv(
                'PYTHONPATH',
                [pythonSeedDirectory, pythonPath].filter(Boolean).join(delimiter),
              );
            }
            const data = await prepareProjectXml(xml, project, (warnings) => {
              outcome.warnings = warnings.map(({ message }) => message);
            });
            outcome.authoredLoop = data.isLoopRendering();
            data.setLoopRendering(false);
            outcome.stage = 'reference generation';
            const runtime = data.usesJavaRuntime()
              ? await java.ensureReady(data, outcomes.length, project)
              : undefined;
            const usesPmask = /\b(?:import pmask|from pmask import)\b/.test(xml);
            const usesClojureRandom = /\(rand\s/.test(xml);
            const prepareScripts = async (source: BlueData) => {
              javascript.reinitialize();
              if (runtime && usesClojureRandom) {
                outcome.clojureSeed = randomSeed;
                const seeded = await runtime.evaluateClojure({
                  code: `(let [rng (java.util.Random. ${randomSeed})]
                    (intern *ns* 'rand (fn ([] (.nextDouble rng)) ([n] (* n (.nextDouble rng))))))`,
                });
                if (!seeded.ok)
                  throw new Error(
                    `Could not initialize the reproducible Clojure random seed: ${JSON.stringify(seeded.error)}`,
                  );
              }
              if (runtime && (usesPmask || /\b(?:import random|from random import)\b/.test(xml))) {
                outcome.jythonSeed = randomSeed;
                const code = ['import random', `random.seed(${randomSeed})`];
                if (usesPmask) {
                  // PMask creates separate Jython Wichmann-Hill generators with implicit seeds.
                  code.push(
                    'if not hasattr(random, "_blue_original_wichmann_hill"):',
                    '    random._blue_original_wichmann_hill = random.WichmannHill',
                    `_blue_seed_sequence = random.Random(${randomSeed})`,
                    'class _BlueVerificationWichmannHill(random._blue_original_wichmann_hill):',
                    '    def seed(self, value=None):',
                    '        if value is None: value = _blue_seed_sequence.randrange(1, 2147483647)',
                    '        return random._blue_original_wichmann_hill.seed(self, value)',
                    'random.WichmannHill = _BlueVerificationWichmannHill',
                  );
                }
                const seeded = await runtime.evaluateJythonScript({
                  code: code.join('\n'),
                });
                if (!seeded.ok)
                  throw new Error(
                    `Could not initialize the reproducible Jython random seed: ${JSON.stringify(seeded.error)}`,
                  );
              }
              await source.processOnLoadAsync(javascript, runtime);
            };
            await prepareScripts(data);
            const sfDir = sampleDirectory(data, projectDirectory);
            const layout = preflightBlueEngineScoreAudioLayout(data, { projectDirectory, sfDir });
            if (!layout.success)
              throw new Error(layout.diagnostics.map(({ message }) => message).join('\n'));
            const reference = await generateRealtimePlaybackCsd(data, {
              session: javascript,
              runtimeClient: runtime,
              layoutManifest: layout.manifest,
            });
            const deterministic = seedCsound(reference.csdText);
            const explicitlySeeded = deterministic !== reference.csdText;
            if (explicitlySeeded) outcome.csoundSeed = randomSeed;
            const diagnosticBase =
              diagnosticFile && evidencePath ? `${evidencePath}.${kind}` : null;
            if (diagnosticBase) {
              await writeFile(
                `${diagnosticBase}.reference.csd`,
                deterministic.replaceAll(scratch, '<staged examples>'),
              );
            }

            outcome.stage = 'reference render';
            outcome.referenceDriver = referenceOnly ? 'stock-command' : 'ordinary-engine';
            const baseline = referenceOnly
              ? {
                  start: 0,
                  audio: await renderStockCommand(
                    data,
                    projectDirectory,
                    deterministic,
                    csdPath,
                    audioPath,
                  ),
                }
              : await renderOrdinary(service, data, projectDirectory, audioPath, {
                  ...reference,
                  csdText: deterministic,
                });
            outcome.reference = baseline.audio;
            outcome.stage = 'reference verified';
            if (!referenceOnly) {
              outcome.stage = 'shared render';
              const prepareStock: PrepareStockScore = async (source, options) => {
                await prepareScripts(source);
                return generateRealtimePlaybackCsd(source, {
                  ...options,
                  session: javascript,
                  runtimeClient: runtime,
                });
              };
              const shared = await renderShared(
                service,
                data,
                project,
                masterPath,
                explicitlySeeded,
                prepareStock,
                diagnosticBase
                  ? (csd) =>
                      writeFile(
                        `${diagnosticBase}.shared.csd`,
                        csd.replaceAll(scratch, '<staged examples>'),
                      )
                  : undefined,
              );
              outcome.shared = shared.audio;
              outcome.playFrame = shared.playFrame;
              outcome.stage = 'audio comparison';
              expect({ ...shared.audio, peak: undefined }).toEqual({
                ...outcome.reference,
                peak: undefined,
              });
              await compareAudio(
                audioPath,
                masterPath,
                baseline.start,
                shared.start,
                shared.audio.channels,
              );
              if (outcome.reference.peak === 0) {
                throw new Error(
                  'The ordinary Score is silent. The example has no documented expectation of silence.',
                );
              }
              if (explicitlySeeded || usesExternalPython) {
                outcome.stage = 'authored time seed smoke';
                vi.stubEnv('PYTHONPATH', pythonPath);
                const unseededProgram = usesExternalPython
                  ? await generateRealtimePlaybackCsd(data, {
                      session: javascript,
                      runtimeClient: runtime,
                      layoutManifest: layout.manifest,
                    })
                  : reference;
                const unseededReference = await renderOrdinary(
                  service,
                  data,
                  projectDirectory,
                  audioPath,
                  unseededProgram,
                );
                const unseededShared = await renderShared(
                  service,
                  data,
                  project,
                  masterPath,
                  false,
                  prepareStock,
                );
                outcome.authoredSeedSmoke = {
                  reference: unseededReference.audio,
                  shared: unseededShared.audio,
                };
                expect({ ...unseededShared.audio, peak: undefined }).toEqual({
                  ...unseededReference.audio,
                  peak: undefined,
                });
                expect(unseededShared.audio.peak).toBeGreaterThan(0);
                expect(unseededReference.audio.peak).toBeGreaterThan(0);
              }
              outcome.stage = 'passed';
            }
          } catch (error) {
            outcome.error = diagnostic(error).replaceAll(scratch, '<staged examples>');
          } finally {
            vi.stubEnv('PYTHONPATH', pythonPath);
            javascript.dispose();
            await rm(audioPath, { force: true });
            await rm(masterPath, { force: true });
          }
          if (evidencePath) {
            await writeFile(evidencePath, `${JSON.stringify(outcomes, null, 2)}\n`);
          }
        }
      }
    } finally {
      setExternalCommandExecutor(null);
      clearSettingsCache();
      vi.unstubAllEnvs();
      await java.dispose();
      await rm(scratch, { recursive: true, force: true });
    }
    if (diagnosticFile)
      expect(outcomes.length, `Diagnostic example ${diagnosticFile}`).toBeGreaterThan(0);
    expect(
      outcomes
        .map(({ inventory, file, stage, error }) => error && { inventory, file, stage, error })
        .filter(Boolean),
    ).toEqual([]);
  },
  3 * 60 * 60_000,
);
