import { afterEach, beforeEach, describe, expect, it, vi } from 'vite-plus/test';
import {
  broadcastProjectDocumentUpdateToTrackInstrumentWindows,
  broadcastTrackOrchestraStatus,
  trackOrchestraBinding,
  closeTrackInstrumentEditorWindows,
  closeTrackInstrumentEditorWindowsForGroup,
  closeTrackInstrumentEditorWindowsForTrack,
  focusTrackInstrumentEditorWindow,
  getOpenTrackInstrumentTargets,
  hasOpenTrackInstrumentWindows,
  isTrackInstrumentEditorWebContents,
  lowerTrackInstrumentEditorWindow,
  openTrackInstrumentEditorWindow,
} from './track-instrument-editor-window-manager';
import { PROJECT_DOCUMENT_UPDATED_CHANNEL } from '../shared/workbench-window-contract';

const electronMock = vi.hoisted(() => {
  const instances: MockBrowserWindow[] = [];

  class MockBrowserWindow {
    readonly options: Record<string, unknown>;
    readonly eventHandlers = new Map<string, (...args: unknown[]) => void>();
    readonly webContents = {
      send: vi.fn(),
      on: vi.fn((event: string, handler: (...args: unknown[]) => void) => {
        this.eventHandlers.set(`webContents:${event}`, handler);
        return this.webContents;
      }),
      once: vi.fn((event: string, handler: (...args: unknown[]) => void) => {
        this.eventHandlers.set(`webContents:${event}`, handler);
        return this.webContents;
      }),
    };
    destroyed = false;
    parent: unknown;
    focus = vi.fn(() => this.emit('focus'));
    show = vi.fn();
    hide = vi.fn();
    restore = vi.fn();
    setAlwaysOnTop = vi.fn();
    getParentWindow = vi.fn(() => this.parent);
    setParentWindow = vi.fn((parent: unknown) => {
      this.parent = parent;
    });
    loadURL = vi.fn();
    isDestroyed = vi.fn(() => this.destroyed);
    isMaximized = vi.fn(() => false);
    isFullScreen = vi.fn(() => false);
    isMinimized = vi.fn(() => false);
    getBounds = vi.fn(() => ({ x: 100, y: 100, width: 1000, height: 760 }));
    getNormalBounds = vi.fn(() => ({ x: 100, y: 100, width: 1000, height: 760 }));
    setBounds = vi.fn();
    on = vi.fn((event: string, handler: (...args: unknown[]) => void) => {
      this.eventHandlers.set(event, handler);
      return this;
    });
    once = vi.fn((event: string, handler: (...args: unknown[]) => void) => {
      this.eventHandlers.set(event, handler);
      return this;
    });
    removeListener = vi.fn();
    close = vi.fn(() => {
      this.destroyed = true;
      this.emit('closed');
    });

    emit(event: string, ...args: unknown[]): void {
      this.eventHandlers.get(event)?.(...args);
    }

    emitWebContents(event: string, ...args: unknown[]): void {
      this.eventHandlers.get(`webContents:${event}`)?.(...args);
    }

    constructor(options: Record<string, unknown>) {
      this.options = options;
      this.parent = options.parent ?? null;
      instances.push(this);
    }
  }

  return { instances, MockBrowserWindow };
});

vi.mock('electron', () => ({
  app: { getPath: () => '/tmp' },
  BrowserWindow: electronMock.MockBrowserWindow,
  screen: {
    getAllDisplays: () => [
      {
        bounds: { x: 0, y: 0, width: 1920, height: 1080 },
        workArea: { x: 0, y: 0, width: 1920, height: 1080 },
      },
    ],
  },
}));

describe('Track instrument editor window manager', () => {
  beforeEach(() => {
    electronMock.instances.length = 0;
    process.env.VITE_DEV_SERVER_URL = 'http://localhost:5173/';
  });

  afterEach(() => {
    closeTrackInstrumentEditorWindows();
    delete process.env.VITE_DEV_SERVER_URL;
    vi.clearAllMocks();
  });

  it('scopes Orchestra status and commands to the original Track incarnation', () => {
    const mainWindow = { isDestroyed: vi.fn(() => false) } as never;
    const request = {
      track: {
        rootGroupId: 'group-1',
        trackId: 'track-1',
        projectSessionId: 3,
        projectRevision: 4,
      },
    };
    const editor = openTrackInstrumentEditorWindow(mainWindow, request, { orchestraKey: '1:2' })!;
    const owner = { kind: 'track', key: '1:2' } as const;
    expect(trackOrchestraBinding(editor.webContents, () => '1:2')).toEqual(owner);
    expect(trackOrchestraBinding(editor.webContents, () => '1:3')).toBeNull();
    const status = {
      documentId: 'doc',
      sequence: '3',
      generation: '1',
      owners: [owner, { kind: 'arrangement' as const, key: '4' }].map((owner) => ({
        owner,
        publicId: '1',
        state: 'current' as const,
        activity: false,
        authored: { version: '1', label: 'v1' },
        accepted: null,
        pendingCorrelation: null,
      })),
    } as const;
    broadcastTrackOrchestraStatus(status, () => '1:2');
    expect(editor.webContents.send).toHaveBeenLastCalledWith('live-orchestra:status', {
      ...status,
      owners: [status.owners[0]],
    });
    broadcastTrackOrchestraStatus(status, () => '1:3');
    expect(editor.webContents.send).toHaveBeenLastCalledWith('live-orchestra:status', null);
    closeTrackInstrumentEditorWindows();
    expect(trackOrchestraBinding(editor.webContents, () => '1:2')).toBeNull();
  });

  it('reuses one floating native window per stable Track target and broadcasts updates', () => {
    const mainWindow = { isDestroyed: vi.fn(() => false) } as never;
    const request = {
      track: {
        rootGroupId: 'group-1',
        trackId: 'track-1',
        projectSessionId: 3,
        projectRevision: 4,
      },
    };

    const first = openTrackInstrumentEditorWindow(mainWindow, request);
    const second = openTrackInstrumentEditorWindow(mainWindow, request);

    expect(first).toBe(second);
    expect(electronMock.instances).toHaveLength(1);
    expect(electronMock.instances[0]!.options.parent).toBe(mainWindow);
    expect(electronMock.instances[0]!.options.backgroundColor).toBe('#1a1a2e');
    expect(electronMock.instances[0]!.options.frame).toBe(true);
    expect(electronMock.instances[0]!.options.modal).toBe(false);
    expect(electronMock.instances[0]!.options.show).toBe(false);
    expect(electronMock.instances[0]!.options.alwaysOnTop).toBe(true);
    expect(String(electronMock.instances[0]!.loadURL.mock.calls[0]?.[0])).toContain(
      'rootGroupId=group-1',
    );
    expect(electronMock.instances[0]!.focus).toHaveBeenCalledTimes(1);

    const event = { sessionId: 3, revision: 5, snapshot: {} } as never;
    broadcastProjectDocumentUpdateToTrackInstrumentWindows(event);
    expect(electronMock.instances[0]!.webContents.send).toHaveBeenCalledWith(
      PROJECT_DOCUMENT_UPDATED_CHANNEL,
      event,
    );
  });

  it('keeps the editor visible while Output has focus and restores its child window on return', () => {
    const mainWindow = { isDestroyed: vi.fn(() => false) } as never;
    const request = {
      track: {
        rootGroupId: 'group-1',
        trackId: 'track-1',
        projectSessionId: 3,
        projectRevision: 4,
      },
    };
    const { webContents } = openTrackInstrumentEditorWindow(mainWindow, request)!;
    const editor = electronMock.instances[0]!;
    expect(lowerTrackInstrumentEditorWindow({} as never, request)).toBe(false);
    expect(editor.setParentWindow).not.toHaveBeenCalled();

    expect(lowerTrackInstrumentEditorWindow(webContents, request)).toBe(true);
    expect(editor.setAlwaysOnTop).toHaveBeenLastCalledWith(false);
    expect(editor.getParentWindow()).toBeNull();
    expect(editor.hide).not.toHaveBeenCalled();
    expect(editor.close).not.toHaveBeenCalled();
    expect(lowerTrackInstrumentEditorWindow(webContents, request)).toBe(true);
    expect(editor.setParentWindow).toHaveBeenCalledExactlyOnceWith(null);

    editor.emit('focus');
    expect(editor.getParentWindow()).toBe(mainWindow);
    expect(editor.setAlwaysOnTop).toHaveBeenLastCalledWith(true);
    editor.emit('focus');
    expect(editor.setParentWindow).toHaveBeenCalledTimes(2);

    lowerTrackInstrumentEditorWindow(webContents, request);
    editor.isMinimized.mockReturnValue(true);
    expect(focusTrackInstrumentEditorWindow(request)).toBe(true);
    expect(editor.restore).toHaveBeenCalledOnce();
    expect(editor.focus).toHaveBeenCalledOnce();
    expect(editor.getParentWindow()).toBe(mainWindow);
  });

  it('does not restore a demoted editor to a closed parent or after editor cleanup', () => {
    const mainWindow = { isDestroyed: vi.fn(() => false) };
    const request = {
      track: {
        rootGroupId: 'group-1',
        trackId: 'track-1',
        projectSessionId: 3,
        projectRevision: 4,
      },
    };
    const { webContents } = openTrackInstrumentEditorWindow(mainWindow as never, request)!;
    const editor = electronMock.instances[0]!;
    lowerTrackInstrumentEditorWindow(webContents, request);
    mainWindow.isDestroyed.mockReturnValue(true);
    editor.emit('focus');
    expect(editor.setParentWindow).toHaveBeenCalledExactlyOnceWith(null);

    closeTrackInstrumentEditorWindows();
    expect(editor.close).toHaveBeenCalledOnce();
    editor.emit('focus');
    expect(editor.setParentWindow).toHaveBeenCalledExactlyOnceWith(null);
    expect(focusTrackInstrumentEditorWindow(request)).toBe(false);
    expect(lowerTrackInstrumentEditorWindow(webContents, request)).toBe(false);
  });

  it('remembers bounds for the same track and forgets them on instrument replacement', () => {
    const mainWindow = { isDestroyed: vi.fn(() => false) } as never;
    const open = (trackId: string) => {
      openTrackInstrumentEditorWindow(mainWindow, {
        track: { rootGroupId: 'group', trackId, projectSessionId: 1, projectRevision: 1 },
      });
      return electronMock.instances.at(-1)!;
    };

    const first = open('first');
    const bounds = { x: 210, y: 90, width: 750, height: 620 };
    first.getBounds.mockReturnValue(bounds);
    first.emit('close');
    first.close();

    expect(open('second').setBounds).not.toHaveBeenCalled();
    expect(open('first').setBounds).toHaveBeenCalledWith(bounds);
    closeTrackInstrumentEditorWindowsForTrack('group', 'first');
    expect(open('first').setBounds).not.toHaveBeenCalled();
  });

  it('closes every editor attached to a removed Track group', () => {
    const mainWindow = { isDestroyed: vi.fn(() => false) } as never;
    const fence = { projectSessionId: 3, projectRevision: 4 };
    openTrackInstrumentEditorWindow(mainWindow, {
      track: { rootGroupId: 'group-1', trackId: 'track-1', ...fence },
    });
    openTrackInstrumentEditorWindow(mainWindow, {
      track: { rootGroupId: 'group-1', trackId: 'track-2', ...fence },
    });
    openTrackInstrumentEditorWindow(mainWindow, {
      track: { rootGroupId: 'group-2', trackId: 'track-1', ...fence },
    });

    closeTrackInstrumentEditorWindowsForGroup('group-1');

    expect(electronMock.instances[0]!.close).toHaveBeenCalledTimes(1);
    expect(electronMock.instances[1]!.close).toHaveBeenCalledTimes(1);
    expect(electronMock.instances[2]!.close).not.toHaveBeenCalled();
  });

  it('does not reuse an editor target across project sessions', () => {
    const mainWindow = { isDestroyed: vi.fn(() => false) } as never;
    const target = { rootGroupId: 'group-1', trackId: 'track-1', projectRevision: 4 };

    openTrackInstrumentEditorWindow(mainWindow, {
      track: { ...target, projectSessionId: 3 },
    });
    openTrackInstrumentEditorWindow(mainWindow, {
      track: { ...target, projectSessionId: 5 },
    });

    expect(electronMock.instances).toHaveLength(2);
  });

  it('authorizes only active Track editor web contents', () => {
    const mainWindow = { isDestroyed: vi.fn(() => false) } as never;
    openTrackInstrumentEditorWindow(mainWindow, {
      track: {
        rootGroupId: 'group-1',
        trackId: 'track-1',
        projectSessionId: 3,
        projectRevision: 4,
      },
    });

    expect(
      isTrackInstrumentEditorWebContents(electronMock.instances[0]!.webContents as never, {
        track: {
          rootGroupId: 'group-1',
          trackId: 'track-1',
          projectSessionId: 3,
          projectRevision: 4,
        },
      }),
    ).toBe(true);
    expect(
      isTrackInstrumentEditorWebContents(electronMock.instances[0]!.webContents as never, {
        track: {
          rootGroupId: 'group-2',
          trackId: 'track-1',
          projectSessionId: 3,
          projectRevision: 4,
        },
      }),
    ).toBe(false);
  });

  it('tracks open targets and scopes broadcasts down to the matching track and projectUdos', () => {
    const mainWindow = { isDestroyed: vi.fn(() => false) } as never;
    expect(hasOpenTrackInstrumentWindows()).toBe(false);
    expect(getOpenTrackInstrumentTargets()).toEqual([]);

    openTrackInstrumentEditorWindow(mainWindow, {
      track: {
        rootGroupId: 'group-1',
        trackId: 'track-2',
        projectSessionId: 3,
        projectRevision: 4,
      },
    });
    expect(hasOpenTrackInstrumentWindows()).toBe(true);
    expect(getOpenTrackInstrumentTargets()).toEqual([
      { rootGroupId: 'group-1', trackId: 'track-2' },
    ]);

    const projectUdos = [{ name: 'U1' }];
    broadcastProjectDocumentUpdateToTrackInstrumentWindows({
      sessionId: 3,
      revision: 8,
      snapshot: {
        projectUdos,
        mixer: { enabled: true },
        score: {
          layerGroups: [
            {
              groupId: 'group-1',
              groupType: 'track',
              layers: [
                { layerId: 'track-1', instrument: { name: 'Ignored' } },
                { layerId: 'track-2', instrument: { name: 'Target' } },
              ],
            },
            { groupId: 'group-other', groupType: 'track', layers: [] },
          ],
        },
      },
    } as never);

    expect(electronMock.instances[0]!.webContents.send).toHaveBeenCalledWith(
      PROJECT_DOCUMENT_UPDATED_CHANNEL,
      expect.objectContaining({
        snapshot: {
          projectUdos,
          score: {
            layerGroups: [
              {
                groupId: 'group-1',
                groupType: 'track',
                layers: [{ layerId: 'track-2', instrument: { name: 'Target' } }],
              },
            ],
          },
        },
      }),
    );
  });
});
