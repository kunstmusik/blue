import {
  beginSoundObjectClipboardAction,
  clearLibraryClipboardIntent,
  clearPublishedLibraryClipboardIntent,
  finishLibraryClipboardAction,
} from './sound-object-clipboard-intent';
import { formatLibraryError, formatXmlDiagnostics } from '../../shared/xml-diagnostics';
import { create } from 'zustand';
import {
  LIBRARY_TYPES,
  getLibraryTransferSourceType,
  type LibraryBrowseNode,
  type BrowseLibraryResult,
  type BrowseLibraryRequest,
  type LibraryChangedEvent,
  type LibraryInteractionClipboard,
  type MixerSendClipboard,
  type SharedLibraryClipboard,
  type LibraryResult,
  type LibraryExactTransferTarget,
  type LibraryInsertionMode,
  type LibraryTransferPreview,
  type LibraryTransferSourceReference,
  type LibraryItemKey,
  type LibrarySearchResult,
  type LibraryServiceSnapshot,
  type LibraryType,
  type UserLibraryMutation,
  type LibraryMutationPreview,
  type ManualLibraryImportPreview,
  type ManualLibraryImportResult,
  type ScoreTimelineSoundObjectRequest,
  type TrackInstrumentClipboardRequest,
  type BlueLiveSoundObjectClipboardRequest,
  type CapturableLibraryTransferSource,
} from '../../shared/unified-library';
import { libraryEditorPanelId, useLibraryEditorStore } from './library-editor-store';
import { useWorkbenchStore } from './workbench-store';
import { useBsbClipboardStore } from './bsb-clipboard-store';
import {
  flushProjectDocumentPatches,
  getBlueLiveGridStructureVersion,
  getProjectDocumentRevision,
  hasPendingProjectDocumentPatches,
  useProjectStore,
} from './project-store';
import { toast } from 'sonner';

const EMPTY_NODES: Record<LibraryType, LibraryBrowseNode[]> = {
  instrument: [],
  udo: [],
  soundObject: [],
  effect: [],
};

function receiveSharedCopyBuffers(snapshot: LibraryServiceSnapshot): void {
  if (snapshot.bsbClipboard !== undefined) {
    useBsbClipboardStore.getState().receiveClipboard(snapshot.bsbClipboard);
  }
}

function toClipboardState(clipboard: SharedLibraryClipboard | null) {
  return clipboard && 'kind' in clipboard
    ? { clipboard: null, mixerSendClipboard: clipboard }
    : { clipboard, mixerSendClipboard: null };
}

function canRecordLibraryCopy(
  current: SharedLibraryClipboard | null | undefined,
  previous: SharedLibraryClipboard | null | undefined,
  copied: LibraryInteractionClipboard,
): boolean {
  // An IPC reply can arrive after a newer clipboard broadcast. The reply still
  // reports success, but it no longer owns the local SoundObject copy intent.
  return (
    current === previous ||
    (!!current &&
      'source' in current &&
      current.operation === copied.operation &&
      current.capturedAt === copied.capturedAt &&
      current.objectType === copied.objectType &&
      JSON.stringify(current.source) === JSON.stringify(copied.source))
  );
}

async function captureWithSettledProject<T extends { readonly projectRevision: number }, R>(
  request: T,
  invoke: (settledRequest: T) => Promise<LibraryResult<R>>,
): Promise<LibraryResult<R>> {
  let settledRequest = request;
  if (
    typeof hasPendingProjectDocumentPatches === 'function' &&
    hasPendingProjectDocumentPatches()
  ) {
    try {
      const settledRevision = await flushProjectDocumentPatches();
      if (settledRevision > request.projectRevision) {
        settledRequest = { ...request, projectRevision: settledRevision };
      }
    } catch (error) {
      return {
        ok: false,
        error: {
          code: 'storage-failure',
          message: error instanceof Error ? error.message : 'Unable to save project changes.',
          retryable: true,
        },
      };
    }
  }
  return invoke(settledRequest);
}

interface LibraryState {
  snapshot: LibraryServiceSnapshot | null;
  initialized: boolean;
  loading: boolean;
  error: string | null;
  typeFilter: LibraryType | 'all';
  query: string;
  scrollTop: number;
  nodesByType: Record<LibraryType, LibraryBrowseNode[]>;
  userRootsByType: Record<LibraryType, LibraryBrowseNode | null>;
  childrenByParent: Record<string, LibraryBrowseNode[]>;
  searchResults: LibrarySearchResult[];
  nextSearchCursor: string | null;
  selectedKey: LibraryItemKey | null;
  clipboard: LibraryInteractionClipboard | null;
  mixerSendClipboard: MixerSendClipboard | null;
  transferPreview: LibraryTransferPreview | null;
  transferSource: LibraryTransferSourceReference | null;
  transferBlueLiveGridVersion: number | null;
  deletePreview: (LibraryMutationPreview & { readonly displayName: string }) | null;
  importPreview: ManualLibraryImportPreview | null;
  importResult: ManualLibraryImportResult | null;
  initialize: () => Promise<void>;
  dispose: () => void;
  reset: () => void;
  refresh: () => Promise<void>;
  setTypeFilter: (filter: LibraryType | 'all') => void;
  setQuery: (query: string) => void;
  runSearch: (append?: boolean) => Promise<void>;
  loadMoreSearchResults: () => Promise<void>;
  expandNode: (node: LibraryBrowseNode) => Promise<void>;
  selectItem: (key: LibraryItemKey) => Promise<void>;
  captureClipboard: (node: LibraryBrowseNode, operation: 'copy' | 'cut') => Promise<boolean>;
  captureMixerSend: (clipboard: MixerSendClipboard) => Promise<boolean>;
  captureScoreSoundObject: (request: ScoreTimelineSoundObjectRequest) => Promise<boolean>;
  captureTrackInstrument: (request: TrackInstrumentClipboardRequest) => Promise<boolean>;
  captureBlueLiveSoundObject: (request: BlueLiveSoundObjectClipboardRequest) => Promise<boolean>;
  addScoreSoundObjectToProjectLibrary: (
    request: ScoreTimelineSoundObjectRequest,
  ) => Promise<boolean>;
  cancelClipboard: () => void;
  pasteInto: (parent: LibraryBrowseNode) => Promise<boolean>;
  transferToUser: (
    source: LibraryTransferSourceReference,
    parent: LibraryBrowseNode,
  ) => Promise<boolean>;
  moveUserNode: (source: LibraryBrowseNode, destination: LibraryBrowseNode) => Promise<boolean>;
  transferToProject: (
    source: LibraryTransferSourceReference,
    target: LibraryExactTransferTarget,
    mode?: LibraryInsertionMode,
  ) => Promise<boolean>;
  applyTransfer: (mode?: LibraryInsertionMode) => Promise<boolean>;
  cancelTransfer: () => void;
  prepareDelete: (node: LibraryBrowseNode) => Promise<boolean>;
  confirmDelete: (decision: 'save' | 'discard') => Promise<boolean>;
  cancelDelete: () => void;
  applyMutation: (mutation: UserLibraryMutation) => Promise<boolean>;
  openEditor: (key: LibraryItemKey, pinned?: boolean) => Promise<void>;
  selectImportFiles: () => Promise<void>;
  selectImportDirectory: () => Promise<void>;
  executeImport: (folderSelections?: Readonly<Record<string, string>>) => Promise<void>;
  cancelImport: () => void;
  importInstrumentToFolder: (parent: LibraryBrowseNode) => Promise<boolean>;
  exportInstrument: (node: LibraryBrowseNode) => Promise<boolean>;
  exportCurrent: () => Promise<void>;
  exportAll: () => Promise<void>;
  retryRecovery: () => Promise<void>;
  restoreBackup: () => Promise<void>;
  createFreshDatabase: () => Promise<void>;
}

let searchTimer: ReturnType<typeof setTimeout> | null = null;
let unsubscribeSnapshot: (() => void) | null = null;
let unsubscribeChanged: (() => void) | null = null;
let initializeGeneration = 0;
let refreshGeneration = 0;
let searchGeneration = 0;
// Cancel and replacement invalidate pending work before it can submit a preview token.
let transferGeneration = 0;
const expandGenerations = new Map<string, number>();

async function browseAllChildren(
  parent: BrowseLibraryRequest['parent'],
): Promise<LibraryResult<BrowseLibraryResult>> {
  const children: LibraryBrowseNode[] = [];
  const seenNodeIds = new Set<string>();
  const seenCursors = new Set<string>();
  let cursor: string | undefined;
  let contentRevision: number | undefined;
  let browseParent: LibraryBrowseNode | null = null;

  do {
    const result = await window.blueAPI.browseLibraries({
      parent,
      cursor,
      limit: 500,
      ...(contentRevision === undefined ? {} : { expectedContentRevision: contentRevision }),
    });
    if (!result.ok) return result;
    contentRevision ??= result.value.contentRevision;
    browseParent ??= result.value.parent;
    for (const child of result.value.children) {
      if (!seenNodeIds.has(child.nodeId)) {
        seenNodeIds.add(child.nodeId);
        children.push(child);
      }
    }
    const nextCursor = result.value.nextCursor ?? undefined;
    if (nextCursor && seenCursors.has(nextCursor)) {
      return {
        ok: false,
        error: {
          code: 'stale-cursor',
          message: 'Library browse returned a repeated cursor.',
          retryable: true,
        },
      };
    }
    if (nextCursor) seenCursors.add(nextCursor);
    cursor = nextCursor;
  } while (cursor);

  if (!browseParent || contentRevision === undefined) {
    return {
      ok: false,
      error: {
        code: 'storage-failure',
        message: 'Library browse returned no parent.',
        retryable: true,
      },
    };
  }
  return {
    ok: true,
    value: { contentRevision, parent: browseParent, children, nextCursor: null },
  };
}

function findUserNode(state: LibraryState, nodeId: string): LibraryBrowseNode | null {
  for (const root of Object.values(state.userRootsByType)) {
    if (root?.nodeId === nodeId) return root;
  }
  for (const children of Object.values(state.childrenByParent)) {
    const match = children.find((node) => node.nodeId === nodeId);
    if (match) return match;
  }
  return null;
}

function initialState() {
  return {
    snapshot: null,
    initialized: false,
    loading: false,
    error: null,
    typeFilter: 'all' as const,
    query: '',
    scrollTop: 0,
    nodesByType: { ...EMPTY_NODES },
    userRootsByType: { instrument: null, udo: null, soundObject: null, effect: null },
    childrenByParent: {},
    searchResults: [],
    nextSearchCursor: null,
    selectedKey: null,
    clipboard: null,
    mixerSendClipboard: null,
    transferPreview: null,
    transferSource: null,
    transferBlueLiveGridVersion: null,
    deletePreview: null,
    importPreview: null,
    importResult: null,
  };
}

export const useLibraryStore = create<LibraryState>((set, get) => ({
  ...initialState(),

  initialize: async () => {
    if (get().initialized || get().loading) return;
    const generation = ++initializeGeneration;
    set({ loading: true, error: null });
    let receivedSnapshot = false;
    const receiveSnapshot = (snapshot: LibraryServiceSnapshot) => {
      if (generation !== initializeGeneration) return;
      receivedSnapshot = true;
      receiveSharedCopyBuffers(snapshot);
      const state = get();
      const projectChanged = state.snapshot?.projectSessionId !== snapshot.projectSessionId;
      const clipboardState =
        snapshot.clipboard === undefined ? undefined : toClipboardState(snapshot.clipboard);
      if (clipboardState?.clipboard === null && state.clipboard)
        clearPublishedLibraryClipboardIntent();
      set({
        snapshot,
        ...clipboardState,
        ...(projectChanged ? { selectedKey: null } : {}),
      });
      if (state.initialized && projectChanged) void get().refresh();
    };
    try {
      unsubscribeSnapshot?.();
      unsubscribeChanged?.();
      unsubscribeSnapshot = window.blueAPI.onLibraryServiceSnapshot(receiveSnapshot);
      const snapshot = await window.blueAPI.getLibraryServiceSnapshot();
      if (generation !== initializeGeneration) return;
      if (!receivedSnapshot) receiveSnapshot(snapshot);
      set({ initialized: true });
      unsubscribeChanged = window.blueAPI.onLibraryChanged((event: LibraryChangedEvent) => {
        if ((get().snapshot?.contentRevision ?? 0) > event.contentRevision) return;
        void get().refresh();
      });
      await get().refresh();
    } catch (error) {
      if (generation === initializeGeneration)
        set({ error: error instanceof Error ? error.message : 'Unable to load Libraries' });
    } finally {
      if (generation === initializeGeneration) set({ loading: false });
    }
  },

  dispose: () => {
    if (searchTimer) clearTimeout(searchTimer);
    searchTimer = null;
    unsubscribeSnapshot?.();
    unsubscribeChanged?.();
    unsubscribeSnapshot = null;
    unsubscribeChanged = null;
    initializeGeneration += 1;
    refreshGeneration += 1;
    searchGeneration += 1;
    transferGeneration += 1;
    expandGenerations.clear();
    set({ initialized: false, loading: false });
  },

  reset: () => {
    get().dispose();
    set(initialState());
  },

  refresh: async () => {
    const generation = ++refreshGeneration;
    const previous = get();
    const userResults = await Promise.all(
      LIBRARY_TYPES.map((libraryType) =>
        window.blueAPI.browseLibraries({ parent: { scope: 'user', libraryType }, limit: 1 }),
      ),
    );
    if (generation !== refreshGeneration) return;

    const nodesByType = { ...previous.nodesByType };
    const userRootsByType = { ...previous.userRootsByType };
    const errors: string[] = [];
    LIBRARY_TYPES.forEach((type, index) => {
      const result = userResults[index];
      if (!result?.ok) {
        errors.push(
          (result ? formatLibraryError(result.error) : undefined) ??
            `Unable to browse ${type} Libraries.`,
        );
        return;
      }
      userRootsByType[type] = result.value.parent;
      if (!previous.childrenByParent[result.value.parent.nodeId]) nodesByType[type] = [];
    });

    set({ nodesByType, userRootsByType, error: errors.length > 0 ? errors.join(' ') : null });

    const loadedParents = Object.keys(previous.childrenByParent)
      .map((nodeId) => {
        const refreshedRoot = Object.values(userRootsByType).find(
          (node) => node?.nodeId === nodeId,
        );
        return refreshedRoot ?? findUserNode(previous, nodeId);
      })
      .filter((node): node is LibraryBrowseNode => node !== null && node.scope === 'user');
    const loadedResults = await Promise.all(
      loadedParents.map(async (node) => ({
        node,
        result: await browseAllChildren({
          scope: 'user',
          libraryType: node.libraryType,
          nodeId: node.nodeId,
        }),
      })),
    );
    if (generation !== refreshGeneration) return;
    set((state) => {
      const childrenByParent = { ...state.childrenByParent };
      const nextNodesByType = { ...state.nodesByType };
      const refreshErrors = [...errors];
      for (const { node, result } of loadedResults) {
        if (!result.ok) {
          if (result.error.code === 'not-found') {
            delete childrenByParent[node.nodeId];
            continue;
          }
          refreshErrors.push(formatLibraryError(result.error));
          continue;
        }
        const children = [...result.value.children];
        childrenByParent[node.nodeId] = children;
        if (node.nodeKind === 'root') nextNodesByType[node.libraryType] = children;
      }
      return {
        childrenByParent,
        nodesByType: nextNodesByType,
        error: refreshErrors.length > 0 ? refreshErrors.join(' ') : null,
      };
    });
    if (get().query.trim()) await get().runSearch(false);
  },

  setTypeFilter: (typeFilter) => {
    set({ typeFilter });
    searchGeneration += 1;
    if (get().query.trim()) void get().runSearch(false);
  },

  setQuery: (query) => {
    searchGeneration += 1;
    set({ query, nextSearchCursor: null });
    if (searchTimer) clearTimeout(searchTimer);
    if (!query.trim()) {
      set({ searchResults: [], nextSearchCursor: null });
      searchTimer = null;
      return;
    }
    searchTimer = setTimeout(() => {
      searchTimer = null;
      void get().runSearch(false);
    }, 150);
  },

  runSearch: async (append = false) => {
    const state = get();
    const query = state.query.trim();
    if (!query) return;
    const cursor = append ? (state.nextSearchCursor ?? undefined) : undefined;
    if (append && !cursor) return;
    const generation = ++searchGeneration;
    const typeFilter = state.typeFilter;
    const result = await window.blueAPI.searchLibraries({
      query,
      typeFilter,
      projectSessionId: null,
      cursor,
      limit: 100,
    });
    if (
      generation !== searchGeneration ||
      get().query.trim() !== query ||
      get().typeFilter !== typeFilter
    )
      return;
    if (!result.ok) {
      set({ error: formatLibraryError(result.error) });
      return;
    }
    set((current) => ({
      searchResults: append
        ? [...current.searchResults, ...result.value.results]
        : [...result.value.results],
      nextSearchCursor: result.value.nextCursor,
      error: null,
    }));
  },

  loadMoreSearchResults: async () => get().runSearch(true),

  expandNode: async (node) => {
    if (!node.hasChildren || node.nodeKind === 'item') return;
    if (node.scope !== 'user') return;
    const generation = (expandGenerations.get(node.nodeId) ?? 0) + 1;
    expandGenerations.set(node.nodeId, generation);
    const refreshAtStart = refreshGeneration;
    const result = await browseAllChildren({
      scope: 'user',
      libraryType: node.libraryType,
      nodeId: node.nodeId,
    });
    if (expandGenerations.get(node.nodeId) !== generation || refreshAtStart !== refreshGeneration)
      return;
    if (!result.ok) {
      set({ error: formatLibraryError(result.error) });
      return;
    }
    set((state) => {
      const children = [...result.value.children];
      return {
        childrenByParent: { ...state.childrenByParent, [node.nodeId]: children },
        ...(node.nodeKind === 'root'
          ? { nodesByType: { ...state.nodesByType, [node.libraryType]: children } }
          : {}),
        error: null,
      };
    });
  },

  selectItem: async (key) => {
    set({ selectedKey: key, error: null });
    await get().openEditor(key, false);
  },

  captureClipboard: async (node, operation) => {
    if (node.revision === undefined || node.nodeKind === 'root') return false;
    if (node.scope === 'user' && typeof node.revision !== 'number') return false;
    if (node.scope !== 'user' && (node.nodeKind !== 'item' || !node.key)) return false;
    const source: CapturableLibraryTransferSource =
      node.scope === 'user'
        ? {
            kind: 'userNode' as const,
            libraryType: node.libraryType,
            nodeId: node.nodeId,
            revision: node.revision as number,
          }
        : {
            kind: 'library' as const,
            key: node.key!,
            revision: node.revision,
          };
    if (operation === 'copy') {
      const generation = beginSoundObjectClipboardAction('library');
      const previousClipboard = get().snapshot?.clipboard;
      const clipboard: LibraryInteractionClipboard = {
        operation,
        source,
        capturedAt: Date.now(),
        objectType: node.objectType,
      };
      const publishClipboard = window.blueAPI.setLibraryClipboard;
      if (typeof publishClipboard === 'function') {
        try {
          if (!(await publishClipboard(clipboard))) return false;
        } catch {
          return false;
        }
      }
      const currentClipboard = get().snapshot?.clipboard;
      if (
        canRecordLibraryCopy(currentClipboard, previousClipboard, clipboard) &&
        finishLibraryClipboardAction(generation, clipboard)
      ) {
        set({
          ...(currentClipboard === undefined ? toClipboardState(clipboard) : {}),
          error: null,
        });
      }
      return true;
    }

    let confirmationToken: string;
    if (source.kind === 'userNode') {
      const preview = await window.blueAPI.prepareLibraryMutation({
        type: 'deleteNode',
        nodeId: source.nodeId,
        expectedRevision: source.revision,
      });
      if (!preview.ok) {
        set({ error: formatLibraryError(preview.error) });
        toast.error(formatLibraryError(preview.error));
        return false;
      }
      if (preview.value.dirtyEditorSessionIds.length > 0) {
        const message = 'Save or discard dirty Library Item editors before cutting this selection.';
        set({ error: message });
        toast.error(message);
        return false;
      }
      confirmationToken = preview.value.confirmationToken;
    } else {
      const selectedKeyAtRequest = get().selectedKey;
      const projectRevisionAtRequest = getProjectDocumentRevision();
      const preview = await window.blueAPI.previewProjectLibraryDelete(source.key);
      if (!preview.ok) {
        set({ error: formatLibraryError(preview.error) });
        toast.error(formatLibraryError(preview.error));
        return false;
      }
      if (source.key.libraryType === 'soundObject' && preview.value.linkedInstanceCount > 0) {
        const targetKey = source.key;
        let decision: Awaited<ReturnType<typeof window.blueAPI.showNativeConfirmation>>;
        try {
          decision = await window.blueAPI.showNativeConfirmation({
            id: 'library-cut-linked-sound-object',
            type: 'warning',
            title: 'Cut SoundObject',
            message: `Cut this SoundObject and remove its project definition plus ${preview.value.linkedInstanceCount} linked instance${preview.value.linkedInstanceCount === 1 ? '' : 's'}?`,
            actions: [
              { id: 'cut', label: 'Cut', role: 'destructive' },
              { id: 'cancel', label: 'Cancel', role: 'cancel' },
            ],
            defaultActionId: 'cancel',
            cancelActionId: 'cancel',
          });
        } catch {
          return false;
        }
        if (decision.actionId !== 'cut' || decision.outcome !== 'selected') return false;

        let revalidatedPreview: Awaited<
          ReturnType<typeof window.blueAPI.previewProjectLibraryDelete>
        >;
        try {
          revalidatedPreview = await window.blueAPI.previewProjectLibraryDelete(targetKey);
        } catch {
          return false;
        }
        if (!revalidatedPreview.ok) {
          set({ error: formatLibraryError(revalidatedPreview.error) });
          toast.error(formatLibraryError(revalidatedPreview.error));
          return false;
        }
        if (
          JSON.stringify(get().selectedKey) !== JSON.stringify(selectedKeyAtRequest) ||
          getProjectDocumentRevision() !== projectRevisionAtRequest ||
          revalidatedPreview.value.linkedInstanceCount !== preview.value.linkedInstanceCount ||
          JSON.stringify(revalidatedPreview.value.locations) !==
            JSON.stringify(preview.value.locations) ||
          revalidatedPreview.value.requiresConfirmation !== preview.value.requiresConfirmation ||
          revalidatedPreview.value.confirmationToken.length === 0
        ) {
          return false;
        }
        confirmationToken = revalidatedPreview.value.confirmationToken;
      } else {
        confirmationToken = preview.value.confirmationToken;
      }
    }

    const generation = beginSoundObjectClipboardAction('library');
    const previousClipboard = get().snapshot?.clipboard;
    const result = await window.blueAPI.cutLibraryToClipboard({ source, confirmationToken });
    if (!result.ok) {
      set({ error: formatLibraryError(result.error) });
      toast.error(formatLibraryError(result.error));
      return false;
    }
    for (const sessionId of result.value.closedEditorSessionIds) {
      useLibraryEditorStore.setState((state) => {
        const sessions = { ...state.sessions };
        delete sessions[sessionId];
        return { sessions };
      });
      useWorkbenchStore.getState().closePanel(libraryEditorPanelId(sessionId));
    }
    const currentClipboard = get().snapshot?.clipboard;
    const isLatest =
      canRecordLibraryCopy(currentClipboard, previousClipboard, result.value.clipboard) &&
      finishLibraryClipboardAction(generation, result.value.clipboard);
    set({
      ...(isLatest && currentClipboard === undefined
        ? toClipboardState(result.value.clipboard)
        : {}),
      selectedKey:
        node.key && JSON.stringify(get().selectedKey) === JSON.stringify(node.key)
          ? null
          : get().selectedKey,
      error: null,
    });
    await get().refresh();
    toast.success(`${node.displayName} cut to the ${node.libraryType} buffer.`);
    return true;
  },

  captureMixerSend: async (clipboard) => {
    try {
      return await window.blueAPI.setLibraryClipboard(clipboard);
    } catch {
      return false;
    }
  },

  captureScoreSoundObject: async (request) => {
    const result = await captureWithSettledProject(request, (settled) =>
      window.blueAPI.captureScoreSoundObjectClipboard(settled),
    );
    if (!result.ok) {
      set({ error: formatLibraryError(result.error) });
      toast.error(formatLibraryError(result.error));
      return false;
    }
    set({
      ...(get().snapshot?.clipboard === undefined ? toClipboardState(result.value) : {}),
      error: null,
    });
    return true;
  },

  captureTrackInstrument: async (request) => {
    const result = await captureWithSettledProject(request, (settled) =>
      window.blueAPI.captureTrackInstrumentClipboard(settled),
    );
    if (!result.ok) {
      set({ error: formatLibraryError(result.error) });
      toast.error(formatLibraryError(result.error));
      return false;
    }
    set({
      ...(get().snapshot?.clipboard === undefined ? toClipboardState(result.value) : {}),
      error: null,
    });
    return true;
  },

  captureBlueLiveSoundObject: async (request) => {
    const result = await captureWithSettledProject(request, (settled) =>
      window.blueAPI.captureBlueLiveSoundObjectClipboard(settled),
    );
    if (!result.ok) {
      set({ error: formatLibraryError(result.error) });
      toast.error(formatLibraryError(result.error));
      return false;
    }
    set({
      ...(get().snapshot?.clipboard === undefined ? toClipboardState(result.value) : {}),
      error: null,
    });
    return true;
  },

  addScoreSoundObjectToProjectLibrary: async (request) => {
    const result = await captureWithSettledProject(request, (settled) =>
      window.blueAPI.addScoreSoundObjectToProjectLibrary(settled),
    );
    if (!result.ok) {
      set({ error: formatLibraryError(result.error) });
      toast.error(formatLibraryError(result.error));
      return false;
    }
    set({ error: null });
    if (result.value.diagnostics?.length)
      toast.warning(formatXmlDiagnostics(result.value.diagnostics));
    toast.success(result.value.message);
    return true;
  },

  cancelClipboard: () => {
    clearLibraryClipboardIntent();
    if (get().snapshot?.clipboard === undefined) set(toClipboardState(null));
    void window.blueAPI.setLibraryClipboard(null);
  },

  pasteInto: async (destination) => {
    const clipboard = get().clipboard;
    if (!clipboard || destination.scope !== 'user') return false;
    let parent = destination;
    if (destination.nodeKind === 'item') {
      if (!destination.parentId) {
        set({ error: 'The destination folder is unavailable.' });
        return false;
      }
      parent = findUserNode(get(), destination.parentId) ?? destination;
      if (parent.nodeKind === 'item') {
        const parentResult = await browseAllChildren({
          scope: 'user',
          libraryType: destination.libraryType,
          nodeId: destination.parentId,
        });
        if (!parentResult.ok) {
          set({ error: formatLibraryError(parentResult.error) });
          return false;
        }
        parent = parentResult.value.parent;
        const parentChildren = [...parentResult.value.children];
        set((state) => ({
          childrenByParent: { ...state.childrenByParent, [parent.nodeId]: parentChildren },
        }));
      }
    }
    if (getLibraryTransferSourceType(clipboard.source) !== parent.libraryType) {
      set({ error: 'Library items can only be pasted within the same library type.' });
      return false;
    }
    if (clipboard.source.kind === 'buffer') {
      const copied = await window.blueAPI.copyLibraryTransferToUser(
        { kind: 'clipboard', source: clipboard.source },
        parent.nodeId,
      );
      if (!copied.ok) {
        set({ error: formatLibraryError(copied.error) });
        toast.error(formatLibraryError(copied.error));
        return false;
      }
      await get().refresh();
      toast.success('Clipboard contents pasted to User Libraries.');
      return true;
    }
    if (clipboard.source.kind === 'userNode') {
      const mutation: UserLibraryMutation = {
        type: 'duplicateNode',
        nodeId: clipboard.source.nodeId,
        expectedRevision: clipboard.source.revision,
        parentId: parent.nodeId,
        ...(typeof parent.revision === 'number' ? { expectedParentRevision: parent.revision } : {}),
      };
      const applied = await get().applyMutation(mutation);
      return applied;
    }
    const copied = await window.blueAPI.copyLibraryTransferToUser(
      { kind: 'clipboard', source: clipboard.source },
      parent.nodeId,
    );
    if (!copied.ok) {
      set({ error: formatLibraryError(copied.error) });
      toast.error(formatLibraryError(copied.error));
      return false;
    }
    await get().refresh();
    toast.success('Item copied to User Libraries.');
    return true;
  },

  transferToUser: async (source, destination) => {
    if (destination.scope !== 'user') return false;
    const parent =
      destination.nodeKind === 'item' && destination.parentId
        ? findUserNode(get(), destination.parentId)
        : destination;
    if (!parent || parent.nodeKind === 'item') {
      set({ error: 'The destination folder is unavailable.' });
      return false;
    }
    const sourceType =
      source.kind === 'clipboard' ? getLibraryTransferSourceType(source.source) : null;
    if (sourceType && sourceType !== parent.libraryType) {
      set({ error: 'Library items can only be pasted within the same library type.' });
      return false;
    }
    const result = await window.blueAPI.copyLibraryTransferToUser(source, parent.nodeId);
    if (!result.ok) {
      set({ error: formatLibraryError(result.error) });
      toast.error(formatLibraryError(result.error));
      return false;
    }
    set({ error: null });
    await get().refresh();
    toast.success('Item copied to User Libraries.');
    return true;
  },

  moveUserNode: async (source, destination) => {
    if (
      source.scope !== 'user' ||
      destination.scope !== 'user' ||
      source.nodeKind === 'root' ||
      destination.nodeKind === 'item' ||
      source.libraryType !== destination.libraryType ||
      source.nodeId === destination.nodeId ||
      typeof source.revision !== 'number'
    )
      return false;
    const applied = await get().applyMutation({
      type: 'moveNode',
      nodeId: source.nodeId,
      expectedRevision: source.revision,
      parentId: destination.nodeId,
      ...(typeof destination.revision === 'number'
        ? { expectedParentRevision: destination.revision }
        : {}),
      targetIndex: get().childrenByParent[destination.nodeId]?.length ?? Number.MAX_SAFE_INTEGER,
    });
    if (applied) toast.success(`${source.displayName} moved to ${destination.displayName}.`);
    return applied;
  },

  transferToProject: async (source, target, mode = 'independent') => {
    const generation = ++transferGeneration;
    const initialBlueLiveGridVersion =
      target.kind === 'blueLive' && typeof getBlueLiveGridStructureVersion === 'function'
        ? getBlueLiveGridStructureVersion()
        : 0;
    const initialBlueLiveBins =
      target.kind === 'blueLive' ? useProjectStore?.getState?.()?.blueLive?.bins : undefined;
    let settledRevision: number;
    try {
      settledRevision = await flushProjectDocumentPatches();
    } catch (error) {
      if (generation !== transferGeneration) return false;
      const message = error instanceof Error ? error.message : 'Unable to save project changes.';
      set({
        error: null,
        transferPreview: null,
        transferSource: null,
        transferBlueLiveGridVersion: null,
      });
      toast.error(message);
      return false;
    }
    if (generation !== transferGeneration) return false;
    const blueLiveBins =
      target.kind === 'blueLive' ? useProjectStore?.getState?.()?.blueLive?.bins : undefined;
    if (
      target.kind === 'blueLive' &&
      ((typeof getBlueLiveGridStructureVersion === 'function' &&
        getBlueLiveGridStructureVersion() !== initialBlueLiveGridVersion) ||
        (initialBlueLiveBins &&
          blueLiveBins &&
          (blueLiveBins.columns !== initialBlueLiveBins.columns ||
            blueLiveBins.rows !== initialBlueLiveBins.rows)))
    ) {
      set({
        error: null,
        transferPreview: null,
        transferSource: null,
        transferBlueLiveGridVersion: null,
      });
      toast.error('The Blue Live cell changed.');
      return false;
    }
    const resolvedBins = initialBlueLiveBins ?? blueLiveBins;
    const baseTarget: LibraryExactTransferTarget =
      target.kind === 'blueLive' && resolvedBins
        ? {
            ...target,
            liveCell: {
              ...target.liveCell,
              expectedColumns: target.liveCell.expectedColumns ?? resolvedBins.columns,
              expectedRows: target.liveCell.expectedRows ?? resolvedBins.rows,
            },
          }
        : target;
    const settledTarget: LibraryExactTransferTarget =
      settledRevision > baseTarget.projectRevision
        ? {
            ...baseTarget,
            projectRevision: settledRevision,
            ...(baseTarget.kind === 'score' &&
            baseTarget.timeContextRevision === String(baseTarget.projectRevision)
              ? { timeContextRevision: String(settledRevision) }
              : {}),
          }
        : baseTarget;
    const result = await window.blueAPI.previewLibraryTransfer({
      source,
      target: settledTarget,
      mode,
    });
    if (generation !== transferGeneration) return false;
    if (!result.ok) {
      set({
        error: null,
        transferPreview: null,
        transferSource: null,
        transferBlueLiveGridVersion: null,
      });
      toast.error(formatLibraryError(result.error));
      return false;
    }
    const afterPreviewBins =
      target.kind === 'blueLive' ? useProjectStore?.getState?.()?.blueLive?.bins : undefined;
    if (
      target.kind === 'blueLive' &&
      ((typeof getBlueLiveGridStructureVersion === 'function' &&
        getBlueLiveGridStructureVersion() !== initialBlueLiveGridVersion) ||
        (resolvedBins &&
          afterPreviewBins &&
          (afterPreviewBins.columns !== resolvedBins.columns ||
            afterPreviewBins.rows !== resolvedBins.rows)))
    ) {
      set({
        error: null,
        transferPreview: null,
        transferSource: null,
        transferBlueLiveGridVersion: null,
      });
      toast.error('The Blue Live cell changed.');
      return false;
    }
    if (!result.value.canApply) {
      set({
        error: null,
        transferPreview: null,
        transferSource: null,
        transferBlueLiveGridVersion: null,
      });
      toast.error(result.value.blockingReasons.join(' '));
      return false;
    }
    if (result.value.allowedModes.length > 1 && mode === 'independent') {
      set({
        transferPreview: result.value,
        transferSource: source,
        transferBlueLiveGridVersion: target.kind === 'blueLive' ? initialBlueLiveGridVersion : null,
        error: null,
      });
      return true;
    }
    set({ transferPreview: null, transferSource: null, transferBlueLiveGridVersion: null });
    const applyResult = await window.blueAPI.applyLibraryTransfer(result.value.previewToken);
    if (generation !== transferGeneration) return applyResult.ok;
    set({ error: null });
    if (!applyResult.ok) {
      toast.error(formatLibraryError(applyResult.error));
      return false;
    }
    toast.success(applyResult.value.message);
    return true;
  },

  applyTransfer: async (mode) => {
    const preview = get().transferPreview;
    if (!preview) return false;
    const generation = ++transferGeneration;
    const expectedGridVersion = get().transferBlueLiveGridVersion;
    const hasBlueLiveMismatch = (): boolean => {
      if (preview.target.kind !== 'blueLive') return false;
      if (
        expectedGridVersion !== null &&
        typeof getBlueLiveGridStructureVersion === 'function' &&
        getBlueLiveGridStructureVersion() !== expectedGridVersion
      ) {
        return true;
      }
      const currentBins = useProjectStore?.getState?.()?.blueLive?.bins;
      if (!currentBins) return false;
      const { expectedColumns, expectedRows } = preview.target.liveCell;
      return (
        (typeof expectedColumns === 'number' && currentBins.columns !== expectedColumns) ||
        (typeof expectedRows === 'number' && currentBins.rows !== expectedRows)
      );
    };
    const abortBlueLiveTransfer = (): false => {
      set({
        error: null,
        transferPreview: null,
        transferSource: null,
        transferBlueLiveGridVersion: null,
      });
      toast.error('The Blue Live cell changed.');
      return false;
    };
    if (hasBlueLiveMismatch()) return abortBlueLiveTransfer();
    if (
      preview.target.kind === 'blueLive' &&
      typeof hasPendingProjectDocumentPatches === 'function' &&
      hasPendingProjectDocumentPatches()
    ) {
      try {
        await flushProjectDocumentPatches();
      } catch (error) {
        if (generation !== transferGeneration) return false;
        const message = error instanceof Error ? error.message : 'Unable to save project changes.';
        set({
          error: null,
          transferPreview: null,
          transferSource: null,
          transferBlueLiveGridVersion: null,
        });
        toast.error(message);
        return false;
      }
      if (generation !== transferGeneration) return false;
      if (hasBlueLiveMismatch()) return abortBlueLiveTransfer();
    }
    if (mode && mode !== preview.requestedMode) {
      const source = get().transferSource;
      if (!source) return false;
      return get().transferToProject(source, preview.target, mode);
    }
    set({ transferPreview: null, transferSource: null, transferBlueLiveGridVersion: null });
    const result = await window.blueAPI.applyLibraryTransfer(preview.previewToken);
    if (generation !== transferGeneration) return result.ok;
    if (!result.ok) {
      set({ error: formatLibraryError(result.error) });
      toast.error(formatLibraryError(result.error));
      return false;
    }
    set({ error: null });
    if (result.value.diagnostics?.length)
      toast.warning(formatXmlDiagnostics(result.value.diagnostics));
    toast.success(result.value.message);
    return true;
  },

  cancelTransfer: () => {
    transferGeneration += 1;
    set({ transferPreview: null, transferSource: null, transferBlueLiveGridVersion: null });
  },

  prepareDelete: async (node) => {
    if (node.scope !== 'user' || typeof node.revision !== 'number') return false;
    const result = await window.blueAPI.prepareLibraryMutation({
      type: 'deleteNode',
      nodeId: node.nodeId,
      expectedRevision: node.revision,
    });
    if (!result.ok) {
      set({ error: formatLibraryError(result.error), deletePreview: null });
      return false;
    }
    set({ deletePreview: { ...result.value, displayName: node.displayName }, error: null });
    return true;
  },

  confirmDelete: async (decision) => {
    const preview = get().deletePreview;
    if (!preview) return false;
    const editorStore = useLibraryEditorStore.getState();
    for (const sessionId of preview.dirtyEditorSessionIds) {
      if (decision === 'save') {
        await editorStore.save(sessionId);
        const saved = useLibraryEditorStore.getState().sessions[sessionId];
        if (!saved || saved.dirty || saved.status !== 'ready') {
          set({
            error:
              useLibraryEditorStore.getState().error ?? 'Unable to save the Library Item draft.',
          });
          return false;
        }
      } else {
        if (!(await editorStore.close(sessionId, 'discard'))) return false;
        useWorkbenchStore.getState().closePanel(libraryEditorPanelId(sessionId));
      }
    }
    const result = await window.blueAPI.applyLibraryMutation({
      type: 'deleteNode',
      nodeId: preview.nodeId,
      expectedRevision: preview.expectedRevision,
      confirmation: preview.confirmationToken,
    });
    if (!result.ok) {
      set({ error: formatLibraryError(result.error), deletePreview: null });
      return false;
    }
    for (const sessionId of result.value.closedEditorSessionIds ?? []) {
      useLibraryEditorStore.setState((state) => {
        const sessions = { ...state.sessions };
        delete sessions[sessionId];
        return { sessions };
      });
      useWorkbenchStore.getState().closePanel(libraryEditorPanelId(sessionId));
    }
    const clipboard = get().clipboard;
    const selectedKey = get().selectedKey;
    set({
      deletePreview: null,
      clipboard:
        clipboard?.source.kind === 'userNode' &&
        preview.affectedNodeIds.includes(clipboard.source.nodeId)
          ? null
          : clipboard,
      selectedKey:
        selectedKey?.scope === 'user' && preview.affectedNodeIds.includes(selectedKey.nodeId)
          ? null
          : selectedKey,
      error: null,
    });
    await get().refresh();
    toast.success(
      `Deleted ${preview.affectedCount} Library ${preview.affectedCount === 1 ? 'item' : 'items'}.`,
    );
    return true;
  },

  cancelDelete: () => set({ deletePreview: null }),

  applyMutation: async (mutation) => {
    const result = await window.blueAPI.applyLibraryMutation(mutation);
    if (!result.ok) {
      set({ error: formatLibraryError(result.error) });
      return false;
    }
    set({ error: null });
    await get().refresh();
    return true;
  },

  openEditor: async (key, pinned = false) => {
    const editorStore = useLibraryEditorStore.getState();
    const session = await editorStore.open(key, pinned);
    if (!session) {
      set({ error: useLibraryEditorStore.getState().error });
      return;
    }
    useWorkbenchStore.getState().openLibraryEditorPanel(session);
  },

  selectImportFiles: async () => {
    try {
      const result = await window.blueAPI.selectLibraryImportFiles();
      if (!result) return;
      if (!result.ok) return set({ error: formatLibraryError(result.error) });
      set({ importPreview: result.value, importResult: null, error: null });
    } catch (error) {
      set({
        error: error instanceof Error ? error.message : 'Unable to import Java Blue library XML.',
      });
    }
  },

  selectImportDirectory: async () => {
    const result = await window.blueAPI.selectLibraryImportDirectory();
    if (!result) return;
    if (!result.ok) return set({ error: formatLibraryError(result.error) });
    if (result.value.sources.length === 0) {
      set({ error: 'No recognized Java Blue library files were found in that directory.' });
      return;
    }
    set({ importPreview: result.value, importResult: null, error: null });
  },

  executeImport: async (folderSelections = {}) => {
    const preview = get().importPreview;
    if (!preview) return;
    const result = await window.blueAPI.executeLibraryImport({
      previewToken: preview.previewToken,
      folderSelections,
    });
    if (!result.ok) return set({ error: formatLibraryError(result.error) });
    if (result.value.diagnostics?.length)
      toast.warning(formatXmlDiagnostics(result.value.diagnostics));
    set({ importPreview: null, importResult: result.value, error: null });
    await get().refresh();
  },

  cancelImport: () => set({ importPreview: null }),

  importInstrumentToFolder: async (parent) => {
    if (
      parent.scope !== 'user' ||
      parent.libraryType !== 'instrument' ||
      (parent.nodeKind !== 'root' && parent.nodeKind !== 'folder')
    )
      return false;
    const result = await window.blueAPI.importLibraryInstrument(parent.nodeId);
    if (!result) return false;
    if (!result.ok) {
      set({ error: formatLibraryError(result.error) });
      toast.error(formatLibraryError(result.error));
      return false;
    }
    set({ error: null });
    await get().refresh();
    const imported = result.value.affectedNodes[0];
    toast.success(imported ? `Imported ${imported.displayName}.` : 'Instrument imported.');
    return true;
  },

  exportInstrument: async (node) => {
    if (
      node.scope !== 'user' ||
      node.libraryType !== 'instrument' ||
      node.nodeKind !== 'item' ||
      !node.key ||
      node.key.scope !== 'user'
    )
      return false;
    const result = await window.blueAPI.exportLibraryInstrument(node.key);
    if (!result) return false;
    if (!result.ok) {
      set({ error: formatLibraryError(result.error) });
      toast.error(formatLibraryError(result.error));
      return false;
    }
    set({ error: null });
    toast.success(`Exported ${node.displayName}.`);
    return true;
  },

  exportCurrent: async () => {
    const type = get().typeFilter;
    if (type === 'all') return;
    const result = await window.blueAPI.exportCurrentLibrary(type);
    if (result && !result.ok) set({ error: formatLibraryError(result.error) });
  },

  exportAll: async () => {
    const result = await window.blueAPI.exportAllLibraries();
    if (result && !result.ok) set({ error: formatLibraryError(result.error) });
  },

  retryRecovery: async () => {
    const result = await window.blueAPI.retryLibraryRecovery();
    if (!result.ok) return set({ error: formatLibraryError(result.error) });
    set({ snapshot: result.value, error: null });
    await get().refresh();
  },

  restoreBackup: async () => {
    const result = await window.blueAPI.restoreLibraryBackup();
    if (!result) return;
    if (!result.ok) return set({ error: formatLibraryError(result.error) });
    set({ snapshot: result.value, error: null });
    await get().refresh();
  },

  createFreshDatabase: async () => {
    let decision: Awaited<ReturnType<typeof window.blueAPI.showNativeConfirmation>>;
    try {
      decision = await window.blueAPI.showNativeConfirmation({
        id: 'library-create-fresh-database',
        type: 'warning',
        title: 'Create Fresh Database',
        message: 'Create a fresh Libraries database?',
        detail: 'The failed database will be preserved for recovery.',
        actions: [
          { id: 'create', label: 'Create Fresh Database', role: 'destructive' },
          { id: 'cancel', label: 'Cancel', role: 'cancel' },
        ],
        defaultActionId: 'cancel',
        cancelActionId: 'cancel',
      });
    } catch {
      return;
    }
    if (decision.actionId !== 'create' || decision.outcome !== 'selected') return;
    const result = await window.blueAPI.createFreshLibraryDatabase();
    if (!result.ok) return set({ error: formatLibraryError(result.error) });
    set({ snapshot: result.value, error: null });
    await get().refresh();
  },
}));
