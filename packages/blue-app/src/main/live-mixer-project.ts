import { routeStartup, type RouteStrip } from './live-routing-reconciliation';
import {
  BSBGroup,
  Effect,
  Send,
  compileLiveMixerEffect,
  buildMixerRouteGraph,
  computeMixerGateState,
  type BlueData,
  type LiveMixerCompileOptions,
  type LiveMixerManifest,
  type Channel,
  type Mixer,
  type Parameter,
} from '@blue/data';
import {
  assignBsbWidgetSnapshotId,
  readGraphEditorMetadata,
  restoreGraphEditorMetadata,
  getBsbWidgetSnapshotId,
  getKnownMixerEntrySnapshotId,
  getMixerChannelSnapshotId,
  getMixerEntrySnapshotId,
} from '../shared/project-editor/identity';
import { transferHistoryNodeIds } from '../shared/project-editor/history-node-identity';
import type { LiveMixerIssue, LiveMixerStartup, MixerEndpoint } from './live-mixer-reconciliation';

export const compileLiveMixer: LiveMixerCompileOptions = {
  effectIdentity: getKnownMixerEntrySnapshotId,
  widgetIdentity: getBsbWidgetSnapshotId,
  coldBank: true,
};

// The runtime uses editor IDs to match an installed effect and its automated
// widgets. A model-only copy would give them new IDs at the next Score edit.
export function snapshotInstalledMixer(mixer: Mixer): Mixer {
  const copy = mixer.deepCopy('history') as Mixer;
  transferHistoryNodeIds(mixer, copy, (source, target) =>
    restoreGraphEditorMetadata(target, readGraphEditorMetadata(source)),
  );
  return copy;
}

/**
 * Rebuild scheduling against the installed mixer layout, with current curves
 * for compatible owners. A route edit has its own publication and cannot
 * change the Csound symbols seen by this Score compilation.
 */
export function projectInstalledMixer(installed: Mixer, authored: Mixer): Mixer {
  const projection = snapshotInstalledMixer(installed);
  projection.setExtraRenderTime(authored.getExtraRenderTime());
  const ownerParameters = (mixer: Mixer) => {
    const result = new Map<string, readonly Parameter[]>();
    for (const channel of [
      ...mixer.getAllSourceChannels(),
      ...mixer.getSubChannels(),
      mixer.getMaster(),
    ]) {
      result.set('channel:' + channel.getRuntimeIdentity(), [
        channel.getLevelParameter(),
        channel.getPanParameter(),
        channel.getPanWidthParameter(),
        channel.getDualPanLeftParameter(),
        channel.getDualPanRightParameter(),
      ]);
      for (const entry of [...channel.getPreEffects(), ...channel.getPostEffects()]) {
        if (entry instanceof Effect)
          result.set('effect:' + mixerEffectIdentity(entry), entry.getParameters());
        else if (entry instanceof Send)
          result.set('send:' + entry.getRuntimeIdentity(), entry.getParameters());
      }
    }
    return result;
  };
  const current = ownerParameters(authored);
  for (const [owner, parameters] of ownerParameters(projection)) {
    for (const parameter of parameters) {
      const next = current
        .get(owner)
        ?.find(
          (p) => p.getUniqueId() === parameter.getUniqueId() && p.getName() === parameter.getName(),
        );
      if (!next) continue;
      // The Score publisher writes this value only when retiring a lane.
      if (!next.isAutomationEnabled()) parameter.setFixedValue(next.getFixedValue());
      parameter.setAutomationEnabled(next.isAutomationEnabled());
      parameter.setResolutionDecimal(next.getResolutionDecimal());
      parameter.setCurve(next.getCurve());
      parameter.setPoints(next.getPoints());
    }
  }
  return projection;
}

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
  routing = false,
): MixerEndpoint {
  const mixer = data.getMixer();
  if (!mixer.isEnabled()) return [];
  const channels = projectMixerChannels(data);
  const graph = routing ? buildMixerRouteGraph(mixer) : undefined;
  const gates = graph && computeMixerGateState(graph);
  const targets = new Map(
    graph?.edges.map((e) => [e.entryIdentity, gates!.gates[e.gateOrdinal] ?? 0]),
  );
  const outputs = new Map(
    graph?.nodes.map((n) => [
      n.identity,
      Number(gates!.channels[n.ordinal]?.outputIncluded ?? false),
    ]),
  );
  const sources = mixer.getAllSourceChannels().length;
  const sites = new Map(
    channels.flatMap((channel, index) =>
      (['pre', 'post'] as const).map((chain) => {
        const id = channel.getRuntimeIdentity();
        const role =
          index < sources ? 'source' : channel === mixer.getMaster() ? 'master' : 'return';
        const identity = channel.getAssociation().trim()
          ? 'association:' + channel.getAssociation().trim()
          : 'channel:' + (role === 'return' ? 'sub' : role) + ':' + id;
        const strip: RouteStrip | undefined = routing
          ? {
              id,
              role,
              muted: channel.isMuted(),
              solo: channel.isSolo(),
              name: channel.getName(),
              editorId: getMixerChannelSnapshotId(channel),
              output: role === 'master' ? null : channel.getOutChannel() || 'Master',
              ordinal: role === 'source' ? index : role === 'return' ? index - sources : 0,
              levelDb: channel.getLevel(),
              pan: channel.getPan(),
              stereoPanMode:
                role === 'return' &&
                mixer.isPanningEnabled() &&
                Number(data.getProjectProperties().channels) === 2
                  ? channel.getStereoPanMode()
                  : undefined,
              gate: outputs.get(identity) ?? 1,
              automated: [
                ...(channel.getLevelParameter().isAutomationEnabled() ? ['level', 'volume'] : []),
                ...(channel.getPanParameter().isAutomationEnabled() ? ['pan'] : []),
              ],
            }
          : undefined;
        const key = `${channel.getRuntimeIdentity()}:${chain}`;
        const entries = (chain === 'pre' ? channel.getPreEffects() : channel.getPostEffects()).map(
          (entry) => {
            if (!(entry instanceof Effect)) {
              return {
                id: entry.getRuntimeIdentity(),
                kind: 'send' as const,
                ...(routing && {
                  editorId: getMixerEntrySnapshotId(entry),
                  amount: entry.getLevel(),
                  automated: entry.getLevelParameter().isAutomationEnabled(),
                  automatedAmount: entry.getLevelParameter().getValue(beat),
                  gate: targets.get('send:' + entry.getRuntimeIdentity()) ?? 0,
                }),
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
        return [key, { key, entries, ...(strip && { strip }) }] as const;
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
  onIssue: ((issue: LiveMixerIssue) => void) | undefined,
  data: BlueData,
): LiveMixerStartup | undefined {
  if (!manifest || !documentId) return undefined;
  const sends = new Map(manifest.routing?.sends.map((send) => [send.id, send]));
  const channels = manifest.routing ? projectMixerChannels(data) : [];
  const authoredStrips = new Map(
    channels.map((channel) => [channel.getRuntimeIdentity(), channel]),
  );
  const authoredSends = new Map(
    channels.flatMap((channel) =>
      [...channel.getPreEffects(), ...channel.getPostEffects()].flatMap((entry) =>
        entry instanceof Send ? [[entry.getRuntimeIdentity(), entry] as const] : [],
      ),
    ),
  );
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
                ...(entry.kind === 'send' &&
                  manifest.routing && {
                    editorId: authoredSends.has(entry.id)
                      ? getMixerEntrySnapshotId(authoredSends.get(entry.id)!)
                      : undefined,
                    automated: authoredSends
                      .get(entry.id)
                      ?.getLevelParameter()
                      .isAutomationEnabled(),
                    amount: sends.get(entry.id)?.amount,
                    gate: sends.get(entry.id)?.gate,
                  }),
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
    routing: manifest.routing,
    endpoint: manifest.sites.map(({ channelId, chain, entries }) => {
      const channel = authoredStrips.get(channelId);
      const strip = manifest.routing && routeStartup(manifest.routing, channelId);
      return {
        key: `${channelId}:${chain}`,
        ...(strip && {
          strip: {
            ...strip,
            ...(channel && {
              editorId: getMixerChannelSnapshotId(channel),
              muted: channel.isMuted(),
              solo: channel.isSolo(),
            }),
          },
        }),
        entries: entries.map(({ id }) => owners.get(id)!.entry),
      };
    }),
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
    getMixerChannelSnapshotId(channel);
    for (const entry of [...channel.getPreEffects(), ...channel.getPostEffects()]) {
      getMixerEntrySnapshotId(entry);
      if (entry instanceof Effect) visit(entry.getGraphicInterface().getRootGroup());
    }
  }
}
