import type {
  EngineClient,
  MixerRevisionFence,
  MixerRevisionColdOwner,
  MixerRevisionReceipt,
  MixerRevisionReply,
  MixerRevisionStatus,
} from '@blue/engine-client';

export interface MixerEndpointEntry {
  readonly id: string;
  readonly kind: 'effect' | 'send';
  readonly enabled: boolean;
  readonly definitionKey: string;
  readonly name?: string;
  readonly hasDsp?: boolean;
  readonly cold?: Omit<MixerRevisionColdOwner, 'slot'>;
  readonly coldInstrumentSource?: string;
  readonly incompatibleChannels?: { inputs: number; outputs: number; mixer: number };
  readonly numericBindings?: ReadonlyMap<string, string>;
  readonly numericValues?: readonly { id: string; value: number }[];
  readonly stringBindings?: readonly { id: string; channel: string; value: string }[];
}

export interface MixerEndpointSite {
  readonly key: string;
  readonly entries: readonly MixerEndpointEntry[];
}

export type MixerEndpoint = readonly MixerEndpointSite[];

export interface MixerHistoryTransition {
  readonly beforeStateId: string;
  readonly afterStateId: string;
  readonly retainedStateIds: readonly string[];
  readonly replay: boolean;
}

interface HeardPlacement {
  readonly site: string;
  readonly position: number;
  readonly ranks: ReadonlyMap<string, number>;
}

interface ReplayedPlacement {
  readonly settled?: ReadonlyMap<string, HeardPlacement>;
  readonly interrupted?: ReadonlyMap<string, HeardPlacement>;
  readonly unsettled: ReadonlySet<string>;
}

type RevisionClient = Pick<
  EngineClient,
  'prepareMixerRevision' | 'publishMixerRevision' | 'cancelMixerRevision' | 'inspectMixerRevision'
> &
  Partial<
    Pick<
      EngineClient,
      'getMixerRevisionStatus' | 'writeMixerString' | 'writeMixerNumber' | 'setChannels'
    >
  >;

interface StartupOwner {
  readonly entry: MixerEndpointEntry;
  readonly token: number | null;
  readonly reactivatable?: boolean;
  readonly bindings?: ReadonlyMap<string, string>;
  readonly strings?: ReadonlyMap<string, string>;
}

interface EffectControlOwner {
  readonly owner: StartupOwner;
  readonly token: number;
  readonly audibleRevision: bigint;
}

type EffectControl =
  | { readonly kind: 'number'; readonly id: string; readonly value: number }
  | { readonly kind: 'string'; readonly id: string; readonly value: string };

interface PublicationControlChanges {
  readonly owner: StartupOwner;
  readonly definitionKey: string;
  readonly numbers: Set<string>;
  readonly strings: Set<string>;
}

export interface LiveMixerStartup {
  readonly documentId: string;
  readonly revision: number;
  readonly coldInstrumentBank?: boolean;
  readonly endpoint: MixerEndpoint;
  readonly owners: ReadonlyMap<string, StartupOwner>;
  readonly onIssue?: (issue: LiveMixerIssue) => void;
}

export interface LiveMixerIssue {
  readonly documentId: string;
  readonly revision: number;
  readonly owners: readonly string[];
  readonly detail: string | null;
  readonly restartRequired?: boolean;
}

interface NativeCandidate {
  readonly chains: number[][];
  readonly coldOwners: MixerRevisionColdOwner[];
  readonly coldIds: string[];
  readonly owners: Map<string, StartupOwner>;
  readonly preparedControls: Map<string, MixerEndpointEntry>;
}

interface DeferredReceipt {
  readonly gesture: Gesture;
  readonly candidate: NativeCandidate;
  readonly next: MixerEndpoint;
  readonly recover: () => Promise<MixerRevisionReceipt | string>;
  checkedRevision: number;
}

interface Gesture {
  readonly revision: number;
  readonly before: MixerEndpoint;
  readonly after: MixerEndpoint;
  readonly touched: ReadonlySet<string>;
  readonly mixed: boolean;
  readonly history?: Pick<MixerHistoryTransition, 'beforeStateId' | 'afterStateId' | 'replay'> & {
    readonly before: MixerEndpoint;
    readonly unsettledBefore: ReadonlySet<string>;
    readonly movingBefore: ReadonlySet<string>;
  };
  detail?: string | PendingMixerEdit;
  failedOwners?: readonly string[];
  rejectedControls?: MixerEndpointEntry;
  waitingOn?: MixerEndpoint;
  rebasePlacement?: boolean;
  retriedUnchangedBase?: bigint;
  retriedAfterRetirement?: boolean;
}

export interface LiveMixerEditCapture {
  readonly fence: MixerRevisionFence;
  readonly chains: readonly (readonly number[])[];
  readonly owners: readonly {
    id: string;
    kind: MixerEndpointEntry['kind'];
    token: number | null;
  }[];
  readonly requestNs: bigint;
  readonly readyNs: bigint | null;
  readonly readyFrame: bigint | null;
  readonly completionNs: bigint;
  readonly receipt: MixerRevisionReceipt;
}

interface LiveMixerOptions extends LiveMixerStartup {
  readonly status: MixerRevisionStatus;
  readonly supportsColdInstruments?: boolean;
  readonly client: RevisionClient;
  readonly isCurrent: () => boolean;
  readonly wait?: () => Promise<void>;
  readonly capture?: (record: LiveMixerEditCapture) => void;
  readonly onColdApplied?: (ids: readonly string[]) => void;
  readonly onOwnershipConfirmed?: () => void;
  readonly isAutomated?: (id: string, parameterId: string) => boolean;
  readonly stageColdAutomation?: (
    owners: readonly { id: string; bindings?: StartupOwner['bindings'] }[],
    isCurrent: () => boolean,
  ) => Promise<(() => Promise<void>) | false | undefined>;
  readonly releaseColdAutomation?: (id: string) => Promise<void>;
}

function effectFailure(
  entries: readonly MixerEndpointEntry[],
  cause: string,
  remedy: string,
): string {
  const names = entries.map((entry) => `“${entry.name?.trim() || 'Unnamed effect'}”`).join(', ');
  const sentence = cause
    .trim()
    .replace(/[.!?]+$/, '')
    .replace(/^[a-z]/, (letter) => letter.toUpperCase());
  return `${names} could not be applied during playback. ${sentence}. ${remedy}`;
}

function entries(endpoint: MixerEndpoint): Map<string, MixerEndpointEntry> {
  return new Map(endpoint.flatMap((site) => site.entries.map((entry) => [entry.id, entry])));
}

function sameDefinition(left: MixerEndpointEntry, right: MixerEndpointEntry): boolean {
  return (
    left.kind === right.kind &&
    left.enabled === right.enabled &&
    left.definitionKey === right.definitionKey
  );
}

function changedControlValues(previous: MixerEndpointEntry, current: MixerEndpointEntry) {
  return (
    current.numericValues?.some(
      ({ id, value }) =>
        previous.numericValues?.find((parameter) => parameter.id === id)?.value !== value,
    ) ||
    current.stringBindings?.some(
      ({ id, value }) =>
        previous.stringBindings?.find((widget) => widget.id === id)?.value !== value,
    )
  );
}

interface PendingMixerEdit {
  readonly restartRequired: true;
  readonly detail: string;
}

const pendingSend: PendingMixerEdit = {
  restartRequired: true,
  detail: 'Send routing is pending. Turn Project Audio off, then press Play to hear it.',
};
const pendingStrips: PendingMixerEdit = {
  restartRequired: true,
  detail:
    'Subchannel routing is pending. Turn Project Audio off, then press Play to load the updated mix.',
};

function sameEndpoint(left: MixerEndpoint, right: MixerEndpoint): boolean {
  return (
    left.length === right.length &&
    left.every(({ key, entries }, row) => {
      const other = right[row];
      return (
        key === other.key &&
        entries.length === other.entries.length &&
        entries.every((entry, index) => {
          const peer = other.entries[index]!;
          return entry.id === peer.id && sameDefinition(entry, peer);
        })
      );
    })
  );
}

/** Find untouched neighbors. Prefer keeping fixed sends when an effect crosses them. */
function stableEntries(before: MixerEndpointSite, after: MixerEndpointSite, moved: Set<string>) {
  const index = new Map(before.entries.map(({ id }, position) => [id, position]));
  const candidates = after.entries.filter(({ id }) => index.has(id) && !moved.has(id));
  const chains: Array<{ weight: number; previous: number }> = [];
  let best = -1;
  for (const [position, entry] of candidates.entries()) {
    const weight = entry.kind === 'send' ? candidates.length + 1 : 1;
    let previous = -1;
    for (let prior = 0; prior < position; prior += 1) {
      if (
        index.get(candidates[prior]!.id)! < index.get(entry.id)! &&
        (previous === -1 || chains[prior]!.weight > chains[previous]!.weight)
      ) {
        previous = prior;
      }
    }
    const total = weight + (chains[previous]?.weight ?? 0);
    chains.push({ weight: total, previous });
    if (best === -1 || total > chains[best]!.weight) best = position;
  }
  const stable = new Set<string>();
  while (best !== -1) {
    stable.add(candidates[best]!.id);
    best = chains[best]!.previous;
  }
  return stable;
}

function touchedEntries(before: MixerEndpoint, after: MixerEndpoint, forced: readonly string[]) {
  const old = entries(before);
  const next = entries(after);
  const touched = new Set(forced.filter((id) => old.has(id) || next.has(id)));
  for (const [id, entry] of old) {
    const replacement = next.get(id);
    if (!replacement || !sameDefinition(entry, replacement)) touched.add(id);
  }
  const previousSites = new Map(before.map((site) => [site.key, site]));
  for (const site of after) {
    const previous = previousSites.get(site.key);
    const stable = previous ? stableEntries(previous, site, touched) : new Set<string>();
    for (const entry of site.entries) if (!stable.has(entry.id)) touched.add(entry.id);
  }
  return touched;
}

function changesOnlyEffectPositions({ before, after, touched, mixed }: Gesture): boolean {
  if (mixed || !touched.size) return false;
  const previous = entries(before);
  const next = entries(after);
  return [...touched].every((id) => {
    const old = previous.get(id);
    const entry = next.get(id);
    return old?.kind === 'effect' && entry !== undefined && sameDefinition(old, entry);
  });
}

function replayDestination(
  row: readonly MixerEndpointEntry[],
  authored: ReadonlyMap<string, number>,
  position: number,
  placement: HeardPlacement,
  unsettled: ReadonlySet<string>,
): number {
  let first = 0;
  let last = row.length;
  for (const [index, { id }] of row.entries()) {
    const rank = authored.get(id);
    if (rank === undefined || unsettled.has(id)) continue;
    if (rank < position) first = index + 1;
    else last = Math.min(last, index);
  }
  // Settled peers follow their authored placement. Within that span, peers
  // still waiting for an edit use the side on which they last sounded.
  for (let index = first; index < last; index += 1) {
    const rank = placement.ranks.get(row[index]!.id);
    if (rank !== undefined && rank > placement.position) return index;
  }
  return last;
}

function applyGesture(
  audible: MixerEndpoint,
  authored: MixerEndpoint,
  gesture: Gesture,
  owners: LiveMixerStartup['owners'],
  unsettled: ReadonlySet<string>,
  replay?: ReplayedPlacement,
) {
  const { before, after, touched } = gesture;
  const previous = entries(before);
  const heard = entries(audible);
  const desired = entries(after);
  const current = entries(authored);
  for (const id of touched) {
    const original = previous.get(id);
    const active = heard.get(id);
    const requested = desired.get(id);
    const latest = current.get(id);
    if (requested ? !latest || !sameDefinition(requested, latest) : latest) return null;
    const restore = !active && owners.has(id);
    if (requested && original && !restore && (!active || !sameDefinition(original, active))) {
      return null;
    }
  }
  const next = audible.map((site) => ({
    key: site.key,
    entries: site.entries.filter(({ id }) => !touched.has(id)),
  }));
  const sites = new Map(next.map((site) => [site.key, site.entries]));
  // A delayed gesture places only its own entries, using their current peers.
  // A proven history reversal uses the recorded audible placement below.
  const placementOrder = gesture.rebasePlacement && !replay ? authored : after;
  for (const site of placementOrder) {
    const row = sites.get(site.key);
    const ranks = replay && new Map(site.entries.map(({ id }, i) => [id, i]));
    for (let position = site.entries.length - 1; position >= 0; position -= 1) {
      const { id } = site.entries[position]!;
      const entry = desired.get(id);
      if (!touched.has(id) || !entry) continue;
      if (!row) return null;
      // A later edit may have superseded this very owner's pending move.
      // An inverse of that edit first recovers the chain that was heard.
      const interrupted = replay?.interrupted?.get(entry.id);
      if (interrupted) {
        const restored = sites.get(interrupted.site);
        if (!restored) return null;
        const anchor = restored.findIndex(({ id }) => {
          const rank = interrupted.ranks.get(id);
          return rank !== undefined && rank > interrupted.position;
        });
        restored.splice(anchor < 0 ? restored.length : anchor, 0, entry);
        continue;
      }
      const placement = replay?.settled?.get(entry.id);
      if (replay && ranks && placement?.site === site.key) {
        row.splice(replayDestination(row, ranks, position, placement, replay.unsettled), 0, entry);
        continue;
      }
      // An unavailable entry still in the document is a dependency. A removed
      // entry that is also absent from audio can no longer anchor the move.
      let successor = position + 1;
      while (successor < site.entries.length) {
        const { id } = site.entries[successor]!;
        if (current.has(id) || heard.has(id)) break;
        successor += 1;
      }
      const anchor = site.entries[successor];
      if (anchor && unsettled.has(anchor.id) && !touched.has(anchor.id)) return null;
      const destination = anchor ? row.findIndex(({ id }) => id === anchor.id) : row.length;
      if (destination < 0) return null;
      row.splice(destination, 0, entry);
    }
  }
  return next;
}

/** Owns the disposable authored/audible difference for one engine instance. */
export class LiveMixerReconciliation {
  private authored: MixerEndpoint;
  private audible: MixerEndpoint;
  private revision: number;
  private audibleRevision: bigint;
  private nextRequest = 1n;
  private pending: Promise<void> | null = null;
  private gestures: Gesture[] = [];
  private closed = false;
  private readonly startupOrder: MixerEndpoint;
  private owners: Map<string, StartupOwner>;
  private readonly detachedAt = new Map<string, bigint>();
  private readonly heardHistory = new Map<string, Map<string, HeardPlacement>>();
  private readonly interruptedMoves = new Map<
    string,
    { beforeStateId: string; placements: Map<string, HeardPlacement> }
  >();
  private retainedHistoryStates = new Set<string>();
  private wasReportingIssue = false;
  private deferredReceipt: DeferredReceipt | null = null;
  private publishingGraph: Pick<DeferredReceipt, 'candidate' | 'next'> | null = null;
  private publicationControls: Map<string, PublicationControlChanges> | null = null;
  private readonly recoveredControls = new Map<string, PublicationControlChanges>();
  private checkedControlRecovery?: { revision: number; audibleRevision: bigint };
  private automationIssue?: { owners: readonly string[]; detail: string };

  constructor(private readonly options: LiveMixerOptions) {
    this.startupOrder = options.endpoint;
    this.owners = new Map(options.owners);
    this.authored = options.endpoint;
    this.audible = options.endpoint;
    this.revision = options.revision;
    this.audibleRevision = options.status.audibleRevision;
  }

  get siteOrder(): MixerEndpoint {
    return this.startupOrder;
  }

  get documentId(): string {
    return this.options.documentId;
  }

  getEffectBindings(id: string, definitionKey: string): ReadonlyMap<string, string> | undefined {
    if (!this.hasConfirmedOwnership()) return undefined;
    const owner = this.owners.get(id);
    if (!owner || !this.publicationRetainsEffect(id, definitionKey, owner)) return undefined;
    return this.currentEffectBindings(id, definitionKey);
  }

  hasConfirmedOwnership(): boolean {
    return this.current() && !this.deferredReceipt;
  }

  private currentEffectBindings(id: string, definitionKey: string) {
    const live = entries(this.audible).get(id);
    const desired = entries(this.authored).get(id);
    if (
      live?.definitionKey !== definitionKey ||
      desired?.definitionKey !== definitionKey ||
      !live.enabled ||
      !desired.enabled
    )
      return undefined;
    return this.owners.get(id)?.bindings;
  }

  hasStartupBindings(id: string, definitionKey: string): boolean {
    const startup = this.options.owners.get(id);
    // Score can keep the startup alias only when both possible graphs retain it.
    return (
      this.current() &&
      startup !== undefined &&
      startup === this.owners.get(id) &&
      this.publicationRetainsEffect(id, definitionKey, startup) &&
      this.currentEffectBindings(id, definitionKey) !== undefined
    );
  }

  private publicationRetainsEffect(
    id: string,
    definitionKey: string,
    owner: StartupOwner,
  ): boolean {
    const possible = this.deferredReceipt ?? this.publishingGraph;
    if (!possible) return true;
    const pending = entries(possible.next).get(id);
    return (
      pending?.enabled === true &&
      pending.definitionKey === definitionKey &&
      possible.candidate.owners.get(id) === owner
    );
  }

  retryOwnershipConfirmation() {
    if (!this.deferredReceipt || !this.current()) return;
    this.deferredReceipt.checkedRevision = -1;
    this.drain();
  }

  reportAutomationIssue(owners: readonly string[], detail: string | null) {
    if (!this.current()) return;
    this.automationIssue = detail ? { owners, detail } : undefined;
    if (!this.gestures.length && !this.deferredReceipt && !this.publishingGraph)
      this.reportRecoveredControls();
  }

  supportsScopedControls(): boolean {
    return this.options.status.stringControls === true;
  }

  private getEffectControlOwner(id: string, definitionKey: string): EffectControlOwner | undefined {
    if (!this.options.status.stringControls || !this.getEffectBindings(id, definitionKey)) {
      return undefined;
    }
    const owner = this.owners.get(id);
    if (owner?.token == null) return undefined;
    return { owner, token: owner.token, audibleRevision: this.audibleRevision };
  }

  async writeEffectString(
    id: string,
    definitionKey: string,
    widgetId: string,
    value: string,
    isCurrent: () => boolean,
  ): Promise<void> {
    await this.writeEffectControl(
      id,
      definitionKey,
      { kind: 'string', id: widgetId, value },
      isCurrent,
    );
  }

  async writeEffectNumbers(
    id: string,
    definitionKey: string,
    values: readonly { parameterId: string; value: number }[],
    isCurrent: () => boolean,
  ): Promise<boolean> {
    if (!this.options.status.stringControls || !this.options.client.writeMixerNumber) return false;
    for (const { parameterId, value } of values) {
      if (!isCurrent()) break;
      await this.writeEffectControl(
        id,
        definitionKey,
        { kind: 'number', id: parameterId, value },
        isCurrent,
      );
    }
    return true;
  }

  async restoreAutomationFixedValue(
    id: string,
    definition: string,
    parameterId: string,
    value: number,
    canSend: () => boolean,
  ): Promise<boolean> {
    if (this.supportsScopedControls() && this.options.client.writeMixerNumber) {
      const reply = await this.writeEffectControl(
        id,
        definition,
        { kind: 'number', id: parameterId, value },
        canSend,
        true,
      );
      return (
        reply?.ok === true && ['prepared', 'pending', 'applied'].includes(reply.receipt.outcome)
      );
    }
    const bindings = this.getEffectBindings(id, definition);
    const name = bindings?.get(parameterId);
    const stillBound = () => canSend() && this.getEffectBindings(id, definition) === bindings;
    return (
      !!name &&
      stillBound() &&
      (await this.options.client.setChannels?.([{ name, value }], { canSend: stillBound }))?.ok ===
        true
    );
  }

  private async writeEffectControl(
    id: string,
    definitionKey: string,
    control: EffectControl,
    isCurrent: () => boolean,
    duringRecovery = false,
  ) {
    const readOwner = () => this.getEffectControlOwner(id, definitionKey);
    const send = (target: EffectControlOwner) =>
      this.sendEffectControl(target, control, () => {
        const latest = readOwner();
        return (
          latest?.owner === target.owner &&
          latest.audibleRevision === target.audibleRevision &&
          isCurrent()
        );
      });
    const target = readOwner();
    if (!target || !isCurrent()) return;
    const recovering = this.recoveredControls.get(id);
    if (
      !duringRecovery &&
      recovering?.owner === target.owner &&
      recovering.definitionKey === definitionKey &&
      (control.kind === 'number' ? recovering.numbers : recovering.strings).has(control.id)
    )
      return;
    const reply = await send(target);
    if (duringRecovery || !reply || (reply.ok && reply.receipt.outcome !== 'stale-base'))
      return reply;
    await this.pending;
    const latest = readOwner();
    if (
      latest?.owner === target.owner &&
      latest.audibleRevision !== target.audibleRevision &&
      isCurrent()
    ) {
      return send(latest);
    }
    return reply;
  }

  private sendEffectControl(
    target: EffectControlOwner,
    control: EffectControl,
    canSend: () => boolean,
  ) {
    const channel = (control.kind === 'number' ? target.owner.bindings : target.owner.strings)?.get(
      control.id,
    );
    if (!channel || (control.kind === 'number' && !Number.isFinite(control.value))) return;
    const fence = this.controlFence(target.audibleRevision);
    const { token } = target;
    if (control.kind === 'string')
      return this.options.client.writeMixerString?.(
        { fence, token, channel, value: control.value },
        canSend,
      );
    return this.options.client.writeMixerNumber?.(
      { fence, token, channel, value: control.value },
      canSend,
    );
  }

  private controlFence(baseRevision: bigint): MixerRevisionFence {
    return {
      documentId: this.documentId,
      engineGeneration: this.options.status.engineGeneration,
      requestId: this.nextRequest++,
      baseRevision,
      desiredRevision: BigInt(this.revision),
    };
  }

  /** A commit returns immediately. Saving and history never wait for audio. */
  commit(
    revision: number,
    endpoint: MixerEndpoint,
    mixed = false,
    moved: readonly string[] = [],
    history?: MixerHistoryTransition,
  ) {
    if (!this.current() || revision <= this.revision) return false;
    this.notePublicationControls(endpoint);
    if (history) {
      this.retainedHistoryStates = new Set(history.retainedStateIds);
      for (const state of this.heardHistory.keys()) {
        if (!this.retainedHistoryStates.has(state)) this.heardHistory.delete(state);
      }
      for (const [state, { beforeStateId }] of this.interruptedMoves) {
        if (
          !this.retainedHistoryStates.has(state) ||
          !this.retainedHistoryStates.has(beforeStateId)
        )
          this.interruptedMoves.delete(state);
      }
    }
    if (sameEndpoint(this.authored, endpoint)) {
      this.authored = endpoint;
      this.revision = revision;
      this.drain();
      return false;
    }
    let nextGesture: Gesture = {
      revision,
      before: this.authored,
      after: endpoint,
      touched: touchedEntries(this.authored, endpoint, moved),
      mixed,
      history: history && {
        beforeStateId: history.beforeStateId,
        afterStateId: history.afterStateId,
        replay: history.replay,
        before: this.authored,
        unsettledBefore: this.unsettledOwners(),
        movingBefore: new Set(
          this.gestures.filter(changesOnlyEffectPositions).flatMap(({ touched }) => [...touched]),
        ),
      },
    };
    this.rememberBefore(nextGesture);
    const latest = entries(endpoint);
    // A detach or definition change supersedes the previous position. A newer
    // edit also supersedes that owner's waiting move across independent edits.
    let supersededMove = false;
    this.gestures = this.gestures.flatMap((edit) => {
      if (!changesOnlyEffectPositions(edit)) return [edit];
      const prior = entries(edit.after);
      const touched = new Set(
        [...edit.touched].filter((id) => {
          const entry = latest.get(id);
          return (
            entry &&
            sameDefinition(prior.get(id)!, entry) &&
            !(edit.rebasePlacement && nextGesture.touched.has(id))
          );
        }),
      );
      if (touched.size === edit.touched.size) return [edit];
      supersededMove = true;
      return touched.size ? [{ ...edit, touched }] : [];
    });
    if (supersededMove) {
      for (const edit of this.gestures) edit.rebasePlacement = true;
      nextGesture.rebasePlacement = true;
    }
    const movesOnly = changesOnlyEffectPositions(nextGesture);
    let related: Gesture[] = [];
    for (const edit of this.gestures) {
      if ([...edit.touched].some((id) => nextGesture.touched.has(id))) related.push(edit);
      else {
        // The intervening edit's placement can depend on an earlier move of
        // another owner. Keep those moves in their original ledger order.
        related = movesOnly ? [] : related.filter((prior) => !changesOnlyEffectPositions(prior));
      }
    }
    if (related.length) {
      const first = related[0]!;
      nextGesture = {
        ...nextGesture,
        before: first.before,
        mixed: mixed || related.some((edit) => edit.mixed),
        touched: new Set([
          ...related.flatMap(({ touched }) => [...touched]),
          ...nextGesture.touched,
        ]),
      };
      this.gestures = this.gestures.filter((edit) => !related.includes(edit));
    }
    this.authored = endpoint;
    this.revision = revision;
    for (const gesture of this.gestures) delete gesture.waitingOn;
    this.gestures.push(nextGesture);
    this.drain();
    return true;
  }

  async settled(): Promise<void> {
    await this.pending;
  }

  close(): void {
    if (this.wasReportingIssue) {
      this.wasReportingIssue = false;
      this.options.onIssue?.({
        documentId: this.documentId,
        revision: this.revision,
        owners: [],
        detail: null,
      });
    }
    this.closed = true;
    this.gestures = [];
    this.deferredReceipt = null;
    this.publishingGraph = null;
    this.publicationControls = null;
    this.recoveredControls.clear();
    this.heardHistory.clear();
    this.interruptedMoves.clear();
  }

  private unsettledOwners(except?: Gesture, onlyBlocked = false): Set<string> {
    const owners = new Set<string>();
    for (const gesture of this.gestures) {
      if (gesture === except) continue;
      if (onlyBlocked && !gesture.rebasePlacement && gesture.detail === undefined) continue;
      for (const id of gesture.touched) owners.add(id);
    }
    return owners;
  }

  private rememberBefore(gesture: Gesture) {
    const { history } = gesture;
    if (!history) return;
    this.rememberPlacement(
      history.beforeStateId,
      history.before,
      gesture.touched,
      history.unsettledBefore,
    );
    if (
      history.replay ||
      ![...gesture.touched].some((id) => history.movingBefore.has(id)) ||
      !this.retainedHistoryStates.has(history.beforeStateId) ||
      !this.retainedHistoryStates.has(history.afterStateId)
    )
      return;
    const previous = entries(history.before);
    const placements = new Map<string, HeardPlacement>();
    for (const { key, entries: heard } of this.audible) {
      const ranks = new Map(heard.map(({ id }, i) => [id, i]));
      for (const [position, entry] of heard.entries()) {
        const authored = previous.get(entry.id);
        if (
          authored &&
          gesture.touched.has(entry.id) &&
          history.movingBefore.has(entry.id) &&
          sameDefinition(authored, entry)
        )
          placements.set(entry.id, { site: key, position, ranks });
      }
    }
    if (placements.size)
      this.interruptedMoves.set(history.afterStateId, {
        beforeStateId: history.beforeStateId,
        placements,
      });
  }

  private interruptedOnUndo(gesture: Gesture): ReadonlyMap<string, HeardPlacement> | undefined {
    const { history } = gesture;
    if (!history?.replay) return;
    const interrupted = this.interruptedMoves.get(history.beforeStateId);
    // Only the inverse of the interrupting edit can recover its heard position.
    if (interrupted?.beforeStateId === history.afterStateId) return interrupted.placements;
  }

  private rememberPlacement(
    state: string | undefined,
    authored: MixerEndpoint,
    touched: ReadonlySet<string>,
    unsettled: ReadonlySet<string>,
  ) {
    if (!state || !unsettled.size || !this.retainedHistoryStates.has(state)) return;
    const audibleSites = new Map(this.audible.map((site) => [site.key, site.entries]));
    for (const site of authored) {
      const heard = audibleSites.get(site.key);
      if (!heard?.some(({ id, kind }) => kind === 'effect' && touched.has(id))) continue;
      const projected = site.entries.filter(({ id }) => !unsettled.has(id));
      const confirmed = heard.filter(({ id }) => !unsettled.has(id));
      // Ordinary history already knows the full order of a settled chain.
      if (projected.length === site.entries.length && confirmed.length === heard.length) continue;
      const ranks = new Map(heard.map(({ id }, i) => [id, i]));
      if (projected.length !== confirmed.length || projected.some(({ id }) => !ranks.has(id)))
        continue;
      const placements = this.heardHistory.get(state) ?? new Map<string, HeardPlacement>();
      for (const [position, entry] of projected.entries()) {
        if (entry.kind !== 'effect' || !touched.has(entry.id)) continue;
        const audiblePosition = ranks.get(entry.id)!;
        // Validate this owner against the settled peers and remember its real
        // position relative to peers whose independent work is still queued.
        if (
          sameDefinition(entry, heard[audiblePosition]!) &&
          projected.every(({ id }, i) => i < position === ranks.get(id)! < audiblePosition)
        ) {
          placements.set(entry.id, { site: site.key, position: audiblePosition, ranks });
        }
      }
      if (placements.size) this.heardHistory.set(state, placements);
    }
  }

  private current() {
    return !this.closed && this.options.isCurrent();
  }

  private drain() {
    if (this.pending) return;
    this.pending = this.reconcile()
      .catch((error: unknown) => {
        const detail = error instanceof Error ? error.message : String(error);
        const edit = this.nextGesture();
        if (edit) edit.detail = detail;
        this.report(edit ? [...edit.touched] : [], detail);
      })
      .finally(() => {
        this.pending = null;
        if (
          this.current() &&
          (this.deferredReceipt
            ? this.deferredReceipt.checkedRevision < this.revision
            : this.nextGesture())
        ) {
          this.drain();
        }
      });
  }

  private nextGesture(): Gesture | undefined {
    return this.gestures.find(
      (edit) => edit.detail === undefined && edit.waitingOn !== this.audible,
    );
  }

  private report(owners: readonly string[], detail: string | PendingMixerEdit | null) {
    if (!this.current() || (!this.wasReportingIssue && detail === null)) return;
    this.wasReportingIssue = detail !== null;
    this.options.onIssue?.({
      documentId: this.documentId,
      revision: this.revision,
      owners,
      ...(detail && typeof detail === 'object' ? detail : { detail }),
    });
  }

  private notePublicationControls(endpoint: MixerEndpoint) {
    const changes = this.publicationControls;
    if (!changes) return;
    const previous = entries(this.authored);
    const audible = entries(this.audible);
    for (const { entries: row } of endpoint) {
      for (const entry of row) {
        this.queueChangedControls(changes, previous.get(entry.id), entry, audible.get(entry.id));
      }
    }
  }

  private queueChangedControls(
    changes: Map<string, PublicationControlChanges>,
    previous: MixerEndpointEntry | undefined,
    entry: MixerEndpointEntry,
    active: MixerEndpointEntry | undefined,
  ) {
    const owner = this.owners.get(entry.id);
    if (
      entry.kind !== 'effect' ||
      !entry.enabled ||
      !owner ||
      !active ||
      !sameDefinition(active, entry)
    )
      return;
    const numbers = entry.numericValues?.filter(
      ({ id, value }) =>
        owner.bindings?.has(id) &&
        Number.isFinite(value) &&
        !previous?.numericValues?.some((prior) => prior.id === id && prior.value === value),
    );
    const strings = this.supportsScopedControls()
      ? entry.stringBindings?.filter(
          ({ id, value }) =>
            owner.strings?.has(id) &&
            !previous?.stringBindings?.some((prior) => prior.id === id && prior.value === value),
        )
      : undefined;
    if (!numbers?.length && !strings?.length) return;
    const queued = changes.get(entry.id);
    const dirty =
      queued?.owner === owner && queued.definitionKey === entry.definitionKey
        ? queued
        : {
            owner,
            definitionKey: entry.definitionKey,
            numbers: new Set<string>(),
            strings: new Set<string>(),
          };
    for (const { id } of numbers ?? []) dirty.numbers.add(id);
    for (const { id } of strings ?? []) dirty.strings.add(id);
    changes.set(entry.id, dirty);
  }

  private queueRecoveredControls() {
    const changes = this.publicationControls;
    this.publicationControls = null;
    if (!changes) return;
    for (const [id, dirty] of changes) {
      const queued = this.recoveredControls.get(id);
      if (queued?.owner === dirty.owner && queued.definitionKey === dirty.definitionKey) {
        for (const field of dirty.numbers) queued.numbers.add(field);
        for (const field of dirty.strings) queued.strings.add(field);
      } else this.recoveredControls.set(id, dirty);
    }
    this.checkedControlRecovery = undefined;
  }

  private async restorePublicationControls() {
    this.checkedControlRecovery = {
      revision: this.revision,
      audibleRevision: this.audibleRevision,
    };
    let waitedForCapacity = false;
    for (const [id, { owner, definitionKey, numbers, strings }] of this.recoveredControls) {
      if (!this.current()) return;
      const current = entries(this.authored).get(id);
      const bindings = this.getEffectBindings(id, definitionKey);
      if (!current || !bindings || this.owners.get(id) !== owner) {
        this.recoveredControls.delete(id);
        continue;
      }
      for (const field of numbers)
        if (
          this.options.isAutomated?.(id, field) ||
          !current.numericValues?.some(({ id }) => id === field)
        )
          numbers.delete(field);
      for (const field of strings)
        if (!current.stringBindings?.some(({ id }) => id === field)) strings.delete(field);
      const controls: EffectControl[] = [
        ...(current.numericValues ?? [])
          .filter(({ id }) => numbers.has(id))
          .map((control) => ({ ...control, kind: 'number' as const })),
        ...(current.stringBindings ?? [])
          .filter(({ id }) => strings.has(id))
          .map((control) => ({ ...control, kind: 'string' as const })),
      ];
      for (const control of controls) {
        const canSend = () => {
          const latest = entries(this.authored).get(id);
          if (
            this.getEffectBindings(id, definitionKey) !== bindings ||
            this.owners.get(id) !== owner ||
            !latest
          )
            return false;
          const values = control.kind === 'number' ? latest.numericValues : latest.stringBindings;
          return (
            (control.kind !== 'number' || !this.options.isAutomated?.(id, control.id)) &&
            (values?.some(({ id, value }) => id === control.id && value === control.value) ?? false)
          );
        };
        let accepted = false;
        if (
          control.kind === 'number' &&
          (!this.supportsScopedControls() || !this.options.client.writeMixerNumber)
        ) {
          const name = bindings.get(control.id);
          if (name && Number.isFinite(control.value) && canSend())
            accepted =
              (
                await this.options.client
                  .setChannels?.([{ name, value: control.value }], { canSend })
                  .catch(() => undefined)
              )?.ok === true;
        } else {
          // Recovery owns the reconciliation loop, so this write cannot await it.
          const send = () =>
            this.writeEffectControl(id, definitionKey, control, canSend, true).catch(
              () => undefined,
            );
          let reply = await send();
          if (reply?.ok && reply.receipt.outcome === 'capacity' && !waitedForCapacity) {
            // Give the audio thread one opportunity to consume queued controls.
            waitedForCapacity = true;
            await (this.options.wait?.() ??
              new Promise<void>((resolve) => setTimeout(resolve, 10)));
            reply = await send();
          }
          if (reply?.ok && reply.receipt.outcome === 'session-ended') {
            this.close();
            return;
          }
          accepted =
            reply?.ok === true &&
            ['prepared', 'pending', 'applied'].includes(reply.receipt.outcome);
        }
        if (accepted && canSend())
          (control.kind === 'number' ? numbers : strings).delete(control.id);
      }
      if (!numbers.size && !strings.size) this.recoveredControls.delete(id);
    }
  }

  // A new, empty strip has no effect owners. Its gesture can finish as a
  // no-op, but its insertion sites still don't exist in the running CSD.
  private pendingRouting(): PendingMixerEdit | null {
    return this.authored.length !== this.startupOrder.length ||
      this.authored.some((site, index) => site.key !== this.startupOrder[index]?.key)
      ? pendingStrips
      : null;
  }

  private reportRecoveredControls() {
    if (!this.recoveredControls.size && this.automationIssue) {
      this.report(this.automationIssue.owners, this.automationIssue.detail);
      return;
    }
    this.report(
      [...this.recoveredControls.keys()],
      this.recoveredControls.size
        ? 'Blue could not send the current Mixer effect controls. Blue will retry them on the next edit.'
        : this.pendingRouting(),
    );
  }

  private async reconcile() {
    while (this.current()) {
      const deferred = this.deferredReceipt;
      if (deferred) {
        if (deferred.checkedRevision === this.revision) return;
        deferred.checkedRevision = this.revision;
        const result = await deferred.recover();
        if (!this.current()) return;
        if (typeof result === 'string' && result !== 'retry') {
          this.report([...deferred.gesture.touched], result);
          return;
        }
        this.deferredReceipt = null;
        if (typeof result !== 'string' && result.outcome === 'session-ended') {
          this.close();
          return;
        }
        if (typeof result !== 'string' && result.outcome === 'applied') {
          this.accept(deferred.gesture, deferred.candidate, deferred.next, result);
        } else this.options.onOwnershipConfirmed?.();
        this.queueRecoveredControls();
      }
      const checkedControls = this.checkedControlRecovery;
      if (
        this.recoveredControls.size &&
        (checkedControls?.revision !== this.revision ||
          checkedControls.audibleRevision !== this.audibleRevision)
      ) {
        await this.restorePublicationControls();
        continue;
      }
      if (sameEndpoint(this.audible, this.authored)) {
        this.gestures = [];
        this.reportRecoveredControls();
        return;
      }
      this.retryCorrectedControls();
      const gesture = this.nextGesture();
      if (!gesture) {
        const first = this.gestures[0];
        if (first)
          this.report(
            first.failedOwners ?? [...first.touched],
            first.detail ??
              this.pendingRouting() ??
              'A mixer edit is waiting for an effect or insertion position that is not sounding.',
          );
        else this.reportRecoveredControls();
        return;
      }
      const expired =
        this.options.status.cold && this.detachedAt.size > 0
          ? await this.observeRetirement(gesture.touched)
          : new Set<string>();
      if (!this.current() || !this.gestures.includes(gesture)) continue;
      this.rememberBefore(gesture);
      const placements = gesture.history?.replay
        ? this.heardHistory.get(gesture.history.afterStateId)
        : undefined;
      const interrupted = this.interruptedOnUndo(gesture);
      const replay = [...gesture.touched].some((id) => placements?.has(id) || interrupted?.has(id))
        ? { settled: placements, interrupted, unsettled: this.unsettledOwners(gesture) }
        : undefined;
      const unsettled = this.unsettledOwners(gesture, !gesture.rebasePlacement);
      const next = applyGesture(
        this.audible,
        this.authored,
        gesture,
        this.owners,
        unsettled,
        replay,
      );
      if (!next) {
        gesture.rebasePlacement = true;
        gesture.waitingOn = this.audible;
        continue;
      }
      if (sameEndpoint(this.audible, next)) {
        this.finishGesture(gesture);
        // Waiting on a position can resolve without a DSP revision when the
        // settling operation already matches the chain.
        for (const edit of this.gestures) delete edit.waitingOn;
        continue;
      }
      const candidate = this.plan(gesture, next, expired);
      if (typeof candidate === 'string' || 'restartRequired' in candidate) {
        gesture.detail = candidate;
        continue;
      }
      const oldChains = this.tokens(this.audible, this.owners);
      if (
        !candidate.coldOwners.length &&
        candidate.chains.every((chain, i) => chain.toString() === oldChains[i]?.toString())
      ) {
        this.audible = next;
        this.finishGesture(gesture);
        continue;
      }
      // Record canonical deltas from the start of the request. Writes can race
      // publication before a lost receipt is detected.
      this.publicationControls = new Map();
      this.publishingGraph = { candidate, next };
      let result: MixerRevisionReceipt | string;
      try {
        result = await this.publish(gesture, candidate, next);
      } finally {
        this.publishingGraph = null;
        if (!this.deferredReceipt) this.publicationControls = null;
      }
      if (!this.current()) return;
      if (result === 'retry') continue;
      if (typeof result === 'string') {
        if (this.deferredReceipt) {
          this.report([...gesture.touched], result);
          return;
        }
        gesture.detail = result;
        continue;
      }
      if (result.outcome === 'session-ended') {
        this.close();
        return;
      }
      if (result.outcome === 'applied') {
        this.accept(gesture, candidate, next, result);
        continue;
      }
      if (result.outcome === 'unsupported' && !gesture.retriedAfterRetirement) {
        const restored = entries(next);
        const newlyExpired = await this.observeRetirement(gesture.touched);
        if (
          [...newlyExpired].some(
            (id) => restored.has(id) && !expired.has(id) && !this.owners.get(id)?.reactivatable,
          )
        ) {
          gesture.retriedAfterRetirement = true;
          continue;
        }
      }
      const failureIndex =
        'failedColdSlot' in result && result.failedColdSlot !== undefined
          ? candidate.coldOwners.findIndex(({ slot }) => slot === result.failedColdSlot)
          : result.outcome === 'failed' && candidate.coldIds.length === 1
            ? 0
            : -1;
      const failureId = candidate.coldIds[failureIndex];
      const owner = failureId === undefined ? undefined : candidate.owners.get(failureId)?.entry;
      if (result.outcome === 'capacity' && candidate.coldIds.length) {
        const reason =
          ('capacityReason' in result ? result.capacityReason : undefined) ??
          (result.detail === 'All private stock mixer racks are still owned'
            ? 'processor-slots'
            : /stock Csound (?:compiler allocation budget|private definition cache) is full/.test(
                  result.detail ?? '',
                )
              ? 'compiler-budget'
              : undefined);
        if (reason) {
          const affected = owner
            ? [owner]
            : candidate.coldIds.map((id) => candidate.owners.get(id)!.entry);
          gesture.failedOwners = affected.map(({ id }) => id);
          gesture.detail =
            reason === 'compiler-budget'
              ? effectFailure(
                  affected,
                  'The stock Csound compiler budget is full for this performance',
                  'Reopen project audio to reset the compiler budget, or undo the edit.',
                )
              : effectFailure(
                  affected,
                  'All live Mixer processor slots are occupied',
                  'Undo the edit, allow any draining tails to finish or free an active slot, then try the edit again.',
                );
          continue;
        }
      }
      if (owner) {
        gesture.failedOwners = [owner.id];
        if (result.outcome === 'failed') gesture.rejectedControls = owner;
        const cause = result.detail || 'Csound could not prepare the effect';
        const remedy = /illegal delay time/i.test(cause)
          ? 'Check the delay time in the effect editor, or undo the edit.'
          : /(?:can(?:not|'t)|could not|failed to) open.*file|no such file/i.test(cause)
            ? 'Choose an existing file in the effect editor, or undo the edit.'
            : 'Check the effect’s Csound code and dependencies in the effect editor, or undo the edit.';
        gesture.detail = effectFailure([owner], cause, remedy);
      } else {
        gesture.detail =
          result.detail ||
          'The mixer edit could not be applied. Adjust or undo it to keep editing during playback.';
      }
    }
  }

  private retryCorrectedControls() {
    const authored = entries(this.authored);
    for (const gesture of this.gestures) {
      const rejected = gesture.rejectedControls;
      if (!rejected) continue;
      const current = authored.get(rejected.id);
      if (
        !current ||
        !sameDefinition(rejected, current) ||
        !changedControlValues(rejected, current)
      )
        continue;
      delete gesture.detail;
      delete gesture.failedOwners;
      delete gesture.rejectedControls;
      gesture.rebasePlacement = true;
      delete gesture.waitingOn;
    }
  }

  private accept(
    gesture: Gesture,
    candidate: NativeCandidate,
    next: MixerEndpoint,
    result: Extract<MixerRevisionReceipt, { outcome: 'applied' }>,
  ) {
    this.noteDetachedOwners(next, result.sampleFrame);
    this.owners = candidate.owners;
    this.audible = next;
    this.audibleRevision = result.audibleRevision;
    this.finishGesture(gesture);
    this.queueAdoptedControls(candidate.preparedControls);
    if (candidate.coldIds.length) this.options.onColdApplied?.(candidate.coldIds);
    this.options.onOwnershipConfirmed?.();
  }

  private queueAdoptedControls(prepared: ReadonlyMap<string, MixerEndpointEntry>) {
    // Native may already have applied while main was still awaiting its receipt.
    // A control committed in that interval had no confirmed incarnation to target.
    if (!prepared.size) return;
    const authored = entries(this.authored);
    const audible = entries(this.audible);
    for (const [id, initial] of prepared) {
      const current = authored.get(id);
      if (current)
        this.queueChangedControls(this.recoveredControls, initial, current, audible.get(id));
    }
  }

  private finishGesture(gesture: Gesture) {
    const index = this.gestures.indexOf(gesture);
    const interrupted = this.interruptedOnUndo(gesture);
    const restored = interrupted ? [...gesture.touched].filter((id) => interrupted.has(id)) : [];
    if (gesture.history) {
      const unsettled = this.unsettledOwners(gesture);
      for (const id of restored) unsettled.add(id);
      this.rememberPlacement(
        gesture.history.afterStateId,
        gesture.after,
        gesture.touched,
        unsettled,
      );
    }
    // An obsolete receipt still updates the audible graph, but its earlier
    // move intent is now superseded by the newer edit that owns this effect.
    if (index < 0) return;
    const pending = restored.map((id): Gesture => ({
      revision: gesture.revision,
      before: this.audible,
      after: gesture.after,
      touched: new Set([id]),
      mixed: false,
    }));
    this.gestures.splice(index, 1, ...pending);
  }

  private async observeRetirement(restoring: ReadonlySet<string>): Promise<ReadonlySet<string>> {
    const expired = new Set<string>();
    if (!this.options.status.cold || this.detachedAt.size === 0) return expired;
    const result = await this.options.client.getMixerRevisionStatus?.();
    if (
      !result?.ok ||
      !this.current() ||
      result.status.engineGeneration !== this.options.status.engineGeneration
    )
      return expired;
    const { frame, sampleRate } = result.status;
    if (frame === undefined || !sampleRate) return expired;
    const frames = BigInt(sampleRate * 10);
    for (const [id, start] of this.detachedAt) {
      if (frame < start + frames) continue;
      if (restoring.has(id) || this.options.owners.has(id)) {
        expired.add(id);
      } else {
        this.detachedAt.delete(id);
        this.owners.delete(id);
        await this.options.releaseColdAutomation?.(id);
      }
    }
    return expired;
  }

  private plan(
    gesture: Gesture,
    graph: MixerEndpoint,
    expired: ReadonlySet<string>,
  ): NativeCandidate | PendingMixerEdit | string {
    if (gesture.mixed) {
      return 'This edit changes mixer routing or other playback dependencies. Reopen project audio to hear it.';
    }
    if (gesture.before.length !== gesture.after.length) return pendingStrips;
    const owners = new Map(this.owners);
    const used = new Set(
      [...owners.values()].flatMap(({ token }) => (token === null ? [] : [token])),
    );
    const coldOwners: MixerRevisionColdOwner[] = [];
    const coldIds: string[] = [];
    const preparedControls = new Map<string, MixerEndpointEntry>();
    const original = entries(gesture.before);
    const desired = entries(gesture.after);
    const authored = entries(this.authored);
    const names = [...gesture.touched].map((id) => desired.get(id)?.name ?? original.get(id)?.name);
    const effect = names.find(Boolean) ?? 'Mixer effect';
    for (const id of gesture.touched) {
      const old = original.get(id);
      const next = desired.get(id);
      if (old?.kind === 'send' || next?.kind === 'send') return pendingSend;
      if (old && next && !sameDefinition(old, next)) {
        return {
          restartRequired: true,
          detail:
            'This edit changes an existing effect definition. Turn Project Audio off, then press Play to hear it.',
        };
      }
      const startup = owners.get(id);
      const needsFresh = expired.has(id) && !startup?.reactivatable;
      if (
        next?.enabled &&
        next.hasDsp &&
        (needsFresh || startup?.token == null || !sameDefinition(startup.entry, next))
      ) {
        const latest = authored.get(id);
        const controls = latest && sameDefinition(next, latest) ? latest : next;
        if (controls.incompatibleChannels) {
          const { inputs, outputs, mixer } = controls.incompatibleChannels;
          gesture.failedOwners = [id];
          return effectFailure(
            [controls],
            `The effect has ${inputs} input and ${outputs} output channels. This mixer uses ${mixer} channels`,
            'Match the input and output channel counts in the effect editor, or undo the edit.',
          );
        }
        if (
          !controls.cold ||
          !this.options.status.cold ||
          (!this.options.status.coldControls &&
            (controls.cold.numeric?.length || controls.cold.strings?.length))
        ) {
          return `${effect} is authored but this engine cannot prepare it during playback. The current mix continues. Correct or undo the edit.`;
        }
        let slot = needsFresh ? (startup?.token ?? 0) : 0;
        if (!needsFresh || startup?.token == null) {
          while (slot < 1024 && used.has(slot)) slot += 1;
        }
        if (slot === 1024) {
          gesture.failedOwners = [id];
          return effectFailure(
            [controls],
            'All live Mixer processor slots are occupied',
            'Undo the edit, allow any draining tails to finish or free an active slot, then try the edit again.',
          );
        }
        if (coldOwners.length === 16) {
          return 'This edit needs more processors than a single live Mixer edit supports. Undo the edit and insert smaller groups.';
        }
        used.add(slot);
        const source =
          (this.options.supportsColdInstruments && controls.coldInstrumentSource) ||
          controls.cold.source;
        coldOwners.push({ ...controls.cold, source, slot });
        coldIds.push(id);
        preparedControls.set(id, controls);
        owners.set(id, {
          entry: controls,
          token: slot,
          bindings: controls.numericBindings,
          strings: new Map(controls.stringBindings?.map(({ id, channel }) => [id, channel])),
        });
      }
      if (!next && startup?.token != null && !this.options.status.tail) {
        return `${effect} is still sounding. This engine cannot let removed effects ring during playback.`;
      }
    }

    return { chains: this.tokens(graph, owners), coldOwners, coldIds, owners, preparedControls };
  }

  private tokens(graph: MixerEndpoint, owners: ReadonlyMap<string, StartupOwner>) {
    return graph.map(({ entries }) =>
      entries.flatMap(({ id }) => {
        const token = owners.get(id)?.token;
        return token === undefined || token === null ? [] : [token];
      }),
    );
  }

  private async recover(
    fence: MixerRevisionFence,
    gesture: Gesture,
    candidate: NativeCandidate,
    mayStillApply: boolean,
  ): Promise<MixerRevisionReceipt | string> {
    const status = await this.options.client.getMixerRevisionStatus?.();
    if (!this.current()) return 'retry';
    const unavailable =
      'Blue could not confirm the audible mixer. Reopen project audio to recover.';
    if (!status?.ok) return unavailable;
    const { ready, engineGeneration, audibleRevision, snapshot, frame } = status.status;
    if (engineGeneration !== fence.engineGeneration || !ready) {
      return { outcome: 'session-ended', audibleRevision };
    }
    if (
      !snapshot ||
      audibleRevision < fence.baseRevision ||
      (snapshot.documentId !== this.documentId &&
        (snapshot.documentId !== null || audibleRevision !== 0n)) ||
      snapshot.chains.length !== this.startupOrder.length
    )
      return unavailable;

    const sameRows = (
      left: readonly (readonly number[])[],
      right: readonly (readonly number[])[],
    ) =>
      left.length === right.length &&
      left.every((row, i) => row.toString() === right[i]?.toString());
    const { lastApplied, chains } = snapshot;
    if (
      lastApplied?.requestId === fence.requestId &&
      lastApplied.desiredRevision === fence.desiredRevision &&
      audibleRevision === fence.baseRevision + 1n &&
      sameRows(chains, candidate.chains)
    ) {
      return {
        outcome: 'applied',
        audibleRevision,
        sampleFrame: lastApplied.sampleFrame,
        order: lastApplied.order,
      };
    }

    if (audibleRevision === fence.baseRevision) {
      // An unconfirmed publish might still reach a later audio block. Only retry
      // when its inspection/cancellation already proved the request was unknown.
      if (
        mayStillApply ||
        gesture.retriedUnchangedBase === audibleRevision ||
        !sameRows(chains, this.tokens(this.audible, this.owners))
      )
        return unavailable;
      gesture.retriedUnchangedBase = audibleRevision;
      return 'retry';
    }

    const byToken = new Map(
      [...this.owners.values()].flatMap(({ token, entry }) =>
        token === null ? [] : [[token, entry] as const],
      ),
    );
    if (chains.some((chain) => chain.some((token) => !byToken.has(token)))) return unavailable;

    const next = this.startupOrder.map(({ key }, index) => {
      const chain = chains[index]!.map((token) => byToken.get(token)!);
      const previous = this.audible[index]!.entries;
      // Disabled/blank entries have authored positions but no native token.
      for (let i = previous.length - 1; i >= 0; i -= 1) {
        const entry = previous[i]!;
        if (this.owners.get(entry.id)?.token != null) continue;
        const successor = previous
          .slice(i + 1)
          .find(({ id }) => chain.some((audible) => audible.id === id));
        const position = successor
          ? chain.findIndex(({ id }) => id === successor.id)
          : chain.length;
        chain.splice(position, 0, entry);
      }
      return { key, entries: chain };
    });

    this.noteDetachedOwners(next, frame);
    this.audible = next;
    this.audibleRevision = audibleRevision;
    return 'retry';
  }

  private noteDetachedOwners(next: MixerEndpoint, frame: bigint | undefined) {
    const desired = entries(next);
    if (frame !== undefined) {
      for (const { id } of entries(this.audible).values()) {
        if (!desired.has(id) && this.owners.get(id)?.token != null) this.detachedAt.set(id, frame);
      }
    }
    for (const id of desired.keys()) this.detachedAt.delete(id);
  }

  private async stageRestoredControls(
    fence: MixerRevisionFence,
    { coldIds, owners, preparedControls }: NativeCandidate,
    upcoming: MixerEndpoint,
    isCurrent: () => boolean,
  ): Promise<boolean> {
    if (!this.options.status.stringControls) return true;
    const client = this.options.client;
    const audible = entries(this.audible);
    const authored = entries(this.authored);
    for (const id of entries(upcoming).keys()) {
      const owner = owners.get(id);
      const target = authored.get(id);
      // A cold descriptor has already staged this incarnation's initial values.
      if (audible.has(id) || coldIds.includes(id) || owner?.token == null || !target) continue;
      for (const { id: widgetId, value } of target.stringBindings ?? []) {
        const channel = owner.strings?.get(widgetId);
        if (!channel) continue;
        if (!isCurrent()) return false;
        const reply = await client.writeMixerString?.(
          { fence, token: owner.token, channel, value },
          isCurrent,
        );
        if (!reply?.ok || reply.receipt.outcome !== 'prepared') return false;
      }
      for (const { id: parameterId, value } of target.numericValues ?? []) {
        const channel = owner.bindings?.get(parameterId);
        if (!channel) continue;
        if (!isCurrent()) return false;
        const reply = await client.writeMixerNumber?.(
          { fence, token: owner.token, channel, value },
          isCurrent,
        );
        if (!reply?.ok || reply.receipt.outcome !== 'prepared') return false;
      }
      preparedControls.set(id, target);
    }
    return true;
  }

  private async publish(
    gesture: Gesture,
    candidate: NativeCandidate,
    next: MixerEndpoint,
  ): Promise<MixerRevisionReceipt | string> {
    const { chains, coldOwners, owners } = candidate;
    const client = this.options.client;
    const base = this.audibleRevision;
    const fence: MixerRevisionFence = {
      documentId: this.documentId,
      engineGeneration: this.options.status.engineGeneration,
      requestId: this.nextRequest++,
      baseRevision: base,
      desiredRevision: BigInt(gesture.revision),
    };
    const desired = this.revision;
    const stillDesired = () => this.current() && this.revision === desired;
    const capture = this.options.capture;
    const requestNs = capture ? process.hrtime.bigint() : 0n;
    const releaseStagedAutomation = candidate.coldIds.length
      ? await this.options.stageColdAutomation?.(
          candidate.coldIds.map((id) => ({ id, bindings: owners.get(id)?.bindings })),
          stillDesired,
        )
      : undefined;
    if (!stillDesired()) {
      await (releaseStagedAutomation || undefined)?.();
      return 'retry';
    }
    if (releaseStagedAutomation === false) {
      return 'Blue could not prepare this effect’s automation. Adjust or undo the edit.';
    }
    let result = await client.prepareMixerRevision({
      fence,
      chains,
      ...(coldOwners.length ? { coldOwners } : {}),
    });
    const prepared = result.ok && result.receipt.outcome === 'prepared' ? result.receipt : null;
    const readyNs = capture && prepared ? process.hrtime.bigint() : null;
    const readyFrame = prepared?.readyFrame ?? null;
    if (!this.current()) return 'retry';
    if (result.ok && result.receipt.outcome === 'prepared' && stillDesired()) {
      const staged = await this.stageRestoredControls(fence, candidate, next, stillDesired);
      if (!staged && stillDesired()) {
        const cancelled = await client.cancelMixerRevision(fence);
        if (cancelled.ok && cancelled.receipt.outcome === 'applied') result = cancelled;
        else {
          await releaseStagedAutomation?.();
          return 'Blue could not restore the mixer effect controls. Adjust or undo the edit.';
        }
      } else if (stillDesired()) {
        result = await client.publishMixerRevision(fence, stillDesired);
      }
    }

    let cancelled = false;
    const cancel = async (): Promise<MixerRevisionReply> => {
      cancelled = true;
      return client.cancelMixerRevision(fence);
    };
    if (
      !stillDesired() &&
      this.current() &&
      (!result.ok || result.receipt.outcome === 'prepared' || result.receipt.outcome === 'pending')
    ) {
      result = await cancel();
    }
    const wait =
      this.options.wait ?? (() => new Promise<void>((resolve) => setTimeout(resolve, 10)));
    const record = async (receipt: MixerRevisionReceipt) => {
      if (receipt.outcome !== 'applied') await releaseStagedAutomation?.();
      capture?.({
        fence,
        chains,
        owners: [...owners.values()].map(({ entry, token }) => ({
          id: entry.id,
          kind: entry.kind,
          token,
        })),
        requestNs,
        readyNs,
        readyFrame,
        completionNs: process.hrtime.bigint(),
        receipt,
      });
      return receipt;
    };
    const recover = async (mayStillApply: boolean) => {
      const check = async () => {
        // Reconfirm cancellation when a publish may still be queued at the old base.
        // Inspectable transport recovery also works if the original operation ran.
        const cancellation = mayStillApply ? await client.cancelMixerRevision(fence) : undefined;
        if (cancellation?.ok && cancellation.receipt.outcome === 'applied') {
          return record(cancellation.receipt);
        }
        const pending =
          mayStillApply &&
          (!cancellation?.ok ||
            (cancellation.receipt.outcome !== 'cancelled' &&
              cancellation.receipt.outcome !== 'unknown'));
        const result = await this.recover(fence, gesture, candidate, pending);
        if (result === 'retry') await releaseStagedAutomation?.();
        return typeof result === 'string' ? result : record(result);
      };
      const checkedRevision = this.revision;
      const result = await check();
      if (typeof result === 'string' && result !== 'retry') {
        this.deferredReceipt = { gesture, candidate, next, checkedRevision, recover: check };
      }
      return result;
    };
    for (let attempt = 0; attempt < 100 && this.current(); attempt += 1) {
      if (result.ok) {
        const { receipt } = result;
        if (receipt.outcome === 'cancelled' && !stillDesired()) {
          await record(receipt);
          return 'retry';
        }
        if (receipt.outcome === 'unknown' || receipt.outcome === 'stale-base')
          return recover(false);
        if (receipt.outcome !== 'pending' && receipt.outcome !== 'prepared') return record(receipt);
      } else if (!result.uncertain) {
        await releaseStagedAutomation?.();
        return result.message;
      }
      await wait();
      result =
        !stillDesired() && !cancelled && this.current()
          ? await cancel()
          : await client.inspectMixerRevision(fence);
    }
    if (!this.current()) return 'retry';
    // A timed-out request can still be queued. Only an applied receipt or a
    // later authoritative graph proves the native side has passed its base.
    return recover(true);
  }
}
