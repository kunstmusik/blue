import { getProjectPatchRootFields } from './project-history-bsb';
import { clipMediaBasePath, relocateClipMediaPath, visitClipItemMedia } from './clip-media-paths';
import {
  isMixerTopologyRuntimePatch,
  mixerTopologyHistoryHint,
} from './project-runtime-reconciliation';
import type { MixerHistoryTransition } from './live-mixer-reconciliation';
import {
  bsbPresetRestartHint,
  compactHistoryRuntimePatches,
  dormantClipsHint,
  structuralRuntimeInverse,
} from './project-history-runtime-patches';
import {
  captureProjectGraphDeltaWithSnapshots,
  applyProjectGraphDelta,
  forkProjectGraph,
  describeProjectGraph,
  type ProjectMutationRoot,
  mergeProjectGraphDeltas,
  isNetZeroProjectGraphDelta,
} from './project-history-graph';

import { randomUUID } from 'node:crypto';
import { getProjectParameterCatalog, TrackLayerGroup, type BlueData } from '@blue/data';
import type {
  ProjectHistoryCommitRequest,
  ProjectHistoryUndoRequest,
  ProjectHistoryRedoRequest,
  ProjectHistoryReadRequest,
  ProjectHistoryResponse,
  ProjectHistoryStateProjection,
  ProjectDocumentUpdatedEvent,
  ProjectHistoryCommittedResponse,
  ProjectHistoryUnchangedResponse,
  ProjectHistoryStaleResponse,
  ProjectHistoryInvalidResponse,
  ProjectHistoryOversizeResponse,
  ProjectHistoryFailedResponse,
  ProjectHistoryBarrierReason,
  ProjectHistoryEntriesSnapshot,
  PrepareHistoryBoundaryEvent,
  PrepareHistoryBoundaryAck,
  ReleaseHistoryBoundaryEvent,
  RegisterHistoryParticipantRequest,
  RegisterHistoryParticipantResponse,
  UnregisterHistoryParticipantRequest,
  CancelOversizeProposalRequest,
  ProjectHistorySelectionHint,
  ProjectHistoryControlResponse,
  ProjectHistoryOrigin,
  ProjectRuntimeOutcome,
  ProjectSaveState,
} from '../shared/project-history';
import type {
  ProjectDocumentCommitReceipt,
  ProjectDocumentPatch,
} from '../shared/project-editor/contract';
import {
  copyAssignedScoreObjectIds,
  getLiveOrchestraAssignmentKey,
  getLiveOrchestraTrackKey,
  getMarkerSnapshotIds,
  getTempoPointSnapshotId,
} from '../shared/project-editor/identity';
import type { ProjectSession, ProjectSessionSnapshot } from './project-session';
import type { ProjectRuntimeReconciliation } from './project-runtime-reconciliation';
import {
  prepareTransaction,
  rollbackScalarRecords,
  applyScalarFieldRecord,
  validatePreconditions,
} from './project-history-memento';

export const DEFAULT_RETAINED_ENTRY_LIMIT = 200;
export const DEFAULT_RETAINED_BYTES_LIMIT = 64 * 1024 * 1024; // 64 MiB
export const GESTURE_GROUPING_TIMEOUT_MS = 500;
export const RECEIPT_CACHE_LIMIT = 500;

export interface HistoryEntry {
  /** Body-only history is compacted to a generic structural hint during replay. */
  readonly orchestraSourceKeys?: readonly string[];
  readonly orchestraStructureOnly?: boolean;
  readonly entryId: string;
  readonly documentId: string;
  readonly beforeStateId: string;
  readonly afterStateId: string;
  readonly label: string;
  readonly sourceContextId?: string;
  readonly originViewId?: string;
  readonly originSelectionHints?: readonly ProjectHistorySelectionHint[];
  readonly gestureId?: string;
  readonly fieldId?: string;
  readonly timestamp: number;
  readonly retainedBytes: number;
  readonly record: HistoryRecord;
  /** Stable changed-target hints for reconciliation and selection restore. */
  readonly changedTargets?: readonly string[];
  readonly forwardPatches?: readonly ProjectDocumentPatch[];
  readonly inversePatches?: readonly ProjectDocumentPatch[];
}

import {
  type HistoryRecord,
  collectChangedTargets,
  consolidateForwardPatchesForRedo,
  scalarRecordsToInversePatches,
  scalarRecordsToForwardPatches,
  hasConcreteInversePatches,
  accumulateConcreteInversePatches,
  computeStructuralInversePatches,
  payloadFingerprint,
  compressScalarTextRecords,
  isLargeScalarTextRecord,
  mergeScalarRecords,
  isNetZeroRecord,
  estimateEntryBytes,
} from './project-history-patch-algebra';

export {
  type HistoryRecord,
  scalarRecordsToInversePatches,
  scalarRecordsToForwardPatches,
  hasConcreteInversePatches,
  accumulateConcreteInversePatches,
  computeStructuralInversePatches,
};

type ProjectMutationGetters = {
  arrangement: 'getArrangement';
  mixer: 'getMixer';
  score: 'getScore';
  sObjLib: 'getSoundObjectLibrary';
  clips: 'getClips';
  liveData: 'getLiveData';
  opcodeList: 'getOpcodeList';
  projectProperties: 'getProjectProperties';
  globalOrcSco: 'getGlobalOrcSco';
};

export interface ActiveGroupState {
  readonly gestureId?: string;
  readonly fieldId?: string;
  readonly sourceContextId?: string;
  readonly lastTimestamp: number;
}

export interface ActiveRollbackCheckpoint {
  readonly gestureId?: string;
  readonly fieldId?: string;
  readonly baseCursor: number;
  readonly redoEntries: readonly HistoryEntry[];
  readonly evictedEntries: HistoryEntry[];
  readonly beforeStateId: string;
  readonly wasDirty: boolean;
  readonly savedStateId: string | null;
  activeEntryId?: string;
}

export function matchesActiveGroup(
  group: ActiveGroupState | null,
  request: { gestureId?: string; fieldId?: string; origin?: { contextId?: string } },
): boolean {
  if (!group) return false;
  if (request.gestureId !== undefined) {
    if (group.gestureId !== request.gestureId) return false;
  } else if (request.fieldId !== undefined) {
    if (group.fieldId !== request.fieldId) return false;
  } else {
    return false;
  }
  if (
    request.origin?.contextId !== undefined &&
    group.sourceContextId !== undefined &&
    group.sourceContextId !== request.origin.contextId
  ) {
    return false;
  }
  return true;
}

export function verifyStableIdentities(baseline: BlueData, current: BlueData): boolean {
  const baselineMarkers = getMarkerSnapshotIds(baseline.getMarkersList());
  const currentMarkers = getMarkerSnapshotIds(current.getMarkersList());
  if (
    baselineMarkers.length !== currentMarkers.length ||
    baselineMarkers.some((id, i) => id !== currentMarkers[i])
  )
    return false;
  const baselineTempo = baseline.getScore().getTimeContext().getTempoMap().getTempoPoints();
  const currentTempo = current.getScore().getTimeContext().getTempoMap().getTempoPoints();
  if (
    baselineTempo.length !== currentTempo.length ||
    baselineTempo.some(
      (point, i) => getTempoPointSnapshotId(point) !== getTempoPointSnapshotId(currentTempo[i]!),
    )
  )
    return false;
  const baselineCatalog = getProjectParameterCatalog(baseline);
  const currentCatalog = getProjectParameterCatalog(current);
  if (baselineCatalog.length !== currentCatalog.length) return false;
  for (let i = 0; i < baselineCatalog.length; i++) {
    if (
      baselineCatalog[i]!.parameter.getUniqueId() !== currentCatalog[i]!.parameter.getUniqueId()
    ) {
      return false;
    }
  }

  const baseArr = baseline.getArrangement();
  const currArr = current.getArrangement();
  if (baseArr.size() !== currArr.size()) return false;
  for (let i = 0; i < baseArr.size(); i++) {
    if (baseArr.getInstrumentId(i) !== currArr.getInstrumentId(i)) {
      return false;
    }
  }

  return true;
}

export function isNetZeroProjectState(baseline: BlueData, current: BlueData): boolean {
  if (baseline.saveToString() !== current.saveToString()) {
    return false;
  }
  return verifyStableIdentities(baseline, current);
}

export interface HistoryParticipantInfo {
  readonly contextId: string;
  readonly documentId: string;
  acceptedRevision: number;
  lastSequence: number;
}

interface ActiveBarrierState {
  readonly barrierId: string;
  readonly reason: ProjectHistoryBarrierReason;
  readonly pendingContextIds: Set<string>;
  readonly participantSequences: ReadonlyMap<string, number>;
  readonly resolve: (result: { ok: boolean; reason?: string }) => void;
  readonly timeoutHandle: ReturnType<typeof setTimeout>;
}

export interface ProjectHistorySnapshotCaptureContext {
  readonly reason: 'commit' | 'direct-structure' | 'undo' | 'redo' | 'rollback';
  readonly operationId?: string;
  readonly originContextId?: string;
  readonly changedTargets?: readonly string[];
}

export interface ProjectHistoryTrustedGuard {
  readonly expectedDocumentId: string;
  readonly expectedRevision: number;
  readonly expectedStateId: string;
  readonly authorizeBeforeCommit: () =>
    | { readonly ok: true }
    | {
        readonly ok: false;
        readonly code: 'ACCESS_DENIED' | 'CANCELLED' | 'CONFLICT';
        readonly reason: string;
      };
  readonly rejectOversize?: boolean;
}

export interface ProjectHistoryDeniedResponse {
  readonly status: 'denied';
  readonly operationId: string;
  readonly documentId: string;
  readonly code: 'ACCESS_DENIED' | 'CANCELLED' | 'CONFLICT';
  readonly reason: string;
}

export type ProjectHistoryGuardedResponse = ProjectHistoryResponse | ProjectHistoryDeniedResponse;

export type ProjectHistoryStructuralGuardedResponse =
  | {
      readonly status: 'committed';
      readonly documentId: string;
      readonly revision: number;
      readonly stateId: string;
      readonly isDirty: boolean;
      readonly history: ProjectHistoryStateProjection;
      readonly runtimeOutcomes?: ProjectRuntimeOutcome[];
      readonly receipt: ProjectDocumentCommitReceipt;
    }
  | {
      readonly status: 'unchanged';
      readonly documentId: string;
      readonly revision: number;
      readonly stateId: string;
      readonly isDirty: boolean;
      readonly history: ProjectHistoryStateProjection;
      readonly receipt: ProjectDocumentCommitReceipt;
    }
  | {
      readonly status: 'stale';
      readonly documentId: string;
      readonly currentRevision: number;
      readonly currentStateId: string;
      readonly reason: string;
    }
  | {
      readonly status: 'denied';
      readonly documentId: string;
      readonly code: 'ACCESS_DENIED' | 'CANCELLED' | 'CONFLICT';
      readonly reason: string;
    }
  | {
      readonly status: 'invalid';
      readonly documentId: string;
      readonly reason: string;
    }
  | {
      readonly status: 'oversize';
      readonly documentId: string;
      readonly estimatedBytes: number;
      readonly limitBytes: number;
      readonly explanation: string;
    }
  | {
      readonly status: 'failed';
      readonly documentId: string;
      readonly error: string;
    };

export interface ProjectHistoryDependencies {
  readonly session: ProjectSession;
  /** Captures an immutable renderer-safe snapshot at publication time. */
  readonly captureSnapshot?: (context: ProjectHistorySnapshotCaptureContext) => unknown;
  readonly publishUpdated?: (event: ProjectDocumentUpdatedEvent) => void | Promise<void>;
  readonly retainedEntryLimit?: number;
  readonly retainedBytesLimit?: number;
  readonly gestureGroupingTimeoutMs?: number;
  readonly broadcastPrepareBoundary?: (event: PrepareHistoryBoundaryEvent) => void | Promise<void>;
  readonly broadcastReleaseBoundary?: (event: ReleaseHistoryBoundaryEvent) => void | Promise<void>;
  readonly barrierTimeoutMs?: number;
  readonly reconciliation?: ProjectRuntimeReconciliation;
  /** Returns false if a participant context is no longer active in the host environment (e.g. closed window). */
  readonly isParticipantActive?: (contextId: string) => boolean;
}

function restoreHistoryRecord(
  session: ProjectSession,
  record: HistoryRecord,
  direction: 'before' | 'after',
  stateId: string,
): void {
  const data = session.read().data!;
  if (record.kind !== 'values') applyProjectGraphDelta(data, record.delta, direction);
  else if (direction === 'before') rollbackScalarRecords(data, record.records);
  else for (const r of record.records) applyScalarFieldRecord(data, r, 'forward');
  session.recordMutation({ changed: true, stateId });
}

function oversizeExplanation(bytes: number, limit: number): string {
  const mib = (value: number): string => (value / (1024 * 1024)).toFixed(2);
  return bytes > limit
    ? `This action needs ${mib(bytes)} MiB of undo data; the per-action limit is ${mib(limit)} MiB. Reset history and apply to continue without retaining this action for undo.`
    : `This gesture cannot retain its cancellation data within the ${mib(limit * 2)} MiB active-history allowance. Cancel the edit or reset history and apply.`;
}

export class ProjectHistory {
  private readonly session: ProjectSession;
  private readonly captureSnapshot?: (context: ProjectHistorySnapshotCaptureContext) => unknown;
  private readonly publishUpdated?: (event: ProjectDocumentUpdatedEvent) => void | Promise<void>;
  private readonly retainedEntryLimit: number;
  private readonly retainedBytesLimit: number;
  private readonly broadcastPrepareBoundary?: (
    event: PrepareHistoryBoundaryEvent,
  ) => void | Promise<void>;
  private readonly broadcastReleaseBoundary?: (
    event: ReleaseHistoryBoundaryEvent,
  ) => void | Promise<void>;
  private readonly barrierTimeoutMs: number;
  private readonly reconciliation?: ProjectRuntimeReconciliation;
  private readonly isParticipantActive?: (contextId: string) => boolean;

  private entries: HistoryEntry[] = [];
  private cursor = 0;
  private savedStateId: string | null = null;
  private activeGroup: ActiveGroupState | null = null;
  private activeCheckpoint: ActiveRollbackCheckpoint | null = null;
  private receiptCache = new Map<string, ProjectHistoryResponse>();
  private receiptFingerprints = new Map<string, string>();
  private inFlightOperations = new Map<
    string,
    { fingerprint: string; promise: Promise<ProjectHistoryResponse> }
  >();
  // Bounded like operation receipts; delayed input cannot revive rejected live work.
  private rejectedGestures = new Set<string>();
  private pendingOversizeProposal: {
    token: string;
    documentId: string;
    expectedRevision: number;
    payloadFingerprint: string;
  } | null = null;
  private pendingDirectOversizeProposal: {
    token: string;
    documentId: string;
    expectedRevision: number;
    payloadFingerprint: string;
    label: string;
    origin?: {
      contextId?: string;
      viewId?: string;
      selection?: ProjectHistorySelectionHint[];
    };
  } | null = null;

  private readonly participants = new Map<string, HistoryParticipantInfo>();
  private activeBarrier: ActiveBarrierState | null = null;
  private barrierReleasePromise: Promise<void> | null = null;
  private notifyBarrierReleased: (() => void) | null = null;
  private barrierExecutionQueue: Promise<unknown> = Promise.resolve();
  /** Serializes every asynchronous mutation, including direct adapters. */
  private orderedMutationQueue: Promise<void> = Promise.resolve();
  private orderedMutationPending = 0;
  private readonly queuedParticipantCommits = new Map<
    ProjectHistoryCommitRequest,
    (barrierId?: string) => Promise<ProjectHistoryResponse>
  >();

  constructor(dependencies: ProjectHistoryDependencies) {
    this.session = dependencies.session;
    this.captureSnapshot = dependencies.captureSnapshot;
    this.publishUpdated = dependencies.publishUpdated;
    this.retainedEntryLimit = dependencies.retainedEntryLimit ?? DEFAULT_RETAINED_ENTRY_LIMIT;
    this.retainedBytesLimit = dependencies.retainedBytesLimit ?? DEFAULT_RETAINED_BYTES_LIMIT;
    this.broadcastPrepareBoundary = dependencies.broadcastPrepareBoundary;
    this.broadcastReleaseBoundary = dependencies.broadcastReleaseBoundary;
    this.barrierTimeoutMs = dependencies.barrierTimeoutMs ?? 5000;
    this.reconciliation = dependencies.reconciliation;
    this.isParticipantActive = dependencies.isParticipantActive;
  }

  private enqueueOrderedMutation<T>(operation: () => Promise<T> | T): Promise<T> {
    const previous = this.orderedMutationQueue;
    const startsImmediately = this.orderedMutationPending === 0;
    let release!: () => void;
    this.orderedMutationQueue = new Promise<void>((resolve) => {
      release = resolve;
    });
    this.orderedMutationPending += 1;

    let run: Promise<T>;
    if (startsImmediately) {
      try {
        run = Promise.resolve(operation());
      } catch (error) {
        run = Promise.reject(error);
      }
    } else {
      run = previous.catch(() => undefined).then(operation);
    }
    return run.finally(() => {
      this.orderedMutationPending = Math.max(0, this.orderedMutationPending - 1);
      release();
    });
  }

  private capturePublishedSnapshot(context: ProjectHistorySnapshotCaptureContext): unknown {
    return this.captureSnapshot?.(context) ?? null;
  }

  getCursor(): number {
    return this.cursor;
  }

  getEntries(): readonly HistoryEntry[] {
    return this.entries;
  }

  getSavedStateId(): string | null {
    return this.savedStateId;
  }

  setSavedStateId(stateId: string | null): void {
    this.savedStateId = stateId;
  }

  checkpointSave(savedStateId?: string): void {
    this.closeGroup();
    const current = this.session.read();
    this.savedStateId = savedStateId ?? current.stateId;
  }

  markClean(): void {
    this.checkpointSave();
  }

  isDirty(): boolean {
    const current = this.session.read();
    if (!current.data) return false;
    return current.stateId !== this.savedStateId;
  }

  /**
   * Authoritative save state for the active project (spec 109): read-only,
   * constant-time, and derived from the session facts plus the save
   * checkpoint. Never mutates history, the session, or the checkpoint.
   */
  getSaveState(): ProjectSaveState {
    const current = this.session.read();
    if (!current.data) return 'none';
    if (!current.filePath) return 'unsaved';
    return current.stateId === this.savedStateId ? 'saved' : 'modified';
  }

  clear(): void {
    this.entries = [];
    this.cursor = 0;
    this.activeGroup = null;
    this.activeCheckpoint = null;
    this.receiptCache.clear();
    this.receiptFingerprints.clear();
    this.pendingOversizeProposal = null;
    this.pendingDirectOversizeProposal = null;
  }

  closeGroup(): void {
    this.activeGroup = null;
    this.activeCheckpoint = null;
  }

  private getRetainedBytesWithCheckpoint(
    candidateExtraBytes = 0,
    includeCheckpoint = true,
    includeOrchestra = true,
  ): number {
    const retained = new Set(this.entries);
    if (includeCheckpoint && this.activeCheckpoint) {
      for (const entry of this.activeCheckpoint.redoEntries) retained.add(entry);
      for (const entry of this.activeCheckpoint.evictedEntries) retained.add(entry);
    }
    let bytes = 0;
    for (const entry of retained) bytes += entry.retainedBytes;
    if (includeOrchestra) bytes += this.getOrchestraHistoryBytes(Array.from(retained));
    return bytes + candidateExtraBytes;
  }

  private getOrchestraHistoryBytes(entries: readonly HistoryEntry[]): number {
    return (
      this.reconciliation?.getLiveOrchestraHistoryBytes?.(entries.map((entry) => entry.entryId)) ??
      0
    );
  }

  private async finalizeNetZero(
    request: ProjectHistoryCommitRequest,
    documentId: string,
    gestureIdToDrain?: string,
  ): Promise<ProjectHistoryResponse> {
    if (!this.activeCheckpoint) {
      const snap = this.session.read();
      return {
        status: 'unchanged',
        operationId: request.operationId,
        documentId,
        revision: snap.revision,
        stateId: snap.stateId ?? '',
        isDirty: this.isDirty(),
        history: this.read(),
        receipt: {
          revision: snap.revision,
          sessionId: snap.sessionId,
          changed: false,
          patchChanged: [],
          patchAccepted: [],
          documentId,
          stateId: snap.stateId ?? '',
        },
      };
    }

    let entry: HistoryEntry | undefined;
    if (this.activeCheckpoint.activeEntryId) {
      const idx = this.entries.findIndex((e) => e.entryId === this.activeCheckpoint!.activeEntryId);
      if (idx !== -1) {
        entry = this.entries.splice(idx, 1)[0];
      }
    }
    this.entries.unshift(...this.activeCheckpoint.evictedEntries);
    this.entries.push(...this.activeCheckpoint.redoEntries);
    this.cursor = this.activeCheckpoint.baseCursor;
    this.savedStateId = this.activeCheckpoint.savedStateId;

    if (entry)
      restoreHistoryRecord(
        this.session,
        entry.record,
        'before',
        this.activeCheckpoint.beforeStateId,
      );

    if (this.reconciliation && gestureIdToDrain) {
      await this.reconciliation.drainPreviews(gestureIdToDrain);
    }

    this.activeGroup = null;
    this.activeCheckpoint = null;

    const updatedSnap = this.session.read();
    const projection = this.read();
    const publishedIsDirty = this.isDirty();
    const rollbackTargets = entry?.changedTargets;

    const publishedSnapshot = this.capturePublishedSnapshot({
      reason: 'rollback',
      operationId: request.operationId,
      originContextId: request.origin?.contextId,
      changedTargets: rollbackTargets,
    });

    const inversePatches =
      entry?.inversePatches ??
      (entry?.record.kind === 'values'
        ? scalarRecordsToInversePatches(entry.record.records)
        : [{ orchestra: { type: 'structuralChange' } as never }]);
    const reconciliationPromise = this.reconciliation?.reconcileCommit({
      orchestraHistory: this.orchestraHistoryTransition('rollback', entry, inversePatches),
      documentId: updatedSnap.documentId!,
      revision: updatedSnap.revision,
      patches: inversePatches,
      gestureId: gestureIdToDrain,
    });

    const updatedEvent: ProjectDocumentUpdatedEvent = {
      documentId: updatedSnap.documentId!,
      sessionId: updatedSnap.sessionId,
      revision: updatedSnap.revision,
      stateId: updatedSnap.stateId!,
      isDirty: publishedIsDirty,
      history: projection,
      acceptedOperationIds: [request.operationId],
      sourceSequence: request.contextSequence,
      snapshot: publishedSnapshot,
      originViewId: request.origin?.viewId,
      originContextId: request.origin?.contextId,
    };
    await this.publishUpdated?.(updatedEvent);
    await reconciliationPromise;

    const resp: ProjectHistoryUnchangedResponse = {
      status: 'unchanged',
      operationId: request.operationId,
      documentId: updatedSnap.documentId ?? documentId,
      revision: updatedSnap.revision,
      stateId: updatedSnap.stateId ?? '',
      isDirty: publishedIsDirty,
      history: projection,
      receipt: {
        revision: updatedSnap.revision,
        sessionId: updatedSnap.sessionId,
        changed: false,
        patchChanged: [],
        patchAccepted: [],
        documentId: updatedSnap.documentId ?? documentId,
        stateId: updatedSnap.stateId ?? '',
      },
    };
    this.cacheReceipt(request.operationId, resp);
    return resp;
  }

  read(request?: ProjectHistoryReadRequest): ProjectHistoryStateProjection {
    const current = this.session.read();
    const canUndo = this.cursor > 0;
    const canRedo = this.cursor < this.entries.length;
    const undoEntry = canUndo ? this.entries[this.cursor - 1] : undefined;
    const redoEntry = canRedo ? this.entries[this.cursor] : undefined;

    const retainedBytes = this.getRetainedBytesWithCheckpoint();

    return {
      canUndo,
      canRedo,
      undoLabel: undoEntry ? undoEntry.label : null,
      redoLabel: redoEntry ? redoEntry.label : null,
      cursor: this.cursor,
      length: this.entries.length,
      retainedBytes,
      savedStateId: this.savedStateId,
      stateId: current.stateId ?? '',
      revision: current.revision,
      limitBytes: this.retainedBytesLimit,
      maxEntries: this.retainedEntryLimit,
      retentionStatus:
        this.entries.length === 0
          ? 'empty'
          : this.entries.length >= this.retainedEntryLimit
            ? 'at-entry-limit'
            : retainedBytes >= this.retainedBytesLimit
              ? 'at-byte-limit'
              : 'within-limit',
    };
  }

  /**
   * Serializable per-entry projection for read-only history views (spec 106).
   * Excludes mementos, patches, and origin metadata; order matches
   * getEntries() (oldest-first) so renderers only derive display order.
   */
  readEntries(request?: ProjectHistoryReadRequest): ProjectHistoryEntriesSnapshot {
    const current = this.session.read();
    return {
      documentId: request?.documentId ?? current.documentId ?? '',
      revision: current.revision,
      cursor: this.cursor,
      entries: this.entries.map((entry) => ({
        entryId: entry.entryId,
        label: entry.label,
        timestamp: entry.timestamp,
        afterStateId: entry.afterStateId,
      })),
    };
  }

  private cacheReceipt(operationId: string, response: ProjectHistoryResponse): void {
    if (this.receiptCache.size >= RECEIPT_CACHE_LIMIT) {
      const firstKey = this.receiptCache.keys().next().value;
      if (firstKey !== undefined) {
        this.receiptCache.delete(firstKey);
        this.receiptFingerprints.delete(firstKey);
      }
    }
    this.receiptCache.set(operationId, response);
  }

  /**
   * Stable identity of a commit's semantic payload. Retries reuse the same
   * operationId with an identical fingerprint; a reused operationId carrying a
   * different payload is a conflict and must be rejected, never reapplied.
   */
  private static commitFingerprint(request: ProjectHistoryCommitRequest): string {
    return JSON.stringify(request);
  }

  private createDirectReceipt(
    current: ProjectSessionSnapshot,
    changed: boolean,
    stateId = current.stateId ?? '',
    extra: Partial<ProjectDocumentCommitReceipt> = {},
  ): ProjectDocumentCommitReceipt {
    return {
      revision: current.revision,
      sessionId: current.sessionId,
      changed,
      documentId: current.documentId ?? undefined,
      stateId,
      ...extra,
    };
  }

  private orchestraHistoryTransition(
    direction: 'commit' | 'undo' | 'redo' | 'rollback',
    entry: HistoryEntry | undefined,
    patches: readonly ProjectDocumentPatch[],
  ) {
    if (!this.reconciliation?.onLiveOrchestraCommit) return undefined;
    // A cancelled gesture can resurrect both an evicted entry and the redo stack.
    const retained = [
      ...this.entries,
      ...(this.activeCheckpoint?.redoEntries ?? []),
      ...(this.activeCheckpoint?.evictedEntries ?? []),
    ];
    return {
      direction,
      sourceOnly: Boolean(entry?.orchestraSourceKeys?.length),
      structureOnly: Boolean(
        entry?.orchestraStructureOnly || this.isOrchestraStructureOnly(patches),
      ),
      entryId: entry?.entryId ?? '',
      beforeStateId: entry?.beforeStateId ?? '',
      afterStateId: entry?.afterStateId ?? '',
      ownerKeys: entry?.orchestraSourceKeys ?? [],
      retained: retained.map((e) => e.entryId),
      applied: this.entries.slice(0, this.cursor).map((e) => e.entryId),
      byteBudget: Math.max(
        0,
        this.retainedBytesLimit - this.getRetainedBytesWithCheckpoint(0, true, false),
      ),
    };
  }

  private isOrchestraStructureOnly(patches: readonly ProjectDocumentPatch[]): boolean {
    if (patches.length !== 1 || Object.keys(patches[0]!).length !== 1) return false;
    const { orchestra, score } = patches[0]!;
    switch (orchestra?.type) {
      case 'addInstrument':
      case 'removeAssignment':
      case 'duplicateAssignment':
      case 'pasteInstrument':
      case 'updateAssignment':
      case 'replaceInstrument':
      case 'convertGenericToBsb':
        return true;
    }
    return (
      score?.type === 'createTrackInstrument' ||
      score?.type === 'replaceTrackInstrument' ||
      score?.type === 'clearTrackInstrument'
    );
  }

  private orchestraSourceKeys(
    data: BlueData | null,
    patches: readonly ProjectDocumentPatch[] | undefined,
  ): string[] | undefined {
    if (!data || !this.reconciliation?.onLiveOrchestraCommit || !patches?.length) return;
    const keys: string[] = [];
    for (const patch of patches) {
      if (Object.keys(patch).length !== 1) return;
      const edit =
        patch.orchestra?.type === 'updateInstrument'
          ? patch.orchestra
          : patch.score?.type === 'updateTrackInstrument'
            ? patch.score
            : undefined;
      if (
        !edit ||
        Object.keys(edit.patch).length !== 1 ||
        (edit.patch.text === undefined && edit.patch.instrumentText === undefined)
      )
        return;
      if (edit.type === 'updateInstrument') {
        const assignment = data
          .getArrangement()
          .getArrangement()
          .find((a) => a.arrangementId === edit.assignmentId);
        if (!assignment) return;
        keys.push(getLiveOrchestraAssignmentKey(assignment));
      } else {
        const group = Array.from(data.getScore()).find(
          (g) => g instanceof TrackLayerGroup && g.getUniqueId() === edit.track.rootGroupId,
        );
        if (!(group instanceof TrackLayerGroup)) return;
        const track = group.find((t) => t.getUniqueId() === edit.track.trackId);
        if (!track) return;
        keys.push(getLiveOrchestraTrackKey(group, track));
      }
    }
    return keys;
  }

  private mixerHistoryTransition(
    patches: readonly ProjectDocumentPatch[],
    beforeStateId: string | null,
    afterStateId: string | null,
    replay = false,
  ): MixerHistoryTransition | undefined {
    if (!beforeStateId || !afterStateId || !patches.some(isMixerTopologyRuntimePatch))
      return undefined;
    return {
      beforeStateId,
      afterStateId,
      retainedStateIds: this.entries.flatMap((entry) => [entry.beforeStateId, entry.afterStateId]),
      replay,
    };
  }

  private runIdempotentOperation(
    kind: 'commit' | 'undo' | 'redo',
    operationId: string,
    documentId: string,
    payload: string,
    operation: () => Promise<ProjectHistoryResponse>,
  ): Promise<ProjectHistoryResponse> {
    const fingerprint = payloadFingerprint(payload);
    const knownFingerprint = this.receiptFingerprints.get(operationId);
    if (knownFingerprint !== undefined && knownFingerprint !== fingerprint) {
      return Promise.resolve({
        status: 'invalid',
        operationId,
        documentId,
        reason: `Conflicting reuse of operationId ${operationId}: ${kind} payload differs from the already-processed submission`,
      });
    }

    const cached = this.receiptCache.get(operationId);
    if (cached) return Promise.resolve(cached);

    const inFlight = this.inFlightOperations.get(operationId);
    if (inFlight) {
      return inFlight.fingerprint === fingerprint
        ? inFlight.promise
        : Promise.resolve({
            status: 'invalid',
            operationId,
            documentId,
            reason: `Conflicting reuse of operationId ${operationId}: ${kind} payload differs from the in-flight submission`,
          });
    }

    this.receiptFingerprints.set(operationId, fingerprint);
    let operationPromise: Promise<ProjectHistoryResponse>;
    try {
      operationPromise = operation();
    } catch (error) {
      operationPromise = Promise.reject(error);
    }
    const promise = operationPromise.then((response) => {
      // Individual execution paths cache their richer responses as they
      // settle. Cache every remaining response here as well so an oversize,
      // unchanged, or otherwise early return is still idempotent after the
      // in-flight promise has completed.
      if (!this.receiptCache.has(operationId)) {
        this.cacheReceipt(operationId, response);
      }
      return response;
    });
    this.inFlightOperations.set(operationId, { fingerprint, promise });
    const cleanup = (): void => {
      const current = this.inFlightOperations.get(operationId);
      if (current?.promise === promise) this.inFlightOperations.delete(operationId);
    };
    void promise.then(cleanup, cleanup);
    return promise;
  }

  private enforceLimits(): void {
    let totalBytes = 0;
    for (const e of this.entries) {
      totalBytes += e.retainedBytes;
    }

    while (
      this.entries.length > 0 &&
      (this.entries.length > this.retainedEntryLimit ||
        totalBytes + this.getOrchestraHistoryBytes(this.entries) > this.retainedBytesLimit)
    ) {
      const evicted = this.entries.shift()!;
      totalBytes -= evicted.retainedBytes;
      if (this.activeCheckpoint) {
        this.activeCheckpoint.evictedEntries.push(evicted);
      }
      this.cursor = Math.max(0, this.cursor - 1);
    }
  }

  getActiveBarrier(): PrepareHistoryBoundaryEvent | null {
    if (!this.activeBarrier) return null;
    return {
      barrierId: this.activeBarrier.barrierId,
      reason: this.activeBarrier.reason,
    };
  }

  getParticipants(): readonly HistoryParticipantInfo[] {
    return Array.from(this.participants.values());
  }

  registerParticipant(
    request: RegisterHistoryParticipantRequest,
  ): RegisterHistoryParticipantResponse {
    const current = this.session.read();
    if (!current.data || !current.documentId) {
      return { ok: false, reason: 'No active project document in session' };
    }
    if (current.documentId !== request.documentId) {
      return {
        ok: false,
        reason: 'History participant document does not match the active project',
      };
    }
    if (request.acceptedRevision > current.revision) {
      return {
        ok: false,
        reason: 'History participant revision is ahead of the active document',
      };
    }

    const existing = this.participants.get(request.contextId);
    if (existing?.documentId === request.documentId) {
      // Registration is idempotent for a live context. Preserve its sequence
      // high-watermark so a repeated registration cannot replay old work.
      existing.acceptedRevision = Math.max(existing.acceptedRevision, request.acceptedRevision);
    } else {
      this.participants.set(request.contextId, {
        contextId: request.contextId,
        documentId: request.documentId,
        acceptedRevision: request.acceptedRevision,
        lastSequence: 0,
      });
    }

    if (this.activeBarrier) {
      this.activeBarrier.pendingContextIds.add(request.contextId);
      return {
        ok: true,
        activeBarrier: {
          barrierId: this.activeBarrier.barrierId,
          reason: this.activeBarrier.reason,
        },
      };
    }

    return { ok: true };
  }

  unregisterParticipant(request: UnregisterHistoryParticipantRequest): void {
    this.participants.delete(request.contextId);
    if (this.activeBarrier) {
      this.activeBarrier.pendingContextIds.delete(request.contextId);
      if (this.activeBarrier.pendingContextIds.size === 0) {
        this.activeBarrier.resolve({ ok: true });
      }
    }
  }

  private recordBoundaryCommandSequence(
    request: ProjectHistoryUndoRequest | ProjectHistoryRedoRequest,
  ): void {
    const contextId = request.origin?.contextId;
    if (!contextId) return;
    const participant = this.participants.get(contextId);
    if (!participant) return;
    participant.lastSequence = Math.max(participant.lastSequence, request.contextSequence);
  }

  acknowledgeBoundary(ack: PrepareHistoryBoundaryAck): ProjectHistoryControlResponse {
    const participant = this.participants.get(ack.contextId);
    if (!participant) {
      return { ok: false, reason: 'Unknown history participant context' };
    }

    if (!this.activeBarrier || this.activeBarrier.barrierId !== ack.barrierId) {
      return { ok: false, reason: 'History boundary is not active' };
    }

    const current = this.session.read();
    if (participant.documentId !== current.documentId) {
      const reason = 'History participant document is no longer active';
      this.activeBarrier.resolve({ ok: false, reason });
      return { ok: false, reason };
    }
    if (ack.lastAcknowledgedRevision > current.revision) {
      const reason = 'History boundary revision is ahead of the active document';
      this.activeBarrier.resolve({ ok: false, reason });
      return { ok: false, reason };
    }
    const sequenceAtBoundary = this.activeBarrier.participantSequences.get(ack.contextId) ?? 0;
    if (ack.lastAcknowledgedSequence < sequenceAtBoundary) {
      const reason = 'History boundary acknowledgement sequence is stale';
      this.activeBarrier.resolve({ ok: false, reason });
      return { ok: false, reason };
    }
    // The boundary command itself is allocated a context sequence before its
    // prefix is drained. Permit that one in-flight sequence, while still
    // rejecting acknowledgements that claim multiple unsubmitted operations.
    if (ack.lastAcknowledgedSequence > participant.lastSequence + 1) {
      const reason = 'History boundary acknowledgement sequence is ahead of submitted work';
      this.activeBarrier.resolve({ ok: false, reason });
      return { ok: false, reason };
    }

    if (ack.outstandingPrefixCount > 0) {
      const reason = 'History participant still has outstanding prefix edits';
      this.activeBarrier.resolve({ ok: false, reason });
      return { ok: false, reason };
    }
    if ((ack.failedPrefixCount ?? 0) > 0 || (ack.unresolvedPrefixCount ?? 0) > 0) {
      const reason = 'History participant reported failed or unresolved prefix edits';
      this.activeBarrier.resolve({ ok: false, reason });
      return { ok: false, reason };
    }

    participant.lastSequence = Math.max(participant.lastSequence, ack.lastAcknowledgedSequence);
    participant.acceptedRevision = Math.max(
      participant.acceptedRevision,
      ack.lastAcknowledgedRevision,
    );

    this.activeBarrier.pendingContextIds.delete(ack.contextId);
    if (this.activeBarrier.pendingContextIds.size === 0) {
      this.activeBarrier.resolve({ ok: true });
    }
    return { ok: true };
  }

  cancelOversizeProposal(request: CancelOversizeProposalRequest): ProjectHistoryControlResponse {
    if (this.pendingOversizeProposal?.token === request.proposalToken) {
      this.pendingOversizeProposal = null;
      return { ok: true };
    }
    if (this.pendingDirectOversizeProposal?.token === request.proposalToken) {
      this.pendingDirectOversizeProposal = null;
      return { ok: true };
    }
    return { ok: false, reason: 'Oversize proposal token is invalid or already consumed' };
  }

  abortBoundary(barrierId: string, reason = 'Settlement barrier aborted'): void {
    if (this.activeBarrier && this.activeBarrier.barrierId === barrierId) {
      this.activeBarrier.resolve({ ok: false, reason });
    }
  }

  private async waitForBarrierToRelease(): Promise<void> {
    while (this.barrierReleasePromise) {
      await this.barrierReleasePromise;
    }
  }

  private initBarrierReleasePromise(): void {
    this.barrierReleasePromise = new Promise<void>((resolve) => {
      this.notifyBarrierReleased = () => {
        this.barrierReleasePromise = null;
        this.notifyBarrierReleased = null;
        resolve();
      };
    });
  }

  async settleBoundary(reason: ProjectHistoryBarrierReason): Promise<boolean> {
    return this.runSettlementBarrier(reason, async () => true);
  }

  async runSettlementBarrier<T>(
    reason: ProjectHistoryBarrierReason,
    action: () => Promise<T>,
  ): Promise<T> {
    const previousQueue = this.barrierExecutionQueue;
    let runResolve!: (val: unknown) => void;
    this.barrierExecutionQueue = new Promise((resolve) => {
      runResolve = resolve;
    });

    try {
      await previousQueue;
    } catch {
      // Ignore errors from previous barrier runs in the FIFO queue
    }

    try {
      const barrierId = `barrier-${randomUUID()}`;

      // Participants fence transitions for the document they registered
      // against. Renderers never unregister, so after a close or replacement
      // their stale registrations would fence every later barrier waiting for
      // an acknowledgement that can never arrive (spec 109 smoke regression).
      // Drop registrations whose document identity is gone before collecting
      // the contexts to wait on.
      const currentDocumentId = this.session.read().documentId;
      for (const [contextId, info] of this.participants) {
        if (info.documentId !== currentDocumentId) {
          this.participants.delete(contextId);
        } else if (this.isParticipantActive && !this.isParticipantActive(contextId)) {
          this.participants.delete(contextId);
        }
      }

      const contexts = Array.from(this.participants.keys());

      this.closeGroup();
      this.initBarrierReleasePromise();

      if (contexts.length > 0) {
        let resolveBarrier!: (result: { ok: boolean; reason?: string }) => void;
        const barrierPromise = new Promise<{ ok: boolean; reason?: string }>((resolve) => {
          resolveBarrier = resolve;
        });

        const timeoutHandle = setTimeout(() => {
          if (this.activeBarrier?.barrierId === barrierId) {
            const pending = Array.from(this.activeBarrier.pendingContextIds);
            resolveBarrier({
              ok: false,
              reason: `Settlement barrier timed out after ${this.barrierTimeoutMs}ms (pending contexts: ${pending.join(', ')})`,
            });
          }
        }, this.barrierTimeoutMs);

        this.activeBarrier = {
          barrierId,
          reason,
          pendingContextIds: new Set(contexts),
          participantSequences: new Map(
            contexts.map((contextId) => [
              contextId,
              this.participants.get(contextId)?.lastSequence ?? 0,
            ]),
          ),
          resolve: resolveBarrier,
          timeoutHandle,
        };

        // A participant may already be awaiting a submission queued behind
        // this command. Include it in the prefix before asking it to drain.
        for (const [request, run] of this.queuedParticipantCommits) {
          if (this.isPendingParticipantCommit(request)) void run(barrierId);
        }

        const prepEvt: PrepareHistoryBoundaryEvent = { barrierId, reason };
        try {
          await this.broadcastPrepareBoundary?.(prepEvt);
        } catch (err) {
          console.error('Error broadcasting prepare boundary:', err);
        }

        const barrierResult = await barrierPromise;
        clearTimeout(timeoutHandle);

        if (!barrierResult.ok) {
          this.activeBarrier = null;
          this.notifyBarrierReleased?.();
          const releaseEvt: ReleaseHistoryBoundaryEvent = {
            barrierId,
            status: 'aborted',
            reason: barrierResult.reason,
          };
          try {
            await this.broadcastReleaseBoundary?.(releaseEvt);
          } catch (err) {
            console.error('Error broadcasting aborted release boundary:', err);
          }
          throw new Error(barrierResult.reason ?? 'Settlement barrier aborted');
        }
      }

      let result: T;
      try {
        result = await action();
      } finally {
        this.activeBarrier = null;
        this.notifyBarrierReleased?.();
        const releaseEvt: ReleaseHistoryBoundaryEvent = {
          barrierId,
          status: 'ready',
        };
        try {
          await this.broadcastReleaseBoundary?.(releaseEvt);
        } catch (err) {
          console.error('Error broadcasting ready release boundary:', err);
        }
      }

      return result;
    } finally {
      runResolve(undefined);
    }
  }

  commit(request: ProjectHistoryCommitRequest): Promise<ProjectHistoryResponse> {
    const fingerprint = ProjectHistory.commitFingerprint(request);
    const isActiveBarrierPrefix =
      request.barrierId !== undefined && request.barrierId === this.activeBarrier?.barrierId;
    return this.runIdempotentOperation(
      'commit',
      request.operationId,
      request.documentId,
      fingerprint,
      () => {
        if (isActiveBarrierPrefix || this.isPendingParticipantCommit(request)) {
          return this.commitInternal({ ...request, barrierId: this.activeBarrier!.barrierId });
        }
        return new Promise<ProjectHistoryResponse>((resolve, reject) => {
          let execution: Promise<ProjectHistoryResponse> | undefined;
          const run = (barrierId?: string): Promise<ProjectHistoryResponse> => {
            if (!execution) {
              this.queuedParticipantCommits.delete(request);
              execution = this.commitInternal(barrierId ? { ...request, barrierId } : request);
              // Resolve the submission when its prefix finishes, not when its
              // original queue slot is reached after the boundary command.
              void execution.then(resolve, reject);
            }
            return execution;
          };
          this.queuedParticipantCommits.set(request, run);
          void this.enqueueOrderedMutation(() => run()).catch(reject);
        });
      },
    );
  }

  commitGuarded(
    request: Omit<ProjectHistoryCommitRequest, 'preconditions' | 'proposalToken'>,
    guard: ProjectHistoryTrustedGuard,
  ): Promise<ProjectHistoryGuardedResponse> {
    return this.enqueueOrderedMutation(async () => {
      if (this.participants.size > 0) {
        try {
          await this.settleBoundary('save');
        } catch (err) {
          const current = this.session.read();
          return {
            status: 'failed',
            operationId: request.operationId,
            documentId: current.documentId ?? request.documentId,
            error: err instanceof Error ? err.message : String(err),
          };
        }
      }
      return this.commitInternal(request, guard);
    });
  }

  private isPendingParticipantCommit(request: ProjectHistoryCommitRequest): boolean {
    const contextId = request.origin?.contextId;
    // Until this context acknowledges prepare, its untagged arrivals were
    // submitted before it paused. After acknowledgement, ordinary writes wait.
    return (
      request.barrierId === undefined &&
      contextId !== undefined &&
      this.activeBarrier?.pendingContextIds.has(contextId) === true
    );
  }

  private commitInternal(request: ProjectHistoryCommitRequest): Promise<ProjectHistoryResponse>;
  private commitInternal(
    request: ProjectHistoryCommitRequest,
    guard: ProjectHistoryTrustedGuard,
  ): Promise<ProjectHistoryGuardedResponse>;
  private async commitInternal(
    request: ProjectHistoryCommitRequest,
    guard?: ProjectHistoryTrustedGuard,
  ): Promise<ProjectHistoryGuardedResponse> {
    const isPrefix = this.activeBarrier && request.barrierId === this.activeBarrier.barrierId;
    if (this.barrierReleasePromise && !isPrefix) {
      await this.waitForBarrierToRelease();
    }

    const current = this.session.read();

    if (guard) {
      const auth = guard.authorizeBeforeCommit();
      if (!auth.ok) {
        return {
          status: 'denied',
          operationId: request.operationId,
          documentId: current.documentId ?? request.documentId,
          code: auth.code,
          reason: auth.reason,
        };
      }
    }

    if (!current.data || !current.documentId) {
      const resp: ProjectHistoryInvalidResponse = {
        status: 'invalid',
        operationId: request.operationId,
        documentId: request.documentId,
        reason: 'No active project document in session',
      };
      if (!guard) this.cacheReceipt(request.operationId, resp);
      return resp;
    }

    if (guard) {
      if (
        current.documentId !== guard.expectedDocumentId ||
        current.revision !== guard.expectedRevision ||
        current.stateId !== guard.expectedStateId
      ) {
        return {
          status: 'stale',
          operationId: request.operationId,
          documentId: request.documentId,
          currentRevision: current.revision,
          currentStateId: current.stateId ?? '',
          reason: `Receipt mismatch (expected ${guard.expectedDocumentId}@${guard.expectedRevision}:${guard.expectedStateId}, current ${current.documentId}@${current.revision}:${current.stateId ?? ''})`,
        };
      }
    }

    // Document lifetime mismatch
    if (request.documentId !== current.documentId) {
      const resp: ProjectHistoryStaleResponse = {
        status: 'stale',
        operationId: request.operationId,
        documentId: request.documentId,
        currentRevision: current.revision,
        currentStateId: current.stateId ?? '',
        reason: `Document ID mismatch (expected ${request.documentId}, current ${current.documentId})`,
      };
      this.cacheReceipt(request.operationId, resp);
      return resp;
    }

    const participant = request.origin?.contextId
      ? this.participants.get(request.origin.contextId)
      : undefined;

    const gestureKey = JSON.stringify([
      request.documentId,
      request.origin?.contextId,
      request.gestureId,
    ]);
    if (request.gestureId && !request.proposalToken && this.rejectedGestures.has(gestureKey)) {
      return {
        status: 'invalid',
        operationId: request.operationId,
        documentId: current.documentId,
        reason: 'Gesture was rolled back after exceeding the history limit',
      };
    }

    // Monotonic sequence high-watermark check per context
    if (participant && request.contextSequence < participant.lastSequence) {
      const resp: ProjectHistoryUnchangedResponse = {
        status: 'unchanged',
        operationId: request.operationId,
        documentId: current.documentId,
        revision: current.revision,
        stateId: current.stateId ?? '',
        isDirty: this.isDirty(),
        history: this.read(),
      };
      return resp;
    }

    // Revision mismatch with bounded stale retry
    if (request.expectedRevision !== current.revision) {
      const canRetry =
        !request.patches?.some((patch) => patch.clips !== undefined) &&
        request.preconditions &&
        request.preconditions.length > 0 &&
        validatePreconditions(current.data, request.preconditions).valid;

      if (!canRetry) {
        const resp: ProjectHistoryStaleResponse = {
          status: 'stale',
          operationId: request.operationId,
          documentId: request.documentId,
          currentRevision: current.revision,
          currentStateId: current.stateId ?? '',
          reason: `Revision mismatch (expected ${request.expectedRevision}, current ${current.revision})`,
        };
        this.cacheReceipt(request.operationId, resp);
        return resp;
      }
    }

    if (participant) {
      participant.lastSequence = Math.max(participant.lastSequence, request.contextSequence);
    }

    // Handle gesture cancellation
    if (request.phase === 'cancel') {
      const isMatchingGroup = matchesActiveGroup(this.activeGroup, request);

      if (isMatchingGroup) {
        let entry: HistoryEntry | undefined;
        if (this.activeCheckpoint?.activeEntryId) {
          const idx = this.entries.findIndex(
            (e) => e.entryId === this.activeCheckpoint!.activeEntryId,
          );
          if (idx !== -1) {
            entry = this.entries.splice(idx, 1)[0];
          }
        } else if (this.cursor > 0 && this.cursor === this.entries.length) {
          entry = this.entries.pop();
          this.cursor--;
        }

        const gestureIdToDrain = request.gestureId ?? this.activeGroup?.gestureId;
        if (this.reconciliation && gestureIdToDrain) {
          await this.reconciliation.drainPreviews(gestureIdToDrain);
        }

        if (this.activeCheckpoint) {
          this.entries.unshift(...this.activeCheckpoint.evictedEntries);
          this.entries.push(...this.activeCheckpoint.redoEntries);
          this.cursor = this.activeCheckpoint.baseCursor;
          this.savedStateId = this.activeCheckpoint.savedStateId;

          if (entry)
            restoreHistoryRecord(
              this.session,
              entry.record,
              'before',
              this.activeCheckpoint.beforeStateId,
            );
        } else if (entry) {
          restoreHistoryRecord(this.session, entry.record, 'before', entry.beforeStateId);
        }

        this.activeGroup = null;
        this.activeCheckpoint = null;

        const updatedSnap = this.session.read();
        const projection = this.read();
        const publishedIsDirty = this.isDirty();
        const rollbackTargets = entry?.changedTargets;
        const publishedSnapshot = this.capturePublishedSnapshot({
          reason: 'rollback',
          operationId: request.operationId,
          originContextId: request.origin?.contextId,
          changedTargets: rollbackTargets,
        });

        const inversePatches =
          entry?.inversePatches ??
          (entry?.record.kind === 'values'
            ? scalarRecordsToInversePatches(entry.record.records)
            : [{ orchestra: { type: 'structuralChange' } as never }]);

        const reconciliationPromise = this.reconciliation
          ? this.reconciliation.reconcileCommit({
              orchestraHistory: this.orchestraHistoryTransition('rollback', entry, inversePatches),
              documentId: updatedSnap.documentId!,
              revision: updatedSnap.revision,
              patches: inversePatches,
              gestureId: gestureIdToDrain,
            })
          : undefined;

        const updatedEvent: ProjectDocumentUpdatedEvent = {
          documentId: updatedSnap.documentId!,
          sessionId: updatedSnap.sessionId,
          revision: updatedSnap.revision,
          stateId: updatedSnap.stateId!,
          isDirty: publishedIsDirty,
          history: projection,
          acceptedOperationIds: [request.operationId],
          sourceSequence: request.contextSequence,
          snapshot: publishedSnapshot,
          originViewId: request.origin?.viewId,
          originContextId: request.origin?.contextId,
        };
        await this.publishUpdated?.(updatedEvent);
        const runtimeOutcomes = reconciliationPromise ? await reconciliationPromise : undefined;

        const resp: ProjectHistoryCommittedResponse = {
          status: 'committed',
          operationId: request.operationId,
          documentId: updatedSnap.documentId!,
          revision: updatedSnap.revision,
          stateId: updatedSnap.stateId!,
          isDirty: publishedIsDirty,
          history: projection,
          runtimeOutcomes,
          receipt: {
            revision: updatedSnap.revision,
            sessionId: updatedSnap.sessionId,
            changed: true,
            patchChanged: [],
            patchAccepted: [],
            documentId: updatedSnap.documentId!,
            stateId: updatedSnap.stateId!,
          },
        };
        this.cacheReceipt(request.operationId, resp);
        return resp;
      } else {
        // Obsolete or unmatched cancel must not close active group or rollback unrelated work
        const resp: ProjectHistoryUnchangedResponse = {
          status: 'unchanged',
          operationId: request.operationId,
          documentId: current.documentId,
          revision: current.revision,
          stateId: current.stateId ?? '',
          isDirty: this.isDirty(),
          history: this.read(),
          receipt: {
            revision: current.revision,
            sessionId: current.sessionId,
            changed: false,
            patchChanged: [],
            patchAccepted: [],
            documentId: current.documentId,
            stateId: current.stateId ?? '',
          },
        };
        this.cacheReceipt(request.operationId, resp);
        return resp;
      }
    }

    // Explicit gestures close on end or another action; only implicit field edits time out.
    const now = Date.now();
    const canGroup =
      request.phase !== 'begin' &&
      request.phase !== 'single' &&
      this.activeGroup !== null &&
      this.cursor > 0 &&
      ((request.gestureId !== undefined && this.activeGroup.gestureId === request.gestureId) ||
        (request.fieldId !== undefined &&
          now - this.activeGroup.lastTimestamp <= GESTURE_GROUPING_TIMEOUT_MS &&
          this.activeGroup.fieldId === request.fieldId &&
          (request.origin?.contextId === undefined ||
            this.activeGroup.sourceContextId === undefined ||
            this.activeGroup.sourceContextId === request.origin.contextId)));

    const isLiveGesture = request.phase === 'begin' || request.phase === 'update';

    const beforeStateId = current.stateId ?? `state-${randomUUID()}`;
    let baselineBaseCursor = this.cursor;
    let baselineRedoEntries: readonly HistoryEntry[] = [];
    let baselineBeforeStateId = beforeStateId;
    let baselineWasDirty = this.isDirty();
    let baselineSavedStateId = this.savedStateId;

    if (isLiveGesture && !canGroup) {
      baselineRedoEntries = this.entries.slice(this.cursor);
    }

    // Prepare transaction
    const placementIds: string[] = [];
    const prep = prepareTransaction(current.data, request.patches ?? [], {
      preconditions: request.preconditions,
      context: {
        projectSessionId: current.sessionId,
        projectRevision: current.revision,
        recordPlacementId: (id) => placementIds.push(id),
        relocateClipMedia: (copy, destination) => {
          const base = clipMediaBasePath(current);
          const from = destination === 'clips' ? current.filePath : base;
          const to = destination === 'clips' ? base : current.filePath;
          visitClipItemMedia(copy, (file, setPath) =>
            setPath(relocateClipMediaPath(file, from, to)),
          );
        },
      },
    });

    if (prep.status === 'stale') {
      const resp: ProjectHistoryStaleResponse = {
        status: 'stale',
        operationId: request.operationId,
        documentId: current.documentId,
        currentRevision: current.revision,
        currentStateId: current.stateId ?? '',
        reason: prep.reason,
      };
      this.cacheReceipt(request.operationId, resp);
      return resp;
    }

    if (prep.status === 'invalid') {
      const resp: ProjectHistoryInvalidResponse = {
        status: 'invalid',
        operationId: request.operationId,
        documentId: current.documentId,
        reason: prep.reason,
      };
      this.cacheReceipt(request.operationId, resp);
      return resp;
    }

    const { transaction } = prep;

    // Unchanged / empty transaction
    if (transaction.kind === 'empty' || !transaction.changed) {
      if (request.phase === 'end') {
        const isMatchingGroup = matchesActiveGroup(this.activeGroup, request);

        if (isMatchingGroup) {
          if (this.activeCheckpoint && isNetZeroRecord(this.entries[this.cursor - 1]?.record)) {
            return await this.finalizeNetZero(
              request,
              current.documentId,
              this.activeGroup?.gestureId,
            );
          }

          this.closeGroup();
          this.enforceLimits();

          const resp: ProjectHistoryUnchangedResponse = {
            status: 'unchanged',
            operationId: request.operationId,
            documentId: current.documentId,
            revision: current.revision,
            stateId: current.stateId ?? '',
            isDirty: this.isDirty(),
            history: this.read(),
            receipt: {
              revision: current.revision,
              sessionId: current.sessionId,
              changed: false,
              patchChanged: transaction.patchChanged
                ? [...transaction.patchChanged]
                : (request.patches?.map(() => false) ?? []),
              patchAccepted: transaction.patchAccepted
                ? [...transaction.patchAccepted]
                : (request.patches?.map(() => true) ?? []),
              documentId: current.documentId,
              stateId: current.stateId ?? '',
            },
          };
          this.cacheReceipt(request.operationId, resp);
          return resp;
        }
      }

      const resp: ProjectHistoryUnchangedResponse = {
        status: 'unchanged',
        operationId: request.operationId,
        documentId: current.documentId,
        revision: current.revision,
        stateId: current.stateId ?? '',
        isDirty: this.isDirty(),
        history: this.read(),
        receipt: {
          revision: current.revision,
          sessionId: current.sessionId,
          changed: false,
          patchChanged: transaction.patchChanged
            ? [...transaction.patchChanged]
            : (request.patches?.map(() => false) ?? []),
          patchAccepted: transaction.patchAccepted
            ? [...transaction.patchAccepted]
            : (request.patches?.map(() => true) ?? []),
          documentId: current.documentId,
          stateId: current.stateId ?? '',
        },
      };
      this.cacheReceipt(request.operationId, resp);
      return resp;
    }

    // Check oversize limit for structural transaction
    const nextStateId = `state-${randomUUID()}`;

    let historyRecord: HistoryRecord;
    if (transaction.kind === 'scalar') {
      const compressedRecords = compressScalarTextRecords(transaction.records);
      historyRecord = {
        kind: 'values',
        records: compressedRecords,
        rootFields: getProjectPatchRootFields(current.data, request.patches ?? []),
      };
    } else if (transaction.kind === 'bsb') {
      historyRecord = { kind: 'bsb', delta: transaction.delta };
    } else {
      historyRecord = {
        kind: 'structure',
        delta: transaction.delta,
      };
    }

    const shouldCompactScalarRuntimePatches =
      transaction.kind === 'scalar' && transaction.records.some(isLargeScalarTextRecord);
    const forwardPatches = request.patches ? [...request.patches] : [];
    const presetRestart = bsbPresetRestartHint(current.data, forwardPatches);
    if (presetRestart) forwardPatches.push(presetRestart);
    const rawComputedInverses =
      transaction.kind === 'scalar'
        ? scalarRecordsToInversePatches(transaction.records)
        : (computeStructuralInversePatches(current.data, request.patches) ??
          structuralRuntimeInverse(forwardPatches));
    if (presetRestart) rawComputedInverses.push(presetRestart);

    const computedInverses =
      historyRecord.kind !== 'values' || shouldCompactScalarRuntimePatches
        ? compactHistoryRuntimePatches(rawComputedInverses, 'first')
        : rawComputedInverses;

    const entryBytes = (
      record: HistoryRecord,
      forward: readonly ProjectDocumentPatch[],
      inverse: readonly ProjectDocumentPatch[],
    ): number =>
      estimateEntryBytes(record) +
      JSON.stringify({
        forward,
        inverse,
        label: request.label,
        origin: request.origin,
        gestureId: request.gestureId,
        fieldId: request.fieldId,
      }).length *
        2;
    const initialForwardPatches =
      historyRecord.kind !== 'values' || shouldCompactScalarRuntimePatches
        ? compactHistoryRuntimePatches(forwardPatches)
        : forwardPatches;
    const estimatedBytes = entryBytes(historyRecord, initialForwardPatches, computedInverses);

    let candidateMergedRecord: HistoryRecord | null = null;
    let candidateExtraBytes = 0;
    let candidateBytes = estimatedBytes;
    let candidateForwardPatches = initialForwardPatches;
    let candidateInversePatches = computedInverses;
    let groupingAfterData = current.data;

    if (canGroup) {
      const top = this.entries[this.cursor - 1]!;
      if (top.record.kind === 'values' && historyRecord.kind === 'values') {
        candidateMergedRecord = {
          kind: 'values',
          rootFields: [...new Set([...top.record.rootFields, ...historyRecord.rootFields])],
          records: mergeScalarRecords(
            top.record.records,
            transaction.kind === 'scalar' ? transaction.records : historyRecord.records,
          ),
        };
      } else if (top.record.kind !== 'values' && historyRecord.kind !== 'values') {
        candidateMergedRecord = {
          kind: top.record.kind === 'bsb' && historyRecord.kind === 'bsb' ? 'bsb' : 'structure',
          delta: mergeProjectGraphDeltas(
            top.record.delta,
            historyRecord.delta,
            undefined,
            transaction.kind === 'scalar' ? undefined : transaction.getGroupingEndpointSnapshot,
          ),
        };
      } else {
        const getScope = (record: HistoryRecord) =>
          record.kind === 'values' ? record.rootFields : record.delta.rootFields;
        const beforeScope = getScope(top.record);
        const afterScope = getScope(historyRecord);
        if (!beforeScope || !afterScope) throw new Error('Missing project gesture edit scope');
        const scope = new Set([...beforeScope, ...afterScope]);
        const before = forkProjectGraph(current.data, scope);
        if (transaction.kind === 'scalar') rollbackScalarRecords(before, transaction.records);
        if (top.record.kind === 'values') rollbackScalarRecords(before, top.record.records);
        else applyProjectGraphDelta(before, top.record.delta, 'before');

        const after = forkProjectGraph(current.data, scope);
        if (transaction.kind !== 'scalar')
          applyProjectGraphDelta(after, transaction.delta, 'after');
        groupingAfterData = after;
        candidateMergedRecord = {
          kind: 'structure',
          // The coordinator already assigned identities to both endpoints.
          // Pairing replacements again could relabel the object we are about to commit.
          delta: captureProjectGraphDeltaWithSnapshots(before, after, scope, false).delta,
        };
      }
      const mergedRecord = candidateMergedRecord!;
      const mergedHasLargeScalarText =
        mergedRecord.kind === 'values' && mergedRecord.records.some(isLargeScalarTextRecord);
      candidateForwardPatches =
        mergedRecord.kind === 'values'
          ? mergedHasLargeScalarText
            ? compactHistoryRuntimePatches([
                ...(top.forwardPatches ?? []),
                ...initialForwardPatches,
              ])
            : scalarRecordsToForwardPatches(mergedRecord.records)
          : compactHistoryRuntimePatches(
              consolidateForwardPatchesForRedo(
                [...(top.forwardPatches ?? []), ...initialForwardPatches],
                groupingAfterData,
              ),
            );
      candidateInversePatches =
        mergedRecord.kind === 'values'
          ? mergedHasLargeScalarText
            ? compactHistoryRuntimePatches(
                accumulateConcreteInversePatches(top.inversePatches, computedInverses) ??
                  structuralRuntimeInverse(candidateForwardPatches),
                'first',
              )
            : scalarRecordsToInversePatches(mergedRecord.records)
          : compactHistoryRuntimePatches(
              [
                ...(accumulateConcreteInversePatches(top.inversePatches, computedInverses) ??
                  structuralRuntimeInverse(candidateForwardPatches)),
              ],
              'first',
            );
      candidateBytes = entryBytes(mergedRecord, candidateForwardPatches, candidateInversePatches);
      candidateExtraBytes = Math.max(0, candidateBytes - top.retainedBytes);
    } else {
      candidateExtraBytes = estimatedBytes;
    }

    const totalRetainedBytes = this.getRetainedBytesWithCheckpoint(candidateExtraBytes, canGroup);

    // Oversize proposal handling
    if (request.proposalToken) {
      if (
        this.pendingOversizeProposal &&
        this.pendingOversizeProposal.token === request.proposalToken
      ) {
        if (
          this.pendingOversizeProposal.documentId !== current.documentId ||
          this.pendingOversizeProposal.expectedRevision !== request.expectedRevision ||
          this.pendingOversizeProposal.payloadFingerprint !== payloadFingerprint(request.patches)
        ) {
          this.pendingOversizeProposal = null;
          if (transaction.kind === 'scalar') {
            transaction.rollback();
          }
          return {
            status: 'stale',
            operationId: request.operationId,
            documentId: current.documentId,
            currentRevision: current.revision,
            currentStateId: current.stateId ?? '',
            reason:
              'Oversize proposal confirmation is stale (document, revision, or payload changed)',
          };
        }
        // One-use consumption: clear pending token and reset retained history
        this.pendingOversizeProposal = null;
        this.clear();
      } else {
        if (transaction.kind === 'scalar') {
          transaction.rollback();
        }
        return {
          status: 'invalid',
          operationId: request.operationId,
          documentId: current.documentId,
          reason: 'Oversize proposal token is invalid or already consumed',
        };
      }
    } else if (
      candidateBytes > this.retainedBytesLimit ||
      ((isLiveGesture || canGroup) && totalRetainedBytes > this.retainedBytesLimit * 2)
    ) {
      if (transaction.kind === 'scalar') transaction.rollback();
      if (guard && (guard.rejectOversize ?? true)) {
        return {
          status: 'oversize',
          operationId: request.operationId,
          documentId: current.documentId,
          proposalToken: '',
          estimatedBytes: candidateBytes,
          limitBytes: this.retainedBytesLimit,
          explanation: oversizeExplanation(candidateBytes, this.retainedBytesLimit),
        };
      }
      if (this.activeCheckpoint && matchesActiveGroup(this.activeGroup, request)) {
        await this.commitInternal({
          ...request,
          operationId: `${request.operationId}-rollback`,
          phase: 'cancel',
          patches: [],
        });
      }

      if (request.gestureId) {
        if (this.rejectedGestures.size >= RECEIPT_CACHE_LIMIT) {
          this.rejectedGestures.delete(this.rejectedGestures.values().next().value!);
        }
        this.rejectedGestures.add(gestureKey);
      }
      const token = `oversize-${randomUUID()}`;
      this.pendingOversizeProposal = {
        token,
        documentId: current.documentId,
        expectedRevision: this.session.read().revision,
        payloadFingerprint: payloadFingerprint(request.patches),
      };
      const oversizeEstimated = candidateBytes;
      const resp: ProjectHistoryOversizeResponse = {
        status: 'oversize',
        operationId: request.operationId,
        documentId: current.documentId,
        proposalToken: token,
        estimatedBytes: oversizeEstimated,
        limitBytes: this.retainedBytesLimit,
        explanation: oversizeExplanation(oversizeEstimated, this.retainedBytesLimit),
      };
      this.cacheReceipt(request.operationId, resp);
      return resp;
    }

    if (!canGroup && this.activeGroup !== null) {
      this.closeGroup();
    }

    // Capture active rollback checkpoint if beginning live group
    if (isLiveGesture && !canGroup) {
      this.activeCheckpoint = {
        gestureId: request.gestureId,
        fieldId: request.fieldId,
        baseCursor: baselineBaseCursor,
        redoEntries: baselineRedoEntries,
        evictedEntries: [],
        beforeStateId: baselineBeforeStateId,
        wasDirty: baselineWasDirty,
        savedStateId: baselineSavedStateId,
      };
    }

    // Truncate redo stack on new commit (chronological branch semantics)
    if (this.cursor < this.entries.length) {
      this.entries = this.entries.slice(0, this.cursor);
    }

    const orchestraSourceKeys = this.orchestraSourceKeys(current.data, request.patches);
    const orchestraStructureOnly = this.isOrchestraStructureOnly(request.patches ?? []);
    if (canGroup) {
      // Merge with top entry: keep original before-state, update after-state
      const top = this.entries[this.cursor - 1]!;
      const mergedRecord = candidateMergedRecord!;

      const mergedEntry: HistoryEntry = {
        orchestraSourceKeys:
          top.orchestraSourceKeys && orchestraSourceKeys
            ? [...new Set([...top.orchestraSourceKeys, ...orchestraSourceKeys])]
            : undefined,
        orchestraStructureOnly: top.orchestraStructureOnly && orchestraStructureOnly,
        entryId: top.entryId,
        documentId: current.documentId,
        beforeStateId: top.beforeStateId,
        afterStateId: nextStateId,
        label: request.label || top.label,
        sourceContextId: request.origin?.contextId ?? top.sourceContextId,
        originViewId: request.origin?.viewId ?? top.originViewId,
        originSelectionHints: request.origin?.selection ?? top.originSelectionHints,
        gestureId: request.gestureId ?? top.gestureId,
        fieldId: request.fieldId ?? top.fieldId,
        timestamp: now,
        retainedBytes: candidateBytes,
        record: mergedRecord,
        changedTargets: [
          ...new Set([
            ...(top.changedTargets ?? []),
            ...collectChangedTargets(request.patches ?? []),
          ]),
        ],
        forwardPatches: candidateForwardPatches,
        inversePatches: candidateInversePatches,
      };

      this.entries[this.cursor - 1] = mergedEntry;
      this.activeGroup = {
        gestureId: request.gestureId,
        fieldId: request.fieldId,
        sourceContextId: request.origin?.contextId,
        lastTimestamp: now,
      };
    } else {
      // New history entry
      const newEntry: HistoryEntry = {
        orchestraSourceKeys,
        orchestraStructureOnly,
        entryId: `entry-${randomUUID()}`,
        documentId: current.documentId,
        beforeStateId,
        afterStateId: nextStateId,
        label: request.label,
        sourceContextId: request.origin?.contextId,
        originViewId: request.origin?.viewId,
        originSelectionHints: request.origin?.selection,
        gestureId: request.gestureId,
        fieldId: request.fieldId,
        timestamp: now,
        retainedBytes: estimatedBytes,
        record: historyRecord,
        changedTargets: collectChangedTargets(request.patches ?? []),
        forwardPatches: initialForwardPatches,
        inversePatches: computedInverses,
      };

      this.entries.push(newEntry);
      this.cursor = this.entries.length;

      if (this.activeCheckpoint) {
        this.activeCheckpoint.activeEntryId = newEntry.entryId;
      }

      while (this.entries.length > this.retainedEntryLimit) {
        const evicted = this.entries.shift()!;
        if (this.activeCheckpoint) {
          this.activeCheckpoint.evictedEntries.push(evicted);
        }
        this.cursor = Math.max(0, this.cursor - 1);
      }

      if (request.phase === 'begin' || request.phase === 'update') {
        this.activeGroup = {
          gestureId: request.gestureId,
          fieldId: request.fieldId,
          sourceContextId: request.origin?.contextId,
          lastTimestamp: now,
        };
      } else {
        this.activeGroup = null;
      }
    }

    // Scalar transactions have already applied their values.
    if (transaction.kind !== 'scalar') transaction.apply();
    this.session.recordMutation({ changed: true, stateId: nextStateId });

    if (request.phase === 'end') {
      const isMatchingGroup = matchesActiveGroup(this.activeGroup, request);

      if (isMatchingGroup && this.activeCheckpoint) {
        if (isNetZeroRecord(this.entries[this.cursor - 1]?.record)) {
          return await this.finalizeNetZero(
            request,
            current.documentId,
            this.activeGroup?.gestureId,
          );
        }
      }
      this.closeGroup();
    }

    this.enforceLimits();

    const updatedSnap = this.session.read();
    const projection = this.read();
    const publishedIsDirty = this.isDirty();
    const committedChangedTargets = this.entries[this.cursor - 1]?.changedTargets;
    const publishedSnapshot = this.capturePublishedSnapshot({
      reason: 'commit',
      operationId: request.operationId,
      originContextId: request.origin?.contextId,
      changedTargets: committedChangedTargets,
    });

    const reconciliationPromise = this.reconciliation
      ? this.reconciliation.reconcileCommit({
          orchestraHistory: this.orchestraHistoryTransition(
            'commit',
            this.entries[this.cursor - 1],
            request.patches ?? [],
          ),
          documentId: updatedSnap.documentId!,
          revision: updatedSnap.revision,
          patches: forwardPatches,
          mixerHistory: this.mixerHistoryTransition(
            request.patches ?? [],
            current.stateId,
            updatedSnap.stateId,
          ),
          ...(request.gestureId &&
            (isLiveGesture || request.phase === 'end') && { gestureId: request.gestureId }),
          label: request.label,
        })
      : undefined;

    const updatedEvent: ProjectDocumentUpdatedEvent = {
      documentId: updatedSnap.documentId!,
      sessionId: updatedSnap.sessionId,
      revision: updatedSnap.revision,
      stateId: updatedSnap.stateId!,
      isDirty: publishedIsDirty,
      history: projection,
      acceptedOperationIds: [request.operationId],
      sourceSequence: request.contextSequence,
      snapshot: publishedSnapshot,
      selectionHints: request.origin?.selection ? [...request.origin.selection] : undefined,
      originViewId: request.origin?.viewId,
      originContextId: request.origin?.contextId,
    };
    await this.publishUpdated?.(updatedEvent);
    const runtimeOutcomes = reconciliationPromise ? await reconciliationPromise : undefined;

    const resp: ProjectHistoryCommittedResponse = {
      status: 'committed',
      operationId: request.operationId,
      documentId: updatedSnap.documentId!,
      revision: updatedSnap.revision,
      stateId: updatedSnap.stateId!,
      isDirty: publishedIsDirty,
      history: projection,
      changedTargets: [...(this.entries[this.cursor - 1]?.changedTargets ?? [])],
      runtimeOutcomes,
      receipt: {
        revision: updatedSnap.revision,
        sessionId: updatedSnap.sessionId,
        changed: true,
        ...(placementIds.length ? { placementIds } : {}),
        patchChanged: transaction.patchChanged
          ? [...transaction.patchChanged]
          : (request.patches?.map(() => true) ?? []),
        patchAccepted: transaction.patchAccepted
          ? [...transaction.patchAccepted]
          : (request.patches?.map(() => true) ?? []),
        documentId: updatedSnap.documentId!,
        stateId: updatedSnap.stateId!,
      },
    };
    this.cacheReceipt(request.operationId, resp);
    return resp;
  }

  /**
   * Publishes a structure prepared outside the history coordinator only when
   * its document/session/revision fence and caller validation still pass. This keeps delayed
   * filesystem or Java work from absorbing edits made while it was running.
   */
  async commitPreparedStructuralMutation(options: {
    label: string;
    candidate: BlueData;
    rootFields: readonly ProjectMutationRoot[];
    expectedDocumentId: string;
    expectedSessionId: number;
    expectedRevision: number;
    proposalToken?: string;
    origin?: ProjectHistoryOrigin;
    /** The graph may include reference owners that this mutation leaves untouched. */
    clipsOnly?: boolean;
    validateBeforeCommit?: (current: ProjectSessionSnapshot) => string | undefined;
    onCommitted?: () => void;
  }): Promise<ProjectDocumentCommitReceipt> {
    return this.enqueueOrderedMutation(() => this.commitScopedMutationInternal(options));
  }

  async commitPreparedStructuralMutationGuarded(
    options: {
      label: string;
      candidate: BlueData;
      rootFields: readonly ProjectMutationRoot[];
      expectedDocumentId: string;
      expectedSessionId: number;
      expectedRevision: number;
      origin?: ProjectHistoryOrigin;
      validateBeforeCommit?: (current: ProjectSessionSnapshot) => string | undefined;
      onCommitted?: () => void;
    },
    guard: ProjectHistoryTrustedGuard,
  ): Promise<ProjectHistoryStructuralGuardedResponse> {
    return this.enqueueOrderedMutation(async () => {
      if (this.participants.size > 0) {
        try {
          await this.settleBoundary('save');
        } catch (err) {
          const current = this.session.read();
          return {
            status: 'failed',
            documentId: current.documentId ?? options.expectedDocumentId,
            error: err instanceof Error ? err.message : String(err),
          };
        }
      }
      return this.commitPreparedStructuralMutationGuardedInternal(options, guard);
    });
  }

  private async commitPreparedStructuralMutationGuardedInternal(
    options: {
      label: string;
      candidate: BlueData;
      rootFields: readonly ProjectMutationRoot[];
      expectedDocumentId: string;
      expectedSessionId: number;
      expectedRevision: number;
      origin?: ProjectHistoryOrigin;
      validateBeforeCommit?: (current: ProjectSessionSnapshot) => string | undefined;
      onCommitted?: () => void;
    },
    guard: ProjectHistoryTrustedGuard,
  ): Promise<ProjectHistoryStructuralGuardedResponse> {
    await this.waitForBarrierToRelease();
    const current = this.session.read();

    const auth = guard.authorizeBeforeCommit();
    if (!auth.ok) {
      return {
        status: 'denied',
        documentId: current.documentId ?? options.expectedDocumentId,
        code: auth.code,
        reason: auth.reason,
      };
    }

    if (!current.data || !current.documentId) {
      return {
        status: 'invalid',
        documentId: options.expectedDocumentId,
        reason: 'No active project session',
      };
    }

    if (
      current.documentId !== guard.expectedDocumentId ||
      current.revision !== guard.expectedRevision ||
      current.stateId !== guard.expectedStateId ||
      current.documentId !== options.expectedDocumentId ||
      current.sessionId !== options.expectedSessionId ||
      current.revision !== options.expectedRevision
    ) {
      return {
        status: 'stale',
        documentId: options.expectedDocumentId,
        currentRevision: current.revision,
        currentStateId: current.stateId ?? '',
        reason: 'Prepared structural mutation is stale and was discarded',
      };
    }

    const validationError = options.validateBeforeCommit?.(current);
    if (validationError) {
      return {
        status: 'invalid',
        documentId: current.documentId,
        reason: validationError,
      };
    }

    const beforeStateId = current.stateId ?? `state-${randomUUID()}`;
    const nextStateId = `state-${randomUUID()}`;
    const scope = new Set(options.rootFields);
    const { delta: directDelta, beforeSnapshot: directBeforeSnapshot } =
      captureProjectGraphDeltaWithSnapshots(current.data, options.candidate, scope);
    if (isNetZeroProjectGraphDelta(directDelta)) {
      return {
        status: 'unchanged',
        documentId: current.documentId,
        revision: current.revision,
        stateId: current.stateId ?? '',
        isDirty: this.isDirty(),
        history: this.read(),
        receipt: this.createDirectReceipt(current, false),
      };
    }

    const historyRecord: HistoryRecord = {
      kind: 'structure',
      delta: directDelta,
    };
    const estimatedBytes =
      estimateEntryBytes(historyRecord) +
      JSON.stringify({ label: options.label, origin: options.origin }).length * 2 +
      256;

    if ((guard.rejectOversize ?? true) && estimatedBytes > this.retainedBytesLimit) {
      return {
        status: 'oversize',
        documentId: current.documentId,
        estimatedBytes,
        limitBytes: this.retainedBytesLimit,
        explanation: oversizeExplanation(estimatedBytes, this.retainedBytesLimit),
      };
    }

    this.closeGroup();
    if (this.cursor < this.entries.length) {
      this.entries.splice(this.cursor);
    }

    const entry: HistoryEntry = {
      entryId: `entry-${randomUUID()}`,
      documentId: current.documentId,
      beforeStateId,
      afterStateId: nextStateId,
      label: options.label,
      sourceContextId: options.origin?.contextId,
      originViewId: options.origin?.viewId,
      originSelectionHints: options.origin?.selection,
      timestamp: Date.now(),
      retainedBytes: estimatedBytes,
      record: historyRecord,
      forwardPatches: [{ orchestra: { type: 'structuralChange' } as never }],
      inversePatches: [{ orchestra: { type: 'structuralChange' } as never }],
    };

    this.entries.push(entry);
    this.cursor = this.entries.length;
    this.activeGroup = null;

    applyProjectGraphDelta(current.data, historyRecord.delta, 'after', directBeforeSnapshot);
    if (scope.has('score') || scope.has('liveData')) {
      copyAssignedScoreObjectIds(options.candidate, current.data);
    }
    this.session.recordMutation({ changed: true, stateId: nextStateId });
    this.enforceLimits();
    options.onCommitted?.();

    const updatedSnap = this.session.read();
    const projection = this.read();
    const publishedIsDirty = this.isDirty();
    const publishedSnapshot = this.capturePublishedSnapshot({
      reason: 'direct-structure',
      originContextId: options.origin?.contextId,
    });

    const reconciliationPromise = this.reconciliation
      ? this.reconciliation.reconcileCommit({
          orchestraHistory: this.orchestraHistoryTransition('commit', entry, []),
          documentId: updatedSnap.documentId!,
          revision: updatedSnap.revision,
          patches: [{ orchestra: { type: 'structuralChange' } as never }],
          label: options.label,
        })
      : undefined;

    const updatedEvent: ProjectDocumentUpdatedEvent = {
      documentId: updatedSnap.documentId!,
      sessionId: updatedSnap.sessionId,
      revision: updatedSnap.revision,
      stateId: updatedSnap.stateId!,
      isDirty: publishedIsDirty,
      history: projection,
      acceptedOperationIds: [],
      snapshot: publishedSnapshot,
      selectionHints: options.origin?.selection,
      originViewId: options.origin?.viewId,
      originContextId: options.origin?.contextId,
    };
    await this.publishUpdated?.(updatedEvent);
    const runtimeOutcomes = reconciliationPromise ? await reconciliationPromise : undefined;
    const receipt: ProjectDocumentCommitReceipt = {
      revision: updatedSnap.revision,
      sessionId: updatedSnap.sessionId,
      changed: true,
      documentId: updatedSnap.documentId!,
      stateId: updatedSnap.stateId!,
    };

    return {
      status: 'committed',
      documentId: updatedSnap.documentId!,
      revision: updatedSnap.revision,
      stateId: updatedSnap.stateId!,
      isDirty: publishedIsDirty,
      history: projection,
      runtimeOutcomes,
      receipt,
    };
  }

  async commitScopedMutation<Root extends ProjectMutationRoot>(options: {
    label: string;
    rootFields: readonly Root[];
    mutator: (candidate: Pick<BlueData, ProjectMutationGetters[Root]>) => boolean;
    expectedDocumentId?: string;
    expectedSessionId?: number;
    expectedRevision?: number;
    proposalToken?: string;
    origin?: ProjectHistoryOrigin;
    validateBeforeCommit?: (current: ProjectSessionSnapshot) => string | undefined;
  }): Promise<ProjectDocumentCommitReceipt> {
    return this.enqueueOrderedMutation(() => this.commitScopedMutationInternal(options));
  }

  private async commitScopedMutationInternal(
    options: {
      label: string;
      rootFields: readonly ProjectMutationRoot[];
      expectedDocumentId?: string;
      expectedSessionId?: number;
      expectedRevision?: number;
      proposalToken?: string;
      origin?: ProjectHistoryOrigin;
      clipsOnly?: boolean;
      validateBeforeCommit?: (current: ProjectSessionSnapshot) => string | undefined;
    } & (
      | {
          candidate: BlueData;
          onCommitted?: () => void;
        }
      | { mutator: (candidate: BlueData) => boolean }
    ),
  ): Promise<ProjectDocumentCommitReceipt> {
    await this.waitForBarrierToRelease();
    const current = this.session.read();
    if (
      (options.expectedDocumentId !== undefined &&
        current.documentId !== options.expectedDocumentId) ||
      (options.expectedSessionId !== undefined &&
        current.sessionId !== options.expectedSessionId) ||
      (options.expectedRevision !== undefined && current.revision !== options.expectedRevision)
    ) {
      return this.createDirectReceipt(current, false, current.stateId ?? '', {
        error: 'Prepared structural mutation is stale and was discarded',
      });
    }
    if (!current.data || !current.documentId) {
      throw new Error('No active project session');
    }
    const error = options.validateBeforeCommit?.(current);
    if (error) return this.createDirectReceipt(current, false, current.stateId ?? '', { error });

    const beforeStateId = current.stateId ?? `state-${randomUUID()}`;
    const nextStateId = `state-${randomUUID()}`;
    const scope = new Set(options.rootFields);
    const candidate =
      'candidate' in options ? options.candidate : forkProjectGraph(current.data, scope);
    if ('mutator' in options && !options.mutator(candidate)) {
      return this.createDirectReceipt(current, false);
    }

    const {
      delta: directDelta,
      beforeSnapshot: directBeforeSnapshot,
      afterSnapshot,
    } = captureProjectGraphDeltaWithSnapshots(current.data, candidate, scope);
    if (isNetZeroProjectGraphDelta(directDelta)) return this.createDirectReceipt(current, false);
    const historyRecord: HistoryRecord = {
      kind: 'structure',
      delta: directDelta,
    };
    const estimatedBytes =
      estimateEntryBytes(historyRecord) +
      JSON.stringify({ label: options.label, origin: options.origin }).length * 2 +
      256;
    const expectedRevision = current.revision;
    const fingerprint =
      options.proposalToken || estimatedBytes > this.retainedBytesLimit
        ? payloadFingerprint([options.label, describeProjectGraph(afterSnapshot)])
        : '';

    if (options.proposalToken) {
      const proposal = this.pendingDirectOversizeProposal;
      if (
        !proposal ||
        proposal.token !== options.proposalToken ||
        proposal.documentId !== current.documentId ||
        proposal.expectedRevision !== expectedRevision ||
        proposal.payloadFingerprint !== fingerprint
      ) {
        return this.createDirectReceipt(current, false, current.stateId ?? '', {
          error: 'Oversize proposal token is invalid, stale, or already consumed',
        });
      }
      this.pendingDirectOversizeProposal = null;
      // The confirmation is a one-use branch reset. It is safe to discard all
      // retained history because the proposal explicitly exceeded the limit.
      this.clear();
    } else if (estimatedBytes > this.retainedBytesLimit) {
      const token = `oversize-${randomUUID()}`;
      this.pendingDirectOversizeProposal = {
        token,
        documentId: current.documentId,
        expectedRevision,
        payloadFingerprint: fingerprint,
        label: options.label,
        origin: options.origin,
      };
      return this.createDirectReceipt(current, false, current.stateId ?? '', {
        oversizeProposal: {
          token,
          estimatedBytes,
          limitBytes: this.retainedBytesLimit,
          explanation: oversizeExplanation(estimatedBytes, this.retainedBytesLimit),
        },
      });
    }

    this.closeGroup();

    // Truncate redo stack on new commit (chronological branch semantics)
    if (this.cursor < this.entries.length) {
      this.entries.splice(this.cursor);
    }

    const clipsOnly = options.clipsOnly || (scope.size === 1 && scope.has('clips'));
    const mixerOnly = scope.size === 1 && scope.has('mixer');
    const changedTargets = clipsOnly ? ['clips'] : mixerOnly ? ['mixer'] : undefined;
    const runtimePatches: ProjectDocumentPatch[] = clipsOnly
      ? [dormantClipsHint]
      : mixerOnly
        ? [mixerTopologyHistoryHint]
        : [{ orchestra: { type: 'structuralChange' } as never }];

    const entry: HistoryEntry = {
      entryId: `entry-${randomUUID()}`,
      documentId: current.documentId,
      beforeStateId,
      afterStateId: nextStateId,
      label: options.label,
      sourceContextId: options.origin?.contextId,
      originViewId: options.origin?.viewId,
      originSelectionHints: options.origin?.selection,
      timestamp: Date.now(),
      retainedBytes: estimatedBytes,
      record: historyRecord,
      changedTargets,
      forwardPatches: runtimePatches,
      inversePatches: runtimePatches,
    };

    this.entries.push(entry);
    this.cursor = this.entries.length;
    this.activeGroup = null;

    applyProjectGraphDelta(current.data, historyRecord.delta, 'after', directBeforeSnapshot);
    if (scope.has('score') || scope.has('liveData')) {
      copyAssignedScoreObjectIds(candidate, current.data);
    }
    this.session.recordMutation({ changed: true, stateId: nextStateId });
    this.enforceLimits();
    if ('candidate' in options) options.onCommitted?.();

    const updatedSnap = this.session.read();
    const projection = this.read();
    const publishedIsDirty = this.isDirty();
    const publishedSnapshot = this.capturePublishedSnapshot({
      reason: 'direct-structure',
      originContextId: options.origin?.contextId,
      changedTargets,
    });

    const reconciliationPromise = this.reconciliation
      ? this.reconciliation.reconcileCommit({
          orchestraHistory: this.orchestraHistoryTransition('commit', entry, runtimePatches),
          documentId: updatedSnap.documentId!,
          revision: updatedSnap.revision,
          patches: runtimePatches,
          mixerHistory: this.mixerHistoryTransition(
            runtimePatches,
            current.stateId,
            updatedSnap.stateId,
          ),
          label: options.label,
        })
      : undefined;

    const updatedEvent: ProjectDocumentUpdatedEvent = {
      documentId: updatedSnap.documentId!,
      sessionId: updatedSnap.sessionId,
      revision: updatedSnap.revision,
      stateId: updatedSnap.stateId!,
      isDirty: publishedIsDirty,
      history: projection,
      acceptedOperationIds: [],
      snapshot: publishedSnapshot,
      selectionHints: options.origin?.selection,
      originViewId: options.origin?.viewId,
      originContextId: options.origin?.contextId,
    };
    await this.publishUpdated?.(updatedEvent);
    if (reconciliationPromise) await reconciliationPromise;

    return {
      revision: updatedSnap.revision,
      sessionId: updatedSnap.sessionId,
      changed: true,
      documentId: updatedSnap.documentId!,
      stateId: updatedSnap.stateId!,
    };
  }

  undo(request: ProjectHistoryUndoRequest): Promise<ProjectHistoryResponse> {
    return this.runIdempotentOperation(
      'undo',
      request.operationId,
      request.documentId,
      JSON.stringify(request),
      () => this.enqueueOrderedMutation(() => this.undoInternal(request)),
    );
  }

  private async undoInternal(request: ProjectHistoryUndoRequest): Promise<ProjectHistoryResponse> {
    const initial = this.session.read();
    if (!initial.data || !initial.documentId) {
      const resp: ProjectHistoryInvalidResponse = {
        status: 'invalid',
        operationId: request.operationId,
        documentId: request.documentId,
        reason: 'No active project document in session',
      };
      this.cacheReceipt(request.operationId, resp);
      return resp;
    }

    if (request.documentId !== initial.documentId) {
      const resp: ProjectHistoryStaleResponse = {
        status: 'stale',
        operationId: request.operationId,
        documentId: request.documentId,
        currentRevision: initial.revision,
        currentStateId: initial.stateId ?? '',
        reason: `Document ID mismatch (expected ${request.documentId}, current ${initial.documentId})`,
      };
      this.cacheReceipt(request.operationId, resp);
      return resp;
    }

    const expectedRevisionBeforeBarrier = initial.revision;
    this.recordBoundaryCommandSequence(request);

    try {
      return await this.runSettlementBarrier('undo', async () => {
        return this.executeUndo(request, expectedRevisionBeforeBarrier);
      });
    } catch (err) {
      const current = this.session.read();
      const resp: ProjectHistoryFailedResponse = {
        status: 'failed',
        operationId: request.operationId,
        documentId: current.documentId ?? request.documentId,
        error: err instanceof Error ? err.message : String(err),
      };
      this.cacheReceipt(request.operationId, resp);
      return resp;
    }
  }

  private async executeUndo(
    request: ProjectHistoryUndoRequest,
    expectedRevisionBeforeBarrier: number,
  ): Promise<ProjectHistoryResponse> {
    const current = this.session.read();

    if (!current.data || !current.documentId) {
      const resp: ProjectHistoryInvalidResponse = {
        status: 'invalid',
        operationId: request.operationId,
        documentId: request.documentId,
        reason: 'No active project document',
      };
      this.cacheReceipt(request.operationId, resp);
      return resp;
    }

    if (request.documentId !== current.documentId) {
      const resp: ProjectHistoryStaleResponse = {
        status: 'stale',
        operationId: request.operationId,
        documentId: request.documentId,
        currentRevision: current.revision,
        currentStateId: current.stateId ?? '',
        reason: 'Document ID mismatch',
      };
      this.cacheReceipt(request.operationId, resp);
      return resp;
    }

    if (
      current.revision === expectedRevisionBeforeBarrier &&
      request.expectedRevision !== current.revision
    ) {
      const resp: ProjectHistoryStaleResponse = {
        status: 'stale',
        operationId: request.operationId,
        documentId: request.documentId,
        currentRevision: current.revision,
        currentStateId: current.stateId ?? '',
        reason: 'Revision mismatch',
      };
      this.cacheReceipt(request.operationId, resp);
      return resp;
    }

    if (this.cursor <= 0) {
      const resp: ProjectHistoryUnchangedResponse = {
        status: 'unchanged',
        operationId: request.operationId,
        documentId: current.documentId,
        revision: current.revision,
        stateId: current.stateId ?? '',
        isDirty: this.isDirty(),
        history: this.read(),
      };
      this.cacheReceipt(request.operationId, resp);
      return resp;
    }

    // Target entry is at cursor - 1
    const entry = this.entries[this.cursor - 1]!;

    if (this.reconciliation && entry.gestureId) {
      await this.reconciliation.drainPreviews(entry.gestureId);
    }

    restoreHistoryRecord(this.session, entry.record, 'before', entry.beforeStateId);
    this.cursor--;

    const updatedSnap = this.session.read();
    const projection = this.read();
    const publishedIsDirty = this.isDirty();
    const publishedSnapshot = this.capturePublishedSnapshot({
      reason: 'undo',
      operationId: request.operationId,
      originContextId: request.origin?.contextId,
      changedTargets: entry.changedTargets,
    });

    const inversePatches =
      entry.inversePatches ??
      (entry.record.kind === 'values'
        ? scalarRecordsToInversePatches(entry.record.records)
        : [{ orchestra: { type: 'structuralChange' } as never }]);

    const reconciliationPromise = this.reconciliation
      ? this.reconciliation.reconcileCommit({
          orchestraHistory: this.orchestraHistoryTransition('undo', entry, inversePatches),
          documentId: updatedSnap.documentId!,
          revision: updatedSnap.revision,
          patches: inversePatches,
          label: `Undo ${entry.label}`,
          mixerHistory: this.mixerHistoryTransition(
            inversePatches,
            entry.afterStateId,
            entry.beforeStateId,
            true,
          ),
        })
      : undefined;

    const updatedEvent: ProjectDocumentUpdatedEvent = {
      documentId: updatedSnap.documentId!,
      sessionId: updatedSnap.sessionId,
      revision: updatedSnap.revision,
      stateId: updatedSnap.stateId!,
      isDirty: publishedIsDirty,
      history: projection,
      acceptedOperationIds: [request.operationId],
      sourceSequence: request.contextSequence,
      snapshot: publishedSnapshot,
      selectionHints: request.origin?.selection
        ? [...request.origin.selection]
        : entry.originSelectionHints
          ? [...entry.originSelectionHints]
          : undefined,
      originViewId: request.origin?.viewId ?? entry.originViewId,
      originContextId: request.origin?.contextId ?? entry.sourceContextId,
    };
    await this.publishUpdated?.(updatedEvent);
    const runtimeOutcomes = reconciliationPromise ? await reconciliationPromise : undefined;

    const resp: ProjectHistoryCommittedResponse = {
      status: 'committed',
      operationId: request.operationId,
      documentId: updatedSnap.documentId!,
      revision: updatedSnap.revision,
      stateId: updatedSnap.stateId!,
      isDirty: publishedIsDirty,
      history: projection,
      changedTargets: [...(entry.changedTargets ?? [])],
      runtimeOutcomes,
    };
    this.cacheReceipt(request.operationId, resp);
    return resp;
  }

  redo(request: ProjectHistoryRedoRequest): Promise<ProjectHistoryResponse> {
    return this.runIdempotentOperation(
      'redo',
      request.operationId,
      request.documentId,
      JSON.stringify(request),
      () => this.enqueueOrderedMutation(() => this.redoInternal(request)),
    );
  }

  private async redoInternal(request: ProjectHistoryRedoRequest): Promise<ProjectHistoryResponse> {
    const initial = this.session.read();
    if (!initial.data || !initial.documentId) {
      const resp: ProjectHistoryInvalidResponse = {
        status: 'invalid',
        operationId: request.operationId,
        documentId: request.documentId,
        reason: 'No active project document in session',
      };
      this.cacheReceipt(request.operationId, resp);
      return resp;
    }

    if (request.documentId !== initial.documentId) {
      const resp: ProjectHistoryStaleResponse = {
        status: 'stale',
        operationId: request.operationId,
        documentId: request.documentId,
        currentRevision: initial.revision,
        currentStateId: initial.stateId ?? '',
        reason: `Document ID mismatch (expected ${request.documentId}, current ${initial.documentId})`,
      };
      this.cacheReceipt(request.operationId, resp);
      return resp;
    }

    const expectedRevisionBeforeBarrier = initial.revision;
    this.recordBoundaryCommandSequence(request);

    try {
      return await this.runSettlementBarrier('redo', async () => {
        return this.executeRedo(request, expectedRevisionBeforeBarrier);
      });
    } catch (err) {
      const current = this.session.read();
      const resp: ProjectHistoryFailedResponse = {
        status: 'failed',
        operationId: request.operationId,
        documentId: current.documentId ?? request.documentId,
        error: err instanceof Error ? err.message : String(err),
      };
      this.cacheReceipt(request.operationId, resp);
      return resp;
    }
  }

  private async executeRedo(
    request: ProjectHistoryRedoRequest,
    expectedRevisionBeforeBarrier: number,
  ): Promise<ProjectHistoryResponse> {
    const current = this.session.read();

    if (!current.data || !current.documentId) {
      const resp: ProjectHistoryInvalidResponse = {
        status: 'invalid',
        operationId: request.operationId,
        documentId: request.documentId,
        reason: 'No active project document',
      };
      this.cacheReceipt(request.operationId, resp);
      return resp;
    }

    if (request.documentId !== current.documentId) {
      const resp: ProjectHistoryStaleResponse = {
        status: 'stale',
        operationId: request.operationId,
        documentId: request.documentId,
        currentRevision: current.revision,
        currentStateId: current.stateId ?? '',
        reason: 'Document ID mismatch',
      };
      this.cacheReceipt(request.operationId, resp);
      return resp;
    }

    if (
      current.revision === expectedRevisionBeforeBarrier &&
      request.expectedRevision !== current.revision
    ) {
      const resp: ProjectHistoryStaleResponse = {
        status: 'stale',
        operationId: request.operationId,
        documentId: request.documentId,
        currentRevision: current.revision,
        currentStateId: current.stateId ?? '',
        reason: 'Revision mismatch',
      };
      this.cacheReceipt(request.operationId, resp);
      return resp;
    }

    if (this.cursor >= this.entries.length) {
      const resp: ProjectHistoryUnchangedResponse = {
        status: 'unchanged',
        operationId: request.operationId,
        documentId: current.documentId,
        revision: current.revision,
        stateId: current.stateId ?? '',
        isDirty: this.isDirty(),
        history: this.read(),
      };
      this.cacheReceipt(request.operationId, resp);
      return resp;
    }

    // Target entry is at cursor
    const entry = this.entries[this.cursor]!;

    if (this.reconciliation && entry.gestureId) {
      await this.reconciliation.drainPreviews(entry.gestureId);
    }

    restoreHistoryRecord(this.session, entry.record, 'after', entry.afterStateId);
    this.cursor++;

    const updatedSnap = this.session.read();
    const projection = this.read();
    const publishedIsDirty = this.isDirty();
    const publishedSnapshot = this.capturePublishedSnapshot({
      reason: 'redo',
      operationId: request.operationId,
      originContextId: request.origin?.contextId,
      changedTargets: entry.changedTargets,
    });

    let forwardPatches = entry.forwardPatches;
    if (!forwardPatches) {
      forwardPatches =
        entry.record.kind === 'values'
          ? scalarRecordsToForwardPatches(entry.record.records)
          : [{ orchestra: { type: 'structuralChange' } as never }];
    } else if (entry.record.kind === 'structure') {
      forwardPatches = consolidateForwardPatchesForRedo(forwardPatches, updatedSnap.data!);
    }

    const reconciliationPromise = this.reconciliation
      ? this.reconciliation.reconcileCommit({
          orchestraHistory: this.orchestraHistoryTransition('redo', entry, forwardPatches),
          documentId: updatedSnap.documentId!,
          revision: updatedSnap.revision,
          patches: forwardPatches,
          label: `Redo ${entry.label}`,
          mixerHistory: this.mixerHistoryTransition(
            forwardPatches,
            entry.beforeStateId,
            entry.afterStateId,
            true,
          ),
        })
      : undefined;

    const updatedEvent: ProjectDocumentUpdatedEvent = {
      documentId: updatedSnap.documentId!,
      sessionId: updatedSnap.sessionId,
      revision: updatedSnap.revision,
      stateId: updatedSnap.stateId!,
      isDirty: publishedIsDirty,
      history: projection,
      acceptedOperationIds: [request.operationId],
      sourceSequence: request.contextSequence,
      snapshot: publishedSnapshot,
      selectionHints: request.origin?.selection
        ? [...request.origin.selection]
        : entry.originSelectionHints
          ? [...entry.originSelectionHints]
          : undefined,
      originViewId: request.origin?.viewId ?? entry.originViewId,
      originContextId: request.origin?.contextId ?? entry.sourceContextId,
    };
    await this.publishUpdated?.(updatedEvent);
    const runtimeOutcomes = reconciliationPromise ? await reconciliationPromise : undefined;

    const resp: ProjectHistoryCommittedResponse = {
      status: 'committed',
      operationId: request.operationId,
      documentId: updatedSnap.documentId!,
      revision: updatedSnap.revision,
      stateId: updatedSnap.stateId!,
      isDirty: publishedIsDirty,
      history: projection,
      changedTargets: [...(entry.changedTargets ?? [])],
      runtimeOutcomes,
    };
    this.cacheReceipt(request.operationId, resp);
    return resp;
  }
}

export function createProjectHistory(dependencies: ProjectHistoryDependencies): ProjectHistory {
  return new ProjectHistory(dependencies);
}
