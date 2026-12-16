import type { ProjectDocumentPatch } from '../shared/project-editor/contract';
import { Send, readLiveMixerEffectStringValue, type Effect } from '@blue/data';
import {
  getBsbWidgetSnapshotId,
  getKnownMixerEntrySnapshotId,
  getMixerChannelSnapshotId,
} from '../shared/project-editor/identity';
import type { EngineBridge } from './engine-bridge';
import { findMixerEffect, liveMixerMoveIdentity, projectMixerChannels } from './live-mixer-project';
import {
  extractPatchRuntimeWork,
  isMixerRouteStripPatch,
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
  const routes = bridge.canReconcileLiveMixerRoutes?.() ?? bridge.hasLiveMixerRouting?.();
  const routedSendKeys = new Set<string>();
  if (routes) {
    for (const channel of projectMixerChannels(data)) {
      const channelId = getMixerChannelSnapshotId(channel);
      for (const entry of [...channel.getPreEffects(), ...channel.getPostEffects()]) {
        if (!(entry instanceof Send)) continue;
        const entryId = getKnownMixerEntrySnapshotId(entry);
        if (
          entryId &&
          (bridge.hasScopedSend?.(channelId, entryId) ||
            entry.getLevelParameter().isAutomationEnabled())
        ) {
          routedSendKeys.add(`${channelId}:${entryId}`);
        }
      }
    }
  }
  const isRoute = (patch: ProjectDocumentPatch) => {
    if (isMixerTopologyRuntimePatch(patch)) {
      const requiresRouting =
        isMixerRouteStripPatch(patch) ||
        (patch as HistoryMixerTopologyPatch).requiresRouting === true;
      return !requiresRouting || Boolean(routes);
    }
    if (!routes) return false;
    const edit = patch.mixer;
    if (edit && Object.keys(patch).length === 1) {
      if (edit.type === 'updateSend') {
        // The routed block applies committed fixed values. Existing automation
        // continues through the startup lane for that Send identity.
        return routedSendKeys.has(`${edit.channelId}:${edit.entryId}`);
      }
      if (
        edit.type === 'updateChannel' &&
        Object.keys(edit.patch).every((k) =>
          [
            'muted',
            'solo',
            'name',
            'outChannel',
            'level',
            'volume',
            'pan',
            'stereoPanMode',
          ].includes(k),
        )
      ) {
        if (edit.patch.stereoPanMode !== undefined)
          return bridge.hasDynamicReturn?.(edit.channelId) ?? false;
        return true;
      }
    }
    if ('historyRuntimeWork' in patch) {
      const work = (patch as HistoryRuntimeWorkPatch).historyRuntimeWork;
      return (
        !work.restartRequiredOwnerIds.length &&
        !!work.operations.length &&
        work.operations.every(
          (op) =>
            op.kind === 'mixer-gates' ||
            (op.kind === 'channel-value' &&
              (op.parameterId === 'sendLevel'
                ? routedSendKeys.has(op.ownerKey)
                : ['level', 'volume', 'pan'].includes(op.parameterId) ||
                  bridge.hasDynamicReturn?.(op.ownerKey))),
        )
      );
    }
    return false;
  };
  const mixerOnly = patches.length > 0 && patches.every((patch, i) => scalar[i] || isRoute(patch));
  const valuesOnly = scalar.length > 0 && scalar.every(Boolean);
  // A combined Score and Mixer edit can carry a gate even when the Score
  // also needs reconciliation. The routed mixer owns the audible gate.
  const includesGates =
    routes &&
    patches.some((patch) =>
      extractPatchRuntimeWork(patch).operations.some((op) => op.kind === 'mixer-gates'),
    );
  const handled =
    (valuesOnly || patches.some(isRoute) || includesGates) &&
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
