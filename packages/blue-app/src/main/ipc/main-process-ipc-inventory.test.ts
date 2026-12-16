import { readFile } from 'node:fs/promises';
import path from 'node:path';
import { describe, expect, it, vi } from 'vite-plus/test';
import type { IpcMain } from 'electron';
import { APPLICATION_IPC_CHANNELS } from './application-ipc';
import { registerMainProcessDomainIpc } from './main-process-domain-ipc';
import { PLAYBACK_RUNTIME_IPC_CHANNELS } from './playback-runtime-ipc';
import { PROJECT_ARTIFACTS_IPC_CHANNELS } from './project-artifacts-ipc';
import {
  PROJECT_DOCUMENT_IPC_CHANNELS,
  PROJECT_DOCUMENT_LISTENER_CHANNELS,
} from './project-document-ipc';
import { PROJECT_LIFECYCLE_IPC_CHANNELS } from './project-lifecycle-ipc';
import { CODE_REPOSITORY_IPC_CHANNELS, registerCodeRepositoryIpc } from '../code-repository/ipc';
import type { CodeRepositoryService } from '../code-repository/service';
import { MIDI_INPUT_IPC_CHANNELS, MidiInputCoordinator } from '../midi-input-coordinator';
import { createDefaultProgramSettings } from '../../shared/program-settings';
import { UNIFIED_LIBRARY_IPC_CHANNELS, registerUnifiedLibraryIpc } from '../unified-library/ipc';
import type { UnifiedLibraryService } from '../unified-library/service';
import { BLUESHARE_IPC_CHANNELS, registerBlueShareIpc } from '../blueshare/ipc';
import { BlueShareService } from '../blueshare/service';
import {
  disposeWorkbenchWindowHost,
  initWorkbenchWindowHost,
  registerFloatingWindow,
  registerMainWindow,
  someLiveWorkbenchWebContents,
  WORKBENCH_WINDOW_IPC_CHANNELS,
} from '../workbench-window-host';

vi.mock('electron', () => ({
  BrowserWindow: {
    fromWebContents: vi.fn(() => null),
    getAllWindows: vi.fn(() => []),
  },
  dialog: {
    showOpenDialog: vi.fn(),
    showSaveDialog: vi.fn(),
  },
  ipcMain: {},
}));

import type { IpcMainEventListener, IpcMainInvokeHandler, IpcMainLike } from './ipc-registration';

interface RegistrationRecord {
  mode: 'handle' | 'on';
  channelExpression: string;
}

async function registrations(
  fileName: string,
  receiver: 'ipcMain' | 'ipcRegistration' | 'scope',
): Promise<RegistrationRecord[]> {
  const source = await readFile(path.join(__dirname, '..', fileName), 'utf8');
  const records: RegistrationRecord[] = [];
  const pattern = new RegExp(`${receiver}\\.(handle|on)\\(\\s*([^,\\n)]+)`, 'g');
  for (const match of source.matchAll(pattern)) {
    records.push({
      mode: match[1] as RegistrationRecord['mode'],
      channelExpression: match[2].trim(),
    });
  }
  return records;
}

class CapturingIpcMain implements IpcMainLike {
  readonly handlers = new Map<string, IpcMainInvokeHandler>();
  readonly listeners = new Map<string, IpcMainEventListener>();
  readonly registrations: string[] = [];
  readonly removals: string[] = [];
  failOnChannel: string | null = null;

  handle(channel: string, listener: IpcMainInvokeHandler): void {
    if (channel === this.failOnChannel) throw new Error(`failed:${channel}`);
    if (this.handlers.has(channel) || this.listeners.has(channel))
      throw new Error(`duplicate:${channel}`);
    this.handlers.set(channel, listener);
    this.registrations.push(`handle:${channel}`);
  }

  on(channel: string, listener: IpcMainEventListener): void {
    if (channel === this.failOnChannel) throw new Error(`failed:${channel}`);
    if (this.handlers.has(channel) || this.listeners.has(channel))
      throw new Error(`duplicate:${channel}`);
    this.listeners.set(channel, listener);
    this.registrations.push(`on:${channel}`);
  }

  removeHandler(channel: string): void {
    this.handlers.delete(channel);
    this.removals.push(`handle:${channel}`);
  }

  removeListener(channel: string, listener: IpcMainEventListener): void {
    if (this.listeners.get(channel) === listener) this.listeners.delete(channel);
    this.removals.push(`on:${channel}`);
  }
}

function createUnifiedLibraryService(): UnifiedLibraryService {
  return {
    getSnapshot: vi.fn(() => ({ owner: 'unified-library' })),
    onSnapshot: vi.fn(() => () => undefined),
    onChanged: vi.fn(() => () => undefined),
    onContext: vi.fn(() => () => undefined),
    onEditorSession: vi.fn(() => () => undefined),
  } as unknown as UnifiedLibraryService;
}

function createCodeRepositoryService(): CodeRepositoryService {
  return {
    getStatus: vi.fn(() => ({ owner: 'code-repository' })),
    onChanged: vi.fn(() => () => undefined),
  } as unknown as CodeRepositoryService;
}

const DOMAIN_CHANNELS = [
  ...PROJECT_LIFECYCLE_IPC_CHANNELS,
  ...PLAYBACK_RUNTIME_IPC_CHANNELS,
  ...PROJECT_ARTIFACTS_IPC_CHANNELS,
  ...APPLICATION_IPC_CHANNELS,
  ...PROJECT_DOCUMENT_IPC_CHANNELS,
  ...PROJECT_DOCUMENT_LISTENER_CHANNELS,
] as const;

function expectedProcessWideRegistrations(
  collected: ReturnType<typeof collectedDomainHandlers>,
): string[] {
  return [
    ...DOMAIN_CHANNELS.map((channel) =>
      collected.listeners.has(channel) ? `on:${channel}` : `handle:${channel}`,
    ),
    ...WORKBENCH_WINDOW_IPC_CHANNELS.map((channel, index) =>
      index === 1 ? `on:${channel}` : `handle:${channel}`,
    ),
    ...MIDI_INPUT_IPC_CHANNELS.map((channel, index) =>
      index === 1 || index === 2 ? `on:${channel}` : `handle:${channel}`,
    ),
    ...UNIFIED_LIBRARY_IPC_CHANNELS.map((channel) => `handle:${channel}`),
    ...BLUESHARE_IPC_CHANNELS.map((channel) => `handle:${channel}`),
    ...CODE_REPOSITORY_IPC_CHANNELS.map((channel) => `handle:${channel}`),
  ];
}

function registerProcessWideIpc(ipcMain: CapturingIpcMain): () => void {
  const disposers: Array<() => void> = [];
  try {
    disposers.push(registerMainProcessDomainIpc({ ipcMain, ...collectedDomainHandlers() }));

    initWorkbenchWindowHost(ipcMain);
    disposers.push(disposeWorkbenchWindowHost);

    const midi = new MidiInputCoordinator({
      ipcMain,
      getProgramSettings: () => createDefaultProgramSettings('darwin'),
      isPrimaryWebContents: () => true,
      isApplicationWebContents: () => true,
    });
    midi.registerIpcHandlers();
    disposers.push(() => midi.disposeIpcHandlers());

    disposers.push(
      registerUnifiedLibraryIpc({
        ipcMain: ipcMain as unknown as IpcMain,
        service: createUnifiedLibraryService(),
        getWindows: () => [],
      }),
    );
    disposers.push(
      registerBlueShareIpc({
        ipcMain: ipcMain as unknown as IpcMain,
        service: new BlueShareService(),
        getWindows: () => [],
      }),
    );
    disposers.push(
      registerCodeRepositoryIpc({
        ipcMain: ipcMain as unknown as IpcMain,
        service: createCodeRepositoryService(),
        getWindows: () => [],
      }),
    );
  } catch (error) {
    for (const dispose of disposers.slice().reverse()) {
      try {
        dispose();
      } catch {
        // Preserve the initiating registration failure.
      }
    }
    throw error;
  }

  let disposed = false;
  return () => {
    if (disposed) return;
    disposed = true;
    for (const dispose of disposers.slice().reverse()) dispose();
  };
}

function collectedDomainHandlers(): {
  handlers: Map<string, IpcMainInvokeHandler>;
  listeners: Map<string, IpcMainEventListener>;
} {
  const listeners = new Map<string, IpcMainEventListener>();
  const handlers = new Map<string, IpcMainInvokeHandler>();
  for (const channel of DOMAIN_CHANNELS) {
    if (
      channel === 'sync-audition-score-object-availability' ||
      channel === 'sync-follow-playback-state' ||
      channel === 'settings:close-response' ||
      channel === 'clips:native-file-drop' ||
      channel === 'project-history:availability'
    ) {
      listeners.set(channel, () => undefined);
    } else {
      handlers.set(channel, (...args: unknown[]) => ({ channel, args }));
    }
  }
  return { handlers, listeners };
}

it('visits live main and floating workbench contents and excludes closed windows', () => {
  function window(id: number) {
    return {
      id,
      on: vi.fn(),
      isDestroyed: vi.fn(() => false),
      webContents: { once: vi.fn(), isDestroyed: vi.fn(() => false) },
    };
  }
  const main = window(1);
  const floating = window(2);
  const closedWindow = window(3);
  const closedContents = window(4);
  const unregistered = window(5);

  try {
    registerMainWindow(main as never);
    registerFloatingWindow(floating as never);
    registerFloatingWindow(closedWindow as never);
    registerFloatingWindow(closedContents as never);
    closedWindow.isDestroyed.mockReturnValue(true);
    closedContents.webContents.isDestroyed.mockReturnValue(true);

    const findFloating = vi.fn((contents: unknown) => contents === floating.webContents);
    expect(someLiveWorkbenchWebContents(findFloating)).toBe(true);
    expect(findFloating.mock.calls).toEqual([[main.webContents], [floating.webContents]]);
    const findUnregistered = vi.fn((contents: unknown) => contents === unregistered.webContents);
    expect(someLiveWorkbenchWebContents(findUnregistered)).toBe(false);
    expect(findUnregistered.mock.calls).toEqual([[main.webContents], [floating.webContents]]);
  } finally {
    disposeWorkbenchWindowHost();
  }
});

describe('main-process IPC inventory oracle', () => {
  it('executes the full 232-endpoint composition in startup order with exact teardown', async () => {
    const ipcMain = new CapturingIpcMain();
    const collected = collectedDomainHandlers();
    const expected = expectedProcessWideRegistrations(collected);
    const dispose = registerProcessWideIpc(ipcMain);

    try {
      expect(ipcMain.registrations).toEqual(expected);
      expect(ipcMain.registrations).toHaveLength(232);
      expect(new Set(ipcMain.registrations).size).toBe(232);
      expect(ipcMain.handlers.size).toBe(224);
      expect(ipcMain.handlers.has('clips:playback')).toBe(true);
      expect(ipcMain.handlers.has('clips:import-audio-file')).toBe(true);
      expect(ipcMain.handlers.has('edit-audio-clip-media')).toBe(true);
      expect(ipcMain.handlers.has('clips:read-playback')).toBe(true);
      expect(ipcMain.handlers.has('project-audio:read')).toBe(true);
      expect(ipcMain.handlers.has('blue-live:get-status')).toBe(false);
      expect(ipcMain.handlers.has('project-audio:intent')).toBe(true);
      expect(ipcMain.handlers.has('project-audio:audition')).toBe(true);
      expect(ipcMain.handlers.has('project-audio:machine-apply')).toBe(true);
      expect(ipcMain.handlers.has('live-orchestra:read')).toBe(true);
      expect(ipcMain.handlers.has('live-orchestra:apply')).toBe(true);
      expect(ipcMain.handlers.has('show-track-instrument-csound-output')).toBe(true);
      expect(ipcMain.handlers.has('send-mixer-realtime-send-update')).toBe(true);
      expect(ipcMain.handlers.has('clips:read-eligibility')).toBe(true);
      expect(ipcMain.handlers.has('clips:cancel-eligibility')).toBe(true);
      expect(ipcMain.listeners.has('clips:native-file-drop')).toBe(true);
      expect(ipcMain.listeners.size).toBe(8);

      expect(ipcMain.handlers.get('open-file')?.({ sender: {} })).toEqual({
        channel: 'open-file',
        args: [{ sender: {} }],
      });
      expect(ipcMain.handlers.get(WORKBENCH_WINDOW_IPC_CHANNELS[4])?.({}, {})).toEqual({
        docked: false,
      });
      await expect(
        ipcMain.handlers.get(MIDI_INPUT_IPC_CHANNELS[3])?.({ sender: {} }),
      ).resolves.toBeNull();
      expect(ipcMain.handlers.get(UNIFIED_LIBRARY_IPC_CHANNELS[0])?.({})).toEqual({
        owner: 'unified-library',
      });
      await expect(ipcMain.handlers.get(CODE_REPOSITORY_IPC_CHANNELS[1])?.({})).resolves.toEqual({
        owner: 'code-repository',
      });
      expect(ipcMain.handlers.get(BLUESHARE_IPC_CHANNELS[0])?.({ sender: {} })).toBeDefined();
    } finally {
      dispose();
    }
    dispose();
    expect(ipcMain.removals).toEqual(expected.slice().reverse());
    expect(ipcMain.handlers.size).toBe(0);
    expect(ipcMain.listeners.size).toBe(0);
  });

  it('rolls completed registrars back when an existing registrar fails partway', () => {
    const ipcMain = new CapturingIpcMain();
    ipcMain.failOnChannel = UNIFIED_LIBRARY_IPC_CHANNELS[8];

    expect(() => registerProcessWideIpc(ipcMain)).toThrow(
      `failed:${UNIFIED_LIBRARY_IPC_CHANNELS[8]}`,
    );
    expect(ipcMain.removals).toEqual(ipcMain.registrations.slice().reverse());
    expect(ipcMain.handlers.size).toBe(0);
    expect(ipcMain.listeners.size).toBe(0);
  });

  it('executes all 151 domain registrations in startup order and tears them down exactly', () => {
    const ipcMain = new CapturingIpcMain();
    const collected = collectedDomainHandlers();
    const dispose = registerMainProcessDomainIpc({ ipcMain, ...collected });

    expect(ipcMain.registrations).toEqual(
      DOMAIN_CHANNELS.map((channel) =>
        collected.listeners.has(channel) ? `on:${channel}` : `handle:${channel}`,
      ),
    );
    expect(ipcMain.handlers.size).toBe(146);
    expect(ipcMain.listeners.size).toBe(5);

    dispose();
    dispose();
    expect(ipcMain.removals).toEqual(ipcMain.registrations.slice().reverse());
    expect(ipcMain.handlers.size).toBe(0);
    expect(ipcMain.listeners.size).toBe(0);
  });

  it('rolls the process-wide domain transaction back in reverse order on partial failure', () => {
    const ipcMain = new CapturingIpcMain();
    const collected = collectedDomainHandlers();
    ipcMain.failOnChannel = 'blue-live:all-notes-off';

    expect(() => registerMainProcessDomainIpc({ ipcMain, ...collected })).toThrow(
      'failed:blue-live:all-notes-off',
    );
    expect(ipcMain.removals).toEqual(ipcMain.registrations.slice().reverse());
    expect(ipcMain.handlers.size).toBe(0);
    expect(ipcMain.listeners.size).toBe(0);
  });

  it('captures the current 232 inbound endpoint surface and registration modes', async () => {
    const directMain = await registrations('main.ts', 'ipcMain');
    const collected = await registrations('main.ts', 'ipcRegistration');
    const unified = await registrations('unified-library/ipc.ts', 'scope');
    const code = await registrations('code-repository/ipc.ts', 'scope');
    const blueshare = await registrations('blueshare/ipc.ts', 'scope');
    const workbench = await registrations('workbench-window-host.ts', 'scope');
    const midi = await registrations('midi-input-coordinator.ts', 'scope');

    const collectedInvoke = collected.filter((entry) => entry.mode === 'handle');
    const collectedListeners = collected.filter((entry) => entry.mode === 'on');
    const collectedExpandedCount =
      collectedInvoke.reduce(
        (count, entry) => count + (entry.channelExpression === 'channel' ? 3 : 1),
        0,
      ) + collectedListeners.length;
    const existing = [...unified, ...code, ...blueshare, ...workbench, ...midi];
    const domainChannels = DOMAIN_CHANNELS;

    expect(directMain).toHaveLength(0);
    expect(collected).toHaveLength(149);
    expect(collectedInvoke).toHaveLength(144);
    expect(collectedListeners).toHaveLength(5);
    expect(collectedExpandedCount).toBe(151);
    expect(domainChannels).toHaveLength(151);
    expect(new Set(domainChannels).size).toBe(151);
    expect(unified).toHaveLength(44);
    expect(code).toHaveLength(11);
    expect(blueshare).toHaveLength(16);
    expect(workbench).toHaveLength(5);
    expect(midi).toHaveLength(5);
    expect(existing).toHaveLength(81);
    expect(domainChannels.length + existing.length).toBe(232);
  });

  it('keeps registration expressions unique by mode', async () => {
    const sources = await Promise.all([
      registrations('main.ts', 'ipcRegistration'),
      registrations('unified-library/ipc.ts', 'scope'),
      registrations('code-repository/ipc.ts', 'scope'),
      registrations('blueshare/ipc.ts', 'scope'),
      registrations('workbench-window-host.ts', 'scope'),
      registrations('midi-input-coordinator.ts', 'scope'),
    ]);
    const records = sources.flat();
    const keys = records.map((entry) => `${entry.mode}:${entry.channelExpression}`);

    // The one score-object loop is the only intentionally repeated/dynamic
    // source expression; its three concrete channels are counted explicitly
    // by the first oracle.
    expect(new Set(keys).size).toBe(keys.length);
    expect(records.filter((entry) => entry.mode === 'on')).toHaveLength(8);
  });

  it('keeps the direct main-process registrations in the pre-ready source region', async () => {
    const source = await readFile(path.join(__dirname, '..', 'main.ts'), 'utf8');
    const firstWhenReady = source.indexOf('const applicationReadyPromise');
    expect(firstWhenReady).toBeGreaterThan(0);
    expect([...source.matchAll(/ipcMain\.(handle|on)\(/g)]).toHaveLength(0);
    expect(
      [...source.matchAll(/ipcRegistration\.(handle|on)\(/g)].every(
        (match) => match.index! < firstWhenReady,
      ),
    ).toBe(true);
    expect(source).not.toContain('ipcMain.removeAllListeners');
  });
});
