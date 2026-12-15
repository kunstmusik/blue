import { isTerminalRuntimeScoreTransport } from '../../shared/runtime-score-playback';
import { clearWaveformCache } from '../components/workbench/panels/score/bar-renderers/waveform-cache';
import { clearAudioFileDurationCache } from '../components/workbench/panels/score/layer-groups/audio-file-duration-cache';
import { useEffect, useRef } from 'react';
import { toast } from 'sonner';
import { reconcileExternalSelectionHints } from '../stores/score-selection-store';
import {
  getProjectHistoryProjection,
  setProjectHistoryEntries,
  setProjectHistoryProjection,
} from './use-project-history';
import {
  publishFocusedHistoryAvailability,
  settleHistoryEditors,
} from '../lib/history-scope-router';
import {
  acceptProjectDocumentRevision,
  getProjectDocumentId,
  getProjectDocumentRevision,
  getProjectHistoryParticipantContextId,
  handleProjectHistoryBoundary,
  handleProjectHistoryRelease,
  ownsProjectDocumentOperationIds,
  publishCanonicalClipsSnapshot,
  useProjectStore,
} from '../stores/project-store';
import { usePlaybackStore } from '../stores/playback-store';
import { useUIStore } from '../stores/ui-store';
import { useSettingsStore } from '../stores/settings-store';
import { useWorkbenchStore } from '../stores/workbench-store';
import { useOutputStore } from '../stores/output-store';
import { useBlueLiveStore } from '../stores/blue-live-store';
import { useRenderToDiskStore } from '../stores/render-to-disk-store';
import { useLayoutSettingsStore } from '../stores/layout-settings-store';
import { meterStore } from '../stores/meter-store';
import {
  hasAuditionEligibleSelection,
  reconcileSelectionWithCanonicalScore,
  useScoreSelectionStore,
} from '../stores/score-selection-store';
import {
  applyLegacyLayoutMigration,
  createDefaultWindowLayoutSettings,
  type LegacyLayoutMigrationPayload,
  type WindowLayoutSettingsSnapshot,
} from '../../shared/window-layout-settings';
import type { EngineOutputPayload } from '../../shared/io-provider';
import { formatAudioLayoutDiagnostic } from '../../shared/audio-layout';
import type { ProgramSettingsSnapshot } from '../../shared/program-settings';
import type { ProjectLoadedPayload } from '../../shared/project-editor';
import type { ProjectRuntimeOutcomeEvent } from '../../shared/project-history';
import { formatProjectMessages, PROJECT_MESSAGES_TAB } from '../../shared/xml-diagnostics';

export function useIPCListeners(): void {
  // An IPC receipt can advance the patch queue before its snapshot arrives.
  // Only the listener knows which publication this workbench actually applied.
  const lastPublication = useRef<{
    documentId: string;
    sessionId: number;
    revision: number;
  } | null>(null);
  const setProjectInfo = useProjectStore((s) => s.setProjectInfo);
  const setActivePanel = useUIStore((s) => s.setActivePanel);
  const addRecentFile = useSettingsStore((s) => s.addRecentFile);
  const setStatus = usePlaybackStore((s) => s.setStatus);
  const setError = usePlaybackStore((s) => s.setError);
  const acceptPlaybackClock = usePlaybackStore((s) => s.acceptPlaybackClock);
  const acceptRuntimeScoreStatus = usePlaybackStore((s) => s.acceptRuntimeScoreStatus);
  const acceptSharedPlaybackStatus = usePlaybackStore((s) => s.acceptSharedPlaybackStatus);
  const resetPlayback = usePlaybackStore((s) => s.reset);
  const handleNativeMenuCommand = useWorkbenchStore((s) => s.handleNativeMenuCommand);
  const appendToTab = useOutputStore((s) => s.appendToTab);
  const appendChunksToTab = useOutputStore((s) => s.appendChunksToTab);
  const selectTab = useOutputStore((s) => s.selectTab);
  const getOrCreateTab = useOutputStore((s) => s.getOrCreateTab);
  const resetTab = useOutputStore((s) => s.resetTab);
  const setBlueLiveStatus = useBlueLiveStore((s) => s.setStatusFromSnapshot);
  const resetBlueLive = useBlueLiveStore((s) => s.reset);
  const hydrateFromProgramSettings = usePlaybackStore((s) => s.hydrateFromProgramSettings);
  const recentFiles = useSettingsStore((s) => s.recentFiles);

  useEffect(() => {
    const syncAvailability = () => {
      window.blueAPI?.syncAuditionScoreObjectAvailability?.(
        hasAuditionEligibleSelection(useScoreSelectionStore.getState()),
      );
    };
    if (!window.blueAPI?.syncAuditionScoreObjectAvailability) return undefined;

    syncAvailability();
    return useScoreSelectionStore.subscribe((next, previous) => {
      if (next.selectedObjectIds !== previous.selectedObjectIds) syncAvailability();
    });
  }, []);

  useEffect(() => {
    const syncHistoryAvailability = () => {
      publishFocusedHistoryAvailability(getProjectHistoryProjection());
    };
    syncHistoryAvailability();
    window.addEventListener('focus', syncHistoryAvailability);
    window.addEventListener('focusin', syncHistoryAvailability);
    return () => {
      window.removeEventListener('focus', syncHistoryAvailability);
      window.removeEventListener('focusin', syncHistoryAvailability);
    };
  }, []);

  useEffect(() => {
    if (!window.blueAPI?.getProgramSettings) return;
    window.blueAPI
      .getProgramSettings()
      .then((settings: ProgramSettingsSnapshot) => {
        hydrateFromProgramSettings(settings);
        useLayoutSettingsStore
          .getState()
          .setLayout(settings.appSpecific.windowLayout ?? createDefaultWindowLayoutSettings());

        // Drive one-time legacy renderer-only layout migration into the
        // canonical app-wide layout store. Skipped silently once both markers
        // are set or when the blueAPI does not expose the layout update method.
        const api = window.blueAPI as unknown as {
          updateWindowLayout?: (request: unknown) => Promise<WindowLayoutSettingsSnapshot>;
        };
        if (!api?.updateWindowLayout) return;

        const currentLayout =
          settings.appSpecific.windowLayout ?? createDefaultWindowLayoutSettings();
        if (
          currentLayout.legacyMigration.blueSettingsWindowBoundsMigrated &&
          currentLayout.legacyMigration.workbenchLocalStorageMigrated
        ) {
          return;
        }

        const payload: LegacyLayoutMigrationPayload = {};
        try {
          const blueSettingsRaw = localStorage.getItem('blue-settings');
          if (blueSettingsRaw) {
            const parsed = JSON.parse(blueSettingsRaw) as { windowBounds?: unknown };
            if (parsed && parsed.windowBounds) {
              payload.windowBounds =
                parsed.windowBounds as LegacyLayoutMigrationPayload['windowBounds'];
            }
          }
        } catch {
          // Ignore malformed localStorage; migration simply skips the field.
        }

        try {
          const workbenchLegacy = localStorage.getItem('blue-workbench-layout');
          if (typeof workbenchLegacy === 'string' && workbenchLegacy.length > 0) {
            payload.workbenchSerializedLayout = workbenchLegacy;
          }
        } catch {
          // Ignore unavailable localStorage; migration simply skips the field.
        }

        // Run the shared helper locally first so the renderer immediately
        // reflects the migrated state, then persist through the canonical IPC
        // so the marker is durable.
        const merged = applyLegacyLayoutMigration(currentLayout, payload);
        useLayoutSettingsStore.getState().setLayout(merged);

        // Persist the migration payload through main so copied values and markers
        // land in the app-wide settings file together.
        void api.updateWindowLayout!({
          type: 'legacy-migration',
          legacy: payload,
        })
          .then((next) => {
            useLayoutSettingsStore.getState().setLayout(next);
          })
          .catch(() => {
            // Migration is best-effort; the next launch retries automatically.
          });
      })
      .catch(() => {});
  }, [hydrateFromProgramSettings]);

  useEffect(() => {
    if (!window.blueAPI?.syncLegacyRendererSettings) return;
    const state = useSettingsStore.getState();
    window.blueAPI
      .syncLegacyRendererSettings({
        enginePath: state.enginePath,
        recentFiles: state.recentFiles,
        windowBounds: state.windowBounds,
        midiInputDevice: state.midiInputDevice,
        midiOutputDevice: state.midiOutputDevice,
        oscInputPort: state.oscInputPort,
        oscOutputHost: state.oscOutputHost,
        oscOutputPort: state.oscOutputPort,
      })
      .catch(() => {});
  }, []);

  useEffect(() => {
    if (!window.blueAPI) return;
    const unsubMeter = meterStore.init();
    const pendingRuntimeOutcomes = new Map<string, ProjectRuntimeOutcomeEvent[]>();
    const runtimeKey = (documentId: string, revision: number) => `${documentId}:${revision}`;
    const applyRuntimeOutcomeEvent = (event: ProjectRuntimeOutcomeEvent) => {
      if (event.clearPerformanceKind) {
        const key = runtimeKey(event.documentId, event.revision);
        const pending = pendingRuntimeOutcomes.get(key);
        if (pending) {
          const otherOutcomes = pending.flatMap((item) => {
            const outcomes = item.outcomes.filter(
              ({ performanceKind }) => performanceKind !== event.clearPerformanceKind,
            );
            return outcomes.length ? [{ ...item, outcomes }] : [];
          });
          if (otherOutcomes.length) pendingRuntimeOutcomes.set(key, otherOutcomes);
          else pendingRuntimeOutcomes.delete(key);
        }
      }
      const store = useProjectStore.getState();
      store.handleRuntimeOutcomes(event.outcomes, {
        documentId: event.documentId,
        revision: event.revision,
        clearPerformanceKind: event.clearPerformanceKind,
      });
    };

    let liveRead = 0;
    function refreshLiveStatus() {
      const read = ++liveRead;
      void window.blueAPI.getBlueLiveStatus?.().then(
        (snapshot) => {
          if (liveRead === read && snapshot) setBlueLiveStatus(snapshot);
        },
        () => {},
      );
    }
    refreshLiveStatus();
    const unsubProjectLoaded = window.blueAPI.onProjectLoaded((info) => {
      clearWaveformCache();
      clearAudioFileDurationCache();
      resetPlayback();
      resetBlueLive();
      refreshLiveStatus();
      pendingRuntimeOutcomes.clear();
      useScoreSelectionStore.getState().clearSelection();
      // Runtime outcomes belong to a document lifetime. Clear them before
      // hydrating the newly loaded document so an old failed/restart-required
      // status cannot remain actionable in the new project.
      useProjectStore.setState({ runtimeOutcomes: [], runtimeOutcomeStatusText: '' });
      setProjectHistoryProjection(null);
      setProjectHistoryEntries(null);
      publishFocusedHistoryAvailability(null);
      setProjectInfo(info);
      // Re-register this context's history participant against the freshly
      // loaded document lifetime.
      void window.blueAPI
        .registerHistoryParticipant?.({
          contextId: getProjectHistoryParticipantContextId(),
          documentId: info.documentId ?? '',
          acceptedRevision: getProjectDocumentRevision(),
        })
        ?.catch(() => undefined);
      useProjectStore.getState().setMissingAudioSession(info.missingAudioAssets ?? null);
      setActivePanel('project');
      if (info.filePath) {
        addRecentFile(info.filePath);
      }
      if (info.documentId && window.blueAPI.readProjectHistory) {
        const loadedDocumentId = info.documentId;
        void window.blueAPI
          .readProjectHistory({ documentId: loadedDocumentId })
          .then((projection) => {
            if ('status' in projection) return;
            if (getProjectDocumentId() !== loadedDocumentId) return;
            setProjectHistoryProjection(projection);
            publishFocusedHistoryAvailability(projection);
          })
          .catch(() => undefined);
      }
      if (info.documentId && window.blueAPI.readProjectHistoryEntries) {
        const loadedDocumentId = info.documentId;
        void window.blueAPI
          .readProjectHistoryEntries({ documentId: loadedDocumentId })
          .then((snapshot) => {
            if ('status' in snapshot) return;
            if (getProjectDocumentId() !== loadedDocumentId) return;
            setProjectHistoryEntries(snapshot);
          })
          .catch(() => undefined);
      }
      const warnings = info.compatibilityWarnings ?? [];
      if (warnings.length) {
        getOrCreateTab(PROJECT_MESSAGES_TAB);
        resetTab(PROJECT_MESSAGES_TAB);
        appendToTab(PROJECT_MESSAGES_TAB, formatProjectMessages(warnings));
        toast.warning(`Loaded: ${info.title || 'Project'}`, {
          id: 'project-load',
          description: `${warnings.length} compatibility warning${warnings.length === 1 ? '' : 's'}. Details are in Project Messages.`,
          action: {
            label: 'View messages',
            onClick: () => {
              selectTab(PROJECT_MESSAGES_TAB);
              useWorkbenchStore.getState().openPanel('OutputTopComponent');
            },
          },
        });
      } else {
        toast.success(`Loaded: ${info.title || 'Project'}`, { id: 'project-load' });
      }
    });

    const unsubProjectClosed = window.blueAPI.onProjectClosed(() => {
      clearWaveformCache();
      clearAudioFileDurationCache();
      resetPlayback();
      ++liveRead;
      resetBlueLive();
      meterStore.reset();
      pendingRuntimeOutcomes.clear();
      useScoreSelectionStore.getState().clearSelection();
      useProjectStore.getState().clearProject();
      setProjectHistoryProjection(null);
      setProjectHistoryEntries(null);
      publishFocusedHistoryAvailability(null);
      setActivePanel('welcome');
    });

    const unsubPlaybackStatus = window.blueAPI.onPlaybackStatus((status) => {
      setStatus(status);
      if (
        status.status === 'stopped' ||
        status.status === 'error' ||
        (typeof status === 'object' &&
          status !== null &&
          'playbackRunning' in status &&
          !(status as { playbackRunning: boolean }).playbackRunning)
      ) {
        meterStore.reset();
      }
    });

    const unsubRuntimeScoreStatus = window.blueAPI.onRuntimeScoreStatus?.((status) => {
      acceptRuntimeScoreStatus(status);
      if (
        usePlaybackStore.getState().runtimeScoreStatus === status &&
        status.path === 'runtime' &&
        isTerminalRuntimeScoreTransport(status.transport)
      ) {
        meterStore.reset();
      }
    });
    const unsubSharedPlaybackStatus = window.blueAPI.onSharedPlaybackStatus?.(
      acceptSharedPlaybackStatus,
    );
    void window.blueAPI.getSharedPlaybackStatus?.().then(acceptSharedPlaybackStatus, () => {});

    const unsubPlaybackClock = window.blueAPI.onPlaybackClock((clock) => {
      acceptPlaybackClock(clock);
    });

    const unsubPlaybackError = window.blueAPI.onPlaybackError((error, layoutDiagnostic) => {
      setError(layoutDiagnostic ? formatAudioLayoutDiagnostic(layoutDiagnostic) : error);
    });

    const unsubEngineRecoveryStatus = window.blueAPI.onEngineRecoveryStatus?.((status) => {
      if (status.phase === 'recovering') {
        toast.loading(status.message, { id: status.operationId });
      } else if (status.phase === 'recovered') {
        toast.success(status.message, { id: status.operationId });
      } else if (status.phase === 'failed') {
        toast.error(status.message, { id: status.operationId });
      }
    });

    const unsubNativeMenuCommand = window.blueAPI.onNativeMenuCommand((command) => {
      if (
        !useProjectStore.getState().loaded &&
        (command.type === 'focus-panel' || command.type === 'open-effects-library')
      ) {
        setActivePanel('workspace');
      }
      handleNativeMenuCommand(command);
    });

    const unsubSaveComplete = window.blueAPI.onSaveComplete((info) => {
      const store = useProjectStore.getState();
      if (info.filePath) {
        store.setProjectInfo({ filePath: info.filePath });
        addRecentFile(info.filePath);
      }
      store.markClean();
      toast.success('File saved successfully');
    });

    const unsubSaveError = window.blueAPI.onSaveError((error) => {
      toast.error(`Save error: ${error}`);
    });

    const unsubOutput = window.blueAPI.onEngineOutput((payload: EngineOutputPayload) => {
      getOrCreateTab(payload.tabName);
      if (payload.chunks && payload.chunks.length > 0) {
        appendChunksToTab(payload.tabName, payload.chunks);
      } else {
        appendToTab(payload.tabName, payload.text, payload.type);
      }
    });

    const unsubSelect = window.blueAPI.onEngineOutputSelect((payload) => {
      getOrCreateTab(payload.tabName);
      selectTab(payload.tabName);
    });

    const unsubReset = window.blueAPI.onEngineOutputReset((payload) => {
      resetTab(payload.tabName);
    });

    const unsubRenderStatus = window.blueAPI.onRenderOperationStatus((status) => {
      if (status.kind !== 'diskRender' || status.phase !== 'failed') return;

      const dialogState = useRenderToDiskStore.getState();
      if (dialogState.open && dialogState.operationId === status.operationId) return;
      toast.error(
        status.layoutDiagnostic
          ? formatAudioLayoutDiagnostic(status.layoutDiagnostic)
          : (status.error ?? status.message),
        { id: status.operationId },
      );
    });

    // Disk-render progress reporting lives in RenderToDiskDialog (driven by
    // the render-operation-status broadcasts); main resets and selects the
    // Csound (Disk) output tab through the engine-output channels above.

    const unsubCsd = window.blueAPI.onGeneratedCsd((csdText) => {
      useProjectStore.getState().setGeneratedCsd({ text: csdText, title: 'Generated CSD' });
    });

    const unsubCsdErr = window.blueAPI.onGeneratedCsdError((error, layoutDiagnostic) => {
      toast.error(
        `CSD generation failed: ${layoutDiagnostic ? formatAudioLayoutDiagnostic(layoutDiagnostic) : error}`,
      );
    });

    const unsubBlueLiveStatus = window.blueAPI.onBlueLiveStatus((snapshot) => {
      setBlueLiveStatus(snapshot);
      if (snapshot.status === 'error' && snapshot.layoutDiagnostic) {
        toast.error(formatAudioLayoutDiagnostic(snapshot.layoutDiagnostic), {
          id: `blue-live-layout-${snapshot.sessionId}`,
        });
      }
    });

    // Acknowledge project-document-updated broadcasts from the main process.
    // Dockview popouts share the main renderer's JS context, so mutations are
    // already applied locally. This subscription handles the case where
    // floating windows are in a separate context (FR-010, T039).
    const unsubProjectDocumentUpdated = window.blueAPI.onProjectDocumentUpdated?.((event) => {
      // Ignore stale sessions and publications from a previous document
      // lifetime (project replacement must never touch the new document).
      const currentSession = useProjectStore.getState().sessionId;
      if (event.sessionId !== currentSession) return;
      const knownDocumentId = getProjectDocumentId();
      if (knownDocumentId && event.documentId !== knownDocumentId) return;
      const currentRevision = getProjectDocumentRevision();
      const isInitialRegistration = currentRevision === 0 && !useProjectStore.getState().loaded;
      const ownsOperation = ownsProjectDocumentOperationIds(event.acceptedOperationIds);
      const snapshot = event.snapshot as ProjectLoadedPayload | null | undefined;
      const previous = lastPublication.current;
      const alreadyApplied =
        previous !== null &&
        previous.documentId === event.documentId &&
        previous.sessionId === event.sessionId &&
        previous.revision === event.revision;
      const pendingSnapshot =
        !alreadyApplied &&
        snapshot &&
        ((snapshot.clips && event.revision > (getProjectHistoryProjection()?.revision ?? -1)) ||
          (event.acceptedOperationIds?.length && event.history?.revision === event.revision));

      // A publication can only update projections after its document/revision
      // fence is accepted. This prevents an out-of-order history projection
      // from rewinding the menu while a newer snapshot is already visible.
      // Checkpoint publications (successful save) legitimately carry the same
      // revision: they advance only the saved-state marker and dirty
      // projection, so the equal-revision drop must not discard them.
      if (event.revision < currentRevision) return;
      if (
        event.revision === currentRevision &&
        !ownsOperation &&
        !pendingSnapshot &&
        !isInitialRegistration &&
        event.publicationKind !== 'checkpoint'
      ) {
        return;
      }

      if (ownsOperation || snapshot) {
        lastPublication.current = {
          documentId: event.documentId,
          sessionId: event.sessionId,
          revision: event.revision,
        };
      }

      // Acknowledgement of our own submission: the optimistic application in
      // this context is already current, so replaying the canonical snapshot
      // here would clobber fresher local state and never creates a second
      // history entry. Only the revision fence and dirty projection advance.
      if (ownsOperation) {
        // Clip-owned editor patches keep their grid metadata canonical.
        if (snapshot?.clips) publishCanonicalClipsSnapshot(snapshot.clips);
        setProjectHistoryProjection(event.history);
        publishFocusedHistoryAvailability(event.history);
        acceptProjectDocumentRevision(event.sessionId, event.revision);
        useProjectStore.getState().handleRuntimeOutcomes(event.runtimeOutcomes ?? [], {
          documentId: event.documentId,
          revision: event.revision,
          resetObsolete: (event.runtimeOutcomes?.length ?? 0) > 0,
        });
        for (const buffered of pendingRuntimeOutcomes.get(
          runtimeKey(event.documentId, event.revision),
        ) ?? []) {
          applyRuntimeOutcomeEvent(buffered);
        }
        pendingRuntimeOutcomes.delete(runtimeKey(event.documentId, event.revision));
        return;
      }

      // Apply the authoritative document once, including scoped Undo/Redo
      // snapshots whose command receipts arrived first.
      if (snapshot) {
        acceptProjectDocumentRevision(event.sessionId, event.revision);
        setProjectHistoryProjection(event.history);
        publishFocusedHistoryAvailability(event.history);
        // Canonical refresh keeps pending local overlays and takes the dirty
        // projection straight from the publication's saved checkpoint.
        useProjectStore.getState().refreshFromCanonical(snapshot, event.isDirty);
        reconcileSelectionWithCanonicalScore(useProjectStore.getState().score);
        // Restorations from other views reveal the origin selection here;
        // hints whose targets no longer exist reconcile to a clear state.
        // Own-context acknowledgements keep the local selection untouched.
        if (event.selectionHints && event.selectionHints.length > 0) {
          const currentContextId = getProjectHistoryParticipantContextId();
          reconcileExternalSelectionHints(
            event.selectionHints,
            useProjectStore.getState().score,
            event.originContextId === undefined
              ? undefined
              : {
                  originContextId: event.originContextId,
                  originViewId: event.originViewId,
                  currentContextId,
                  currentViewId: 'workbench',
                  // The main workbench is the only score-selection view in
                  // this renderer context. Dedicated editor contexts do not
                  // own the score selection store.
                  originIsOpen:
                    event.originContextId === currentContextId &&
                    (event.originViewId === undefined || event.originViewId === 'workbench'),
                },
          );
        }
      }
      useProjectStore.getState().handleRuntimeOutcomes(event.runtimeOutcomes ?? [], {
        documentId: event.documentId,
        revision: event.revision,
        resetObsolete: (event.runtimeOutcomes?.length ?? 0) > 0,
      });
      const bufferedKey = runtimeKey(event.documentId, event.revision);
      for (const buffered of pendingRuntimeOutcomes.get(bufferedKey) ?? []) {
        applyRuntimeOutcomeEvent(buffered);
      }
      pendingRuntimeOutcomes.delete(bufferedKey);
    });

    const unsubRuntimeOutcome = window.blueAPI.onProjectRuntimeOutcome?.((event) => {
      const store = useProjectStore.getState();
      if (event.documentId !== store.documentId) return;
      const currentRevision = getProjectDocumentRevision();
      if (event.revision > currentRevision) {
        const key = runtimeKey(event.documentId, event.revision);
        pendingRuntimeOutcomes.set(key, [...(pendingRuntimeOutcomes.get(key) ?? []), event]);
        return;
      }
      if (event.revision !== currentRevision) return;
      applyRuntimeOutcomeEvent(event);
    });

    // Settlement boundary participation: pause durable submissions, drain the
    // captured prefix, and acknowledge zero outstanding work so main-owned
    // undo/redo/save execute at a settled boundary.
    const unsubPrepareBoundary = window.blueAPI.onPrepareHistoryBoundary?.((event) => {
      void handleProjectHistoryBoundary(event, () =>
        settleHistoryEditors(undefined, event.reason),
      ).catch((error: unknown) => {
        console.error('[use-ipc-listeners] Failed to settle editor history boundary:', error);
      });
    });
    const unsubReleaseBoundary = window.blueAPI.onReleaseHistoryBoundary?.((event) => {
      handleProjectHistoryRelease(event);
    });
    void window.blueAPI
      .registerHistoryParticipant?.({
        contextId: getProjectHistoryParticipantContextId(),
        documentId: getProjectDocumentId() ?? '',
        acceptedRevision: getProjectDocumentRevision(),
      })
      ?.catch((error: unknown) => {
        console.error('[use-ipc-listeners] Failed to register history participant:', error);
      });

    const handleStorage = (e: StorageEvent) => {
      if (e.key === 'blue-settings') {
        useSettingsStore.getState().rehydrate();
      }
    };
    window.addEventListener('storage', handleStorage);

    return () => {
      unsubProjectLoaded();
      unsubProjectClosed();
      unsubPlaybackStatus();
      unsubRuntimeScoreStatus?.();
      unsubSharedPlaybackStatus?.();
      unsubPlaybackClock();
      unsubPlaybackError();
      unsubNativeMenuCommand();
      unsubSaveComplete();
      unsubSaveError();
      unsubOutput();
      unsubSelect();
      unsubReset();
      unsubRenderStatus();
      unsubEngineRecoveryStatus?.();
      unsubCsd();
      unsubCsdErr();
      ++liveRead;
      unsubBlueLiveStatus();
      unsubProjectDocumentUpdated?.();
      unsubRuntimeOutcome?.();
      unsubPrepareBoundary?.();
      unsubReleaseBoundary?.();
      unsubMeter();
      void window.blueAPI
        .unregisterHistoryParticipant?.({ contextId: getProjectHistoryParticipantContextId() })
        ?.catch(() => undefined);
      window.removeEventListener('storage', handleStorage);
    };
  }, [
    addRecentFile,
    acceptPlaybackClock,
    acceptRuntimeScoreStatus,
    acceptSharedPlaybackStatus,
    appendChunksToTab,
    appendToTab,
    getOrCreateTab,
    handleNativeMenuCommand,
    resetPlayback,
    resetTab,
    selectTab,
    setError,
    setProjectInfo,
    setActivePanel,
    setStatus,
    setBlueLiveStatus,
    resetBlueLive,
  ]);

  useEffect(() => {
    if (!window.blueAPI || typeof window.blueAPI.setRecentFiles !== 'function') {
      return;
    }

    void window.blueAPI.setRecentFiles(recentFiles.slice());
  }, [recentFiles]);
}
