import { BLUE_LIBRARY_DRAG_MIME } from '../../libraries/library-drag-drop';
import {
  useCallback,
  useEffect,
  useLayoutEffect,
  useRef,
  useState,
  type DragEvent,
  type KeyboardEvent,
  type RefObject,
} from 'react';
import * as DropdownMenu from '@radix-ui/react-dropdown-menu';
import { Ellipsis, GripVertical, Play, Plus, Square } from 'lucide-react';
import { toast } from 'sonner';
import {
  CLIP_LAUNCH_QUANTIZATIONS,
  createClipId,
  isClipLaunchMode,
  isClipLaunchQuantization,
} from '@blue/data';
import { AppSelect } from '../../AppSelect';
import type { AudioClipImportIntent } from '../../../../shared/file-manager';
import type {
  LibraryInsertionMode,
  LibraryTransferSourceReference,
} from '../../../../shared/unified-library';
import { formatLibraryError } from '../../../../shared/xml-diagnostics';
import type {
  ClipEligibilityReason,
  ClipEligibilityResult,
} from '../../../../shared/clip-playback';
import type {
  ClipCellSnapshot,
  ClipSceneSnapshot,
  ClipsPatch,
} from '../../../../shared/project-editor';
import type { SharedPlaybackFence } from '../../../../shared/clip-playback';
import { CLIP_SOUND_OBJECT_TYPES, clipsPatchActionLabel } from '../../../../shared/project-editor';
import {
  flushProjectDocumentPatches,
  getProjectDocumentRevision,
  useProjectStore,
} from '../../../stores/project-store';
import {
  PopoutDropdownMenuPortal,
  navigatePopoutMenu,
  portalEventIsolationProps,
} from '../../../hooks/host-portals';
import { useProjectHistory } from '../../../hooks/use-project-history';
import {
  requestSharedPlayback,
  getSharedPlaybackStatusSnapshot,
  type SharedPlaybackAction,
} from '../../../hooks/use-shared-playback';
import { cn } from '../../../lib/cn';
import { useScoreSelectionStore } from '../../../stores/score-selection-store';
import { useWorkbenchStore } from '../../../stores/workbench-store';
import {
  observedClipPerformanceId,
  requestClipPlayback,
  useClipPlayback,
  type ClipPlaybackAction,
} from './clips/use-clip-playback';
import {
  clipClipboardEntry,
  clipboardLinksProjectDefinition,
  clipLibraryPasteDisabled,
  clipPasteDisabled,
} from './clips/clip-clipboard';
import { useSoundObjectClipboardIntent } from '../../../stores/sound-object-clipboard-intent';
import {
  clipTransferFamily,
  clipTransferGesture,
  isClipCopyGesture,
  type ClipTransferSource,
} from './clips/clip-transfers';
import { readScoreEntryXml } from './score/layer-groups/score-clipboard-utils';
import ClipBin, { type ClipGridAction } from './clips/ClipBin';
import { useHostDocument } from '../../../hooks/use-host-document';
import { registerHistoryEditorSettlement } from '../../../lib/history-scope-router';
import ClipDestinationDialog from './clips/ClipDestinationDialog';
import ClipMetadataDialog from './clips/ClipMetadataDialog';
import ScenePlacementDialog from './clips/ScenePlacementDialog';
import { ClipsDialog, clipButton } from './clips/ClipsDialog';
import { ClipsMenuItem } from './clips/ClipsMenuItem';
import {
  clearActiveFileManagerDragPayload,
  readClipAudioDropIntent,
} from './tools/file-manager/file-manager-drag-drop';
import { containsNode } from '../../../utils/cross-realm-dom';
import {
  captureClipsContext,
  clipBinTransferTarget,
  clipCellAt,
  clipCellName,
  clipTrackColumns,
  clipTrackRef,
  commitClipsPatch,
  describeClipBinTransfer,
  expectedClipCell,
  type ClipsContext,
  type ClipColumn,
} from './clips/clip-commands';

type GridTarget = { sceneId: string; groupId?: string; trackId?: string };
type Dialog =
  | {
      kind: 'edit' | 'duplicate' | 'place' | 'move' | 'copy';
      target: GridTarget;
      context: ClipsContext;
      clipId?: string;
    }
  | {
      kind: 'confirm';
      target: GridTarget;
      context: ClipsContext;
      command: ClipsPatch;
      label: string;
      description: string;
    };

function isCurrent(context: ClipsContext) {
  const current = captureClipsContext();
  return (
    current?.documentId === context.documentId &&
    current.sessionId === context.sessionId &&
    current.revision === context.revision
  );
}

function targetKey(target: GridTarget) {
  return JSON.stringify([target.sceneId, target.groupId, target.trackId]);
}

function GridActions({
  label,
  actions,
  selected,
  onFocus,
  navigate,
}: {
  label: string;
  actions: ClipGridAction[];
  selected: boolean;
  onFocus: () => void;
  navigate: (e: KeyboardEvent<HTMLButtonElement>) => void;
}) {
  const host = useHostDocument();
  const [context, setContext] = useState<ClipsContext | null>(null);
  return (
    <DropdownMenu.Root
      modal={false}
      open={!!context}
      onOpenChange={(open) => setContext(open ? captureClipsContext() : null)}
    >
      <DropdownMenu.Trigger asChild>
        <button
          type="button"
          data-grid-focus
          tabIndex={selected ? 0 : -1}
          aria-label={label}
          className="grid w-7 place-items-center rounded-r text-app-text-muted hover:bg-app-hover focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-app-focus"
          onFocus={onFocus}
          onPointerDown={(event) => event.currentTarget.focus()}
          onKeyDown={(e) => {
            if (e.key === 'ContextMenu' || (e.shiftKey && e.key === 'F10')) {
              e.preventDefault();
              setContext(captureClipsContext());
            } else navigate(e);
          }}
          onContextMenu={(e) => {
            e.preventDefault();
            e.currentTarget.focus();
            setContext(captureClipsContext());
          }}
        >
          <Ellipsis size={14} aria-hidden="true" />
        </button>
      </DropdownMenu.Trigger>
      {host && context && (
        <PopoutDropdownMenuPortal>
          <DropdownMenu.Content
            className="editor-context-menu"
            onKeyDownCapture={navigatePopoutMenu}
            align="start"
            sideOffset={2}
            {...portalEventIsolationProps}
          >
            {actions.map((action) => (
              <ClipsMenuItem
                key={action.label}
                as={DropdownMenu.Item}
                label={action.label}
                disabledReason={action.disabledReason}
                onSelect={() => action.run(context)}
              />
            ))}
          </DropdownMenu.Content>
        </PopoutDropdownMenuPortal>
      )}
    </DropdownMenu.Root>
  );
}

export default function ClipsPanel() {
  const sessionId = useProjectStore((s) => s.sessionId);
  const documentId = useProjectStore((s) => s.documentId);
  const replacedFocus = useRef<Element | null>(null);
  useLayoutEffect(
    () => clipTransferGesture.invalidate(captureClipsContext()),
    [documentId, sessionId],
  );
  return <ClipsGrid key={JSON.stringify([sessionId, documentId])} replacedFocus={replacedFocus} />;
}

function reportPlaybackError(message: string): void {
  toast.error('Playback failed', {
    id: 'playback-error',
    description: message,
    classNames: { description: 'whitespace-pre-wrap wrap-anywhere' },
  });
}

function reportClipError(message: string): void {
  toast.error(message);
}

type EligibilityState =
  | { kind: 'checking'; targetLabel: string }
  | { kind: 'ready'; targetLabel: string; result: ClipEligibilityResult }
  | { kind: 'error'; targetLabel: string; message: string }
  | null;

function formatEligibilityReasonTarget(
  reason: ClipEligibilityReason,
  columns: readonly ClipColumn[],
  scene: ClipSceneSnapshot | undefined,
): string | null {
  const column =
    reason.groupId && reason.trackId
      ? columns.find((col) => col.groupId === reason.groupId && col.trackId === reason.trackId)
      : undefined;
  const cell =
    reason.clipId && scene
      ? scene.cells.find((entry) => entry.kind === 'clip' && entry.clipId === reason.clipId)
      : undefined;
  const parts = [column?.trackName, cell ? clipCellName(cell) : undefined].filter(Boolean);
  return parts.length > 0 ? parts.join(' / ') : null;
}

function ClipsGrid({ replacedFocus }: { replacedFocus: RefObject<Element | null> }) {
  const scenes = useProjectStore((s) => s.clips.scenes);
  const launchMode = useProjectStore((s) => s.clips.launchMode ?? 'triggerFromStart');
  const launchQuantization = useProjectStore((s) => s.clips.launchQuantization ?? '1 bar');
  const groups = useProjectStore((s) => s.score.layerGroups);
  const loaded = useProjectStore((s) => s.loaded);
  const documentId = useProjectStore((s) => s.documentId);
  const sessionId = useProjectStore((s) => s.sessionId);
  const filePath = useProjectStore((s) => s.filePath);
  const lastScorePatch = useProjectStore((s) => s.lastScorePatch);
  const projectProperties = useProjectStore((s) => s.projectProperties);
  const documentRevision = useProjectStore(getProjectDocumentRevision);
  const { revision: historyRevision } = useProjectHistory();
  const {
    playingClipIds,
    queuedClipIds,
    pendingStops,
    instances,
    timing,
    timingMode,
    sceneFeedback,
    shared,
    performanceId,
    preparing,
    error: playbackError,
  } = useClipPlayback();
  const openPanel = useWorkbenchStore((s) => s.openPanel);
  const clipboard = useScoreSelectionStore((s) => s.clipboard);
  const clipboardIntent = useSoundObjectClipboardIntent((s) => s.latest);
  const dragByElement = useRef(new WeakMap<HTMLElement, string>());
  const ownedDragId = useRef<string | null>(null);
  const slotCommands = useRef(Promise.resolve());
  const host = useHostDocument();
  const receivingHost = useRef<{ window: Window; closed: boolean } | null>(null);
  useLayoutEffect(() => {
    const window = host?.defaultView;
    if (!window) return;
    const owner = { window, closed: false };
    receivingHost.current = owner;
    const close = () => {
      owner.closed = true;
    };
    window.addEventListener('pagehide', close);
    return () => {
      close();
      window.removeEventListener('pagehide', close);
    };
  }, [host]);
  useLayoutEffect(() => {
    if (host) return registerHistoryEditorSettlement(host, () => slotCommands.current);
  }, [host]);
  const columns = clipTrackColumns(groups);
  const showGroupName = new Set(columns.map((column) => column.groupId)).size > 1;
  const section = useRef<HTMLElement>(null);
  const createButton = useRef<HTMLButtonElement>(null);
  const lastFocused = useRef<Element | null>(null);
  const [selection, select] = useState<GridTarget | null>(null);
  const focusedTarget = useRef<string | null>(null);
  function selectTarget(target: GridTarget) {
    const key = targetKey(target);
    if (transferNotice.current?.key !== key) clearTransferNotice();
    focusedTarget.current = key;
    select(target);
  }
  const [dialog, setDialog] = useState<Dialog | null>(null);
  const [dropFeedback, setDropFeedback] = useState<{
    key: string;
    message: string;
    valid: boolean;
  } | null>(null);
  const [transferStatus, setTransferStatus] = useState('');
  const transferNotice = useRef<{
    key: string;
    revision: number | null;
    libraryDragId?: string;
  } | null>(null);
  const clearTransferNotice = useCallback(() => {
    const current = transferNotice.current;
    if (!current) return;
    if (current.libraryDragId) clipTransferGesture.clearLibraryResult(current.libraryDragId);
    transferNotice.current = null;
    setTransferStatus('');
  }, []);
  useLayoutEffect(() => {
    const revision = transferNotice.current?.revision;
    if (revision != null && revision !== documentRevision) clearTransferNotice();
  }, [clearTransferNotice, documentRevision]);

  function announceTransfer(key: string, message: string, libraryDragId?: string, pending = false) {
    clearTransferNotice();
    const notice = {
      key,
      revision: pending ? null : getProjectDocumentRevision(),
      libraryDragId,
    };
    transferNotice.current = notice;
    setTransferStatus(message);
    return notice;
  }
  const binObservation = useRef<{
    key: string;
    family: ReturnType<typeof clipTransferFamily>;
    context: ClipsContext;
    cell?: ClipCellSnapshot;
  } | null>(null);
  const clearDropFeedback = useCallback(() => {
    binObservation.current = null;
    setDropFeedback(null);
  }, []);

  function leaveDropTarget() {
    clipTransferGesture.unwatch(clearDropFeedback);
    clearDropFeedback();
  }
  const [importError, setImportError] = useState('');
  const importAttempt = useRef(0);
  const [busy, setBusy] = useState(false);
  const active = useRef(true);
  const lastPlaybackErrorRef = useRef<string | undefined>(undefined);
  useEffect(() => {
    if (!playbackError) {
      lastPlaybackErrorRef.current = undefined;
      return;
    }
    if (lastPlaybackErrorRef.current !== playbackError) {
      lastPlaybackErrorRef.current = playbackError;
      reportPlaybackError(playbackError);
    }
  }, [playbackError]);
  const [beforeCreation, setBeforeCreation] = useState<Set<string> | null>(null);
  const priorScenes = useRef(scenes);
  const restoreFocus = useRef(false);
  const pendingDestinationFocus = useRef<GridTarget | null>(null);
  const focusTarget = useCallback((target: GridTarget | null) => {
    const host = section.current;
    const button =
      target &&
      Array.from(host?.querySelectorAll<HTMLButtonElement>('[data-grid-focus]') ?? []).find(
        (b) =>
          b.closest<HTMLElement>('[data-grid-target]')?.dataset.gridTarget === targetKey(target),
      );
    (button || createButton.current)?.focus();
  }, []);
  const chosenScene = scenes.find((s) => s.id === selection?.sceneId) ?? scenes[0];
  const chosenColumn = columns.find(
    (c) => c.groupId === selection?.groupId && c.trackId === selection?.trackId,
  );
  const chosenCell =
    chosenScene && chosenColumn ? clipCellAt(chosenScene, chosenColumn) : undefined;
  const chosen = chosenScene
    ? { sceneId: chosenScene.id, groupId: chosenColumn?.groupId, trackId: chosenColumn?.trackId }
    : null;

  const eligibilityTarget =
    !loaded || !documentId || !chosenScene || (shared && shared.readiness !== 'failed')
      ? null
      : chosenColumn
        ? chosenCell?.kind === 'clip'
          ? {
              sceneId: chosenScene.id,
              clipId: chosenCell.clipId,
              label: `${chosenScene.name} / ${chosenColumn.trackName} · ${clipCellName(chosenCell)}`,
            }
          : null
        : {
            sceneId: chosenScene.id,
            clipId: undefined,
            label: `Scene ${chosenScene.name}`,
          };

  const [eligibilityNonce, setEligibilityNonce] = useState(0);
  const [eligibilityState, setEligibilityState] = useState<EligibilityState>(null);

  useLayoutEffect(() => {
    const hostWindow = section.current?.ownerDocument.defaultView;
    const api =
      typeof window.blueAPI?.readClipEligibility === 'function'
        ? window.blueAPI
        : hostWindow?.blueAPI;
    if (!eligibilityTarget || !hostWindow || typeof api?.readClipEligibility !== 'function') {
      setEligibilityState(null);
      return;
    }

    const requestId = crypto.randomUUID();
    const controller = new AbortController();
    let pending = false;
    const cancel = () => {
      if (controller.signal.aborted) return;
      controller.abort();
      if (pending) void api.cancelClipEligibility?.(requestId).catch(() => {});
    };
    hostWindow.addEventListener('pagehide', cancel, { once: true });
    const expectedDocumentId = documentId;
    const expectedSessionId = sessionId;
    const expectedFilePath = filePath;
    const targetSceneId = eligibilityTarget.sceneId;
    const targetClipId = eligibilityTarget.clipId;
    const targetLabel = eligibilityTarget.label;
    const isCurrent = (context: ClipsContext | null) =>
      !controller.signal.aborted &&
      active.current &&
      !hostWindow.closed &&
      section.current?.ownerDocument.defaultView === hostWindow &&
      context?.documentId === expectedDocumentId &&
      context.sessionId === expectedSessionId &&
      useProjectStore.getState().filePath === expectedFilePath;

    setEligibilityState({ kind: 'checking', targetLabel });

    void (async () => {
      let startedAtRevision: number | undefined;
      try {
        await flushProjectDocumentPatches();
        const context = captureClipsContext();
        if (!context || !isCurrent(context)) return;
        startedAtRevision = context.revision;
        pending = true;
        const result = await api.readClipEligibility(
          {
            ...context,
            sceneId: targetSceneId,
            ...(targetClipId !== undefined ? { clipId: targetClipId } : {}),
          },
          requestId,
        );
        const latestContext = captureClipsContext();
        if (
          !isCurrent(latestContext) ||
          latestContext?.revision !== startedAtRevision ||
          result.documentId !== context.documentId ||
          result.sessionId !== context.sessionId ||
          result.revision !== context.revision ||
          result.sceneId !== targetSceneId ||
          (result.clipId ?? undefined) !== targetClipId
        ) {
          return;
        }
        setEligibilityState(
          result.status === 'passed' ? null : { kind: 'ready', targetLabel, result },
        );
      } catch (cause) {
        const current = captureClipsContext();
        if (
          !isCurrent(current) ||
          (startedAtRevision !== undefined && current?.revision !== startedAtRevision)
        )
          return;
        setEligibilityState({
          kind: 'error',
          targetLabel,
          message: cause instanceof Error ? cause.message : String(cause),
        });
      } finally {
        pending = false;
      }
    })();

    return () => {
      hostWindow.removeEventListener('pagehide', cancel);
      cancel();
    };
  }, [
    documentId,
    documentRevision,
    eligibilityNonce,
    eligibilityTarget?.clipId,
    eligibilityTarget?.label,
    eligibilityTarget?.sceneId,
    filePath,
    groups,
    historyRevision,
    host,
    lastScorePatch,
    loaded,
    projectProperties,
    scenes,
    sessionId,
  ]);

  useLayoutEffect(() => {
    active.current = true;
    return () => {
      active.current = false;
      clipTransferGesture.unwatch(clearDropFeedback);
      if (ownedDragId.current) clipTransferGesture.end(ownedDragId.current);
      const focused = lastFocused.current;
      const host = focused?.ownerDocument;
      if (host?.hasFocus() && host.activeElement === focused) replacedFocus.current = focused;
    };
  }, [clearDropFeedback, replacedFocus]);
  useLayoutEffect(() => {
    const previous = replacedFocus.current;
    replacedFocus.current = null;
    const host = section.current?.ownerDocument;
    if (
      loaded &&
      previous &&
      !previous.isConnected &&
      previous.ownerDocument === host &&
      host.activeElement === host.body
    )
      focusTarget(chosen);
  }, [chosen, focusTarget, loaded, replacedFocus]);
  useLayoutEffect(() => {
    const created = beforeCreation && scenes.find((s) => !beforeCreation.has(s.id));
    const previous = priorScenes.current;
    priorScenes.current = scenes;
    if (created) {
      setBeforeCreation(null);
      focusTarget({ sceneId: created.id });
      return;
    }

    let target: GridTarget | null;
    if (selection && !scenes.some((s) => s.id === selection.sceneId)) {
      const index = previous.findIndex((s) => s.id === selection.sceneId);
      const neighbor = scenes[Math.min(Math.max(index, 0), scenes.length - 1)];
      target = neighbor ? { sceneId: neighbor.id } : null;
    } else if (selection?.trackId && !chosenColumn) {
      target = { sceneId: selection.sceneId };
    } else {
      return;
    }

    select(target);
    const focused = lastFocused.current;
    const host = section.current?.ownerDocument;
    if (
      !dialog &&
      host?.hasFocus() &&
      focused?.ownerDocument === host &&
      !focused.isConnected &&
      host.activeElement === host.body
    )
      focusTarget(target);
  }, [
    beforeCreation,
    scenes,
    selection,
    dialog,
    chosenColumn?.groupId,
    chosenColumn?.trackId,
    focusTarget,
  ]);

  function dismiss() {
    restoreFocus.current = true;
    setDialog(null);
  }
  useLayoutEffect(() => {
    if (!dialog && pendingDestinationFocus.current) {
      const destination = pendingDestinationFocus.current;
      pendingDestinationFocus.current = null;
      focusTarget(destination);
    } else if (!dialog && restoreFocus.current) {
      restoreFocus.current = false;
      focusTarget(chosen);
    }
  }, [dialog, chosen, focusTarget]);
  async function submit(
    context: ClipsContext,
    command: ClipsPatch,
    label = clipsPatchActionLabel(command),
  ) {
    const owner = receivingHost.current;
    const stillOpen = () => active.current && (!owner || (!owner.closed && !owner.window.closed));
    if (!stillOpen()) return false;
    setDialog(null);
    setBusy(true);
    const creating = command.type === 'createScene' || command.type === 'duplicateScene';
    try {
      await commitClipsPatch(context, command, label, undefined, stillOpen);
      if (creating && stillOpen()) setBeforeCreation(new Set(scenes.map((s) => s.id)));
      return stillOpen();
    } catch (cause) {
      if (stillOpen()) {
        reportClipError(cause instanceof Error ? cause.message : String(cause));
      }
      return false;
    } finally {
      if (active.current) setBusy(false);
    }
  }
  async function runAction(command: () => Promise<void>) {
    try {
      await slotCommands.current;
      if (active.current) await command();
    } catch (cause) {
      if (active.current) reportClipError(cause instanceof Error ? cause.message : String(cause));
    }
  }

  async function runPlayback(action: ClipPlaybackAction, column?: ClipColumn) {
    const captured = captureClipsContext();
    const initiatingWindow = section.current?.ownerDocument.defaultView;
    if (!captured || !initiatingWindow) return;
    const observedPerformance = performanceId;
    const sharedFence = shared?.readiness === 'failed' ? null : shared?.fence;
    const affected =
      'trackId' in action
        ? [action.trackId]
        : column
          ? [column.trackId]
          : 'sceneId' in action
            ? (scenes.find(({ id }) => id === action.sceneId)?.cells ?? []).map(
                ({ trackId }) => trackId,
              )
            : undefined;
    let windowClosed = false;
    const onPageHide = () => {
      windowClosed = true;
    };
    const currentContext = () => {
      const current = captureClipsContext();
      if (
        !active.current ||
        windowClosed ||
        initiatingWindow.closed ||
        section.current?.ownerDocument.defaultView !== initiatingWindow ||
        current?.documentId !== captured.documentId ||
        current.sessionId !== captured.sessionId ||
        (observedClipPerformanceId(current) ?? null) !== observedPerformance
      )
        return null;

      const state = useProjectStore.getState();
      if ('sceneId' in action) {
        const scene = state.clips.scenes.find((entry) => entry.id === action.sceneId);
        if (!scene) return null;
        if ('clipId' in action && column) {
          const cell = clipCellAt(scene, column);
          if (cell?.kind !== 'clip' || cell.clipId !== action.clipId) return null;
        }
      } else if (
        'trackId' in action &&
        !clipTrackColumns(state.score.layerGroups).some(
          (track) => track.groupId === action.groupId && track.trackId === action.trackId,
        )
      ) {
        return null;
      }
      return current;
    };
    initiatingWindow.addEventListener('pagehide', onPageHide, { once: true });
    let sentRevision: number | undefined;
    try {
      await slotCommands.current;
      const current = currentContext();
      if (current) {
        sentRevision = current.revision;
        if (sharedFence && (!observedPerformance || shared?.readiness === 'ready')) {
          if (sharedFence.documentRevision !== current.revision)
            throw new Error('The project changed. Try the current playback control again.');
          let change: SharedPlaybackAction | undefined;
          switch (action.type) {
            case 'launch-scene':
            case 'launch-clip':
              change = {
                type: 'launch',
                sceneId: action.sceneId,
                ...('clipId' in action && { clipId: action.clipId }),
              };
              break;
            case 'stop-all':
              change = { type: 'stop-all-clips' };
              break;
            case 'stop-track':
              change = { type: 'stop-track', trackId: action.trackId };
              break;
            case 'cancel-track-stop':
            case 'cancel-launch': {
              const trackId = 'trackId' in action ? action.trackId : column?.trackId;
              const pending = shared?.tracks.find((track) => track.trackId === trackId)?.pending;
              if (trackId && pending)
                change = { type: 'cancel-track', trackId, commandId: pending.commandId };
              break;
            }
            case 'stop-clip':
              if (column) {
                const track = shared?.tracks.find(({ trackId }) => trackId === column.trackId);
                if (track?.clipId === action.clipId && track.instanceId) {
                  change = {
                    type: 'stop-clip',
                    trackId: column.trackId,
                    clipId: action.clipId,
                    instanceId: track.instanceId,
                  };
                }
              }
              break;
          }
          if (change) await requestSharedPlayback(sharedFence, change);
        } else {
          await requestClipPlayback(action, current, observedPerformance);
        }
      }
    } catch (cause) {
      const current = currentContext();
      if (
        current &&
        (sentRevision === undefined || current.revision === sentRevision) &&
        stillObservesSharedGesture(sharedFence, affected)
      ) {
        reportPlaybackError(cause instanceof Error ? cause.message : String(cause));
      }
    } finally {
      initiatingWindow.removeEventListener('pagehide', onPageHide);
    }
  }

  async function directSharedPlayback(action: SharedPlaybackAction) {
    if (!shared?.fence || !active.current) return;
    const fence = shared.fence;
    try {
      await requestSharedPlayback(fence, action);
    } catch (error) {
      if (
        active.current &&
        stillObservesSharedGesture(fence, 'trackId' in action ? [action.trackId] : undefined)
      )
        reportPlaybackError(error instanceof Error ? error.message : String(error));
    }
  }

  function stillObservesSharedGesture(
    fence: SharedPlaybackFence | null | undefined,
    tracks?: readonly string[],
  ) {
    if (!fence) return true;
    const observed = getSharedPlaybackStatusSnapshot()?.fence;
    return (
      observed?.documentId === fence.documentId &&
      observed.sessionId === fence.sessionId &&
      observed.generation === fence.generation &&
      observed.runToken === fence.runToken &&
      (tracks ?? Object.keys(fence.trackIntents ?? {})).every(
        (trackId) =>
          (observed.trackIntents?.[trackId] ?? '0') === (fence.trackIntents?.[trackId] ?? '0'),
      )
    );
  }

  function selectClip(cell: ClipCellSnapshot | undefined, edit = false) {
    if (cell?.kind !== 'clip' || !cell.editorTarget) return;
    useScoreSelectionStore.getState().select(cell.clipId, false, cell.editorTarget);
    if (edit) openPanel('ScoreObjectEditorTopComponent');
  }

  async function importAudio(
    context: ClipsContext,
    sceneId: string,
    column: ClipColumn,
    cell: ClipCellSnapshot | undefined,
    source: AudioClipImportIntent['source'],
  ) {
    const attempt = ++importAttempt.current;
    setImportError('');
    const target = { sceneId, groupId: column.groupId, trackId: column.trackId };
    const initiatingWindow = section.current?.ownerDocument.defaultView;
    const stillInWindow = () =>
      active.current &&
      initiatingWindow &&
      !initiatingWindow.closed &&
      section.current?.ownerDocument.defaultView === initiatingWindow;
    try {
      await slotCommands.current;
      await flushProjectDocumentPatches();
      if (!stillInWindow()) return;
      if (!isCurrent(context)) throw new Error('The project changed. Import audio again.');
      if (!initiatingWindow?.blueAPI?.importAudioClip) {
        throw new Error('Audio import is unavailable in this window.');
      }
      const result = await initiatingWindow.blueAPI.importAudioClip({
        documentId: context.documentId,
        sceneId,
        track: clipTrackRef(column, context),
        expected: expectedClipCell(cell),
        source,
      });
      const current = captureClipsContext();
      if (
        !stillInWindow() ||
        current?.documentId !== context.documentId ||
        current.sessionId !== context.sessionId
      )
        return;
      if (result.status === 'cancelled') return;
      if (result.status !== 'created') throw new Error(result.message);
      const latestScene = useProjectStore
        .getState()
        .clips.scenes.find((entry) => entry.id === sceneId);
      const occupant = latestScene && clipCellAt(latestScene, column);
      if (
        current.revision >= result.receipt.revision &&
        (occupant?.kind !== 'clip' || occupant.clipId !== result.clipId)
      )
        return;
      selectTarget(target);
      useScoreSelectionStore.getState().select(result.clipId, false, {
        selectionId: result.clipId,
        selectedObjectType: 'AudioClip',
        editorObjectType: 'AudioClip',
        ownerKind: 'clips',
        displayContext: 'clips',
        clips: { ...target, clipId: result.clipId },
        supportsTimeBehavior: false,
        supportsRepeatPoint: false,
        supportsNoteProcessorChain: false,
      });
      openPanel('ScoreObjectEditorTopComponent');
    } catch (cause) {
      if (stillInWindow() && attempt === importAttempt.current) {
        setImportError(cause instanceof Error ? cause.message : String(cause));
      }
    } finally {
      if (source.kind === 'picker' && stillInWindow() && attempt === importAttempt.current) {
        const ownerDocument = section.current?.ownerDocument;
        if (ownerDocument?.activeElement === ownerDocument?.body) focusTarget(target);
      }
    }
  }

  function toggleStop(
    context: ClipsContext,
    sceneId: string,
    column: ClipColumn,
    cell?: ClipCellSnapshot,
  ) {
    // A second bin can settle while the first history commit is in flight.
    // Re-read its own slot and revision at the head of the queue.
    const submission = slotCommands.current
      .catch(() => {})
      .then(async () => {
        await flushProjectDocumentPatches({ allowDuringSettlement: true });
        const current = captureClipsContext();
        if (
          !active.current ||
          !current ||
          current.documentId !== context.documentId ||
          current.sessionId !== context.sessionId
        )
          return;
        const scene = useProjectStore.getState().clips.scenes.find((entry) => entry.id === sceneId);
        if (!scene || clipCellAt(scene, column)?.kind !== cell?.kind) return;
        const patch = {
          type: cell?.kind === 'stop' ? ('clearCell' as const) : ('setStop' as const),
          sceneId,
          track: clipTrackRef(column, current),
          expected: expectedClipCell(cell),
        };
        await commitClipsPatch(
          current,
          patch,
          clipsPatchActionLabel(patch),
          undefined,
          () => active.current,
          true,
        );
      });
    slotCommands.current = submission;
    void submission
      .catch((cause) => {
        if (active.current) reportClipError(cause instanceof Error ? cause.message : String(cause));
      })
      .finally(() => {
        if (slotCommands.current === submission) slotCommands.current = Promise.resolve();
      });
    return submission;
  }

  async function createClip(
    context: ClipsContext,
    sceneId: string,
    column: ClipColumn,
    cell: ClipCellSnapshot | undefined,
    objectType: string,
  ) {
    if (cell?.kind === 'clip') return;
    await slotCommands.current.catch(() => {});
    const current = captureClipsContext();
    if (
      !active.current ||
      !current ||
      current.documentId !== context.documentId ||
      current.sessionId !== context.sessionId
    )
      return;
    const currentScene = useProjectStore
      .getState()
      .clips.scenes.find((entry) => entry.id === sceneId);
    if (!currentScene || clipCellAt(currentScene, column)?.kind !== cell?.kind) return;
    const target = targetKey({ sceneId, groupId: column.groupId, trackId: column.trackId });
    const clipId = createClipId();
    if (
      !(await submit(current, {
        type: 'createClip',
        sceneId,
        track: clipTrackRef(column, current),
        expected: { kind: cell?.kind ?? 'keep' },
        clipId,
        objectType,
      })) ||
      !active.current ||
      focusedTarget.current !== target
    )
      return;

    const scene = useProjectStore.getState().clips.scenes.find((entry) => entry.id === sceneId);
    const created = scene && clipCellAt(scene, column);
    if (created?.kind === 'clip' && created.clipId === clipId) selectClip(created, true);
  }

  function focusDestination(target: GridTarget) {
    if (!active.current) return;
    selectTarget(target);
    focusTarget(target);
  }

  function clearMovedEditor(clipId: string) {
    const selection = useScoreSelectionStore.getState();
    const editor = selection.selectedObjectTarget;
    if (editor?.ownerKind === 'clips' && editor.selectionId === clipId) selection.clearSelection();
  }

  async function pasteLibrary(
    context: ClipsContext,
    scene: ClipSceneSnapshot,
    column: ClipColumn,
    cell: ClipCellSnapshot | undefined,
    source: LibraryTransferSourceReference,
    mode?: LibraryInsertionMode,
    ownsClipboard = () => true,
  ) {
    const owner = receivingHost.current;
    if (!owner) return;
    const inWindow = () => active.current && !owner.closed && !owner.window.closed;
    await flushProjectDocumentPatches();
    if (!inWindow() || !ownsClipboard()) return;
    if (!isCurrent(context))
      throw new Error('The destination bin changed. Try the transfer again.');
    const preview = await window.blueAPI.previewLibraryTransfer({
      source,
      target: {
        kind: 'clipsBin',
        projectSessionId: context.sessionId,
        projectRevision: context.revision,
        ...clipBinTransferTarget(context, scene.id, column, cell),
      },
      ...(mode && { mode }),
    });
    if (!inWindow() || !ownsClipboard()) return;
    if (!isCurrent(context))
      throw new Error('The destination bin changed. Try the transfer again.');
    if (!preview.ok) throw new Error(formatLibraryError(preview.error));
    if (!preview.value.canApply) throw new Error(preview.value.blockingReasons.join(' '));
    const result = await window.blueAPI.applyLibraryTransfer(preview.value.previewToken);
    if (!result.ok) throw new Error(formatLibraryError(result.error));
    const current = captureClipsContext();
    if (
      inWindow() &&
      current?.documentId === context.documentId &&
      current.sessionId === context.sessionId
    ) {
      focusDestination({ sceneId: scene.id, groupId: column.groupId, trackId: column.trackId });
    }
    return { mode: preview.value.requestedMode, name: preview.value.item.displayName };
  }

  async function applyLibraryDrop(
    context: ClipsContext,
    scene: ClipSceneSnapshot,
    column: ClipColumn,
    cell: ClipCellSnapshot | undefined,
    dragSessionId: string,
    targetKey: string,
    message: string,
  ) {
    const notice = announceTransfer(targetKey, message, dragSessionId, true);
    let outcome: string;
    try {
      await slotCommands.current;
      const result = await pasteLibrary(context, scene, column, cell, {
        kind: 'drag',
        dragSessionId,
      });
      outcome = result
        ? result.mode === 'sharedInstance'
          ? `Linked ${result.name} in Clips.`
          : `Copied ${result.name} to Clips.`
        : 'Drag cancelled.';
    } catch (cause) {
      outcome = cause instanceof Error ? cause.message : String(cause);
      if (active.current && transferNotice.current === notice) reportClipError(outcome);
    }
    clipTransferGesture.reportLibraryResult(dragSessionId, outcome);
    if (!active.current || transferNotice.current !== notice) return;
    notice.revision = getProjectDocumentRevision();
    setTransferStatus(outcome);
  }

  function startDrag(
    event: DragEvent<HTMLElement>,
    source: (context: ClipsContext) => ClipTransferSource,
  ) {
    const context = captureClipsContext();
    const origin = event.currentTarget.ownerDocument.defaultView;
    if (!context || !origin) {
      event.preventDefault();
      return;
    }
    event.stopPropagation();
    clearTransferNotice();
    const id = clipTransferGesture.start(event.dataTransfer, source(context), context, origin);
    ownedDragId.current = id;
    dragByElement.current.set(event.currentTarget, id);
  }

  function endDrag(event: DragEvent<HTMLElement>) {
    const id = dragByElement.current.get(event.currentTarget);
    if (id) clipTransferGesture.end(id);
    if (ownedDragId.current === id) ownedDragId.current = null;
    dragByElement.current.delete(event.currentTarget);
  }

  function showDropFeedback(
    hostWindow: Window | null,
    key: string,
    message: string,
    valid: boolean,
  ) {
    clearTransferNotice();
    if (hostWindow) clipTransferGesture.watch(hostWindow, clearDropFeedback);
    setDropFeedback((previous) =>
      previous?.key === key && previous.message === message && previous.valid === valid
        ? previous
        : { key, message, valid },
    );
  }

  function handleBinDrag(
    event: DragEvent<HTMLTableCellElement>,
    scene: ClipSceneSnapshot,
    column: ClipColumn,
    targetKey: string,
    cell: ClipCellSnapshot | undefined,
    dropping: boolean,
  ) {
    const data = event.dataTransfer;
    const family = clipTransferFamily(data);
    if (!family || (dropping && clipTransferGesture.wasClaimed(data))) return;
    const current = captureClipsContext();
    if (!current) return;
    const previous = binObservation.current;
    const observed: NonNullable<typeof previous> =
      previous?.key === targetKey && previous.family === family
        ? previous
        : { key: targetKey, family, context: current, cell };
    binObservation.current = observed;
    const { context, cell: observedCell } = observed;
    const window = event.currentTarget.ownerDocument.defaultView;
    const internal = family === 'authoring' || family === 'library';
    const source = internal ? clipTransferGesture.inspect(data, current, !dropping)?.source : null;
    if (source?.kind === 'scene') return;
    event.preventDefault();
    event.stopPropagation();
    const copy =
      source?.kind === 'bin' && isClipCopyGesture(event, window?.navigator.platform ?? '');
    let verb = 'Import audio';
    let reason = '';
    if (family === 'mixed') reason = 'Choose one transfer source.';
    else if (!isCurrent(context)) reason = 'The destination bin changed. Try the transfer again.';
    else if (internal && !source) reason = 'The dragged item is unavailable. Start a new drag.';
    else if (source?.kind === 'library') {
      verb =
        source.descriptor.sourceScope === 'projectShared'
          ? 'Link Project SoundObject'
          : 'Copy Library SoundObject';
      if (source.descriptor.libraryType !== 'soundObject')
        reason = 'Drag a Library SoundObject to this bin.';
    } else if (source?.kind === 'bin') {
      verb = copy ? 'Copy clip' : 'Move clip';
      if (
        source.sceneId === scene.id &&
        source.track.rootGroupId === column.groupId &&
        source.track.trackId === column.trackId
      ) {
        reason = 'This is the source bin.';
      }
    } else if (
      family === 'native-audio' &&
      (data.files.length > 1 ||
        Array.from(data.items).filter((item) => item.kind === 'file').length > 1)
    ) {
      reason = 'Choose one audio file for this bin.';
    }
    const message = reason || describeClipBinTransfer(verb, scene, column, observedCell);
    data.dropEffect = reason ? 'none' : source?.kind === 'bin' && !copy ? 'move' : 'copy';
    if (!dropping) {
      showDropFeedback(window, targetKey, message, !reason);
      return;
    }
    clearDropFeedback();
    if (reason) {
      if (
        family === 'file-manager' ||
        family === 'native-audio' ||
        (family === 'mixed' && data.types.includes('Files'))
      ) {
        ++importAttempt.current;
        clearActiveFileManagerDragPayload();
        setImportError(
          reason === 'Choose one transfer source.' ? 'Choose one audio file for this bin.' : reason,
        );
      }
      const rejectedLibraryId = data.types.includes(BLUE_LIBRARY_DRAG_MIME)
        ? clipTransferGesture.rejectLibraryDrop(data, reason)
        : undefined;
      if (reason !== 'This is the source bin.')
        announceTransfer(targetKey, reason, rejectedLibraryId);
      return;
    }
    if (
      internal
        ? !clipTransferGesture.claim(data, current)
        : !clipTransferGesture.claimExternal(data)
    )
      return;
    if (source?.kind !== 'library') announceTransfer(targetKey, message);
    const slot = clipBinTransferTarget(context, scene.id, column, observedCell);
    const target = { sceneId: scene.id, groupId: column.groupId, trackId: column.trackId };
    if (source?.kind === 'library') {
      void applyLibraryDrop(
        context,
        scene,
        column,
        observedCell,
        source.descriptor.dragSessionId,
        targetKey,
        message,
      );
    } else if (source?.kind === 'bin') {
      const command: ClipsPatch = {
        type: 'transferClip',
        ...slot,
        source: { sceneId: source.sceneId, track: source.track, clipId: source.clipId },
        ...(copy ? { intent: 'copy', newClipId: createClipId() } : { intent: 'move' }),
      };
      void runAction(async () => {
        if (!(await submit(context, command))) return;
        if (!copy) clearMovedEditor(source.clipId);
        focusDestination(target);
      });
    } else {
      const audio = readClipAudioDropIntent(data);
      clearActiveFileManagerDragPayload();
      if (audio) void importAudio(context, scene.id, column, observedCell, audio);
      else {
        ++importAttempt.current;
        setImportError('Choose one audio file for this bin.');
      }
    }
  }

  function handleSceneDrag(
    event: DragEvent<HTMLElement>,
    beforeSceneId: string | null,
    dropping: boolean,
  ) {
    if (clipTransferFamily(event.dataTransfer) !== 'authoring') return;
    const context = captureClipsContext();
    if (!context) return;
    const record = clipTransferGesture.inspect(event.dataTransfer, context, !dropping);
    if (record?.source.kind !== 'scene') return;
    event.preventDefault();
    event.stopPropagation();
    const { sceneId } = record.source;
    const sourceIndex = scenes.findIndex((scene) => scene.id === sceneId);
    const targetIndex = beforeSceneId
      ? scenes.findIndex((scene) => scene.id === beforeSceneId)
      : scenes.length;
    const changesOrder =
      sourceIndex >= 0 &&
      targetIndex >= 0 &&
      targetIndex !== sourceIndex &&
      targetIndex !== sourceIndex + 1;
    const message = changesOrder
      ? `Move ${scenes[sourceIndex]!.name} ${beforeSceneId ? `before ${scenes[targetIndex]!.name}` : 'to the end'}.`
      : 'The scene is already in this position.';
    event.dataTransfer.dropEffect = changesOrder ? 'move' : 'none';
    if (!dropping) {
      showDropFeedback(
        event.currentTarget.ownerDocument.defaultView,
        'scene:' + (beforeSceneId ?? ''),
        message,
        changesOrder,
      );
      return;
    }
    clearDropFeedback();
    if (!clipTransferGesture.claim(event.dataTransfer, context) || !changesOrder) return;
    announceTransfer(targetKey({ sceneId }), message);
    void runAction(async () => {
      if (await submit(context, { type: 'moveScene', sceneId, beforeSceneId }))
        focusDestination({ sceneId });
    });
  }

  function navigate(e: KeyboardEvent<HTMLButtonElement>, row: number, column: number) {
    let nextRow = row,
      nextColumn = column;
    switch (e.key) {
      case 'ArrowLeft':
        nextColumn--;
        break;
      case 'ArrowRight':
        nextColumn++;
        break;
      case 'ArrowUp':
        nextRow--;
        break;
      case 'ArrowDown':
        nextRow++;
        break;
      case 'Home':
        nextColumn = -1;
        break;
      case 'End':
        nextColumn = columns.length - 1;
        break;
      default:
        return;
    }
    e.preventDefault();
    const dest = scenes[Math.max(0, Math.min(scenes.length - 1, nextRow))]!;
    const track = columns[Math.max(-1, Math.min(columns.length - 1, nextColumn))];
    focusTarget({ sceneId: dest.id, groupId: track?.groupId, trackId: track?.trackId });
  }
  function actions(
    scene: ClipSceneSnapshot,
    row: number,
    column?: ClipColumn,
    cell?: ClipCellSnapshot,
  ): ClipGridAction[] {
    const target = { sceneId: scene.id, groupId: column?.groupId, trackId: column?.trackId };
    const open = (kind: 'edit' | 'duplicate' | 'place' | 'move' | 'copy', context: ClipsContext) =>
      setDialog({ kind, context, target, clipId: cell?.kind === 'clip' ? cell.clipId : undefined });
    const confirm = (
      context: ClipsContext,
      command: ClipsPatch,
      label: string,
      description: string,
    ) => setDialog({ kind: 'confirm', context, target, command, label, description });
    if (!column)
      return [
        { label: 'Edit scene', run: (c) => open('edit', c) },
        {
          label: 'Duplicate scene',
          run: (c) => void submit(c, { type: 'duplicateScene', sceneId: scene.id }),
        },
        {
          label: 'Move up',
          disabledReason: row === 0 ? 'This is the first scene.' : undefined,
          run: (c) =>
            void submit(c, {
              type: 'moveScene',
              sceneId: scene.id,
              beforeSceneId: scenes[row - 1]!.id,
            }),
        },
        {
          label: 'Move down',
          disabledReason: row === scenes.length - 1 ? 'This is the last scene.' : undefined,
          run: (c) =>
            void submit(c, {
              type: 'moveScene',
              sceneId: scene.id,
              beforeSceneId: scenes[row + 2]?.id ?? null,
            }),
        },
        {
          label: 'Place in Score',
          run: (c) => open('place', c),
        },
        {
          label: 'Delete scene',
          run: (c) =>
            confirm(
              c,
              { type: 'removeScene', sceneId: scene.id },
              'Delete scene',
              scene.cells.length
                ? `Delete “${scene.name}” and its slots (${scene.cells.map(clipCellName).join(', ')})?`
                : `Delete “${scene.name}”?`,
            ),
        },
      ];
    const slot = (c: ClipsContext) => clipBinTransferTarget(c, scene.id, column, cell);
    const library = clipboardIntent?.kind === 'library' ? clipboardIntent.clipboard : null;
    const pasteReason =
      clipboardIntent?.kind === 'library'
        ? clipLibraryPasteDisabled(library)
        : clipboardIntent?.pending
          ? 'The most recent copied SoundObject is unavailable.'
          : clipPasteDisabled(clipboard);
    const pasteEntry = (context: ClipsContext, independent = false) => {
      const verb =
        clipboardLinksProjectDefinition(library) && !independent
          ? 'Link Project SoundObject'
          : 'Paste copy';
      announceTransfer(targetKey(target), describeClipBinTransfer(verb, scene, column, cell));
      void runAction(async () => {
        if (
          useSoundObjectClipboardIntent.getState().latest?.generation !==
          clipboardIntent?.generation
        )
          return;
        if (library) {
          await pasteLibrary(
            context,
            scene,
            column,
            cell,
            { kind: 'clipboard', source: library.source },
            independent ? 'independent' : undefined,
            () =>
              useSoundObjectClipboardIntent.getState().latest?.generation ===
              clipboardIntent?.generation,
          );
          return;
        }
        const entry = clipboard[0];
        if (!entry) return;
        const serializedXml = await readScoreEntryXml(entry);
        if (!serializedXml) throw new Error('Could not read the copied SoundObject.');
        if (
          !active.current ||
          !isCurrent(context) ||
          useSoundObjectClipboardIntent.getState().latest?.generation !==
            clipboardIntent?.generation
        )
          return;
        if (
          await submit(context, {
            type: 'pasteClip',
            ...slot(context),
            clipId: createClipId(),
            serializedXml,
            mode: entry.clipMode ?? 'oneShot',
          })
        )
          focusDestination(target);
      });
    };
    const paste: ClipGridAction[] = [
      {
        label: 'Paste',
        shortcut: 'v',
        disabledReason: pasteReason,
        onDisabled: (reason) => announceTransfer(targetKey(target), reason),
        run: (context) => pasteEntry(context),
      },
    ];
    if (clipboardLinksProjectDefinition(library)) {
      paste.push({
        label: 'Paste Independent Copy',
        disabledReason: pasteReason,
        run: (context) => pasteEntry(context, true),
      });
    }
    const audioImport: ClipGridAction = {
      label: cell?.kind === 'clip' ? 'Replace with audio file…' : 'Import audio file…',
      run: (context) => void importAudio(context, scene.id, column, cell, { kind: 'picker' }),
    };
    if (cell?.kind !== 'clip') {
      return [
        audioImport,
        ...paste,
        ...CLIP_SOUND_OBJECT_TYPES.map((type) => ({
          label: type,
          run: (context: ClipsContext) => void createClip(context, scene.id, column, cell, type),
        })),
      ];
    }
    const toClipboard = (context: ClipsContext, cut: boolean) => {
      const generation = useScoreSelectionStore.getState().beginClipboardAction();
      void runAction(async () => {
        const serializedXml = await window.blueAPI.readScoreObjectXml(cell.editorTarget);
        if (!serializedXml) throw new Error('Could not read this SoundObject.');
        if (!active.current || !isCurrent(context)) return;
        const entry = clipClipboardEntry(cell, serializedXml);
        if (cut && !(await submit(context, { type: 'clearCell', ...slot(context) }, 'Cut clip')))
          return;
        useScoreSelectionStore.getState().copySelected([entry], generation);
      });
    };
    return [
      { label: 'Open SoundObject', run: () => selectClip(cell, true) },
      { label: 'Edit clip', run: (c) => open('edit', c) },
      { label: 'Duplicate clip', run: (c) => open('duplicate', c) },
      { label: 'Move to bin', run: (c) => open('move', c) },
      { label: 'Copy to bin', run: (c) => open('copy', c) },
      { label: 'Place in Score', run: (c) => open('place', c) },
      {
        label: 'Clear slot',
        run: (c) =>
          confirm(
            c,
            { type: 'clearCell', ...slot(c) },
            'Clear slot',
            'Clear ' + clipCellName(cell) + ' in ' + scene.name + ' on ' + column.trackName + '?',
          ),
      },
      { label: 'Cut', shortcut: 'x', run: (context) => toClipboard(context, true) },
      { label: 'Copy', shortcut: 'c', run: (context) => toClipboard(context, false) },
      audioImport,
      ...paste,
    ];
  }

  const dialogScene = scenes.find((s) => s.id === dialog?.target.sceneId);
  const dialogColumn = columns.find(
    (c) => c.groupId === dialog?.target.groupId && c.trackId === dialog?.target.trackId,
  );
  const dialogCell =
    dialogScene && dialogColumn ? clipCellAt(dialogScene, dialogColumn) : undefined;
  const dialogValid =
    dialog &&
    dialogScene &&
    (!dialog.target.trackId || dialogColumn) &&
    (dialog.kind === 'confirm' ||
      !dialog.clipId ||
      (dialogCell?.kind === 'clip' && dialogCell.clipId === dialog.clipId));
  const stale = dialog && dialog.context.revision !== getProjectDocumentRevision();
  useLayoutEffect(() => {
    if ((dialog?.kind === 'confirm' || dialog?.kind === 'edit') && (!dialogValid || stale)) {
      restoreFocus.current = true;
      setDialog(null);
      reportClipError('The project changed. Reopen the action to use the current scene and Track.');
    }
  }, [dialog, dialogValid, stale]);
  function addTrack() {
    const empty = groups.find((g) => g.groupType === 'track' && !g.layers.length);
    const store = useProjectStore.getState();
    if (empty) store.addLayer(empty.groupId, 0);
    else
      void store.applyProjectDocumentPatch(
        { score: { type: 'addLayerGroup', groupType: 'track' } },
        { label: 'Add Track Layer' },
      );
  }

  return (
    <section
      ref={section}
      aria-label="Clips panel"
      onFocusCapture={(event) => {
        // React also reports focus in this panel's portaled menus and dialogs.
        lastFocused.current = event.target;
      }}
      onBlurCapture={(event) => {
        if (event.relatedTarget && lastFocused.current === event.target) lastFocused.current = null;
      }}
      className="relative flex h-full min-h-0 flex-col bg-app-bg text-app-text"
    >
      <div
        role={dropFeedback?.message || transferStatus ? 'status' : undefined}
        aria-live="polite"
        className="pointer-events-none absolute bottom-2 left-2 z-20 max-w-[calc(100%-1rem)] rounded border border-app-border bg-app-overlay px-3 py-1 text-role-callout empty:hidden"
      >
        {dropFeedback?.message ?? transferStatus}
      </div>
      <div role="alert">
        {importError && <p className="px-3 py-2 text-role-body text-app-danger">{importError}</p>}
      </div>
      <div className="flex flex-wrap items-center gap-2 border-b border-app-border bg-app-surface-strong px-3 py-2">
        <button
          className={cn(clipButton, 'inline-flex items-center gap-1 aria-disabled:opacity-50')}
          ref={createButton}
          disabled={!loaded}
          aria-disabled={busy || undefined}
          onClick={() => {
            if (busy) return;
            const c = captureClipsContext();
            if (c) void submit(c, { type: 'createScene' });
          }}
        >
          <Plus size={14} aria-hidden="true" />
          Create Scene
        </button>
        <label className="inline-flex items-center gap-2 text-role-body text-app-text-muted">
          Launch Quantization
          <AppSelect
            aria-label="Launch Quantization"
            disabled={!loaded}
            value={launchQuantization}
            options={CLIP_LAUNCH_QUANTIZATIONS.map((value) => ({
              value,
              label: value === '1 bar' ? '1 Bar' : value,
            }))}
            onValueChange={(value) => {
              const context = captureClipsContext();
              if (context && isClipLaunchQuantization(value))
                void submit(context, { type: 'setLaunchQuantization', value });
            }}
          />
        </label>
        <label className="inline-flex items-center gap-2 text-role-body text-app-text-muted">
          Launch Mode
          <AppSelect
            aria-label="Launch Mode"
            disabled={!loaded}
            value={launchMode}
            options={[
              { value: 'triggerFromStart', label: 'Trigger from Start' },
              { value: 'legatoFromClip', label: 'Legato from Clip' },
              { value: 'legatoFromProject', label: 'Legato from Project' },
            ]}
            onValueChange={(value) => {
              const context = captureClipsContext();
              if (context && isClipLaunchMode(value))
                void submit(context, { type: 'setLaunchMode', value });
            }}
          />
        </label>
        <button
          type="button"
          className={cn(clipButton, 'inline-flex items-center gap-1 disabled:opacity-40')}
          disabled={!loaded}
          aria-label="Stop All Clips"
          onClick={() => void runPlayback({ type: 'stop-all' })}
        >
          <Square size={12} fill="currentColor" aria-hidden="true" />
          Stop All Clips
        </button>
        {shared?.readiness === 'ready' && (
          <>
            {!shared.scoreParticipating && shared.transport === 'playing' && (
              <button
                type="button"
                className={clipButton}
                onClick={() => void directSharedPlayback({ type: 'join-score' })}
              >
                Join Score
              </button>
            )}
            <button
              type="button"
              className={clipButton}
              onClick={() => void directSharedPlayback({ type: 'return-all' })}
            >
              Return All to Score
            </button>
          </>
        )}
        {!columns.length && (
          <button className={clipButton} disabled={!loaded} onClick={addTrack}>
            Add Track Layer
          </button>
        )}
      </div>
      {shared && (
        <p
          role="status"
          className="border-b border-app-border px-3 py-1 text-role-callout text-app-text-muted"
        >
          {shared.reason ??
            (shared.readiness === 'ready'
              ? 'Shared Score and Clips audio ready'
              : shared.readiness === 'preparing'
                ? 'Preparing project audio…'
                : 'Project audio off')}
        </p>
      )}
      <div aria-live="polite" data-clips-playback-status="true" className="sr-only">
        {[
          pendingStops.length > 0
            ? pendingStops
                .map((stop) => {
                  const column = columns.find(
                    (col) => col.groupId === stop.groupId && col.trackId === stop.trackId,
                  );
                  const trackName = column?.trackName ?? stop.trackId;
                  return `${trackName} stopping at ${stop.quantizationLabel}`;
                })
                .join('; ')
            : '',
          sceneFeedback?.mode === 'mixed'
            ? `Mixed performance (${sceneFeedback.contributingSceneIds
                .map((id) => scenes.find((s) => s.id === id)?.name ?? id)
                .join(', ')})`
            : sceneFeedback?.mode === 'single'
              ? `Playing ${scenes.find((s) => s.id === sceneFeedback.contributingSceneIds[0])?.name ?? sceneFeedback.contributingSceneIds[0]}`
              : '',
          performanceId !== null && timingMode === 'v5-fallback'
            ? (timing?.reason ??
              'Enhanced clip phase and waveform playhead require an updated Blue Engine.')
            : performanceId !== null && timingMode === 'stale'
              ? 'Playback timing stale.'
              : '',
          preparing ? 'Preparing clips' : '',
        ]
          .filter(Boolean)
          .join('. ')}
      </div>
      {performanceId !== null &&
        (timingMode === 'v5-fallback' ||
          timingMode === 'stale' ||
          (timingMode === 'unavailable' && timing?.reason) ||
          sceneFeedback?.mode === 'mixed') && (
          <div
            role="status"
            aria-live="polite"
            data-clips-feedback-banner="true"
            className="flex flex-wrap items-center gap-2 border-b border-app-border bg-app-surface px-3 py-1 text-role-callout text-app-text-muted"
          >
            {sceneFeedback?.mode === 'mixed' && (
              <span className="font-semibold text-app-text">
                Mixed performance:{' '}
                {sceneFeedback.contributingSceneIds
                  .map((id) => scenes.find((s) => s.id === id)?.name ?? id)
                  .join(', ')}
              </span>
            )}
            {timingMode === 'v5-fallback' && (
              <span>
                {timing?.reason ??
                  'Enhanced clip phase and waveform playhead require an updated Blue Engine; basic Clips playback remains active.'}
              </span>
            )}
            {timingMode === 'stale' && (
              <span>Timing stale — waiting for fresh engine observation.</span>
            )}
            {timingMode === 'unavailable' && timing?.reason && <span>{timing.reason}</span>}
          </div>
        )}
      {eligibilityState?.kind === 'checking' && (
        <span role="status" className="sr-only">
          Checking {eligibilityState.targetLabel}…
        </span>
      )}
      {shared && (
        <span role="status" className="sr-only">
          {shared.tracks
            .flatMap(({ trackId, issue }) =>
              issue
                ? [
                    `${columns.find((column) => column.trackId === trackId)?.trackName ?? 'Track'}: ${issue.reason}`,
                  ]
                : [],
            )
            .join(' ')}
        </span>
      )}
      {eligibilityState && eligibilityState.kind !== 'checking' && (
        <div
          role="status"
          aria-live="polite"
          data-clips-eligibility-strip="true"
          className="flex flex-wrap items-start justify-between gap-2 border-b border-app-border bg-app-surface px-3 py-1.5 text-role-body"
        >
          <div className="min-w-0 flex-1 space-y-0.5">
            {eligibilityState.kind === 'error' ? (
              <p className="text-app-text">
                <span className="font-semibold">Checks outstanding</span> ·{' '}
                {eligibilityState.targetLabel}: {eligibilityState.message}
              </p>
            ) : (
              <>
                <p className="text-app-text">
                  <span className="font-semibold">
                    {eligibilityState.result.status === 'blocked'
                      ? 'Known blocker'
                      : 'Checks outstanding'}
                  </span>{' '}
                  · <span className="text-app-text-muted">{eligibilityState.targetLabel}</span>
                </p>
                {eligibilityState.result.reasons.length > 0 && (
                  <ul className="space-y-0.5 text-role-callout text-app-text-muted">
                    {eligibilityState.result.reasons.map((reason, index) => {
                      const targetPrefix = formatEligibilityReasonTarget(
                        reason,
                        columns,
                        chosenScene,
                      );
                      return (
                        <li
                          key={`${reason.code}-${reason.trackId ?? ''}-${reason.clipId ?? ''}-${index}`}
                        >
                          {targetPrefix && (
                            <span className="font-semibold text-app-text">{targetPrefix}: </span>
                          )}
                          <span>{reason.message}</span>
                          {reason.remedy && (
                            <span className="text-app-text"> Remedy: {reason.remedy}</span>
                          )}
                        </li>
                      );
                    })}
                  </ul>
                )}
                {eligibilityState.result.deferredChecks.length > 0 && (
                  <p className="text-role-callout text-app-text-muted">
                    {eligibilityState.result.deferredChecks.join(' ')}
                  </p>
                )}
              </>
            )}
          </div>
          <button
            type="button"
            aria-label="Recheck eligibility"
            className="shrink-0 rounded border border-app-border bg-app-surface-strong px-2 py-0.5 text-role-callout text-app-text hover:bg-app-hover focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-app-focus"
            onClick={() => {
              focusTarget(chosen);
              setEligibilityNonce((n) => n + 1);
            }}
          >
            Recheck
          </button>
        </div>
      )}
      {!columns.length && (
        <p className="px-3 pt-2 text-role-body text-app-text-muted">
          Add a Track Layer to give scenes a clip destination.
        </p>
      )}
      {!scenes.length && (
        <p className="px-3 py-2 text-role-body text-app-text-muted">
          Create a scene to organize clips across Tracks. Projects saved with scenes require Blue
          3.1 or later for editing.
        </p>
      )}
      <div className="min-h-0 flex-1 overflow-auto p-2">
        <table
          role="grid"
          aria-label="Clips"
          className="border-separate border-spacing-1 text-left"
        >
          <thead className="sticky top-0 z-10 bg-app-bg">
            <tr>
              <th scope="col" className="sticky left-0 min-w-32 bg-app-bg px-2 text-role-body">
                Scene
              </th>
              {columns.map((c) => {
                const trackLabel =
                  showGroupName && c.groupName && c.groupName !== c.trackName
                    ? `${c.groupName} / ${c.trackName}`
                    : c.trackName;
                const trackPendingStop = pendingStops.find(
                  (stop) => stop.groupId === c.groupId && stop.trackId === c.trackId,
                );
                const sharedTrack = shared?.tracks.find((track) => track.trackId === c.trackId);
                return (
                  <th
                    scope="col"
                    aria-label={c.trackName}
                    key={JSON.stringify([c.groupId, c.trackId])}
                    className="min-w-36 px-2 pb-1 align-top"
                  >
                    <div className="flex items-start justify-between gap-1.5">
                      <div className="min-w-0">
                        <span className="block truncate text-role-headline font-bold">
                          {c.trackName}
                        </span>
                        {showGroupName && c.groupName && c.groupName !== c.trackName && (
                          <span className="block truncate text-role-callout text-app-text-muted">
                            {c.groupName}
                          </span>
                        )}
                      </div>
                      <button
                        type="button"
                        disabled={!loaded}
                        aria-label={`Stop ${trackLabel}`}
                        title={`Stop ${trackLabel}`}
                        className="inline-flex shrink-0 items-center gap-1 rounded border border-app-border bg-app-surface px-1.5 py-0.5 text-role-callout text-app-text hover:bg-app-hover focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-app-focus disabled:opacity-40"
                        onClick={() =>
                          void runPlayback({
                            type: 'stop-track',
                            groupId: c.groupId,
                            trackId: c.trackId,
                          })
                        }
                      >
                        <Square size={10} fill="currentColor" aria-hidden="true" />
                        <span>Stop</span>
                      </button>
                    </div>
                    {sharedTrack && (
                      <div className="mt-1 flex flex-wrap items-center gap-1 text-role-callout">
                        <span role="status">
                          {sharedTrack.source === 'score'
                            ? 'Follow Score'
                            : sharedTrack.source === 'clip'
                              ? 'Playing Clip'
                              : 'Clips stopped'}
                          {sharedTrack.pending &&
                            (sharedTrack.pending.source === 'score'
                              ? ' · Return queued'
                              : sharedTrack.pending.source === 'clip'
                                ? ' · Launch queued'
                                : ' · Stop queued')}
                        </span>
                        {sharedTrack.pending?.beat !== undefined && (
                          <span>
                            Beat {sharedTrack.pending.beat}
                            {sharedTrack.pending.pass && sharedTrack.pending.pass !== '0'
                              ? ` · pass ${BigInt(sharedTrack.pending.pass) + 1n}`
                              : ''}
                            {sharedTrack.pending.clipId &&
                              (() => {
                                const scene = scenes.find(
                                  ({ id }) => id === sharedTrack.pending?.sceneId,
                                );
                                const cell = scene?.cells.find(
                                  (cell) =>
                                    cell.kind === 'clip' &&
                                    cell.clipId === sharedTrack.pending?.clipId,
                                );
                                return cell ? ` · ${clipCellName(cell)}` : '';
                              })()}
                          </span>
                        )}
                        {sharedTrack.issue && (
                          <span className="text-app-danger">{sharedTrack.issue.reason}</span>
                        )}
                        {sharedTrack.source !== 'score' && (
                          <>
                            <button
                              type="button"
                              className={clipButton}
                              aria-label={`Return ${trackLabel} to Score`}
                              onClick={() =>
                                void directSharedPlayback({
                                  type: 'return-track',
                                  trackId: c.trackId,
                                })
                              }
                            >
                              Return
                            </button>
                            <button
                              type="button"
                              className={clipButton}
                              aria-label={`Return ${trackLabel} to Score now`}
                              onClick={() =>
                                void directSharedPlayback({
                                  type: 'return-now',
                                  trackId: c.trackId,
                                })
                              }
                            >
                              Return Now
                            </button>
                          </>
                        )}
                        {sharedTrack.pending && (
                          <button
                            type="button"
                            className={clipButton}
                            aria-label={`Cancel queued change on ${trackLabel}`}
                            onClick={() => {
                              if (sharedTrack.pending)
                                void directSharedPlayback({
                                  type: 'cancel-track',
                                  trackId: c.trackId,
                                  commandId: sharedTrack.pending.commandId,
                                });
                            }}
                          >
                            Cancel
                          </button>
                        )}
                      </div>
                    )}
                    {trackPendingStop && (
                      <div className="mt-1 flex items-center justify-between gap-1 text-role-callout text-app-text">
                        <span data-track-pending-stop="true" className="truncate">
                          Stopping ({trackPendingStop.quantizationLabel})
                        </span>
                        <button
                          type="button"
                          aria-label={`Cancel queued stop on ${trackLabel}`}
                          title={`Cancel queued stop on ${trackLabel}`}
                          className="shrink-0 rounded border border-app-border bg-app-surface px-1.5 py-0.5 text-role-callout hover:bg-app-hover focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-app-focus"
                          onClick={() =>
                            void runPlayback({
                              type: 'cancel-track-stop',
                              groupId: trackPendingStop.groupId,
                              trackId: trackPendingStop.trackId,
                              instanceId: trackPendingStop.instanceId,
                              stopRevision: trackPendingStop.stopRevision,
                            })
                          }
                        >
                          Cancel
                        </button>
                      </div>
                    )}
                  </th>
                );
              })}
            </tr>
          </thead>
          <tbody>
            {scenes.map((s, row) => {
              const rowTarget = { sceneId: s.id };
              const isContributingScene =
                sceneFeedback?.contributingSceneIds.includes(s.id) ?? false;
              const sceneState = !isContributingScene
                ? 'idle'
                : sceneFeedback?.mode === 'mixed'
                  ? 'mixed'
                  : 'playing';
              return (
                <tr key={s.id}>
                  <th
                    scope="row"
                    data-scene-drop-before={s.id}
                    data-clip-transfer-target={
                      (dropFeedback?.key === 'scene:' + s.id && dropFeedback.valid) || undefined
                    }
                    className="sticky left-0 bg-app-bg data-[clip-transfer-target=true]:shadow-[inset_0_2px_var(--color-app-focus)]"
                    onDragOver={(event) => handleSceneDrag(event, s.id, false)}
                    onDrop={(event) => handleSceneDrag(event, s.id, true)}
                    onDragLeave={(event) => {
                      if (!containsNode(event.currentTarget, event.relatedTarget))
                        leaveDropTarget();
                    }}
                    data-grid-target={targetKey(rowTarget)}
                    data-scene-state={sceneState}
                  >
                    <div
                      className={cn(
                        'flex min-h-10 rounded border border-app-border bg-app-surface',
                        sceneState !== 'idle' && 'border-app-accent',
                      )}
                      style={{ borderLeft: '3px solid ' + s.color }}
                    >
                      <button
                        type="button"
                        tabIndex={chosen?.sceneId === s.id && !chosenColumn ? 0 : -1}
                        className="flex min-w-0 flex-1 items-center gap-2 px-2 text-left text-role-body hover:bg-app-hover focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-app-focus"
                        aria-label={
                          sceneState === 'idle'
                            ? 'Launch scene ' + s.name
                            : `Launch scene ${s.name}, ${sceneState === 'mixed' ? 'Mixed' : 'Playing'}`
                        }
                        onClick={() => void runPlayback({ type: 'launch-scene', sceneId: s.id })}
                        onFocus={() => selectTarget(rowTarget)}
                        onKeyDown={(event) => navigate(event, row, -1)}
                      >
                        <Play size={13} className="shrink-0" aria-hidden="true" />
                        <span className="truncate">{s.name}</span>
                        {sceneState !== 'idle' && (
                          <span className="shrink-0 text-role-callout text-app-accent">
                            {sceneState === 'mixed' ? 'Mixed' : 'Playing'}
                          </span>
                        )}
                      </button>
                      <span
                        draggable
                        data-scene-drag-handle
                        aria-hidden="true"
                        title={`Drag scene ${s.name}`}
                        className="grid w-5 shrink-0 cursor-grab place-items-center text-app-text-muted active:cursor-grabbing"
                        onDragStart={(event) =>
                          startDrag(event, () => ({ kind: 'scene', sceneId: s.id }))
                        }
                        onDragEnd={endDrag}
                        onClick={(event) => event.stopPropagation()}
                      >
                        <GripVertical size={12} />
                      </span>
                      <GridActions
                        label={s.name + ', scene actions'}
                        actions={actions(s, row)}
                        selected={chosen?.sceneId === s.id && !chosenColumn}
                        navigate={(e) => navigate(e, row, -1)}
                        onFocus={() => selectTarget(rowTarget)}
                      />
                    </div>
                  </th>
                  {columns.map((c, col) => {
                    const target = { sceneId: s.id, groupId: c.groupId, trackId: c.trackId };
                    const cell = clipCellAt(s, c);
                    const name = clipCellName(cell);
                    const mode =
                      cell?.kind === 'clip'
                        ? cell.mode === 'loop'
                          ? 'Loop'
                          : 'One-shot'
                        : undefined;
                    return (
                      <td
                        key={targetKey(target)}
                        data-grid-target={targetKey(target)}
                        data-audio-drop={
                          (dropFeedback?.key === targetKey(target) &&
                            dropFeedback.valid &&
                            (binObservation.current?.family === 'native-audio' ||
                              binObservation.current?.family === 'file-manager')) ||
                          undefined
                        }
                        data-clip-transfer-target={
                          (dropFeedback?.key === targetKey(target) && dropFeedback.valid) ||
                          undefined
                        }
                        className="data-[clip-transfer-target=true]:outline-2 data-[clip-transfer-target=true]:-outline-offset-2 data-[clip-transfer-target=true]:outline-app-focus"
                        onDragOver={(event) =>
                          handleBinDrag(event, s, c, targetKey(target), cell, false)
                        }
                        onDrop={(event) =>
                          handleBinDrag(event, s, c, targetKey(target), cell, true)
                        }
                        onDragLeave={(event) => {
                          if (!containsNode(event.currentTarget, event.relatedTarget))
                            leaveDropTarget();
                        }}
                      >
                        <ClipBin
                          label={[
                            s.name,
                            c.groupName ? c.groupName + ' / ' + c.trackName : c.trackName,
                            cell?.kind === 'clip' ? 'Clip ' + name : name,
                            mode,
                          ]
                            .filter(Boolean)
                            .join(', ')}
                          address={s.name + ' on ' + c.trackName}
                          cell={cell}
                          playing={cell?.kind === 'clip' && playingClipIds.has(cell.clipId)}
                          queued={cell?.kind === 'clip' && queuedClipIds.has(cell.clipId)}
                          activeInstance={
                            cell?.kind === 'clip'
                              ? (instances.find(
                                  (inst) =>
                                    inst.state === 'active' &&
                                    inst.sceneId === s.id &&
                                    inst.groupId === c.groupId &&
                                    inst.trackId === c.trackId &&
                                    inst.clipId === cell.clipId,
                                ) ?? null)
                              : null
                          }
                          timing={timing}
                          timingMode={timingMode}
                          pendingStop={
                            cell?.kind === 'clip'
                              ? pendingStops.find(
                                  (stop) =>
                                    stop.groupId === c.groupId &&
                                    stop.trackId === c.trackId &&
                                    stop.clipId === cell.clipId,
                                )
                              : undefined
                          }
                          actions={actions(s, row, c, cell)}
                          selected={chosen != null && targetKey(chosen) === targetKey(target)}
                          onFocus={() => selectTarget(target)}
                          navigate={(e) => navigate(e, row, col)}
                          onSelect={() => selectClip(cell)}
                          onEdit={(context) => {
                            if (cell?.kind === 'clip') selectClip(cell, true);
                            else void createClip(context, s.id, c, cell, 'PianoRoll');
                          }}
                          onToggleStop={(context) => toggleStop(context, s.id, c, cell)}
                          onDragStart={
                            cell?.kind === 'clip'
                              ? (event) =>
                                  startDrag(event, (context) => ({
                                    kind: 'bin',
                                    sceneId: s.id,
                                    track: clipTrackRef(c, context),
                                    clipId: cell.clipId,
                                  }))
                              : undefined
                          }
                          onDragEnd={endDrag}
                          onTransport={() => {
                            if (cell?.kind !== 'clip') return;
                            const transport = queuedClipIds.has(cell.clipId)
                              ? 'cancel-launch'
                              : playingClipIds.has(cell.clipId)
                                ? 'stop-clip'
                                : 'launch-clip';
                            void runPlayback(
                              { type: transport, sceneId: s.id, clipId: cell.clipId },
                              c,
                            );
                          }}
                        />
                      </td>
                    );
                  })}
                </tr>
              );
            })}
          </tbody>
        </table>
        {scenes.length > 0 && (
          <div
            data-scene-drop-end
            className="h-4 data-[clip-transfer-target=true]:shadow-[inset_0_2px_var(--color-app-focus)]"
            data-clip-transfer-target={
              (dropFeedback?.key === 'scene:' && dropFeedback.valid) || undefined
            }
            onDragOver={(event) => handleSceneDrag(event, null, false)}
            onDrop={(event) => handleSceneDrag(event, null, true)}
            onDragLeave={(event) => {
              if (!containsNode(event.currentTarget, event.relatedTarget)) leaveDropTarget();
            }}
          />
        )}
      </div>
      {dialog?.kind === 'place' && (
        <ScenePlacementDialog
          key={targetKey(dialog.target)}
          sceneId={dialog.target.sceneId}
          clipId={dialog.clipId}
          sourceTrack={dialogColumn && clipTrackRef(dialogColumn, dialog.context)}
          onClose={dismiss}
        />
      )}
      {dialog &&
        dialogScene &&
        dialogValid &&
        (dialog.kind === 'confirm' ? (
          <ClipsDialog
            title={dialog.label + '?'}
            onClose={dismiss}
            action={dialog.label}
            destructive
            onAccept={() => {
              restoreFocus.current = true;
              void submit(dialog.context, dialog.command);
            }}
          >
            <p>{dialog.description}</p>
          </ClipsDialog>
        ) : dialog.kind === 'edit' ? (
          <ClipMetadataDialog
            scene={dialogScene}
            column={dialogColumn}
            clip={dialogCell?.kind === 'clip' ? dialogCell : undefined}
            context={dialog.context}
            onClose={dismiss}
            onApply={(cmd) => {
              restoreFocus.current = true;
              void submit(dialog.context, cmd);
            }}
          />
        ) : null)}
      {dialog &&
        (dialog.kind === 'duplicate' || dialog.kind === 'move' || dialog.kind === 'copy') &&
        dialog.clipId &&
        dialog.target.groupId &&
        dialog.target.trackId && (
          <ClipDestinationDialog
            source={{
              kind: dialog.kind,
              sceneId: dialog.target.sceneId,
              clipId: dialog.clipId,
              track: {
                rootGroupId: dialog.target.groupId,
                trackId: dialog.target.trackId,
                projectSessionId: dialog.context.sessionId,
                projectRevision: dialog.context.revision,
              },
            }}
            onClose={dismiss}
            onCommitted={(destination) => {
              if (dialog.kind === 'move' && dialog.clipId) clearMovedEditor(dialog.clipId);
              restoreFocus.current = false;
              pendingDestinationFocus.current = destination;
              selectTarget(destination);
              setDialog(null);
            }}
          />
        )}
    </section>
  );
}
