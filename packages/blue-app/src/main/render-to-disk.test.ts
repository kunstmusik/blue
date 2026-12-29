import fs from 'node:fs';
import * as os from 'node:os';
import * as path from 'node:path';

import { afterEach, describe, expect, it, vi } from 'vite-plus/test';

import {
  AudioClip,
  BlueData,
  ScoreTrack,
  TrackLayerGroup,
  type JavaRuntimeClientContract,
  type JavaScriptSession,
} from '@blue/data';

import { buildWavBytes } from '@blue/data/test-support/audio-fixtures';
import { cleanupTempCsdSnapshots, writeTempCsdSnapshot } from './render-command';
import { joinPosixAudioPath } from './audio-path';
import type { DiskRenderSettingsSnapshot } from '../shared/program-settings';
import type { RenderOperationStatus } from '../shared/render-freeze-contract';
import {
  executeRenderToDisk,
  estimateTotalScoreDuration,
  generateDiskCsd,
  parseCsoundProgressLine,
  resolveOutputFilePath,
  resolveRenderWorkingDirectory,
} from './render-to-disk';

function diskRenderSettings(): DiskRenderSettingsSnapshot {
  return {
    csoundExecutable: 'csound',
    defaultSr: '44100',
    defaultKsmps: '1',
    defaultNchnls: '2',
    useZeroDbfs: true,
    zeroDbfs: '1',
    fileFormatEnabled: true,
    fileFormat: 'WAV',
    sampleFormatEnabled: true,
    sampleFormat: 'SHORT',
    savePeakInformation: true,
    ditherOutput: false,
    rewriteHeader: true,
    noteAmpsEnabled: true,
    outOfRangeEnabled: true,
    warningsEnabled: true,
    benchmarkEnabled: true,
    displaysDisabled: true,
    advancedSettings: '',
    renderMethod: '',
    externalPlayCommandEnabled: false,
    externalPlayCommand: 'command $outfile',
    externalOpenCommand: 'command $outfile',
  };
}

describe('executeRenderToDisk', () => {
  const temporaryDirectories: string[] = [];

  afterEach(() => {
    vi.restoreAllMocks();
    for (const directory of temporaryDirectories.splice(0)) {
      fs.rmSync(directory, { recursive: true, force: true });
    }
  });

  it('allows unsaved projects to render from the application temp directory', () => {
    expect(resolveRenderWorkingDirectory(null, '/application/temp')).toBe('/application/temp');
    expect(resolveRenderWorkingDirectory('/projects/example.blue', '/application/temp')).toBe(
      path.dirname('/projects/example.blue'),
    );
  });

  it('uses the active shared JavaScript session for synchronous disk CSD generation', async () => {
    const session = {} as JavaScriptSession;
    const toDiskCSD = vi.fn(() => 'javascript-csd');
    const toDiskCSDAsync = vi.fn(async () => 'async-csd');

    await expect(generateDiskCsd({ toDiskCSD, toDiskCSDAsync }, session, null)).resolves.toBe(
      'javascript-csd',
    );
    expect(toDiskCSD).toHaveBeenCalledWith(session, undefined);
    expect(toDiskCSDAsync).not.toHaveBeenCalled();
  });

  it('uses the active shared Java runtime for Python and Clojure disk CSD generation', async () => {
    const session = {} as JavaScriptSession;
    const runtimeClient = {} as JavaRuntimeClientContract;
    const toDiskCSD = vi.fn(() => 'sync-csd');
    const toDiskCSDAsync = vi.fn(async () => 'java-runtime-csd');

    await expect(
      generateDiskCsd({ toDiskCSD, toDiskCSDAsync }, session, runtimeClient),
    ).resolves.toBe('java-runtime-csd');
    expect(toDiskCSDAsync).toHaveBeenCalledWith(session, runtimeClient, undefined);
    expect(toDiskCSD).not.toHaveBeenCalled();
  });

  it('uses a complete-override output relative to the project, without a dialog output path', async () => {
    const projectDirectory = fs.mkdtempSync(path.join(os.tmpdir(), 'blue-render-'));
    temporaryDirectories.push(projectDirectory);
    const data = new BlueData();
    data.getProjectProperties().diskCompleteOverride = true;
    data.getProjectProperties().diskAdvancedSettings = '-o "final mix.wav" -d';
    const statuses: RenderOperationStatus[] = [];
    const expectedOutput = path.join(projectDirectory, 'final mix.wav');

    const result = await executeRenderToDisk(
      {
        data,
        projectDirectory,
        diskRender: diskRenderSettings(),
        general: { messageColorsEnabled: true },
        outputFile: null,
      },
      'render',
      'disk-test',
      (status) => statuses.push(status),
      {
        runCsound: async () => {
          fs.writeFileSync(expectedOutput, 'audio');
          return { exitCode: 0, stderr: '' };
        },
      },
    );

    expect(result).toMatchObject({ ok: true, outputPath: expectedOutput });
    expect(statuses.at(-1)).toMatchObject({ phase: 'completed', outputPath: expectedOutput });
  });

  it('retains an existing output when a synced source fails after Csound opens staged output', async () => {
    const projectDirectory = fs.mkdtempSync(path.join(os.tmpdir(), 'blue-bounded-render-'));
    temporaryDirectories.push(projectDirectory);
    const data = new BlueData();
    data.getMixer().setEnabled(false);
    const group = new TrackLayerGroup();
    const track = group.newLayerAt(0);
    data.getScore().push(group);
    const source = path.join(projectDirectory, 'source.wav');
    fs.writeFileSync(source, buildWavBytes(1, 44100, 16, 44100));
    const clip = new AudioClip();
    clip.setAudioFile(source);
    clip.setAudioDuration(1);
    clip.editTiming(data.getScore().getTimeContext(), {
      kind: 'fitBeats',
      beats: 2,
      startSeconds: 0,
      endSeconds: 1,
    });
    track.push(clip);
    const destination = path.join(projectDirectory, 'result.wav');
    fs.writeFileSync(destination, 'old output');
    const runCsound = vi.fn(async (args: string[]) => {
      const output = args[args.indexOf('-o') + 1]!;
      expect(output).not.toBe(destination);
      fs.writeFileSync(output, 'partial');
      return { exitCode: 1, stderr: 'AudioClip source layout changed' };
    });
    const result = await executeRenderToDisk(
      {
        data,
        projectDirectory,
        diskRender: diskRenderSettings(),
        general: { messageColorsEnabled: true },
        outputFile: destination,
      },
      'render',
      'disk-bounded-rollback',
      () => {},
      { runCsound },
    );
    expect(runCsound).toHaveBeenCalledOnce();
    expect(result).toMatchObject({
      ok: false,
      error: expect.stringContaining('AudioClip source layout changed'),
    });
    expect(fs.readFileSync(destination, 'utf8')).toBe('old output');
    expect(fs.readdirSync(projectDirectory)).not.toContainEqual(
      expect.stringMatching(/^\.blue-render-/),
    );
  });

  it.runIf(process.platform !== 'win32').each(['source alias', 'output alias', 'separate output'])(
    'uses native parent traversal for %s',
    async (placement) => {
      const projectDirectory = fs.mkdtempSync(path.join(os.tmpdir(), 'blue-render-link-'));
      temporaryDirectories.push(projectDirectory);
      const media = path.join(projectDirectory, 'media');
      const nested = path.join(media, 'nested');
      fs.mkdirSync(nested, { recursive: true });
      const link = path.join(projectDirectory, 'link');
      fs.symlinkSync(nested, link, 'dir');
      const recording = path.join(media, 'take.wav');
      const samples = buildWavBytes(1, 44100, 16, 44100);
      fs.writeFileSync(recording, samples);
      const source =
        placement === 'source alias' ? joinPosixAudioPath(link, '../take.wav') : recording;
      const data = new BlueData();
      data.getMixer().setEnabled(false);
      const group = new TrackLayerGroup();
      const track = group.newLayerAt(0);
      data.getScore().push(group);
      const clip = new AudioClip();
      clip.setAudioFile(source);
      clip.setAudioDuration(1);
      clip.editTiming(data.getScore().getTimeContext(), {
        kind: 'fitBeats',
        beats: 2,
        startSeconds: 0,
        endSeconds: 1,
      });
      track.push(clip);
      const filename = placement === 'separate output' ? 'render.wav' : 'take.wav';
      const outputFile =
        placement === 'source alias' ? recording : joinPosixAudioPath('link', '../' + filename);
      const runCsound = vi.fn(async (args: string[]) => {
        const staged = args[args.indexOf('-o') + 1]!;
        expect(path.dirname(path.dirname(staged))).toBe(fs.realpathSync.native(media));
        fs.writeFileSync(staged, 'rendered audio');
        return { exitCode: 0, stderr: '' };
      });
      const result = await executeRenderToDisk(
        {
          data,
          projectDirectory,
          diskRender: diskRenderSettings(),
          general: { messageColorsEnabled: true },
          outputFile,
        },
        'render',
        'disk-linked-source',
        () => {},
        { runCsound },
      );

      if (placement === 'separate output') {
        expect(runCsound).toHaveBeenCalledOnce();
        expect(result.ok).toBe(true);
        expect(fs.readFileSync(path.join(media, filename), 'utf8')).toBe('rendered audio');
      } else {
        expect(runCsound).not.toHaveBeenCalled();
        expect(result).toMatchObject({
          ok: false,
          error: expect.stringContaining('original AudioClip recording'),
        });
      }
      expect(fs.readFileSync(recording)).toEqual(Buffer.from(samples));
    },
  );

  it('blocks render before Csound execution when layout preflight fails (T056, T058, T061)', async () => {
    const projectDirectory = fs.mkdtempSync(path.join(os.tmpdir(), 'blue-render-'));
    temporaryDirectories.push(projectDirectory);
    const data = new BlueData();
    data.getMixer().setPanningEnabled(true);

    const group = new TrackLayerGroup();
    const track = new ScoreTrack();
    const clip = new AudioClip();
    clip.setAudioFile('/missing/file/audio.wav');
    track.push(clip);
    group.push(track);
    data.getScore().push(group);

    const beforeXml = data.saveToString();
    const statuses: RenderOperationStatus[] = [];
    const runCsound = vi.fn();

    const result = await executeRenderToDisk(
      {
        data,
        projectDirectory,
        diskRender: diskRenderSettings(),
        general: { messageColorsEnabled: true },
        outputFile: path.join(projectDirectory, 'output.wav'),
      },
      'render',
      'disk-preflight-fail',
      (status) => statuses.push(status),
      { runCsound },
    );

    expect(result.ok).toBe(false);
    expect(runCsound).not.toHaveBeenCalled();
    expect(data.saveToString()).toBe(beforeXml);
    const failedStatus = statuses.find((s) => s.phase === 'failed');
    expect(failedStatus).toBeDefined();
    expect(failedStatus?.layoutDiagnostic?.code).toBe('MISSING_AUDIO_LAYOUT');
  });

  it.each(['cancel', 'engine cancellation', 'failure', 'missing', 'empty'])(
    'protects normal disk output on %s and publishes a successful retry',
    async (outcome) => {
      const projectDirectory = fs.mkdtempSync(path.join(os.tmpdir(), 'blue-render-'));
      temporaryDirectories.push(projectDirectory);
      const outputFile = path.join(projectDirectory, 'my mix.wav');
      fs.writeFileSync(outputFile, 'previous', { mode: 0o600 });
      const statuses: RenderOperationStatus[] = [];
      const beginPublication = vi.fn();
      let cancelled = false;
      const context = {
        data: new BlueData(),
        projectDirectory,
        diskRender: diskRenderSettings(),
        general: { messageColorsEnabled: true },
        outputFile,
        isCancelled: () => cancelled,
        beginPublication,
      };
      const audio = Buffer.from(buildWavBytes(2, 44100, 16, 441));
      const render = (retry: boolean) =>
        executeRenderToDisk(
          context,
          'render',
          retry ? 'retry' : 'attempt',
          (status) => {
            statuses.push(status);
            if (!retry && outcome === 'cancel' && status.progress === 42) cancelled = true;
          },
          {
            runCsound: async (args, _cwd, progress) => {
              const staged = args[args.lastIndexOf('-o') + 1]!;
              expect(path.dirname(path.dirname(staged))).toBe(
                fs.realpathSync.native(projectDirectory),
              );
              expect(path.basename(staged)).toBe(path.basename(outputFile));
              expect(args).toContain('--format=wav:short');
              if (retry || outcome !== 'missing')
                fs.writeFileSync(staged, retry ? audio : outcome === 'empty' ? '' : 'partial');
              progress?.(42);
              expect(fs.readFileSync(outputFile, 'utf8')).toBe('previous');
              return {
                exitCode: !retry && outcome === 'failure' ? 1 : 0,
                cancelled: !retry && outcome === 'engine cancellation',
                stderr: '',
              };
            },
          },
        );
      const wasCancelled = outcome === 'cancel' || outcome === 'engine cancellation';
      expect(await render(false)).toMatchObject({
        ok: false,
        cancelled: wasCancelled,
        outputPath: null,
      });
      expect(statuses.at(-1)?.phase).toBe(wasCancelled ? 'cancelled' : 'failed');
      expect(beginPublication).not.toHaveBeenCalled();
      expect(fs.readFileSync(outputFile, 'utf8')).toBe('previous');
      expect(fs.readdirSync(projectDirectory)).toEqual([path.basename(outputFile)]);
      cancelled = false;
      expect(await render(true)).toMatchObject({ ok: true, outputPath: outputFile });
      expect(beginPublication).toHaveBeenCalledOnce();
      expect(statuses.at(-1)).toMatchObject({ phase: 'completed', outputPath: outputFile });
      expect(fs.readFileSync(outputFile)).toEqual(audio);
      if (process.platform !== 'win32') expect(fs.statSync(outputFile).mode & 0o777).toBe(0o600);
      expect(fs.readdirSync(projectDirectory)).toEqual([path.basename(outputFile)]);
    },
  );

  it.each(['created', 'replaced', 'modified', 'removed'])(
    'refuses to publish over a destination %s during rendering',
    async (change) => {
      const projectDirectory = fs.mkdtempSync(path.join(os.tmpdir(), 'blue-render-'));
      temporaryDirectories.push(projectDirectory);
      const outputFile = path.join(projectDirectory, 'mix.wav');
      if (change !== 'created') fs.writeFileSync(outputFile, 'previous');
      const result = await executeRenderToDisk(
        {
          data: new BlueData(),
          projectDirectory,
          diskRender: diskRenderSettings(),
          general: { messageColorsEnabled: true },
          outputFile,
        },
        'render',
        'conflict',
        () => {},
        {
          runCsound: async (args) => {
            fs.writeFileSync(args[args.lastIndexOf('-o') + 1]!, 'new audio');
            if (change === 'removed' || change === 'replaced') fs.unlinkSync(outputFile);
            if (change !== 'removed') fs.writeFileSync(outputFile, 'another writer');
            return { exitCode: 0, stderr: '' };
          },
        },
      );
      expect(result).toMatchObject({
        ok: false,
        error: expect.stringMatching(/destination changed/),
      });
      if (change !== 'removed') expect(fs.readFileSync(outputFile, 'utf8')).toBe('another writer');
      expect(fs.readdirSync(projectDirectory)).toEqual(change === 'removed' ? [] : ['mix.wav']);
    },
  );

  it.runIf(process.platform !== 'win32').each(['destination', 'stage', 'parent'])(
    'does not publish through a substituted %s link',
    async (substitution) => {
      const projectDirectory = fs.mkdtempSync(path.join(os.tmpdir(), 'blue-render-'));
      temporaryDirectories.push(projectDirectory);
      const folder = path.join(projectDirectory, 'output');
      const alias = path.join(projectDirectory, 'alias');
      fs.mkdirSync(folder);
      fs.symlinkSync(folder, alias, 'dir');
      const original = path.join(projectDirectory, 'mix.wav');
      fs.writeFileSync(original, 'previous');
      const outputFile = path.join(alias, 'mix.wav');
      if (substitution === 'destination') fs.symlinkSync(original, outputFile);
      const runCsound = vi.fn(async (args: string[]) => {
        const stage = args[args.lastIndexOf('-o') + 1]!;
        if (substitution === 'stage') fs.symlinkSync(original, stage);
        else {
          fs.writeFileSync(stage, 'rendered');
          fs.unlinkSync(alias);
          fs.symlinkSync(projectDirectory, alias, 'dir');
        }
        return { exitCode: 0, stderr: '' };
      });
      const result = await executeRenderToDisk(
        {
          data: new BlueData(),
          projectDirectory,
          diskRender: diskRenderSettings(),
          general: { messageColorsEnabled: true },
          outputFile,
        },
        'render',
        'substitution',
        () => {},
        { runCsound },
      );
      expect(result.ok).toBe(false);
      expect(runCsound).toHaveBeenCalledTimes(substitution === 'destination' ? 0 : 1);
      expect(fs.readFileSync(original, 'utf8')).toBe('previous');
      expect(fs.readdirSync(folder)).toEqual(substitution === 'destination' ? ['mix.wav'] : []);
    },
  );

  it('does not strip a trailing directory separator and overwrite the resulting name', async () => {
    const projectDirectory = fs.mkdtempSync(path.join(os.tmpdir(), 'blue-render-'));
    temporaryDirectories.push(projectDirectory);
    const outputFile = path.join(projectDirectory, 'mix.wav');
    fs.writeFileSync(outputFile, 'previous');
    const runCsound = vi.fn();
    const result = await executeRenderToDisk(
      {
        data: new BlueData(),
        projectDirectory,
        diskRender: diskRenderSettings(),
        general: { messageColorsEnabled: true },
        outputFile: outputFile + path.sep,
      },
      'render',
      'directory',
      () => {},
      { runCsound },
    );
    expect(result.ok).toBe(false);
    expect(runCsound).not.toHaveBeenCalled();
    expect(fs.readFileSync(outputFile, 'utf8')).toBe('previous');
  });

  it.each(['stage', 'destination', 'after rename', 'no hard links'])(
    'protects other writers at publication (%s)',
    async (race) => {
      const projectDirectory = fs.mkdtempSync(path.join(os.tmpdir(), 'blue-render-'));
      temporaryDirectories.push(projectDirectory);
      const outputFile = path.join(projectDirectory, 'mix.wav');
      if (race !== 'no hard links') fs.writeFileSync(outputFile, 'previous');
      let staged = '';
      const result = await executeRenderToDisk(
        {
          data: new BlueData(),
          projectDirectory,
          diskRender: diskRenderSettings(),
          general: { messageColorsEnabled: true },
          outputFile,
        },
        'render',
        'race',
        () => {},
        {
          runCsound: async (args) => {
            staged = args[args.lastIndexOf('-o') + 1]!;
            fs.writeFileSync(staged, 'rendered');
            if (race === 'after rename') {
              const rename = fs.renameSync;
              vi.spyOn(fs, 'renameSync').mockImplementationOnce((src, dest) => {
                rename(src, dest);
                fs.writeFileSync(src, 'other writer');
              });
            } else if (race === 'no hard links') {
              vi.spyOn(fs, 'linkSync').mockImplementationOnce(() => {
                throw Object.assign(new Error('unsupported'), { code: 'ENOTSUP' });
              });
            } else {
              vi.spyOn(fs.promises, 'access').mockImplementationOnce(async () => {
                const target = race === 'stage' ? staged : outputFile;
                fs.unlinkSync(target);
                fs.writeFileSync(target, 'other writer');
              });
            }
            return { exitCode: 0, stderr: '' };
          },
        },
      );
      expect(result.ok).toBe(race === 'after rename');
      if (race === 'no hard links') {
        expect(result.error).toMatch(/filesystem supporting hard links/);
        expect(fs.readdirSync(projectDirectory)).toEqual([]);
      } else {
        expect(fs.readFileSync(outputFile, 'utf8')).toBe(
          race === 'destination' ? 'other writer' : race === 'stage' ? 'previous' : 'rendered',
        );
        if (race !== 'destination') expect(fs.readFileSync(staged, 'utf8')).toBe('other writer');
        else expect(fs.readdirSync(projectDirectory)).toEqual(['mix.wav']);
      }
    },
  );

  it('keeps replacement CSDs through render cancellation and shutdown cleanup', async () => {
    const projectDirectory = fs.mkdtempSync(path.join(os.tmpdir(), 'blue-render-'));
    temporaryDirectories.push(projectDirectory);
    const other = await writeTempCsdSnapshot('other engine', projectDirectory);
    expect(other).not.toBeNull();
    let snapshot = '';
    const result = await executeRenderToDisk(
      {
        data: new BlueData(),
        projectDirectory,
        diskRender: diskRenderSettings(),
        general: { messageColorsEnabled: true },
        outputFile: path.join(projectDirectory, 'mix.wav'),
      },
      'render',
      'replaced-csd',
      () => {},
      {
        runCsound: async (args) => {
          snapshot = args.at(-1)!;
          const replacement = path.join(projectDirectory, 'replacement.csd');
          fs.writeFileSync(replacement, 'new occupant');
          fs.renameSync(replacement, snapshot);
          fs.writeFileSync(other!, 'changed in place');
          return { exitCode: -1, cancelled: true, stderr: '' };
        },
      },
    );
    expect(result.cancelled).toBe(true);
    expect(fs.readFileSync(snapshot, 'utf8')).toBe('new occupant');
    await cleanupTempCsdSnapshots();
    expect(fs.readFileSync(snapshot, 'utf8')).toBe('new occupant');
    expect(fs.readFileSync(other!, 'utf8')).toBe('changed in place');
  });

  it('retains another engine snapshot until shutdown cleanup', async () => {
    const projectDirectory = fs.mkdtempSync(path.join(os.tmpdir(), 'blue-render-'));
    temporaryDirectories.push(projectDirectory);
    const other = await writeTempCsdSnapshot('other engine', projectDirectory);
    expect(other).not.toBeNull();
    try {
      const result = await executeRenderToDisk(
        {
          data: new BlueData(),
          projectDirectory,
          diskRender: diskRenderSettings(),
          general: { messageColorsEnabled: true },
          outputFile: path.join(projectDirectory, 'mix.wav'),
        },
        'render',
        'isolation',
        () => {},
        {
          runCsound: async () => ({ exitCode: 1, stderr: 'failed' }),
        },
      );
      expect(result.ok).toBe(false);
      expect(fs.readdirSync(projectDirectory)).toEqual([path.basename(other!)]);
      expect(fs.readFileSync(other!, 'utf8')).toBe('other engine');
    } finally {
      await cleanupTempCsdSnapshots();
    }
    expect(fs.readdirSync(projectDirectory)).toEqual([]);
  });

  it('reports a failed status when Csound exits successfully without producing the planned output', async () => {
    const projectDirectory = fs.mkdtempSync(path.join(os.tmpdir(), 'blue-render-'));
    temporaryDirectories.push(projectDirectory);
    const data = new BlueData();
    const output = path.join(projectDirectory, 'missing.wav');
    const statuses: RenderOperationStatus[] = [];

    const result = await executeRenderToDisk(
      {
        data,
        projectDirectory,
        diskRender: diskRenderSettings(),
        general: { messageColorsEnabled: true },
        outputFile: output,
      },
      'render',
      'disk-missing-output',
      (status) => statuses.push(status),
      { runCsound: async () => ({ exitCode: 0, stderr: '' }) },
    );

    expect(result.ok).toBe(false);
    expect(result.error).toMatch(/output file not found/i);
    expect(statuses.at(-1)).toMatchObject({ phase: 'failed' });
  });

  it('reports a non-zero Csound exit without mutating the project and cleans the temporary CSD', async () => {
    const projectDirectory = fs.mkdtempSync(path.join(os.tmpdir(), 'blue-render-'));
    temporaryDirectories.push(projectDirectory);
    const data = new BlueData();
    const before = data.saveToString();
    const output = path.join(projectDirectory, 'failed.wav');
    const statuses: RenderOperationStatus[] = [];

    const result = await executeRenderToDisk(
      {
        data,
        projectDirectory,
        diskRender: diskRenderSettings(),
        general: { messageColorsEnabled: true },
        outputFile: output,
      },
      'render',
      'disk-nonzero',
      (status) => statuses.push(status),
      { runCsound: async () => ({ exitCode: 1, stderr: 'render failed' }) },
    );

    expect(result.ok).toBe(false);
    expect(result.error).toMatch(/exited with code 1.*render failed/i);
    expect(data.saveToString()).toBe(before);
    expect(statuses.at(-1)).toMatchObject({ phase: 'failed' });
    expect(fs.readdirSync(projectDirectory).filter((name) => name.startsWith('tempCsd'))).toEqual(
      [],
    );
  });

  it('reports spawn failures without mutating the project', async () => {
    const projectDirectory = fs.mkdtempSync(path.join(os.tmpdir(), 'blue-render-'));
    temporaryDirectories.push(projectDirectory);
    const data = new BlueData();
    const before = data.saveToString();

    const result = await executeRenderToDisk(
      {
        data,
        projectDirectory,
        diskRender: diskRenderSettings(),
        general: { messageColorsEnabled: true },
        outputFile: path.join(projectDirectory, 'never-created.wav'),
      },
      'render',
      'disk-spawn-failure',
      vi.fn(),
      {
        runCsound: async () => {
          throw new Error('ENOENT');
        },
      },
    );

    expect(result.ok).toBe(false);
    expect(result.error).toMatch(/could not start Csound.*ENOENT/i);
    expect(data.saveToString()).toBe(before);
  });

  it('reports cancellation after process termination without mutating the project', async () => {
    const projectDirectory = fs.mkdtempSync(path.join(os.tmpdir(), 'blue-render-'));
    temporaryDirectories.push(projectDirectory);
    const data = new BlueData();
    const before = data.saveToString();
    let cancelled = false;

    const result = await executeRenderToDisk(
      {
        data,
        projectDirectory,
        diskRender: diskRenderSettings(),
        general: { messageColorsEnabled: true },
        outputFile: path.join(projectDirectory, 'cancelled.wav'),
        isCancelled: () => cancelled,
      },
      'render',
      'disk-cancelled',
      vi.fn(),
      {
        runCsound: async () => {
          cancelled = true;
          return { exitCode: -1, stderr: 'Operation cancelled.' };
        },
      },
    );

    expect(result).toMatchObject({ ok: false, cancelled: true, error: null });
    expect(data.saveToString()).toBe(before);
    expect(fs.readdirSync(projectDirectory).filter((name) => name.startsWith('tempCsd'))).toEqual(
      [],
    );
  });

  it('forwards determinate Csound progress while rendering', async () => {
    const projectDirectory = fs.mkdtempSync(path.join(os.tmpdir(), 'blue-render-'));
    temporaryDirectories.push(projectDirectory);
    const data = new BlueData();
    const output = path.join(projectDirectory, 'progress.wav');
    const statuses: RenderOperationStatus[] = [];

    const result = await executeRenderToDisk(
      {
        data,
        projectDirectory,
        diskRender: diskRenderSettings(),
        general: { messageColorsEnabled: true },
        outputFile: output,
      },
      'render',
      'disk-progress',
      (status) => statuses.push(status),
      {
        runCsound: async (args, _cwd, onProgress) => {
          onProgress?.(42);
          fs.writeFileSync(args[args.lastIndexOf('-o') + 1]!, 'audio');
          return { exitCode: 0, stderr: '' };
        },
      },
    );

    expect(result.ok).toBe(true);
    expect(statuses).toContainEqual(expect.objectContaining({ phase: 'rendering', progress: 42 }));
  });
});

describe('resolveOutputFilePath', () => {
  it.each(['mix.wav/', 'mix.wav\\'])('preserves Windows directory suffix on %s', (name) => {
    const data = new BlueData();
    data.getProjectProperties().askOnRender = false;
    data.getProjectProperties().fileName = name;
    expect(resolveOutputFilePath(data, 'C:\\music', 'win32')).toBe('C:\\music\\mix.wav\\');
  });
  it('preserves absolute project output paths and resolves relative paths from the project directory', () => {
    const data = new BlueData();
    const props = data.getProjectProperties();
    props.askOnRender = false;
    props.fileName = 'renders/final mix.wav';

    expect(resolveOutputFilePath(data, '/projects/example')).toBe(
      path.resolve('/projects/example', 'renders/final mix.wav'),
    );

    props.fileName = '/exports/exact.wav';
    const absoluteExpected = path.isAbsolute('/exports/exact.wav')
      ? '/exports/exact.wav'
      : path.resolve('/projects/example', '/exports/exact.wav');
    expect(resolveOutputFilePath(data, '/projects/example')).toBe(absoluteExpected);
  });

  it('requests a destination when askOnRender is enabled or the saved filename is empty', () => {
    const data = new BlueData();
    const props = data.getProjectProperties();
    props.fileName = 'saved.wav';
    props.askOnRender = true;
    expect(resolveOutputFilePath(data, '/projects/example')).toBeNull();

    props.askOnRender = false;
    props.fileName = '   ';
    expect(resolveOutputFilePath(data, '/projects/example')).toBeNull();
  });
});

describe('estimateTotalScoreDuration', () => {
  it('returns the maximum p2+p3 from i-statements in the CSD score', () => {
    const csd = [
      '<CsoundSynthesizer>',
      '<CsScore>',
      'f1 0 8192 10 1',
      'i1\t0.000\t10.000\t0.5',
      'i1\t10.000\t5.000\t0.3',
      'i2\t15.000\t30.000\t0.7',
      'e',
      '</CsScore>',
      '</CsoundSynthesizer>',
    ].join('\n');

    expect(estimateTotalScoreDuration(csd)).toBe(45);
  });

  it('returns 0 for an empty or missing score section', () => {
    expect(estimateTotalScoreDuration('<CsoundSynthesizer></CsoundSynthesizer>')).toBe(0);
    expect(estimateTotalScoreDuration('')).toBe(0);
  });
});

describe('parseCsoundProgressLine', () => {
  it('computes progress from a B-line using known total duration', () => {
    const line = 'B  0.000 ..  5.000 T  5.000 TT  5.000 M:  0.50000  0.00000';
    expect(parseCsoundProgressLine(line, 20)).toBe(25);
  });

  it('computes 100% when cumulative time equals total duration', () => {
    const line = 'B  0.000 ..600.000 T600.000 TT600.000 M:  0.50000  0.00000';
    expect(parseCsoundProgressLine(line, 600)).toBe(100);
  });

  it('returns 100 for a B-line without a known total duration', () => {
    const line = 'B  0.000 ..  5.000 T  5.000 TT  5.000 M:  0.50000  0.00000';
    expect(parseCsoundProgressLine(line, 0)).toBe(100);
  });

  it('returns null for non-B lines', () => {
    expect(parseCsoundProgressLine('SECTION 1:', 100)).toBeNull();
    expect(parseCsoundProgressLine('new alloc for instr 1:', 100)).toBeNull();
    expect(parseCsoundProgressLine('', 100)).toBeNull();
  });
});
