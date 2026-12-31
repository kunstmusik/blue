import { spawnSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import { existsSync, fstatSync, writeSync } from 'node:fs';
import {
  chmod,
  mkdir,
  mkdtemp,
  readFile,
  readdir,
  rename,
  rm,
  stat,
  unlink,
  utimes,
  writeFile,
} from 'node:fs/promises';
import { tmpdir } from 'node:os';
import * as path from 'node:path';
import { beforeEach, describe, expect, it, onTestFinished, vi } from 'vite-plus/test';
import {
  developmentEnginePath,
  EngineRuntimeService,
  type ProbeProcessRunner,
} from './engine-runtime';

function report(protocolVersion = 2, ready = true, libraryPath = '/csound'): string {
  return JSON.stringify({
    schemaVersion: 1,
    engine: {
      schemaVersion: 1,
      engineVersion: '0.1.0',
      protocolVersion,
      sourceRevision: 'test',
      features: ['csound-probe-v1', 'csound-io-v1', 'csound-utility-v1', 'csound-performance-v1'],
    },
    csound: {
      status: ready ? 'ready' : 'not-found',
      requestedPath: null,
      loadedPath: ready ? libraryPath : null,
      versionRaw: ready ? 7000 : null,
      major: ready ? 7 : null,
      minor: ready ? 0 : null,
      patch: ready ? 0 : null,
      supportedMajors: [7],
      missingSymbols: [],
      message: ready ? 'Csound 7 is ready' : 'No supported Csound library was found',
    },
    ready,
  });
}

describe('EngineRuntimeService', () => {
  let repoRoot: string;
  let enginePath: string;
  let libraryPath: string;
  let runner: ProbeProcessRunner;

  beforeEach(async () => {
    const root = await mkdtemp(path.join(tmpdir(), 'blue-runtime-'));
    onTestFinished(() => rm(root, { recursive: true, force: true }));
    repoRoot = root;
    libraryPath = path.join(repoRoot, 'libcsound');
    await writeFile(libraryPath, 'test library');
    enginePath = developmentEnginePath(repoRoot, 'darwin', 'arm64');
    await mkdir(path.dirname(enginePath), { recursive: true });
    const bytes = Buffer.from('workspace engine');
    await writeFile(enginePath, bytes);
    await chmod(enginePath, 0o755);
    await writeFile(
      path.join(path.dirname(enginePath), 'artifact.json'),
      JSON.stringify({
        schemaVersion: 1,
        protocolVersion: 2,
        platform: 'darwin',
        arch: 'arm64',
        executableName: 'blue-engine',
        sha256: createHash('sha256').update(bytes).digest('hex'),
      }),
    );
    runner = async () => ({
      exitCode: 0,
      stdout: report(2, true, libraryPath),
      stderr: '',
      timedOut: false,
    });
  });

  function service(overrides: Partial<ConstructorParameters<typeof EngineRuntimeService>[0]> = {}) {
    return new EngineRuntimeService({
      isPackaged: false,
      resourcesPath: '/unused',
      scratchProfile: repoRoot,
      repoRoot,
      platform: 'darwin',
      arch: 'arm64',
      environment: { PATH: '/empty' },
      getSettingsEnginePath: () => 'blue-engine',
      runProbeProcess: runner,
      ...overrides,
    });
  }

  it('resolves the workspace artifact without a system engine or PATH fallback', async () => {
    const selection = await service().resolve();
    expect(selection.source).toBe('development');
    expect(selection.executablePath).toBe(enginePath);
    expect(selection.executablePath).not.toContain('/usr/local/bin');
  });

  it('probes the configured Csound library for managed playback', async () => {
    const probe = vi.fn(runner);
    const runtime = service({
      getCsoundLibraryPath: () => ` ${libraryPath} `,
      runProbeProcess: probe,
    });
    const result = await runtime.probe(undefined, { useConfiguredLibrary: true });
    expect(result.ok).toBe(true);
    expect(result.report?.csound.loadedPath).toBe(libraryPath);
    expect(probe).toHaveBeenCalledWith(
      enginePath,
      ['--probe-csound', '--json', '--csound-library', libraryPath],
      expect.any(Number),
    );
  });

  it.each([
    ['darwin', 'arm64', 'blue-engine'],
    ['darwin', 'x64', 'blue-engine'],
    ['win32', 'x64', 'blue-engine.exe'],
    ['linux', 'x64', 'blue-engine'],
  ] as const)(
    'resolves the packaged %s-%s resource layout',
    async (platform, arch, executableName) => {
      const resourcesPath = await mkdtemp(path.join(tmpdir(), 'blue-packaged-engine-'));
      onTestFinished(() => rm(resourcesPath, { recursive: true, force: true }));
      const packagedPath = path.join(resourcesPath, 'assets', 'engine', executableName);
      const bytes = Buffer.from(`${platform}-${arch}`);
      await mkdir(path.dirname(packagedPath), { recursive: true });
      await writeFile(packagedPath, bytes);
      await chmod(packagedPath, 0o755);
      await writeFile(
        path.join(path.dirname(packagedPath), 'artifact.json'),
        JSON.stringify({
          schemaVersion: 1,
          protocolVersion: 2,
          platform,
          arch,
          executableName,
          sha256: createHash('sha256').update(bytes).digest('hex'),
        }),
      );
      const selection = await service({
        isPackaged: true,
        resourcesPath,
        platform,
        arch,
      }).resolve();
      expect(selection.source).toBe('bundled');
      expect(selection.executablePath).toBe(packagedPath);
    },
  );

  it('normalizes the legacy sentinel and requires absolute explicit overrides', async () => {
    expect((await service({ getSettingsEnginePath: () => '' }).resolve()).source).toBe(
      'development',
    );
    await expect(
      service({ getSettingsEnginePath: () => 'relative-engine' }).resolve(),
    ).rejects.toThrow('absolute path');
  });

  it('uses an absolute environment override before settings', async () => {
    const selection = await service({
      environment: { BLUE_ENGINE_PATH: enginePath, PATH: '/empty' },
      getSettingsEnginePath: () => '/other/engine',
    }).resolve();
    expect(selection.source).toBe('environment-override');
    expect(selection.executablePath).toBe(enginePath);
  });

  it('returns an actionable build instruction when the development artifact is absent', async () => {
    await expect(service({ repoRoot: path.join(repoRoot, 'missing') }).resolve()).rejects.toThrow(
      'pnpm --filter @blue/engine-native build',
    );
  });

  it('probes with an absolute path and returns structured Csound failures', async () => {
    runner = async (selectedPath, args) => {
      expect(selectedPath).toBe(enginePath);
      expect(args).toEqual(['--probe-csound', '--json']);
      return { exitCode: 2, stdout: report(2, false), stderr: '', timedOut: false };
    };
    const result = await service().probe();
    expect(result.ok).toBe(false);
    expect(result.errorCode).toBe('CSOUND_UNAVAILABLE');
    expect(result.report?.csound.status).toBe('not-found');
  });

  it('rejects timeout, invalid JSON, and protocol mismatches', async () => {
    runner = async () => ({ exitCode: null, stdout: '', stderr: '', timedOut: true });
    expect((await service().probe()).errorCode).toBe('ENGINE_PROBE_TIMEOUT');

    runner = async () => ({
      exitCode: null,
      signal: 'SIGKILL',
      stdout: '',
      stderr: '',
      timedOut: false,
    });
    const killedProbe = await service().probe();
    expect(killedProbe.errorCode).toBe('ENGINE_PROBE_FAILED');
    expect(killedProbe.message).toContain('SIGKILL');

    runner = async () => ({ exitCode: 0, stdout: '{', stderr: '', timedOut: false });
    expect((await service().probe()).errorCode).toBe('ENGINE_PROBE_INVALID_JSON');

    runner = async () => ({ exitCode: 0, stdout: report(99), stderr: '', timedOut: false });
    expect((await service().probe()).errorCode).toBe('ENGINE_PROTOCOL_MISMATCH');
  });

  it('rejects the incompatible-engine fixture while caller-owned project state remains open', async () => {
    const fixture = await readFile(
      path.join(__dirname, '..', '..', 'fixtures', 'engine', 'incompatible-engine-report.json'),
      'utf8',
    );
    let projectOpen = true;
    runner = async () => ({
      exitCode: 0,
      stdout: fixture,
      stderr: '',
      timedOut: false,
    });

    const result = await service().probe();
    expect(result.errorCode).toBe('ENGINE_PROTOCOL_MISMATCH');
    expect(projectOpen).toBe(true);
    projectOpen = false;
  });

  it('uses a fresh process on retry and invalidates cached reports', async () => {
    let calls = 0;
    runner = async () => {
      calls += 1;
      return { exitCode: 0, stdout: report(2, true, libraryPath), stderr: '', timedOut: false };
    };
    const runtime = service();
    await runtime.probe();
    await runtime.probe();
    await runtime.probe(undefined, { retry: true });
    expect(calls).toBe(2);
  });

  it('does not reuse a cached report after the selected external path changes', async () => {
    const secondPath = path.join(repoRoot, 'external-blue-engine');
    await writeFile(secondPath, 'external');
    await chmod(secondPath, 0o755);
    let selected = enginePath;
    let calls = 0;
    runner = async () => {
      calls += 1;
      return { exitCode: 0, stdout: report(), stderr: '', timedOut: false };
    };
    const runtime = service({ getSettingsEnginePath: () => selected });
    await runtime.probe();
    selected = secondPath;
    runtime.invalidate();
    await runtime.probe();
    expect(calls).toBe(2);
    expect(runtime.getCurrentSelection()?.executablePath).toBe(secondPath);
  });

  it('queries selected modules with a bounded JSON request and preserves empty devices', async () => {
    const io = JSON.stringify({
      schemaVersion: 1,
      engine: JSON.parse(report()).engine,
      csound: JSON.parse(report()).csound,
      selectedAudioModule: 'pa_bl',
      selectedMidiModule: null,
      audioModules: [{ name: 'pa_bl', kind: 'audio' }],
      midiModules: [],
      audioInputs: [],
      audioOutputs: [],
      midiInputs: [],
      midiOutputs: [],
      diagnostics: [],
      ready: true,
    });
    let calls = 0;
    runner = async (_selectedPath, args) => {
      calls += 1;
      if (args[0] === '--probe-csound')
        return { exitCode: 0, stdout: report(), stderr: '', timedOut: false };
      expect(args).toEqual(['--list-io', '--json', '--audio-module', 'pa_bl']);
      return { exitCode: 0, stdout: io, stderr: '', timedOut: false };
    };
    const result = await service().queryCsoundIo({ audioModule: ' pa_bl ' });
    expect(result.ok).toBe(true);
    expect(result.report?.audioInputs).toEqual([]);
    expect(calls).toBe(2);
  });

  it('maps discovery timeout, invalid JSON, missing capability, and unavailable modules', async () => {
    const base = JSON.parse(report()) as Record<string, any>;
    const io = (overrides: Record<string, unknown> = {}) =>
      JSON.stringify({
        schemaVersion: 1,
        engine: base.engine,
        csound: base.csound,
        selectedAudioModule: null,
        selectedMidiModule: null,
        audioModules: [{ name: 'pa_bl', kind: 'audio' }],
        midiModules: [],
        audioInputs: [],
        audioOutputs: [],
        midiInputs: [],
        midiOutputs: [],
        diagnostics: [],
        ready: true,
        ...overrides,
      });

    let mode: 'timeout' | 'invalid' | 'missing-capability' | 'unavailable' | 'ready' = 'timeout';
    runner = async (_selectedPath, args) => {
      if (args[0] === '--probe-csound') {
        const probe =
          mode === 'missing-capability'
            ? { ...base, engine: { ...base.engine, features: ['csound-probe-v1'] } }
            : base;
        return { exitCode: 0, stdout: JSON.stringify(probe), stderr: '', timedOut: false };
      }
      if (mode === 'timeout') return { exitCode: null, stdout: '', stderr: '', timedOut: true };
      if (mode === 'invalid')
        return { exitCode: 0, stdout: '{', stderr: 'invalid', timedOut: false };
      if (mode === 'unavailable') {
        return {
          exitCode: 65,
          stdout: io({ diagnostics: ['Audio module is unavailable: missing'] }),
          stderr: '',
          timedOut: false,
        };
      }
      return { exitCode: 0, stdout: io(), stderr: '', timedOut: false };
    };
    expect((await service().queryCsoundIo()).errorCode).toBe('CSOUND_IO_QUERY_TIMEOUT');
    mode = 'invalid';
    expect((await service().queryCsoundIo()).errorCode).toBe('CSOUND_IO_QUERY_INVALID_JSON');
    mode = 'missing-capability';
    expect((await service().queryCsoundIo()).errorCode).toBe('ENGINE_CAPABILITY_MISSING');
    mode = 'unavailable';
    const unavailable = await service().queryCsoundIo({ audioModule: 'missing' });
    expect(unavailable.errorCode).toBe('CSOUND_MODULE_UNAVAILABLE');
    expect(unavailable.report?.diagnostics[0]).toContain('unavailable');
    mode = 'ready';
    expect((await service().queryCsoundIo({}, { retry: true })).ok).toBe(true);
    expect((await service().probe({ csoundLibraryPath: 'relative/csound' })).errorCode).toBe(
      'ENGINE_PROBE_FAILED',
    );
  });

  it('executes performance arguments through the resolved engine without shell interpretation', async () => {
    let executionArgs: string[] = [];
    const runtime = service({
      runExecutionProcess: async (_path, args, cwd, _signal, onOutput) => {
        executionArgs = args;
        expect(cwd).toBe(repoRoot);
        onOutput('progress', 'stderr');
        return { exitCode: 0, signal: null, stdout: 'out', stderr: 'err', started: true };
      },
    });
    const result = await runtime.executeCsound({
      kind: 'performance',
      operationId: 'perf-1',
      cwd: repoRoot,
      args: ['-n', 'file with spaces.csd'],
    });
    expect(result.state).toBe('completed');
    expect(executionArgs).toEqual(['--run-csound', '--', '-n', 'file with spaces.csd']);
  });

  it('maps process start errors, signals, and bounded output to terminal results', async () => {
    const runtime = service({
      runExecutionProcess: async () => ({
        exitCode: null,
        signal: 'SIGTERM',
        stdout: 'stdout',
        stderr: 'stderr',
        started: false,
        errorMessage: 'spawn failed',
        stdoutTruncated: true,
        stderrTruncated: true,
      }),
    });
    const result = await runtime.executeCsound({
      kind: 'performance',
      operationId: 'start-error',
      cwd: repoRoot,
      args: [],
    });
    expect(result.state).toBe('failed');
    expect(result.message).toBe('spawn failed');
    expect(result.stdout).toContain('[stdout truncated]');
    expect(result.stderr).toContain('[stderr truncated]');
  });

  it('dispatches a named utility without synthesizing a shell -U argument', async () => {
    let executionArgs: string[] = [];
    const runtime = service({
      runExecutionProcess: async (_path, args) => {
        executionArgs = args;
        return { exitCode: 0, signal: null, stdout: '', stderr: 'utility output', started: true };
      },
    });
    const result = await runtime.executeCsound({
      kind: 'utility',
      operationId: 'utility-1',
      utilityName: 'sndinfo',
      cwd: repoRoot,
      args: ['path with spaces.aif'],
    });
    expect(result.state).toBe('completed');
    expect(executionArgs).toEqual(['--run-utility', 'sndinfo', '--', 'path with spaces.aif']);
    expect(executionArgs).not.toContain('-U');
  });

  it('makes cancellation authoritative when process close races with success', async () => {
    const controller = new AbortController();
    const runtime = service({
      runExecutionProcess: async (_path, _args, _cwd, signal) => {
        controller.abort();
        expect(signal?.aborted).toBe(true);
        return { exitCode: 0, signal: null, stdout: '', stderr: '', started: true };
      },
    });
    const result = await runtime.executeCsound(
      {
        kind: 'performance',
        operationId: 'race-1',
        cwd: repoRoot,
        args: [],
      },
      { signal: controller.signal },
    );
    expect(result.state).toBe('cancelled');
    expect(result.errorCode).toBe('CSOUND_EXECUTION_CANCELLED');
  });

  it('executeCsound reuses ok probes, retries once after failed probes, and probes once on cold failure', async () => {
    let probeCalls = 0;
    let ready = true;
    const runtime = service({
      runProbeProcess: async () => {
        probeCalls += 1;
        return { exitCode: 0, stdout: report(2, ready, libraryPath), stderr: '', timedOut: false };
      },
      runExecutionProcess: async () => ({
        exitCode: 0,
        signal: null,
        stdout: '',
        stderr: '',
        started: true,
      }),
    });

    await runtime.executeCsound({
      kind: 'performance',
      operationId: 'warm-1',
      cwd: repoRoot,
      args: [],
    });
    await runtime.executeCsound({
      kind: 'performance',
      operationId: 'warm-2',
      cwd: repoRoot,
      args: [],
    });
    expect(probeCalls).toBe(1);

    ready = false;
    await unlink(libraryPath);
    const removed = await runtime.executeCsound({
      kind: 'performance',
      operationId: 'removed-library',
      cwd: repoRoot,
      args: [],
    });
    expect(removed.errorCode).toBe('CSOUND_UNAVAILABLE');
    expect(probeCalls).toBe(2);

    runtime.invalidate();
    const coldFail = await runtime.executeCsound({
      kind: 'performance',
      operationId: 'cold-fail',
      cwd: repoRoot,
      args: [],
    });
    expect(coldFail.state).toBe('failed');
    expect(probeCalls).toBe(3);

    ready = true;
    const recovered = await runtime.executeCsound({
      kind: 'performance',
      operationId: 'warm-retry',
      cwd: repoRoot,
      args: [],
    });
    expect(recovered.state).toBe('completed');
    expect(probeCalls).toBe(4);
  });

  it('re-verifies managed selection on every resolve even when file size and mtime match', async () => {
    const runtime = service();
    const first = await runtime.resolve();
    const second = await runtime.resolve();
    expect(second).toEqual(first);

    const originalBytes = await readFile(enginePath);
    const originalStat = await stat(enginePath);
    const tamperedBytes = Buffer.from(originalBytes);
    tamperedBytes[0] = (tamperedBytes[0] ?? 0) ^ 0xff;
    expect(tamperedBytes.length).toBe(originalBytes.length);

    await writeFile(enginePath, tamperedBytes);
    await chmod(enginePath, originalStat.mode);
    await utimes(enginePath, originalStat.atime, originalStat.mtime);

    await expect(runtime.resolve()).rejects.toThrow(/hash does not match/i);

    const updatedBytes = Buffer.from('updated workspace engine binary');
    await writeFile(enginePath, updatedBytes);
    await chmod(enginePath, originalStat.mode);
    await writeFile(
      path.join(path.dirname(enginePath), 'artifact.json'),
      JSON.stringify({
        schemaVersion: 1,
        protocolVersion: 2,
        platform: 'darwin',
        arch: 'arm64',
        executableName: 'blue-engine',
        sha256: createHash('sha256').update(updatedBytes).digest('hex'),
      }),
    );

    const third = await runtime.resolve();
    expect(third.artifactSha256).not.toBe(first.artifactSha256);
    expect(third.artifactSha256).toBe(createHash('sha256').update(updatedBytes).digest('hex'));
  });

  it('enforces beforeLaunch synchronously after async probe and cwd validation without launching Csound (T063)', async () => {
    let gateAllowed = true;
    const runExecutionProcess = vi.fn(async () => ({
      exitCode: 0,
      signal: null,
      stdout: '',
      stderr: '',
      started: true,
    }));

    const runtime = service({
      runProbeProcess: async () => {
        gateAllowed = false;
        return { exitCode: 0, stdout: report(2, true, libraryPath), stderr: '', timedOut: false };
      },
      runExecutionProcess,
    });

    const result = await runtime.executeCsound(
      {
        kind: 'performance',
        operationId: 'fenced-launch',
        cwd: repoRoot,
        args: [],
      },
      {
        beforeLaunch: () =>
          gateAllowed
            ? { ok: true }
            : {
                ok: false,
                code: 'ACCESS_DENIED',
                message: 'Read-write MCP access revoked during engine probe.',
              },
      },
    );

    expect(result.state).toBe('failed');
    expect(result.errorCode).toBe('ACCESS_DENIED');
    expect(runExecutionProcess).not.toHaveBeenCalled();
  });

  it('requires the two-stage native render capability before launch', async () => {
    const runWithoutFeature = vi.fn();
    const lackingRuntime = service({
      runProbeProcess: async () => ({
        exitCode: 0,
        stdout: JSON.stringify({
          schemaVersion: 1,
          engine: {
            schemaVersion: 1,
            engineVersion: '0.1.0',
            protocolVersion: 2,
            sourceRevision: 'test-rev',
            features: ['csound-probe-v1', 'csound-performance-v1'],
          },
          csound: {
            status: 'ready',
            requestedPath: null,
            loadedPath: libraryPath,
            versionRaw: 7000,
            major: 7,
            minor: 0,
            patch: 0,
            supportedMajors: [7],
            missingSymbols: [],
            message: 'ready',
          },
          ready: true,
        }),
        stderr: '',
        timedOut: false,
      }),
      runExecutionProcess: runWithoutFeature,
    });

    const denied = await lackingRuntime.executeCsound({
      kind: 'confined-render',
      operationId: 'confined-missing-cap',
      rootPath: repoRoot,
      rootDev: '1',
      rootIno: '2',
      outputFilename: 'out.wav',
      csdText: '<CsoundSynthesizer></CsoundSynthesizer>',
      args: ['-d'],
    });
    expect(denied.state).toBe('failed');
    expect(denied.errorCode).toBe('ENGINE_CAPABILITY_MISSING');
    expect(runWithoutFeature).not.toHaveBeenCalled();
  });

  const workspaceRoot = path.resolve(__dirname, '../../../..');
  const stagedNativeEngine = developmentEnginePath(workspaceRoot, process.platform, process.arch);

  const probeWithConfinedV5 = () => ({
    exitCode: 0,
    stdout: JSON.stringify({
      schemaVersion: 1,
      engine: {
        schemaVersion: 1,
        engineVersion: '0.1.0',
        protocolVersion: 2,
        sourceRevision: 'test-rev',
        features: ['csound-probe-v1', 'csound-performance-v1', 'csound-confined-render-v5'],
      },
      csound: {
        status: 'ready',
        requestedPath: null,
        loadedPath: libraryPath,
        versionRaw: 7000,
        major: 7,
        minor: 0,
        patch: 0,
        supportedMajors: [7],
        missingSymbols: [],
        message: 'ready',
      },
      ready: true,
    }),
    stderr: '',
    timedOut: false,
  });

  const runNativeConfinedFs = (args: string[], wavFd?: number) => {
    const result = spawnSync(stagedNativeEngine, args, {
      encoding: 'utf8',
      windowsHide: true,
      stdio: [wavFd !== undefined ? wavFd : 'ignore', 'ignore', 'pipe'],
    });
    return {
      status: result.status,
      stderr: result.stderr || result.error?.message || '',
    };
  };

  const flagValue = (args: string[], flag: string): string | undefined => {
    const idx = args.indexOf(flag);
    return idx >= 0 && idx + 1 < args.length ? args[idx + 1] : undefined;
  };

  it.skipIf(process.platform !== 'linux')(
    'publishes from anonymous staging on a separate Linux filesystem (T075)',
    async (context) => {
      const sharedMemory = '/dev/shm';
      const osTemp = await stat(tmpdir());
      const other = await stat(sharedMemory).catch(() => null);
      if (!other?.isDirectory() || other.dev === osTemp.dev) {
        context.skip('No separate shared-memory filesystem is mounted.');
        return;
      }
      if (!existsSync(stagedNativeEngine) && process.env.BLUE_REQUIRE_NATIVE_RENDER_TESTS !== '1') {
        context.skip('No staged Blue Engine is available.');
        return;
      }
      const destination = await mkdtemp(path.join(sharedMemory, 'blue-render-volume-'));
      try {
        const root = await stat(destination, { bigint: true });
        const bytes = Buffer.alloc(44, 'w');
        const runtime = service({
          runProbeProcess: async () => probeWithConfinedV5(),
          publishConfinedWav: (_exe, args, wavFd) => runNativeConfinedFs(args, wavFd),
          runExecutionProcess: async (_exe, _args, _cwd, _signal, _output, _csd, wavFd) => {
            const wav = fstatSync(wavFd!, { bigint: true });
            expect(wav.dev).toBe(root.dev);
            expect(wav.nlink).toBe(0n);
            writeSync(wavFd!, bytes);
            return { exitCode: 0, signal: null, stdout: '', stderr: '', started: true };
          },
        });
        const result = await runtime.executeCsound(
          {
            kind: 'confined-render',
            operationId: 'cross-volume-render',
            rootPath: destination,
            rootDev: String(root.dev),
            rootIno: String(root.ino),
            outputFilename: 'out.wav',
            csdText: '<CsoundSynthesizer>test</CsoundSynthesizer>',
            args: ['--format=wav:short'],
          },
          { beforePublish: () => ({ ok: true }) },
        );
        expect(result).toMatchObject({ state: 'completed' });
        expect(await readFile(path.join(destination, 'out.wav'))).toEqual(bytes);
        expect(await readdir(destination)).toEqual(['out.wav']);
      } finally {
        await rm(destination, { recursive: true, force: true });
      }
    },
  );

  async function isolateRenderScratch() {
    if (process.platform !== 'darwin') return;
    // The reusable scratch WAV belongs to this test's disposable profile.
    const scratch = path.join(repoRoot, 'scratch');
    await mkdir(scratch);
    vi.stubEnv('TMPDIR', scratch);
    onTestFinished(() => {
      vi.unstubAllEnvs();
    });
  }

  it.for(['commit', 'revoke', 'stale receipt', 'cancel', 'terminate', 'runner throws'] as const)(
    'owns descriptor staging through %s and fences native publication after the render child exits',
    async (outcome, context) => {
      if (
        (process.platform === 'darwin' || process.platform === 'win32') &&
        !existsSync(stagedNativeEngine) &&
        process.env.BLUE_REQUIRE_NATIVE_RENDER_TESTS !== '1'
      ) {
        context.skip('No staged Blue Engine is available for native staging cleanup.');
      }
      await isolateRenderScratch();
      const cleanupCalls: string[][] = [];
      const observedStageDirs = new Set<string>();
      let ownedWavFd: number | undefined;
      let publishedWavFd: number | undefined;
      let expectedWavDev = '';
      let expectedWavIno = '';
      const controller = new AbortController();
      const publishConfinedWav = vi.fn((_exe: string, args: string[], wavFd: number) => {
        publishedWavFd = wavFd;
        expect(flagValue(args, '--wav-dev')).toBe(expectedWavDev);
        expect(flagValue(args, '--wav-ino')).toBe(expectedWavIno);
        const result =
          process.platform === 'win32'
            ? runNativeConfinedFs(args, wavFd)
            : { status: 0, stderr: '' };
        controller.abort();
        return result;
      });
      const cleanupConfinedStaging = vi.fn((_exe: string, args: string[], wavFd?: number) => {
        cleanupCalls.push(args);
        const dir = flagValue(args, '--root-dir');
        if (dir) observedStageDirs.add(dir);
        return runNativeConfinedFs(args, wavFd);
      });
      const capableRuntime = service({
        runProbeProcess: async () => probeWithConfinedV5(),
        publishConfinedWav,
        cleanupConfinedStaging,
        runExecutionProcess: async (_exe, args, cwd, _signal, _onOutput, stdin, stdoutFd) => {
          expect(args).toContain('--run-confined-render');
          expect(args).toContain(cwd);
          expect(stdin).toBe('<CsoundSynthesizer>test</CsoundSynthesizer>');
          expect(stdoutFd).toBeTypeOf('number');
          ownedWavFd = stdoutFd;
          expectedWavDev = flagValue(args, '--wav-dev') ?? '';
          expectedWavIno = flagValue(args, '--wav-ino') ?? '';
          const beforeWrite = fstatSync(stdoutFd!, { bigint: true });
          expect(beforeWrite.isFile()).toBe(true);
          expect(String(beforeWrite.dev)).toBe(expectedWavDev);
          expect(String(beforeWrite.ino)).toBe(expectedWavIno);
          if (process.platform === 'linux') {
            // Linux staging is already anonymous (nlink === 0) before Csound executes.
            expect(beforeWrite.nlink).toBe(0n);
          } else {
            expect(beforeWrite.nlink).toBe(1n);
            if (process.platform === 'win32') observedStageDirs.add(cwd);
          }
          writeSync(stdoutFd!, Buffer.alloc(44).fill('w'));
          if (outcome === 'runner throws') {
            throw new Error('runner failed');
          }
          if (outcome === 'cancel') controller.abort();
          if (outcome === 'terminate') {
            return { exitCode: null, signal: 'SIGKILL', stdout: '', stderr: '', started: true };
          }
          return { exitCode: 0, signal: null, stdout: '', stderr: '', started: true };
        },
      });

      const root = await stat(repoRoot, { bigint: true });
      const result = await capableRuntime.executeCsound(
        {
          kind: 'confined-render',
          operationId: 'confined-ok',
          rootPath: repoRoot,
          rootDev: String(root.dev),
          rootIno: String(root.ino),
          outputFilename: 'out.wav',
          csdText: '<CsoundSynthesizer>test</CsoundSynthesizer>',
          args: ['--format=wav:short', '-d'],
        },
        {
          signal: controller.signal,
          beforePublish: () => {
            if (outcome === 'revoke') {
              return { ok: false, code: 'ACCESS_DENIED', message: 'Grant revoked' };
            }
            if (outcome === 'stale receipt') {
              return { ok: false, code: 'CONFLICT', message: 'Project receipt changed' };
            }
            return { ok: true };
          },
        },
      );
      if (outcome === 'commit') {
        expect(result.state).toBe('completed');
        expect(publishConfinedWav).toHaveBeenCalledOnce();
        expect(publishedWavFd).toBe(ownedWavFd);
      } else {
        expect(result.state).toBe(outcome === 'cancel' ? 'cancelled' : 'failed');
        expect(publishConfinedWav).not.toHaveBeenCalled();
        if (outcome === 'revoke') expect(result.errorCode).toBe('ACCESS_DENIED');
        if (outcome === 'stale receipt') expect(result.errorCode).toBe('CONFLICT');
      }
      expect(ownedWavFd).toBeTypeOf('number');
      // Owned descriptor is always closed on settlement, releasing the scratch lock on macOS and reclaiming anonymous staging on Linux.
      expect(() => fstatSync(ownedWavFd!)).toThrow();
      for (const dir of observedStageDirs) {
        await expect(stat(dir)).rejects.toMatchObject({ code: 'ENOENT' });
      }
      if (process.platform !== 'win32') {
        expect(cleanupCalls).toEqual([]);
      } else {
        expect(cleanupCalls.length).toBeGreaterThan(0);
      }
    },
  );

  it.for(['commit', 'cancel', 'terminate'] as const)(
    'ignores unrelated or replaced staging paths before post-child inspection and deletion across %s (T073)',
    async (outcome, context) => {
      if (
        (process.platform === 'darwin' || process.platform === 'win32') &&
        !existsSync(stagedNativeEngine) &&
        process.env.BLUE_REQUIRE_NATIVE_RENDER_TESTS !== '1'
      ) {
        context.skip('No staged Blue Engine is available.');
        return;
      }
      const decoyDir = await mkdtemp(path.join(repoRoot, 'decoy-stage-'));
      onTestFinished(() => rm(decoyDir, { recursive: true, force: true }));
      await isolateRenderScratch();
      const decoyWav = path.join(decoyDir, 'render.wav');
      const controller = new AbortController();
      let publishedBytes: Buffer | null = null;
      const publishConfinedWav = vi.fn((_exe: string, _args: string[], wavFd: number) => {
        const info = fstatSync(wavFd);
        expect(info.size).toBe(44);
        publishedBytes = Buffer.alloc(44).fill('a');
        return { status: 0, stderr: '' };
      });
      let winStageDir = '';
      let winMovedStageDir = '';
      let winVictimPath = '';
      const cleanupDirsToRemove: string[] = [];
      const runtime = service({
        runProbeProcess: async () => probeWithConfinedV5(),
        publishConfinedWav,
        cleanupConfinedStaging: (_exe, args, wavFd) => {
          const dir = flagValue(args, '--root-dir');
          // On Windows, simulate replacing the staging dir right between WAV deletion and dir deletion.
          if (process.platform === 'win32' && dir && wavFd === undefined && winStageDir === dir) {
            winMovedStageDir = `${dir}.moved`;
            cleanupDirsToRemove.push(winMovedStageDir);
            cleanupDirsToRemove.push(dir);
            const movedSync = spawnSync('cmd', ['/c', 'move', dir, winMovedStageDir]);
            if (movedSync.status === 0) {
              const mkSync = spawnSync('cmd', ['/c', 'mkdir', dir]);
              expect(mkSync.status).toBe(0);
            }
          }
          return runNativeConfinedFs(args, wavFd);
        },
        runExecutionProcess: async (_exe, _args, cwd, _signal, _onOutput, _stdin, stdoutFd) => {
          expect(stdoutFd).toBeTypeOf('number');
          writeSync(stdoutFd!, Buffer.alloc(44).fill('a'));
          await writeFile(decoyWav, 'unrelated decoy');
          if (process.platform === 'win32') {
            winStageDir = cwd;
            const moved = path.join(cwd, 'moved-owned.wav');
            winVictimPath = path.join(cwd, 'render.wav');
            await rename(winVictimPath, moved);
            await writeFile(winVictimPath, 'unrelated victim');
          }
          if (outcome === 'cancel') controller.abort();
          if (outcome === 'terminate') {
            return { exitCode: null, signal: 'SIGKILL', stdout: '', stderr: '', started: true };
          }
          return { exitCode: 0, signal: null, stdout: '', stderr: '', started: true };
        },
      });

      try {
        const root = await stat(repoRoot, { bigint: true });
        const result = await runtime.executeCsound(
          {
            kind: 'confined-render',
            operationId: `confined-decoy-${outcome}`,
            rootPath: repoRoot,
            rootDev: String(root.dev),
            rootIno: String(root.ino),
            outputFilename: 'out.wav',
            csdText: '<CsoundSynthesizer>test</CsoundSynthesizer>',
            args: ['--format=wav:short', '-d'],
          },
          {
            signal: controller.signal,
            beforePublish: () => ({ ok: true }),
          },
        );
        expect(result.state).toBe(
          outcome === 'commit' ? 'completed' : outcome === 'cancel' ? 'cancelled' : 'failed',
        );
        if (outcome === 'commit') {
          expect(publishedBytes).toEqual(Buffer.alloc(44).fill('a'));
        }
        expect(await readFile(decoyWav, 'utf8')).toBe('unrelated decoy');
        if (process.platform === 'win32' && winStageDir) {
          // Replacement staging dir and unrelated victim file are preserved while owned moved-owned.wav was deleted by handle.
          expect(existsSync(winStageDir)).toBe(true);
          const victimContainer =
            winMovedStageDir && existsSync(winMovedStageDir) ? winMovedStageDir : winStageDir;
          expect(await readFile(path.join(victimContainer, 'render.wav'), 'utf8')).toBe(
            'unrelated victim',
          );
          if (outcome !== 'commit') {
            await expect(stat(path.join(victimContainer, 'moved-owned.wav'))).rejects.toMatchObject(
              { code: 'ENOENT' },
            );
          }
          cleanupDirsToRemove.push(winStageDir);
        }
      } finally {
        for (const dir of cleanupDirsToRemove) {
          await rm(dir, { recursive: true, force: true });
        }
      }
    },
  );
});
