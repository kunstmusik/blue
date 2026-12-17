import { BLUE_LIBRARY_DRAG_MIME } from '../../libraries/library-drag-drop';
import {
  useCallback,
  useEffect,
  useId,
  useLayoutEffect,
  useRef,
  useState,
  type DragEvent,
  type KeyboardEvent,
  type ReactNode,
  type RefObject,
} from 'react';
import { createPortal } from 'react-dom';
import * as DropdownMenu from '@radix-ui/react-dropdown-menu';
import {
  ChevronDown,
  CircleAlert,
  Ellipsis,
  GripVertical,
  Play,
  Plus,
  Square,
  X,
} from 'lucide-react';
import { toast } from 'sonner';
import {
  CLIP_LAUNCH_QUANTIZATIONS,
  createClipId,
  isClipLaunchMode,
  isClipLaunchQuantization,
} from '@blue/data';
import { AppSelect } from '../../AppSelect';
import { ConfirmationDialog } from '../../dialogs/ConfirmationDialog';
import type { AudioClipImportIntent } from '../../../../shared/file-manager';
import type {
  LibraryInsertionMode,
  LibraryTransferSourceReference,
} from '../../../../shared/unified-library';
import { formatLibraryError, PROJECT_MESSAGES_TAB } from '../../../../shared/xml-diagnostics';
import type { ClipEligibilityReason, SharedPlaybackFence } from '../../../../shared/clip-playback';
import type {
  ClipCellSnapshot,
  ClipSceneSnapshot,
  ClipsPatch,
} from '../../../../shared/project-editor';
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
import {
  requestSharedPlayback,
  AUDITION_CLIP_LAUNCH_REASON,
  getSharedPlaybackStatusSnapshot,
  ClipPlaybackError,
  StandaloneClipLaunchError,
  type SharedPlaybackAction,
} from '../../../hooks/use-shared-playback';
import { cn } from '../../../lib/cn';
import { useOutputStore } from '../../../stores/output-store';
import { useScoreSelectionStore } from '../../../stores/score-selection-store';
import { useWorkbenchStore } from '../../../stores/workbench-store';
import {
  handleClipLaunchFailure,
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
import { clipButton } from './clips/ClipsDialog';
import { ClipsMenuItem } from './clips/ClipsMenuItem';
import {
  clearActiveFileManagerDragPayload,
  readAudioDropIntent,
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
            } else {
              navigate(e);
              // Keep Radix from opening the menu at the last grid row.
              if (e.key === 'ArrowDown') e.preventDefault();
            }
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

const trackButton =
  'grid h-7 w-6 shrink-0 place-items-center rounded text-app-text-muted hover:bg-app-hover hover:text-app-text focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-app-focus data-[state=open]:bg-app-hover disabled:opacity-40';

function PlaybackActionsMenu({
  label,
  trigger,
  className,
  disabled,
  detail,
  actions,
}: {
  label: string;
  trigger: ReactNode;
  className: string;
  disabled?: boolean;
  detail?: string;
  actions: { label: string; disabled: boolean; onSelect: () => void }[];
}) {
  const host = useHostDocument();
  const detailId = useId();
  return (
    <DropdownMenu.Root modal={false}>
      <DropdownMenu.Trigger asChild>
        <button
          type="button"
          aria-label={label}
          aria-describedby={detail ? detailId : undefined}
          title={label}
          className={className}
          disabled={disabled}
          onPointerDown={(event) => event.currentTarget.focus()}
        >
          {trigger}
          {detail && (
            <span id={detailId} className="sr-only">
              {detail}
            </span>
          )}
        </button>
      </DropdownMenu.Trigger>
      {host && (
        <PopoutDropdownMenuPortal>
          <DropdownMenu.Content
            align="end"
            sideOffset={4}
            className="editor-context-menu max-h-[var(--radix-dropdown-menu-content-available-height)]"
            onKeyDownCapture={navigatePopoutMenu}
            {...portalEventIsolationProps}
          >
            {detail && (
              <DropdownMenu.Label className="max-w-64 px-3 py-1.5 text-role-callout wrap-anywhere text-app-text-muted">
                {detail}
              </DropdownMenu.Label>
            )}
            {actions.map((action) => (
              <DropdownMenu.Item
                key={action.label}
                className="editor-context-menu__item"
                disabled={action.disabled}
                onSelect={action.onSelect}
              >
                {action.label}
              </DropdownMenu.Item>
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

function reportPlaybackError(message: string, title = 'Playback failed'): void {
  toast.error(title, {
    id: 'playback-error',
    description: message,
    classNames: { description: 'whitespace-pre-wrap wrap-anywhere' },
  });
}

function reportClipError(message: string): void {
  toast.error(message);
}

function formatEligibilityReasonTarget(
  reason: ClipEligibilityReason,
  columns: readonly ClipColumn[],
  scene: ClipSceneSnapshot,
): string | null {
  const column =
    reason.groupId && reason.trackId
      ? columns.find((col) => col.groupId === reason.groupId && col.trackId === reason.trackId)
      : undefined;
  const cell = reason.clipId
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
  const filePath = useProjectStore((s) => s.filePath);
  const documentRevision = useProjectStore(getProjectDocumentRevision);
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
    sharedDiagnostic,
    auditioning,
  } = useClipPlayback();
  const openPanel = useWorkbenchStore((s) => s.openPanel);
  const clipboard = useScoreSelectionStore((s) => s.clipboard);
  const clipboardIntent = useSoundObjectClipboardIntent((s) => s.latest);
  const dragByElement = useRef(new WeakMap<HTMLElement, string>());
  const ownedDragId = useRef<string | null>(null);
  const slotCommands = useRef(Promise.resolve());
  const queuedStopMarkers = useRef(new Map<string, { marked: boolean }>());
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
  const sharedReady = shared?.readiness === 'ready';
  const sharedTracks = new Map(shared?.tracks.map((track) => [track.trackId, track]));
  const section = useRef<HTMLElement>(null);
  const createButton = useRef<HTMLButtonElement>(null);
  const lastFocused = useRef<Element | null>(null);
  const [selection, select] = useState<GridTarget | null>(null);
  const [sceneActionsFocused, setSceneActionsFocused] = useState(false);
  const focusedTarget = useRef<string | null>(null);
  function selectTarget(target: GridTarget, focusSceneActions = false) {
    const key = targetKey(target);
    focusedTarget.current = key;
    setSceneActionsFocused(focusSceneActions);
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

  function announceTransfer(message: string, libraryDragId?: string, pending = false) {
    clearTransferNotice();
    const notice = {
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
  const focusTarget = useCallback((target: GridTarget | null, sceneLaunch = false) => {
    const host = section.current;
    const button =
      target &&
      Array.from(
        host?.querySelectorAll<HTMLButtonElement>(
          sceneLaunch ? '[data-scene-launch]' : '[data-grid-focus]',
        ) ?? [],
      ).find(
        (b) =>
          b.closest<HTMLElement>('[data-grid-target]')?.dataset.gridTarget === targetKey(target),
      );
    (button || createButton.current)?.focus();
  }, []);
  const chosenScene = scenes.find((s) => s.id === selection?.sceneId) ?? scenes[0];
  const chosenColumn = columns.find(
    (c) => c.groupId === selection?.groupId && c.trackId === selection?.trackId,
  );
  const chosen = chosenScene
    ? { sceneId: chosenScene.id, groupId: chosenColumn?.groupId, trackId: chosenColumn?.trackId }
    : null;

  const selectedKey = chosen && targetKey(chosen);
  const standalone = !shared || shared.readiness === 'failed';
  const checkApi =
    typeof window.blueAPI?.readClipEligibility === 'function'
      ? window.blueAPI
      : host?.defaultView?.blueAPI;
  const pendingCheck = useRef<AbortController | null>(null);
  useLayoutEffect(() => {
    const hostWindow = host?.defaultView;
    const cancel = () => pendingCheck.current?.abort();
    hostWindow?.addEventListener('pagehide', cancel);
    return () => {
      hostWindow?.removeEventListener('pagehide', cancel);
      cancel();
    };
  }, [host, selectedKey, documentRevision, filePath, standalone]);

  async function checkPlayback(
    context: ClipsContext,
    scene: ClipSceneSnapshot,
    column?: ClipColumn,
    cell?: ClipCellSnapshot,
  ) {
    const owner = receivingHost.current;
    if (
      !checkApi?.readClipEligibility ||
      !standalone ||
      !owner ||
      owner.closed ||
      !isCurrent(context)
    )
      return;
    pendingCheck.current?.abort();
    const controller = new AbortController();
    pendingCheck.current = controller;
    const current = () =>
      !controller.signal.aborted &&
      !owner.closed &&
      isCurrent(context) &&
      useProjectStore.getState().filePath === filePath;
    const clipId = cell?.kind === 'clip' ? cell.clipId : undefined;
    const label = column
      ? [scene.name, column.trackName, clipCellName(cell)].join(' / ')
      : scene.name;
    let lines: string[];
    try {
      await flushProjectDocumentPatches();
      if (!current()) return;
      const requestId = crypto.randomUUID();
      controller.signal.addEventListener(
        'abort',
        () => {
          void checkApi.cancelClipEligibility?.(requestId).catch(() => {});
        },
        { once: true },
      );
      const result = await checkApi.readClipEligibility(
        { ...context, sceneId: scene.id, ...(clipId !== undefined && { clipId }) },
        requestId,
      );
      if (
        !current() ||
        result.documentId !== context.documentId ||
        result.sessionId !== context.sessionId ||
        result.revision !== context.revision ||
        result.sceneId !== scene.id ||
        result.clipId !== clipId
      )
        return;
      lines = result.reasons.map((reason) => {
        const target = !column && formatEligibilityReasonTarget(reason, columns, scene);
        const detail = [reason.message, reason.remedy].filter(Boolean).join(' ');
        return target ? target + ' — ' + detail : detail;
      });
      if (result.status === 'passed') lines.unshift('No playback problems found before launch.');
      lines.push(...result.deferredChecks);
    } catch (cause) {
      if (!current()) return;
      lines = [cause instanceof Error ? cause.message : String(cause)];
    } finally {
      if (pendingCheck.current === controller) pendingCheck.current = null;
    }
    if (performanceId !== null && timingMode === 'v5-fallback') {
      lines.push('Update Blue Engine to display clip positions.');
    } else if (timingMode === 'unavailable') {
      lines.push('Clip positions are unavailable in this performance.');
    }
    if (sharedDiagnostic) lines.push(sharedDiagnostic);
    const output = useOutputStore.getState();
    output.appendToTab(PROJECT_MESSAGES_TAB, [label, ...lines, ''].join('\n'));
    output.selectTab(PROJECT_MESSAGES_TAB);
    openPanel('OutputTopComponent');
  }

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
    if (auditioning && (action.type === 'launch-clip' || action.type === 'launch-scene')) {
      reportPlaybackError(AUDITION_CLIP_LAUNCH_REASON);
      return;
    }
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
    const currentContext = (samePerformance = true) => {
      const current = captureClipsContext();
      if (
        !active.current ||
        windowClosed ||
        initiatingWindow.closed ||
        section.current?.ownerDocument.defaultView !== initiatingWindow ||
        current?.documentId !== captured.documentId ||
        current.sessionId !== captured.sessionId ||
        (samePerformance && (observedClipPerformanceId(current) ?? null) !== observedPerformance)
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
      const current = currentContext(!(cause instanceof StandaloneClipLaunchError));
      if (!current || (sentRevision !== undefined && current.revision !== sentRevision)) return;
      if (handleClipLaunchFailure(cause)) return;
      const failure = cause instanceof ClipPlaybackError ? cause.failure : undefined;
      if (!stillObservesSharedGesture(sharedFence, affected, failure?.launchIntentId)) return;
      if (failure?.missingInstrument !== undefined) {
        reportPlaybackError(
          `Instrument ${failure.missingInstrument} is missing or disabled.`,
          action.type === 'launch-scene' ? 'Cannot launch scene' : 'Cannot launch clip',
        );
      } else {
        reportPlaybackError(cause instanceof Error ? cause.message : String(cause));
      }
    } finally {
      initiatingWindow.removeEventListener('pagehide', onPageHide);
    }
  }

  async function directSharedPlayback(action: SharedPlaybackAction) {
    const owner = receivingHost.current;
    if (!shared?.fence || !active.current || !owner || owner.closed || owner.window.closed) return;
    const fence = shared.fence;
    try {
      await requestSharedPlayback(fence, action);
    } catch (error) {
      if (
        active.current &&
        !owner.closed &&
        !owner.window.closed &&
        stillObservesSharedGesture(fence, 'trackId' in action ? [action.trackId] : undefined)
      )
        reportPlaybackError(error instanceof Error ? error.message : String(error));
    }
  }

  function stillObservesSharedGesture(
    fence: SharedPlaybackFence | null | undefined,
    tracks?: readonly string[],
    launchIntentId?: string,
  ) {
    if (!fence) return true;
    const observed = getSharedPlaybackStatusSnapshot()?.fence;
    return (
      observed?.documentId === fence.documentId &&
      observed.sessionId === fence.sessionId &&
      observed.generation === fence.generation &&
      observed.runToken === fence.runToken &&
      // Main can publish this launch's own intent before its IPC response arrives.
      (tracks ?? Object.keys(fence.trackIntents ?? {})).every((trackId) => {
        const latest = observed.trackIntents?.[trackId] ?? '0';
        return latest === launchIntentId || latest === (fence.trackIntents?.[trackId] ?? '0');
      })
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

  function enqueueSlotCommand(
    context: ClipsContext,
    command: (current: ClipsContext, stillOpen: () => boolean) => Promise<void>,
  ) {
    const owner = receivingHost.current;
    const stillOpen = () => active.current && (!owner || (!owner.closed && !owner.window.closed));
    const submission = slotCommands.current.then(async () => {
      await flushProjectDocumentPatches({ allowDuringSettlement: true });
      const current = captureClipsContext();
      if (
        stillOpen() &&
        current?.documentId === context.documentId &&
        current.sessionId === context.sessionId
      ) {
        await command(current, stillOpen);
      }
    });
    // A failed edit owns its diagnostic. History, playback and drops only
    // wait for settlement and must still run after that edit fails.
    slotCommands.current = submission.catch((cause) => {
      if (stillOpen()) reportClipError(cause instanceof Error ? cause.message : String(cause));
    });
    return slotCommands.current;
  }

  function toggleStop(
    context: ClipsContext,
    sceneId: string,
    column: ClipColumn,
    observedStop: boolean,
    menuIntent?: boolean,
  ) {
    const key = targetKey({ sceneId, groupId: column.groupId, trackId: column.trackId });
    const queue = queuedStopMarkers.current;
    // Rapid rail presses alternate earlier local intents. Menu actions keep their displayed intent.
    const request = { marked: menuIntent ?? !(queue.get(key)?.marked ?? observedStop) };
    queue.set(key, request);
    return enqueueSlotCommand(context, async (current, stillOpen) => {
      const scene = useProjectStore.getState().clips.scenes.find((entry) => entry.id === sceneId);
      if (!scene) return;
      const cell = clipCellAt(scene, column);
      if (cell?.kind === 'clip') throw new Error('This bin now contains a clip.');
      if ((cell?.kind === 'stop') === request.marked) return;
      const patch: ClipsPatch = {
        type: request.marked ? 'setStop' : 'clearCell',
        sceneId,
        track: clipTrackRef(column, current),
        expected: expectedClipCell(cell),
      };
      await commitClipsPatch(
        current,
        patch,
        clipsPatchActionLabel(patch),
        undefined,
        stillOpen,
        true,
      );
    }).finally(() => {
      if (queue.get(key) === request) queue.delete(key);
    });
  }

  function createClip(
    context: ClipsContext,
    sceneId: string,
    column: ClipColumn,
    cell: ClipCellSnapshot | undefined,
    objectType: string,
  ) {
    if (cell?.kind === 'clip') return;
    void enqueueSlotCommand(context, async (current, stillOpen) => {
      const scene = useProjectStore.getState().clips.scenes.find((entry) => entry.id === sceneId);
      if (!scene || clipCellAt(scene, column)?.kind !== cell?.kind) {
        throw new Error('The bin changed. Choose a bin to create the clip.');
      }
      const target = targetKey({ sceneId, groupId: column.groupId, trackId: column.trackId });
      const clipId = createClipId();
      const patch: ClipsPatch = {
        type: 'createClip',
        sceneId,
        track: clipTrackRef(column, current),
        expected: { kind: cell?.kind ?? 'keep' },
        clipId,
        objectType,
      };
      await commitClipsPatch(
        current,
        patch,
        clipsPatchActionLabel(patch),
        undefined,
        stillOpen,
        true,
      );
      if (!stillOpen() || focusedTarget.current !== target) return;
      const updated = useProjectStore.getState().clips.scenes.find((entry) => entry.id === sceneId);
      const created = updated && clipCellAt(updated, column);
      if (created?.kind === 'clip' && created.clipId === clipId) selectClip(created, true);
    });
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
    message: string,
  ) {
    const notice = announceTransfer(message, dragSessionId, true);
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
      if (reason !== 'This is the source bin.') announceTransfer(reason, rejectedLibraryId);
      return;
    }
    if (
      internal
        ? !clipTransferGesture.claim(data, current)
        : !clipTransferGesture.claimExternal(data)
    )
      return;
    if (source?.kind !== 'library') announceTransfer(message);
    const slot = clipBinTransferTarget(context, scene.id, column, observedCell);
    const target = { sceneId: scene.id, groupId: column.groupId, trackId: column.trackId };
    if (source?.kind === 'library') {
      void applyLibraryDrop(
        context,
        scene,
        column,
        observedCell,
        source.descriptor.dragSessionId,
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
      const audio = readAudioDropIntent(data);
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
    announceTransfer(message);
    void runAction(async () => {
      if (await submit(context, { type: 'moveScene', sceneId, beforeSceneId }))
        focusDestination({ sceneId });
    });
  }

  function navigate(e: KeyboardEvent<HTMLButtonElement>, row: number, column: number) {
    if (e.altKey || e.ctrlKey || e.metaKey || e.shiftKey) return;
    const launchColumn = -2;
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
        nextColumn = launchColumn;
        break;
      case 'End':
        nextColumn = columns.length - 1;
        break;
      default:
        return;
    }
    const dest = scenes[nextRow];
    if (
      !dest ||
      nextColumn < launchColumn ||
      nextColumn >= columns.length ||
      (nextRow === row && nextColumn === column)
    )
      return;
    e.preventDefault();
    const track = columns[nextColumn];
    focusTarget(
      { sceneId: dest.id, groupId: track?.groupId, trackId: track?.trackId },
      nextColumn === launchColumn,
    );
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
    const checkAction: ClipGridAction[] =
      standalone && checkApi?.readClipEligibility
        ? [{ label: 'Check Playback', run: (c) => void checkPlayback(c, scene, column, cell) }]
        : [];
    if (!column)
      return [
        { label: 'Edit scene', run: (c) => open('edit', c) },
        ...checkAction,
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
      announceTransfer(describeClipBinTransfer(verb, scene, column, cell));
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
        onDisabled: (reason) => announceTransfer(reason),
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
      ...checkAction,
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
  const stale = dialog && dialog.context.revision !== documentRevision;
  useLayoutEffect(() => {
    if (
      (dialog?.kind === 'confirm' && (!dialogValid || stale)) ||
      (dialog?.kind === 'edit' && !dialogValid)
    ) {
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
      {importError && (
        <div className="flex shrink-0 items-center gap-2 border-b border-app-border px-3 py-2">
          <p role="alert" className="min-w-0 flex-1 break-words text-role-body text-app-danger">
            {importError}
          </p>
          <button
            type="button"
            className={cn(clipButton, 'shrink-0 p-1')}
            aria-label="Dismiss import error"
            onClick={() => {
              setImportError('');
              const target = section.current?.querySelector<HTMLButtonElement>(
                '[data-grid-target] button[tabindex="0"]',
              );
              (target ?? createButton.current)?.focus();
            }}
          >
            <X size={14} aria-hidden="true" />
          </button>
        </div>
      )}
      <div
        data-clips-toolbar
        className="flex flex-wrap items-center gap-2 border-b border-app-border bg-app-surface-strong px-3 py-2"
      >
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
        <PlaybackActionsMenu
          label="Score actions"
          trigger={
            <>
              Score <ChevronDown size={12} aria-hidden="true" />
            </>
          }
          className={cn(
            clipButton,
            'inline-flex items-center gap-1 data-[state=open]:bg-app-hover',
            !shared && 'invisible',
          )}
          disabled={!shared}
          actions={[
            {
              label: 'Join Score',
              disabled: !sharedReady || shared.scoreParticipating || shared.transport !== 'playing',
              onSelect: () => void directSharedPlayback({ type: 'join-score' }),
            },
            {
              label: 'Return All to Score',
              disabled:
                !sharedReady ||
                !shared.tracks.some((track) => track.source !== 'score' || track.pending),
              onSelect: () => void directSharedPlayback({ type: 'return-all' }),
            },
          ]}
        />
        {!columns.length && (
          <button className={clipButton} disabled={!loaded} onClick={addTrack}>
            Add Track Layer
          </button>
        )}
      </div>
      <div aria-live="polite" data-clips-playback-status="true" className="sr-only">
        {[
          shared?.tracks
            .flatMap(({ trackId, pending }) => {
              if (!pending) return [];
              const track =
                columns.find((column) => column.trackId === trackId)?.trackName ?? 'Track';
              switch (pending.source) {
                case 'score':
                  return [`${track} return queued`];
                case 'clip':
                  return [`${track} launch queued`];
                case 'stopped':
                  return [`${track} stop queued`];
              }
            })
            .join('. '),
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
          preparing ? 'Preparing clips' : '',
        ]
          .filter(Boolean)
          .join('. ')}
      </div>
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
      {!columns.length && (
        <p className="px-3 pt-2 text-role-body text-app-text-muted">
          Add a Track Layer to give scenes a clip destination.
        </p>
      )}
      {!scenes.length && (
        <p className="px-3 py-2 text-role-body text-app-text-muted">
          Create a scene to organize clips across Tracks. Projects saved with scenes require Blue
          3.0 or later for editing.
        </p>
      )}
      <div className="min-h-0 flex-1 overflow-auto p-2">
        <table
          role="grid"
          aria-label="Clips"
          className="w-0 table-fixed border-separate border-spacing-1 text-left"
        >
          <colgroup>
            <col className="w-44" />
            {columns.map((column) => (
              <col key={JSON.stringify([column.groupId, column.trackId])} className="w-48" />
            ))}
          </colgroup>
          <thead className="sticky top-0 z-20 bg-app-bg">
            <tr>
              <th scope="col" className="sticky start-0 z-10 bg-app-bg px-2 text-role-body">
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
                const sharedTrack = sharedTracks.get(c.trackId);
                const pending = sharedTrack?.pending;
                const sourceLabel =
                  sharedTrack?.source === 'score'
                    ? 'Follow Score'
                    : sharedTrack?.source === 'clip'
                      ? 'Playing Clip'
                      : sharedTrack?.source === 'stopped'
                        ? 'Silent'
                        : '';
                const stateCue =
                  pending || trackPendingStop
                    ? 'Queued'
                    : sharedTrack?.source === 'score'
                      ? 'Score'
                      : sharedTrack?.source === 'clip'
                        ? 'Clip'
                        : sharedTrack?.source === 'stopped'
                          ? 'Silent'
                          : '';
                const pendingLabel = pending
                  ? pending.source === 'score'
                    ? 'Return queued'
                    : pending.source === 'clip'
                      ? 'Launch queued'
                      : 'Stop queued'
                  : trackPendingStop
                    ? `Stopping (${trackPendingStop.quantizationLabel})`
                    : '';
                const pendingScene = pending?.clipId
                  ? scenes.find(({ id }) => id === pending.sceneId)
                  : undefined;
                const pendingCell = pendingScene?.cells.find(
                  (cell) => cell.kind === 'clip' && cell.clipId === pending?.clipId,
                );
                const playbackDetail = [
                  sourceLabel,
                  pendingLabel,
                  pending?.beat === undefined ? '' : 'Beat ' + pending.beat,
                  pending?.pass && pending.pass !== '0'
                    ? 'pass ' + (BigInt(pending.pass) + 1n)
                    : '',
                  pendingCell ? clipCellName(pendingCell) : '',
                  sharedTrack?.issue?.reason,
                ]
                  .filter(Boolean)
                  .join(' · ');
                const canReturn =
                  sharedReady && sharedTrack && (sharedTrack.source !== 'score' || pending);
                return (
                  <th
                    scope="col"
                    aria-label={c.trackName}
                    key={JSON.stringify([c.groupId, c.trackId])}
                    className="px-1"
                  >
                    <div className="flex h-8 items-center gap-0.5">
                      <span
                        className="min-w-0 flex-1 truncate text-role-body font-semibold"
                        title={trackLabel}
                      >
                        {trackLabel}
                      </span>
                      <span
                        aria-hidden="true"
                        data-track-pending-stop={Boolean(trackPendingStop) || undefined}
                        title={playbackDetail || undefined}
                        className={cn(
                          'inline-flex w-13 shrink-0 items-center gap-0.5 whitespace-nowrap text-role-callout font-normal text-app-text-muted',
                          stateCue === 'Queued' && 'text-app-warning',
                          stateCue === 'Clip' && 'text-app-accent',
                          sharedTrack?.issue && 'text-app-danger',
                        )}
                      >
                        {sharedTrack?.issue ? (
                          <CircleAlert size={9} className="shrink-0" />
                        ) : (
                          stateCue && <span className="size-1 shrink-0 rounded-full bg-current" />
                        )}
                        {stateCue}
                      </span>
                      <PlaybackActionsMenu
                        label={`${trackLabel} actions`}
                        trigger={<Ellipsis size={14} aria-hidden="true" />}
                        className={trackButton}
                        detail={playbackDetail}
                        actions={[
                          ...(shared
                            ? [
                                {
                                  label: 'Return to Score',
                                  disabled: !canReturn,
                                  onSelect: () =>
                                    void directSharedPlayback({
                                      type: 'return-track',
                                      trackId: c.trackId,
                                    }),
                                },
                                {
                                  label: 'Return to Score Now',
                                  disabled: !canReturn,
                                  onSelect: () =>
                                    void directSharedPlayback({
                                      type: 'return-now',
                                      trackId: c.trackId,
                                    }),
                                },
                                {
                                  label: 'Cancel queued change',
                                  disabled: !sharedReady || !pending,
                                  onSelect: () => {
                                    if (pending)
                                      void directSharedPlayback({
                                        type: 'cancel-track',
                                        trackId: c.trackId,
                                        commandId: pending.commandId,
                                      });
                                  },
                                },
                              ]
                            : []),
                          ...(!sharedReady
                            ? [
                                {
                                  label: 'Cancel queued stop',
                                  disabled: !trackPendingStop,
                                  onSelect: () => {
                                    if (trackPendingStop)
                                      void runPlayback({
                                        type: 'cancel-track-stop',
                                        groupId: trackPendingStop.groupId,
                                        trackId: trackPendingStop.trackId,
                                        instanceId: trackPendingStop.instanceId,
                                        stopRevision: trackPendingStop.stopRevision,
                                      });
                                  },
                                },
                              ]
                            : []),
                        ]}
                      />
                      <button
                        type="button"
                        disabled={!loaded}
                        aria-label={`Stop ${trackLabel}`}
                        title={`Stop ${trackLabel}`}
                        className={trackButton}
                        onClick={() =>
                          void runPlayback({
                            type: 'stop-track',
                            groupId: c.groupId,
                            trackId: c.trackId,
                          })
                        }
                      >
                        <Square size={10} fill="currentColor" aria-hidden="true" />
                      </button>
                    </div>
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
                    className="sticky start-0 z-10 bg-app-bg data-[clip-transfer-target=true]:shadow-[inset_0_2px_var(--color-app-focus)]"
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
                        'flex h-12 rounded border border-app-border bg-app-surface',
                        sceneState !== 'idle' && 'border-app-accent',
                      )}
                      style={{ borderLeft: '3px solid ' + s.color }}
                    >
                      <button
                        type="button"
                        data-scene-launch
                        aria-disabled={auditioning || undefined}
                        title={auditioning ? AUDITION_CLIP_LAUNCH_REASON : undefined}
                        tabIndex={
                          chosen?.sceneId === s.id && !chosenColumn && !sceneActionsFocused ? 0 : -1
                        }
                        className="flex min-w-0 flex-1 items-center gap-2 px-2 text-left text-role-body hover:bg-app-hover focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-app-focus aria-disabled:opacity-50"
                        aria-label={
                          sceneState === 'idle'
                            ? 'Launch scene ' + s.name
                            : `Launch scene ${s.name}, ${sceneState === 'mixed' ? 'Mixed' : 'Playing'}`
                        }
                        onClick={() => {
                          if (!auditioning)
                            void runPlayback({ type: 'launch-scene', sceneId: s.id });
                        }}
                        onFocus={() => selectTarget(rowTarget)}
                        onKeyDown={(event) => navigate(event, row, -2)}
                      >
                        <Play size={13} className="shrink-0" aria-hidden="true" />
                        <span className="grid min-w-0 flex-1 grid-rows-2">
                          <span className="truncate" title={s.name}>
                            {s.name}
                          </span>
                          {sceneState !== 'idle' && (
                            <span className="text-role-callout text-app-accent">
                              {sceneState === 'mixed' ? 'Mixed' : 'Playing'}
                            </span>
                          )}
                        </span>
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
                        selected={chosen?.sceneId === s.id && !chosenColumn && sceneActionsFocused}
                        navigate={(event) => navigate(event, row, -1)}
                        onFocus={() => selectTarget(rowTarget, true)}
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
                    const track = sharedReady ? sharedTracks.get(c.trackId) : undefined;
                    const sharedPlaying =
                      cell?.kind === 'clip' &&
                      track?.source === 'clip' &&
                      track.clipId === cell.clipId &&
                      track.sceneId === s.id
                        ? track
                        : undefined;
                    const sharedStop =
                      sharedPlaying?.pending?.source === 'stopped'
                        ? sharedPlaying.pending
                        : undefined;
                    const standaloneStop =
                      cell?.kind === 'clip'
                        ? pendingStops.find(
                            (stop) =>
                              stop.groupId === c.groupId &&
                              stop.trackId === c.trackId &&
                              stop.clipId === cell.clipId,
                          )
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
                          sharedPhase={auditioning ? undefined : sharedPlaying?.clipPhase}
                          launchDisabledReason={
                            auditioning ? AUDITION_CLIP_LAUNCH_REASON : undefined
                          }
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
                          stopBoundary={
                            standaloneStop?.quantizationLabel ??
                            (sharedStop
                              ? sharedStop.beat === undefined
                                ? null
                                : `beat ${sharedStop.beat}`
                              : undefined)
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
                          onToggleStop={(context, menuIntent) =>
                            toggleStop(context, s.id, c, cell?.kind === 'stop', menuIntent)
                          }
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
      <div
        role={dropFeedback?.message || transferStatus ? 'status' : undefined}
        aria-live="polite"
        className="h-7 shrink-0 truncate border-t border-app-border bg-app-surface-subtle px-3 py-1 text-role-callout empty:hidden"
        title={dropFeedback?.message ?? transferStatus}
      >
        {dropFeedback?.message ?? transferStatus}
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
        (dialog.kind === 'confirm' && host ? (
          createPortal(
            <div {...portalEventIsolationProps}>
              <ConfirmationDialog
                open
                role="dialog"
                title={dialog.label + '?'}
                description={dialog.description}
                actions={[
                  { id: 'cancel', label: 'Cancel', intent: 'cancel' },
                  { id: 'confirm', label: dialog.label, intent: 'destructive' },
                ]}
                cancelActionId="cancel"
                onDecision={(action) => {
                  if (action !== 'confirm') {
                    dismiss();
                    return;
                  }
                  restoreFocus.current = true;
                  void submit(dialog.context, dialog.command);
                }}
              />
            </div>,
            host.body,
          )
        ) : dialog.kind === 'edit' ? (
          <ClipMetadataDialog
            scene={dialogScene}
            column={dialogColumn}
            clip={dialogCell?.kind === 'clip' ? dialogCell : undefined}
            context={dialog.context}
            onClose={dismiss}
          />
        ) : null)}
      {dialog &&
        (dialog.kind === 'duplicate' || dialog.kind === 'move' || dialog.kind === 'copy') &&
        dialog.clipId &&
        dialog.target.groupId &&
        dialog.target.trackId && (
          <ClipDestinationDialog
            context={dialog.context}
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
