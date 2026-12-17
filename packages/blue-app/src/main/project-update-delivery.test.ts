import { afterEach, expect, it, vi } from 'vite-plus/test';
import { BlueData } from '@blue/data';
import { ProjectHistory } from './project-history';
import { MockHistoryContext } from './project-history-test-support';
import { ProjectSession } from './project-session';
import { completeProjectSave, publishProjectUpdateToWindows } from './project-update-delivery';

afterEach(() => vi.restoreAllMocks());

function setup(optimistic = true) {
  const session = new ProjectSession();
  session.replace(new BlueData(), 'project.blue');
  const windows = {
    hasSecondaryWindows: vi.fn(() => true),
    captureDocument: vi.fn<() => unknown>(() => ({
      loaded: true,
      projectUdos: [],
      score: { layerGroups: [] },
    })),
    main: vi.fn(),
    workbench: vi.fn(),
    effects: vi.fn(),
    tracks: vi.fn(),
  };
  const captureSnapshot = vi.fn<() => unknown>(() => null);
  const history = new ProjectHistory({
    session,
    captureSnapshot,
    publishUpdated: (event) => publishProjectUpdateToWindows(event, optimistic, windows),
  });
  const request = new MockHistoryContext('main').nextCommitRequest(
    session.read().documentId!,
    0,
    'Rename',
    [{ projectProperties: { title: 'Song' } }],
  );
  return { history, request, windows, captureSnapshot };
}

it('recovers a failed secondary snapshot without duplicating the optimistic acknowledgement', async () => {
  const { history, request, windows, captureSnapshot } = setup();
  const error = vi.spyOn(console, 'error').mockImplementation(() => {});
  captureSnapshot.mockImplementation(() => {
    throw new Error('secondary capture failed');
  });
  windows.captureDocument.mockImplementationOnce(() => {
    throw new Error('transient capture failure');
  });
  const result = await history.commit(request);
  expect(result).toMatchObject({ status: 'committed', revision: 1 });
  expect(error).toHaveBeenCalledTimes(2);
  expect(windows.captureDocument).toHaveBeenCalledTimes(2);
  expect(windows.main).toHaveBeenCalledExactlyOnceWith(
    expect.objectContaining({
      acceptedOperationIds: [request.operationId],
      revision: 1,
      snapshot: null,
    }),
  );
  expect(windows.workbench).not.toHaveBeenCalled();
  for (const deliver of [windows.effects, windows.tracks]) {
    expect(deliver).toHaveBeenCalledExactlyOnceWith(
      expect.objectContaining({
        revision: 1,
        snapshot: windows.captureDocument.mock.results[1]!.value,
      }),
    );
  }
});

it('preserves the optimistic acknowledgement when even the canonical snapshot fails', async () => {
  const { history, request, windows } = setup();
  const error = vi.spyOn(console, 'error').mockImplementation(() => {});
  const failure = new Error('canonical capture unavailable');
  windows.captureDocument.mockImplementation(() => {
    throw failure;
  });
  const result = await history.commit(request);
  expect(result).toMatchObject({ status: 'committed', revision: 1 });
  expect(await history.commit(request)).toEqual(result);
  expect(windows.main).toHaveBeenCalledExactlyOnceWith(
    expect.objectContaining({ revision: 1, snapshot: null }),
  );
  expect(windows.captureDocument).toHaveBeenCalledTimes(2);
  expect(windows.effects).not.toHaveBeenCalled();
  expect(windows.tracks).not.toHaveBeenCalled();
  expect(error).toHaveBeenCalledWith(
    expect.stringContaining('Fallback snapshot failed'),
    1,
    failure,
  );
});

it('acknowledges the optimistic main window without building an unused snapshot', async () => {
  const { history, request, windows } = setup();
  windows.hasSecondaryWindows.mockReturnValue(false);
  await history.commit(request);
  expect(windows.main).toHaveBeenCalledExactlyOnceWith(expect.objectContaining({ snapshot: null }));
  expect(windows.captureDocument).not.toHaveBeenCalled();
  expect(windows.effects).not.toHaveBeenCalled();
  expect(windows.tracks).not.toHaveBeenCalled();
});

it.each(['Save', 'Save As'])(
  'keeps %s clean and attempts every observer after notification failures',
  async (mode) => {
    const { history, request } = setup();
    await history.commit(request);
    expect(history.isDirty()).toBe(true);
    const error = vi.spyOn(console, 'error').mockImplementation(() => {});
    const fail = (name: string) =>
      vi.fn(() => {
        throw new Error(name);
      });
    const onSavedAs = fail('playback');
    const observers = {
      onSavedAs: mode === 'Save As' ? onSavedAs : undefined,
      publishCheckpoint: fail('capture'),
      mcp: fail('MCP'),
      menu: fail('menu'),
      title: vi.fn(),
      complete: fail('completion'),
    };
    const checkpoint = vi.spyOn(history, 'checkpointSave');
    completeProjectSave(history, observers);
    expect(history.isDirty()).toBe(false);
    expect(history.getSaveState()).toBe('saved');
    expect(checkpoint).toHaveBeenCalledOnce();
    if (mode === 'Save As') expect(checkpoint).toHaveBeenCalledBefore(onSavedAs);
    else expect(onSavedAs).not.toHaveBeenCalled();
    for (const notify of [
      observers.publishCheckpoint,
      observers.mcp,
      observers.menu,
      observers.title,
      observers.complete,
    ]) {
      expect(notify).toHaveBeenCalledOnce();
    }
    expect(error).toHaveBeenCalledTimes(mode === 'Save As' ? 5 : 4);
  },
);

it('propagates a failed checkpoint before notifying observers', () => {
  const failure = new Error('checkpoint failed');
  const notify = vi.fn();
  expect(() =>
    completeProjectSave(
      {
        checkpointSave: () => {
          throw failure;
        },
      },
      {
        publishCheckpoint: notify,
        mcp: notify,
        menu: notify,
        title: notify,
        complete: notify,
      },
    ),
  ).toThrow(failure);
  expect(notify).not.toHaveBeenCalled();
});

it.each(['main', 'workbench'] as const)(
  'continues secondary delivery after a %s window failure',
  async (target) => {
    const { history, request, windows, captureSnapshot } = setup(target === 'main');
    const error = vi.spyOn(console, 'error').mockImplementation(() => {});
    captureSnapshot.mockReturnValue({ loaded: true });
    windows[target].mockImplementation(() => {
      throw new Error('unavailable');
    });
    await history.commit(request);
    expect(windows[target]).toHaveBeenCalledOnce();
    expect(windows.effects).toHaveBeenCalledOnce();
    expect(windows.tracks).toHaveBeenCalledOnce();
    expect(windows.captureDocument).not.toHaveBeenCalled();
    expect(error).toHaveBeenCalledOnce();
  },
);

it('does not retry a fallback after it loses the current document', async () => {
  const { history, request, windows } = setup();
  vi.spyOn(console, 'error').mockImplementation(() => {});
  windows.captureDocument.mockReturnValue(null);
  await history.commit(request);
  expect(windows.main).toHaveBeenCalledOnce();
  expect(windows.captureDocument).toHaveBeenCalledOnce();
  expect(windows.effects).not.toHaveBeenCalled();
  expect(windows.tracks).not.toHaveBeenCalled();
});
