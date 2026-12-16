import type { IpcRendererEvent } from 'electron';
import { beforeEach, describe, expect, it, vi } from 'vite-plus/test';
import {
  LIVE_ORCHESTRA_APPLY,
  LIVE_ORCHESTRA_READ,
  LIVE_ORCHESTRA_STATUS,
  type LiveOrchestraApplyRequest,
  type LiveOrchestraApplyResult,
  type LiveOrchestraStatusSnapshot,
} from '../shared/live-orchestra';

const { invoke, on, removeListener, exposeInMainWorld } = vi.hoisted(() => ({
  invoke: vi.fn(),
  on: vi.fn(),
  removeListener: vi.fn(),
  exposeInMainWorld: vi.fn(),
}));
vi.mock('electron', () => ({
  clipboard: {},
  contextBridge: { exposeInMainWorld },
  ipcRenderer: { invoke, on, removeListener },
  webUtils: {},
}));

const owner = { kind: 'arrangement', key: '1' } as const;
const snapshot: LiveOrchestraStatusSnapshot = {
  documentId: 'doc-1',
  generation: '3',
  sequence: '4',
  owners: [
    {
      owner,
      publicId: '1',
      authored: { version: '2', label: 'Version 2' },
      accepted: null,
      pendingCorrelation: null,
      activity: false,
      state: 'audio-off',
    },
  ],
};
const request: LiveOrchestraApplyRequest = {
  documentId: 'doc-1',
  generation: '3',
  owner,
  expectedVersion: '2',
  correlation: 'apply-1',
};
const event = {} as IpcRendererEvent;

interface PreloadBridge {
  getLiveOrchestraStatus: () => Promise<LiveOrchestraStatusSnapshot | null>;
  applyLiveOrchestra: (request: LiveOrchestraApplyRequest) => Promise<LiveOrchestraApplyResult>;
  onLiveOrchestraStatus: (
    callback: (status: LiveOrchestraStatusSnapshot | null) => void,
  ) => () => void;
}

async function loadBridge(): Promise<PreloadBridge> {
  await import('./preload');
  const bridge = exposeInMainWorld.mock.calls.find(([name]) => name === 'blueAPI')?.[1];
  expect(bridge).toBeDefined();
  return bridge;
}

describe('live orchestra preload', () => {
  beforeEach(() => {
    vi.resetModules();
    vi.clearAllMocks();
  });

  it('reads the scoped snapshot and submits a fenced Apply request', async () => {
    const bridge = await loadBridge();
    const accepted = { status: 'accepted', correlation: request.correlation };
    invoke.mockResolvedValueOnce(snapshot).mockResolvedValueOnce(accepted);
    await expect(bridge.getLiveOrchestraStatus()).resolves.toEqual(snapshot);
    await expect(bridge.applyLiveOrchestra(request)).resolves.toEqual(accepted);
    expect(invoke.mock.calls).toEqual([[LIVE_ORCHESTRA_READ], [LIVE_ORCHESTRA_APPLY, request]]);
  });

  it('forwards only valid status and reset values, and removes the exact listener', async () => {
    const bridge = await loadBridge();
    const callback = vi.fn();
    const dispose = bridge.onLiveOrchestraStatus(callback);
    expect(on).toHaveBeenCalledWith(LIVE_ORCHESTRA_STATUS, expect.any(Function));
    const listener = on.mock.calls[0]![1] as (event: IpcRendererEvent, value: unknown) => void;
    listener(event, { ...snapshot, generation: 3 });
    listener(event, snapshot);
    listener(event, null);
    expect(callback.mock.calls).toEqual([[snapshot], [null]]);
    removeListener.mockReturnValueOnce({ internal: true });
    expect(dispose()).toBeUndefined();
    expect(removeListener).toHaveBeenCalledWith(LIVE_ORCHESTRA_STATUS, listener);
  });
});
