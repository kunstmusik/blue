import React, { useCallback, useEffect, useRef, useState } from 'react';
import {
  isNewerLiveOrchestraStatus,
  type LiveOrchestraStatusSnapshot,
} from '../../../../shared/live-orchestra';
import { getProjectDocumentRevision, useProjectStore } from '../../../stores/project-store';
import ArrangementPanel from './orchestra/ArrangementPanel';
import InstrumentEditorPanel from './orchestra/InstrumentEditorPanel';
import SplitPane from './orchestra/SplitPane';
import { usePlaybackStore } from '../../../stores/playback-store';
import { useBlueLiveStore } from '../../../stores/blue-live-store';
import { useHostDocument } from '../../../hooks/use-host-document';

function EmptyOrchestraState(): React.ReactElement {
  return (
    <div className="flex h-full items-center justify-center bg-blue-bg px-6 text-center text-blue-muted">
      <div className="max-w-md rounded-lg border border-blue-border bg-blue-surface/70 px-6 py-5">
        <div className="text-role-headline font-bold text-gray-100">No project loaded</div>
        <div className="mt-2 text-role-body">
          Open a project to edit arrangement instruments and orchestra patches.
        </div>
      </div>
    </div>
  );
}

function useLiveOrchestraStatus(documentId: string | null): LiveOrchestraStatusSnapshot | null {
  const [snapshot, setSnapshot] = useState<LiveOrchestraStatusSnapshot | null>(null);
  const latestStatus = useRef<LiveOrchestraStatusSnapshot | null>(null);
  const reset = useRef(false);
  const hostDocument = useHostDocument();
  useEffect(() => {
    const api = hostDocument?.defaultView?.blueAPI ?? window.blueAPI;
    if (!documentId || !api?.onLiveOrchestraStatus || !api.getLiveOrchestraStatus) return;

    let disposed = false;
    let sawStatus = false;
    let sawReset = false;
    const accept = (incoming: LiveOrchestraStatusSnapshot) => {
      if (disposed) return;
      // A newly registered popout can replay the same revision after its initial
      // read returned null. An explicit audio reset still requires a newer revision.
      const prior = latestStatus.current;
      const replay =
        !sawStatus &&
        !reset.current &&
        prior?.documentId === documentId &&
        incoming.documentId === documentId &&
        incoming.generation === prior.generation &&
        incoming.sequence === prior.sequence;
      if (!replay && !isNewerLiveOrchestraStatus(prior, incoming, documentId)) return;
      reset.current = false;
      latestStatus.current = incoming;
      setSnapshot(incoming);
      return true;
    };
    // Subscribe first to avoid missing a terminal update while the initial read is in flight.
    const dispose = api.onLiveOrchestraStatus((incoming) => {
      if (disposed) return;
      if (incoming) {
        if (accept(incoming)) sawStatus = true;
      } else {
        sawReset = true;
        reset.current = true;
        // Keep the last sequence so delayed status cannot re-enable Apply after a reset.
        setSnapshot(null);
      }
    });
    void api
      .getLiveOrchestraStatus()
      .then((incoming) => {
        if (disposed || sawReset) return;
        if (incoming) accept(incoming);
        else if (!sawStatus) setSnapshot(null);
      })
      .catch(() => {});
    return () => {
      disposed = true;
      dispose();
    };
  }, [documentId, hostDocument]);
  return snapshot?.documentId === documentId ? snapshot : null;
}

export default function OrchestraPanel(): React.ReactElement {
  const loaded = useProjectStore((state) => state.loaded);
  const documentId = useProjectStore((state) => state.documentId);
  const liveOrchestra = useLiveOrchestraStatus(documentId);
  const flushPatches = useProjectStore((state) => state.flushPendingPatches);
  const projectSessionId = useProjectStore((state) => state.sessionId);
  const rows = useProjectStore((state) => state.orchestra.arrangement.rows);
  const projectUdos = useProjectStore((state) => state.projectUdos);
  const updateOrchestra = useProjectStore((state) => state.updateOrchestra);
  const playbackRunning = usePlaybackStore((state) => state.isPlaying);
  const blueLiveRunning = useBlueLiveStore((state) => state.running);
  // A public ID can change or be reused. Only optimistic new rows lack an owner.
  const [selection, setSelection] = useState<{
    documentId: string | null;
    id: string;
    owner?: string;
  }>();
  const selected =
    (selection && selection.documentId === documentId
      ? rows.find((row) =>
          selection.owner
            ? row.liveOrchestraOwnerKey === selection.owner
            : row.assignmentId === selection.id,
        )
      : undefined) ?? rows[0];
  const selectedAssignmentId = selected?.assignmentId ?? null;
  const selectedOwner = selected?.liveOrchestraOwnerKey;
  const selectAssignment = useCallback(
    (id: string) =>
      setSelection({
        documentId,
        id,
        owner: rows.find((row) => row.assignmentId === id)?.liveOrchestraOwnerKey,
      }),
    [documentId, rows],
  );
  useEffect(() => {
    if (selectedAssignmentId !== null)
      setSelection({ documentId, id: selectedAssignmentId, owner: selectedOwner });
    else setSelection(undefined);
  }, [documentId, selectedAssignmentId, selectedOwner]);

  const selectedInstrument = useProjectStore((state) =>
    selectedAssignmentId
      ? state.orchestra.instruments.find(
          (instrument) => instrument.assignmentId === selectedAssignmentId,
        )
      : undefined,
  );
  const projectRevision = useProjectStore(getProjectDocumentRevision);
  const ownerStatus = liveOrchestra?.owners.find(
    ({ owner }) => owner.kind === 'arrangement' && owner.key === selectedOwner,
  );

  if (!loaded) {
    return <EmptyOrchestraState />;
  }

  return (
    <div className="h-full min-h-0 bg-blue-bg text-gray-100">
      <SplitPane
        ariaLabel="Resize arrangement and instrument editor panels"
        className="h-full min-h-0"
        firstClassName="min-w-[280px]"
        secondClassName="min-w-0"
        splitId="orchestra.outer"
        controlledPane="first"
        defaultSizePx={200}
        minFirstSize={300}
        minSecondSize={360}
        orientation="horizontal"
        first={
          <div className="relative h-full min-h-0">
            <ArrangementPanel
              rows={rows}
              selectedAssignmentId={selectedAssignmentId}
              onSelectAssignment={selectAssignment}
              onOrchestraPatch={updateOrchestra}
              projectSessionId={projectSessionId}
              projectRevision={projectRevision}
            />
          </div>
        }
        second={
          <InstrumentEditorPanel
            instrument={selectedInstrument}
            projectUdos={projectUdos}
            onOrchestraPatch={updateOrchestra}
            liveOrchestra={
              selectedInstrument && selectedInstrument.type !== 'unknown'
                ? {
                    documentId,
                    observation:
                      liveOrchestra && ownerStatus
                        ? {
                            generation: liveOrchestra.generation,
                            sequence: liveOrchestra.sequence,
                            status: ownerStatus,
                          }
                        : undefined,
                    flushPatches,
                  }
                : undefined
            }
            blueX7Runtime={
              selectedInstrument?.type === 'blueX7'
                ? {
                    target: { assignmentId: selectedInstrument.assignmentId },
                    projectSessionId,
                    enabled: playbackRunning || blueLiveRunning,
                    performanceKind: playbackRunning ? 'timeline' : 'blueLive',
                  }
                : undefined
            }
            embeddedUdoTarget={
              selectedInstrument
                ? {
                    projectSessionId,
                    projectRevision,
                    instrumentAssignmentId: selectedInstrument.assignmentId,
                  }
                : undefined
            }
          />
        }
      />
    </div>
  );
}
