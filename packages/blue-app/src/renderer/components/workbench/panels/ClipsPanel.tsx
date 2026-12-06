import {
  useCallback,
  useEffect,
  useLayoutEffect,
  useRef,
  useState,
  type KeyboardEvent,
  type RefObject,
} from 'react';
import * as DropdownMenu from '@radix-ui/react-dropdown-menu';
import { Ellipsis, Play, Plus, Square } from 'lucide-react';
import { toast } from 'sonner';
import {
  CLIP_LAUNCH_QUANTIZATIONS,
  createClipId,
  isClipLaunchMode,
  isClipLaunchQuantization,
} from '@blue/data';
import { AppSelect } from '../../AppSelect';
import {
  BLUE_FILE_MANAGER_DRAG_MIME,
  type AudioClipImportIntent,
} from '../../../../shared/file-manager';
import type {
  ClipEligibilityReason,
  ClipEligibilityResult,
} from '../../../../shared/clip-playback';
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
import { useProjectHistory } from '../../../hooks/use-project-history';
import { cn } from '../../../lib/cn';
import { useScoreSelectionStore } from '../../../stores/score-selection-store';
import { useWorkbenchStore } from '../../../stores/workbench-store';
import {
  observedClipPerformanceId,
  requestClipPlayback,
  useClipPlayback,
  type ClipPlaybackAction,
} from './clips/use-clip-playback';
import { clipClipboardEntry, clipPasteDisabled } from './clips/clip-clipboard';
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
  clipCellAt,
  clipCellName,
  clipTrackColumns,
  clipTrackRef,
  commitClipsPatch,
  expectedClipCell,
  type ClipsContext,
  type ClipColumn,
} from './clips/clip-commands';

type GridTarget = { sceneId: string; groupId?: string; trackId?: string };
type Dialog =
  | {
      kind: 'edit' | 'duplicate' | 'place';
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
    performanceId,
    clockRunning,
    preparing,
    error: playbackError,
  } = useClipPlayback();
  const openPanel = useWorkbenchStore((s) => s.openPanel);
  const clipboard = useScoreSelectionStore((s) => s.clipboard);
  const clipboardSequence = useRef(0);
  const slotCommands = useRef(Promise.resolve());
  const host = useHostDocument();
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
    focusedTarget.current = targetKey(target);
    select(target);
  }
  const [dialog, setDialog] = useState<Dialog | null>(null);
  const [audioDropTarget, setAudioDropTarget] = useState<string | null>(null);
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
    !loaded || !documentId || !chosenScene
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
        setEligibilityState({ kind: 'ready', targetLabel, result });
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
      const focused = lastFocused.current;
      const host = focused?.ownerDocument;
      if (host?.hasFocus() && host.activeElement === focused) replacedFocus.current = focused;
    };
  }, [replacedFocus]);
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
    if (!dialog && restoreFocus.current) {
      restoreFocus.current = false;
      focusTarget(chosen);
    }
  }, [dialog, chosen, focusTarget]);
  async function submit(
    context: ClipsContext,
    command: ClipsPatch,
    label = clipsPatchActionLabel(command),
  ) {
    setDialog(null);
    setBusy(true);
    const creating = command.type === 'createScene' || command.type === 'duplicateScene';
    try {
      await commitClipsPatch(context, command, label, undefined, () => active.current);
      if (creating && active.current) setBeforeCreation(new Set(scenes.map((s) => s.id)));
      return true;
    } catch (cause) {
      if (active.current) {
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
        await requestClipPlayback(action, current, observedPerformance);
      }
    } catch (cause) {
      const current = currentContext();
      if (current && (sentRevision === undefined || current.revision === sentRevision)) {
        reportPlaybackError(cause instanceof Error ? cause.message : String(cause));
      }
    } finally {
      initiatingWindow.removeEventListener('pagehide', onPageHide);
    }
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
    const open = (kind: 'edit' | 'duplicate' | 'place', context: ClipsContext) =>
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
    const slot = (c: ClipsContext) => ({
      sceneId: scene.id,
      track: clipTrackRef(column, c),
      expected: expectedClipCell(cell),
    });
    const paste: ClipGridAction = {
      label: 'Paste',
      shortcut: 'v',
      disabledReason: clipPasteDisabled(clipboard),
      run: (context) =>
        void runAction(async () => {
          const entry = clipboard[0];
          if (!entry) return;
          const serializedXml = await readScoreEntryXml(entry);
          if (!serializedXml) throw new Error('Could not read the copied SoundObject.');
          if (!active.current || !isCurrent(context)) return;
          await submit(context, {
            type: 'pasteClip',
            ...slot(context),
            clipId: createClipId(),
            serializedXml,
            mode: entry.clipMode ?? 'oneShot',
          });
        }),
    };
    const audioImport: ClipGridAction = {
      label: cell?.kind === 'clip' ? 'Replace with audio file…' : 'Import audio file…',
      run: (context) => void importAudio(context, scene.id, column, cell, { kind: 'picker' }),
    };
    if (cell?.kind !== 'clip') {
      return [
        audioImport,
        paste,
        ...CLIP_SOUND_OBJECT_TYPES.map((type) => ({
          label: type,
          run: (context: ClipsContext) => void createClip(context, scene.id, column, cell, type),
        })),
      ];
    }
    const toClipboard = (context: ClipsContext, cut: boolean) =>
      void runAction(async () => {
        const sequence = ++clipboardSequence.current;
        const previous = useScoreSelectionStore.getState().clipboard;
        const serializedXml = await window.blueAPI.readScoreObjectXml(cell.editorTarget);
        if (!serializedXml) throw new Error('Could not read this SoundObject.');
        const stillCopying = () =>
          sequence === clipboardSequence.current &&
          previous === useScoreSelectionStore.getState().clipboard;
        if (!active.current || !isCurrent(context) || !stillCopying()) return;
        const entry = clipClipboardEntry(cell, serializedXml);
        if (cut && !(await submit(context, { type: 'clearCell', ...slot(context) }, 'Cut clip')))
          return;
        if (stillCopying()) useScoreSelectionStore.getState().copySelected([entry]);
      });
    return [
      { label: 'Open SoundObject', run: () => selectClip(cell, true) },
      { label: 'Edit clip', run: (c) => open('edit', c) },
      { label: 'Duplicate clip', run: (c) => open('duplicate', c) },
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
      paste,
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
    if (dialog && dialog.kind !== 'place' && (!dialogValid || stale)) {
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
      className="flex h-full min-h-0 flex-col bg-app-bg text-app-text"
    >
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
          <Square size={12} aria-hidden="true" />
          Stop All Clips
        </button>
        {!columns.length && (
          <button className={clipButton} disabled={!loaded} onClick={addTrack}>
            Add Track Layer
          </button>
        )}
      </div>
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
          timingMode === 'unavailable' ||
          sceneFeedback?.mode === 'mixed' ||
          (clockRunning && sceneFeedback?.mode === 'silent')) && (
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
            {clockRunning && sceneFeedback?.mode === 'silent' && (
              <span>Clock running (silent)</span>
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
      {eligibilityState && (
        <div
          role="status"
          aria-live="polite"
          data-clips-eligibility-strip="true"
          className="flex flex-wrap items-start justify-between gap-2 border-b border-app-border bg-app-surface px-3 py-1.5 text-role-body"
        >
          <div className="min-w-0 flex-1 space-y-0.5">
            {eligibilityState.kind === 'checking' ? (
              <p className="text-app-text-muted">Checking {eligibilityState.targetLabel}…</p>
            ) : eligibilityState.kind === 'error' ? (
              <p className="text-app-text">
                <span className="font-semibold">Checks outstanding</span> ·{' '}
                {eligibilityState.targetLabel}: {eligibilityState.message}
              </p>
            ) : (
              <>
                <p className="text-app-text">
                  <span className="font-semibold">
                    {eligibilityState.result.status === 'passed'
                      ? 'Passed available checks'
                      : eligibilityState.result.status === 'blocked'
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
            onClick={() => setEligibilityNonce((n) => n + 1)}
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
                        <Square size={10} aria-hidden="true" />
                        <span>Stop</span>
                      </button>
                    </div>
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
                    className="sticky left-0 bg-app-bg"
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
                        data-audio-drop={audioDropTarget === targetKey(target) || undefined}
                        className="data-[audio-drop=true]:outline-2 data-[audio-drop=true]:-outline-offset-2 data-[audio-drop=true]:outline-app-focus"
                        onDragOver={(event) => {
                          const { types, files, items } = event.dataTransfer;
                          if (
                            !types.includes('Files') &&
                            !types.includes(BLUE_FILE_MANAGER_DRAG_MIME)
                          )
                            return;
                          event.preventDefault();
                          const valid = types.includes(BLUE_FILE_MANAGER_DRAG_MIME)
                            ? files.length === 0 && !types.includes('Files')
                            : files.length <= 1 &&
                              Array.from(items).filter((item) => item.kind === 'file').length <= 1;
                          event.dataTransfer.dropEffect = valid ? 'copy' : 'none';
                          setAudioDropTarget(valid ? targetKey(target) : null);
                        }}
                        onDragLeave={(event) => {
                          if (!containsNode(event.currentTarget, event.relatedTarget))
                            setAudioDropTarget(null);
                        }}
                        onDrop={(event) => {
                          const { types } = event.dataTransfer;
                          if (
                            !types.includes('Files') &&
                            !types.includes(BLUE_FILE_MANAGER_DRAG_MIME)
                          )
                            return;
                          event.preventDefault();
                          event.stopPropagation();
                          setAudioDropTarget(null);
                          const source = readClipAudioDropIntent(event.dataTransfer);
                          // The bin owns this drop, so it never reaches the window's cleanup listener.
                          clearActiveFileManagerDragPayload();
                          const context = captureClipsContext();
                          if (source && context) void importAudio(context, s.id, c, cell, source);
                          else {
                            ++importAttempt.current;
                            setImportError('Choose one audio file for this bin.');
                          }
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
      </div>
      {dialog?.kind === 'place' && (
        <ScenePlacementDialog
          key={targetKey(dialog.target)}
          sceneId={dialog.target.sceneId}
          clipId={dialog.clipId}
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
        ) : dialog.kind === 'duplicate' && dialogColumn && dialog.clipId ? (
          <ClipDestinationDialog
            source={{
              kind: 'duplicate',
              sceneId: dialogScene.id,
              clipId: dialog.clipId,
              track: clipTrackRef(dialogColumn, dialog.context),
            }}
            onClose={dismiss}
          />
        ) : null)}
    </section>
  );
}
