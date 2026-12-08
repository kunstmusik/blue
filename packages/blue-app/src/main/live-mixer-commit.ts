import { readLiveMixerEffectStringValue, type Effect } from '@blue/data';
import type { ProjectDocumentPatch } from '../shared/project-editor/contract';
import { getBsbWidgetSnapshotId } from '../shared/project-editor/identity';
import type { EngineBridge } from './engine-bridge';
import { findMixerEffect, liveMixerMoveIdentity } from './live-mixer-project';
import {
  extractPatchRuntimeWork,
  isMixerTopologyRuntimePatch,
  mixerStringControlTargets,
  type CommittedRuntimeRevision,
  type HistoryMixerTopologyPatch,
  type HistoryRuntimeWorkPatch,
} from './project-runtime-reconciliation';
import type { ProjectSession } from './project-session';

export function reconcileLiveMixerCommit(
  bridge: EngineBridge | null | undefined,
  readProject: ProjectSession['read'],
  { documentId, revision, patches, mixerHistory }: CommittedRuntimeRevision,
): boolean {
  const current = readProject();
  if (!current.data || current.documentId !== documentId || current.revision !== revision)
    return false;
  const data = current.data;
  if (!bridge?.acceptsLiveMixerEdits(documentId)) return false;
  void bridge
    .refreshLiveMixerAutomation(data, () => {
      const latest = readProject();
      return latest.documentId === documentId && latest.revision === revision;
    })
    ?.catch((error: unknown) => console.error('[mixer] Effect automation update failed', error));
  const moved = patches
    .flatMap((patch) => {
      if ('historyMixerTopology' in patch)
        return (patch as HistoryMixerTopologyPatch).movedEntryIds ?? [];
      const edit = patch.mixer;
      return edit &&
        (edit.type === 'reorderChainEntry' || edit.type === 'moveChainEntryAcrossChains') &&
        edit.entryId
        ? [edit.entryId]
        : [];
    })
    .map((id) => liveMixerMoveIdentity(data, id));
  const valueOwners = new Set<string>();
  const fileSelectors = new Map<
    string,
    { effectId: string; effect: Effect; widgetId: string; value: string }
  >();
  const acceptsStrings = bridge.acceptsMixerStringControls(documentId);
  const isScalarEffectPatch = (patch: ProjectDocumentPatch) => {
    const strings = acceptsStrings ? mixerStringControlTargets(patch) : [];
    if (strings.length) {
      const values = strings.flatMap(({ effectId, widgetId }) => {
        const effect = findMixerEffect(data, effectId)?.entry;
        if (!effect) return [];
        const value = readLiveMixerEffectStringValue(effect, widgetId, getBsbWidgetSnapshotId);
        return value === undefined ? [] : [{ effectId, effect, widgetId, value }];
      });
      if (values.length !== strings.length) return false;
      for (const target of values)
        fileSelectors.set(JSON.stringify([target.effectId, target.widgetId]), target);
      return true;
    }
    if (
      Object.keys(patch).every((key) => key === 'mixer') &&
      patch.mixer?.type === 'updateEffect' &&
      Object.keys(patch.mixer.patch).every((key) =>
        ['bsbInterface', 'comments', 'name'].includes(key),
      )
    ) {
      const control = patch.mixer.patch.bsbInterface;
      if (
        control?.type === 'updateWidgetProperties' &&
        Object.values(control.properties).some(
          (value) => typeof value !== 'number' && typeof value !== 'boolean',
        )
      )
        return false;
      if (extractPatchRuntimeWork(patch).capability === 'restart-required') return false;
      valueOwners.add(patch.mixer.entryId);
      return true;
    }
    if ('historyRuntimeWork' in patch) {
      const { operations, restartRequiredOwnerIds } = (patch as HistoryRuntimeWorkPatch)
        .historyRuntimeWork;
      if (
        !restartRequiredOwnerIds.length &&
        operations.length > 0 &&
        operations.every((op) => op.kind === 'channel-value' && op.ownerKey.startsWith('effect:'))
      ) {
        for (const op of operations) valueOwners.add(op.ownerKey.slice('effect:'.length));
        return true;
      }
    }
    return false;
  };
  const scalar = patches.map(isScalarEffectPatch);
  const mixerOnly =
    patches.length > 0 &&
    patches.every((patch, i) => scalar[i] || isMixerTopologyRuntimePatch(patch));
  const valuesOnly = scalar.length > 0 && scalar.every(Boolean);
  const handled =
    (valuesOnly || patches.some(isMixerTopologyRuntimePatch)) &&
    bridge.reconcileLiveMixer(
      data,
      documentId,
      revision,
      mixerOnly,
      moved,
      valuesOnly,
      mixerHistory,
    );
  for (const { effectId, effect, widgetId, value } of fileSelectors.values()) {
    void bridge
      .writeLiveMixerEffectString(effect, widgetId, value, () => {
        const latest = readProject();
        if (latest.documentId !== documentId || !latest.data) return false;
        const current = findMixerEffect(latest.data, effectId)?.entry;
        return (
          current === effect &&
          readLiveMixerEffectStringValue(effect, widgetId, getBsbWidgetSnapshotId) === value
        );
      })
      .catch((error: unknown) =>
        console.error('[mixer] Effect file selection write failed', error),
      );
  }
  for (const id of valueOwners) {
    const target = findMixerEffect(data, id);
    if (!target) continue;
    const values = target.entry
      .getParameters()
      .filter((parameter) => !parameter.isAutomationEnabled())
      .map((parameter) => ({
        parameterId: parameter.getUniqueId(),
        value: parameter.getFixedValue(),
      }));
    void bridge
      .writeLiveMixerEffectValues(target.entry, values, () => {
        const latest = readProject();
        if (latest.documentId !== documentId || !latest.data) return false;
        const entry = findMixerEffect(latest.data, id)?.entry;
        if (entry !== target.entry) return false;
        return values.every(({ parameterId, value }) =>
          entry
            .getParameters()
            .some(
              (parameter) =>
                parameter.getUniqueId() === parameterId &&
                !parameter.isAutomationEnabled() &&
                parameter.getFixedValue() === value,
            ),
        );
      })
      .catch((error: unknown) => console.error('[mixer] Effect control write failed', error));
  }
  return handled;
}
