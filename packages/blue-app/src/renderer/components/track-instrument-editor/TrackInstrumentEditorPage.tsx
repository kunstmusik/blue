import React, { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { toast } from 'sonner';
import {
  isNewerLiveOrchestraStatus,
  type LiveOrchestraStatusSnapshot,
} from '../../../shared/live-orchestra';

import {
  createBsbRealtimeControlUpdate,
  type InstrumentPatch,
  type OrchestraPatch,
  type TrackInstrumentEditorRequest,
  type TrackInstrumentEditorSnapshot,
} from '../../../shared/project-editor';
import type { ProjectDocumentCommitMetadata } from '../../../shared/project-history';
import {
  isNewerTrackInstrumentRuntimeStatus,
  type TrackInstrumentRuntimeStatus,
} from '../../../shared/track-instrument-editor-contract';
import InstrumentEditorPanel from '../workbench/panels/orchestra/InstrumentEditorPanel';
import { useLibraryStore } from '../../stores/library-store';
import { mergePendingInstrumentPatch, toInstrumentPatch } from './track-instrument-patch-queue';
import {
  useDedicatedProjectHistory,
  type DedicatedProjectHistoryClient,
  type DedicatedHistoryDrainResult,
} from '../../hooks/use-dedicated-project-history';
import { HostDocumentContext } from '../../hooks/use-host-document';

function closeWindow(): void {
  window.close();
}

const INACTIVE_RUNTIME_STATUS: TrackInstrumentRuntimeStatus = {
  sequence: 0,
  playbackRunning: false,
  blueLiveRunning: false,
};

interface PendingInstrumentPatch {
  patch: InstrumentPatch;
  metadata?: ProjectDocumentCommitMetadata;
}

function canCoalesceHistory(
  previous?: ProjectDocumentCommitMetadata,
  next?: ProjectDocumentCommitMetadata,
): boolean {
  if (!previous?.phase && !next?.phase && !previous?.gestureId && !next?.gestureId) return true;
  return (
    !!previous?.gestureId &&
    previous.gestureId === next?.gestureId &&
    (previous.phase === 'begin' || previous.phase === 'update') &&
    (next.phase === 'update' || next.phase === 'end')
  );
}

function parseRequestFromLocation(): TrackInstrumentEditorRequest | null {
  const params = new URLSearchParams(window.location.search);
  const rootGroupId = params.get('rootGroupId');
  const trackId = params.get('trackId');
  if (!rootGroupId || !trackId) return null;

  const sessionText = params.get('projectSessionId');
  const revisionText = params.get('projectRevision');
  if (sessionText === null || revisionText === null) return null;
  const projectSessionId = Number(sessionText);
  const projectRevision = Number(revisionText);
  if (
    !Number.isInteger(projectSessionId) ||
    projectSessionId < 0 ||
    !Number.isInteger(projectRevision) ||
    projectRevision < 0
  ) {
    return null;
  }

  return {
    track: {
      rootGroupId,
      trackId,
      projectSessionId,
      projectRevision,
    },
  };
}

function projectSnapshotToTrackInstrument(
  request: TrackInstrumentEditorRequest,
  event: Parameters<Parameters<typeof window.blueAPI.onProjectDocumentUpdated>[0]>[0],
): TrackInstrumentEditorSnapshot | null {
  if (!event.snapshot || event.sessionId !== request.track.projectSessionId) return null;
  const group = event.snapshot.score?.layerGroups.find(
    (candidate) =>
      candidate.groupType === 'track' && candidate.groupId === request.track.rootGroupId,
  );
  if (!group || group.groupType !== 'track') return null;
  const layer = group.layers.find((candidate) => candidate.layerId === request.track.trackId);
  const instrument = layer?.instrument?.snapshot;
  if (!instrument) return null;

  return {
    track: {
      ...request.track,
      projectSessionId: event.sessionId,
      projectRevision: event.revision,
    },
    instrument,
    projectUdos: event.snapshot.projectUdos,
  };
}

export default function TrackInstrumentEditorPage(): React.ReactElement {
  const parsedRequest = useMemo(parseRequestFromLocation, []);
  const [snapshot, setSnapshot] = useState<TrackInstrumentEditorSnapshot | null>(null);
  const outputDialog = useRef<HTMLDialogElement>(null);
  const [diagnostic, setDiagnostic] = useState<{
    message: string;
    compileFailed: boolean;
    outputUnavailable?: boolean;
  }>();
  const showDiagnostic = useCallback((message: string, compileFailed: boolean) => {
    setDiagnostic({ message, compileFailed });
    const dialog = outputDialog.current;
    if (dialog && !dialog.open) dialog.showModal();
  }, []);
  const [editorUsable, setEditorUsable] = useState(false);
  const [runtimeStatus, setRuntimeStatus] =
    useState<TrackInstrumentRuntimeStatus>(INACTIVE_RUNTIME_STATUS);
  const [error, setError] = useState<string | null>(
    parsedRequest ? null : 'Missing Track instrument editor request',
  );
  const requestRef = useRef<TrackInstrumentEditorRequest | null>(parsedRequest);
  const runtimeStatusSequenceRef = useRef<number | null>(null);
  const runtimeUnsubscribeRef = useRef<(() => Promise<void>) | null>(null);
  const pendingPatchesRef = useRef<PendingInstrumentPatch[]>([]);
  const drainingPatchesRef = useRef(false);
  const drainPromiseRef = useRef<Promise<DedicatedHistoryDrainResult> | null>(null);
  const mountedRef = useRef(true);
  const editorIdentityRef = useRef<string | null>(null);
  const historyRef = useRef<DedicatedProjectHistoryClient | null>(null);

  // Main filters both reads and notifications to this window’s original Track.
  const [audio, setAudio] = useState<LiveOrchestraStatusSnapshot | null>(null);
  useEffect(() => {
    if (
      !parsedRequest ||
      !window.blueAPI.onLiveOrchestraStatus ||
      !window.blueAPI.getLiveOrchestraStatus
    )
      return;
    let closed = false;
    let reset = 0;
    let readStarted = false;
    let last: LiveOrchestraStatusSnapshot | null = null;
    const accept = (next: LiveOrchestraStatusSnapshot) => {
      if (closed) return;
      if (!isNewerLiveOrchestraStatus(last, next, last?.documentId ?? next.documentId)) return;
      last = next;
      setAudio(next);
    };
    const read = () => {
      readStarted = true;
      const expectedReset = reset;
      void window.blueAPI
        .getLiveOrchestraStatus()
        .then((next) => {
          if (expectedReset === reset && next) accept(next);
        })
        .catch(() => {});
    };
    const detach = window.blueAPI.onLiveOrchestraStatus((next) => {
      if (closed) return;
      if (next) {
        accept(next);
      } else {
        reset++;
        setAudio(null);
        // A reset can arrive before the editor's first valid snapshot. Read again
        // after that delivery so an older result cannot revive a retired owner.
        if (!last && readStarted) read();
      }
    });
    read();
    return () => {
      closed = true;
      detach();
    };
  }, [parsedRequest]);

  const handleEditorUsable = useCallback(() => {
    setEditorUsable(true);
    void useLibraryStore.getState().initialize();
  }, []);

  const acceptSnapshot = useCallback((next: TrackInstrumentEditorSnapshot) => {
    const current = requestRef.current;
    if (
      current &&
      current.track.projectSessionId === next.track.projectSessionId &&
      current.track.projectRevision > next.track.projectRevision
    ) {
      return;
    }
    const nextEditorIdentity = [
      next.track.projectSessionId,
      next.track.rootGroupId,
      next.track.trackId,
      next.instrument.assignmentId,
      next.instrument.type,
    ].join(':');
    if (editorIdentityRef.current !== nextEditorIdentity) {
      editorIdentityRef.current = nextEditorIdentity;
      setEditorUsable(false);
    }
    requestRef.current = { track: next.track };
    historyRef.current?.setRevision(next.track.projectRevision);
    if (!mountedRef.current) return;
    setSnapshot((prev) =>
      next.projectUdos === undefined &&
      prev &&
      prev.track.projectSessionId === next.track.projectSessionId &&
      prev.projectUdos !== undefined
        ? { ...next, projectUdos: prev.projectUdos }
        : next,
    );
    setError(null);
    document.title = `${next.instrument.name || 'Track Instrument'} - Track Instrument Editor`;
  }, []);

  const acceptRuntimeStatus = useCallback((next: TrackInstrumentRuntimeStatus) => {
    const previous =
      runtimeStatusSequenceRef.current === null
        ? null
        : { ...INACTIVE_RUNTIME_STATUS, sequence: runtimeStatusSequenceRef.current };
    if (!isNewerTrackInstrumentRuntimeStatus(next, previous)) return;
    runtimeStatusSequenceRef.current = next.sequence;
    if (mountedRef.current) setRuntimeStatus(next);
  }, []);

  useEffect(() => {
    mountedRef.current = true;
    return () => {
      mountedRef.current = false;
      runtimeStatusSequenceRef.current = null;
      const unsubscribe = runtimeUnsubscribeRef.current;
      runtimeUnsubscribeRef.current = null;
      if (unsubscribe) void unsubscribe().catch(() => undefined);
      useLibraryStore.getState().dispose();
    };
  }, []);

  useEffect(() => {
    if (!parsedRequest) return;

    let cancelled = false;
    runtimeStatusSequenceRef.current = null;
    setRuntimeStatus(INACTIVE_RUNTIME_STATUS);

    const subscribe = window.blueAPI?.subscribeTrackInstrumentRuntimeStatus;
    if (typeof subscribe !== 'function') return;

    void subscribe(parsedRequest, (next) => {
      if (!cancelled) acceptRuntimeStatus(next);
    })
      .then((subscription) => {
        if (cancelled) {
          if (subscription) void subscription.unsubscribe();
          return;
        }
        if (!subscription) {
          setRuntimeStatus(INACTIVE_RUNTIME_STATUS);
          return;
        }
        runtimeUnsubscribeRef.current = subscription.unsubscribe;
        acceptRuntimeStatus(subscription.status);
      })
      .catch(() => {
        if (!cancelled) setRuntimeStatus(INACTIVE_RUNTIME_STATUS);
      });

    return () => {
      cancelled = true;
      runtimeStatusSequenceRef.current = null;
      const unsubscribe = runtimeUnsubscribeRef.current;
      runtimeUnsubscribeRef.current = null;
      if (unsubscribe) void unsubscribe().catch(() => undefined);
    };
  }, [acceptRuntimeStatus, parsedRequest]);

  useEffect(() => {
    if (!parsedRequest) return;
    const historyClient = historyRef.current;
    let cancelled = false;
    let loading = false;
    // A score publication owns the instrument outcome, including removal.
    let instrumentResolved = false;
    const loadInstrument = async () => {
      if (loading || instrumentResolved) return;
      loading = true;
      try {
        while (!cancelled && !instrumentResolved) {
          const request = requestRef.current ?? parsedRequest;
          const loaded = await window.blueAPI.getTrackInstrumentEditorDocument(request);
          if (cancelled || instrumentResolved) return;

          const revision =
            requestRef.current?.track.projectRevision ?? request.track.projectRevision;
          if ((loaded?.track.projectRevision ?? request.track.projectRevision) < revision) {
            if (request.track.projectRevision < revision) continue;
            setError('Unable to load the Track instrument.');
            return;
          }
          if (loaded) {
            instrumentResolved = true;
            acceptSnapshot(loaded);
          } else {
            setError('The Track instrument is no longer available.');
          }
          return;
        }
      } catch {
        if (!cancelled && !instrumentResolved) {
          setError('Unable to load the Track instrument.');
        }
      } finally {
        loading = false;
      }
    };

    const unsubscribe = window.blueAPI.onProjectDocumentUpdated((event) => {
      const currentRequest = requestRef.current ?? parsedRequest;
      const currentDocumentId = historyClient?.getDocumentIdentity();
      if (currentDocumentId && event.documentId && event.documentId !== currentDocumentId) return;
      const isNewDocument = Boolean(event.documentId && event.documentId !== currentDocumentId);
      if (!isNewDocument && event.revision < currentRequest.track.projectRevision) return;
      if (historyClient) {
        if (event.documentId) {
          historyClient.setDocumentIdentity(event.documentId, event.revision);
        } else {
          historyClient.setRevision(event.revision);
        }
      }
      if (event.sessionId !== currentRequest.track.projectSessionId) {
        instrumentResolved = true;
        setError('The Track instrument is no longer available.');
        return;
      }
      if (!event.snapshot || event.snapshot.score === undefined) {
        // Scoped publications and save checkpoints that omit score do not indicate
        // Track removal; retain the loaded instrument and advance revision/UDOs.
        if (event.revision >= currentRequest.track.projectRevision) {
          const nextTrack = {
            ...currentRequest.track,
            projectSessionId: event.sessionId,
            projectRevision: event.revision,
          };
          requestRef.current = { track: nextTrack };
          historyClient?.setRevision(event.revision);
          if (mountedRef.current) {
            setSnapshot((prev) =>
              prev
                ? {
                    ...prev,
                    track: nextTrack,
                    ...(event.snapshot?.projectUdos !== undefined
                      ? { projectUdos: event.snapshot.projectUdos }
                      : {}),
                  }
                : prev,
            );
          }
          if (event.revision > currentRequest.track.projectRevision) void loadInstrument();
        }
        return;
      }
      instrumentResolved = true;
      const next = projectSnapshotToTrackInstrument(currentRequest, event);
      if (!next) {
        setError('The Track instrument is no longer available.');
        return;
      }
      acceptSnapshot(next);
    });
    void loadInstrument();
    return () => {
      cancelled = true;
      unsubscribe();
    };
  }, [acceptSnapshot, parsedRequest]);

  const persistPatch = useCallback(
    async (
      patch: InstrumentPatch,
      metadata?: ProjectDocumentCommitMetadata,
      allowPaused = false,
    ): Promise<boolean> => {
      // Bounded precondition-aware resolution: a stale snapshot is refreshed
      // and retried a bounded number of times; exhaustion retains the patch
      // as a pending draft instead of retrying forever.
      const MAX_STALE_RETRIES = 3;
      for (let attempt = 0; attempt <= MAX_STALE_RETRIES; attempt += 1) {
        const request = requestRef.current;
        if (!request) return false;
        const history = historyRef.current;
        if (history?.isPaused() && !allowPaused) return false;
        const historyContext = history
          ? {
              ...history.nextContext(metadata),
              expectedRevision: request.track.projectRevision,
            }
          : undefined;
        const result = await window.blueAPI.updateTrackInstrumentEditorDocument({
          ...request,
          patch,
          ...(historyContext ? { historyContext } : {}),
        });
        if (!result.snapshot || result.status === 'unavailable') {
          if (mountedRef.current) setError('The Track instrument is no longer available.');
          return false;
        }

        acceptSnapshot(result.snapshot);
        if (result.status !== 'stale') return true;
      }
      // Stale retries exhausted: the edit stays a pending draft (fail-closed),
      // but the user must see that the save did not go through.
      toast.error(
        'Unable to save the Track instrument change: the document changed elsewhere. The edit is retained as a pending draft.',
      );
      return false;
    },
    [acceptSnapshot],
  );

  const drainPatchQueue = useCallback(
    async (allowPaused = false): Promise<DedicatedHistoryDrainResult> => {
      const previousDrain = drainPromiseRef.current;
      if (previousDrain) {
        await previousDrain.catch(() => undefined);
        if (!allowPaused) {
          return {
            outstandingPrefixCount: 0,
            failedPrefixCount: 0,
            unresolvedPrefixCount: 0,
          };
        }
      }
      if (drainingPatchesRef.current) {
        return {
          outstandingPrefixCount: 0,
          failedPrefixCount: 0,
          unresolvedPrefixCount: 0,
        };
      }
      drainingPatchesRef.current = true;
      const prefix = allowPaused ? pendingPatchesRef.current.splice(0) : null;
      const run = (async (): Promise<DedicatedHistoryDrainResult> => {
        let unresolved: PendingInstrumentPatch | undefined;
        let failedPrefixCount = 0;
        let currentPending: PendingInstrumentPatch | undefined;
        let outstandingPrefixCount = 0;
        try {
          while ((prefix ? prefix.length : pendingPatchesRef.current.length) > 0) {
            currentPending = (prefix ? prefix.shift() : pendingPatchesRef.current.shift())!;
            const persisted = await persistPatch(
              currentPending.patch,
              currentPending.metadata,
              allowPaused,
            );
            if (!persisted) {
              unresolved = currentPending;
              failedPrefixCount += allowPaused ? 1 : 0;
              break;
            }
            currentPending = undefined;
          }
        } catch (patchError) {
          console.error('[track-instrument-editor] Failed to save instrument patch:', patchError);
          failedPrefixCount += allowPaused ? 1 : 0;
          unresolved = currentPending;
          if (mountedRef.current) {
            setError('Unable to save the Track instrument change.');
          }
        } finally {
          if (prefix) {
            if (unresolved) prefix.unshift(unresolved);
            outstandingPrefixCount = prefix.length;
            pendingPatchesRef.current.unshift(...prefix);
          } else if (unresolved && requestRef.current && mountedRef.current) {
            pendingPatchesRef.current.unshift(unresolved);
          }
        }
        return {
          outstandingPrefixCount: allowPaused ? outstandingPrefixCount : 0,
          failedPrefixCount,
          unresolvedPrefixCount: allowPaused ? outstandingPrefixCount : 0,
        };
      })();
      drainPromiseRef.current = run;
      try {
        return await run;
      } finally {
        if (drainPromiseRef.current === run) drainPromiseRef.current = null;
        drainingPatchesRef.current = false;
      }
    },
    [persistPatch],
  );

  const applyPatch = useCallback(
    (patch: OrchestraPatch, metadata?: ProjectDocumentCommitMetadata) => {
      const instrumentPatch = toInstrumentPatch(patch);
      if (!instrumentPatch) return;

      const request = requestRef.current;
      if (request && instrumentPatch.bsbInterface) {
        const realtimeUpdate = createBsbRealtimeControlUpdate(
          {
            track: {
              projectSessionId: request.track.projectSessionId,
              rootGroupId: request.track.rootGroupId,
              trackId: request.track.trackId,
            },
          },
          instrumentPatch.bsbInterface,
        );
        if (realtimeUpdate) {
          void window.blueAPI
            .sendBsbRealtimeControlUpdate(realtimeUpdate)
            .catch((realtimeError) => {
              console.error(
                '[track-instrument-editor] Failed to send realtime control update:',
                realtimeError,
              );
              toast.error(
                'Unable to send the live control update to the engine. The change is still saved with the project.',
              );
            });
        }
      }

      const pending = pendingPatchesRef.current;
      const previous = pending[pending.length - 1];
      const merged =
        previous && canCoalesceHistory(previous.metadata, metadata)
          ? mergePendingInstrumentPatch(previous.patch, instrumentPatch)
          : null;
      if (merged) {
        // A fully queued drag commits once. Until release, retain its opening phase.
        const mergedMetadata: ProjectDocumentCommitMetadata | undefined =
          previous?.metadata?.phase === 'begin'
            ? { ...metadata, phase: metadata?.phase === 'end' ? 'single' : 'begin' }
            : (metadata ?? previous?.metadata);
        pending[pending.length - 1] = { patch: merged, metadata: mergedMetadata };
      } else {
        pending.push({ patch: instrumentPatch, metadata });
      }
      if (!historyRef.current?.isPaused()) void drainPatchQueue();
    },
    [drainPatchQueue],
  );

  const history = useDedicatedProjectHistory({
    enabled: parsedRequest !== null,
    viewId: parsedRequest
      ? `track-instrument:${parsedRequest.track.rootGroupId}:${parsedRequest.track.trackId}`
      : 'track-instrument:unavailable',
    drain: drainPatchQueue,
  });
  historyRef.current = history;
  const trackStatus =
    audio?.owners.length === 1 && audio.owners[0]?.owner.kind === 'track'
      ? audio.owners[0]
      : undefined;
  const flushForApply = useCallback(async () => {
    if (historyRef.current?.isPaused())
      throw new Error('Finish the current project operation first.');
    await drainPatchQueue();
    if (
      !mountedRef.current ||
      pendingPatchesRef.current.length ||
      drainingPatchesRef.current ||
      historyRef.current?.isPaused()
    )
      throw new Error('The Track instrument still has unsaved changes.');
  }, [drainPatchQueue]);

  if (error) {
    return (
      <div className="flex h-screen items-center justify-center bg-app-bg px-6 text-role-body text-app-text-muted">
        <div className="flex max-w-md flex-col items-center gap-4 rounded border border-app-border bg-app-surface-strong px-6 py-5 text-center shadow-xl">
          <div>{error}</div>
          <button
            type="button"
            className="rounded border border-app-border bg-app-input px-3 py-1.5 text-role-body text-app-text-strong hover:border-app-accent"
            onClick={closeWindow}
          >
            Close Window
          </button>
        </div>
      </div>
    );
  }

  if (!snapshot) {
    return <div aria-hidden="true" className="h-screen bg-app-bg" />;
  }

  return (
    <div className="flex h-screen min-h-0 flex-col overflow-hidden bg-app-bg text-app-text-strong">
      <HostDocumentContext.Provider value={document}>
        <dialog
          ref={outputDialog}
          aria-label="Instrument output"
          className="m-auto max-h-[80vh] max-w-[80vw] rounded border border-app-border bg-app-overlay p-4 text-role-body text-app-text backdrop:bg-black/50"
        >
          <pre className="mb-4 whitespace-pre-wrap">{diagnostic?.message}</pre>
          {diagnostic?.outputUnavailable && (
            <p className="mb-4" role="status">
              Could not open Csound Output. Open the Output panel in the workbench.
            </p>
          )}
          <form method="dialog" className="flex gap-2">
            {diagnostic?.compileFailed && (
              <button
                type="button"
                className="toolbar-text-button"
                onClick={async () => {
                  const shown = await window.blueAPI
                    .showTrackInstrumentCsoundOutput({ track: snapshot.track })
                    .catch(() => false);
                  if (shown) outputDialog.current?.close();
                  else {
                    setDiagnostic((current) =>
                      current === diagnostic ? { ...current, outputUnavailable: true } : current,
                    );
                  }
                }}
              >
                Open Csound Output
              </button>
            )}
            <button type="submit" className="toolbar-text-button">
              Close
            </button>
          </form>
        </dialog>
        <InstrumentEditorPanel
          instrument={snapshot.instrument}
          projectUdos={snapshot.projectUdos}
          onOrchestraPatch={applyPatch}
          liveOrchestra={{
            documentId: audio?.documentId ?? null,
            observation:
              audio && trackStatus
                ? { generation: audio.generation, sequence: audio.sequence, status: trackStatus }
                : undefined,
            flushPatches: flushForApply,
            showDiagnostic,
          }}
          blueX7Runtime={
            snapshot.instrument.type === 'blueX7'
              ? {
                  target: {
                    track: {
                      projectSessionId: snapshot.track.projectSessionId,
                      rootGroupId: snapshot.track.rootGroupId,
                      trackId: snapshot.track.trackId,
                    },
                  },
                  projectSessionId: snapshot.track.projectSessionId,
                  enabled:
                    editorUsable &&
                    (runtimeStatus.playbackRunning || runtimeStatus.blueLiveRunning),
                  performanceKind: runtimeStatus.playbackRunning ? 'timeline' : 'blueLive',
                }
              : undefined
          }
          onEditorUsable={handleEditorUsable}
          embeddedUdoTarget={{
            projectSessionId: snapshot.track.projectSessionId,
            projectRevision: snapshot.track.projectRevision,
            track: {
              rootGroupId: snapshot.track.rootGroupId,
              trackId: snapshot.track.trackId,
            },
          }}
        />
      </HostDocumentContext.Provider>
    </div>
  );
}
