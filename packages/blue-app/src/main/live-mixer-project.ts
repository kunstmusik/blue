import {
  BSBGroup,
  Effect,
  compileLiveMixerEffect,
  type BlueData,
  type LiveMixerCompileOptions,
  type LiveMixerManifest,
  type Channel,
} from '@blue/data';
import {
  assignBsbWidgetSnapshotId,
  getBsbWidgetSnapshotId,
  getKnownMixerEntrySnapshotId,
  getMixerChannelSnapshotId,
  getMixerEntrySnapshotId,
} from '../shared/project-editor/identity';
import type { LiveMixerIssue, LiveMixerStartup, MixerEndpoint } from './live-mixer-reconciliation';

export const compileLiveMixer: LiveMixerCompileOptions = {
  effectIdentity: getKnownMixerEntrySnapshotId,
  widgetIdentity: getBsbWidgetSnapshotId,
  get coldBank() {
    return process.env.BLUE_LIVE_MIXER_COLD_PROBE !== '0';
  },
};

export function projectMixerChannels(data: BlueData): Channel[] {
  const mixer = data.getMixer();
  return [...mixer.getAllSourceChannels(), ...mixer.getSubChannels(), mixer.getMaster()];
}

export function mixerEffectIdentity(effect: Effect): string {
  return getKnownMixerEntrySnapshotId(effect) ?? effect.getRuntimeIdentity();
}

export function findMixerEffect(data: BlueData, effectId: string) {
  for (const channel of projectMixerChannels(data)) {
    for (const chainKind of ['pre', 'post'] as const) {
      const chain = chainKind === 'pre' ? channel.getPreEffects() : channel.getPostEffects();
      const entry = chain.find(
        (item): item is Effect => item instanceof Effect && mixerEffectIdentity(item) === effectId,
      );
      if (entry) {
        return {
          channel,
          chain,
          entry,
          effectId,
          ref: {
            channelId: getMixerChannelSnapshotId(channel),
            chain: chainKind,
            entryId: effectId,
          },
        };
      }
    }
  }
  return null;
}

export function liveMixerMoveIdentity(data: BlueData, id: string): string {
  for (const channel of projectMixerChannels(data)) {
    for (const entry of [...channel.getPreEffects(), ...channel.getPostEffects()]) {
      if (getKnownMixerEntrySnapshotId(entry) !== id) continue;
      return entry instanceof Effect ? id : entry.getRuntimeIdentity();
    }
  }
  return id;
}

export function mixerEndpoint(
  data: BlueData,
  order: MixerEndpoint = [],
  beat = data.getRenderStartTime(),
): MixerEndpoint {
  const mixer = data.getMixer();
  if (!mixer.isEnabled()) return [];
  const channels = projectMixerChannels(data);
  const sites = new Map(
    channels.flatMap((channel) =>
      (['pre', 'post'] as const).map((chain) => {
        const key = `${channel.getRuntimeIdentity()}:${chain}`;
        const entries = (chain === 'pre' ? channel.getPreEffects() : channel.getPostEffects()).map(
          (entry) => {
            if (!(entry instanceof Effect)) {
              return {
                id: entry.getRuntimeIdentity(),
                kind: 'send' as const,
                definitionKey: entry.getSendChannel() || 'Master',
                enabled: entry.isEnabled(),
              };
            }
            const id = mixerEffectIdentity(entry);
            const compiled = compileLiveMixerEffect(entry, {
              ownerId: id,
              beat,
              widgetIdentity: getBsbWidgetSnapshotId,
            });
            const mixer = Number(data.getProjectProperties().channels);
            const { inputs, outputs } = compiled;
            const incompatibleChannels =
              inputs !== mixer || outputs !== mixer ? { inputs, outputs, mixer } : undefined;
            const cold = incompatibleChannels
              ? undefined
              : {
                  opcode: compiled.opcode,
                  source: compiled.definition,
                  stereo: outputs > 1,
                  numeric: compiled.numericBindings,
                  strings: compiled.stringBindings,
                };
            return {
              id,
              kind: 'effect' as const,
              definitionKey: compiled.definitionKey,
              enabled: entry.isEnabled(),
              hasDsp: compiled.definition.trim().length > 0,
              stringBindings: compiled.stringBindings,
              numericValues: entry.getParameters().flatMap((parameter) =>
                parameter.isAutomationEnabled()
                  ? []
                  : [
                      {
                        id: parameter.getUniqueId(),
                        value: parameter.getFixedValue(),
                      },
                    ],
              ),
              name: entry.getName(),
              cold,
              incompatibleChannels,
              coldInstrumentSource: cold ? compiled.instrumentDefinition : undefined,
              numericBindings: new Map(
                compiled.numericBindings.map(({ id, channel }) => [id, channel]),
              ),
            };
          },
        );
        return [key, { key, entries }] as const;
      }),
    ),
  );
  return orderMixerEndpoint([...sites.values()], order);
}

export function orderMixerEndpoint(endpoint: MixerEndpoint, order: MixerEndpoint): MixerEndpoint {
  const sites = new Map(endpoint.map((site) => [site.key, site]));
  const ordered = order.flatMap(({ key }) => {
    const site = sites.get(key);
    sites.delete(key);
    return site ? [site] : [];
  });
  return [...ordered, ...sites.values()];
}

export function liveMixerStartup(
  manifest: LiveMixerManifest | undefined,
  documentId: string | null,
  revision: number,
  onIssue?: (issue: LiveMixerIssue) => void,
): LiveMixerStartup | undefined {
  if (!manifest || !documentId) return undefined;
  const reactivatable = new Set(manifest.reactivatableSlots);
  const owners = new Map(
    manifest.sites.flatMap(({ entries }) =>
      entries.map(
        (entry) =>
          [
            entry.id,
            {
              token: entry.slot,
              ...(entry.kind === 'effect'
                ? {
                    reactivatable: entry.slot !== null && reactivatable.has(entry.slot),
                    bindings: new Map(
                      entry.numericBindings.map(({ id, channel }) => [id, channel]),
                    ),
                    strings: new Map(entry.stringBindings.map(({ id, channel }) => [id, channel])),
                  }
                : {}),
              entry: {
                id: entry.id,
                kind: entry.kind,
                enabled: entry.enabled,
                definitionKey: entry.kind === 'effect' ? entry.definitionKey : entry.target,
                ...(entry.kind === 'effect' ? { hasDsp: entry.definition.trim().length > 0 } : {}),
              },
            },
          ] as const,
      ),
    ),
  );
  return {
    documentId,
    revision,
    coldInstrumentBank: manifest.coldInstrumentBank,
    endpoint: manifest.sites.map(({ channelId, chain, entries }) => ({
      key: `${channelId}:${chain}`,
      entries: entries.map(({ id }) => owners.get(id)!.entry),
    })),
    owners,
    onIssue,
  };
}

/** Register graph-local IDs before BlueData is detached for compilation. */
export function ensureMixerEditorIdentities(data: BlueData) {
  const visit = (group: BSBGroup) => {
    for (const widget of group.getChildren()) {
      assignBsbWidgetSnapshotId(widget, widget.id);
      if (widget instanceof BSBGroup) visit(widget);
    }
  };
  for (const channel of projectMixerChannels(data)) {
    for (const entry of [...channel.getPreEffects(), ...channel.getPostEffects()]) {
      if (!(entry instanceof Effect)) continue;
      getMixerEntrySnapshotId(entry);
      visit(entry.getGraphicInterface().getRootGroup());
    }
  }
}
