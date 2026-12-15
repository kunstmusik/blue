import { LiveMachinePlacementError } from '../../../../../shared/project-editor/machine-live-eligibility';
import React, { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import * as ContextMenu from '@radix-ui/react-context-menu';
import { ChevronRight } from 'lucide-react';
import {
  Element,
  Machine,
  TimeContext,
  TimePosition,
  createSoundObject,
  loadSoundObjectFromXML,
  isLiveSoundObjectEligible,
} from '@blue/data';
import {
  getBlueLiveGridStructureVersion,
  getProjectDocumentRevision,
  useProjectStore,
} from '../../../../stores/project-store';
import { useBlueLiveStore } from '../../../../stores/blue-live-store';
import { useLibraryStore } from '../../../../stores/library-store';
import { useScoreSelectionStore } from '../../../../stores/score-selection-store';
import { useWorkbenchStore } from '../../../../stores/workbench-store';
import {
  BLUE_LIVE_SOUND_OBJECT_TYPES,
  createBlueLiveEditorTargetSnapshot,
  isBlueLiveSoundObjectType,
  type BlueLiveSoundObjectType,
  type LiveObjectCellSnapshot,
} from '../../../../../shared/project-editor';
import type { LegacyBlueLiveTriggerResult } from '../../../../../shared/project-editor';
import type { ScoreObjectClipboardEntry } from '../../../../stores/score-selection-store';
import { getLibraryTransferSourceType } from '../../../../../shared/unified-library';
import {
  navigatePopoutMenu,
  PopoutContextMenuPortal,
  portalEventIsolationProps,
} from '../../../../hooks/host-portals';
import { cn } from '../../../../lib/cn';
import { readScoreEntryXml } from '../score/layer-groups/score-clipboard-utils';
import { isNodeLike } from '../../../../utils/cross-realm-dom';
import { isContextMenuKey, openKeyboardContextMenu } from '../../../../utils/keyboard-context-menu';
import { useHostDocument } from '../../../../hooks/use-host-document';
import { useSharedPlaybackStatus } from '../../../../hooks/use-shared-playback';
import CommitNumberInput from '../../../CommitNumberInput';
import ClipDestinationDialog, { type ClipDestinationSource } from '../clips/ClipDestinationDialog';
import { ClipsMenuItem } from '../clips/ClipsMenuItem';

export default function LiveSpaceTab(): React.ReactElement {
  const loaded = useProjectStore((state) => state.loaded);
  const blueLive = useProjectStore((state) => state.blueLive);
  const applyBlueLivePatch = useProjectStore((state) => state.applyBlueLivePatch);
  const flushPendingPatches = useProjectStore((state) => state.flushPendingPatches);
  const projectSessionId = useProjectStore((state) => state.sessionId);

  const blueLiveRunning = useBlueLiveStore((s) => s.running);
  const repeatArmed = useBlueLiveStore((s) => s.repeatArmed);
  const [repeatPending, setRepeatPending] = useState(false);
  const blueLiveMessage = useBlueLiveStore((s) => s.message);
  const audio = useSharedPlaybackStatus();
  const triggerFeedback = useBlueLiveStore((s) => s.trigger);
  const setTriggerBusy = useBlueLiveStore((s) => s.setTriggerBusy);
  const setTriggerResult = useBlueLiveStore((s) => s.setTriggerResult);
  const clearTrigger = useBlueLiveStore((s) => s.clearTrigger);

  const [selectedCol, setSelectedCol] = useState(-1);
  const [clipDestination, setClipDestination] = useState<ClipDestinationSource | null>(null);
  const [selectedRow, setSelectedRow] = useState(-1);
  const [selectedSetIndex, setSelectedSetIndex] = useState(-1);
  const [hoveredSetIndex, setHoveredSetIndex] = useState(-1);
  const rootRef = useRef<HTMLDivElement>(null);
  const copySourceFocus = useRef<HTMLDivElement>(null);
  const getCopyFocusFallback = useCallback(
    () =>
      rootRef.current?.querySelector<HTMLElement>('[data-blue-live-cell][tabindex="0"]') ??
      rootRef.current,
    [],
  );
  const scoreObjectClipboard = useScoreSelectionStore((state) => state.clipboard);
  const copyScoreObjects = useScoreSelectionStore((state) => state.copySelected);
  const libraryClipboard = useLibraryStore((state) => state.clipboard);
  const captureBlueLiveSoundObject = useLibraryStore((state) => state.captureBlueLiveSoundObject);
  const transferLibraryItem = useLibraryStore((state) => state.transferToProject);
  const selectScoreObject = useScoreSelectionStore((state) => state.select);
  const clearScoreObjectSelection = useScoreSelectionStore((state) => state.clearSelection);
  const openPanel = useWorkbenchStore((state) => state.openPanel);

  const handleToggleEnabled = useCallback(
    (ci: number, ri: number, cell: LiveObjectCellSnapshot | null) => {
      if (cell) {
        applyBlueLivePatch({ type: 'setCellEnabled', column: ci, row: ri, enabled: !cell.enabled });
      }
    },
    [applyBlueLivePatch],
  );

  const handleApplySet = useCallback(
    (index: number) => {
      applyBlueLivePatch({ type: 'applySet', index });
    },
    [applyBlueLivePatch],
  );

  const setTargetCell = useCallback((column: number, row: number) => {
    setSelectedCol(column);
    setSelectedRow(row);
    rootRef.current?.focus();
  }, []);

  const selectCellForEditing = useCallback(
    (column: number, row: number, cell: LiveObjectCellSnapshot | null) => {
      setTargetCell(column, row);
      if (!cell?.hasSoundObject) {
        clearScoreObjectSelection();
        return;
      }
      selectScoreObject(
        cell.uniqueId,
        false,
        createBlueLiveEditorTargetSnapshot(cell, column, row),
      );
      openPanel('ScoreObjectEditorTopComponent');
    },
    [clearScoreObjectSelection, openPanel, selectScoreObject, setTargetCell],
  );

  const clearLiveEditorSelection = useCallback(
    (cell: LiveObjectCellSnapshot | null) => {
      if (!cell) return;
      const target = useScoreSelectionStore.getState().selectedObjectTarget;
      if (target?.ownerKind === 'blueLive' && target.blueLive?.liveObjectId === cell.uniqueId) {
        clearScoreObjectSelection();
      }
    },
    [clearScoreObjectSelection],
  );

  const addSoundObject = useCallback(
    (
      column: number,
      row: number,
      objectType: BlueLiveSoundObjectType,
      currentCell: LiveObjectCellSnapshot | null,
    ) => {
      const cell = createLiveObjectCellSnapshot({ objectType });
      if (cell) {
        clearLiveEditorSelection(currentCell);
        applyBlueLivePatch({ type: 'setCell', column, row, cell });
      }
    },
    [applyBlueLivePatch, clearLiveEditorSelection],
  );

  const copyCell = useCallback(
    async (cell: LiveObjectCellSnapshot | null): Promise<boolean> => {
      if (!cell || !cell.hasSoundObject) return false;
      const copySessionId = useProjectStore.getState().sessionId;
      const generation = useScoreSelectionStore.getState().beginClipboardAction();
      let serializedXml = cell.serializedXml;
      if (serializedXml === undefined && window.blueAPI?.readScoreObjectXml) {
        serializedXml =
          (await window.blueAPI.readScoreObjectXml({
            selectionId: cell.uniqueId,
            selectedObjectType: cell.soundObjectType,
            editorObjectType: cell.soundObjectType,
            ownerKind: 'blueLive',
            displayContext: 'blueLive',
            blueLive: {
              liveObjectId: cell.uniqueId,
              column: -1,
              row: -1,
            },
            supportsTimeBehavior: true,
            supportsRepeatPoint: true,
            supportsNoteProcessorChain: true,
          })) ?? undefined;
        if (useProjectStore.getState().sessionId !== copySessionId) return false;
      }
      const entry = createScoreClipboardEntry(
        serializedXml !== undefined ? { ...cell, serializedXml } : cell,
      );
      if (!entry) return false;
      const captured = await captureBlueLiveSoundObject({
        projectSessionId,
        projectRevision: getProjectDocumentRevision(),
        liveObjectId: cell.uniqueId,
      });
      if (!captured || useProjectStore.getState().sessionId !== copySessionId) return false;
      copyScoreObjects([entry], generation);
      return true;
    },
    [captureBlueLiveSoundObject, copyScoreObjects, projectSessionId],
  );

  const cutCell = useCallback(
    async (column: number, row: number, cell: LiveObjectCellSnapshot | null) => {
      const cutSessionId = useProjectStore.getState().sessionId;
      const cutGridVersion = getBlueLiveGridStructureVersion();
      const initialBins = useProjectStore.getState().blueLive?.bins;
      const expectedColumns = initialBins?.columns;
      const expectedRows = initialBins?.rows;
      const expectedLiveObjectId = cell?.uniqueId ?? null;
      if (await copyCell(cell)) {
        if (
          useProjectStore.getState().sessionId !== cutSessionId ||
          getBlueLiveGridStructureVersion() !== cutGridVersion
        ) {
          return;
        }
        const latestBins = useProjectStore.getState().blueLive?.bins;
        if (latestBins?.columns !== expectedColumns || latestBins?.rows !== expectedRows) {
          return;
        }
        const latestCell = latestBins?.cells[column]?.[row] ?? null;
        if ((latestCell?.uniqueId ?? null) !== expectedLiveObjectId) return;
        clearLiveEditorSelection(cell);
        applyBlueLivePatch({
          type: 'setCell',
          column,
          row,
          cell: null,
          expectedLiveObjectId,
          expectedColumns,
          expectedRows,
        });
      }
    },
    [applyBlueLivePatch, clearLiveEditorSelection, copyCell],
  );

  const pasteCell = useCallback(
    (column: number, row: number, currentCell: LiveObjectCellSnapshot | null) => {
      const entry = getPasteableBlueLiveEntry(scoreObjectClipboard);
      if (entry) {
        const pasteSessionId = useProjectStore.getState().sessionId;
        const pasteGridVersion = getBlueLiveGridStructureVersion();
        const initialBins = useProjectStore.getState().blueLive?.bins;
        const expectedColumns = initialBins?.columns;
        const expectedRows = initialBins?.rows;
        const expectedLiveObjectId = currentCell?.uniqueId ?? null;
        const applySerializedXml = (serializedXml: string | undefined) => {
          if (
            !serializedXml ||
            useProjectStore.getState().sessionId !== pasteSessionId ||
            getBlueLiveGridStructureVersion() !== pasteGridVersion
          ) {
            return;
          }
          const latestBins = useProjectStore.getState().blueLive?.bins;
          if (latestBins?.columns !== expectedColumns || latestBins?.rows !== expectedRows) {
            return;
          }
          const latestCell = latestBins?.cells[column]?.[row] ?? null;
          if ((latestCell?.uniqueId ?? null) !== expectedLiveObjectId) return;
          try {
            const cell = createLiveObjectCellSnapshot({
              objectType: entry.objectType,
              serializedXml,
              clipboardEntry: entry,
            });
            if (cell) {
              void applyBlueLivePatch({
                type: 'setCell',
                column,
                row,
                cell,
                expectedLiveObjectId,
                expectedColumns,
                expectedRows,
              });
            }
          } catch (error) {
            setTriggerResult({
              status: 'error',
              message: error instanceof Error ? error.message : String(error),
            });
          }
        };
        if (entry.serializedXml) {
          applySerializedXml(entry.serializedXml);
        } else {
          void readScoreEntryXml(entry).then(applySerializedXml);
        }
        return;
      }
      if (
        !libraryClipboard ||
        getLibraryTransferSourceType(libraryClipboard.source) !== 'soundObject'
      )
        return;
      void transferLibraryItem(
        { kind: 'clipboard', source: libraryClipboard.source },
        {
          kind: 'blueLive',
          projectSessionId,
          projectRevision: getProjectDocumentRevision(),
          liveCell: {
            column,
            row,
            expectedLiveObjectId: currentCell?.uniqueId ?? null,
          },
        },
      );
    },
    [
      applyBlueLivePatch,
      setTriggerResult,
      libraryClipboard,
      projectSessionId,
      scoreObjectClipboard,
      transferLibraryItem,
    ],
  );

  const canPasteCell =
    getPasteableBlueLiveEntry(scoreObjectClipboard) !== null ||
    Boolean(
      libraryClipboard && getLibraryTransferSourceType(libraryClipboard.source) === 'soundObject',
    );

  const hoveredSetIds = useMemo(() => {
    if (hoveredSetIndex < 0 || !blueLive) return new Set<string>();
    const set = blueLive.sets[hoveredSetIndex];
    return set ? new Set(set.liveObjectIds) : new Set<string>();
  }, [hoveredSetIndex, blueLive]);

  const isTriggerBusy = triggerFeedback.status === 'busy';
  const triggerAvailable = loaded && blueLiveRunning;
  const canTrigger = triggerAvailable && !isTriggerBusy;
  const unavailableReason = triggerAvailable
    ? ''
    : audio?.inputReason ||
      (audio?.readiness === 'preparing'
        ? 'Wait for Project Audio to finish preparing.'
        : blueLiveMessage || 'Turn on Project Audio to trigger Live cells.');
  const triggerMessage =
    triggerFeedback.status === 'error' || triggerFeedback.status === 'empty'
      ? triggerFeedback.message
      : unavailableReason ||
        (audio?.liveOnly ? 'Live-only audio. Turn off Project Audio to play Score or Clips.' : '');

  const [flashingCellPhases, setFlashingCellPhases] = useState<ReadonlyMap<string, 0 | 1>>(
    () => new Map(),
  );
  const flashCellPhasesRef = useRef<Map<string, 0 | 1>>(new Map());
  const flashTimeoutsRef = useRef<Map<string, ReturnType<typeof setTimeout>>>(new Map());
  const [flashingTriggerButton, setFlashingTriggerButton] = useState<{
    mode: 'selected' | 'enabled';
    phase: 0 | 1;
  } | null>(null);
  const triggerFlashPhaseRef = useRef<0 | 1>(0);
  const triggerFlashTimeoutRef = useRef<ReturnType<typeof setTimeout> | null>(null);

  const flashCells = useCallback((cellIds: string[]) => {
    const uniqueCellIds = [...new Set(cellIds)];
    if (uniqueCellIds.length === 0) return;

    for (const id of uniqueCellIds) {
      const phase = flashCellPhasesRef.current.get(id) === 0 ? 1 : 0;
      flashCellPhasesRef.current.set(id, phase);
      setFlashingCellPhases((prev) => {
        const next = new Map(prev);
        next.set(id, phase);
        return next;
      });

      const existing = flashTimeoutsRef.current.get(id);
      if (existing) clearTimeout(existing);

      const timer = setTimeout(() => {
        if (flashCellPhasesRef.current.get(id) !== phase) return;
        flashTimeoutsRef.current.delete(id);
        flashCellPhasesRef.current.delete(id);
        setFlashingCellPhases((prev) => {
          if (prev.get(id) !== phase) return prev;
          const next = new Map(prev);
          next.delete(id);
          return next;
        });
      }, 250);
      flashTimeoutsRef.current.set(id, timer);
    }
  }, []);

  const flashTriggerButton = useCallback((mode: 'selected' | 'enabled') => {
    const phase = triggerFlashPhaseRef.current === 0 ? 1 : 0;
    triggerFlashPhaseRef.current = phase;
    if (triggerFlashTimeoutRef.current) clearTimeout(triggerFlashTimeoutRef.current);
    setFlashingTriggerButton({ mode, phase });
    triggerFlashTimeoutRef.current = setTimeout(() => {
      triggerFlashTimeoutRef.current = null;
      setFlashingTriggerButton((current) =>
        current?.mode === mode && current.phase === phase ? null : current,
      );
    }, 250);
  }, []);

  useEffect(() => {
    const timeouts = flashTimeoutsRef.current;
    return () => {
      for (const timer of timeouts.values()) {
        clearTimeout(timer);
      }
      timeouts.clear();
      flashCellPhasesRef.current.clear();
      if (triggerFlashTimeoutRef.current) clearTimeout(triggerFlashTimeoutRef.current);
      triggerFlashTimeoutRef.current = null;
    };
  }, []);

  const runTrigger = useCallback(
    async (mode: 'selected' | 'enabled') => {
      const live = useBlueLiveStore.getState();
      if (!loaded || live.trigger.status === 'busy') return;
      if (!live.running) {
        setTriggerResult({ status: 'error', message: unavailableReason });
        return;
      }
      const targetCellIds: string[] = [];
      if (mode === 'selected') {
        const cell =
          selectedCol >= 0 && selectedRow >= 0
            ? (blueLive?.bins.cells[selectedCol]?.[selectedRow] ?? null)
            : null;
        if (!cell || !cell.hasSoundObject) {
          setTriggerResult({
            status: 'error',
            message: 'Select a populated Live cell to trigger.',
          });
          return;
        }
        targetCellIds.push(cell.uniqueId);
      } else {
        for (const col of blueLive?.bins.cells ?? []) {
          for (const cell of col ?? []) {
            if (cell?.enabled && cell.hasSoundObject) {
              targetCellIds.push(cell.uniqueId);
            }
          }
        }
      }

      const token = setTriggerBusy();
      const isCurrent = () => {
        const current = useBlueLiveStore.getState();
        return (
          useProjectStore.getState().sessionId === projectSessionId &&
          current.running &&
          current.sessionId === live.sessionId &&
          current.inputEpoch === live.inputEpoch &&
          current.trigger.token === token
        );
      };
      // Flush the canonical edits before capturing the document revision.
      try {
        await flushPendingPatches();
      } catch {
        if (isCurrent()) {
          setTriggerResult({
            status: 'error',
            message: 'Could not apply pending edits before trigger',
          });
        }
        return;
      }
      if (!isCurrent()) return;

      try {
        const request =
          mode === 'selected'
            ? {
                mode: 'selected' as const,
                liveObjectId: targetCellIds[0] ?? '',
              }
            : { mode: 'enabled' as const };
        const trigger = window.blueAPI.triggerBlueLiveObjects;
        const result: LegacyBlueLiveTriggerResult =
          live.sessionId > 0
            ? await trigger(request, {
                sessionId: live.sessionId,
                documentRevision: getProjectDocumentRevision(),
                inputEpoch: live.inputEpoch,
              })
            : await trigger(request);
        if (!isCurrent()) return;
        mapTriggerResultToFeedback(result, setTriggerResult);
        if (result.status === 'submitted' && rootRef.current) {
          flashCells(targetCellIds);
          flashTriggerButton(mode);
        }
      } catch (err) {
        if (isCurrent()) {
          setTriggerResult({
            status: 'error',
            message: err instanceof Error ? err.message : String(err),
          });
        }
      }
    },
    [
      loaded,
      projectSessionId,
      unavailableReason,
      selectedCol,
      selectedRow,
      blueLive,
      flushPendingPatches,
      setTriggerBusy,
      setTriggerResult,
      flashCells,
      flashTriggerButton,
    ],
  );

  // Platform-appropriate Command/Ctrl+T (selected) and Command/Ctrl+Shift+T (enabled).
  const shortcutHostDocument = useHostDocument();
  useEffect(() => {
    const handler = (e: KeyboardEvent) => {
      const root = rootRef.current;
      const activeElement = shortcutHostDocument?.activeElement ?? null;
      if (!root || !activeElement || !root.contains(activeElement)) return;
      if (
        e.isComposing ||
        e.repeat ||
        isEditableShortcutTarget(e.target) ||
        isEditableShortcutTarget(activeElement)
      )
        return;
      const mod = e.metaKey || e.ctrlKey;
      if (!mod || e.altKey) return;
      if (e.key !== 't' && e.key !== 'T') return;
      e.preventDefault();
      if (e.shiftKey) {
        void runTrigger('enabled');
      } else {
        void runTrigger('selected');
      }
    };
    const hostWindow = shortcutHostDocument?.defaultView ?? null;
    if (!hostWindow) return undefined;
    hostWindow.addEventListener('keydown', handler);
    return () => hostWindow.removeEventListener('keydown', handler);
  }, [runTrigger, shortcutHostDocument]);

  // Auto-clear transient empty/error feedback after a short delay.
  useEffect(() => {
    if (triggerFeedback.status !== 'error' && triggerFeedback.status !== 'empty') return;
    const token = triggerFeedback.token;
    const timer = setTimeout(
      () => {
        // Only clear if no newer feedback arrived.
        const current = useBlueLiveStore.getState().trigger;
        if (current.token === token) clearTrigger();
      },
      triggerFeedback.status === 'empty' ? 2500 : 4000,
    );
    return () => clearTimeout(timer);
  }, [triggerFeedback.status, triggerFeedback.token, clearTrigger]);

  if (!loaded || !blueLive) {
    return (
      <div style={{ color: 'var(--color-app-text-muted)', padding: '12px' }}>
        No project loaded.
      </div>
    );
  }

  const { bins, sets, tempo, repeat, repeatEnabled } = blueLive;
  const repeatPressed = blueLiveRunning ? repeatArmed : repeatEnabled;
  const toggleRepeat = async () => {
    if (repeatPending) return;
    setRepeatPending(true);
    const live = useBlueLiveStore.getState();
    const armed = !repeatPressed;
    const isCurrent = () =>
      useProjectStore.getState().sessionId === projectSessionId &&
      useBlueLiveStore.getState().sessionId === live.sessionId &&
      useBlueLiveStore.getState().inputEpoch === live.inputEpoch;
    try {
      if (!live.running) {
        await applyBlueLivePatch(
          { type: 'updateTempoRepeat', patch: { repeatEnabled: armed } },
          { label: armed ? 'Enable Live Repeat' : 'Disable Live Repeat' },
        );
        return;
      }
      // While powered, main validates the session and reserves audio before
      // committing the saved setting through ProjectHistory.
      await flushPendingPatches();
      if (!isCurrent()) return;
      const result = await window.blueAPI.setBlueLiveRepeat(armed, {
        sessionId: live.sessionId,
        documentRevision: getProjectDocumentRevision(),
        inputEpoch: live.inputEpoch,
      });
      if (!result.ok && isCurrent())
        setTriggerResult({
          status: 'error',
          message: result.message ?? 'Could not change Repeat.',
        });
    } catch (error) {
      if (isCurrent()) setTriggerResult({ status: 'error', message: String(error) });
    } finally {
      setRepeatPending(false);
    }
  };

  return (
    <div
      ref={rootRef}
      tabIndex={-1}
      data-blue-live-space-root
      style={{ display: 'flex', flexDirection: 'column', height: '100%' }}
    >
      {/* Toolbar */}
      <div
        style={{
          display: 'flex',
          alignItems: 'center',
          gap: '12px',
          padding: '6px 8px',
          borderBottom: '1px solid var(--color-app-border)',
          background: 'var(--color-app-surface)',
          flexShrink: 0,
          flexWrap: 'wrap',
        }}
      >
        <label style={toolbarLabelStyle}>
          Tempo
          <CommitNumberInput
            aria-label="Tempo"
            min={1}
            max={300}
            step={1}
            value={tempo}
            onChange={(val) =>
              applyBlueLivePatch({
                type: 'updateTempoRepeat',
                patch: { tempo: val },
              })
            }
            resolveValue={(text) => {
              const parsed = parseInt(text, 10);
              return Number.isFinite(parsed) ? parsed : tempo;
            }}
            style={spinnerStyle}
          />
        </label>
        <label style={toolbarLabelStyle}>
          Repeat every
          <CommitNumberInput
            aria-label="Repeat every (quarter-note beats)"
            min={1}
            max={256}
            step={1}
            value={repeat}
            onChange={(val) =>
              applyBlueLivePatch({
                type: 'updateTempoRepeat',
                patch: { repeat: val },
              })
            }
            resolveValue={(text) => {
              const parsed = parseInt(text, 10);
              return Number.isFinite(parsed) ? parsed : repeat;
            }}
            style={spinnerStyle}
          />
          beats
        </label>
        <button
          type="button"
          aria-label="Repeat"
          aria-pressed={repeatPressed}
          disabled={repeatPending}
          onClick={() => void toggleRepeat()}
          style={{
            ...toolbarBtnStyle,
            background: repeatPressed
              ? 'var(--color-app-accent)'
              : 'var(--color-app-surface-strong)',
            color: repeatPressed ? 'var(--color-app-text-strong)' : 'var(--color-app-text-muted)',
          }}
          title={
            blueLiveRunning
              ? `Trigger enabled cells every ${repeat} quarter-note beats`
              : 'Save the Repeat setting. Power on Project Audio to arm Repeat.'
          }
        >
          Repeat
        </button>
        <button
          type="button"
          onClick={() => void runTrigger('selected')}
          disabled={
            !canTrigger ||
            !(
              selectedCol >= 0 &&
              selectedRow >= 0 &&
              bins.cells[selectedCol]?.[selectedRow]?.hasSoundObject
            )
          }
          style={{
            ...toolbarBtnStyle,
            opacity:
              triggerAvailable &&
              selectedCol >= 0 &&
              selectedRow >= 0 &&
              bins.cells[selectedCol]?.[selectedRow]?.hasSoundObject
                ? 1
                : 0.5,
            cursor: canTrigger ? 'pointer' : 'not-allowed',
          }}
          title={unavailableReason || 'Trigger selected cell (⌘/Ctrl+T)'}
        >
          <span
            className={
              flashingTriggerButton?.mode === 'selected'
                ? `blue-live-trigger-label--flashing blue-live-trigger-label--flashing-${flashingTriggerButton.phase}`
                : undefined
            }
          >
            Trigger Selected
          </span>
        </button>
        <button
          type="button"
          onClick={() => void runTrigger('enabled')}
          disabled={!canTrigger}
          style={{
            ...toolbarBtnStyle,
            opacity: triggerAvailable ? 1 : 0.5,
            cursor: canTrigger ? 'pointer' : 'not-allowed',
          }}
          title={unavailableReason || 'Trigger all enabled cells (⌘/Ctrl+Shift+T)'}
        >
          <span
            className={
              flashingTriggerButton?.mode === 'enabled'
                ? `blue-live-trigger-label--flashing blue-live-trigger-label--flashing-${flashingTriggerButton.phase}`
                : undefined
            }
          >
            Trigger
          </span>
        </button>
        <span role="status" aria-live="polite">
          {triggerFeedback.status === 'submitted' && (
            <span className="sr-only">{triggerFeedback.message}</span>
          )}
          {triggerMessage && (
            <span
              className="inline-flex items-center gap-1.5"
              style={{
                fontSize: 'var(--text-role-callout)',
                lineHeight: 'var(--text-role-callout--line-height)',
                color:
                  triggerFeedback.status === 'error'
                    ? 'var(--color-app-danger)'
                    : 'var(--color-app-text-muted)',
              }}
            >
              <span aria-hidden="true">{triggerFeedback.status === 'error' ? '⚠' : '○'}</span>
              <span>{triggerMessage}</span>
            </span>
          )}
        </span>
      </div>

      {/* Split: Saved Sets | Grid */}
      <div style={{ display: 'flex', flex: 1, minHeight: 0 }}>
        {/* Saved Sets sidebar */}
        <div
          style={{
            width: '140px',
            flexShrink: 0,
            display: 'flex',
            flexDirection: 'column',
            borderRight: '1px solid var(--color-app-border)',
            background: 'var(--color-app-surface)',
          }}
        >
          <div
            style={{
              padding: '4px 8px',
              fontSize: 'var(--text-role-headline)',
              lineHeight: 'var(--text-role-headline--line-height)',
              color: 'var(--color-app-text-muted)',
              borderBottom: '1px solid var(--color-app-border)',
              fontWeight: 700,
            }}
            data-blue-live-saved-sets-heading
          >
            Saved Sets
          </div>
          <div style={{ flex: 1, overflow: 'auto', background: 'var(--color-app-canvas)' }}>
            {sets.length === 0 && (
              <div
                style={{
                  padding: '8px',
                  fontSize: 'var(--text-role-callout)',
                  lineHeight: 'var(--text-role-callout--line-height)',
                  color: 'var(--color-app-text-subtle)',
                }}
              >
                No saved sets
              </div>
            )}
            {sets.map((set, i) => (
              <div
                key={i}
                onClick={() => {
                  setSelectedSetIndex(i);
                  handleApplySet(i);
                }}
                onMouseEnter={() => setHoveredSetIndex(i)}
                onMouseLeave={() => setHoveredSetIndex(-1)}
                style={{
                  padding: '4px 8px',
                  fontSize: 'var(--text-role-body)',
                  lineHeight: 'var(--text-role-body--line-height)',
                  cursor: 'pointer',
                  background: selectedSetIndex === i ? 'var(--color-app-accent-muted)' : undefined,
                  color:
                    selectedSetIndex === i
                      ? 'var(--color-app-text-strong)'
                      : 'var(--color-app-text-muted)',
                  borderLeft:
                    selectedSetIndex === i
                      ? '2px solid var(--color-app-accent)'
                      : '2px solid transparent',
                }}
                title={set.name}
              >
                {set.name}
              </div>
            ))}
          </div>
          <div
            style={{
              display: 'flex',
              gap: '2px',
              padding: '4px',
              borderTop: '1px solid var(--color-app-border)',
            }}
          >
            <button
              type="button"
              onClick={() => {
                if (selectedSetIndex > 0)
                  applyBlueLivePatch({
                    type: 'moveSet',
                    from: selectedSetIndex,
                    to: selectedSetIndex - 1,
                  });
              }}
              style={setBtnStyle}
              title="Move up"
            >
              ↑
            </button>
            <button
              type="button"
              onClick={() => {
                if (selectedSetIndex >= 0 && selectedSetIndex < sets.length - 1)
                  applyBlueLivePatch({
                    type: 'moveSet',
                    from: selectedSetIndex,
                    to: selectedSetIndex + 1,
                  });
              }}
              style={setBtnStyle}
              title="Move down"
            >
              ↓
            </button>
            <button
              type="button"
              onClick={() => applyBlueLivePatch({ type: 'captureEnabledSet' })}
              style={setBtnStyle}
              title="Capture current enabled state"
            >
              +
            </button>
            <button
              type="button"
              onClick={() => {
                if (selectedSetIndex >= 0)
                  applyBlueLivePatch({ type: 'removeSet', index: selectedSetIndex });
              }}
              style={setBtnStyle}
              title="Remove selected set"
            >
              −
            </button>
          </div>
        </div>

        {/* Live Object Grid */}
        <div style={{ flex: 1, display: 'flex', flexDirection: 'column', overflow: 'hidden' }}>
          {/* Column headers */}
          <div
            style={{
              display: 'grid',
              gridTemplateColumns: `32px repeat(${bins.columns}, 1fr)`,
              gap: '1px',
              padding: '0 4px',
              borderBottom: '1px solid var(--color-app-border)',
              background: 'var(--color-app-surface)',
              flexShrink: 0,
            }}
          >
            <div style={{ width: '32px' }} />
            {Array.from({ length: bins.columns }, (_, ci) => (
              <div
                key={ci}
                data-blue-live-column-header
                style={{
                  textAlign: 'center',
                  fontSize: 'var(--text-role-headline)',
                  lineHeight: 'var(--text-role-headline--line-height)',
                  color: 'var(--color-app-text-subtle)',
                  padding: '2px 0',
                  fontWeight: 700,
                }}
              >
                {ci + 1}
              </div>
            ))}
          </div>

          {/* Grid rows */}
          <div
            style={{
              flex: 1,
              overflow: 'auto',
              padding: '0 4px',
              background: 'var(--color-app-canvas)',
            }}
          >
            <div
              style={{
                display: 'grid',
                gridTemplateColumns: `32px repeat(${bins.columns}, 1fr)`,
                gridTemplateRows: `repeat(${bins.rows}, 24px)`,
                gap: '1px',
              }}
            >
              {Array.from({ length: bins.rows }, (_, ri) => (
                <React.Fragment key={ri}>
                  {/* Row label */}
                  <div
                    data-blue-live-row-label
                    style={{
                      fontSize: 'var(--text-role-subheadline)',
                      lineHeight: 'var(--text-role-subheadline--line-height)',
                      color: 'var(--color-app-text-subtle)',
                      display: 'flex',
                      alignItems: 'center',
                      justifyContent: 'center',
                    }}
                  >
                    {ri + 1}
                  </div>
                  {/* Cells */}
                  {Array.from({ length: bins.columns }, (_, ci) => {
                    const cell = bins.cells[ci]?.[ri] ?? null;
                    const isSelected = selectedCol === ci && selectedRow === ri;
                    const isHoveredSet = cell != null && hoveredSetIds.has(cell.uniqueId);
                    const flashingCellPhase = cell
                      ? flashingCellPhases.get(cell.uniqueId)
                      : undefined;

                    return (
                      <ContextMenu.Root key={ci}>
                        <ContextMenu.Trigger asChild>
                          <div
                            data-blue-live-cell
                            role="button"
                            tabIndex={cell?.hasSoundObject ? 0 : -1}
                            aria-label={cell?.displayName || `Live cell ${ci + 1}, ${ri + 1}`}
                            aria-current={isSelected || undefined}
                            aria-haspopup="menu"
                            data-column={ci}
                            data-row={ri}
                            data-flashing={flashingCellPhase === undefined ? undefined : 'true'}
                            className={cn(
                              'focus-visible:outline-2 focus-visible:outline-app-focus focus-visible:-outline-offset-2',
                              flashingCellPhase === undefined
                                ? undefined
                                : `blue-live-cell--flashing blue-live-cell--flashing-${flashingCellPhase}`,
                            )}
                            onClick={() => selectCellForEditing(ci, ri, cell)}
                            onContextMenu={(event) => {
                              copySourceFocus.current = event.currentTarget;
                              event.currentTarget.focus();
                            }}
                            onKeyDown={(event) => {
                              if (isContextMenuKey(event)) {
                                openKeyboardContextMenu(event);
                              } else if (event.key === 'Enter' || event.key === ' ') {
                                event.preventDefault();
                                selectCellForEditing(ci, ri, cell);
                                event.currentTarget.focus();
                              }
                            }}
                            onDoubleClick={() => handleToggleEnabled(ci, ri, cell)}
                            style={{
                              height: '24px',
                              display: 'flex',
                              alignItems: 'center',
                              justifyContent: 'center',
                              fontSize: 'var(--text-role-body)',
                              lineHeight: 'var(--text-role-body--line-height)',
                              cursor: 'pointer',
                              borderRadius: '2px',
                              border: isSelected
                                ? '1px solid var(--color-app-text-strong)'
                                : '1px solid var(--color-app-border)',
                              background: cell?.enabled
                                ? 'var(--color-app-warning)'
                                : isHoveredSet
                                  ? 'var(--color-app-outline-strong)'
                                  : 'var(--color-app-canvas)',
                              color: cell?.enabled
                                ? 'var(--color-app-warning-foreground)'
                                : 'var(--color-app-text-subtle)',
                              fontWeight: cell?.enabled ? 500 : 400,
                              overflow: 'hidden',
                              textOverflow: 'ellipsis',
                              whiteSpace: 'nowrap',
                              padding: '0 4px',
                              transition: 'background 0.1s',
                            }}
                            title={
                              cell
                                ? `${cell.displayName || 'empty'} — double-click to ${cell.enabled ? 'disable' : 'enable'}`
                                : `(${ci + 1}, ${ri + 1})`
                            }
                          >
                            {cell?.displayName || ''}
                          </div>
                        </ContextMenu.Trigger>
                        <PopoutContextMenuPortal>
                          <ContextMenu.Content
                            className="editor-context-menu"
                            data-blue-live-cell-menu
                            onKeyDownCapture={navigatePopoutMenu}
                            {...portalEventIsolationProps}
                          >
                            <ContextMenu.Sub>
                              <ContextMenu.SubTrigger className="editor-context-menu__item editor-context-menu__subtrigger">
                                <span>Add SoundObject</span>
                                <ChevronRight className="w-3.5 h-3.5 opacity-60" />
                              </ContextMenu.SubTrigger>
                              <PopoutContextMenuPortal>
                                <ContextMenu.SubContent
                                  className="editor-context-menu"
                                  onKeyDownCapture={navigatePopoutMenu}
                                  {...portalEventIsolationProps}
                                >
                                  {BLUE_LIVE_SOUND_OBJECT_TYPES.map((objectType) => (
                                    <ContextMenu.Item
                                      key={objectType}
                                      className="editor-context-menu__item"
                                      onSelect={() => addSoundObject(ci, ri, objectType, cell)}
                                    >
                                      Add New {objectType}
                                    </ContextMenu.Item>
                                  ))}
                                </ContextMenu.SubContent>
                              </PopoutContextMenuPortal>
                            </ContextMenu.Sub>
                            <ContextMenu.Item
                              className="editor-context-menu__item"
                              disabled={!cell}
                              onSelect={() => {
                                clearLiveEditorSelection(cell);
                                applyBlueLivePatch({
                                  type: 'setCell',
                                  column: ci,
                                  row: ri,
                                  cell: null,
                                });
                              }}
                            >
                              Remove
                            </ContextMenu.Item>
                            <ContextMenu.Separator className="editor-context-menu__separator" />
                            <ContextMenu.Item
                              className="editor-context-menu__item"
                              disabled={!cell}
                              onSelect={() => {
                                void cutCell(ci, ri, cell);
                              }}
                            >
                              Cut
                            </ContextMenu.Item>
                            <ContextMenu.Item
                              className="editor-context-menu__item"
                              disabled={!cell}
                              onSelect={() => {
                                void copyCell(cell);
                              }}
                            >
                              Copy
                            </ContextMenu.Item>
                            <ClipsMenuItem
                              as={ContextMenu.Item}
                              label="Copy to Clips…"
                              disabledReason={
                                cell?.hasSoundObject
                                  ? undefined
                                  : 'This Live cell has no SoundObject to copy.'
                              }
                              onSelect={() => {
                                if (cell?.hasSoundObject)
                                  setClipDestination({
                                    kind: 'blueLive',
                                    liveObjectId: cell.uniqueId,
                                  });
                              }}
                            />
                            <ContextMenu.Item
                              className="editor-context-menu__item"
                              disabled={!canPasteCell}
                              onSelect={() => pasteCell(ci, ri, cell)}
                            >
                              Paste
                            </ContextMenu.Item>
                            <ContextMenu.Separator className="editor-context-menu__separator" />
                            <ContextMenu.Item
                              className="editor-context-menu__item"
                              onSelect={() => applyBlueLivePatch({ type: 'insertRow', index: ri })}
                            >
                              Insert Row Before
                            </ContextMenu.Item>
                            <ContextMenu.Item
                              className="editor-context-menu__item"
                              onSelect={() =>
                                applyBlueLivePatch({ type: 'insertRow', index: ri + 1 })
                              }
                            >
                              Insert Row After
                            </ContextMenu.Item>
                            <ContextMenu.Item
                              className="editor-context-menu__item"
                              disabled={bins.rows <= 1}
                              onSelect={() => applyBlueLivePatch({ type: 'removeRow', index: ri })}
                            >
                              Remove Row
                            </ContextMenu.Item>
                            <ContextMenu.Separator className="editor-context-menu__separator" />
                            <ContextMenu.Item
                              className="editor-context-menu__item"
                              onSelect={() =>
                                applyBlueLivePatch({ type: 'insertColumn', index: ci })
                              }
                            >
                              Insert Column Before
                            </ContextMenu.Item>
                            <ContextMenu.Item
                              className="editor-context-menu__item"
                              onSelect={() =>
                                applyBlueLivePatch({ type: 'insertColumn', index: ci + 1 })
                              }
                            >
                              Insert Column After
                            </ContextMenu.Item>
                            <ContextMenu.Item
                              className="editor-context-menu__item"
                              disabled={bins.columns <= 1}
                              onSelect={() =>
                                applyBlueLivePatch({ type: 'removeColumn', index: ci })
                              }
                            >
                              Remove Column
                            </ContextMenu.Item>
                          </ContextMenu.Content>
                        </PopoutContextMenuPortal>
                      </ContextMenu.Root>
                    );
                  })}
                </React.Fragment>
              ))}
            </div>
          </div>
        </div>
      </div>
      {clipDestination && (
        <ClipDestinationDialog
          source={clipDestination}
          onClose={() => setClipDestination(null)}
          returnFocus={copySourceFocus.current}
          getFallbackFocus={getCopyFocusFallback}
        />
      )}
    </div>
  );
}

export function isEditableShortcutTarget(target: EventTarget | null): boolean {
  // Structural check: popout-realm nodes fail instanceof HTMLElement.
  const el = target as HTMLElement | null;
  if (!isNodeLike(el)) return false;
  return (
    el.isContentEditable ||
    el.tagName === 'INPUT' ||
    el.tagName === 'TEXTAREA' ||
    el.tagName === 'SELECT'
  );
}

const toolbarLabelStyle: React.CSSProperties = {
  display: 'flex',
  alignItems: 'center',
  gap: '4px',
  fontSize: 'var(--text-role-body)',
  lineHeight: 'var(--text-role-body--line-height)',
  color: 'var(--color-app-text-muted)',
};

const spinnerStyle: React.CSSProperties = {
  width: '52px',
  padding: '2px 4px',
  fontSize: 'var(--text-role-body)',
  lineHeight: 'var(--text-role-body--line-height)',
  background: 'var(--color-app-canvas)',
  color: 'var(--color-app-text)',
  border: '1px solid var(--color-app-border)',
  borderRadius: '3px',
  textAlign: 'center',
};

const toolbarBtnStyle: React.CSSProperties = {
  padding: '3px 10px',
  fontSize: 'var(--text-role-body)',
  lineHeight: 'var(--text-role-body--line-height)',
  background: 'var(--color-app-surface-strong)',
  color: 'var(--color-app-text-muted)',
  border: '1px solid var(--color-app-border)',
  borderRadius: '3px',
  cursor: 'pointer',
};

const setBtnStyle: React.CSSProperties = {
  flex: 1,
  padding: '2px 0',
  fontSize: 'var(--text-role-body)',
  lineHeight: 'var(--text-role-body--line-height)',
  background: 'var(--color-app-surface-strong)',
  color: 'var(--color-app-text-muted)',
  border: '1px solid var(--color-app-border)',
  borderRadius: '2px',
  cursor: 'pointer',
  textAlign: 'center',
};

/**
 * Map a typed trigger result to transient UI feedback. Runtime feedback never
 * alters cell color, enabled flags, saved sets, or `.blue` XML.
 */
function mapTriggerResultToFeedback(
  result: LegacyBlueLiveTriggerResult,
  setTriggerResult: (status: { status: 'submitted' | 'empty' | 'error'; message: string }) => void,
): void {
  if (result.status === 'submitted') {
    setTriggerResult({
      status: 'submitted',
      message:
        result.targetCount === 1
          ? 'Triggered one Live cell.'
          : `Triggered ${result.targetCount} Live cells.`,
    });
    return;
  }
  if (result.status === 'empty') {
    setTriggerResult({
      status: 'empty',
      message:
        result.targetCount > 0
          ? 'Selected cells generated no notes'
          : 'No enabled cells to trigger',
    });
    return;
  }
  // busy, rejected, failed, stale
  setTriggerResult({
    status: 'error',
    message: result.message ?? `Trigger ${result.status}`,
  });
}

function createLiveObjectId(): string {
  return typeof crypto !== 'undefined' && typeof crypto.randomUUID === 'function'
    ? crypto.randomUUID()
    : `live-${Date.now()}-${Math.random().toString(36).slice(2)}`;
}

function createLiveObjectCellSnapshot(args: {
  objectType: string;
  serializedXml?: string;
  clipboardEntry?: ScoreObjectClipboardEntry;
}): LiveObjectCellSnapshot | null {
  try {
    const soundObject = args.serializedXml
      ? loadSoundObjectFromXML(Element.parse(args.serializedXml))
      : createSoundObject(args.objectType);
    if (!args.serializedXml && soundObject instanceof Machine) soundObject.setOutputMode('SCORE');
    if (!soundObject || !isBlueLiveSoundObjectType(soundObject.constructor.name)) {
      throw new Error('Unable to load Live Space sound object');
    }
    if (!isLiveSoundObjectEligible(soundObject)) throw new LiveMachinePlacementError();
    soundObject.setStartTime(TimePosition.beats(0));
    const context = new TimeContext();
    return {
      uniqueId: createLiveObjectId(),
      enabled: false,
      keyTrigger: -1,
      midiTrigger: -1,
      displayName: soundObject.getName(),
      soundObjectType: soundObject.constructor.name,
      hasSoundObject: true,
      serializedXml: soundObject.saveAsXML().toXml(),
      startBeats: 0,
      durationBeats: soundObject.getSubjectiveDuration().toBeats(context),
      startTimeBase: String(soundObject.getStartTime().getTimeBase()),
      durationTimeBase: String(soundObject.getSubjectiveDuration().getTimeBase()),
      backgroundColor: soundObject.getBackgroundColor(),
    };
  } catch (error) {
    if (error instanceof LiveMachinePlacementError) throw error;
  }
  const { clipboardEntry, serializedXml } = args;
  // Resolve references against the canonical project when the clipboard XML needs a reference map.
  if (
    !clipboardEntry ||
    !serializedXml ||
    !['Instance', 'PolyObject', 'FrozenSoundObject'].includes(args.objectType)
  )
    return null;
  return {
    uniqueId: createLiveObjectId(),
    enabled: false,
    keyTrigger: -1,
    midiTrigger: -1,
    displayName: clipboardEntry.name,
    soundObjectType: clipboardEntry.objectType,
    hasSoundObject: true,
    serializedXml,
    startBeats: 0,
    durationBeats: clipboardEntry.durationBeats,
    startTimeBase: clipboardEntry.startTimeBase,
    durationTimeBase: clipboardEntry.durationTimeBase,
    backgroundColor: clipboardEntry.backgroundColor,
  };
}

function createScoreClipboardEntry(
  cell: LiveObjectCellSnapshot | null,
): ScoreObjectClipboardEntry | null {
  if (!cell?.serializedXml || !cell.hasSoundObject) {
    return null;
  }
  return {
    objectId: cell.uniqueId,
    objectType: cell.soundObjectType,
    name: cell.displayName,
    startBeats: cell.startBeats ?? 0,
    durationBeats: cell.durationBeats ?? 1,
    startTimeBase: cell.startTimeBase,
    durationTimeBase: cell.durationTimeBase,
    backgroundColor: cell.backgroundColor ?? -10040065,
    isContainer: false,
    layerIndex: 0,
    groupId: 'blue-live',
    serializedXml: cell.serializedXml,
  };
}

function getPasteableBlueLiveEntry(
  clipboard: ScoreObjectClipboardEntry[],
): ScoreObjectClipboardEntry | null {
  if (clipboard.length !== 1) return null;
  const entry = clipboard[0];
  if (!entry || !isBlueLiveSoundObjectType(entry.objectType)) return null;
  if (entry.serializedXml) return entry;
  return entry.editorTarget ? entry : null;
}
