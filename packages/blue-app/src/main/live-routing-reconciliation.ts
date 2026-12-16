import {
  buildLiveRoutingPlan,
  computeMixerGateState,
  Mixer,
  type LiveMixerRoutingManifest,
  type LiveRoutingPlan,
  type LiveRoutingSend,
  type MixerRouteEdge,
  type StereoPanMode,
} from '@blue/data';
import { MIXER_BYPASS_TOKEN_FLAG } from '@blue/engine-client';
import type {
  MixerRoutingStatus,
  MixerRouteStrip,
  MixerRouteSend,
  MixerRoutingGraph,
  MixerRoutingControl,
} from '@blue/engine-client';
import type { MixerEndpoint, MixerEndpointSite } from './live-mixer-reconciliation';
import type { MixerRouteAutomationControl } from './score-automation-runtime-sync';

export interface RouteStrip {
  readonly id: string;
  readonly editorId?: string;
  readonly role: 'source' | 'return' | 'master';
  readonly name: string;
  readonly output: string | null;
  readonly ordinal: number;
  readonly levelDb: number;
  readonly pan: number;
  readonly stereoPanMode?: StereoPanMode;
  readonly gate: number;
  readonly muted?: boolean;
  readonly solo?: boolean;
  readonly automated?: readonly string[];
}
export interface RouteMeterOwner {
  readonly stripId: string;
  readonly displayName: string;
  readonly incarnation: string;
}
export interface RoutedMixer {
  readonly graph: MixerRoutingGraph;
  readonly chains: number[][];
  readonly stripOwners: Map<string, MixerRouteStrip>;
  readonly sendOwners: Map<string, MixerRouteSend>;
}
export function sameStrip(a?: RouteStrip, b?: RouteStrip, ignoreGates = false) {
  return (
    a === b ||
    (!!a &&
      !!b &&
      a.id === b.id &&
      a.name === b.name &&
      a.output === b.output &&
      a.ordinal === b.ordinal &&
      a.levelDb === b.levelDb &&
      a.pan === b.pan &&
      (a.stereoPanMode ?? 'balance') === (b.stereoPanMode ?? 'balance') &&
      (ignoreGates || (a.gate === b.gate && a.muted === b.muted && a.solo === b.solo)))
  );
}
export function routeStartup(manifest: LiveMixerRoutingManifest, id: string): RouteStrip {
  const strip = manifest.strips.find((s) => s.id === id)!;
  return { ...strip, output: manifest.strips.find((s) => s.slot === strip.output)?.name ?? null };
}
const role = { source: 0, return: 1, master: 2 } as const;
function reserve(used: Set<number>, first: number, capacity: number) {
  for (let slot = first; slot < first + capacity; slot++)
    if (!used.has(slot)) {
      used.add(slot);
      return slot;
    }
  throw new RoutingCapacityError(
    'Live Mixer routing capacity is full. Undo a route or remove a Send to free a slot.',
  );
}
export class RoutingCapacityError extends Error {}

function routeGateTargets(plan: LiveRoutingPlan, strips: ReadonlyMap<string, RouteStrip>) {
  if (![...strips.values()].some(({ muted, solo }) => muted !== undefined || solo !== undefined))
    return undefined;
  const byId = new Map(plan.strips.map((strip) => [strip.id, strip]));
  const ordinals = new Map(plan.processingOrder.map((id, ordinal) => [id, ordinal] as const));
  const edges: MixerRouteEdge[] = [];
  const outputGates = new Map<string, number>();
  const sendGates = new Map<string, number>();
  const nodes = plan.processingOrder.map((id, ordinal) => {
    const strip = byId.get(id)!;
    const state = strips.get(id)!;
    const addEdge = (
      kind: 'send' | 'output',
      entryId: string,
      target: string | null,
      index: number,
      chainKind: 'pre' | 'post',
      enabled: boolean,
    ) => {
      const gateOrdinal = edges.length;
      edges.push({
        kind,
        entryIdentity: entryId,
        gateOrdinal,
        sourceOrdinal: ordinal,
        chainKind,
        chainIndex: index,
        targetOrdinal: target === null ? ordinal : ordinals.get(target)!,
        targetName: target === null ? 'Master' : byId.get(target)!.name,
        enabled,
      });
      (kind === 'output' ? outputGates : sendGates).set(entryId, gateOrdinal);
    };
    for (const [index, send] of strip.sends.entries()) {
      addEdge('send', send.id, send.targetId, index, send.tap ?? 'post', send.enabled);
    }
    addEdge('output', strip.id, strip.outputId, -1, 'post', true);
    return {
      ordinal,
      kind: strip.role === 'return' ? ('sub' as const) : strip.role,
      identity: id,
      name: strip.name,
      muted: state.muted ?? false,
      solo: state.solo ?? false,
    };
  });
  const { gates } = computeMixerGateState({
    nodes,
    edges,
    mixerEnabled: true,
    hasUnresolvedRoutes: false,
    acyclic: true,
  });
  return {
    output: (id: string) => gates[outputGates.get(id)!],
    send: (id: string) => gates[sendGates.get(id)!],
  };
}

type Binding = Omit<MixerRoutingControl, 'sequence' | 'fence' | 'value'>;

interface MixerTokenOwner {
  readonly token: number | null;
  readonly removed?: true;
}

/** A bypassed slot remains reserved for its installed processor. */
export function effectChainToken(owner: MixerTokenOwner | undefined, enabled: boolean) {
  if (!owner || owner.token === null || owner.removed) return undefined;
  return enabled ? owner.token : owner.token | MIXER_BYPASS_TOKEN_FLAG;
}

/** One session owns the maps. Preparation is speculative. Only a performed receipt installs a map. */
export class LiveRoutingReconciliation {
  private confirmed: RoutedMixer;
  private nextIncarnation = 2n;
  private readonly pinned: Set<string>;
  private readonly startupStripIds: ReadonlySet<string>;
  private readonly compiledSends: ReadonlyMap<string, string>;
  private confirmedSendKeys = new Map<string, string>();
  private automatedSendIds = new Set<string>();
  private automatedControls = new Set<string>();
  private bindings = new Map<string, Binding>();
  private meters = new Map<string, RouteMeterOwner>();
  constructor(
    private readonly startup: LiveMixerRoutingManifest,
    private readonly status: MixerRoutingStatus,
    endpoint: MixerEndpoint,
    owners: ReadonlyMap<string, MixerTokenOwner> = new Map(),
  ) {
    if (
      !status.ready ||
      status.audibleRevision !== 0n ||
      !status.snapshot ||
      status.snapshot.chains.length !== 512 ||
      status.strips.length !== startup.strips.length ||
      status.sends.length !== startup.sends.length
    )
      throw Error('Live routing startup layout was not confirmed.');
    this.pinned = new Set(startup.namedIngress);
    this.startupStripIds = new Set(startup.strips.map((strip) => strip.id));
    this.compiledSends = new Map(
      startup.sends.flatMap(({ id, amountChannel }) =>
        amountChannel ? [[id, amountChannel] as const] : [],
      ),
    );
    const stripOwners = new Map<string, MixerRouteStrip>();
    const sendOwners = new Map<string, MixerRouteSend>();
    for (const s of startup.strips) {
      const owner = status.strips.find((x) => x.slot === s.slot);
      if (
        !owner ||
        owner.incarnation !== 1n ||
        owner.role !== role[s.role] ||
        owner.output !== (s.output ?? 65535)
      )
        throw Error('Live routing startup strip mismatch.');
      stripOwners.set(s.id, owner);
    }
    for (const s of startup.sends) {
      const owner = status.sends.find((x) => x.token === s.token);
      if (
        !owner ||
        owner.incarnation !== 1n ||
        owner.enabled !== s.enabled ||
        owner.destination !== s.destination
      )
        throw Error('Live routing startup Send mismatch.');
      sendOwners.set(s.id, owner);
    }
    // Verify the actual chain placement before any channel, gate or meter
    // can be bound. Disabled Sends still occupy their startup tokens.
    const chains = Array.from({ length: 512 }, (): number[] => []);
    for (const site of endpoint) {
      const strip = site.strip && stripOwners.get(site.strip.id);
      if (!strip) throw Error('Missing routing startup owner.');
      const chain = chains[strip.slot * 2 + Number(site.key.endsWith(':post'))]!;
      for (const entry of site.entries) {
        const token =
          entry.kind === 'send' ? sendOwners.get(entry.id)?.token : owners.get(entry.id)?.token;
        if (token === undefined) throw Error('Missing routing startup token.');
        if (token !== null) chain.push(token);
      }
    }
    if (
      status.snapshot.chains.some(
        (row, i) =>
          row.length !== chains[i]!.length || row.some((token, j) => token !== chains[i]![j]),
      )
    )
      throw Error('Live routing startup chains differ from the compiled mix.');
    this.confirmed = { graph: status, stripOwners, sendOwners, chains };
    this.automatedSendIds = new Set(
      endpoint.flatMap(({ entries }) =>
        entries.filter((entry) => entry.kind === 'send' && entry.automated).map(({ id }) => id),
      ),
    );
    this.adopt(this.confirmed, endpoint);
  }
  // Controls may have moved since publication. Audio ownership and tap destinations cannot.
  matches(status: MixerRoutingGraph, graph = this.confirmed.graph) {
    return (
      status.ingressEpoch === graph.ingressEpoch &&
      status.strips.length === graph.strips.length &&
      status.sends.length === graph.sends.length &&
      graph.strips.every((s, i) => {
        const peer = status.strips[i]!;
        return (
          peer.slot === s.slot &&
          peer.incarnation === s.incarnation &&
          peer.role === s.role &&
          peer.output === s.output
        );
      }) &&
      graph.sends.every((s) =>
        status.sends.some(
          (peer) =>
            peer.token === s.token &&
            peer.incarnation === s.incarnation &&
            peer.destination === s.destination &&
            peer.enabled === s.enabled,
        ),
      )
    );
  }
  releasesRouteCapacity(next: RoutedMixer): boolean {
    return (
      [...this.confirmed.stripOwners.keys()].some((id) => !next.stripOwners.has(id)) ||
      [...this.confirmed.sendOwners.keys()].some((id) => !next.sendOwners.has(id))
    );
  }

  get chains() {
    return this.confirmed.chains;
  }
  get meterOwners() {
    return this.meters;
  }
  binding(key: string, authored?: MixerEndpoint) {
    const send = this.confirmedSendKeys.get(key);
    if (
      send &&
      (this.automatedSendIds.has(send) ||
        (authored && !this.hasAuthoredSendKey(key, authored, send)))
    )
      return undefined;
    return this.automatedControls.has(key) ? undefined : this.bindings.get(key);
  }

  compiledSendBinding(key: string, authored: MixerEndpoint): string | undefined {
    const current = this.confirmedSendKeys.get(key);
    if (
      !current ||
      this.automatedSendIds.has(current) ||
      !this.hasAuthoredSendKey(key, authored, current)
    )
      return undefined;
    return this.compiledSends.get(current);
  }

  private hasAuthoredSendKey(key: string, authored: MixerEndpoint, id?: string): boolean {
    return authored.some(
      ({ strip, entries }) =>
        strip?.editorId &&
        entries.some(
          (entry) =>
            entry.kind === 'send' &&
            entry.editorId &&
            (!id || entry.id === id) &&
            key === `${strip.editorId}:${entry.editorId}::sendLevel`,
        ),
    );
  }

  isScopedSend(id: string): boolean {
    return !this.compiledSends.has(id);
  }

  ownsControl(key: string, authored: MixerEndpoint): boolean {
    // A routing session owns the timeline Send namespace, including stale paths
    // that must not escape to an old compiled channel registry.
    if (key.endsWith('::sendLevel') || this.bindings.has(key) || this.automatedControls.has(key))
      return true;
    return authored.some(
      ({ strip }) =>
        strip?.editorId &&
        !this.startupStripIds.has(strip.id) &&
        ['level', 'volume', 'pan'].some((field) => key === `${strip.editorId}::${field}`),
    );
  }

  automationName(control: MixerRouteAutomationControl, plan = this.confirmed): string | undefined {
    const { runtimeId } = control;
    if (control.kind === 'send') {
      const owner = plan.sendOwners.get(runtimeId);
      if (!owner || this.status.sends.some(({ token }) => token === owner.token)) return undefined;
      return `blue_route_send_${owner.token}_${owner.incarnation}`;
    }
    const owner = plan.stripOwners.get(runtimeId);
    if (!owner || this.startupStripIds.has(runtimeId)) return undefined;
    const field = control.key.endsWith('::pan') ? 'pan' : 'level';
    return `blue_route_${field}_${owner.slot}_${owner.incarnation}`;
  }

  /** Keep compiled lanes on their installed channels and fence automated previews. */
  updateAutomation(controls: readonly MixerRouteAutomationControl[]) {
    this.automatedSendIds = new Set(
      controls
        .filter(({ kind, automated }) => kind === 'send' && automated)
        .map(({ runtimeId }) => runtimeId),
    );
    const scoped = controls.filter(({ kind, runtimeId }) =>
      kind === 'send' ? this.isScopedSend(runtimeId) : !this.startupStripIds.has(runtimeId),
    );
    const pending = scoped.filter(({ automated }) => automated);
    const released = scoped.filter(
      ({ automated, key }) => !automated && this.automatedControls.has(key),
    );
    this.automatedControls = new Set(
      pending.flatMap(({ key, kind }) =>
        kind === 'strip' && key.endsWith('::level')
          ? [key, key.replace(/::level$/, '::volume')]
          : [key],
      ),
    );
    return { pending, released };
  }

  adopt(next: RoutedMixer, endpoint: MixerEndpoint) {
    this.confirmed = next;
    this.bindings.clear();
    this.meters.clear();
    this.confirmedSendKeys.clear();
    for (const site of endpoint) {
      const s = site.strip;
      if (!s?.editorId) continue;
      const native = next.stripOwners.get(s.id);
      if (!native) continue;
      const { slot, incarnation } = native;
      if (s.role === 'return' && site.key.endsWith(':pre')) {
        this.meters.set(`route_${slot}_${incarnation}`, {
          stripId: s.editorId,
          displayName: s.name,
          incarnation: incarnation.toString(),
        });
      }
      if (!this.startupStripIds.has(s.id)) {
        for (const [parameter, kind] of [
          ['level', 1],
          ['volume', 1],
          ['pan', 2],
        ] as const) {
          this.bindings.set(s.editorId + '::' + parameter, { slot, incarnation, kind });
        }
      }
      for (const entry of site.entries) {
        const owner = next.sendOwners.get(entry.id);
        if (!owner || !entry.editorId) continue;
        const key = `${s.editorId}:${entry.editorId}::sendLevel`;
        this.confirmedSendKeys.set(key, entry.id);
        if (!this.isScopedSend(entry.id)) continue;
        this.bindings.set(key, {
          slot: owner.token,
          incarnation: owner.incarnation,
          kind: 0,
        });
      }
    }
  }

  /** Preserve reserved source ingress even when it has no authored strip. */
  align(endpoint: MixerEndpoint, initial: MixerEndpoint) {
    const current = new Map(endpoint.map((site) => [site.key, site]));
    const ordered: MixerEndpointSite[] = [];
    for (const site of initial) {
      const edited = current.get(site.key);
      if (edited) ordered.push(edited);
      else if (site.strip?.role === 'source') ordered.push(site);
      current.delete(site.key);
    }
    return [...ordered, ...current.values()];
  }

  plan(endpoint: MixerEndpoint, owners: ReadonlyMap<string, MixerTokenOwner>): RoutedMixer {
    const channels = endpoint
      .filter((site) => site.key.endsWith(':pre'))
      .map((site) => site.strip!);
    if (channels.some((s) => !s)) throw Error('Mixer routing metadata is unavailable.');
    const entriesByStrip = new Map<string, LiveRoutingSend[]>();
    const entryOwners = new Set<string>();
    const siteKeys = new Set<string>();
    for (const site of endpoint) {
      if (!site.strip || siteKeys.has(site.key))
        throw Error('Mixer processor sites must be unique.');
      siteKeys.add(site.key);
      const id = site.strip.id;
      const sends = entriesByStrip.get(id) ?? [];
      for (const entry of site.entries) {
        if (entryOwners.has(entry.id))
          throw Error('Mixer chain entries require unique owner identities.');
        entryOwners.add(entry.id);
        if (entry.kind === 'send')
          sends.push({
            id: entry.id,
            destination: entry.definitionKey,
            amount: entry.amount ?? 1,
            enabled: entry.enabled,
            tap: site.key.endsWith(':pre') ? 'pre' : 'post',
          });
      }
      entriesByStrip.set(id, sends);
    }
    const plan = buildLiveRoutingPlan(
      channels.map((strip) => ({
        ...strip,
        output: strip.output ?? undefined,
        sends: entriesByStrip.get(strip.id) ?? [],
      })),
    );
    const gates = routeGateTargets(plan, new Map(channels.map((strip) => [strip.id, strip])));
    const outputIds = new Map(plan.strips.map(({ id, outputId }) => [id, outputId]));
    const destinations = new Map(
      plan.strips.flatMap(({ sends }) => sends.map((send) => [send.id, send.targetId] as const)),
    );
    for (const fixed of this.startup.strips) {
      if (
        fixed.role === 'return' &&
        this.pinned.has(fixed.id) &&
        !channels.some((c) => c.id === fixed.id && c.name === fixed.name)
      ) {
        throw Error(
          'An installed instrument writes directly to ' +
            fixed.name +
            '. Undo the edit or reopen audio after correcting the reference.',
        );
      }
    }
    const unresolvedWriter = channels.find(
      ({ role, name }) =>
        role === 'return' &&
        this.startup.unmappedIngress?.includes(Mixer.getSubChannelVar(name, 0)),
    );
    if (unresolvedWriter)
      throw Error(
        `An installed instrument references the compiled destination ${unresolvedWriter.name}. Reopen audio to bind this return.`,
      );
    // Startup slots have compiled input and control bindings. A restored
    // startup strip may reclaim its own slot with a new incarnation.
    const startupSlots = new Map(this.startup.strips.map(({ id, slot }) => [id, slot]));
    const used = new Set([
      ...startupSlots.values(),
      ...this.confirmed.graph.strips.map((s) => s.slot),
    ]);
    const usedSends = new Set(
      [...this.startup.sends, ...this.confirmed.graph.sends].map((s) => s.token),
    );
    for (const strip of channels) {
      const active = this.confirmed.stripOwners.get(strip.id);
      // The v1 dynamic bus has one pan coordinate. Stereo and dual pan
      // require compiled width or independent left/right control channels.
      if (
        strip.role === 'return' &&
        !startupSlots.has(strip.id) &&
        strip.stereoPanMode &&
        strip.stereoPanMode !== 'balance'
      ) {
        throw Error(
          'The new return needs additional pan controls. Choose Balance or reopen project audio.',
        );
      }
      if (!active && strip.role !== 'return')
        throw Error('The source layout has changed. Reopen audio to use these routes.');
    }
    const slots = new Map<string, number>();
    for (const strip of channels) {
      const slot =
        this.confirmed.stripOwners.get(strip.id)?.slot ??
        startupSlots.get(strip.id) ??
        reserve(used, 0, this.status.maxStrips);
      slots.set(strip.id, slot);
    }
    const stripOwners = new Map<string, MixerRouteStrip>();
    const sendOwners = new Map<string, MixerRouteSend>();
    const strips = channels
      .sort((a, b) => role[a.role] - role[b.role] || a.ordinal - b.ordinal)
      .map((s) => {
        const strip = {
          slot: slots.get(s.id)!,
          role: role[s.role],
          output: s.role === 'master' ? 65535 : slots.get(outputIds.get(s.id)!)!,
          incarnation: this.confirmed.stripOwners.get(s.id)?.incarnation ?? this.nextIncarnation++,
          levelDb: s.automated?.includes('level')
            ? (this.confirmed.stripOwners.get(s.id)?.levelDb ?? s.levelDb)
            : s.levelDb,
          pan: s.automated?.includes('pan')
            ? (this.confirmed.stripOwners.get(s.id)?.pan ?? s.pan)
            : s.pan,
          gate: gates?.output(s.id) ?? s.gate,
        };
        stripOwners.set(s.id, strip);
        return strip;
      });
    const chains = Array.from({ length: 512 }, (): number[] => []);
    for (const site of endpoint) {
      const strip = stripOwners.get(site.strip!.id)!;
      const chain = chains[2 * strip.slot + Number(site.key.endsWith(':post'))]!;
      for (const entry of site.entries) {
        if (entry.kind === 'effect') {
          const token = effectChainToken(owners.get(entry.id), entry.enabled);
          if (token !== undefined) chain.push(token);
          continue;
        }
        const active = this.confirmed.sendOwners.get(entry.id);
        const token =
          active?.token ??
          this.startup.sends.find((s) => s.id === entry.id)?.token ??
          reserve(usedSends, 1024, this.status.maxSends);
        sendOwners.set(entry.id, {
          token,
          incarnation: active?.incarnation ?? this.nextIncarnation++,
          destination: slots.get(destinations.get(entry.id)!)!,
          enabled: entry.enabled,
          amount: entry.automated
            ? (active?.amount ?? entry.automatedAmount ?? entry.amount ?? 1)
            : (entry.amount ?? 1),
          gate: gates?.send(entry.id) ?? entry.gate ?? 1,
        });
        chain.push(token);
      }
    }
    return {
      graph: { ingressEpoch: this.status.ingressEpoch, strips, sends: [...sendOwners.values()] },
      stripOwners,
      sendOwners,
      chains,
    };
  }
}
