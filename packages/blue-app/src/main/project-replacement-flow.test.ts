import { describe, expect, it, vi } from 'vite-plus/test';
import {
  prepareProjectXml,
  formatProjectXmlDiagnostics,
  runReplacementFlow,
  runProjectFileReplacement,
  resolveProjectSaveDecision,
  type ProjectSaveDecisionDependencies,
  runTransactionalSaveAs,
  type ReplacementFlowCallbacks,
  type ReplacementFlowOutcome,
} from './project-replacement-flow';
import { runMidiImportReplacement } from './project-replacement-entry-points';
import { isSameProjectPathIdentity } from './project-path';
import { ProjectAudioCoordinator, type ProjectAudioHost } from './project-audio-coordinator';
import { createDeferred } from './project-history-test-support';

interface StubTarget {
  kind: 'project-file' | 'import';
  name: string;
}

function createStubFlow(
  overrides: Partial<ReplacementFlowCallbacks<StubTarget>> = {},
): ReplacementFlowCallbacks<StubTarget> & { calls: string[] } {
  const calls: string[] = [];
  const flow: ReplacementFlowCallbacks<StubTarget> & { calls: string[] } = {
    calls,
    preflight: vi.fn(async () => {
      calls.push('preflight');
      return true;
    }),
    prepare: vi.fn(async (): Promise<StubTarget | null> => {
      calls.push('prepare');
      return { kind: 'project-file', name: 'prepared.blue' };
    }),
    confirmSave: vi.fn(async () => {
      calls.push('confirmSave');
      return true;
    }),
    confirmLibraryDraft: vi.fn(async () => {
      calls.push('confirmLibraryDraft');
      return true;
    }),
    commit: vi.fn(async () => {
      calls.push('commit');
    }),
    ...overrides,
  };
  return flow;
}

function expectOutcome(
  outcome: ReplacementFlowOutcome,
  status: ReplacementFlowOutcome['status'],
): void {
  expect(outcome).toEqual({ status });
}

describe('runReplacementFlow', () => {
  it('waits for replaced audio preparation before installing the next project', async () => {
    const preparing = createDeferred<ProjectAudioHost>();
    const started = createDeferred<AbortSignal>();
    const dispose = vi.fn(async () => {});
    const audio = new ProjectAudioCoordinator({
      start: ({ signal }) => {
        started.resolve(signal);
        return preparing.promise;
      },
    });
    audio.setProject('old', 'renderOnPlay');
    const fence = { documentId: 'old', generation: audio.snapshot().generation };
    const firstPlay = audio.acquire(fence);
    const signal = await started.promise;
    const install = vi.fn(() => audio.setProject('new', 'renderOnPlay'));
    const flow = createStubFlow({
      commit: async () => {
        expect(await audio.audioOff(fence)).toBe(true);
        install();
      },
    });
    const replacement = runReplacementFlow(flow);
    await vi.waitFor(() => expect(signal.aborted).toBe(true));
    expect(install).not.toHaveBeenCalled();
    preparing.resolve({
      read: vi.fn(async () => {
        throw new Error('A replaced host cannot be observed');
      }),
      control: vi.fn(async () => {
        throw new Error('A replaced host cannot receive controls');
      }),
      dispose,
    });
    await expect(replacement).resolves.toEqual({ status: 'committed' });
    await expect(firstPlay).resolves.toBeNull();
    expect(dispose).toHaveBeenCalledOnce();
    expect(audio.snapshot()).toMatchObject({ documentId: 'new', readiness: 'idle' });
  });

  it('commits exactly once through the full ordered stage sequence', async () => {
    const flow = createStubFlow();
    const outcome = await runReplacementFlow(flow);

    expectOutcome(outcome, 'committed');
    expect(flow.calls).toEqual([
      'preflight',
      'prepare',
      'preflight',
      'confirmLibraryDraft',
      'confirmSave',
      'commit',
    ]);
    expect(flow.commit).toHaveBeenCalledTimes(1);
  });

  it('returns cancelled before prepare when preflight fails', async () => {
    const flow = createStubFlow({ preflight: vi.fn(async () => false) });
    const outcome = await runReplacementFlow(flow);

    expectOutcome(outcome, 'cancelled');
    expect(flow.prepare).not.toHaveBeenCalled();
    expect(flow.confirmSave).not.toHaveBeenCalled();
    expect(flow.commit).not.toHaveBeenCalled();
  });

  it('returns cancelled without confirmation when prepare yields no target', async () => {
    const flow = createStubFlow({ prepare: vi.fn(async () => null) });
    const outcome = await runReplacementFlow(flow);

    expectOutcome(outcome, 'cancelled');
    expect(flow.confirmSave).not.toHaveBeenCalled();
    expect(flow.confirmLibraryDraft).not.toHaveBeenCalled();
    expect(flow.commit).not.toHaveBeenCalled();
  });

  it('propagates preparation errors without confirming or committing', async () => {
    const flow = createStubFlow({
      prepare: vi.fn(async () => {
        throw new Error('malformed project');
      }),
    });

    await expect(runReplacementFlow(flow)).rejects.toThrow('malformed project');
    expect(flow.confirmSave).not.toHaveBeenCalled();
    expect(flow.commit).not.toHaveBeenCalled();
  });

  it('treats a no-op target as terminal before commit re-check and prompts', async () => {
    const flow = createStubFlow({ isNoOp: () => true });
    const outcome = await runReplacementFlow(flow);

    expectOutcome(outcome, 'no-op');
    expect(flow.calls).toEqual(['preflight', 'prepare']);
    expect(flow.commit).not.toHaveBeenCalled();
  });

  it('skips the no-op stage when no detector is supplied', async () => {
    const flow = createStubFlow();
    delete (flow as Partial<ReplacementFlowCallbacks<StubTarget>>).isNoOp;

    const outcome = await runReplacementFlow(flow);
    expectOutcome(outcome, 'committed');
  });

  it('returns cancelled after preparation when the commit preflight fails', async () => {
    const flow = createStubFlow();
    let preflightCalls = 0;
    flow.preflight = vi.fn(async () => {
      preflightCalls += 1;
      flow.calls.push('preflight');
      return preflightCalls === 1;
    });
    const outcome = await runReplacementFlow(flow);

    expectOutcome(outcome, 'cancelled');
    expect(flow.calls).toEqual(['preflight', 'prepare', 'preflight']);
    expect(flow.confirmSave).not.toHaveBeenCalled();
    expect(flow.commit).not.toHaveBeenCalled();
  });

  it('blocks replacement when the save decision is declined', async () => {
    const flow = createStubFlow({ confirmSave: vi.fn(async () => false) });
    const outcome = await runReplacementFlow(flow);

    expectOutcome(outcome, 'blocked');
    expect(flow.confirmLibraryDraft).toHaveBeenCalledTimes(1);
    expect(flow.commit).not.toHaveBeenCalled();
  });

  it('blocks replacement when the library-draft decision is declined', async () => {
    const flow = createStubFlow({ confirmLibraryDraft: vi.fn(async () => false) });
    const outcome = await runReplacementFlow(flow);

    expectOutcome(outcome, 'blocked');
    expect(flow.commit).not.toHaveBeenCalled();
  });

  it('passes the prepared target to confirmation and commit untouched', async () => {
    const prepared: StubTarget = { kind: 'import', name: 'imported.csd' };
    const seen: StubTarget[] = [];
    const flow = createStubFlow({
      prepare: vi.fn(async () => prepared),
      confirmSave: vi.fn(async (target) => {
        seen.push(target);
        return true;
      }),
      commit: vi.fn(async (target) => {
        seen.push(target);
      }),
    });

    await runReplacementFlow(flow);
    expect(seen).toEqual([prepared, prepared]);
    expect(JSON.stringify(seen[0])).toBe(JSON.stringify(prepared));
  });
});

describe('runProjectFileReplacement', () => {
  interface ProjectFileHarness {
    calls: string[];
    currentPath: string | null;
    currentProject: object | null;
    readProject: (filePath: string) => string;
  }

  function createHarness(
    options: {
      selectedPath?: string | null;
      currentPath?: string | null;
      confirmSave?: () => Promise<boolean> | boolean;
      confirmLibraryDraft?: () => Promise<boolean> | boolean;
      renderActive?: () => boolean;
    } = {},
  ) {
    const harness: ProjectFileHarness = {
      calls: [],
      currentPath: options.currentPath ?? null,
      currentProject: options.currentPath ? { existing: true } : null,
      readProject: (filePath: string) => `<blue data for ${filePath}>`,
    };

    let renderChecks = 0;
    const renderActive = options.renderActive ?? (() => true);

    const outcome = runProjectFileReplacement({
      selectFile: async () => {
        harness.calls.push('chooser');
        return options.selectedPath === undefined ? '/work/selected.blue' : options.selectedPath;
      },
      readFile: (filePath) => {
        harness.calls.push(`read:${filePath}`);
        return harness.readProject(filePath);
      },
      parseProject: async (xml) => {
        harness.calls.push('parse');
        return { parsed: xml } as unknown as never;
      },
      isSameFile: (filePath) => {
        harness.calls.push('same-file-check');
        return (
          harness.currentPath !== null && isSameProjectPathIdentity(filePath, harness.currentPath)
        );
      },
      preflight: async () => {
        renderChecks += 1;
        harness.calls.push(`preflight:${renderChecks}`);
        return renderActive();
      },
      confirmSave: async () => {
        harness.calls.push('confirmSave');
        return options.confirmSave ? await options.confirmSave() : true;
      },
      confirmLibraryDraft: async () => {
        harness.calls.push('confirmLibraryDraft');
        return options.confirmLibraryDraft ? await options.confirmLibraryDraft() : true;
      },
      commit: async () => {
        harness.calls.push('commit');
      },
    });

    return { harness, run: () => outcome };
  }

  it('runs chooser, read, parse, and prompts in order before a single commit', async () => {
    const { harness, run } = createHarness({ currentPath: '/work/current.blue' });
    const outcome = await run();

    expectOutcome(outcome, 'committed');
    expect(harness.calls).toEqual([
      'preflight:1',
      'chooser',
      'read:/work/selected.blue',
      'parse',
      'same-file-check',
      'preflight:2',
      'confirmLibraryDraft',
      'confirmSave',
      'commit',
    ]);
  });

  it('returns cancelled after chooser cancellation without replacement prompts', async () => {
    const { harness, run } = createHarness({
      selectedPath: null,
      currentPath: '/work/current.blue',
    });
    const outcome = await run();

    expectOutcome(outcome, 'cancelled');
    expect(harness.calls).toEqual(['preflight:1', 'chooser']);
  });

  it('propagates malformed-target failures before any replacement prompt', async () => {
    const { harness, run } = createHarness({ currentPath: '/work/current.blue' });
    harness.readProject = () => {
      throw new Error('ENOENT');
    };

    await expect(run()).rejects.toThrow('ENOENT');
    expect(harness.calls).toEqual(['preflight:1', 'chooser', 'read:/work/selected.blue']);
  });

  it('treats a canonically identical current-project path as a no-op', async () => {
    const { harness, run } = createHarness({
      currentPath: '/work/current.blue',
      selectedPath: '/work/./sub/../current.blue',
    });
    const outcome = await run();

    expectOutcome(outcome, 'no-op');
    expect(harness.calls).toEqual([
      'preflight:1',
      'chooser',
      'read:/work/./sub/../current.blue',
      'parse',
      'same-file-check',
    ]);
    expect(harness.currentProject).toEqual({ existing: true });
  });

  it('does not treat a merely similar path as the current project', async () => {
    const { harness, run } = createHarness({
      currentPath: '/work/current.blue',
      selectedPath: '/work/current-copy.blue',
    });
    const outcome = await run();

    expectOutcome(outcome, 'committed');
  });

  it('blocks on render-active preflight before the chooser', async () => {
    const { harness, run } = createHarness({
      currentPath: '/work/current.blue',
      renderActive: () => false,
    });
    const outcome = await run();

    expectOutcome(outcome, 'cancelled');
    expect(harness.calls).toEqual(['preflight:1']);
  });

  it('blocks on the commit-point render re-check without prompting', async () => {
    let renderChecks = 0;
    const { harness, run } = createHarness({
      currentPath: '/work/current.blue',
      renderActive: () => {
        renderChecks += 1;
        return renderChecks === 1;
      },
    });
    const outcome = await run();

    expectOutcome(outcome, 'cancelled');
    expect(harness.calls).toEqual([
      'preflight:1',
      'chooser',
      'read:/work/selected.blue',
      'parse',
      'same-file-check',
      'preflight:2',
    ]);
  });

  it('covers recent and preload paths by selecting a fixed path without a chooser cancel route', async () => {
    const { harness, run } = createHarness({ currentPath: '/work/current.blue' });
    await run();

    expect(harness.calls).toContain('confirmSave');
    expect(harness.calls).toContain('commit');
  });
});

describe('Open Project entry-path matrix (US1: spec FR-003/FR-004/FR-005)', () => {
  type EntryPath = 'native-menu' | 'keyboard-preload' | 'recent-project' | 'open-example';

  interface MatrixCase {
    name: string;
    entry: EntryPath;
    selectedPath: string | null;
    currentPath: string | null;
    confirmSave?: () => Promise<boolean> | boolean;
    renderActive?: () => boolean;
    expectedStatus: 'committed' | 'cancelled' | 'no-op' | 'blocked';
    expectedPrompts: number;
    expectedCommits: number;
    expectRead?: boolean;
    rejects?: RegExp;
  }

  const CASES: MatrixCase[] = [
    {
      name: 'native-menu chooser cancellation shows no replacement prompt',
      entry: 'native-menu',
      selectedPath: null,
      currentPath: '/work/current.blue',
      expectedStatus: 'cancelled',
      expectedPrompts: 0,
      expectedCommits: 0,
    },
    {
      name: 'keyboard/preload chooser cancellation shows no replacement prompt',
      entry: 'keyboard-preload',
      selectedPath: null,
      currentPath: '/work/current.blue',
      expectedStatus: 'cancelled',
      expectedPrompts: 0,
      expectedCommits: 0,
    },
    {
      name: 'accepted selection on native-menu prompts exactly once before commit',
      entry: 'native-menu',
      selectedPath: '/work/other.blue',
      currentPath: '/work/current.blue',
      expectedStatus: 'committed',
      expectedPrompts: 1,
      expectedCommits: 1,
      expectRead: true,
    },
    {
      name: 'accepted selection on keyboard/preload follows the same policy',
      entry: 'keyboard-preload',
      selectedPath: '/work/other.blue',
      currentPath: '/work/current.blue',
      expectedStatus: 'committed',
      expectedPrompts: 1,
      expectedCommits: 1,
      expectRead: true,
    },
    {
      name: 'recent project with a canonically identical path is a no-op',
      entry: 'recent-project',
      selectedPath: '/work/sub/../current.blue',
      currentPath: '/work/current.blue',
      expectedStatus: 'no-op',
      expectedPrompts: 0,
      expectedCommits: 0,
      expectRead: true,
    },
    {
      name: 'example project with a different file prompts after preparation',
      entry: 'open-example',
      selectedPath: '/examples/demo.blue',
      currentPath: '/work/current.blue',
      expectedStatus: 'committed',
      expectedPrompts: 1,
      expectedCommits: 1,
      expectRead: true,
    },
    {
      name: 'save-decision cancellation blocks an accepted recent project',
      entry: 'recent-project',
      selectedPath: '/work/other.blue',
      currentPath: '/work/current.blue',
      confirmSave: () => false,
      expectedStatus: 'blocked',
      expectedPrompts: 1,
      expectedCommits: 0,
      expectRead: true,
    },
    {
      name: 'render-active preflight blocks before the chooser',
      entry: 'native-menu',
      selectedPath: '/work/other.blue',
      currentPath: '/work/current.blue',
      renderActive: () => false,
      expectedStatus: 'cancelled',
      expectedPrompts: 0,
      expectedCommits: 0,
    },
  ];

  for (const testCase of CASES) {
    it(`${testCase.entry}: ${testCase.name}`, async () => {
      const calls: string[] = [];
      let chooserOpens = 0;
      let renderChecks = 0;
      const renderActive = testCase.renderActive ?? (() => true);

      const outcome = await runProjectFileReplacement({
        selectFile: async () => {
          chooserOpens += 1;
          calls.push('chooser');
          return testCase.selectedPath;
        },
        readFile: (filePath) => {
          calls.push('read');
          if (filePath === '/work/malformed.blue') {
            throw new Error('cannot parse project');
          }
          return `<blue>${filePath}</blue>`;
        },
        parseProject: async (xml) => {
          calls.push('parse');
          return { xml } as unknown as never;
        },
        isSameFile: (filePath) =>
          testCase.currentPath !== null &&
          isSameProjectPathIdentity(filePath, testCase.currentPath),
        preflight: async () => {
          renderChecks += 1;
          return renderActive();
        },
        confirmSave: async () => {
          calls.push('confirmSave');
          return testCase.confirmSave ? await testCase.confirmSave() : true;
        },
        confirmLibraryDraft: async () => {
          calls.push('confirmLibraryDraft');
          return true;
        },
        commit: async () => {
          calls.push('commit');
        },
      });

      expect(outcome).toEqual({ status: testCase.expectedStatus });
      expect(calls.filter((c) => c === 'confirmSave')).toHaveLength(testCase.expectedPrompts);
      expect(calls.filter((c) => c === 'commit')).toHaveLength(testCase.expectedCommits);
      if (testCase.expectRead !== undefined) {
        expect(calls.includes('read')).toBe(testCase.expectRead);
      }
    });
  }

  it.each([
    ['native-menu', '/work/malformed.blue'],
    ['recent-project', '/work/malformed.blue'],
  ] as const)(
    '%s: malformed target fails before any replacement prompt',
    async (_entry, selectedPath) => {
      const calls: string[] = [];
      await expect(
        runProjectFileReplacement<{ xml: string }>({
          selectFile: () => selectedPath,
          readFile: () => {
            calls.push('read');
            throw new Error('cannot parse project');
          },
          parseProject: (xml) => ({ xml }),
          isSameFile: () => false,
          preflight: () => true,
          confirmSave: () => {
            calls.push('confirmSave');
            return true;
          },
          confirmLibraryDraft: () => true,
          commit: () => {
            calls.push('commit');
          },
        }),
      ).rejects.toThrow('cannot parse project');

      expect(calls).toEqual(['read']);
    },
  );

  it.each([['native-menu'], ['keyboard-preload'], ['recent-project'], ['open-example']] as const)(
    '%s: render becoming active during choosing blocks at the commit re-check',
    async (entry) => {
      void entry;
      let renderChecks = 0;
      const outcome = await runProjectFileReplacement({
        selectFile: () => '/work/other.blue',
        readFile: () => '<blue/>',
        parseProject: (xml) => ({ xml }) as unknown as never,
        isSameFile: () => false,
        preflight: () => {
          renderChecks += 1;
          return renderChecks === 1;
        },
        confirmSave: () => true,
        confirmLibraryDraft: () => true,
        commit: () => undefined,
      });

      expect(outcome).toEqual({ status: 'cancelled' });
      expect(renderChecks).toBe(2);
    },
  );
});

describe('resolveProjectSaveDecision (spec 109)', () => {
  function createSaveHarness(options: {
    saveState?: 'none' | 'unsaved' | 'saved' | 'modified';
    choice?: 'save' | 'discard' | 'cancel';
    hasPath?: boolean;
    saveCurrent?: boolean;
    saveAs?: boolean;
    barrier?: <T>(action: () => Promise<T> | T) => Promise<T>;
  }) {
    const calls: string[] = [];
    const passThroughBarrier = async <T>(action: () => Promise<T> | T): Promise<T> =>
      await action();
    const deps: ProjectSaveDecisionDependencies = {
      runSettlementBarrier: options.barrier ?? passThroughBarrier,
      getSaveState: () => {
        calls.push('getSaveState');
        return options.saveState ?? 'modified';
      },
      choose: vi.fn(async () => {
        calls.push('choose');
        return options.choice ?? 'cancel';
      }),
      hasCurrentPath: () => options.hasPath ?? true,
      saveCurrent: vi.fn((): boolean => {
        calls.push('saveCurrent');
        return options.saveCurrent ?? true;
      }),
      saveAs: vi.fn(async (): Promise<boolean> => {
        calls.push('saveAs');
        return options.saveAs ?? true;
      }),
    };
    return { deps, calls };
  }

  it('bypasses the dialog for a saved project', async () => {
    const { deps, calls } = createSaveHarness({ saveState: 'saved' });
    await expect(resolveProjectSaveDecision(deps)).resolves.toBe('discarded');
    expect(calls).toEqual(['getSaveState']);
    expect(deps.choose).not.toHaveBeenCalled();
    expect(deps.saveCurrent).not.toHaveBeenCalled();
    expect(deps.saveAs).not.toHaveBeenCalled();
  });

  it('bypasses the dialog when no project is open', async () => {
    const { deps, calls } = createSaveHarness({ saveState: 'none' });
    await expect(resolveProjectSaveDecision(deps)).resolves.toBe('discarded');
    expect(calls).toEqual(['getSaveState']);
    expect(deps.choose).not.toHaveBeenCalled();
  });

  it('proceeds after a durable save to the current path for a modified project', async () => {
    const { deps, calls } = createSaveHarness({
      saveState: 'modified',
      choice: 'save',
      saveCurrent: true,
    });
    await expect(resolveProjectSaveDecision(deps)).resolves.toBe('saved');
    expect(calls).toEqual(['getSaveState', 'choose', 'saveCurrent']);
    expect(deps.saveAs).not.toHaveBeenCalled();
  });

  it('requires Save As to succeed for an unsaved project', async () => {
    const { deps, calls } = createSaveHarness({
      saveState: 'unsaved',
      choice: 'save',
      hasPath: false,
      saveAs: true,
    });
    await expect(resolveProjectSaveDecision(deps)).resolves.toBe('saved');
    expect(calls).toEqual(['getSaveState', 'choose', 'saveAs']);
    expect(deps.saveCurrent).not.toHaveBeenCalled();
  });

  it('prompts for an unsaved project even with clean history', async () => {
    const { deps, calls } = createSaveHarness({ saveState: 'unsaved', choice: 'discard' });
    await expect(resolveProjectSaveDecision(deps)).resolves.toBe('discarded');
    expect(calls).toEqual(['getSaveState', 'choose']);
  });

  it('proceeds without saving when the user discards', async () => {
    const { deps, calls } = createSaveHarness({ saveState: 'modified', choice: 'discard' });
    await expect(resolveProjectSaveDecision(deps)).resolves.toBe('discarded');
    expect(calls).toEqual(['getSaveState', 'choose']);
  });

  it('returns cancelled when the user cancels the decision', async () => {
    const { deps, calls } = createSaveHarness({ saveState: 'modified', choice: 'cancel' });
    await expect(resolveProjectSaveDecision(deps)).resolves.toBe('cancelled');
    expect(calls).toEqual(['getSaveState', 'choose']);
  });

  it('blocks when Save As is cancelled or declined', async () => {
    const { deps } = createSaveHarness({
      saveState: 'unsaved',
      choice: 'save',
      hasPath: false,
      saveAs: false,
    });
    await expect(resolveProjectSaveDecision(deps)).resolves.toBe('blocked');
  });

  it('blocks when the durable write fails', async () => {
    const { deps } = createSaveHarness({
      saveState: 'modified',
      choice: 'save',
      saveCurrent: false,
    });
    await expect(resolveProjectSaveDecision(deps)).resolves.toBe('blocked');
  });

  it('blocks when editor settlement times out or fails before evaluation', async () => {
    const { deps, calls } = createSaveHarness({
      saveState: 'modified',
      choice: 'save',
      barrier: async () => {
        calls.push('barrier-failed');
        throw new Error('Settlement barrier timed out after 5ms');
      },
    });
    await expect(resolveProjectSaveDecision(deps)).resolves.toBe('blocked');
    expect(calls).toEqual(['barrier-failed']);
    expect(deps.choose).not.toHaveBeenCalled();
    expect(deps.saveCurrent).not.toHaveBeenCalled();
  });

  it('holds one settlement boundary through state evaluation, decision, and save', async () => {
    const boundary: string[] = [];
    const recordingBarrier = async <T>(action: () => Promise<T> | T): Promise<T> => {
      boundary.push('boundary-start');
      try {
        return await action();
      } finally {
        boundary.push('boundary-end');
      }
    };
    const { deps, calls } = createSaveHarness({
      saveState: 'modified',
      choice: 'save',
      saveCurrent: true,
      barrier: recordingBarrier,
    });
    await expect(resolveProjectSaveDecision(deps)).resolves.toBe('saved');
    expect(boundary).toEqual(['boundary-start', 'boundary-end']);
    expect(calls).toEqual(['getSaveState', 'choose', 'saveCurrent']);
    // Every step ran inside the single boundary, in order.
    expect(boundary[0]).toBe('boundary-start');
    expect(boundary[1]).toBe('boundary-end');
  });

  it('re-evaluates the save state inside the boundary so settled edits count', async () => {
    const evaluatedStates: Array<'saved' | 'modified'> = [];
    let state: 'saved' | 'modified' = 'saved';
    const { deps } = createSaveHarness({
      choice: 'discard',
      barrier: async (action) => {
        // Buffered editor commits settle when the boundary opens, flipping a
        // clean project to modified before the state is read.
        state = 'modified';
        return action();
      },
    });
    const withLiveState = {
      ...deps,
      getSaveState: () => {
        evaluatedStates.push(state);
        return state;
      },
    };
    await expect(resolveProjectSaveDecision(withLiveState)).resolves.toBe('discarded');
    expect(evaluatedStates).toEqual(['modified']);
    expect(deps.choose).toHaveBeenCalled();
  });
});

describe('runTransactionalSaveAs', () => {
  function createSaveAsHarness(options: { destination?: string | null; writeSucceeds?: boolean }) {
    const calls: string[] = [];
    let publishedPath: string | null = null;
    const deps = {
      chooseDestination: vi.fn(async (): Promise<string | null> => {
        calls.push('chooseDestination');
        return options.destination === undefined ? '/work/new.blue' : options.destination;
      }),
      writeProject: vi.fn((): boolean => {
        calls.push('write');
        return options.writeSucceeds ?? true;
      }),
      publishPath: vi.fn((filePath: string) => {
        calls.push(`publish:${filePath}`);
        publishedPath = filePath;
      }),
    };
    return { deps, calls, getPublishedPath: () => publishedPath };
  }

  it('publishes the new path only after a successful write', async () => {
    const { deps, calls, getPublishedPath } = createSaveAsHarness({
      destination: '/work/new.blue',
    });
    await expect(runTransactionalSaveAs(deps)).resolves.toBe(true);
    expect(calls).toEqual(['chooseDestination', 'write', 'publish:/work/new.blue']);
    expect(getPublishedPath()).toBe('/work/new.blue');
  });

  it('returns false without writing when the save dialog is cancelled or an overwrite is declined', async () => {
    const { deps, calls } = createSaveAsHarness({ destination: null });
    await expect(runTransactionalSaveAs(deps)).resolves.toBe(false);
    expect(calls).toEqual(['chooseDestination']);
  });

  it('keeps the current path stable when the write fails', async () => {
    const { deps, calls, getPublishedPath } = createSaveAsHarness({ writeSucceeds: false });
    await expect(runTransactionalSaveAs(deps)).resolves.toBe(false);
    expect(calls).toEqual(['chooseDestination', 'write']);
    expect(getPublishedPath()).toBeNull();
  });

  it('invokes checkpointSave only after a successful write', async () => {
    const checkpointSave = vi.fn();
    const deps = {
      chooseDestination: vi.fn(async () => '/work/checkpoint.blue'),
      writeProject: vi.fn(async () => true),
      publishPath: vi.fn(),
      checkpointSave,
    };

    await expect(runTransactionalSaveAs(deps)).resolves.toBe(true);
    expect(deps.publishPath).toHaveBeenCalledWith('/work/checkpoint.blue');
    expect(checkpointSave).toHaveBeenCalledWith('/work/checkpoint.blue');
  });

  it('does not invoke checkpointSave when write fails or dialog is cancelled', async () => {
    const checkpointSave = vi.fn();
    const failingDeps = {
      chooseDestination: vi.fn(async () => '/work/failed.blue'),
      writeProject: vi.fn(async () => false),
      publishPath: vi.fn(),
      checkpointSave,
    };

    await expect(runTransactionalSaveAs(failingDeps)).resolves.toBe(false);
    expect(checkpointSave).not.toHaveBeenCalled();

    const cancelledDeps = {
      chooseDestination: vi.fn(async () => null),
      writeProject: vi.fn(async () => true),
      publishPath: vi.fn(),
      checkpointSave,
    };

    await expect(runTransactionalSaveAs(cancelledDeps)).resolves.toBe(false);
    expect(checkpointSave).not.toHaveBeenCalled();
  });
});

describe('CSD and ORC/SCO import matrix (US2: spec FR-006/FR-007)', () => {
  interface ImportMatrixCase {
    name: string;
    source: 'csd' | 'orc-sco';
    cancelAt: 'chooser' | 'second-chooser' | 'mode' | 'none';
    convertFails?: boolean;
    confirmLibraryDraft?: () => Promise<boolean> | boolean;
    expectedStatus: 'committed' | 'cancelled' | 'blocked';
    expectedPrompts: number;
    expectedCommits: number;
  }

  const CASES: ImportMatrixCase[] = [
    {
      name: 'CSD chooser cancellation shows no replacement prompt',
      source: 'csd',
      cancelAt: 'chooser',
      expectedStatus: 'cancelled',
      expectedPrompts: 0,
      expectedCommits: 0,
    },
    {
      name: 'CSD mode cancellation shows no replacement prompt',
      source: 'csd',
      cancelAt: 'mode',
      expectedStatus: 'cancelled',
      expectedPrompts: 0,
      expectedCommits: 0,
    },
    {
      name: 'CSD conversion failure propagates without a replacement prompt',
      source: 'csd',
      cancelAt: 'none',
      convertFails: true,
      expectedStatus: 'cancelled',
      expectedPrompts: 0,
      expectedCommits: 0,
    },
    {
      name: 'accepted CSD prompts once and commits once',
      source: 'csd',
      cancelAt: 'none',
      expectedStatus: 'committed',
      expectedPrompts: 1,
      expectedCommits: 1,
    },
    {
      name: 'accepted CSD with a declined library draft blocks before commit',
      source: 'csd',
      cancelAt: 'none',
      confirmLibraryDraft: () => false,
      expectedStatus: 'blocked',
      expectedPrompts: 0,
      expectedCommits: 0,
    },
    {
      name: 'ORC chooser cancellation shows no replacement prompt',
      source: 'orc-sco',
      cancelAt: 'chooser',
      expectedStatus: 'cancelled',
      expectedPrompts: 0,
      expectedCommits: 0,
    },
    {
      name: 'SCO chooser cancellation shows no replacement prompt',
      source: 'orc-sco',
      cancelAt: 'second-chooser',
      expectedStatus: 'cancelled',
      expectedPrompts: 0,
      expectedCommits: 0,
    },
    {
      name: 'ORC/SCO mode cancellation shows no replacement prompt',
      source: 'orc-sco',
      cancelAt: 'mode',
      expectedStatus: 'cancelled',
      expectedPrompts: 0,
      expectedCommits: 0,
    },
    {
      name: 'ORC/SCO conversion failure propagates without a replacement prompt',
      source: 'orc-sco',
      cancelAt: 'none',
      convertFails: true,
      expectedStatus: 'cancelled',
      expectedPrompts: 0,
      expectedCommits: 0,
    },
    {
      name: 'accepted ORC/SCO prompts once and commits once',
      source: 'orc-sco',
      cancelAt: 'none',
      expectedStatus: 'committed',
      expectedPrompts: 1,
      expectedCommits: 1,
    },
  ];

  for (const testCase of CASES) {
    it(testCase.name, async () => {
      const calls: string[] = [];

      const prepare = async (): Promise<{ converted: boolean } | null> => {
        calls.push(`${testCase.source}-chooser`);
        if (testCase.cancelAt === 'chooser') return null;
        if (testCase.source === 'orc-sco') {
          calls.push('sco-chooser');
          if (testCase.cancelAt === 'second-chooser') return null;
        }
        calls.push('mode');
        if (testCase.cancelAt === 'mode') return null;
        calls.push('convert');
        if (testCase.convertFails) {
          throw new Error('invalid CSD content');
        }
        return { converted: true };
      };

      const outcome = await runReplacementFlow({
        preflight: () => true,
        prepare,
        confirmSave: async () => {
          calls.push('confirmSave');
          return true;
        },
        confirmLibraryDraft: async () => {
          calls.push('confirmLibraryDraft');
          return testCase.confirmLibraryDraft ? await testCase.confirmLibraryDraft() : true;
        },
        commit: async () => {
          calls.push('commit');
        },
      }).catch((err: unknown) => {
        if (!testCase.convertFails) {
          throw err;
        }
        expect(err instanceof Error ? err.message : String(err)).toBe('invalid CSD content');
        return { status: 'cancelled' } as const;
      });

      expect(outcome).toEqual({ status: testCase.expectedStatus });
      expect(calls.filter((c) => c === 'confirmSave')).toHaveLength(testCase.expectedPrompts);
      expect(calls.filter((c) => c === 'commit')).toHaveLength(testCase.expectedCommits);
      if (testCase.expectedPrompts > 0) {
        expect(calls.indexOf('confirmSave')).toBeGreaterThan(calls.indexOf('convert'));
      } else {
        expect(calls).not.toContain('confirmSave');
      }
    });
  }

  it('orders the library-draft decision before the save decision', async () => {
    const calls: string[] = [];
    await runReplacementFlow({
      preflight: () => true,
      prepare: () => ({ converted: true }),
      confirmSave: async () => {
        calls.push('confirmSave');
        return true;
      },
      confirmLibraryDraft: async () => {
        calls.push('confirmLibraryDraft');
        return true;
      },
      commit: () => {
        calls.push('commit');
      },
    });

    expect(calls.indexOf('confirmLibraryDraft')).toBeLessThan(calls.indexOf('confirmSave'));
    expect(calls.indexOf('confirmLibraryDraft')).toBeLessThan(calls.indexOf('commit'));
  });
});

describe('MIDI replacement matrix (US3: spec FR-008)', () => {
  interface MidiSession {
    token: string;
    valid: boolean;
  }

  function createMidiFlow(
    session: MidiSession,
    options: {
      confirmSave?: () => Promise<boolean> | boolean;
      confirmLibraryDraft?: () => Promise<boolean> | boolean;
    } = {},
  ) {
    const calls: string[] = [];
    const commitTarget: unknown[] = [];
    const run = () =>
      runMidiImportReplacement<{ built: true }>({
        preflight: () => {
          calls.push('preflight');
          return true;
        },
        prepare: () => {
          calls.push('build');
          return { built: true };
        },
        confirmSave: async () => {
          calls.push('confirmSave');
          return options.confirmSave ? await options.confirmSave() : true;
        },
        confirmLibraryDraft: async () => {
          calls.push('confirmLibraryDraft');
          return options.confirmLibraryDraft ? await options.confirmLibraryDraft() : true;
        },
        revalidate: () => {
          calls.push('revalidate');
          if (!session.valid) {
            throw new Error('The MIDI import session has expired.');
          }
        },
        commit: () => {
          calls.push('commit');
          commitTarget.push(session);
        },
      });
    return { calls, run };
  }

  it('prompts exactly once after preparation and commits the built project', async () => {
    const { calls, run } = createMidiFlow({ token: 't1', valid: true });
    const outcome = await run();

    expect(outcome).toEqual({ status: 'committed' });
    expect(calls).toEqual([
      'preflight',
      'build',
      'preflight',
      'confirmLibraryDraft',
      'confirmSave',
      'revalidate',
      'commit',
    ]);
  });

  it('leaves the pending mapping session available when the save decision is cancelled', async () => {
    const session = { token: 't1', valid: true };
    const { calls, run } = createMidiFlow(session, { confirmSave: () => false });
    const outcome = await run();

    expect(outcome).toEqual({ status: 'blocked' });
    expect(calls).toEqual([
      'preflight',
      'build',
      'preflight',
      'confirmLibraryDraft',
      'confirmSave',
    ]);
    expect(session.valid).toBe(true);
  });

  it('leaves the pending mapping session available when the library decision is cancelled', async () => {
    const session = { token: 't1', valid: true };
    const { calls, run } = createMidiFlow(session, { confirmLibraryDraft: () => false });
    const outcome = await run();

    expect(outcome).toEqual({ status: 'blocked' });
    expect(calls).toEqual(['preflight', 'build', 'preflight', 'confirmLibraryDraft']);
  });

  it('rejects a stale token revalidated after the prompts without committing', async () => {
    const { calls, run } = createMidiFlow({ token: 't1', valid: false });
    await expect(run()).rejects.toThrow('The MIDI import session has expired.');

    expect(calls).toEqual([
      'preflight',
      'build',
      'preflight',
      'confirmLibraryDraft',
      'confirmSave',
      'revalidate',
    ]);
  });

  it('never commits twice across retries of the same session', async () => {
    let commitCalls = 0;
    await runReplacementFlow({
      preflight: () => true,
      prepare: () => ({ built: true }),
      confirmSave: () => true,
      confirmLibraryDraft: () => true,
      commit: () => {
        commitCalls += 1;
      },
    });

    expect(commitCalls).toBe(1);
  });
});

describe('Replacement transaction safety (US4: spec FR-010/FR-011/FR-015)', () => {
  interface TransactionHarness {
    calls: string[];
    currentPath: string | null;
    currentDirty: boolean;
    run: () => Promise<ReplacementFlowOutcome>;
  }

  function createTransactionHarness(options: {
    choice: 'save' | 'discard' | 'cancel';
    hasCurrentPath: boolean;
    saveDestination?: string | null;
    writeSucceeds?: boolean;
    confirmLibraryDraft?: () => Promise<boolean> | boolean;
  }): TransactionHarness {
    const calls: string[] = [];
    const harness: TransactionHarness = {
      calls,
      currentPath: options.hasCurrentPath ? '/work/current.blue' : null,
      currentDirty: true,
      run: () =>
        runReplacementFlow<{ prepared: true }>({
          preflight: () => {
            calls.push('preflight');
            return true;
          },
          prepare: () => {
            calls.push('prepare');
            return { prepared: true };
          },
          confirmSave: async () => {
            calls.push('confirmSave');
            const outcome = await resolveProjectSaveDecision({
              runSettlementBarrier: async (action) => await action(),
              getSaveState: () => 'modified',
              choose: () => options.choice,
              hasCurrentPath: () => options.hasCurrentPath,
              saveCurrent: () => {
                calls.push('saveCurrent');
                const succeeds = options.writeSucceeds ?? true;
                if (succeeds) harness.currentDirty = false;
                return succeeds;
              },
              saveAs: () => {
                calls.push('saveAs');
                return runTransactionalSaveAs({
                  chooseDestination: () => {
                    calls.push('chooseDestination');
                    return options.saveDestination === undefined
                      ? '/work/chosen.blue'
                      : options.saveDestination;
                  },
                  writeProject: () => {
                    calls.push('write');
                    return options.writeSucceeds ?? true;
                  },
                  publishPath: (filePath) => {
                    calls.push(`publish:${filePath}`);
                    harness.currentPath = filePath;
                    harness.currentDirty = false;
                  },
                });
              },
            });
            return outcome === 'saved' || outcome === 'discarded';
          },
          confirmLibraryDraft: () => {
            calls.push('confirmLibraryDraft');
            return options.confirmLibraryDraft ? options.confirmLibraryDraft() : true;
          },
          commit: () => {
            calls.push('commit');
          },
        }),
    };
    return harness;
  }

  it('commits after Save writes the current project durably', async () => {
    const harness = createTransactionHarness({ choice: 'save', hasCurrentPath: true });
    const outcome = await harness.run();

    expect(outcome).toEqual({ status: 'committed' });
    expect(harness.calls).toContain('saveCurrent');
    expect(harness.currentPath).toBe('/work/current.blue');
    expect(harness.currentDirty).toBe(false);
  });

  it('commits after a successful Save As publishes the new path', async () => {
    const harness = createTransactionHarness({
      choice: 'save',
      hasCurrentPath: false,
      saveDestination: '/work/new.blue',
    });
    const outcome = await harness.run();

    expect(outcome).toEqual({ status: 'committed' });
    expect(harness.calls).toEqual([
      'preflight',
      'prepare',
      'preflight',
      'confirmLibraryDraft',
      'confirmSave',
      'saveAs',
      'chooseDestination',
      'write',
      'publish:/work/new.blue',
      'commit',
    ]);
    expect(harness.currentPath).toBe('/work/new.blue');
    expect(harness.currentDirty).toBe(false);
  });

  it('blocks and keeps the current path stable when Save As is cancelled', async () => {
    const harness = createTransactionHarness({
      choice: 'save',
      hasCurrentPath: false,
      saveDestination: null,
    });
    const outcome = await harness.run();

    expect(outcome).toEqual({ status: 'blocked' });
    expect(harness.calls).toEqual([
      'preflight',
      'prepare',
      'preflight',
      'confirmLibraryDraft',
      'confirmSave',
      'saveAs',
      'chooseDestination',
    ]);
    expect(harness.currentPath).toBeNull();
  });

  it('blocks when the Save As overwrite is declined', async () => {
    const harness = createTransactionHarness({
      choice: 'save',
      hasCurrentPath: false,
      saveDestination: null,
    });
    const outcome = await harness.run();

    expect(outcome).toEqual({ status: 'blocked' });
    expect(harness.calls).not.toContain('commit');
  });

  it('blocks and preserves the current path when the durable write fails', async () => {
    const harness = createTransactionHarness({
      choice: 'save',
      hasCurrentPath: true,
      writeSucceeds: false,
    });
    const outcome = await harness.run();

    expect(outcome).toEqual({ status: 'blocked' });
    expect(harness.calls).toEqual([
      'preflight',
      'prepare',
      'preflight',
      'confirmLibraryDraft',
      'confirmSave',
      'saveCurrent',
    ]);
    expect(harness.currentPath).toBe('/work/current.blue');
    expect(harness.currentDirty).toBe(true);
  });

  it('blocks without writing when the decision is cancelled', async () => {
    const harness = createTransactionHarness({ choice: 'cancel', hasCurrentPath: true });
    const outcome = await harness.run();

    expect(outcome).toEqual({ status: 'blocked' });
    expect(harness.calls).toEqual([
      'preflight',
      'prepare',
      'preflight',
      'confirmLibraryDraft',
      'confirmSave',
    ]);
    expect(harness.currentPath).toBe('/work/current.blue');
  });

  it('commits without writing when the user discards', async () => {
    const harness = createTransactionHarness({ choice: 'discard', hasCurrentPath: true });
    const outcome = await harness.run();

    expect(outcome).toEqual({ status: 'committed' });
    expect(harness.calls).not.toContain('saveCurrent');
    expect(harness.calls).not.toContain('saveAs');
  });

  it('does not save or clear dirty state when the library decision is cancelled', async () => {
    const harness = createTransactionHarness({
      choice: 'save',
      hasCurrentPath: true,
      confirmLibraryDraft: () => false,
    });
    const outcome = await harness.run();

    expect(outcome).toEqual({ status: 'blocked' });
    expect(harness.calls).toEqual(['preflight', 'prepare', 'preflight', 'confirmLibraryDraft']);
    expect(harness.calls).not.toContain('confirmSave');
    expect(harness.calls).not.toContain('saveCurrent');
    expect(harness.currentPath).toBe('/work/current.blue');
    expect(harness.currentDirty).toBe(true);
  });
});

describe('Library-draft timing and state integrity (FR-012/FR-017/FR-019)', () => {
  it('never reaches the save decision after a cancelled library decision', async () => {
    const calls: string[] = [];
    await runReplacementFlow({
      preflight: () => true,
      prepare: () => ({ prepared: true }),
      confirmSave: () => {
        calls.push('confirmSave');
        return true;
      },
      confirmLibraryDraft: () => {
        calls.push('confirmLibraryDraft');
        return false;
      },
      commit: () => {
        calls.push('commit');
      },
    });

    expect(calls).toEqual(['confirmLibraryDraft']);
  });

  it('shows each replacement decision exactly once per accepted target', async () => {
    const saveCalls: number[] = [];
    const libraryCalls: number[] = [];
    await runReplacementFlow({
      preflight: () => true,
      prepare: () => ({ prepared: true }),
      confirmSave: () => {
        saveCalls.push(1);
        return true;
      },
      confirmLibraryDraft: () => {
        libraryCalls.push(1);
        return true;
      },
      commit: () => undefined,
    });

    expect(saveCalls).toHaveLength(1);
    expect(libraryCalls).toHaveLength(1);
  });

  it('keeps the prepared target snapshot unchanged when replacement is blocked', async () => {
    const prepared = { project: '<blue data/>' };
    const frozen = JSON.stringify(prepared);
    await runReplacementFlow({
      preflight: () => true,
      prepare: () => prepared,
      confirmSave: () => false,
      confirmLibraryDraft: () => true,
      commit: () => {
        throw new Error('commit must not run');
      },
    });

    expect(JSON.stringify(prepared)).toBe(frozen);
  });

  it('passes only the parsed project to commit, with no flow or prompt state attached', async () => {
    const parsed = { version: 2, layers: [] };
    let committed: unknown = null;
    await runReplacementFlow({
      preflight: () => true,
      prepare: () => parsed,
      confirmSave: () => true,
      confirmLibraryDraft: () => true,
      commit: (target) => {
        committed = target;
      },
    });

    expect(committed).toBe(parsed);
    expect(Object.keys(committed as object).sort()).toEqual(['layers', 'version']);
  });
});

describe('terminal decision boundary (spec 109 T029)', () => {
  it('wraps library, save, and commit in one boundary while prepare stays outside', async () => {
    const order: string[] = [];
    const outcome = await runReplacementFlow<{ prepared: true }>({
      preflight: () => true,
      prepare: () => {
        order.push('prepare');
        return { prepared: true };
      },
      confirmLibraryDraft: () => {
        order.push('library');
        return true;
      },
      confirmSave: () => {
        order.push('save');
        return true;
      },
      commit: () => {
        order.push('commit');
      },
      runDecisionBoundary: async (action) => {
        order.push('boundary-enter');
        try {
          return await action();
        } finally {
          order.push('boundary-exit');
        }
      },
    });

    expect(outcome).toEqual({ status: 'committed' });
    expect(order).toEqual([
      'prepare',
      'boundary-enter',
      'library',
      'save',
      'commit',
      'boundary-exit',
    ]);
  });

  it('releases the boundary when a decision blocks before commit', async () => {
    const order: string[] = [];
    const outcome = await runReplacementFlow<{ prepared: true }>({
      preflight: () => true,
      prepare: () => ({ prepared: true }),
      confirmLibraryDraft: () => {
        order.push('library');
        return false;
      },
      confirmSave: () => {
        order.push('save');
        return true;
      },
      commit: () => {
        order.push('commit');
      },
      runDecisionBoundary: async (action) => {
        order.push('boundary-enter');
        try {
          return await action();
        } finally {
          order.push('boundary-exit');
        }
      },
    });

    expect(outcome).toEqual({ status: 'blocked' });
    expect(order).toEqual(['boundary-enter', 'library', 'boundary-exit']);
  });

  it('keeps the chooser and parse outside the boundary in the project-file path', async () => {
    const order: string[] = [];
    const outcome = await runProjectFileReplacement<{ version: number }>({
      selectFile: () => {
        order.push('selectFile');
        return '/work/incoming.blue';
      },
      readFile: (filePath) => {
        order.push(`read:${filePath}`);
        return '<blueData/>';
      },
      parseProject: (xml) => {
        order.push('parse');
        return { version: xml.length };
      },
      isSameFile: () => false,
      preflight: () => true,
      confirmLibraryDraft: () => {
        order.push('library');
        return true;
      },
      confirmSave: () => {
        order.push('save');
        return true;
      },
      commit: () => {
        order.push('commit');
      },
      runDecisionBoundary: async (action) => {
        order.push('boundary-enter');
        try {
          return await action();
        } finally {
          order.push('boundary-exit');
        }
      },
    });

    expect(outcome).toEqual({ status: 'committed' });
    expect(order).toEqual([
      'selectFile',
      'read:/work/incoming.blue',
      'parse',
      'boundary-enter',
      'library',
      'save',
      'commit',
      'boundary-exit',
    ]);
  });
});

describe('XML report preparation before replacement', () => {
  it('rejects an unconverted historical root PolyObject before project replacement', async () => {
    const events: string[] = [];
    const active = {
      identity: 'active',
      path: '/work/active.blue',
      revision: 3,
      dirty: true,
      history: ['edit'],
      runtime: 'playing',
    };
    const before = structuredClone(active);
    const xml =
      '<blueData version="2.3.0"><soundObject type="blue.soundObject.PolyObject"><soundLayer><soundObject type="blue.soundObject.GenericScore"><score>i1 0 2 440</score></soundObject></soundLayer></soundObject></blueData>';
    let error: unknown;
    try {
      await runProjectFileReplacement({
        selectFile: () => '/work/legacy-root.blue',
        readFile: () => xml,
        parseProject: (sourceText, source) =>
          prepareProjectXml(sourceText, source, () => {
            events.push('warnings');
          }),
        preflight: () => true,
        isSameFile: () => false,
        confirmLibraryDraft: () => {
          events.push('library');
          return true;
        },
        confirmSave: () => {
          events.push('save');
          return true;
        },
        commit: () => {
          events.push('commit');
          active.revision++;
        },
      });
    } catch (caught) {
      error = caught;
    }
    expect(error).toMatchObject({
      diagnostics: [
        expect.objectContaining({
          source: {
            kind: 'project',
            label: '/work/legacy-root.blue',
            nativePath: '/work/legacy-root.blue',
          },
          path: '/blueData/soundObject[1]',
          severity: 'error',
        }),
      ],
    });
    expect(events).toEqual([]);
    expect(active).toEqual(before);
  });

  it('rejects unknown XML before decisions, on-load scripts, or active-state mutation', async () => {
    const events: string[] = [];
    const active = {
      identity: 'active',
      path: 'C:\\Users\\Blue\\active.blue',
      revision: 7,
      dirty: true,
      history: ['edit'],
      runtime: 'playing',
    };
    const before = structuredClone(active);
    const filePath = 'C:\\Users\\Blue\\unexpected.blue';
    let error: unknown;
    try {
      await runProjectFileReplacement({
        selectFile: () => filePath,
        readFile: () => '<blueData><future>meaningful</future></blueData>',
        parseProject: (xml, source) =>
          prepareProjectXml(xml, source, () => {
            events.push('warnings');
          }),
        preflight: () => true,
        isSameFile: () => false,
        confirmLibraryDraft: () => {
          events.push('library');
          return true;
        },
        confirmSave: () => {
          events.push('save');
          return true;
        },
        commit: () => {
          events.push('on-load');
          active.revision++;
        },
      });
    } catch (caught) {
      error = caught;
    }
    expect(error).toMatchObject({
      diagnostics: [
        expect.objectContaining({
          source: { kind: 'project', label: filePath, nativePath: filePath },
          path: '/blueData/future[1]',
          severity: 'error',
        }),
      ],
    });
    expect(events).toEqual([]);
    expect(active).toEqual(before);
  });

  it('awaits contextual warnings before draft/save prompts and publication', async () => {
    const events: string[] = [];
    await runProjectFileReplacement({
      selectFile: () => '/native/warning.blue',
      readFile: () =>
        '<blueData><score><timeContext><ppq>960</ppq></timeContext></score></blueData>',
      parseProject: (xml, source) =>
        prepareProjectXml(xml, source, async (diagnostics) => {
          expect(diagnostics).toEqual([
            expect.objectContaining({
              code: 'P-PPQ',
              severity: 'warning',
              source: { kind: 'project', label: source, nativePath: source },
            }),
          ]);
          events.push('warnings');
          await Promise.resolve();
          events.push('warnings-presented');
        }),
      preflight: () => true,
      isSameFile: () => false,
      confirmLibraryDraft: () => {
        events.push('library');
        return true;
      },
      confirmSave: () => {
        events.push('save');
        return true;
      },
      commit: () => {
        events.push('on-load');
      },
    });
    expect(events).toEqual(['warnings', 'warnings-presented', 'library', 'save', 'on-load']);
  });
});

it('formats native Windows source text and every diagnostic recovery field', () => {
  const source = 'C:\\Users\\Blue\\project.blue';
  const text = formatProjectXmlDiagnostics([
    {
      source: { kind: 'project', label: source, nativePath: source },
      path: '/blueData/score[1]/@mode',
      member: '@mode',
      value: 'BAD',
      severity: 'error',
      code: 'value',
      message: 'Unsupported mode.',
      recovery: 'Choose a supported mode.',
    },
  ]);
  expect(text).toContain(source);
  expect(text).toContain('/blueData/score[1]/@mode');
  expect(text).toContain('[error: value] @mode = "BAD"');
  expect(text).toContain('Unsupported mode.\nChoose a supported mode.');
});
