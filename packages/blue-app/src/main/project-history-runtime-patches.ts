import type { BlueData } from '@blue/data';
import { computeStructuralInversePatches } from './project-history-patch-algebra';
import type { ProjectDocumentPatch } from '../shared/project-editor/contract';
import {
  extractPatchRuntimeWork,
  isDormantClipsCommit,
  isMixerTopologyRuntimePatch,
  mixerTopologyHistoryHint,
  mixerStringControlTargets,
  type HistoryMixerStringControlPatch,
  type HistoryMixerTopologyPatch,
  type HistoryDormantClipsPatch,
  type HistoryRuntimeWorkPatch,
  type RuntimeWorkOperation,
} from './project-runtime-reconciliation';

export const dormantClipsHint: HistoryDormantClipsPatch = { historyDormantClips: true };

function operationKey(operation: RuntimeWorkOperation): string {
  return JSON.stringify([
    operation.kind,
    operation.ownerKey,
    'parameterId' in operation ? operation.parameterId : '',
    operation.kind === 'automation'
      ? 'resolutionDecimal' in operation.payload
        ? 'resolution'
        : 'points' in operation.payload
          ? 'points'
          : 'voice' in operation.payload
            ? 'voice'
            : [operation.operation, operation.payload.pointIndex, operation.payload.point]
      : '',
  ]);
}

function compactMixerIntent(
  patches: readonly ProjectDocumentPatch[],
): HistoryMixerTopologyPatch | null {
  if (patches.length === 0 || !patches.every(isMixerTopologyRuntimePatch)) return null;
  if (
    !patches.some(
      (patch) =>
        patch.mixer &&
        (patch.mixer.type !== 'updateEffect' ||
          extractPatchRuntimeWork(patch).capability === 'restart-required'),
    )
  ) {
    const retained = patches.find((patch) => 'historyMixerTopology' in patch);
    return (retained as HistoryMixerTopologyPatch | undefined) ?? null;
  }
  const movedEntryIds = patches.flatMap(({ mixer }) =>
    mixer &&
    (mixer.type === 'reorderChainEntry' || mixer.type === 'moveChainEntryAcrossChains') &&
    mixer.entryId
      ? [mixer.entryId]
      : [],
  );
  return movedEntryIds.length
    ? { ...mixerTopologyHistoryHint, movedEntryIds }
    : mixerTopologyHistoryHint;
}

function stringMixerIntent(
  patches: readonly ProjectDocumentPatch[],
): HistoryMixerStringControlPatch | null {
  const controls = patches.map(mixerStringControlTargets);
  if (controls.length === 0 || controls.some((group) => group.length === 0)) return null;
  return { historyMixerStringControls: controls.flat() };
}

/** Presets can change compiled file paths in addition to live numeric controls. */
export function bsbPresetFileRestartHint(
  data: BlueData,
  patches: readonly ProjectDocumentPatch[],
): HistoryRuntimeWorkPatch | null {
  const owners = new Set<string>();
  for (const { orchestra, score } of patches) {
    let preset: ProjectDocumentPatch;
    if (
      orchestra?.type === 'updateInstrument' &&
      orchestra.patch.bsbInterface?.type === 'applyPreset'
    ) {
      preset = {
        orchestra: { ...orchestra, patch: { bsbInterface: orchestra.patch.bsbInterface } },
      };
    } else if (
      score?.type === 'updateTrackInstrument' &&
      score.patch.bsbInterface?.type === 'applyPreset'
    ) {
      preset = { score: { ...score, patch: { bsbInterface: score.patch.bsbInterface } } };
    } else continue;

    // The inverse contains a file-name edit only when the preset changes that widget.
    for (const inverse of computeStructuralInversePatches(data, [preset]) ?? []) {
      const edit =
        inverse.orchestra?.type === 'updateInstrument'
          ? inverse.orchestra.patch.bsbInterface
          : inverse.score?.type === 'updateTrackInstrument'
            ? inverse.score.patch.bsbInterface
            : undefined;
      if (edit?.type === 'updateWidgetProperties' && 'fileName' in edit.properties) {
        for (const owner of extractPatchRuntimeWork(inverse).restartRequiredOwnerIds) {
          owners.add(owner);
        }
      }
    }
  }
  return owners.size
    ? {
        historyRuntimeWork: {
          capability: 'restart-required',
          operations: [],
          restartRequiredOwnerIds: [...owners],
        },
      }
    : null;
}

/** A structural fallback rebuilds the Score. Gate reconciliation reads restored canonical flags. */
export function structuralRuntimeInverse(
  forward: readonly ProjectDocumentPatch[],
): ProjectDocumentPatch[] {
  if (isDormantClipsCommit(forward)) return [dormantClipsHint];
  const mixer = stringMixerIntent(forward) ?? compactMixerIntent(forward);
  if (mixer) return [mixer];
  const structural: ProjectDocumentPatch = { orchestra: { type: 'structuralChange' } as never };
  for (const patch of forward) {
    const gate = extractPatchRuntimeWork(patch).operations.find((op) => op.kind === 'mixer-gates');
    if (gate) {
      const restoredGates: HistoryRuntimeWorkPatch = {
        historyRuntimeWork: { capability: 'live', operations: [gate], restartRequiredOwnerIds: [] },
      };
      return [structural, restoredGates];
    }
  }
  return [structural];
}

/** Retain endpoint runtime intent, never restart-only code/XML payloads or repeated publications. */
export function compactHistoryRuntimePatches(
  patches: readonly ProjectDocumentPatch[],
  prefer: 'first' | 'last' = 'last',
): ProjectDocumentPatch[] {
  if (isDormantClipsCommit(patches)) return [dormantClipsHint];
  const mixer = stringMixerIntent(patches) ?? compactMixerIntent(patches);
  if (mixer) return [mixer];
  const seen = new Set<string>(),
    restart = new Set<string>(),
    result: ProjectDocumentPatch[] = [];
  const ordered = prefer === 'last' ? [...patches].reverse() : patches;
  for (const patch of ordered) {
    const strings = stringMixerIntent([patch]);
    if (strings) {
      if (prefer === 'last') result.unshift(strings);
      else result.push(strings);
      continue;
    }
    const work = extractPatchRuntimeWork(patch);
    work.restartRequiredOwnerIds.forEach((owner) => restart.add(owner));
    const operations = work.operations.filter((operation) => {
      const key = operationKey(operation);
      if (operation.kind === 'automation' && operation.operation !== 'update') return true;
      if (seen.has(key)) return false;
      seen.add(key);
      return true;
    });
    if (!operations.length) continue;
    const retained: ProjectDocumentPatch | HistoryRuntimeWorkPatch =
      operations.length === work.operations.length && !work.restartRequiredOwnerIds.length
        ? patch
        : ({
            historyRuntimeWork: {
              capability: 'live',
              operations: structuredClone(operations),
              restartRequiredOwnerIds: [],
            },
          } satisfies HistoryRuntimeWorkPatch);
    if (prefer === 'last') result.unshift(retained);
    else result.push(retained);
  }
  if (restart.size) {
    const marker: HistoryRuntimeWorkPatch = {
      historyRuntimeWork: {
        capability: 'restart-required',
        operations: [],
        restartRequiredOwnerIds: [...restart],
      },
    };
    result.push(marker);
  }
  return result;
}
