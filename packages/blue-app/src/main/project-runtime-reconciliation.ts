import { isScoreObjectLeafPatch } from '../shared/project-editor/patch-score-objects';
import type { RuntimeScoreFixedChannels } from './runtime-score-candidate';
import type { RuntimeScoreGateChange } from './runtime-score-publication';
import type { MixerHistoryTransition } from './live-mixer-reconciliation';
import type { BsbInterfacePatch, ProjectDocumentPatch } from '../shared/project-editor/contract';
import type { ProjectRuntimeOutcome, ProjectRuntimeOutcomeStatus } from '../shared/project-history';
import { blueX7PatchToRuntimeIntent } from '../shared/blue-x7-patch-intents';
import { stereoPanModeToNumber } from '@blue/data';
import { MAX_BATCH_CHANNELS } from '@blue/engine-client';

export type PerformanceKind = 'timeline' | 'blueLive';

/**
 * Runtime capability of a committed change. `none` is cosmetic or
 * presentation-only content with no engine relevance; `live` values can be
 * reconciled on an active performance; `restart-required` content needs the
 * next compile. Unclassified runtime-relevant members fail closed to
 * `restart-required` — never assume no engine work.
 */
export type RuntimeCapability = 'none' | 'live' | 'restart-required';

export interface RuntimeChannelValueOperation {
  readonly kind: 'channel-value';
  readonly ownerKey: string;
  readonly parameterId: string;
  /** Compiled channel name resolved from the generation binding registry. */
  readonly channel: string;
  readonly value: number;
}

export interface RuntimeAutomationOperation {
  readonly kind: 'automation';
  readonly ownerKey: string;
  readonly parameterId: string;
  readonly operation: 'create' | 'update' | 'delete';
  readonly payload: Readonly<Record<string, unknown>>;
}

export interface RuntimePresetOperation {
  readonly kind: 'preset';
  readonly ownerKey: string;
  readonly presetUniqueId: string;
}

/**
 * Complete detached mixer gate vector (Spec 111). One operation replaces the
 * whole audible gate set atomically via staged two-bank publication; the
 * signature must match the compiled topology or the plan is stale.
 */
export interface RuntimeMixerGatesOperation {
  readonly kind: 'mixer-gates';
  readonly ownerKey: string;
  readonly parameterId: string;
  readonly signature: string;
  readonly values: readonly number[];
  /** Runtime-only fence; never comes from a persisted document patch. */
  readonly expectedGeneration?: number;
  readonly change?: RuntimeScoreGateChange;
}

export interface RuntimeBlueLiveRepeatOperation {
  readonly kind: 'blue-live-repeat';
  readonly ownerKey: 'blueLive';
}

export type RuntimeWorkOperation =
  | RuntimeChannelValueOperation
  | RuntimeAutomationOperation
  | RuntimePresetOperation
  | RuntimeMixerGatesOperation
  | RuntimeBlueLiveRepeatOperation;

/**
 * Immutable per-performance unit of runtime work derived from one committed
 * transition. Values are primitives or detached copies — never model
 * references — so delayed engine jobs cannot observe later mutations.
 */
export interface RuntimeWorkPlan {
  readonly planId: string;
  readonly documentId: string;
  readonly revision: number;
  readonly performanceKind: PerformanceKind;
  readonly generation: number;
  readonly operations: readonly RuntimeWorkOperation[];
  readonly restartRequiredOwnerIds: readonly string[];
}

export type RuntimeBinding =
  | { readonly kind: 'channel'; readonly channel: string }
  | {
      readonly kind: 'automation';
      readonly supportsCreate: boolean;
      readonly supportsUpdate: boolean;
      readonly supportsDelete: boolean;
    }
  | {
      /** Generation-scoped mixer gate catalog presence and topology signature. */
      readonly kind: 'mixer-gates';
      readonly signature: string;
    };

/** Keyed by `${ownerKey}::${parameterId}`; valid only for one generation. */
export type RuntimeBindingRegistry = ReadonlyMap<string, RuntimeBinding>;

export interface RuntimeOperationAck {
  readonly status: 'applied' | 'rejected';
  readonly message?: string;
}

/**
 * Acknowledged runtime route. A resolved Promise alone is not success —
 * implementations must return a structured acknowledgement.
 */
export interface AcknowledgedRuntimeClient {
  applyOperation(operation: RuntimeWorkOperation): Promise<RuntimeOperationAck>;
  applyChannelValues?(
    operations: readonly RuntimeChannelValueOperation[],
    isExecutionCurrent?: () => boolean,
  ): Promise<RuntimeOperationAck>;
}

export function isAtomicBatchChannelValidationFailure(message: string | undefined): boolean {
  if (!message) {
    return false;
  }
  return (
    message.startsWith('Blue Engine is missing required capability:') ||
    message.startsWith('Cannot set automated channel during playback:') ||
    message.startsWith('Channel not found:') ||
    message === 'Channel name cannot be empty' ||
    message === 'Channel value must be finite' ||
    message === 'Batch payload contains duplicate channel name'
  );
}

export async function applyRuntimeChannelValuesBatch(
  operations: readonly RuntimeChannelValueOperation[],
  options: {
    isCurrent?: () => boolean;
    supportsBatchChannels?: () => boolean;
    setChannels: (entries: readonly { name: string; value: number }[]) => Promise<{
      ok: boolean;
      message?: string;
    }>;
    setChannel: (channel: string, value: number) => Promise<{ ok: boolean; message?: string }>;
  },
): Promise<RuntimeOperationAck> {
  if (operations.length === 0) {
    return { status: 'applied' };
  }
  const isCurrent = options.isCurrent ?? (() => true);
  const applyIndividually = async (
    slice: readonly RuntimeChannelValueOperation[],
  ): Promise<RuntimeOperationAck> => {
    let failure: RuntimeOperationAck | undefined;
    for (const entry of slice) {
      if (!isCurrent()) {
        return { status: 'rejected', message: 'Performance is no longer active' };
      }
      const response = await options.setChannel(entry.channel, entry.value);
      if (!response.ok) {
        failure ??= {
          status: 'rejected',
          message: response.message || 'Engine rejected the channel write',
        };
      }
    }
    return failure ?? { status: 'applied' };
  };

  try {
    if (options.supportsBatchChannels && !options.supportsBatchChannels()) {
      return await applyIndividually(operations);
    }
    for (let offset = 0; offset < operations.length; offset += MAX_BATCH_CHANNELS) {
      if (!isCurrent()) {
        return { status: 'rejected', message: 'Performance is no longer active' };
      }
      const slice = operations.slice(offset, offset + MAX_BATCH_CHANNELS);
      const response = await options.setChannels(
        slice.map((entry) => ({ name: entry.channel, value: entry.value })),
      );
      if (!response.ok) {
        if (isAtomicBatchChannelValidationFailure(response.message)) {
          const fallbackAck = await applyIndividually(slice);
          if (fallbackAck.status === 'rejected') {
            return fallbackAck;
          }
          continue;
        }
        return {
          status: 'rejected',
          message: response.message ?? 'Engine rejected batch channel write',
        };
      }
    }
    return { status: 'applied' };
  } catch (err) {
    return {
      status: 'rejected',
      message: err instanceof Error ? err.message : String(err),
    };
  }
}

export interface OrchestraHistoryTransition {
  sourceOnly: boolean;
  structureOnly?: boolean;
  entryId: string;
  direction: 'commit' | 'rollback' | 'undo' | 'redo';
  beforeStateId: string;
  afterStateId: string;
  ownerKeys: readonly string[];
  retained: readonly string[];
  applied: readonly string[];
  byteBudget: number;
}

export interface CommittedRuntimeRevision {
  orchestraHistory?: OrchestraHistoryTransition;
  gestureId?: string;
  documentId: string;
  revision: number;
  patches: readonly ProjectDocumentPatch[];
  label?: string;
  mixerHistory?: MixerHistoryTransition;
}

export interface PatchRuntimeClassificationOptions {
  /** True when the active `'timeline'` performance is owned by Runtime Score. */
  readonly runtimeScoreOwned?: boolean;
}

export interface ProjectRuntimeReconciliationOptions {
  previewLiveRoute?: (
    key: string,
    value: number,
    current: () => boolean,
  ) => Promise<boolean> | undefined;
  /** Reconcile the single Project Audio input session after canonical edits and history replay. */
  onProjectPerformanceCommit?: (request: CommittedRuntimeRevision) => void;
  onLiveOrchestraCommit?: (request: CommittedRuntimeRevision) => boolean;
  getLiveOrchestraHistoryBytes?: (retainedEntryIds: readonly string[]) => number;
  /** Returns true when the active timeline's mixer revision owns this whole commit. */
  onLiveMixerCommit?: (request: CommittedRuntimeRevision) => boolean;
  /** Queues canonical Score preparation independently of Blue Live and channel work. */
  onRuntimeScoreCommit?: (
    request: CommittedRuntimeRevision,
    gates: 'only' | 'mixed' | 'none',
    independentChannels: boolean,
  ) => void;
  resolveRuntimeScoreGateChange?: (kind: 'only' | 'mixed') => RuntimeScoreGateChange | undefined;
  onOutcome?: (outcome: ProjectRuntimeOutcome, context?: RuntimeOutcomeContext) => void;
  /**
   * Acknowledgement timeout for a single runtime operation. A timed-out
   * request is failed and recoverable, and fences the performance queue so
   * later work cannot claim authority while the late request may still
   * execute engine-side.
   */
  operationTimeoutMs?: number;
  /**
   * Resolves the canonical mixer gate vector (signature + complete values)
   * from committed state when a commit touches mixer mute/solo. Returning
   * null (no compiled catalog, mixer disabled) makes those edits
   * restart-required instead of silently skipped.
   */
  resolveMixerGates?: () => { signature: string; values: readonly number[] } | null;
}

/** Immutable document identity carried with delayed runtime notifications. */
export interface RuntimeOutcomeContext {
  readonly documentId: string;
}

interface PatchRuntimeWork {
  capability: RuntimeCapability;
  /** Unresolved operations (binding resolution happens per performance). */
  operations: RuntimeWorkOperation[];
  restartRequiredOwnerIds: string[];
}

const CAPABILITY_PRECEDENCE: Record<RuntimeCapability, number> = {
  none: 0,
  live: 1,
  'restart-required': 2,
};

const OUTCOME_PRECEDENCE: Record<ProjectRuntimeOutcomeStatus, number> = {
  applied: 0,
  pending: 1,
  'restart-required': 2,
  failed: 3,
};

const BSB_VALUE_PROPERTY_KEYS = new Set(['value', 'selected', 'selectedIndex', 'xValue', 'yValue']);

function bsbPropertyParameterId(widgetId: string, propertyKey: string): string {
  return propertyKey === 'value' ? `bsb:${widgetId}` : `bsb:${widgetId}:${propertyKey}`;
}

function mergeCapability(a: RuntimeCapability, b: RuntimeCapability): RuntimeCapability {
  return CAPABILITY_PRECEDENCE[b] > CAPABILITY_PRECEDENCE[a] ? b : a;
}

function emptyPatchWork(): PatchRuntimeWork {
  return { capability: 'none', operations: [], restartRequiredOwnerIds: [] };
}

function restartWork(ownerId: string): PatchRuntimeWork {
  return { capability: 'restart-required', operations: [], restartRequiredOwnerIds: [ownerId] };
}

function combinePatchWork(works: readonly PatchRuntimeWork[]): PatchRuntimeWork {
  const combined = emptyPatchWork();
  for (const work of works) {
    combined.capability = mergeCapability(combined.capability, work.capability);
    combined.operations.push(...work.operations);
    for (const ownerId of work.restartRequiredOwnerIds) {
      if (!combined.restartRequiredOwnerIds.includes(ownerId)) {
        combined.restartRequiredOwnerIds.push(ownerId);
      }
    }
  }
  return combined;
}

function channelValueOperation(
  ownerKey: string,
  parameterId: string,
  value: unknown,
): PatchRuntimeWork {
  if (typeof value !== 'number' || !Number.isFinite(value)) {
    return restartWork(ownerKey);
  }
  return {
    capability: 'live',
    operations: [{ kind: 'channel-value', ownerKey, parameterId, channel: '', value }],
    restartRequiredOwnerIds: [],
  };
}

function classifyBsbInterfacePatch(
  bsbPatch: BsbInterfacePatch | undefined,
  ownerKey: string,
): PatchRuntimeWork {
  if (!bsbPatch) return emptyPatchWork();

  switch (bsbPatch.type) {
    case 'selectWidget':
      return emptyPatchWork();
    case 'updateWidgetProperties': {
      const works: PatchRuntimeWork[] = [];
      for (const [propertyKey, propertyValue] of Object.entries(bsbPatch.properties)) {
        if (BSB_VALUE_PROPERTY_KEYS.has(propertyKey)) {
          works.push(
            channelValueOperation(
              ownerKey,
              bsbPropertyParameterId(bsbPatch.widgetId, propertyKey),
              typeof propertyValue === 'boolean' ? (propertyValue ? 1 : 0) : propertyValue,
            ),
          );
        } else {
          works.push(restartWork(ownerKey));
        }
      }
      return works.length > 0 ? combinePatchWork(works) : emptyPatchWork();
    }
    case 'updateSliderBankValue':
      return channelValueOperation(
        ownerKey,
        `bsb:${bsbPatch.widgetId}[${bsbPatch.sliderIndex}]`,
        bsbPatch.value,
      );
    case 'applyPreset':
      return {
        capability: 'live',
        operations: [{ kind: 'preset', ownerKey, presetUniqueId: bsbPatch.presetUniqueId }],
        restartRequiredOwnerIds: [],
      };
    default:
      return restartWork(ownerKey);
  }
}

type InstrumentUpdatePatch = Extract<
  ProjectDocumentPatch['orchestra'],
  { type: 'updateInstrument' }
>['patch'];

function classifyInstrumentPatch(patch: InstrumentUpdatePatch, ownerKey: string): PatchRuntimeWork {
  const works: PatchRuntimeWork[] = [];
  for (const key of Object.keys(patch) as Array<keyof InstrumentUpdatePatch>) {
    switch (key) {
      case 'name':
      case 'comment':
      case 'comments':
        works.push(emptyPatchWork());
        break;
      case 'bsbWidgetValues': {
        const values = patch.bsbWidgetValues;
        for (const [widgetId, value] of Object.entries(values ?? {})) {
          works.push(channelValueOperation(ownerKey, `bsb:${widgetId}`, value));
        }
        break;
      }
      case 'bsbInterface':
        works.push(classifyBsbInterfacePatch(patch.bsbInterface, ownerKey));
        break;
      case 'blueX7':
        works.push(classifyBlueX7Patch(patch.blueX7, ownerKey));
        break;
      default:
        // Unknown instrument fields may affect compiled output: fail closed.
        works.push(restartWork(ownerKey));
        break;
    }
  }
  return works.length > 0 ? combinePatchWork(works) : emptyPatchWork();
}

type BlueX7UpdatePatch = NonNullable<InstrumentUpdatePatch['blueX7']>;

function classifyBlueX7Patch(
  patch: BlueX7UpdatePatch | undefined,
  ownerKey: string,
): PatchRuntimeWork {
  if (!patch) return emptyPatchWork();

  if (patch.type === 'setCsoundPostCode') return restartWork(ownerKey);

  const intent = blueX7PatchToRuntimeIntent(patch);
  if (intent.kind === 'fixed-delta') {
    return combinePatchWork(
      intent.changes.map((change) =>
        channelValueOperation(ownerKey, `bluex7:${change.semanticKey}`, change.value),
      ),
    );
  }
  if (intent.kind === 'complete-voice' && patch.type === 'replaceVoice') {
    return {
      capability: 'live',
      operations: [
        {
          kind: 'automation',
          ownerKey,
          parameterId: 'bluex7:voice',
          operation: 'update',
          payload: { voice: structuredClone(patch.voice) },
        },
      ],
      restartRequiredOwnerIds: [],
    };
  }
  return restartWork(ownerKey);
}

type MixerChannelUpdatePatch = Extract<
  ProjectDocumentPatch['mixer'],
  { type: 'updateChannel' }
>['patch'];

const MIXER_CHANNEL_LIVE_KEYS = new Set<keyof MixerChannelUpdatePatch>([
  'level',
  'volume',
  'pan',
  'panWidth',
  'dualPanLeft',
  'dualPanRight',
  'muted',
  'solo',
]);

/** Placeholder op marking "this commit changes mixer audio gates". */
function mixerGatesMarkerOperation(): RuntimeMixerGatesOperation {
  return {
    kind: 'mixer-gates',
    ownerKey: 'mixer-gates',
    parameterId: 'gates',
    signature: '',
    values: [],
  };
}

function isMixerGatesMarker(
  operation: RuntimeWorkOperation,
): operation is RuntimeMixerGatesOperation {
  return operation.kind === 'mixer-gates';
}

export function areIndependentChannelWrites(
  works: readonly PatchRuntimeWork[],
  allowBlueX7Voice = false,
): boolean {
  return (
    works.some((work) => work.operations.length > 0) &&
    works.every(
      (work) =>
        !work.restartRequiredOwnerIds.length &&
        work.operations.every(
          (op) =>
            op.kind === 'channel-value' ||
            (allowBlueX7Voice && op.kind === 'automation' && op.parameterId === 'bluex7:voice'),
        ),
    )
  );
}

function runtimeGateChange(works: readonly PatchRuntimeWork[]): 'only' | 'mixed' | 'none' {
  if (!works.some((work) => work.operations.some(isMixerGatesMarker))) return 'none';
  return works.every(
    (work) =>
      work.restartRequiredOwnerIds.length === 0 && work.operations.every(isMixerGatesMarker),
  )
    ? 'only'
    : 'mixed';
}

function classifyMixerPatch(
  patch: NonNullable<ProjectDocumentPatch['mixer']>,
  options: PatchRuntimeClassificationOptions = {},
): PatchRuntimeWork {
  switch (patch.type) {
    case 'updateMixerPanning':
      return restartWork('mixer');
    case 'updateMixerPanLaw':
      return channelValueOperation('mixer', 'panLawDb', patch.panLawDb);
    case 'updateMixerPanBoost':
      return channelValueOperation('mixer', 'panOffCenterBoost', patch.panOffCenterBoost ? 1 : 0);
    case 'renameChannelListGroup':
      return emptyPatchWork();
    case 'updateChannel': {
      const works: PatchRuntimeWork[] = [];
      for (const key of Object.keys(patch.patch) as Array<keyof MixerChannelUpdatePatch>) {
        if (key === 'muted' || key === 'solo') {
          if (options.runtimeScoreOwned) {
            // A mixed Score candidate owns the gate-bank switch at adoption.
            works.push(emptyPatchWork());
          } else {
            // Live audio work: planCommit replaces the marker with the resolved
            // complete gate vector derived from canonical state.
            works.push({
              capability: 'live',
              operations: [mixerGatesMarkerOperation()],
              restartRequiredOwnerIds: [],
            });
          }
        } else if (key === 'stereoPanMode') {
          const mode = patch.patch.stereoPanMode;
          const numMode = mode !== undefined ? stereoPanModeToNumber(mode) : undefined;
          works.push(channelValueOperation(patch.channelId, 'stereoPanMode', numMode));
        } else if (MIXER_CHANNEL_LIVE_KEYS.has(key)) {
          works.push(channelValueOperation(patch.channelId, key, patch.patch[key]));
        } else if (key === 'name') {
          works.push(emptyPatchWork());
        } else {
          works.push(restartWork(patch.channelId));
        }
      }
      return works.length > 0 ? combinePatchWork(works) : emptyPatchWork();
    }
    case 'updateEffect': {
      const works: PatchRuntimeWork[] = [];
      const ownerKey = `effect:${patch.entryId}`;
      for (const key of Object.keys(patch.patch) as Array<keyof typeof patch.patch>) {
        if (key === 'bsbInterface') {
          works.push(classifyBsbInterfacePatch(patch.patch.bsbInterface, ownerKey));
        } else if (key === 'name' || key === 'comments') {
          works.push(emptyPatchWork());
        } else {
          works.push(restartWork(patch.entryId));
        }
      }
      return works.length > 0 ? combinePatchWork(works) : emptyPatchWork();
    }
    case 'updateSend': {
      const works: PatchRuntimeWork[] = [];
      const ownerKey = `${patch.channelId}:${patch.entryId}`;
      for (const key of Object.keys(patch.patch)) {
        if (key === 'level') {
          works.push(channelValueOperation(ownerKey, 'sendLevel', patch.patch.level));
        } else {
          works.push(restartWork(patch.entryId));
        }
      }
      return works.length > 0 ? combinePatchWork(works) : emptyPatchWork();
    }
    default:
      return restartWork('mixer');
  }
}

type OrchestraUpdatePatch = NonNullable<ProjectDocumentPatch['orchestra']>;

function classifyOrchestraPatch(patch: OrchestraUpdatePatch): PatchRuntimeWork {
  switch (patch.type) {
    case 'updateInstrumentComment':
      return emptyPatchWork();
    case 'updateInstrument':
      return classifyInstrumentPatch(patch.patch, `arrangement:${patch.assignmentId}`);
    default:
      return restartWork('orchestra');
  }
}

type BlueLiveUpdatePatch = NonNullable<ProjectDocumentPatch['blueLive']>;

function classifyBlueLivePatch(patch: BlueLiveUpdatePatch): PatchRuntimeWork {
  if (patch.type === 'renameSet') return emptyPatchWork();
  if (patch.type === 'updateTempoRepeat') {
    return {
      capability: 'live',
      operations: [{ kind: 'blue-live-repeat', ownerKey: 'blueLive' }],
      restartRequiredOwnerIds: [],
    };
  }
  return restartWork('blueLive');
}

type ScoreUpdatePatch = NonNullable<ProjectDocumentPatch['score']>;

function automationOperation(
  operation: 'create' | 'update' | 'delete',
  parameterId: string,
  payload: Record<string, unknown>,
): PatchRuntimeWork {
  return {
    capability: 'live',
    operations: [
      {
        kind: 'automation',
        ownerKey: 'score',
        parameterId,
        operation,
        payload: structuredClone(payload),
      },
    ],
    restartRequiredOwnerIds: [],
  };
}

const SCORE_COSMETIC_TYPES = new Set([
  'renameLayer',
  'renameLayerGroup',
  'setScoreObjectBackgroundColors',
  'selectLayerAutomation',
  'setAutomationLineColor',
  'setLayerHeights',
  'setLayerGroupDefaultHeight',
]);

function classifyScorePatch(
  patch: ScoreUpdatePatch,
  options: PatchRuntimeClassificationOptions = {},
): PatchRuntimeWork {
  if (isScoreObjectLeafPatch(patch) && patch.target.ownerKind === 'clips') return emptyPatchWork();
  switch (patch.type) {
    case 'renameLayer':
    case 'renameLayerGroup':
    case 'selectLayerAutomation':
    case 'setAutomationLineColor':
    case 'setScoreObjectBackgroundColors':
    case 'setLayerHeights':
    case 'setLayerGroupDefaultHeight':
      return emptyPatchWork();
    case 'createTrackInstrument':
    case 'replaceTrackInstrument':
    case 'clearTrackInstrument':
      return restartWork('score');
    case 'updateTrackInstrument':
      return classifyInstrumentPatch(
        patch.patch,
        `track:${patch.track.rootGroupId}:${patch.track.trackId}`,
      );
    case 'updateLayerState': {
      if (options.runtimeScoreOwned) {
        return emptyPatchWork();
      }
      const works: PatchRuntimeWork[] = [];
      const keys = Object.keys(patch.patch);
      for (const key of keys) {
        if (key === 'backgroundColor' || key === 'heightIndex') {
          works.push(emptyPatchWork());
        } else {
          works.push(restartWork(patch.groupId));
        }
      }
      return works.length > 0 ? combinePatchWork(works) : emptyPatchWork();
    }
    case 'updateSharedProperties': {
      if (options.runtimeScoreOwned) {
        return emptyPatchWork();
      }
      const works: PatchRuntimeWork[] = [];
      for (const key of Object.keys(patch.patch)) {
        if (key === 'name' || key === 'backgroundColor') {
          works.push(emptyPatchWork());
        } else {
          works.push(restartWork(patch.target.selectionId));
        }
      }
      return works.length > 0 ? combinePatchWork(works) : emptyPatchWork();
    }
    case 'setAutomationPoints':
      return options.runtimeScoreOwned
        ? emptyPatchWork()
        : automationOperation('update', patch.parameterId, {
            parameterId: patch.parameterId,
            points: patch.points,
          });
    case 'insertAutomationPoint':
      return options.runtimeScoreOwned
        ? emptyPatchWork()
        : automationOperation('create', patch.parameterId, {
            parameterId: patch.parameterId,
            point: patch.point,
          });
    case 'deleteAutomationPoint':
      return options.runtimeScoreOwned
        ? emptyPatchWork()
        : automationOperation('delete', patch.parameterId, {
            parameterId: patch.parameterId,
            pointIndex: patch.pointIndex,
          });
    case 'moveAutomationPoint':
      return options.runtimeScoreOwned
        ? emptyPatchWork()
        : automationOperation('update', patch.parameterId, {
            parameterId: patch.parameterId,
            pointIndex: patch.pointIndex,
            point: patch.point,
          });
    case 'setAutomationResolution':
      return options.runtimeScoreOwned
        ? emptyPatchWork()
        : automationOperation('update', patch.parameterId, {
            parameterId: patch.parameterId,
            resolutionDecimal: patch.resolutionDecimal,
          });
    default:
      return options.runtimeScoreOwned ? emptyPatchWork() : restartWork('score');
  }
}

function classifyProjectPropertiesPatch(
  patch: NonNullable<ProjectDocumentPatch['projectProperties']>,
): PatchRuntimeWork {
  const works: PatchRuntimeWork[] = [];
  for (const key of Object.keys(patch)) {
    if (key === 'title' || key === 'author') {
      works.push(emptyPatchWork());
    } else {
      works.push(restartWork('projectProperties'));
    }
  }
  return works.length > 0 ? combinePatchWork(works) : emptyPatchWork();
}

/** Internal replay-only hint. Canonical patch validation rejects this extra key at IPC. */
export interface HistoryRuntimeWorkPatch extends ProjectDocumentPatch {
  readonly historyRuntimeWork: PatchRuntimeWork;
}

export interface HistoryDormantClipsPatch extends ProjectDocumentPatch {
  readonly historyDormantClips: true;
}

interface MixerStringControlTarget {
  readonly effectId: string;
  readonly widgetId: string;
}

export type HistoryMixerStringControlPatch = ProjectDocumentPatch & {
  readonly historyMixerStringControls: readonly MixerStringControlTarget[];
};

/** Preserve the owner and property through replay. Values are read from the accepted endpoint. */
export function mixerStringControlTargets(
  patch: ProjectDocumentPatch,
): readonly MixerStringControlTarget[] {
  if ('historyMixerStringControls' in patch) {
    return (patch as HistoryMixerStringControlPatch).historyMixerStringControls;
  }
  const mixer = patch.mixer;
  if (
    Object.keys(patch).length !== 1 ||
    mixer?.type !== 'updateEffect' ||
    Object.keys(mixer.patch).length !== 1
  )
    return [];
  const bsb = mixer.patch.bsbInterface;
  if (
    bsb?.type !== 'updateWidgetProperties' ||
    Object.keys(bsb.properties).length !== 1 ||
    typeof bsb.properties.fileName !== 'string'
  )
    return [];
  return [{ effectId: mixer.entryId, widgetId: bsb.widgetId }];
}

export type HistoryMixerTopologyPatch = ProjectDocumentPatch & {
  readonly historyMixerTopology: true;
  readonly requiresRouting?: boolean;
  readonly movedEntryIds?: readonly string[];
};

export const mixerTopologyHistoryHint: HistoryMixerTopologyPatch = { historyMixerTopology: true };
export function isMixerRouteStripPatch(patch: ProjectDocumentPatch): boolean {
  const mixer = patch.mixer;
  return (
    Object.keys(patch).length === 1 &&
    mixer?.type === 'updateChannel' &&
    (mixer.patch.name !== undefined || mixer.patch.outChannel !== undefined) &&
    Object.keys(mixer.patch).every((key) =>
      ['name', 'outChannel', 'muted', 'solo', 'level', 'volume', 'pan'].includes(key),
    )
  );
}

export function isMixerTopologyRuntimePatch(patch: ProjectDocumentPatch): boolean {
  if ('historyMixerTopology' in patch) return true;
  if (Object.keys(patch).some((key) => key !== 'mixer')) return false;
  if (isMixerRouteStripPatch(patch)) return true;
  // Retain edits that own a change to the installed graph through history.
  switch (patch.mixer?.type) {
    case 'addSubChannel':
    case 'removeSubChannel':
    case 'addSend':
      return true;
    case 'updateSend':
      return patch.mixer.patch.sendChannel !== undefined || patch.mixer.patch.enabled !== undefined;
    case 'addEffectFromLibrary':
    case 'updateEffect':
    case 'removeChainEntry':
    case 'reorderChainEntry':
    case 'moveChainEntryAcrossChains':
    case 'duplicateChainEntry':
    case 'copyChainEntry':
    case 'pasteChainEntries':
      return true;
    default:
      return false;
  }
}

export function isDormantClipsCommit(patches: readonly ProjectDocumentPatch[]): boolean {
  return (
    patches.length > 0 &&
    patches.every(
      (patch) =>
        ('historyDormantClips' in patch ||
          (patch.clips && patch.clips.type !== 'place') ||
          (patch.score &&
            isScoreObjectLeafPatch(patch.score) &&
            patch.score.target.ownerKind === 'clips')) &&
        Object.keys(patch).length === 1,
    )
  );
}

/** Classifies one committed patch into runtime capability and unresolved work. */
export function extractPatchRuntimeWork(
  patch: ProjectDocumentPatch,
  options: PatchRuntimeClassificationOptions = {},
): PatchRuntimeWork {
  if ('historyDormantClips' in patch) return emptyPatchWork();
  if ('historyMixerTopology' in patch || 'historyMixerStringControls' in patch)
    return restartWork('mixer');
  if ('historyRuntimeWork' in patch) {
    const work = (patch as HistoryRuntimeWorkPatch).historyRuntimeWork;
    if (!options.runtimeScoreOwned || !work.operations.some(isMixerGatesMarker)) return work;
    // Compacted history may carry the same gate intent as a raw mixer patch.
    const operations = work.operations.filter((operation) => !isMixerGatesMarker(operation));
    return operations.length || work.restartRequiredOwnerIds.length
      ? { ...work, operations }
      : emptyPatchWork();
  }
  if (patch.scratchPad !== undefined) return emptyPatchWork();
  if (patch.globalOrc !== undefined) return restartWork('globalOrc');
  if (patch.globalSco !== undefined) return restartWork('globalSco');
  if (patch.tablesText !== undefined) return restartWork('tablesText');
  if (patch.clojureProject !== undefined) return restartWork('clojureProject');
  if (patch.projectUdo !== undefined) return restartWork('udo');
  if (patch.midiInput !== undefined) return restartWork('midiInput');
  if (patch.transport !== undefined) {
    return options.runtimeScoreOwned ? emptyPatchWork() : restartWork('transport');
  }
  if (patch.projectProperties !== undefined) {
    return classifyProjectPropertiesPatch(patch.projectProperties);
  }
  if (patch.orchestra !== undefined) return classifyOrchestraPatch(patch.orchestra);
  if (patch.mixer !== undefined) return classifyMixerPatch(patch.mixer, options);
  if (patch.blueLive !== undefined) return classifyBlueLivePatch(patch.blueLive);
  if (patch.score !== undefined) return classifyScorePatch(patch.score, options);
  if (patch.clips) {
    return patch.clips.type === 'place' && !options.runtimeScoreOwned
      ? restartWork('score')
      : emptyPatchWork();
  }
  return restartWork('unclassified');
}

export function classifyPatchRuntimeCapability(patch: ProjectDocumentPatch): RuntimeCapability {
  return extractPatchRuntimeWork(patch).capability;
}

export function classifyPatchesRuntimeCapability(
  patches: readonly ProjectDocumentPatch[],
): RuntimeCapability {
  let capability: RuntimeCapability = 'none';
  for (const patch of patches) {
    capability = mergeCapability(capability, classifyPatchRuntimeCapability(patch));
  }
  return capability;
}

function bindingKey(ownerKey: string, parameterId: string): string {
  return `${ownerKey}::${parameterId}`;
}

function outcomeFor(
  plan: RuntimeWorkPlan,
  status: ProjectRuntimeOutcomeStatus,
  ownerIds: string[],
  message?: string,
): ProjectRuntimeOutcome {
  return {
    performanceKind: plan.performanceKind,
    generation: plan.generation,
    desiredRevision: plan.revision,
    ...(status === 'applied' ? { appliedRevision: plan.revision } : {}),
    status,
    ...(message === undefined ? {} : { message }),
    affectedOwnerIds: ownerIds,
  };
}

function errorMessage(error: unknown): string {
  return error instanceof Error ? error.message : String(error);
}

interface ActivePerformance {
  kind: PerformanceKind;
  generation: number;
  client: AcknowledgedRuntimeClient;
  bindings: RuntimeBindingRegistry;
  /** Serializes plan execution in submission order. */
  chain: Promise<void>;
  lastOutcome: ProjectRuntimeOutcome | null;
  /**
   * True while a timed-out request may still execute engine-side: newer
   * plans for this generation are discarded until a new generation registers.
   */
  fenced: boolean;
  /** True when Runtime Score owns Score, audibility, automation, and transport on timeline. */
  runtimeScoreOwned: boolean;
  sharedScoreOwned: boolean;
  fixedChannels?: RuntimeScoreFixedChannels;
}

type OutstandingObligationStatus = Extract<
  ProjectRuntimeOutcomeStatus,
  'restart-required' | 'failed'
>;

interface OutstandingObligation {
  status: OutstandingObligationStatus;
  message?: string;
}

/**
 * Contract: while restart-required remains for an owner, later scalar changes
 * to that owner also await restart; the owner is not live-authorized merely
 * because a later commit restored its value. Memory is per performance kind
 * and cleared when a new generation registers (restart rebuilds bindings).
 */
function createOwnerRestartMemory(): Map<PerformanceKind, Set<string>> {
  return new Map([
    ['timeline', new Set<string>()],
    ['blueLive', new Set<string>()],
  ]);
}

export function isPannerFutureIntentParameter(ownerKey: string, parameterId: string): boolean {
  if (ownerKey === 'mixer') {
    return parameterId === 'panLawDb' || parameterId === 'panOffCenterBoost';
  }
  return (
    parameterId === 'stereoPanMode' ||
    parameterId === 'pan' ||
    parameterId === 'panWidth' ||
    parameterId === 'dualPanLeft' ||
    parameterId === 'dualPanRight'
  );
}

export class ProjectRuntimeReconciliation {
  private latestRuntimeCommit?: { documentId: string; revision: number };
  private readonly resolveRuntimeScoreGateChange: ProjectRuntimeReconciliationOptions['resolveRuntimeScoreGateChange'];
  private readonly onRuntimeScoreCommit: ProjectRuntimeReconciliationOptions['onRuntimeScoreCommit'];
  readonly onLiveOrchestraCommit: ProjectRuntimeReconciliationOptions['onLiveOrchestraCommit'];
  readonly getLiveOrchestraHistoryBytes: ProjectRuntimeReconciliationOptions['getLiveOrchestraHistoryBytes'];
  private readonly onProjectPerformanceCommit: ProjectRuntimeReconciliationOptions['onProjectPerformanceCommit'];
  private readonly previewLiveRoute: ProjectRuntimeReconciliationOptions['previewLiveRoute'];
  private readonly onLiveMixerCommit: ProjectRuntimeReconciliationOptions['onLiveMixerCommit'];
  private readonly performances = new Map<PerformanceKind, ActivePerformance>();
  private readonly onOutcome: (
    outcome: ProjectRuntimeOutcome,
    context?: RuntimeOutcomeContext,
  ) => void;
  private readonly operationTimeoutMs: number;
  private readonly resolveMixerGates:
    | (() => { signature: string; values: readonly number[] } | null)
    | null;
  private readonly restartRequiredOwners = createOwnerRestartMemory();
  private readonly outstandingObligations = new Map<
    PerformanceKind,
    Map<string, OutstandingObligation>
  >([
    ['timeline', new Map<string, OutstandingObligation>()],
    ['blueLive', new Map<string, OutstandingObligation>()],
  ]);
  private readonly closedGestures = new Set<string>();
  private readonly pendingRoutePreviews = new Set<Promise<boolean>>();
  private planCounter = 0;

  constructor(options: ProjectRuntimeReconciliationOptions = {}) {
    this.onRuntimeScoreCommit = options.onRuntimeScoreCommit;
    this.onProjectPerformanceCommit = options.onProjectPerformanceCommit;
    this.previewLiveRoute = options.previewLiveRoute;
    this.onLiveMixerCommit = options.onLiveMixerCommit;
    this.onLiveOrchestraCommit = options.onLiveOrchestraCommit;
    this.getLiveOrchestraHistoryBytes = options.getLiveOrchestraHistoryBytes;
    this.resolveRuntimeScoreGateChange = options.resolveRuntimeScoreGateChange;
    this.onOutcome = options.onOutcome ?? (() => undefined);
    this.operationTimeoutMs = options.operationTimeoutMs ?? 1000;
    this.resolveMixerGates = options.resolveMixerGates ?? null;
  }

  /** A Score-owned bank switch can confirm independent flags whose earlier direct write failed. */
  confirmRuntimeScoreMixerGates(documentId: string, revision: number, generation: number): void {
    const performance = this.performances.get('timeline');
    const obligations = this.outstandingObligations.get('timeline');
    if (
      !performance?.runtimeScoreOwned ||
      performance.generation !== generation ||
      obligations?.get('mixer-gates')?.status !== 'failed'
    )
      return;
    obligations.delete('mixer-gates');
    // A newer live plan may already be awaiting its acknowledgement. Its normal outcome then covers the repair.
    const queued = performance.chain;
    void queued.then(() => {
      const last = performance.lastOutcome;
      if (
        this.performances.get('timeline') !== performance ||
        queued !== performance.chain ||
        obligations.has('mixer-gates') ||
        last?.status !== 'failed' ||
        !last.affectedOwnerIds?.includes('mixer-gates')
      )
        return;
      const plan = this.buildPlan(
        performance,
        documentId,
        Math.max(revision, last.desiredRevision),
        emptyPatchWork(),
      );
      this.settle(performance, plan, 'applied', ['mixer-gates']);
    });
  }

  /** Registers (or replaces) a performance; newer generations clear obsolete work. */
  registerPerformance(
    kind: PerformanceKind,
    generation: number,
    client: AcknowledgedRuntimeClient,
    bindings: RuntimeBindingRegistry = new Map(),
    options: {
      readonly runtimeScoreOwned?: boolean;
      readonly sharedScoreOwned?: boolean;
      readonly fixedChannels?: RuntimeScoreFixedChannels;
    } = {},
  ): void {
    this.performances.set(kind, {
      kind,
      generation,
      client,
      bindings,
      chain: Promise.resolve(),
      lastOutcome: null,
      fenced: false,
      runtimeScoreOwned: kind === 'timeline' && Boolean(options.runtimeScoreOwned),
      sharedScoreOwned: kind === 'timeline' && Boolean(options.sharedScoreOwned),
      fixedChannels: options.fixedChannels,
    });
    this.restartRequiredOwners.get(kind)?.clear();
    this.outstandingObligations.get(kind)?.clear();
  }

  hasRuntimeCommitAfter(documentId: string, revision: number): boolean {
    return (
      this.latestRuntimeCommit?.documentId === documentId &&
      this.latestRuntimeCommit.revision > revision
    );
  }

  stopPerformance(kind: PerformanceKind): void {
    this.performances.delete(kind);
  }

  /** Replaces generation-scoped bindings at compile time; rejects stale generations. */
  rebuildBindings(
    kind: PerformanceKind,
    generation: number,
    bindings: RuntimeBindingRegistry,
  ): boolean {
    const performance = this.performances.get(kind);
    if (!performance || performance.generation !== generation) return false;
    performance.bindings = bindings;
    return true;
  }

  closeGesture(gestureId?: string): void {
    if (gestureId) {
      this.closedGestures.add(gestureId);
      if (this.closedGestures.size > 200) {
        const oldest = this.closedGestures.values().next().value;
        if (oldest) this.closedGestures.delete(oldest);
      }
    }
  }

  isGestureClosed(gestureId?: string): boolean {
    return gestureId ? this.closedGestures.has(gestureId) : false;
  }

  /**
   * Drains all pending work across active performances and marks the gesture closed.
   * Ensures in-flight previews finish before a restored or committed value is applied.
   */
  async drainPreviews(gestureId?: string): Promise<void> {
    if (gestureId) {
      this.closeGesture(gestureId);
    }

    // A preview can be appended after the first snapshot while a plan is
    // settling. Observe each active chain until no chain changed during the
    // wait, so replay cannot overtake a preview that was already submitted.
    while (true) {
      const performances = Array.from(this.performances.values());
      const chains = performances.map((performance) => performance.chain);
      await Promise.all([...chains, ...this.pendingRoutePreviews]);
      if (
        this.pendingRoutePreviews.size === 0 &&
        performances.length === this.performances.size &&
        performances.every(
          (performance, index) =>
            this.performances.get(performance.kind) === performance &&
            performance.chain === chains[index],
        )
      ) {
        return;
      }
    }
  }

  /**
   * Routes a real-time preview channel value through active performances.
   * Late preview submissions for closed gestures are rejected.
   */
  async previewChannelValue(request: {
    ownerKey?: string;
    parameterId?: string;
    channel?: string;
    value: number;
    gestureId?: string;
  }): Promise<RuntimeOperationAck> {
    return this.previewChannelValues({
      entries: [request],
      gestureId: request.gestureId,
    });
  }

  /**
   * Routes one or more real-time preview channel values through active
   * performances, coalescing multi-channel writes via applyChannelValues when
   * supported by the runtime client.
   */
  async previewChannelValues(request: {
    entries: readonly {
      ownerKey?: string;
      parameterId?: string;
      channel?: string;
      value: number;
    }[];
    gestureId?: string;
  }): Promise<RuntimeOperationAck> {
    if (request.gestureId && this.closedGestures.has(request.gestureId)) {
      return { status: 'rejected', message: 'Gesture is closed' };
    }
    let routePreview: Promise<boolean> | undefined;
    if (request.entries.length === 1 && this.previewLiveRoute) {
      const entry = request.entries[0]!;
      if (entry.ownerKey && entry.parameterId) {
        const routed = this.previewLiveRoute(
          bindingKey(entry.ownerKey, entry.parameterId),
          entry.value,
          () => !request.gestureId || !this.closedGestures.has(request.gestureId),
        );
        if (routed) {
          routePreview = routed
            .catch(() => false)
            .finally(() => {
              this.pendingRoutePreviews.delete(routePreview!);
            });
          this.pendingRoutePreviews.add(routePreview);
        }
      }
    }
    if (request.entries.length === 0) {
      return { status: 'applied' };
    }

    let anyApplied = false;
    const submittedPerformances = Array.from(this.performances.values()).map((performance) => ({
      performance,
      generation: performance.generation,
    }));
    for (const submitted of submittedPerformances) {
      const { performance, generation } = submitted;
      if (performance.fenced || (routePreview && performance.kind === 'timeline')) continue;

      const resolvedOperations: RuntimeChannelValueOperation[] = [];
      for (const entry of request.entries) {
        let channel = entry.channel;
        const ownerKey = entry.ownerKey ?? '';
        const parameterId = entry.parameterId ?? '';

        if (!channel) {
          if (!entry.ownerKey || !entry.parameterId) continue;
          const binding = performance.bindings.get(bindingKey(entry.ownerKey, entry.parameterId));
          if (binding?.kind !== 'channel') {
            if (isPannerFutureIntentParameter(entry.ownerKey, entry.parameterId)) {
              anyApplied = true;
            }
            continue;
          }
          channel = binding.channel;
        }

        resolvedOperations.push({
          kind: 'channel-value',
          ownerKey,
          parameterId,
          channel,
          value: entry.value,
        });
      }

      if (resolvedOperations.length === 0) continue;

      const live = performance.fixedChannels?.beginLive(
        resolvedOperations.map((op) => ({ name: op.channel, value: op.value })),
      );
      const execution = performance.chain
        .then(async () => {
          if (live && !(await live.ready()))
            return {
              status: 'rejected' as const,
              message: 'The previous Runtime Score mixer change is unconfirmed.',
            };
          if (request.gestureId && this.closedGestures.has(request.gestureId)) {
            return { status: 'rejected' as const, message: 'Gesture is closed' };
          }
          if (
            this.performances.get(performance.kind) !== performance ||
            performance.generation !== generation ||
            performance.fenced
          ) {
            return { status: 'rejected' as const, message: 'Performance is no longer active' };
          }
          const ack =
            resolvedOperations.length === 1
              ? await this.applyWithTimeout(performance, resolvedOperations[0]!)
              : await this.applyChannelValuesWithTimeout(
                  performance,
                  resolvedOperations,
                  generation,
                  request.gestureId,
                );
          if (ack.status === 'applied')
            for (const op of resolvedOperations) live?.applied(op.channel, op.value);
          return ack;
        })
        .finally(() => live?.finish());

      performance.chain = execution.then(
        () => undefined,
        () => undefined,
      );

      let ack: RuntimeOperationAck;
      try {
        ack = await execution;
      } catch (error) {
        ack = { status: 'rejected', message: errorMessage(error) };
      }
      if (
        ack.status === 'applied' &&
        this.performances.get(performance.kind) === performance &&
        performance.generation === generation &&
        !performance.fenced
      ) {
        anyApplied = true;
      }
    }

    const appliedRoute = routePreview ? await routePreview : false;
    return appliedRoute || anyApplied || (!routePreview && submittedPerformances.length === 0)
      ? { status: 'applied' }
      : {
          status: 'rejected',
          message: routePreview
            ? 'The mixer route control is no longer available.'
            : 'No active performance accepted the preview',
        };
  }

  getOutcome(kind: PerformanceKind): ProjectRuntimeOutcome | null {
    return this.performances.get(kind)?.lastOutcome ?? null;
  }

  /** Aggregate precedence: failed > restart-required > pending > applied. */
  getAggregateStatus(): ProjectRuntimeOutcomeStatus | null {
    let aggregate: ProjectRuntimeOutcomeStatus | null = null;
    for (const performance of this.performances.values()) {
      const status = performance.lastOutcome?.status;
      if (!status) continue;
      if (aggregate === null || OUTCOME_PRECEDENCE[status] > OUTCOME_PRECEDENCE[aggregate]) {
        aggregate = status;
      }
    }
    return aggregate;
  }

  /** Builds frozen, immutable plans for every active performance. */
  planCommit(
    request: CommittedRuntimeRevision,
    standardWorks = request.patches.map((patch) => extractPatchRuntimeWork(patch)),
    change?: RuntimeScoreGateChange,
    mixerHandled = false,
  ): RuntimeWorkPlan[] {
    const gates = runtimeGateChange(standardWorks);
    let standardCapability: RuntimeCapability = 'none';
    for (const work of standardWorks) {
      standardCapability = mergeCapability(standardCapability, work.capability);
    }
    let standardBatchWork: PatchRuntimeWork | null = null;
    let runtimeScoreBatchWork: PatchRuntimeWork | null = null;

    const plans: RuntimeWorkPlan[] = [];
    for (const performance of this.performances.values()) {
      if (mixerHandled && performance.kind === 'timeline') continue;
      if (performance.sharedScoreOwned) {
        // Shared playback owns scheduling, gates and structural feedback.
        // The ordinary writer still owns compiled controls and atomic BlueX7
        // voice changes. A whole voice is represented as an automation op.
        const operations = combinePatchWork(standardWorks).operations.filter(
          (operation) =>
            operation.kind === 'channel-value' ||
            operation.kind === 'preset' ||
            (operation.kind === 'automation' && operation.parameterId === 'bluex7:voice'),
        );
        if (operations.length) {
          plans.push(
            this.buildPlan(performance, request.documentId, request.revision, {
              capability: 'live',
              operations,
              restartRequiredOwnerIds: [],
            }),
          );
        }
        continue;
      }
      if (performance.kind === 'timeline' && performance.runtimeScoreOwned && gates !== 'only') {
        if (!runtimeScoreBatchWork) {
          const ownedWorks = request.patches.map((patch) =>
            extractPatchRuntimeWork(patch, { runtimeScoreOwned: true }),
          );
          let ownedCapability: RuntimeCapability = 'none';
          for (const work of ownedWorks) {
            ownedCapability = mergeCapability(ownedCapability, work.capability);
          }
          if (ownedCapability === 'none') continue;
          runtimeScoreBatchWork = this.resolveBatchWork(ownedWorks);
          if (!areIndependentChannelWrites(standardWorks)) {
            runtimeScoreBatchWork.operations = runtimeScoreBatchWork.operations.filter((op) => {
              if (op.kind !== 'channel-value') return true;
              const bound = this.resolveOperation(performance, op);
              return (
                bound?.kind !== 'channel-value' ||
                !performance.fixedChannels?.parameters.has(bound.channel)
              );
            });
            if (
              !runtimeScoreBatchWork.operations.length &&
              !runtimeScoreBatchWork.restartRequiredOwnerIds.length
            )
              continue;
          }
        }
        plans.push(
          this.buildPlan(performance, request.documentId, request.revision, runtimeScoreBatchWork),
        );
        continue;
      }
      if (standardCapability === 'none') continue;
      standardBatchWork ??= this.resolveBatchWork(standardWorks);
      const batch =
        change && performance.runtimeScoreOwned
          ? {
              ...standardBatchWork,
              operations: standardBatchWork.operations.map((op) =>
                isMixerGatesMarker(op) ? { ...op, change } : op,
              ),
            }
          : standardBatchWork;
      plans.push(this.buildPlan(performance, request.documentId, request.revision, batch));
    }
    return plans;
  }

  /**
   * Combines per-patch runtime work and replaces mixer-gates markers with the
   * single resolved complete-vector operation, or with restart-required work
   * when no canonical catalog can be resolved.
   */
  private resolveBatchWork(works: readonly PatchRuntimeWork[]): PatchRuntimeWork {
    const hasMarker = works.some((work) => work.operations.some(isMixerGatesMarker));
    if (!hasMarker) {
      return combinePatchWork(works);
    }

    const resolved = this.resolveMixerGates?.() ?? null;
    const rewritten: PatchRuntimeWork[] = works.map((work) => {
      if (!work.operations.some(isMixerGatesMarker)) return work;
      if (!resolved) {
        return {
          capability: mergeCapability('none', 'restart-required'),
          operations: work.operations.filter((operation) => !isMixerGatesMarker(operation)),
          restartRequiredOwnerIds: ['mixer-gates'],
        };
      }
      return {
        capability: work.capability,
        operations: work.operations.map((operation) =>
          isMixerGatesMarker(operation)
            ? { ...operation, signature: resolved.signature, values: resolved.values }
            : operation,
        ),
        restartRequiredOwnerIds: work.restartRequiredOwnerIds,
      };
    });

    // Deduplicate markers into one complete-vector operation.
    const combined = combinePatchWork(rewritten);
    const gateOperation = combined.operations.find(isMixerGatesMarker);
    if (gateOperation) {
      const withoutGates = combined.operations.filter(
        (operation) => !isMixerGatesMarker(operation),
      );
      const seen = new Set(
        combined.operations
          .filter(isMixerGatesMarker)
          .map((operation) => `${operation.signature}:${operation.values.join(',')}`),
      );
      if (seen.size <= 1) {
        combined.operations = [...withoutGates, gateOperation];
      }
      // Conflicting vectors cannot occur: every marker is resolved from the
      // same canonical snapshot within one commit.
    }
    return combined;
  }

  private buildPlan(
    performance: ActivePerformance,
    documentId: string,
    revision: number,
    batchWork: PatchRuntimeWork,
  ): RuntimeWorkPlan {
    const operations: RuntimeWorkOperation[] = [];
    const restartRequiredOwnerIds: string[] = [];
    const ownersAwaitingRestart = this.restartRequiredOwners.get(performance.kind);

    for (const operation of batchWork.operations) {
      if (operation.kind === 'blue-live-repeat') {
        if (performance.kind === 'blueLive') operations.push(operation);
        continue;
      }
      if (ownersAwaitingRestart?.has(operation.ownerKey)) {
        // Topology invalidation memory: the owner is not live-authorized
        // until its performance restarts with fresh compiled bindings.
        if (!restartRequiredOwnerIds.includes(operation.ownerKey)) {
          restartRequiredOwnerIds.push(operation.ownerKey);
        }
        continue;
      }
      const resolved = this.resolveOperation(performance, operation);
      if (resolved) {
        operations.push(Object.freeze(resolved));
      } else if (
        'parameterId' in operation &&
        isPannerFutureIntentParameter(operation.ownerKey, operation.parameterId)
      ) {
        // Panning-disabled future intent: when no panner binding was compiled
        // (e.g. Mixer panning is disabled or channel has no panner graph),
        // save the setting without unresolved live writes or demanding restart.
        continue;
      } else if (!restartRequiredOwnerIds.includes(operation.ownerKey)) {
        restartRequiredOwnerIds.push(operation.ownerKey);
      }
    }
    for (const ownerId of batchWork.restartRequiredOwnerIds) {
      if (!restartRequiredOwnerIds.includes(ownerId)) {
        restartRequiredOwnerIds.push(ownerId);
      }
    }

    this.planCounter += 1;
    return Object.freeze({
      planId: `plan-${this.planCounter}`,
      documentId,
      revision,
      performanceKind: performance.kind,
      generation: performance.generation,
      operations: Object.freeze(operations),
      restartRequiredOwnerIds: Object.freeze(restartRequiredOwnerIds),
    });
  }

  private resolveOperation(
    performance: ActivePerformance,
    operation: RuntimeWorkOperation,
  ): RuntimeWorkOperation | null {
    if (operation.kind === 'preset') return operation;
    if (operation.kind === 'blue-live-repeat') {
      return performance.kind === 'blueLive' ? operation : null;
    }

    if (operation.kind === 'mixer-gates') {
      const binding = performance.bindings.get(
        bindingKey(operation.ownerKey, operation.parameterId),
      );
      return binding?.kind === 'mixer-gates' && binding.signature === operation.signature
        ? { ...operation, expectedGeneration: performance.generation }
        : null;
    }

    const binding = performance.bindings.get(bindingKey(operation.ownerKey, operation.parameterId));
    if (operation.kind === 'channel-value') {
      return binding?.kind === 'channel' ? { ...operation, channel: binding.channel } : null;
    }

    const supported =
      binding?.kind === 'automation' &&
      ((operation.operation === 'create' && binding.supportsCreate) ||
        (operation.operation === 'update' && binding.supportsUpdate) ||
        (operation.operation === 'delete' && binding.supportsDelete));
    return supported ? operation : null;
  }

  /**
   * Classifies a committed transition, queues immutable plans per active
   * performance, and resolves with the final outcome per performance.
   * Stopped performances receive no outcomes and no writes; cosmetic-only
   * transitions leave existing outcome state untouched.
   */
  async reconcileCommit(request: CommittedRuntimeRevision): Promise<ProjectRuntimeOutcome[]> {
    const sourceOnly = this.onLiveOrchestraCommit?.(request) ?? false;
    if (isDormantClipsCommit(request.patches)) return [];
    this.latestRuntimeCommit = { documentId: request.documentId, revision: request.revision };
    const mixerHandled = sourceOnly || (this.onLiveMixerCommit?.(request) ?? false);
    const works = request.patches.map((patch) => extractPatchRuntimeWork(patch));
    // Structural Undo may carry a broad restart marker. Observe committed state
    // directly so it can disarm Repeat even without a typed Repeat patch.
    this.onProjectPerformanceCommit?.(request);
    const gates = runtimeGateChange(works);
    const timeline = this.performances.get('timeline');
    const change =
      timeline?.runtimeScoreOwned && gates !== 'none'
        ? this.resolveRuntimeScoreGateChange?.(gates)
        : undefined;
    const independent = Boolean(timeline?.runtimeScoreOwned && areIndependentChannelWrites(works));
    if (!mixerHandled) this.onRuntimeScoreCommit?.(request, gates, independent);
    const plans = this.planCommit(request, works, change, mixerHandled);
    if (plans.length === 0) return [];

    const outcomes = await Promise.all(plans.map((plan) => this.enqueuePlan(plan, independent)));
    return outcomes.filter((outcome): outcome is ProjectRuntimeOutcome => outcome !== null);
  }

  private enqueuePlan(
    plan: RuntimeWorkPlan,
    independent: boolean,
  ): Promise<ProjectRuntimeOutcome | null> {
    const performance = this.performances.get(plan.performanceKind);
    if (!performance) return Promise.resolve(null);

    const pendingOutcome = this.outcomeWithOutstandingObligations(performance, plan, 'pending', [
      ...plan.restartRequiredOwnerIds,
    ]);
    performance.lastOutcome = pendingOutcome;
    this.onOutcome(pendingOutcome, { documentId: plan.documentId });

    const live = independent
      ? performance.fixedChannels?.beginLive(
          plan.operations.flatMap((op) =>
            op.kind === 'channel-value' ? [{ name: op.channel, value: op.value }] : [],
          ),
          BigInt(plan.revision) + 1n,
        )
      : undefined;
    const execution = performance.chain
      .then(async () => {
        if (live && !(await live.ready())) {
          if (this.isObsolete(performance, plan)) return null;
          return this.settle(
            performance,
            plan,
            'failed',
            plan.operations.map((op) => op.ownerKey),
            'The previous Runtime Score mixer change is unconfirmed.',
          );
        }
        if (this.isObsolete(performance, plan)) return null;
        if (performance.fenced) {
          // A prior watchdog timeout left engine state ambiguous. Skip the
          // work, but say so: silently dropping plans made every later live
          // edit look applied while the performance never received it.
          const skippedOutcome = outcomeFor(
            plan,
            'restart-required',
            [],
            'Live synchronization is paused for this performance; restart playback to apply changes',
          );
          performance.lastOutcome = skippedOutcome;
          this.onOutcome(skippedOutcome, { documentId: plan.documentId });
          return null as ProjectRuntimeOutcome | null;
        }
        return this.processPlan(performance, plan, live?.applied);
      })
      .finally(() => live?.finish());
    performance.chain = execution.then(
      () => undefined,
      () => undefined,
    );
    return execution;
  }

  private async processPlan(
    performance: ActivePerformance,
    plan: RuntimeWorkPlan,
    applied?: (name: string, value: number) => void,
  ): Promise<ProjectRuntimeOutcome | null> {
    const touchedOwnerIds = [...new Set(plan.operations.map((operation) => operation.ownerKey))];

    for (let index = 0; index < plan.operations.length; index += 1) {
      if (this.isObsolete(performance, plan)) {
        // Obsolete generation: discard silently so stale work never reports
        // applied against a newer performance.
        return null;
      }
      const operation = plan.operations[index]!;
      if (operation.kind === 'channel-value' && performance.client.applyChannelValues) {
        const batch: RuntimeChannelValueOperation[] = [operation];
        while (index + 1 < plan.operations.length) {
          const next = plan.operations[index + 1]!;
          if (next.kind !== 'channel-value') break;
          batch.push(next);
          index += 1;
        }
        if (batch.length > 1) {
          const batchOwnerIds = [...new Set(batch.map((entry) => entry.ownerKey))];
          let ack: RuntimeOperationAck;
          try {
            ack = await this.applyChannelValuesWithTimeout(performance, batch, plan.generation);
          } catch (error) {
            if (this.isObsolete(performance, plan)) return null;
            return this.settle(performance, plan, 'failed', batchOwnerIds, errorMessage(error));
          }
          if (ack.status === 'rejected') {
            if (this.isObsolete(performance, plan)) return null;
            return this.settle(
              performance,
              plan,
              'failed',
              batchOwnerIds,
              ack.message ?? 'Engine rejected the runtime operation',
            );
          }
          if (applied) for (const entry of batch) applied(entry.channel, entry.value);
          continue;
        }
      }

      let ack: RuntimeOperationAck;
      try {
        ack = await this.applyWithTimeout(performance, operation);
      } catch (error) {
        if (this.isObsolete(performance, plan)) return null;
        return this.settle(performance, plan, 'failed', [operation.ownerKey], errorMessage(error));
      }
      if (ack.status === 'rejected') {
        if (this.isObsolete(performance, plan)) return null;
        return this.settle(
          performance,
          plan,
          'failed',
          [operation.ownerKey],
          ack.message ?? 'Engine rejected the runtime operation',
        );
      }
      if (operation.kind === 'channel-value') applied?.(operation.channel, operation.value);
    }

    if (this.isObsolete(performance, plan)) return null;
    if (plan.restartRequiredOwnerIds.length > 0) {
      return this.settle(
        performance,
        plan,
        'restart-required',
        [...plan.restartRequiredOwnerIds],
        'Compiled content requires a performance restart',
      );
    }
    return this.settle(performance, plan, 'applied', touchedOwnerIds);
  }

  private isObsolete(performance: ActivePerformance, plan: RuntimeWorkPlan): boolean {
    return (
      this.performances.get(performance.kind) !== performance ||
      performance.generation !== plan.generation
    );
  }

  private raceWithTimeout(
    performance: ActivePerformance,
    send: (isPending: () => boolean) => Promise<RuntimeOperationAck>,
    channels?: readonly string[],
  ): Promise<RuntimeOperationAck> {
    let expired = false;
    const apply = send(() => !expired);
    if (this.operationTimeoutMs <= 0) return apply;
    return new Promise<RuntimeOperationAck>((resolve, reject) => {
      const timer = setTimeout(() => {
        expired = true;
        if (!channels || !performance.fixedChannels?.fenceTimedOutWrite(channels)) {
          performance.fenced = true;
        }
        reject(new Error(`Runtime operation timed out after ${this.operationTimeoutMs}ms`));
      }, this.operationTimeoutMs);
      apply.then(
        (ack) => {
          clearTimeout(timer);
          resolve(ack);
        },
        (error: unknown) => {
          clearTimeout(timer);
          reject(error);
        },
      );
    });
  }

  private applyWithTimeout(
    performance: ActivePerformance,
    operation: RuntimeWorkOperation,
  ): Promise<RuntimeOperationAck> {
    return this.raceWithTimeout(
      performance,
      () => performance.client.applyOperation(operation),
      operation.kind === 'channel-value' ? [operation.channel] : undefined,
    );
  }

  private checkActiveExecution(
    performance: ActivePerformance,
    expectedGeneration: number,
    gestureId?: string,
  ): RuntimeOperationAck | null {
    if (gestureId && this.closedGestures.has(gestureId)) {
      return { status: 'rejected', message: 'Gesture is closed' };
    }
    if (
      this.performances.get(performance.kind) !== performance ||
      performance.generation !== expectedGeneration ||
      performance.fenced
    ) {
      return { status: 'rejected', message: 'Performance is no longer active' };
    }
    return null;
  }

  private async applyChannelValuesWithTimeout(
    performance: ActivePerformance,
    operations: readonly RuntimeChannelValueOperation[],
    expectedGeneration: number = performance.generation,
    gestureId?: string,
  ): Promise<RuntimeOperationAck> {
    const dedupedByChannel = new Map<string, RuntimeChannelValueOperation>();
    for (const op of operations) {
      if (dedupedByChannel.has(op.channel)) {
        dedupedByChannel.delete(op.channel);
      }
      dedupedByChannel.set(op.channel, op);
    }
    const entries = [...dedupedByChannel.values()];
    if (entries.length === 1) {
      const guardAck = this.checkActiveExecution(performance, expectedGeneration, gestureId);
      if (guardAck) return guardAck;
      return this.applyWithTimeout(performance, entries[0]!);
    }
    if (performance.client.applyChannelValues) {
      const isExecutionCurrent = () =>
        this.checkActiveExecution(performance, expectedGeneration, gestureId) === null;
      for (let offset = 0; offset < entries.length; offset += MAX_BATCH_CHANNELS) {
        const guardAck = this.checkActiveExecution(performance, expectedGeneration, gestureId);
        if (guardAck) return guardAck;
        const chunk = entries.slice(offset, offset + MAX_BATCH_CHANNELS);
        const ack =
          chunk.length === 1
            ? await this.applyWithTimeout(performance, chunk[0]!)
            : await this.raceWithTimeout(
                performance,
                (isPending) =>
                  performance.client.applyChannelValues!(
                    chunk,
                    () => isPending() && isExecutionCurrent(),
                  ),
                chunk.map((op) => op.channel),
              );
        const postGuardAck = this.checkActiveExecution(performance, expectedGeneration, gestureId);
        if (postGuardAck) return postGuardAck;
        if (ack.status === 'rejected') return ack;
      }
      return { status: 'applied' };
    }
    for (const op of entries) {
      const guardAck = this.checkActiveExecution(performance, expectedGeneration, gestureId);
      if (guardAck) return guardAck;
      const ack = await this.applyWithTimeout(performance, op);
      if (ack.status === 'rejected') return ack;
    }
    return { status: 'applied' };
  }

  private settle(
    performance: ActivePerformance,
    plan: RuntimeWorkPlan,
    status: ProjectRuntimeOutcomeStatus,
    ownerIds: string[],
    message?: string,
  ): ProjectRuntimeOutcome {
    const obligations = this.outstandingObligations.get(performance.kind);
    if (status === 'failed') {
      for (const ownerId of plan.restartRequiredOwnerIds) {
        this.recordObligation(
          obligations,
          ownerId,
          'restart-required',
          'Compiled content requires a performance restart',
        );
      }
      for (const ownerId of ownerIds) {
        this.recordObligation(obligations, ownerId, 'failed', message);
      }
    }
    if (status === 'restart-required') {
      // Remember the owners so later scalar changes to them also await
      // restart; memory clears when a new generation registers.
      const owners = this.restartRequiredOwners.get(performance.kind);
      for (const ownerId of plan.restartRequiredOwnerIds) {
        owners?.add(ownerId);
        this.recordObligation(
          obligations,
          ownerId,
          'restart-required',
          message ?? 'Compiled content requires a performance restart',
        );
      }
    }
    if (status === 'applied') {
      for (const ownerId of ownerIds) {
        const obligation = obligations?.get(ownerId);
        if (obligation?.status === 'failed') obligations?.delete(ownerId);
      }
    }
    const outcome = this.outcomeWithOutstandingObligations(
      performance,
      plan,
      status,
      ownerIds,
      message,
    );
    performance.lastOutcome = outcome;
    this.onOutcome(outcome, { documentId: plan.documentId });
    return outcome;
  }

  private recordObligation(
    obligations: Map<string, OutstandingObligation> | undefined,
    ownerId: string,
    status: OutstandingObligationStatus,
    message?: string,
  ): void {
    if (!obligations) return;
    const previous = obligations.get(ownerId);
    if (!previous || OUTCOME_PRECEDENCE[status] > OUTCOME_PRECEDENCE[previous.status]) {
      obligations.set(ownerId, { status, ...(message === undefined ? {} : { message }) });
    } else if (previous.message === undefined && message !== undefined) {
      obligations.set(ownerId, { ...previous, message });
    }
  }

  private outcomeWithOutstandingObligations(
    performance: ActivePerformance,
    plan: RuntimeWorkPlan,
    status: ProjectRuntimeOutcomeStatus,
    ownerIds: string[],
    message?: string,
  ): ProjectRuntimeOutcome {
    const obligations = this.outstandingObligations.get(performance.kind);
    let effectiveStatus = status;
    let outstandingMessage: string | undefined;
    for (const obligation of obligations?.values() ?? []) {
      if (OUTCOME_PRECEDENCE[obligation.status] > OUTCOME_PRECEDENCE[effectiveStatus]) {
        effectiveStatus = obligation.status;
        outstandingMessage = obligation.message;
      } else if (
        OUTCOME_PRECEDENCE[obligation.status] === OUTCOME_PRECEDENCE[effectiveStatus] &&
        outstandingMessage === undefined
      ) {
        outstandingMessage = obligation.message;
      }
    }

    const affectedOwnerIds = [...new Set([...ownerIds, ...(obligations?.keys() ?? [])])];
    return outcomeFor(
      plan,
      effectiveStatus,
      affectedOwnerIds,
      effectiveStatus === status ? message : (outstandingMessage ?? message),
    );
  }
}
