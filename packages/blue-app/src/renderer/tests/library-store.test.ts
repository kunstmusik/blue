// @vitest-environment jsdom

import { GenericScore, Instance, SoundObjectLibrary } from '@blue/data';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vite-plus/test';
import type {
  BrowseLibraryRequest,
  CapturableLibraryTransferSource,
  LibraryBrowseNode,
  LibraryChangedEvent,
  LibraryInteractionClipboard,
  LibraryServiceSnapshot,
  MixerSendClipboard,
  SearchLibrariesRequest,
  SharedLibraryClipboard,
} from '../../shared/unified-library';
import { getLibraryTransferSourceType } from '../../shared/unified-library';
import { clipboardSaveRefs } from '../../shared/project-editor/sound-object-clipboard';
import {
  clipLibraryPasteDisabled,
  clipboardLinksProjectDefinition,
} from '../components/workbench/panels/clips/clip-clipboard';
import { useScoreSelectionStore } from '../stores/score-selection-store';
import { useSoundObjectClipboardIntent } from '../stores/sound-object-clipboard-intent';
import { useLibraryStore } from '../stores/library-store';
import { useLibraryEditorStore } from '../stores/library-editor-store';
import { useBsbClipboardStore } from '../stores/bsb-clipboard-store';
import {
  __testClearPendingPatches,
  acceptProjectDocumentRevision,
  useProjectStore,
} from '../stores/project-store';

const snapshot: LibraryServiceSnapshot = {
  phase: 'ready',
  contentRevision: 3,
  migrationState: 'never',
  userItemCounts: { instrument: 1, udo: 0, soundObject: 0, effect: 0 },
  projectSessionId: null,
  writable: true,
};

const item: LibraryBrowseNode = {
  key: { scope: 'user', libraryType: 'instrument', nodeId: 'item-1' },
  nodeId: 'item-1',
  parentId: 'root-instrument',
  libraryType: 'instrument',
  scope: 'user',
  nodeKind: 'item',
  displayName: 'Warm Pad',
  breadcrumb: ['Instruments', 'Warm Pad'],
  supportStatus: 'supported',
  objectType: 'GenericInstrument',
  revision: 1,
  hasChildren: false,
};

let snapshotListener: ((value: LibraryServiceSnapshot) => void) | null;
let changedListener: ((value: LibraryChangedEvent) => void) | null;
const defaultBrowseLibraries = async (request: BrowseLibraryRequest) => ({
  ok: true as const,
  value: {
    contentRevision: 3,
    parent: {
      ...item,
      key: null,
      nodeId: `root-${request.parent.libraryType}`,
      libraryType: request.parent.libraryType,
      scope: request.parent.scope,
      nodeKind: 'root' as const,
      hasChildren: request.parent.libraryType === 'instrument',
    },
    children: request.parent.libraryType === 'instrument' ? [item] : [],
    nextCursor: null,
  },
});
const browseLibraries = vi.fn(defaultBrowseLibraries);
const defaultSearchLibraries = async (request: SearchLibrariesRequest) => ({
  ok: true as const,
  value: {
    contentRevision: 3,
    normalizedQuery: request.query.toLowerCase(),
    results: request.query
      ? [
          {
            key: item.key!,
            parentId: item.parentId,
            libraryType: 'instrument' as const,
            scope: 'user' as const,
            displayName: item.displayName,
            breadcrumb: item.breadcrumb,
            supportStatus: 'supported' as const,
            objectType: item.objectType!,
            revision: item.revision,
          },
        ]
      : [],
    nextCursor: request.cursor ? null : 'page-2',
  },
});
const searchLibraries = vi.fn(defaultSearchLibraries);
const openLibraryItemEditor = vi.fn(async () => ({
  ok: true as const,
  value: {
    sessionId: 'session-1',
    key: item.key!,
    displayName: item.displayName,
    objectType: item.objectType!,
    breadcrumb: item.breadcrumb,
    baseRevision: item.revision,
    document: {
      kind: 'unsupported' as const,
      libraryType: 'instrument' as const,
      objectType: item.objectType!,
      message: 'fixture',
      rawXml: '<instrument />',
    },
    dirty: false,
    pinned: false,
    status: 'ready' as const,
  },
}));
const previewLibraryTransfer = vi.fn(async () => ({
  ok: true as const,
  value: {
    previewToken: 'transfer-preview',
    item: {
      key: item.key!,
      displayName: item.displayName,
      libraryType: 'instrument' as const,
      scope: 'user' as const,
      objectType: item.objectType!,
      supportStatus: 'supported' as const,
      supportMessage: null,
      fields: {},
      dependencies: { itemOwned: [], unresolvedExternal: [] },
    },
    target: {
      kind: 'orchestra' as const,
      projectSessionId: 7,
      projectRevision: 2,
      insertIndex: 0,
    },
    requestedMode: 'independent' as const,
    allowedModes: ['independent'] as const,
    canApply: true,
    blockingReasons: [],
  },
}));
const applyLibraryTransfer = vi.fn(async () => ({
  ok: true as const,
  value: {
    projectSessionId: 7,
    projectRevision: 3,
    libraryType: 'instrument' as const,
    insertedIdentity: 'instrument-2',
    message: 'Instrument added.',
  },
}));
const copyLibraryTransferToUser = vi.fn(async () => ({
  ok: true as const,
  value: { contentRevision: 4, affectedNodes: [] },
}));
const cutLibraryToClipboard = vi.fn(
  async (request: {
    readonly source: CapturableLibraryTransferSource;
    readonly confirmationToken: string;
  }) => ({
    ok: true as const,
    value: {
      clipboard: {
        operation: 'cut' as const,
        source: {
          kind: 'buffer' as const,
          clipboardId: `buffer-${getLibraryTransferSourceType(request.source)}`,
          libraryType: getLibraryTransferSourceType(request.source),
        },
        capturedAt: 100,
      },
      closedEditorSessionIds: [],
    },
  }),
);
const previewProjectLibraryDelete = vi.fn(async () => ({
  ok: true as const,
  value: {
    confirmationToken: 'project-delete',
    linkedInstanceCount: 0,
    locations: [],
    requiresConfirmation: true,
  },
}));
const deleteProjectLibraryItem = vi.fn(async () => ({
  ok: true as const,
  value: {
    projectSessionId: 7,
    projectRevision: 4,
    libraryType: 'udo' as const,
    insertedIdentity: 'udo:501',
    message: 'Removed.',
  },
}));
const setLibraryClipboard = vi.fn(async (_clipboard: SharedLibraryClipboard | null) => true);
const setBsbClipboard = vi.fn(async () => true);

beforeEach(() => {
  vi.useFakeTimers();
  __testClearPendingPatches();
  snapshotListener = null;
  changedListener = null;
  browseLibraries.mockReset().mockImplementation(defaultBrowseLibraries);
  searchLibraries.mockReset().mockImplementation(defaultSearchLibraries);
  openLibraryItemEditor.mockClear();
  previewLibraryTransfer.mockClear();
  applyLibraryTransfer.mockClear();
  copyLibraryTransferToUser.mockClear();
  cutLibraryToClipboard.mockClear();
  previewProjectLibraryDelete.mockClear();
  deleteProjectLibraryItem.mockClear();
  setLibraryClipboard.mockClear();
  setBsbClipboard.mockClear();
  const applyLibraryMutation = vi.fn(async () => ({
    ok: true as const,
    value: { contentRevision: 4, affectedNodes: [] },
  }));
  window.blueAPI = {
    ...window.blueAPI,
    getLibraryServiceSnapshot: vi.fn(async () => snapshot),
    browseLibraries,
    searchLibraries,
    openLibraryItemEditor,
    previewLibraryTransfer,
    applyLibraryTransfer,
    copyLibraryTransferToUser,
    cutLibraryToClipboard,
    setLibraryClipboard,
    setBsbClipboard,
    previewProjectLibraryDelete,
    deleteProjectLibraryItem,
    showNativeConfirmation: vi.fn(async () => ({ actionId: 'cut', outcome: 'selected' as const })),
    createFreshLibraryDatabase: vi.fn(async () => ({ ok: true as const, value: snapshot })),
    onLibraryEditorSessionChanged: vi.fn(() => () => undefined),
    applyLibraryMutation,
    prepareLibraryMutation: vi.fn(async (request) => ({
      ok: true as const,
      value: {
        confirmationToken: 'delete-preview',
        nodeId: request.nodeId,
        expectedRevision: request.expectedRevision,
        affectedNodeIds: [request.nodeId, 'child-1'],
        affectedCount: 2,
        dirtyEditorSessionIds: [],
        expiresAt: Date.now() + 60_000,
      },
    })),
    onLibraryServiceSnapshot: vi.fn((listener) => {
      snapshotListener = listener;
      return () => {
        snapshotListener = null;
      };
    }),
    onLibraryChanged: vi.fn((listener) => {
      changedListener = listener;
      return () => {
        changedListener = null;
      };
    }),
  };
  useLibraryStore.getState().reset();
  useScoreSelectionStore.getState().clearClipboard();
  useSoundObjectClipboardIntent.setState({ latest: null });
  useLibraryEditorStore.getState().reset();
  useBsbClipboardStore.getState().receiveClipboard(null);
});

afterEach(() => {
  __testClearPendingPatches();
  acceptProjectDocumentRevision(0, 0);
  useProjectStore.setState({ loaded: false });
});

describe('library store', () => {
  it('flushes pending project edits before previewing a project transfer', async () => {
    const callOrder: string[] = [];
    acceptProjectDocumentRevision(7, 2);
    useProjectStore.setState({ loaded: true, sessionId: 7, documentId: 'doc-7', isDirty: false });
    window.blueAPI.commitProjectDocumentPatches = vi.fn(async () => {
      callOrder.push('commit');
      return {
        revision: 3,
        sessionId: 7,
        changed: true,
        documentId: 'doc-7',
        stateId: 'state-3',
        patchChanged: [true],
      };
    });
    previewLibraryTransfer.mockImplementationOnce(async (request) => {
      callOrder.push('preview');
      return {
        ok: true as const,
        value: {
          ...(await previewLibraryTransfer()).value,
          target: request.target,
        },
      };
    });

    await useProjectStore.getState().applyProjectDocumentPatch({
      mixer: { type: 'addSubChannel', channelId: 'sub-1', name: 'SubChannel 1' },
    });
    await useProjectStore.getState().applyProjectDocumentPatch({
      mixer: {
        type: 'addSend',
        channelId: useProjectStore.getState().mixer.master.id,
        chain: 'pre',
        sendChannel: 'SubChannel 1',
      },
    });
    const applied = await useLibraryStore.getState().transferToProject(
      {
        kind: 'clipboard',
        source: { kind: 'userNode', libraryType: 'effect', nodeId: 'effect-1', revision: 1 },
      },
      {
        kind: 'effectChain',
        projectSessionId: 7,
        projectRevision: 2,
        channelId: 'sub-1',
        chain: 'pre',
        insertIndex: 0,
        chainRevision: '',
      },
    );

    expect(applied).toBe(true);
    expect(callOrder).toEqual(['commit', 'preview']);
    expect(window.blueAPI.commitProjectDocumentPatches).toHaveBeenCalledWith(
      [
        expect.objectContaining({ mixer: expect.objectContaining({ type: 'addSubChannel' }) }),
        expect.objectContaining({ mixer: expect.objectContaining({ type: 'addSend' }) }),
      ],
      expect.any(Object),
    );
    expect(previewLibraryTransfer).toHaveBeenCalledWith(
      expect.objectContaining({
        target: expect.objectContaining({ channelId: 'sub-1', projectRevision: 3 }),
      }),
    );
  });

  it('hydrates and follows the main-owned clipboard shared by renderer windows', async () => {
    const clipboard = {
      operation: 'copy' as const,
      source: {
        kind: 'userNode' as const,
        libraryType: 'udo' as const,
        nodeId: 'shared-udo',
        revision: 1,
      },
      capturedAt: 10,
    };
    window.blueAPI.getLibraryServiceSnapshot = vi.fn(async () => ({ ...snapshot, clipboard }));
    await useLibraryStore.getState().initialize();
    expect(useLibraryStore.getState().clipboard).toEqual(clipboard);

    snapshotListener?.({ ...snapshot, clipboard: null });
    expect(useLibraryStore.getState().clipboard).toBeNull();
  });

  it('uses the latest clipboard broadcast when a window opens or a copy reply arrives late', async () => {
    const effect: LibraryInteractionClipboard = {
      operation: 'copy',
      source: { kind: 'userNode', libraryType: 'effect', nodeId: 'echo', revision: 1 },
      capturedAt: 10,
    };
    const send: MixerSendClipboard = {
      kind: 'mixerSend',
      projectSessionId: 7,
      entry: {
        kind: 'send',
        entryId: 'tap',
        targetChannelId: 'room',
        sendChannel: 'Room',
        level: 0.5,
        enabled: true,
      },
    };
    const pendingSnapshot = Promise.withResolvers<LibraryServiceSnapshot>();
    window.blueAPI.getLibraryServiceSnapshot = vi.fn(() => pendingSnapshot.promise);
    const opening = useLibraryStore.getState().initialize();
    const active = { ...snapshot, projectSessionId: 7 };
    snapshotListener?.({ ...active, clipboard: send });
    pendingSnapshot.resolve({ ...active, clipboard: effect });
    await opening;
    expect(useLibraryStore.getState()).toMatchObject({ clipboard: null, mixerSendClipboard: send });

    snapshotListener?.({ ...active, clipboard: effect });
    expect(useLibraryStore.getState()).toMatchObject({
      clipboard: effect,
      mixerSendClipboard: null,
    });

    const pendingCopy = Promise.withResolvers<boolean>();
    setLibraryClipboard.mockImplementationOnce(() => pendingCopy.promise);
    const copying = useLibraryStore.getState().captureClipboard(item, 'copy');
    snapshotListener?.({ ...active, clipboard: send });
    pendingCopy.resolve(true);
    expect(await copying).toBe(true);
    expect(useLibraryStore.getState()).toMatchObject({ clipboard: null, mixerSendClipboard: send });
    expect(useSoundObjectClipboardIntent.getState().latest).toBeNull();

    snapshotListener?.({ ...active, clipboard: effect });
    const pendingNewCopy = Promise.withResolvers<boolean>();
    setLibraryClipboard.mockImplementationOnce(() => pendingNewCopy.promise);
    const copyingAfterSend = useLibraryStore.getState().captureClipboard(item, 'copy');
    const published = setLibraryClipboard.mock.lastCall![0];
    snapshotListener?.({ ...active, clipboard: send });
    snapshotListener?.({ ...active, clipboard: published });
    pendingNewCopy.resolve(true);
    expect(await copyingAfterSend).toBe(true);
    expect(useLibraryStore.getState()).toMatchObject({
      clipboard: published,
      mixerSendClipboard: null,
    });
    expect(useSoundObjectClipboardIntent.getState().latest).toMatchObject({ clipboard: published });
  });

  it('hydrates, publishes, and follows the separate cross-window BSB buffer', async () => {
    const bsbClipboard = {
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
    window.blueAPI.getLibraryServiceSnapshot = vi.fn(async () => ({
      ...snapshot,
      bsbClipboard,
    }));
    await useLibraryStore.getState().initialize();
    expect(useBsbClipboardStore.getState().clipboard).toEqual(bsbClipboard);

    useBsbClipboardStore.getState().setClipboard({
      ...bsbClipboard,
      originX: 30,
    });
    expect(setBsbClipboard).toHaveBeenCalledWith(expect.objectContaining({ originX: 30 }));

    snapshotListener?.({ ...snapshot, bsbClipboard: null });
    expect(useBsbClipboardStore.getState().clipboard).toBeNull();
  });

  it('retains pinned or dirty sessions while pruning a replaced clean preview', async () => {
    const cleanPreview = await useLibraryEditorStore.getState().open(item.key!);
    expect(cleanPreview?.sessionId).toBe('session-1');

    useLibraryEditorStore.setState((state) => ({
      sessions: {
        ...state.sessions,
        pinned: { ...cleanPreview!, sessionId: 'pinned', pinned: true },
        dirty: { ...cleanPreview!, sessionId: 'dirty', dirty: true, pinned: true },
      },
    }));
    openLibraryItemEditor.mockResolvedValueOnce({
      ok: true,
      value: { ...cleanPreview!, sessionId: 'session-2' },
    });

    await useLibraryEditorStore.getState().open({
      scope: 'user',
      libraryType: 'instrument',
      nodeId: 'item-2',
    });

    expect(Object.keys(useLibraryEditorStore.getState().sessions).sort()).toEqual([
      'dirty',
      'pinned',
      'session-2',
    ]);
  });

  it('loads only user roots without a project and applies the type filter', async () => {
    await useLibraryStore.getState().initialize();
    expect(browseLibraries).toHaveBeenCalledTimes(4);
    expect(useLibraryStore.getState().userRootsByType.instrument?.nodeKind).toBe('root');
    expect(useLibraryStore.getState().nodesByType.instrument).toEqual([]);

    useLibraryStore.getState().setTypeFilter('instrument');
    expect(useLibraryStore.getState()).toMatchObject({
      typeFilter: 'instrument',
    });
  });

  it('drains every browse page in order when a folder is expanded', async () => {
    await useLibraryStore.getState().initialize();
    const root = useLibraryStore.getState().userRootsByType.instrument!;
    const children = Array.from({ length: 1_205 }, (_, index) => ({
      ...item,
      key: { scope: 'user' as const, libraryType: 'instrument' as const, nodeId: `item-${index}` },
      nodeId: `item-${index}`,
      displayName: `Item ${index}`,
    }));
    browseLibraries.mockImplementation(async (request) => {
      if (request.parent.nodeId !== root.nodeId) {
        return {
          ok: true as const,
          value: { contentRevision: 3, parent: root, children: [], nextCursor: null },
        };
      }
      const offset = request.cursor ? Number(request.cursor.slice('page-'.length)) : 0;
      const page = children.slice(offset, offset + 500);
      const nextOffset = offset + page.length;
      return {
        ok: true as const,
        value: {
          contentRevision: 3,
          parent: root,
          children: page,
          nextCursor: nextOffset < children.length ? `page-${nextOffset}` : null,
        },
      };
    });

    await useLibraryStore.getState().expandNode(root);

    expect(useLibraryStore.getState().nodesByType.instrument).toHaveLength(1_205);
    expect(useLibraryStore.getState().nodesByType.instrument.at(-1)?.nodeId).toBe('item-1204');
    expect(browseLibraries).toHaveBeenCalledTimes(7);
  });

  it('debounces search, appends pagination, and opens a reusable editor on selection', async () => {
    await useLibraryStore.getState().initialize();
    useLibraryStore.getState().setQuery('Pad');
    expect(searchLibraries).not.toHaveBeenCalled();
    await vi.advanceTimersByTimeAsync(160);
    expect(searchLibraries).toHaveBeenCalledTimes(1);
    expect(useLibraryStore.getState().searchResults[0]?.displayName).toBe('Warm Pad');

    await useLibraryStore.getState().loadMoreSearchResults();
    expect(searchLibraries).toHaveBeenCalledTimes(2);

    await useLibraryStore.getState().selectItem(item.key!);
    await useLibraryStore.getState().selectItem(item.key!);
    expect(openLibraryItemEditor).toHaveBeenCalledTimes(2);
    expect(useLibraryStore.getState().selectedKey).toEqual(item.key);
  });

  it('ignores a slower search response after the query changes', async () => {
    await useLibraryStore.getState().initialize();
    let releaseOld: (() => void) | undefined;
    const oldGate = new Promise<void>((resolve) => {
      releaseOld = resolve;
    });
    searchLibraries.mockImplementation(async (request) => {
      if (request.query === 'Old') await oldGate;
      return {
        ok: true as const,
        value: {
          contentRevision: 3,
          normalizedQuery: request.query.toLowerCase(),
          results: [
            {
              key: item.key!,
              parentId: item.parentId,
              libraryType: 'instrument' as const,
              scope: 'user' as const,
              displayName: request.query,
              breadcrumb: item.breadcrumb,
              supportStatus: 'supported' as const,
              objectType: item.objectType!,
              revision: item.revision,
            },
          ],
          nextCursor: null,
        },
      };
    });
    useLibraryStore.getState().setQuery('Old');
    await vi.advanceTimersByTimeAsync(160);
    useLibraryStore.getState().setQuery('New');
    await vi.advanceTimersByTimeAsync(160);
    expect(useLibraryStore.getState().searchResults[0]?.displayName).toBe('New');
    releaseOld?.();
    await Promise.resolve();
    await Promise.resolve();
    expect(useLibraryStore.getState().searchResults[0]?.displayName).toBe('New');
  });

  it('refreshes on library and project snapshot changes', async () => {
    await useLibraryStore.getState().initialize();
    changedListener?.({
      contentRevision: 4,
      cause: 'mutation',
      requiresFullRefresh: true,
    });
    await vi.runAllTimersAsync();
    expect(browseLibraries.mock.calls.length).toBeGreaterThan(4);

    snapshotListener?.({ ...snapshot, projectSessionId: 9 });
    expect(useLibraryStore.getState().snapshot?.projectSessionId).toBe(9);
  });

  it('keeps Copy revision-bound but replaces Cut with a detached reusable buffer', async () => {
    const state = useLibraryStore.getState();
    await state.captureClipboard(item, 'copy');
    expect(useLibraryStore.getState().clipboard).toEqual({
      operation: 'copy',
      source: { kind: 'userNode', libraryType: 'instrument', nodeId: 'item-1', revision: 1 },
      capturedAt: expect.any(Number),
      objectType: 'GenericInstrument',
    });
    await state.captureClipboard(item, 'cut');
    expect(cutLibraryToClipboard).toHaveBeenCalledWith({
      source: { kind: 'userNode', libraryType: 'instrument', nodeId: 'item-1', revision: 1 },
      confirmationToken: 'delete-preview',
    });
    expect(useLibraryStore.getState().clipboard).toMatchObject({
      operation: 'cut',
      source: { kind: 'buffer', clipboardId: 'buffer-instrument', libraryType: 'instrument' },
    });
    state.cancelClipboard();
    expect(useLibraryStore.getState().clipboard).toBeNull();
    expect('context' in useLibraryStore.getState()).toBe(false);
  });

  it('captures user folders and resolves Paste on an item to its parent', async () => {
    await useLibraryStore.getState().initialize();
    const root = useLibraryStore.getState().userRootsByType.instrument!;
    const folder: LibraryBrowseNode = {
      ...item,
      key: null,
      nodeId: 'folder-1',
      parentId: root.nodeId,
      nodeKind: 'folder',
      displayName: 'Folder',
      objectType: undefined,
      supportStatus: undefined,
      hasChildren: true,
    };
    await useLibraryStore.getState().captureClipboard(folder, 'cut');
    expect(useLibraryStore.getState().clipboard).toMatchObject({
      operation: 'cut',
      source: { kind: 'buffer', clipboardId: 'buffer-instrument', libraryType: 'instrument' },
    });

    useLibraryStore.setState({
      childrenByParent: { [root.nodeId]: [item, folder] },
      nodesByType: { ...useLibraryStore.getState().nodesByType, instrument: [item, folder] },
    });
    await useLibraryStore.getState().captureClipboard(item, 'copy');
    expect(await useLibraryStore.getState().pasteInto(item)).toBe(true);
    expect(window.blueAPI.applyLibraryMutation).toHaveBeenLastCalledWith({
      type: 'duplicateNode',
      nodeId: 'item-1',
      expectedRevision: 1,
      parentId: root.nodeId,
      expectedParentRevision: root.revision,
    });
  });

  it('moves a user node into a compatible unloaded folder at the end', async () => {
    await useLibraryStore.getState().initialize();
    const root = useLibraryStore.getState().userRootsByType.instrument!;
    const source: LibraryBrowseNode = {
      ...item,
      key: null,
      nodeId: 'source-folder',
      parentId: root.nodeId,
      nodeKind: 'folder',
      displayName: 'Source',
      objectType: undefined,
      supportStatus: undefined,
      hasChildren: false,
    };
    const destination: LibraryBrowseNode = {
      ...source,
      nodeId: 'destination-folder',
      displayName: 'Destination',
      revision: 3,
    };

    expect(await useLibraryStore.getState().moveUserNode(source, destination)).toBe(true);
    expect(window.blueAPI.applyLibraryMutation).toHaveBeenCalledWith({
      type: 'moveNode',
      nodeId: 'source-folder',
      expectedRevision: 1,
      parentId: 'destination-folder',
      expectedParentRevision: 3,
      targetIndex: Number.MAX_SAFE_INTEGER,
    });
  });

  it('moves a project UDO through the same Cut buffer used by the user library', async () => {
    const projectUdo: LibraryBrowseNode = {
      key: {
        scope: 'projectOwned',
        libraryType: 'udo',
        projectSessionId: 7,
        locator: {
          kind: 'udo',
          sessionObjectId: 'udo:501',
          persistedFingerprint: {
            canonicalHash: 'hash-501',
            opcodeName: 'udo501',
            style: 'CLASSIC',
          },
        },
      },
      nodeId: 'project-udo-501',
      parentId: null,
      libraryType: 'udo',
      scope: 'projectOwned',
      nodeKind: 'item',
      displayName: 'udo501',
      breadcrumb: ['Project UDOs'],
      supportStatus: 'supported',
      objectType: 'blue.udo.UserDefinedOpcode',
      revision: 'hash-501',
      hasChildren: false,
    };
    await useLibraryStore.getState().initialize();
    await useLibraryStore.getState().captureClipboard(projectUdo, 'cut');
    const userRoot = useLibraryStore.getState().userRootsByType.udo!;

    const pasted = await useLibraryStore.getState().pasteInto(userRoot);
    expect({
      pasted,
      error: useLibraryStore.getState().error,
      clipboard: useLibraryStore.getState().clipboard,
      userRootType: userRoot.libraryType,
    }).toMatchObject({
      pasted: true,
      error: null,
      clipboard: { operation: 'cut', source: { kind: 'buffer', libraryType: 'udo' } },
      userRootType: 'udo',
    });
    expect(copyLibraryTransferToUser).toHaveBeenCalledWith(
      {
        kind: 'clipboard',
        source: { kind: 'buffer', clipboardId: 'buffer-udo', libraryType: 'udo' },
      },
      'root-udo',
    );
    expect(previewProjectLibraryDelete).toHaveBeenCalledWith(projectUdo.key);
    expect(cutLibraryToClipboard).toHaveBeenCalledWith({
      source: { kind: 'library', key: projectUdo.key, revision: 'hash-501' },
      confirmationToken: 'project-delete',
    });
    expect(useLibraryStore.getState().clipboard?.source.kind).toBe('buffer');
  });

  it('moves a user item into a project panel through the same Cut buffer', async () => {
    await useLibraryStore.getState().captureClipboard(item, 'cut');

    expect(
      await useLibraryStore
        .getState()
        .transferToProject(
          { kind: 'clipboard', source: useLibraryStore.getState().clipboard!.source },
          { kind: 'orchestra', projectSessionId: 7, projectRevision: 2, insertIndex: 0 },
        ),
    ).toBe(true);

    expect(window.blueAPI.prepareLibraryMutation).toHaveBeenCalledWith({
      type: 'deleteNode',
      nodeId: 'item-1',
      expectedRevision: 1,
    });
    expect(cutLibraryToClipboard).toHaveBeenCalledWith({
      source: { kind: 'userNode', libraryType: 'instrument', nodeId: 'item-1', revision: 1 },
      confirmationToken: 'delete-preview',
    });
    expect(previewLibraryTransfer).toHaveBeenCalledWith({
      source: {
        kind: 'clipboard',
        source: { kind: 'buffer', clipboardId: 'buffer-instrument', libraryType: 'instrument' },
      },
      target: { kind: 'orchestra', projectSessionId: 7, projectRevision: 2, insertIndex: 0 },
      mode: 'independent',
    });
    expect(useLibraryStore.getState().clipboard?.source.kind).toBe('buffer');
  });

  it('does not remove a shared SoundObject when its Cut consequence is declined', async () => {
    const projectSoundObject: LibraryBrowseNode = {
      key: {
        scope: 'projectShared',
        libraryType: 'soundObject',
        projectSessionId: 7,
        locator: {
          kind: 'soundObject',
          libraryId: 'shared-1',
          persistedFingerprint: {
            canonicalHash: 'hash',
            displayName: 'Shared',
            objectType: 'GenericScore',
          },
        },
      },
      nodeId: 'project-sound-shared-1',
      parentId: null,
      libraryType: 'soundObject',
      scope: 'projectShared',
      nodeKind: 'item',
      displayName: 'Shared',
      breadcrumb: ['Project SoundObjects'],
      supportStatus: 'supported',
      objectType: 'GenericScore',
      revision: 'hash',
      hasChildren: false,
    };
    previewProjectLibraryDelete.mockResolvedValueOnce({
      ok: true,
      value: {
        confirmationToken: 'linked-delete',
        linkedInstanceCount: 2,
        locations: ['Score'],
        requiresConfirmation: true,
      },
    });
    window.blueAPI.showNativeConfirmation = vi.fn(async () => ({
      actionId: 'cancel',
      outcome: 'dismissed' as const,
    }));
    useScoreSelectionStore.getState().copySelected([]);
    const priorIntent = useSoundObjectClipboardIntent.getState().latest;
    expect(await useLibraryStore.getState().captureClipboard(projectSoundObject, 'cut')).toBe(
      false,
    );
    expect(useSoundObjectClipboardIntent.getState().latest).toBe(priorIntent);
    expect(window.blueAPI.showNativeConfirmation).toHaveBeenCalledWith(
      expect.objectContaining({
        id: 'library-cut-linked-sound-object',
        defaultActionId: 'cancel',
        cancelActionId: 'cancel',
      }),
    );
    expect(cutLibraryToClipboard).not.toHaveBeenCalled();
    expect(copyLibraryTransferToUser).not.toHaveBeenCalled();
    expect(deleteProjectLibraryItem).not.toHaveBeenCalled();
    expect(useLibraryStore.getState().clipboard).toBeNull();
  });

  it('cuts a linked SoundObject when confirmation is accepted', async () => {
    const projectSoundObject: LibraryBrowseNode = {
      key: {
        scope: 'projectShared',
        libraryType: 'soundObject',
        projectSessionId: 7,
        locator: {
          kind: 'soundObject',
          libraryId: 'shared-1',
          persistedFingerprint: {
            canonicalHash: 'hash',
            displayName: 'Shared',
            objectType: 'GenericScore',
          },
        },
      },
      nodeId: 'project-sound-shared-1',
      parentId: null,
      libraryType: 'soundObject',
      scope: 'projectShared',
      nodeKind: 'item',
      displayName: 'Shared',
      breadcrumb: ['Project SoundObjects'],
      supportStatus: 'supported',
      objectType: 'GenericScore',
      revision: 'hash',
      hasChildren: false,
    };
    previewProjectLibraryDelete
      .mockResolvedValueOnce({
        ok: true,
        value: {
          confirmationToken: 'linked-delete-token',
          linkedInstanceCount: 2,
          locations: ['Score'],
          requiresConfirmation: true,
        },
      })
      .mockResolvedValueOnce({
        ok: true,
        value: {
          confirmationToken: 'linked-delete-token-revalidated',
          linkedInstanceCount: 2,
          locations: ['Score'],
          requiresConfirmation: true,
        },
      });
    window.blueAPI.showNativeConfirmation = vi.fn(async () => ({
      actionId: 'cut',
      outcome: 'selected' as const,
    }));
    expect(await useLibraryStore.getState().captureClipboard(projectSoundObject, 'cut')).toBe(true);
    expect(window.blueAPI.showNativeConfirmation).toHaveBeenCalledWith(
      expect.objectContaining({
        id: 'library-cut-linked-sound-object',
      }),
    );
    expect(cutLibraryToClipboard).toHaveBeenCalledWith({
      source: { kind: 'library', key: projectSoundObject.key, revision: 'hash' },
      confirmationToken: 'linked-delete-token-revalidated',
    });
  });

  it('fails closed when the selected library key changes during confirmation', async () => {
    const projectSoundObject: LibraryBrowseNode = {
      key: {
        scope: 'projectShared',
        libraryType: 'soundObject',
        projectSessionId: 7,
        locator: {
          kind: 'soundObject',
          libraryId: 'shared-1',
          persistedFingerprint: {
            canonicalHash: 'hash',
            displayName: 'Shared',
            objectType: 'GenericScore',
          },
        },
      },
      nodeId: 'project-sound-shared-1',
      parentId: null,
      libraryType: 'soundObject',
      scope: 'projectShared',
      nodeKind: 'item',
      displayName: 'Shared',
      breadcrumb: ['Project SoundObjects'],
      supportStatus: 'supported',
      objectType: 'GenericScore',
      revision: 'hash',
      hasChildren: false,
    };
    previewProjectLibraryDelete.mockResolvedValue({
      ok: true,
      value: {
        confirmationToken: 'linked-delete',
        linkedInstanceCount: 1,
        locations: ['Score'],
        requiresConfirmation: true,
      },
    });
    window.blueAPI.showNativeConfirmation = vi.fn(async () => {
      useLibraryStore.setState({ selectedKey: projectSoundObject.key });
      return { actionId: 'cut', outcome: 'selected' as const };
    });

    expect(await useLibraryStore.getState().captureClipboard(projectSoundObject, 'cut')).toBe(
      false,
    );
    expect(cutLibraryToClipboard).not.toHaveBeenCalled();
  });

  it('fails closed when linked SoundObject confirmation IPC rejects', async () => {
    const projectSoundObject: LibraryBrowseNode = {
      key: {
        scope: 'projectShared',
        libraryType: 'soundObject',
        projectSessionId: 7,
        locator: {
          kind: 'soundObject',
          libraryId: 'shared-1',
          persistedFingerprint: {
            canonicalHash: 'hash',
            displayName: 'Shared',
            objectType: 'GenericScore',
          },
        },
      },
      nodeId: 'project-sound-shared-1',
      parentId: null,
      libraryType: 'soundObject',
      scope: 'projectShared',
      nodeKind: 'item',
      displayName: 'Shared',
      breadcrumb: ['Project SoundObjects'],
      supportStatus: 'supported',
      objectType: 'GenericScore',
      revision: 'hash',
      hasChildren: false,
    };
    previewProjectLibraryDelete.mockResolvedValueOnce({
      ok: true,
      value: {
        confirmationToken: 'linked-delete',
        linkedInstanceCount: 1,
        locations: ['Score'],
        requiresConfirmation: true,
      },
    });
    window.blueAPI.showNativeConfirmation = vi.fn().mockRejectedValue(new Error('IPC unavailable'));

    expect(await useLibraryStore.getState().captureClipboard(projectSoundObject, 'cut')).toBe(
      false,
    );
    expect(cutLibraryToClipboard).not.toHaveBeenCalled();
  });

  it('creates fresh database on acceptance and ignores on cancellation', async () => {
    // Declined
    window.blueAPI.showNativeConfirmation = vi.fn(async () => ({
      actionId: 'cancel',
      outcome: 'dismissed' as const,
    }));
    await useLibraryStore.getState().createFreshDatabase();
    expect(window.blueAPI.createFreshLibraryDatabase).not.toHaveBeenCalled();

    // Accepted
    window.blueAPI.showNativeConfirmation = vi.fn(async () => ({
      actionId: 'create',
      outcome: 'selected' as const,
    }));
    await useLibraryStore.getState().createFreshDatabase();
    expect(window.blueAPI.createFreshLibraryDatabase).toHaveBeenCalledTimes(1);
  });

  it('fails closed when fresh-database confirmation IPC rejects', async () => {
    window.blueAPI.showNativeConfirmation = vi.fn().mockRejectedValue(new Error('IPC unavailable'));

    await useLibraryStore.getState().createFreshDatabase();

    expect(window.blueAPI.createFreshLibraryDatabase).not.toHaveBeenCalled();
  });

  it('pastes a detached project Effect Cut buffer into another project chain', async () => {
    const projectEffect: LibraryBrowseNode = {
      key: {
        scope: 'projectOwned',
        libraryType: 'effect',
        projectSessionId: 7,
        locator: { kind: 'effect', channelId: 'channel-1', chain: 'pre', entryId: 'effect-1' },
      },
      nodeId: 'project-effect-1',
      parentId: null,
      libraryType: 'effect',
      scope: 'projectOwned',
      nodeKind: 'item',
      displayName: 'Delay',
      breadcrumb: ['Channel 1', 'Pre Effects'],
      supportStatus: 'supported',
      objectType: 'Effect',
      revision: 'effect-hash',
      hasChildren: false,
    };
    await useLibraryStore.getState().captureClipboard(projectEffect, 'cut');
    const source = {
      kind: 'clipboard' as const,
      source: useLibraryStore.getState().clipboard!.source,
    };

    expect(
      await useLibraryStore.getState().transferToProject(source, {
        kind: 'effectChain',
        projectSessionId: 7,
        projectRevision: 2,
        channelId: 'channel-2',
        chain: 'post',
        insertIndex: 0,
        chainRevision: '',
      }),
    ).toBe(true);

    expect(previewLibraryTransfer).toHaveBeenCalledWith({
      source: {
        kind: 'clipboard',
        source: { kind: 'buffer', clipboardId: 'buffer-effect', libraryType: 'effect' },
      },
      target: {
        kind: 'effectChain',
        projectSessionId: 7,
        projectRevision: 2,
        channelId: 'channel-2',
        chain: 'post',
        insertIndex: 0,
        chainRevision: '',
      },
      mode: 'independent',
    });
    expect(useLibraryStore.getState().clipboard).toMatchObject({
      operation: 'cut',
      source: { kind: 'buffer', libraryType: 'effect' },
    });
  });

  it('resolves destination Paste from the captured source and retains stale sources on failure', async () => {
    await useLibraryStore.getState().initialize();
    await useLibraryStore.getState().captureClipboard(item, 'copy');
    const parent: LibraryBrowseNode = {
      ...item,
      key: null,
      nodeId: 'target-folder',
      nodeKind: 'folder',
      displayName: 'Target',
      revision: 2,
      hasChildren: true,
    };
    expect(await useLibraryStore.getState().pasteInto(parent)).toBe(true);
    expect(window.blueAPI.applyLibraryMutation).toHaveBeenCalledWith({
      type: 'duplicateNode',
      nodeId: 'item-1',
      expectedRevision: 1,
      parentId: 'target-folder',
      expectedParentRevision: 2,
    });
    expect(useLibraryStore.getState().clipboard?.operation).toBe('copy');

    vi.mocked(window.blueAPI.applyLibraryMutation).mockResolvedValueOnce({
      ok: false,
      error: { code: 'stale-revision', message: 'Source changed', retryable: true },
    });
    expect(await useLibraryStore.getState().pasteInto(parent)).toBe(false);
    expect(useLibraryStore.getState().clipboard).not.toBeNull();
  });

  it('previews affected delete counts and clears a clipboard source inside the deleted subtree', async () => {
    await useLibraryStore.getState().initialize();
    useLibraryStore.setState({
      clipboard: {
        operation: 'copy',
        source: { kind: 'userNode', libraryType: 'instrument', nodeId: 'child-1', revision: 1 },
        capturedAt: 1,
      },
      selectedKey: { scope: 'user', libraryType: 'instrument', nodeId: 'child-1' },
    });
    expect(await useLibraryStore.getState().prepareDelete(item)).toBe(true);
    expect(useLibraryStore.getState().deletePreview).toMatchObject({ affectedCount: 2 });
    expect(await useLibraryStore.getState().confirmDelete('discard')).toBe(true);
    expect(window.blueAPI.applyLibraryMutation).toHaveBeenCalledWith({
      type: 'deleteNode',
      nodeId: 'item-1',
      expectedRevision: 1,
      confirmation: 'delete-preview',
    });
    expect(useLibraryStore.getState().clipboard).toBeNull();
    expect(useLibraryStore.getState().selectedKey).toBeNull();
    expect(useLibraryStore.getState().deletePreview).toBeNull();
  });

  it('prunes an expanded folder after deletion without reporting its expected missing-node response', async () => {
    await useLibraryStore.getState().initialize();
    const root = useLibraryStore.getState().userRootsByType.udo!;
    const folder: LibraryBrowseNode = {
      ...root,
      nodeId: 'deleted-folder',
      parentId: root.nodeId,
      nodeKind: 'folder',
      displayName: 'Temporary',
      breadcrumb: ['UDOs', 'Temporary'],
      revision: 2,
      hasChildren: true,
    };
    useLibraryStore.setState((state) => ({
      childrenByParent: {
        ...state.childrenByParent,
        [root.nodeId]: [folder],
        [folder.nodeId]: [{ ...item, libraryType: 'udo', parentId: folder.nodeId }],
      },
      nodesByType: { ...state.nodesByType, udo: [folder] },
    }));
    browseLibraries.mockImplementation(async (request) => {
      if ('nodeId' in request.parent && request.parent.nodeId === folder.nodeId) {
        return {
          ok: false as const,
          error: {
            code: 'not-found' as const,
            message: `Library node not found: ${folder.nodeId}`,
            retryable: false,
          },
        };
      }
      return defaultBrowseLibraries(request);
    });

    await useLibraryStore.getState().refresh();

    expect(useLibraryStore.getState().error).toBeNull();
    expect(useLibraryStore.getState().childrenByParent[folder.nodeId]).toBeUndefined();
    expect(useLibraryStore.getState().nodesByType.udo).not.toContainEqual(folder);
  });

  it('applies a one-mode project transfer without ever publishing modal state', async () => {
    const publishedPreviews: unknown[] = [];
    const unsubscribe = useLibraryStore.subscribe((state) => {
      if (state.transferPreview) publishedPreviews.push(state.transferPreview);
    });

    const applied = await useLibraryStore.getState().transferToProject(
      {
        kind: 'clipboard',
        source: { kind: 'userNode', libraryType: 'instrument', nodeId: 'item-1', revision: 1 },
      },
      { kind: 'orchestra', projectSessionId: 7, projectRevision: 2, insertIndex: 0 },
    );

    unsubscribe();
    expect(applied).toBe(true);
    expect(publishedPreviews).toEqual([]);
    expect(applyLibraryTransfer).toHaveBeenCalledWith('transfer-preview');
  });

  it('publishes modal state only when a shared SoundObject has a real copy choice', async () => {
    previewLibraryTransfer.mockResolvedValueOnce({
      ok: true,
      value: {
        ...(await previewLibraryTransfer()).value,
        item: {
          ...(await previewLibraryTransfer()).value.item,
          key: {
            scope: 'projectShared' as const,
            libraryType: 'soundObject' as const,
            projectSessionId: 7,
            locator: {
              kind: 'soundObject' as const,
              libraryId: 'shared-1',
              persistedFingerprint: {
                canonicalHash: 'hash',
                displayName: 'Shared',
                objectType: 'GenericScore',
              },
            },
          },
          libraryType: 'soundObject' as const,
          scope: 'projectShared' as const,
        },
        target: {
          kind: 'score' as const,
          projectSessionId: 7,
          projectRevision: 2,
          location: { rootGroupId: 'root', containerPath: [], layerId: 'layer-1', startTime: 0 },
          timeContextRevision: '2',
        },
        allowedModes: ['independent', 'sharedInstance'] as const,
      },
    });

    const applied = await useLibraryStore.getState().transferToProject(
      {
        kind: 'clipboard',
        source: {
          kind: 'library',
          key: {
            scope: 'projectShared',
            libraryType: 'soundObject',
            projectSessionId: 7,
            locator: {
              kind: 'soundObject',
              libraryId: 'shared-1',
              persistedFingerprint: {
                canonicalHash: 'hash',
                displayName: 'Shared',
                objectType: 'GenericScore',
              },
            },
          },
          revision: 'hash',
        },
      },
      {
        kind: 'score',
        projectSessionId: 7,
        projectRevision: 2,
        location: { rootGroupId: 'root', containerPath: [], layerId: 'layer-1', startTime: 0 },
        timeContextRevision: '2',
      },
    );

    expect(applied).toBe(true);
    expect(useLibraryStore.getState().transferPreview?.allowedModes).toEqual([
      'independent',
      'sharedInstance',
    ]);
    expect(applyLibraryTransfer).not.toHaveBeenCalled();
  });

  it('flushes pending patches before capturing a Blue Live SoundObject with the settled revision', async () => {
    const callOrder: string[] = [];
    acceptProjectDocumentRevision(7, 2);
    useProjectStore.setState({ loaded: true, sessionId: 7, documentId: 'doc-7', isDirty: false });
    const commitProjectDocumentPatches = vi.fn(async () => {
      callOrder.push('commit');
      return {
        revision: 4,
        sessionId: 7,
        changed: true,
        documentId: 'doc-7',
        stateId: 'state-4',
        patchChanged: [true],
      };
    });
    const captureBlueLiveSoundObjectClipboard = vi.fn(async () => {
      callOrder.push('capture');
      return {
        ok: true as const,
        value: {
          operation: 'copy' as const,
          source: {
            kind: 'buffer' as const,
            clipboardId: 'bl-1',
            libraryType: 'soundObject' as const,
          },
          capturedAt: 100,
        },
      };
    });
    window.blueAPI.commitProjectDocumentPatches = commitProjectDocumentPatches;
    window.blueAPI.captureBlueLiveSoundObjectClipboard = captureBlueLiveSoundObjectClipboard;

    await useProjectStore.getState().updateGlobalOrc('instr 1\nendin');
    const captured = await useLibraryStore.getState().captureBlueLiveSoundObject({
      projectSessionId: 7,
      projectRevision: 2,
      liveObjectId: 'live-1',
    });

    expect(captured).toBe(true);
    expect(callOrder).toEqual(['commit', 'capture']);
    expect(captureBlueLiveSoundObjectClipboard).toHaveBeenCalledWith({
      projectSessionId: 7,
      projectRevision: 4,
      liveObjectId: 'live-1',
    });
  });

  it('aborts blueLive library transfer if grid structure changes during flush or preview', async () => {
    acceptProjectDocumentRevision(7, 2);
    window.blueAPI.commitProjectDocumentPatches = vi.fn().mockResolvedValue({
      revision: 3,
      sessionId: 7,
      changed: true,
      documentId: 'doc-7',
      stateId: 'state-3',
      patchChanged: [true],
    });
    useProjectStore.setState({
      loaded: true,
      sessionId: 7,
      documentId: 'doc-7',
      isDirty: false,
      blueLive: {
        tempo: 120,
        repeat: 4,
        repeatEnabled: false,
        commandLine: '',
        commandLineEnabled: false,
        commandLineOverride: false,
        liveCodeText: '',
        bins: {
          columns: 2,
          rows: 2,
          cells: [
            [null, null],
            [null, null],
          ],
        },
        sets: [],
      },
    });
    let resolvePreview!: (value: Awaited<ReturnType<typeof previewLibraryTransfer>>) => void;
    previewLibraryTransfer.mockImplementationOnce(
      () =>
        new Promise((resolve) => {
          resolvePreview = resolve;
        }),
    );

    const transferPromise = useLibraryStore.getState().transferToProject(
      {
        kind: 'clipboard',
        source: { kind: 'buffer', clipboardId: 'buf-1', libraryType: 'soundObject' },
      },
      {
        kind: 'blueLive',
        projectSessionId: 7,
        projectRevision: 2,
        liveCell: { column: 0, row: 1, expectedLiveObjectId: null },
      },
    );
    await Promise.resolve();
    await Promise.resolve();

    useProjectStore.getState().applyBlueLivePatch({ type: 'removeRow', index: 0 });
    resolvePreview({
      ok: true,
      value: {
        previewToken: 'tok-bl',
        item: {
          key: { scope: 'user', libraryType: 'soundObject', nodeId: 's-1' },
          displayName: 'Pad',
          libraryType: 'soundObject',
          scope: 'user',
          objectType: 'GenericScore',
          supportStatus: 'supported',
          supportMessage: null,
          fields: {},
          dependencies: { itemOwned: [], unresolvedExternal: [] },
        },
        target: {
          kind: 'blueLive',
          projectSessionId: 7,
          projectRevision: 2,
          liveCell: { column: 0, row: 1, expectedLiveObjectId: null },
        },
        requestedMode: 'independent',
        allowedModes: ['independent'],
        canApply: true,
        blockingReasons: [],
      },
    });

    expect(await transferPromise).toBe(false);
    expect(applyLibraryTransfer).not.toHaveBeenCalled();
  });

  it('includes expectedColumns and expectedRows for idle blueLive transferToProject', async () => {
    acceptProjectDocumentRevision(7, 2);
    useProjectStore.setState({
      loaded: true,
      sessionId: 7,
      documentId: 'doc-7',
      isDirty: false,
      blueLive: {
        tempo: 120,
        repeat: 4,
        repeatEnabled: false,
        commandLine: '',
        commandLineEnabled: false,
        commandLineOverride: false,
        liveCodeText: '',
        bins: {
          columns: 3,
          rows: 4,
          cells: Array.from({ length: 3 }, () => Array.from({ length: 4 }, () => null)),
        },
        sets: [],
      },
    });
    previewLibraryTransfer.mockResolvedValueOnce({
      ok: true,
      value: {
        previewToken: 'tok-bl-idle',
        item: {
          key: { scope: 'user', libraryType: 'soundObject', nodeId: 's-1' },
          displayName: 'Pad',
          libraryType: 'soundObject',
          scope: 'user',
          objectType: 'GenericScore',
          supportStatus: 'supported',
          supportMessage: null,
          fields: {},
          dependencies: { itemOwned: [], unresolvedExternal: [] },
        },
        target: {
          kind: 'blueLive',
          projectSessionId: 7,
          projectRevision: 2,
          liveCell: {
            column: 1,
            row: 2,
            expectedLiveObjectId: null,
            expectedColumns: 3,
            expectedRows: 4,
          },
        },
        requestedMode: 'independent',
        allowedModes: ['independent'],
        canApply: true,
        blockingReasons: [],
      },
    });
    applyLibraryTransfer.mockResolvedValueOnce({
      ok: true,
      value: {
        message: 'Inserted Pad.',
        diagnostics: [],
        warnings: [],
      },
    });

    const applied = await useLibraryStore.getState().transferToProject(
      {
        kind: 'clipboard',
        source: { kind: 'buffer', clipboardId: 'buf-1', libraryType: 'soundObject' },
      },
      {
        kind: 'blueLive',
        projectSessionId: 7,
        projectRevision: 2,
        liveCell: { column: 1, row: 2, expectedLiveObjectId: null },
      },
    );

    expect(applied).toBe(true);
    expect(previewLibraryTransfer).toHaveBeenCalledWith({
      source: {
        kind: 'clipboard',
        source: { kind: 'buffer', clipboardId: 'buf-1', libraryType: 'soundObject' },
      },
      target: {
        kind: 'blueLive',
        projectSessionId: 7,
        projectRevision: 2,
        liveCell: {
          column: 1,
          row: 2,
          expectedLiveObjectId: null,
          expectedColumns: 3,
          expectedRows: 4,
        },
      },
      mode: 'independent',
    });
    expect(applyLibraryTransfer).toHaveBeenCalledWith('tok-bl-idle');
  });

  it.each(['grid change', 'cancel while saving'] as const)(
    'aborts a pending Blue Live transfer after %s',
    async (scenario) => {
      acceptProjectDocumentRevision(7, 2);
      window.blueAPI.commitProjectDocumentPatches = vi.fn().mockResolvedValue({
        revision: 3,
        sessionId: 7,
        changed: true,
        documentId: 'doc-7',
        stateId: 'state-3',
        patchChanged: [true],
      });
      useProjectStore.setState({
        loaded: true,
        sessionId: 7,
        documentId: 'doc-7',
        isDirty: false,
        blueLive: {
          tempo: 120,
          repeat: 4,
          repeatEnabled: false,
          commandLine: '',
          commandLineEnabled: false,
          commandLineOverride: false,
          liveCodeText: '',
          bins: {
            columns: 2,
            rows: 2,
            cells: [
              [null, null],
              [null, null],
            ],
          },
          sets: [],
        },
      });
      previewLibraryTransfer.mockResolvedValueOnce({
        ok: true,
        value: {
          previewToken: 'tok-bl-modal',
          item: {
            key: { scope: 'user', libraryType: 'soundObject', nodeId: 's-1' },
            displayName: 'Pad',
            libraryType: 'soundObject',
            scope: 'user',
            objectType: 'GenericScore',
            supportStatus: 'supported',
            supportMessage: null,
            fields: {},
            dependencies: { itemOwned: [], unresolvedExternal: [] },
          },
          target: {
            kind: 'blueLive',
            projectSessionId: 7,
            projectRevision: 2,
            liveCell: {
              column: 0,
              row: 1,
              expectedLiveObjectId: null,
              expectedColumns: 2,
              expectedRows: 2,
            },
          },
          requestedMode: 'independent',
          allowedModes: ['independent', 'sharedInstance'],
          canApply: true,
          blockingReasons: [],
        },
      });

      expect(
        await useLibraryStore.getState().transferToProject(
          {
            kind: 'clipboard',
            source: { kind: 'buffer', clipboardId: 'buf-1', libraryType: 'soundObject' },
          },
          {
            kind: 'blueLive',
            projectSessionId: 7,
            projectRevision: 2,
            liveCell: { column: 0, row: 1, expectedLiveObjectId: null },
          },
        ),
      ).toBe(true);
      expect(useLibraryStore.getState().transferPreview).not.toBeNull();

      if (scenario === 'grid change') {
        useProjectStore.getState().applyBlueLivePatch({ type: 'removeRow', index: 0 });
        expect(await useLibraryStore.getState().applyTransfer()).toBe(false);
      } else {
        let acknowledge!: (receipt: {
          revision: number;
          sessionId: number;
          changed: boolean;
          patchChanged: boolean[];
        }) => void;
        const commit = vi.fn(
          () =>
            new Promise<Parameters<typeof acknowledge>[0]>((resolve) => {
              acknowledge = resolve;
            }),
        );
        window.blueAPI.commitProjectDocumentPatches = commit;
        window.blueAPI.getProjectDocument = vi.fn().mockResolvedValue(null);
        useProjectStore
          .getState()
          .applyBlueLivePatch({ type: 'updateTempoRepeat', patch: { tempo: 120 } });
        const applying = useLibraryStore.getState().applyTransfer('independent');
        await vi.waitFor(() => expect(commit).toHaveBeenCalledOnce());
        useLibraryStore.getState().cancelTransfer();
        acknowledge({ revision: 2, sessionId: 7, changed: false, patchChanged: [false] });
        expect(await applying).toBe(false);
      }
      expect(applyLibraryTransfer).not.toHaveBeenCalled();
      expect(useLibraryStore.getState().transferPreview).toBeNull();
      expect(useLibraryStore.getState().transferSource).toBeNull();
      expect(useLibraryStore.getState().transferBlueLiveGridVersion).toBeNull();
    },
  );
});

describe('Library clipboard provenance for Clips paste', () => {
  function sharedNode(libraryId: string): LibraryBrowseNode {
    return {
      ...item,
      key: {
        scope: 'projectShared',
        libraryType: 'soundObject',
        projectSessionId: 7,
        locator: {
          kind: 'soundObject',
          libraryId,
          persistedFingerprint: {
            canonicalHash: libraryId,
            displayName: 'Shared phrase',
            objectType: 'GenericScore',
          },
        },
      },
      scope: 'projectShared',
      libraryType: 'soundObject',
      nodeId: libraryId,
      revision: libraryId,
      displayName: 'Shared phrase',
      breadcrumb: ['Project SoundObjects', 'Shared phrase'],
      objectType: 'GenericScore',
    };
  }

  const latest = () => useSoundObjectClipboardIntent.getState().latest;

  it('keeps the last clipboard intent when a Library copy is invalid or publication fails', async () => {
    const store = useLibraryStore.getState();
    const score = new GenericScore();
    useScoreSelectionStore.getState().copySelected([
      {
        objectId: 'phrase',
        objectType: 'GenericScore',
        name: 'Phrase',
        startBeats: 0,
        durationBeats: 1,
        backgroundColor: 0,
        isContainer: false,
        layerIndex: 0,
        groupId: 'track',
        serializedXml: score.saveAsXML().toXml(),
      },
    ]);
    const previous = latest();
    expect(await store.captureClipboard({ ...item, nodeKind: 'root' }, 'copy')).toBe(false);
    expect(latest()).toBe(previous);

    const pending = Promise.withResolvers<boolean>();
    setLibraryClipboard.mockImplementationOnce(() => pending.promise);
    const copying = store.captureClipboard(item, 'copy');
    expect(latest()).toBe(previous);
    pending.resolve(false);
    expect(await copying).toBe(false);
    expect(latest()).toBe(previous);
  });

  it('keeps a newer Score copy when an earlier Library publication succeeds late', async () => {
    const store = useLibraryStore.getState();
    const pending = Promise.withResolvers<boolean>();
    setLibraryClipboard.mockImplementationOnce(() => pending.promise);
    const copying = store.captureClipboard(item, 'copy');
    const generation = useScoreSelectionStore.getState().copySelected([]);
    pending.resolve(true);
    expect(await copying).toBe(true);
    expect(latest()).toEqual({ kind: 'score', generation, pending: false });
    expect(useLibraryStore.getState().clipboard?.source).toMatchObject({ nodeId: item.nodeId });
  });

  it('keeps explicit Library and Score copies in order when the Score Instance export finishes late', async () => {
    const library = new SoundObjectLibrary();
    const definition = new GenericScore();
    const wrapper = new Instance();
    wrapper.setSoundObject(definition);
    wrapper.setLibraryId(library.addObject(definition));
    wrapper.setName('Editable Score wrapper');
    const entry = {
      objectId: 'score-instance',
      objectType: 'Instance',
      name: wrapper.getName(),
      startBeats: 1,
      durationBeats: 4,
      backgroundColor: wrapper.getBackgroundColor(),
      layerIndex: 0,
      groupId: 'track-group',
      isContainer: false,
      serializedXml: wrapper.saveAsXML(clipboardSaveRefs(library)).toXml(),
    };
    const exportToLibrary = Promise.withResolvers<{
      ok: true;
      value: LibraryInteractionClipboard;
    }>();
    window.blueAPI.captureScoreSoundObjectClipboard = vi.fn(() => exportToLibrary.promise);
    const request = {
      projectSessionId: 7,
      projectRevision: 2,
      selectionId: entry.objectId,
      location: { rootGroupIndex: 0, containerPath: [], layerIndex: 0, objectIndex: 0 },
    };
    const exportedClipboard: LibraryInteractionClipboard = {
      operation: 'copy',
      source: { kind: 'buffer', clipboardId: 'score-export', libraryType: 'soundObject' },
      capturedAt: 100,
    };

    const score = useScoreSelectionStore.getState();
    const store = useLibraryStore.getState();
    const older = score.copySelected([entry]);
    expect(latest()).toEqual({ kind: 'score', generation: older, pending: false });
    const capturing = store.captureScoreSoundObject(request);

    const first = sharedNode('first-definition');
    expect(await store.captureClipboard(first, 'copy')).toBe(true);
    const firstLibraryCopy = latest();
    expect(firstLibraryCopy).toMatchObject({
      kind: 'library',
      clipboard: { source: { kind: 'library', key: first.key, revision: first.revision } },
    });

    exportToLibrary.resolve({ ok: true, value: exportedClipboard });
    expect(await capturing).toBe(true);
    expect(useLibraryStore.getState().clipboard).toEqual(exportedClipboard);
    expect(latest()).toBe(firstLibraryCopy);

    const newer = score.copySelected([entry]);
    expect(await store.captureScoreSoundObject(request)).toBe(true);
    expect(latest()).toEqual({ kind: 'score', generation: newer, pending: false });
    expect(useScoreSelectionStore.getState().clipboard).toEqual([entry]);

    const second = sharedNode('second-definition');
    expect(await store.captureClipboard(second, 'copy')).toBe(true);
    expect(latest()).toMatchObject({
      kind: 'library',
      clipboard: { source: { kind: 'library', key: second.key, revision: second.revision } },
    });
  });

  it('keeps an incompatible latest copy or detached cut buffer as the latest intent', async () => {
    const store = useLibraryStore.getState();
    const node = sharedNode('definition');
    expect(await store.captureClipboard(node, 'copy')).toBe(true);
    const first = latest();
    expect(first?.kind === 'library' && clipboardLinksProjectDefinition(first.clipboard)).toBe(
      true,
    );

    expect(await store.captureClipboard(item, 'copy')).toBe(true);
    const incompatible = latest();
    if (incompatible?.kind !== 'library') throw new Error('Missing Library copy intent');
    expect(clipLibraryPasteDisabled(incompatible.clipboard)).toMatch(/copy a SoundObject/i);
    expect(incompatible.clipboard?.source).toMatchObject({ libraryType: 'instrument' });

    expect(await store.captureClipboard(node, 'cut')).toBe(true);
    const detached = latest();
    if (detached?.kind !== 'library') throw new Error('Missing Library cut intent');
    expect(detached.clipboard).toMatchObject({
      operation: 'cut',
      source: { kind: 'buffer', libraryType: 'soundObject' },
    });
    expect(clipLibraryPasteDisabled(detached.clipboard)).toMatch(/still present in the Library/i);
  });

  it('retains the exact removed definition so main rejects it without substituting another clipboard', async () => {
    const store = useLibraryStore.getState();
    await store.initialize();
    const removed = sharedNode('removed-definition');
    expect(await store.captureClipboard(removed, 'copy')).toBe(true);
    const captured = latest();
    if (captured?.kind !== 'library' || !captured.clipboard)
      throw new Error('Missing copy of the removed definition');
    const fallback: LibraryInteractionClipboard = {
      operation: 'copy',
      source: { kind: 'userNode', libraryType: 'soundObject', nodeId: 'other-phrase', revision: 1 },
      capturedAt: 1,
    };
    snapshotListener?.({ ...snapshot, contentRevision: 4, clipboard: fallback });
    expect(useLibraryStore.getState().clipboard).toEqual(fallback);
    expect(latest()).toBe(captured);

    const rejectedPreview = vi.fn().mockResolvedValue({
      ok: false,
      error: { code: 'not-found', message: 'The copied definition was removed.', retryable: false },
    });
    window.blueAPI.previewLibraryTransfer = rejectedPreview;
    const target = {
      kind: 'clipsBin',
      projectSessionId: 7,
      projectRevision: 2,
      sceneId: 'verse',
      track: {
        rootGroupId: 'track-group',
        trackId: 'track',
        projectSessionId: 7,
        projectRevision: 2,
      },
      expected: { kind: 'keep' },
    } as const;
    expect(
      await store.transferToProject(
        { kind: 'clipboard', source: captured.clipboard.source },
        target,
      ),
    ).toBe(false);
    expect(rejectedPreview).toHaveBeenCalledExactlyOnceWith(
      expect.objectContaining({
        source: {
          kind: 'clipboard',
          source: { kind: 'library', key: removed.key, revision: removed.revision },
        },
        target,
      }),
    );
    expect(applyLibraryTransfer).not.toHaveBeenCalled();
    expect(latest()).toBe(captured);
  });
});
