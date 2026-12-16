import { BlueData } from '@blue/data';
import type { BrowserWindow, IpcMain } from 'electron';
import { describe, expect, it, vi } from 'vite-plus/test';

import {
  UNIFIED_LIBRARY_GET_SNAPSHOT_CHANNEL,
  UNIFIED_LIBRARY_SET_BSB_CLIPBOARD_CHANNEL,
  UNIFIED_LIBRARY_SET_CLIPBOARD_CHANNEL,
  UNIFIED_LIBRARY_SNAPSHOT_CHANGED_CHANNEL,
  type LibraryInteractionClipboard,
  type MixerSendClipboard,
} from '../../shared/unified-library';
import { registerUnifiedLibraryIpc } from './ipc';
import { UnifiedLibraryProjectAdapter } from './project-adapter';
import { UnifiedLibraryService } from './service';

function clipboardIpc() {
  const handlers = new Map<string, (...args: unknown[]) => unknown>();
  const ipcMain = {
    handle: (channel: string, handler: (...args: unknown[]) => unknown) => {
      handlers.set(channel, handler);
    },
    removeHandler: (channel: string) => {
      handlers.delete(channel);
    },
  } as unknown as IpcMain;
  const data = new BlueData();
  let sessionId = 1;
  const service = new UnifiedLibraryService(
    ':memory:',
    undefined,
    new UnifiedLibraryProjectAdapter(() => ({ data, sessionId, commit: () => 0 })),
  );
  service.publishProjectChanged();
  const windows = [vi.fn(), vi.fn()];
  const unregister = registerUnifiedLibraryIpc({
    ipcMain,
    service,
    getWindows: () =>
      windows.map(
        (send) =>
          ({
            isDestroyed: () => false,
            webContents: { isDestroyed: () => false, send },
          }) as unknown as BrowserWindow,
      ),
  });
  return {
    handlers,
    service,
    windows,
    unregister,
    switchProject: () => {
      sessionId += 1;
      service.publishProjectChanged();
    },
  };
}

describe('Unified Library clipboard IPC', () => {
  it('broadcasts Send and Effect replacements to both windows and clears Sends on project switch', () => {
    const { handlers, windows, unregister, switchProject } = clipboardIpc();
    const setClipboard = handlers.get(UNIFIED_LIBRARY_SET_CLIPBOARD_CHANNEL)!;
    const getSnapshot = handlers.get(UNIFIED_LIBRARY_GET_SNAPSHOT_CHANNEL)!;
    const effect: LibraryInteractionClipboard = {
      operation: 'copy',
      source: { kind: 'userNode', libraryType: 'effect', nodeId: 'echo', revision: 1 },
      capturedAt: 1,
    };
    const send: MixerSendClipboard = {
      kind: 'mixerSend',
      projectSessionId: 1,
      entry: {
        kind: 'send',
        entryId: 'tap',
        targetChannelId: 'room',
        sendChannel: 'Room',
        level: 0.5,
        enabled: true,
      },
    };
    const assertClipboard = (
      clipboard: LibraryInteractionClipboard | MixerSendClipboard | null,
    ) => {
      expect(getSnapshot()).toMatchObject({ clipboard });
      for (const window of windows) {
        const broadcasts = window.mock.calls.filter(
          ([channel]) => channel === UNIFIED_LIBRARY_SNAPSHOT_CHANGED_CHANNEL,
        );
        expect(broadcasts.at(-1)?.[1]).toMatchObject({ clipboard });
      }
    };

    try {
      expect(setClipboard({}, effect)).toBe(true);
      assertClipboard(effect);
      for (const level of [NaN, -0.01, 1.01]) {
        expect(setClipboard({}, { ...send, entry: { ...send.entry, level } })).toBe(false);
      }
      assertClipboard(effect);
      expect(setClipboard({}, send)).toBe(true);
      assertClipboard(send);
      expect(setClipboard({}, effect)).toBe(true);
      assertClipboard(effect);
      expect(setClipboard({}, send)).toBe(true);
      switchProject();
      assertClipboard(null);
      expect(setClipboard({}, send)).toBe(false);
      assertClipboard(null);
    } finally {
      unregister();
    }
  });

  it('accepts validated BSB buffers, rejects malformed payloads, and unregisters', () => {
    const { handlers, service, unregister } = clipboardIpc();
    const handler = handlers.get(UNIFIED_LIBRARY_SET_BSB_CLIPBOARD_CHANNEL)!;
    const clipboard = {
      originX: 10,
      originY: 20,
      widgets: [
        {
          id: 'slider-1',
          type: 'BSBHSlider',
          objectName: 'amp',
          x: 10,
          y: 20,
          width: 120,
          height: 24,
          value: 0.5,
          minimum: 0,
          maximum: 1,
          editable: true,
          properties: {},
        },
      ],
    };

    expect(handler({}, clipboard)).toBe(true);
    expect(service.getSnapshot().bsbClipboard).toEqual(clipboard);
    expect(handler({}, { ...clipboard, originX: Number.NaN })).toBe(false);
    expect(service.getSnapshot().bsbClipboard).toEqual(clipboard);

    unregister();
    expect(handlers.has(UNIFIED_LIBRARY_SET_BSB_CLIPBOARD_CHANNEL)).toBe(false);
  });
});
