import React, { useEffect, useMemo, useState, useCallback, useRef } from 'react';
import { useScoreSelectionStore } from '../../../stores/score-selection-store';
import { flushProjectDocumentPatches, useProjectStore } from '../../../stores/project-store';
import { useProjectHistory } from '../../../hooks/use-project-history';
import type {
  ScoreObjectEditorDocumentSnapshot,
  ScoreObjectEditorTargetSnapshot,
  ScorePatch,
} from '../../../../shared/project-editor';
import type { ProjectDocumentCommitMetadata } from '../../../../shared/project-history';
import { createScoreObjectPropertiesTarget } from '../../../../shared/project-editor';
import ScoreObjectPropertiesForm from './score-object/ScoreObjectPropertiesForm';
import { applyPatchToDocument as applyEditorPatchToDocument } from './score-object/score-object-document-reducer';

function EmptyState({ message }: { message: string }): React.ReactElement {
  return (
    <div className="flex h-full items-center justify-center bg-blue-bg px-4 text-center text-blue-muted">
      <div className="text-role-body">{message}</div>
    </div>
  );
}

function applyPatchToDocument(
  doc: ScoreObjectEditorDocumentSnapshot,
  patch: ScorePatch,
): ScoreObjectEditorDocumentSnapshot {
  if (patch.type === 'updateSharedProperties') {
    const shared = { ...doc.shared };
    if (patch.patch.name !== undefined) shared.name = patch.patch.name;
    if (patch.patch.backgroundColor !== undefined)
      shared.backgroundColor = patch.patch.backgroundColor;
    if (patch.patch.startTime !== undefined) {
      shared.startTime = {
        ...shared.startTime,
        value: patch.patch.startTime.value,
        timeBase: patch.patch.startTime.timeBase,
      };
    }
    if (patch.patch.subjectiveDuration !== undefined) {
      shared.subjectiveDuration = {
        ...shared.subjectiveDuration,
        value: patch.patch.subjectiveDuration.value,
        timeBase: patch.patch.subjectiveDuration.timeBase,
      };
    }
    if (patch.patch.startTime !== undefined || patch.patch.subjectiveDuration !== undefined) {
      const start = patch.patch.startTime?.value ?? shared.startTime.value;
      const dur = patch.patch.subjectiveDuration?.value ?? shared.subjectiveDuration.value;
      shared.endTimeDisplay = (start + dur).toFixed(4);
    }
    return { ...doc, shared };
  }
  if (patch.type === 'updateSoundObjectBehavior') {
    const shared = { ...doc.shared };
    if (patch.patch.timeBehavior !== undefined) shared.timeBehavior = patch.patch.timeBehavior;
    if (patch.patch.repeatPoint !== undefined)
      shared.repeatPoint = patch.patch.repeatPoint
        ? {
            value: patch.patch.repeatPoint.value,
            timeBase: patch.patch.repeatPoint.timeBase,
            displayText: '',
          }
        : null;
    return { ...doc, shared };
  }
  if (patch.type === 'replaceNoteProcessorChain') {
    const shared = { ...doc.shared, noteProcessorChain: patch.chain };
    return { ...doc, shared };
  }
  if (
    patch.type === 'editAudioClipTiming' ||
    (patch.type === 'updateTypeSpecificEditor' && doc.editor.kind === 'audioClip')
  ) {
    return applyEditorPatchToDocument(doc, patch);
  }
  return doc;
}

function sameLocation(
  a: ScoreObjectEditorTargetSnapshot['location'] | undefined,
  b: ScoreObjectEditorTargetSnapshot['location'] | undefined,
): boolean {
  if (!a || !b) return false;
  if (a.rootGroupIndex !== b.rootGroupIndex) return false;
  if (a.layerIndex !== b.layerIndex || a.objectIndex !== b.objectIndex) return false;
  if (a.containerPath.length !== b.containerPath.length) return false;
  for (let i = 0; i < a.containerPath.length; i++) {
    const segmentA = a.containerPath[i];
    const segmentB = b.containerPath[i];
    if (
      segmentA.layerIndex !== segmentB.layerIndex ||
      segmentA.objectIndex !== segmentB.objectIndex
    ) {
      return false;
    }
  }
  return true;
}

function sameTarget(
  a: ScoreObjectEditorTargetSnapshot | null | undefined,
  b: ScoreObjectEditorTargetSnapshot | null | undefined,
): boolean {
  if (!a || !b) return false;
  if (a.ownerKind !== b.ownerKind) return false;
  if (a.displayContext !== b.displayContext) return false;
  if (a.editorObjectType === 'AudioClip' || b.editorObjectType === 'AudioClip') {
    if (a.editorObjectType !== b.editorObjectType || a.selectionId !== b.selectionId) return false;
  }
  if (a.clips || b.clips) return a.clips?.clipId === b.clips?.clipId;
  if (a.blueLive || b.blueLive) {
    return a.blueLive?.liveObjectId === b.blueLive?.liveObjectId;
  }
  if (sameLocation(a.location, b.location)) return true;
  if (sameLocation(a.sourceInstanceLocation, b.sourceInstanceLocation)) return true;
  if (a.library && b.library) {
    return (
      a.library.libraryId === b.library.libraryId &&
      a.library.libraryIndex === b.library.libraryIndex
    );
  }
  return false;
}

export default function ScoreObjectPropertiesPanel(): React.ReactElement {
  const loaded = useProjectStore((s) => s.loaded);
  const sessionId = useProjectStore((s) => s.sessionId);
  const score = useProjectStore((s) => s.score);
  const meterMap = useProjectStore((s) => s.transport?.meterMap);
  const clips = useProjectStore((s) => s.clips);
  const lastScorePatch = useProjectStore((s) => s.lastScorePatch);
  const applyProjectDocumentPatch = useProjectStore((s) => s.applyProjectDocumentPatch);
  const flushPendingPatches = useProjectStore((s) => s.flushPendingPatches);
  const selectedObjectIds = useScoreSelectionStore((s) => s.selectedObjectIds);
  const selectedObjectTarget = useScoreSelectionStore((s) => s.selectedObjectTarget);
  const liveSharedProperties = useScoreSelectionStore((s) => s.liveSharedProperties) ?? {};
  const [document, setDocument] = useState<ScoreObjectEditorDocumentSnapshot | null>(null);
  const [loading, setLoading] = useState(false);
  const { revision: historyRevision } = useProjectHistory();
  const documentRef = useRef<ScoreObjectEditorDocumentSnapshot | null>(null);
  documentRef.current = document;
  const snapshotSessionId = useRef(sessionId);

  const selectedObjectId = useMemo(() => {
    if (selectedObjectIds.size !== 1) return null;
    return [...selectedObjectIds][0];
  }, [selectedObjectIds]);

  const selectedRow = useMemo(() => {
    if (!selectedObjectId) return null;
    for (const lg of score.layerGroups) {
      for (const layer of lg.layers) {
        const found = layer.items.find((item) => item.objectId === selectedObjectId);
        if (found) return found;
      }
    }
    return null;
  }, [selectedObjectId, score]);

  const editorTarget = useMemo(() => {
    if (selectedObjectTarget) return selectedObjectTarget;
    return selectedRow?.editorTarget ?? null;
  }, [selectedObjectTarget, selectedRow]);
  const propertiesTarget = useMemo(
    () => (editorTarget ? createScoreObjectPropertiesTarget(editorTarget) : null),
    [editorTarget],
  );
  const propertiesTargetKey = propertiesTarget ? JSON.stringify(propertiesTarget) : null;

  const clipPublication = propertiesTarget?.clips ? clips : null;
  const propertiesRevision =
    propertiesTarget?.clips || propertiesTarget?.editorObjectType === 'AudioClip'
      ? historyRevision
      : null;
  const primaryTimeDisplay = score.timeState.primaryTimeDisplay;
  const selectedLiveShared = selectedObjectId ? liveSharedProperties[selectedObjectId] : undefined;

  useEffect(() => {
    if (!loaded || !selectedObjectId) {
      setDocument(null);
      return;
    }
    if (!propertiesTarget) {
      setDocument(null);
      return;
    }
    let cancelled = false;
    const retainCurrentDocument =
      documentRef.current !== null &&
      sameTarget(documentRef.current.target, propertiesTarget) &&
      (documentRef.current.editor.kind !== 'audioClip' || snapshotSessionId.current === sessionId);
    if (!retainCurrentDocument) setLoading(true);
    // Main may publish a canonical AudioClip replay before releasing the write barrier.
    const ready =
      retainCurrentDocument && propertiesTarget.editorObjectType === 'AudioClip'
        ? flushProjectDocumentPatches({ allowDuringSettlement: true })
        : flushPendingPatches();
    void ready
      .then(() => window.blueAPI.getScoreObjectEditorDocument({ target: propertiesTarget }))
      .then((doc) => {
        if (!cancelled) {
          snapshotSessionId.current = sessionId;
          setDocument(doc);
          setLoading(false);
        }
      })
      .catch((error: unknown) => {
        if (!cancelled) {
          // A refresh for the same object should not tear down an active
          // editor (notably its color picker) just because the canonical
          // request failed. Initial loads still fail closed to the empty state.
          if (!retainCurrentDocument) setDocument(null);
          setLoading(false);
          console.error('[score-properties] Failed to load editor document:', error);
        }
      });
    return () => {
      cancelled = true;
    };
  }, [
    loaded,
    sessionId,
    selectedObjectId,
    propertiesTargetKey,
    propertiesRevision,
    clipPublication,
    primaryTimeDisplay,
    meterMap,
    flushPendingPatches,
  ]);

  useEffect(() => {
    if (!propertiesTarget || !lastScorePatch) return;
    if (
      (lastScorePatch.type === 'updateSharedProperties' ||
        lastScorePatch.type === 'updateSoundObjectBehavior' ||
        lastScorePatch.type === 'replaceNoteProcessorChain' ||
        lastScorePatch.type === 'editAudioClipTiming' ||
        lastScorePatch.type === 'updateTypeSpecificEditor') &&
      sameTarget(lastScorePatch.target, propertiesTarget)
    ) {
      setDocument((prev) => (prev ? applyPatchToDocument(prev, lastScorePatch) : prev));
    }
  }, [propertiesTargetKey, lastScorePatch]);

  useEffect(() => {
    if (!selectedLiveShared) return;
    setDocument((prev) => {
      if (!prev) return prev;
      const start = selectedLiveShared.startBeats ?? prev.shared.startTime.value;
      const duration = selectedLiveShared.durationBeats ?? prev.shared.subjectiveDuration.value;
      if (
        Math.abs(prev.shared.startTime.value - start) < 1e-6 &&
        Math.abs(prev.shared.subjectiveDuration.value - duration) < 1e-6
      ) {
        return prev;
      }
      return {
        ...prev,
        shared: {
          ...prev.shared,
          startTime: { ...prev.shared.startTime, value: start },
          subjectiveDuration: { ...prev.shared.subjectiveDuration, value: duration },
          endTimeDisplay: (start + duration).toFixed(4),
        },
      };
    });
  }, [selectedLiveShared?.startBeats, selectedLiveShared?.durationBeats]);

  const handlePatch = useCallback(
    (patch: ScorePatch, metadata?: ProjectDocumentCommitMetadata): void => {
      applyProjectDocumentPatch({ score: patch }, metadata);
      setDocument((currentDocument) =>
        currentDocument ? applyPatchToDocument(currentDocument, patch) : currentDocument,
      );
    },
    [applyProjectDocumentPatch],
  );

  if (!loaded) {
    return <EmptyState message="No project loaded" />;
  }

  if (selectedObjectIds.size === 0) {
    return <EmptyState message="No score object selected" />;
  }

  if (selectedObjectIds.size > 1) {
    return <EmptyState message="Multiple objects selected" />;
  }

  const audioClip = document?.editor.kind === 'audioClip';
  if (
    loading ||
    (document &&
      (audioClip || propertiesTarget?.editorObjectType === 'AudioClip') &&
      (snapshotSessionId.current !== sessionId || !sameTarget(document.target, propertiesTarget)))
  ) {
    return <EmptyState message="Loading..." />;
  }

  if (!document) {
    return <EmptyState message="No properties available" />;
  }

  return (
    <div className="flex flex-col h-full bg-blue-bg">
      <div className="flex-1 overflow-y-auto">
        <ScoreObjectPropertiesForm
          key={audioClip ? `${sessionId}:${propertiesTargetKey}` : undefined}
          document={document}
          onPatch={handlePatch}
        />
      </div>
    </div>
  );
}
