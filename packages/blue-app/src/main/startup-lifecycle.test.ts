import { readFileSync } from 'node:fs';
import path from 'node:path';
import { describe, expect, it, vi } from 'vite-plus/test';
import { createStartupLifecycle } from './startup-lifecycle';

describe('StartupLifecycle', () => {
  it('starts in order and rolls completed reversible stages back in reverse order', async () => {
    const events: string[] = [];
    const lifecycle = createStartupLifecycle([
      {
        name: 'protocol',
        start: () => {
          events.push('start:protocol');
        },
        rollback: () => {
          events.push('rollback:protocol');
        },
      },
      {
        name: 'windows',
        start: () => {
          events.push('start:windows');
        },
        rollback: () => {
          events.push('rollback:windows');
        },
      },
      {
        name: 'registrars',
        start: () => {
          events.push('start:registrars');
          throw new Error('registrar failed');
        },
      },
    ]);

    await expect(lifecycle.start()).rejects.toThrow('registrar failed');
    expect(events).toEqual([
      'start:protocol',
      'start:windows',
      'start:registrars',
      'rollback:windows',
      'rollback:protocol',
    ]);
    expect(lifecycle.startedStageNames()).toEqual([]);
  });

  it('continues rollback after cleanup errors and preserves the startup error', async () => {
    const errors: unknown[] = [];
    const errorSpy = vi.spyOn(console, 'error').mockImplementation((...args) => errors.push(args));
    const events: string[] = [];
    const lifecycle = createStartupLifecycle([
      {
        name: 'one',
        start: () => {
          events.push('start:one');
        },
        rollback: () => {
          throw new Error('cleanup one');
        },
      },
      {
        name: 'two',
        start: () => {
          events.push('start:two');
        },
        rollback: () => {
          events.push('rollback:two');
        },
      },
      {
        name: 'three',
        start: () => {
          throw new Error('startup three');
        },
      },
    ]);

    await expect(lifecycle.start()).rejects.toThrow('startup three');
    expect(events).toEqual(['start:one', 'start:two', 'rollback:two']);
    expect(errors).toHaveLength(1);
    errorSpy.mockRestore();
  });

  it('does not roll back irreversible process-lifetime stages and does not duplicate start work', async () => {
    const starts = vi.fn();
    const lifecycle = createStartupLifecycle([
      { name: 'audio-scheme', start: starts, irreversible: true, rollback: vi.fn() },
      { name: 'window', start: starts, rollback: vi.fn() },
    ]);

    await lifecycle.start();
    await lifecycle.start();
    expect(starts).toHaveBeenCalledTimes(2);
    expect(lifecycle.startedStageNames()).toEqual(['audio-scheme', 'window']);
  });

  it('can retry from the first stage after a failed startup rollback', async () => {
    const events: string[] = [];
    let shouldFail = true;
    const lifecycle = createStartupLifecycle([
      {
        name: 'registrars',
        start: () => {
          events.push('start:registrars');
        },
        rollback: () => {
          events.push('rollback:registrars');
        },
      },
      {
        name: 'services',
        start: () => {
          events.push('start:services');
          if (shouldFail) throw new Error('services failed');
        },
      },
    ]);

    await expect(lifecycle.start()).rejects.toThrow('services failed');
    shouldFail = false;
    await lifecycle.start();

    expect(events).toEqual([
      'start:registrars',
      'start:services',
      'rollback:registrars',
      'start:registrars',
      'start:services',
    ]);
    expect(lifecycle.startedStageNames()).toEqual(['registrars', 'services']);
  });

  it('keeps normal shutdown explicit and ordered separately from failed-startup rollback', () => {
    const source = readFileSync(path.join(__dirname, 'main.ts'), 'utf8');
    const shutdownStart = source.indexOf('async function doQuit(');
    const shutdownEnd = source.indexOf('// ─── File Operations', shutdownStart);
    const shutdown = source.slice(shutdownStart, shutdownEnd);
    const orderedOperations = [
      'await oscControlService?.shutdown()',
      'unregisterDomainIpc?.()',
      'await unifiedLibraryService?.stop()',
      'unregisterCodeRepositoryIpc?.()',
      'await codeRepositoryService?.stop()',
      'await midiInputCoordinator?.requestShutdown()',
      'sharedProjectPlayback.dispose()',
      'await engineBridge.dispose()',
      'await javaRuntimeSessionManager?.dispose()',
      'disposeJavaScriptSession()',
      "closeEffectEditorWindowsForOwner('project')",
      'projectSession.resetForShutdown()',
      'cleanupTempCsdSnapshots',
      'app.quit()',
    ];

    let previous = -1;
    for (const operation of orderedOperations) {
      const index = shutdown.indexOf(operation);
      expect(index, operation).toBeGreaterThan(previous);
      previous = index;
    }
    const domainTeardown = shutdown.indexOf('unregisterDomainIpc?.()');
    const shutdownSafeSettings = shutdown.indexOf(
      "for (const channel of ['set-recent-files', 'get-recent-files'] as const)",
    );
    expect(shutdownSafeSettings).toBeGreaterThan(domainTeardown);
    expect(shutdownSafeSettings).toBeLessThan(shutdown.indexOf('app.quit()'));
    expect(shutdown).not.toContain('rollbackFailedStartup');
    // The renderer can still browse until app.quit closes its windows.
    expect(shutdown).not.toContain('unregisterUnifiedLibraryIpc?.()');
    expect(source).toContain("app.on('will-quit', () => {\n  unregisterUnifiedLibraryIpc?.()");
  });

  it('bounds dev-reload shutdown and clears renderer history fences first', () => {
    const source = readFileSync(path.join(__dirname, 'main.ts'), 'utf8');
    const shutdownStart = source.indexOf('async function doQuit(');
    const shutdownEnd = source.indexOf('// ─── File Operations', shutdownStart);
    const shutdown = source.slice(shutdownStart, shutdownEnd);
    const domainTeardown = shutdown.indexOf('unregisterDomainIpc?.()');

    expect(source).toContain('const SHUTDOWN_STEP_TIMEOUT_MS = 2_000;');
    expect(source).toContain('await Promise.race([');
    expect(shutdown).toContain('clearHistoryParticipantsForShutdown();');
    expect(shutdown.indexOf('clearHistoryParticipantsForShutdown();')).toBeLessThan(domainTeardown);
    expect(shutdown).toContain("if (trigger === 'signal')");
    expect(shutdown).toContain('app.exit(0)');
    expect(source).toContain('if (shutdownPromise) {\n    app.exit(0);');
    expect(source).toContain("void doQuit('signal').catch");
  });

  it('reports shutdown step failures when cleanup rejection occurs without claiming clean disposal', () => {
    const source = readFileSync(path.join(__dirname, 'main.ts'), 'utf8');
    const runShutdownStepStart = source.indexOf('async function runShutdownStep(');
    const runShutdownStepEnd = source.indexOf('async function doQuit(', runShutdownStepStart);
    const runShutdownStepSource = source.slice(runShutdownStepStart, runShutdownStepEnd);

    expect(runShutdownStepSource).toContain('Shutdown step failed:');
    expect(runShutdownStepSource).toContain('console.warn');

    const shutdownStart = source.indexOf('async function doQuit(');
    const shutdownEnd = source.indexOf('// ─── File Operations', shutdownStart);
    const shutdown = source.slice(shutdownStart, shutdownEnd);

    expect(shutdown).toContain("await runShutdownStep('Java runtime'");
    expect(shutdown).toContain('await javaRuntimeSessionManager?.dispose()');
  });

  it('uses the app background for native and pre-stylesheet window paint', () => {
    const mainSource = readFileSync(path.join(__dirname, 'main.ts'), 'utf8');
    expect(mainSource).toContain("backgroundColor: '#1a1a2e'");
    expect(readFileSync(path.join(__dirname, 'workbench-popout.ts'), 'utf8')).toContain(
      "backgroundColor: '#1a1a2e'",
    );

    const rendererDirectory = path.join(__dirname, '..', 'renderer');
    for (const entry of [
      'index.html',
      'about.html',
      'settings.html',
      'effect-editor.html',
      'track-instrument-editor.html',
      'popout.html',
    ]) {
      const html = readFileSync(path.join(rendererDirectory, entry), 'utf8');
      expect(html, entry).toContain('#1a1a2e');
    }
  });

  it('reuses one lazy factory-manifest provider across Open Example actions', () => {
    const source = readFileSync(path.join(__dirname, 'main.ts'), 'utf8');
    const providerDeclaration = source.indexOf(
      'const exampleFactoryManifestProvider = createFactoryManifestProvider()',
    );
    const openExampleDeclaration = source.indexOf('async function openExampleProject()');
    const openExampleEnd = source.indexOf('async function importCsdFile()', openExampleDeclaration);
    const openExampleSource = source.slice(openExampleDeclaration, openExampleEnd);

    expect(providerDeclaration).toBeGreaterThan(-1);
    expect(providerDeclaration).toBeLessThan(openExampleDeclaration);
    expect(openExampleSource).toContain('manifestProvider: exampleFactoryManifestProvider');
    expect(openExampleSource).not.toContain('createFactoryManifestProvider()');
  });
});
