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
  readonly unheard: ReadonlySet<string>;
}

type RevisionClient = Pick<
  EngineClient,
  'prepareMixerRevision' | 'publishMixerRevision' | 'cancelMixerRevision' | 'inspectMixerRevision'
> &
  Partial<Pick<EngineClient, 'getMixerRevisionStatus' | 'writeMixerString' | 'writeMixerNumber'>>;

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
  };
  detail?: string;
  failedOwners?: readonly string[];
  rejectedControls?: MixerEndpointEntry;
  waitingOn?: MixerEndpoint;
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

function applyGesture(
  audible: MixerEndpoint,
  authored: MixerEndpoint,
  gesture: Gesture,
  owners: LiveMixerStartup['owners'],
  heardPlacements?: ReadonlyMap<string, HeardPlacement>,
) {
  const { before, after, touched } = gesture;
  const previous = entries(before);
  const heard = entries(audible);
  const desired = entries(after);
  const current = entries(authored);
  for (const id of touched) {
    const original = previous.get(id);
    const active = heard.get(id);
    const restore = !active && owners.has(id);
    if (desired.has(id) && original && !restore && (!active || !sameDefinition(original, active))) {
      return null;
    }
  }
  const next = audible.map((site) => ({
    key: site.key,
    entries: site.entries.filter(({ id }) => !touched.has(id)),
  }));
  const sites = new Map(next.map((site) => [site.key, site.entries]));
  for (const site of after) {
    const row = sites.get(site.key);
    for (let position = site.entries.length - 1; position >= 0; position -= 1) {
      const entry = site.entries[position]!;
      if (!touched.has(entry.id)) continue;
      if (!row) return null;
      // An unavailable entry still in the document is a dependency. A removed
      // entry or one absent from this recorded placement cannot anchor a replay.
      const placement = heardPlacements?.get(entry.id);
      let successor = position + 1;
      while (successor < site.entries.length) {
        const { id } = site.entries[successor]!;
        if (
          heard.has(id) ||
          (current.has(id) && !(placement?.site === site.key && placement.unheard.has(id)))
        )
          break;
        successor += 1;
      }
      const anchor = site.entries[successor];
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
  private retainedHistoryStates = new Set<string>();
  private wasReportingIssue = false;
  private deferredReceipt: DeferredReceipt | null = null;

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
    if (!this.current() || this.deferredReceipt) return undefined;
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
    return (
      this.owners.get(id) === this.options.owners.get(id) &&
      this.getEffectBindings(id, definitionKey) !== undefined
    );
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
    await this.writeEffectControl(id, definitionKey, isCurrent, (target, canSend) => {
      const channel = target.owner.strings?.get(widgetId);
      if (channel) {
        return this.options.client.writeMixerString?.(
          { fence: this.controlFence(target.audibleRevision), token: target.token, channel, value },
          canSend,
        );
      }
    });
  }

  async writeEffectNumbers(
    id: string,
    definitionKey: string,
    values: readonly { parameterId: string; value: number }[],
    isCurrent: () => boolean,
  ): Promise<boolean> {
    if (!this.options.status.stringControls || !this.options.client.writeMixerNumber) return false;
    const writeNumber = this.options.client.writeMixerNumber.bind(this.options.client);
    for (const { parameterId, value } of values) {
      if (!isCurrent()) break;
      await this.writeEffectControl(id, definitionKey, isCurrent, (target, canSend) => {
        const channel = target.owner.bindings?.get(parameterId);
        if (channel && Number.isFinite(value)) {
          return writeNumber(
            {
              fence: this.controlFence(target.audibleRevision),
              token: target.token,
              channel,
              value,
            },
            canSend,
          );
        }
      });
    }
    return true;
  }

  private async writeEffectControl(
    id: string,
    definitionKey: string,
    isCurrent: () => boolean,
    write: (
      target: EffectControlOwner,
      canSend: () => boolean,
    ) => Promise<MixerRevisionReply> | undefined,
  ) {
    const readOwner = () => this.getEffectControlOwner(id, definitionKey);
    const send = (target: EffectControlOwner) =>
      write(target, () => {
        const latest = readOwner();
        return (
          latest?.owner === target.owner &&
          latest.audibleRevision === target.audibleRevision &&
          isCurrent()
        );
      });
    const target = readOwner();
    if (!target || !isCurrent()) return;
    const reply = await send(target);
    if (!reply || (reply.ok && reply.receipt.outcome !== 'stale-base')) return;
    await this.pending;
    const latest = readOwner();
    if (
      latest?.owner === target.owner &&
      latest.audibleRevision !== target.audibleRevision &&
      isCurrent()
    ) {
      await send(latest);
    }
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
    if (history) {
      this.retainedHistoryStates = new Set(history.retainedStateIds);
      for (const state of this.heardHistory.keys()) {
        if (!this.retainedHistoryStates.has(state)) this.heardHistory.delete(state);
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
      },
    };
    this.rememberPlacement(history?.beforeStateId, this.authored, nextGesture.touched);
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
    this.heardHistory.clear();
  }

  private rememberPlacement(
    state: string | undefined,
    authored: MixerEndpoint,
    touched: ReadonlySet<string>,
  ) {
    if (!state || !this.retainedHistoryStates.has(state)) return;
    const audibleOwners = entries(this.audible);
    const audibleSites = new Map(this.audible.map((site) => [site.key, site.entries]));
    for (const site of authored) {
      const heard = audibleSites.get(site.key);
      if (!heard?.some(({ id, kind }) => kind === 'effect' && touched.has(id))) continue;
      const projected = site.entries.filter(({ id }) => audibleOwners.has(id));
      const positions = new Map(heard.map(({ id }, i) => [id, i]));
      if (projected.length !== heard.length || projected.some(({ id }) => !positions.has(id)))
        continue;
      const unheard = new Set(
        site.entries.filter(({ id }) => !audibleOwners.has(id)).map(({ id }) => id),
      );
      if (!unheard.size) continue;
      const placements = this.heardHistory.get(state) ?? new Map<string, HeardPlacement>();
      for (const [position, entry] of projected.entries()) {
        if (entry.kind !== 'effect' || !touched.has(entry.id)) continue;
        const audiblePosition = positions.get(entry.id)!;
        // Independent moves can reorder peers on either side of this owner.
        if (
          sameDefinition(entry, heard[audiblePosition]!) &&
          projected.every(({ id }, i) => i < position === positions.get(id)! < audiblePosition)
        ) {
          placements.set(entry.id, { site: site.key, unheard });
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
          this.nextGesture() &&
          (!this.deferredReceipt || this.deferredReceipt.checkedRevision < this.revision)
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

  private report(owners: readonly string[], detail: string | null) {
    if (!this.current() || (!this.wasReportingIssue && detail === null)) return;
    this.wasReportingIssue = detail !== null;
    this.options.onIssue?.({
      documentId: this.documentId,
      revision: this.revision,
      owners,
      detail,
    });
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
        }
      }
      if (sameEndpoint(this.audible, this.authored)) {
        this.gestures = [];
        this.report([], null);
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
              'A mixer edit is waiting for an effect or insertion position that is not sounding.',
          );
        return;
      }
      const expired =
        this.options.status.cold && this.detachedAt.size > 0
          ? await this.observeRetirement(gesture.touched)
          : new Set<string>();
      if (!this.current() || !this.gestures.includes(gesture)) continue;
      if (gesture.history)
        this.rememberPlacement(
          gesture.history.beforeStateId,
          gesture.history.before,
          gesture.touched,
        );
      const placements = gesture.history?.replay
        ? this.heardHistory.get(gesture.history.afterStateId)
        : undefined;
      const next = applyGesture(this.audible, this.authored, gesture, this.owners, placements);
      if (!next) {
        gesture.waitingOn = this.audible;
        continue;
      }
      if (sameEndpoint(this.audible, next)) {
        this.rememberPlacement(gesture.history?.afterStateId, gesture.after, gesture.touched);
        this.remove(gesture);
        continue;
      }
      const candidate = this.plan(gesture, next, expired);
      if (typeof candidate === 'string') {
        gesture.detail = candidate;
        continue;
      }
      const oldChains = this.tokens(this.audible, this.owners);
      if (
        !candidate.coldOwners.length &&
        candidate.chains.every((chain, i) => chain.toString() === oldChains[i]?.toString())
      ) {
        this.audible = next;
        this.rememberPlacement(gesture.history?.afterStateId, gesture.after, gesture.touched);
        this.remove(gesture);
        continue;
      }
      const result = await this.publish(gesture, candidate, next);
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
    this.rememberPlacement(gesture.history?.afterStateId, gesture.after, gesture.touched);
    this.reconcileAdoptedControls(candidate.preparedControls);
    if (candidate.coldIds.length) this.options.onColdApplied?.(candidate.coldIds);
    this.remove(gesture);
  }

  private reconcileAdoptedControls(prepared: ReadonlyMap<string, MixerEndpointEntry>) {
    // Native may already have applied while main was still awaiting its receipt.
    // A control committed in that interval had no confirmed incarnation to target.
    const failed = (error: unknown) =>
      console.warn('[mixer] Could not update adopted controls', error);
    for (const [id, initial] of prepared) {
      const owner = this.owners.get(id)!;
      const readCurrent = () =>
        this.owners.get(id) === owner ? entries(this.authored).get(id) : undefined;
      const current = readCurrent();
      if (!current || !sameDefinition(initial, current)) continue;
      for (const { id: widgetId, value } of current.stringBindings ?? []) {
        if (initial.stringBindings?.find(({ id }) => id === widgetId)?.value === value) continue;
        void this.writeEffectString(
          id,
          current.definitionKey,
          widgetId,
          value,
          () => readCurrent()?.stringBindings?.find(({ id }) => id === widgetId)?.value === value,
        ).catch(failed);
      }
      for (const { id: parameterId, value } of current.numericValues ?? []) {
        if (initial.numericValues?.find(({ id }) => id === parameterId)?.value === value) continue;
        void this.writeEffectNumbers(
          id,
          current.definitionKey,
          [{ parameterId, value }],
          () => readCurrent()?.numericValues?.find(({ id }) => id === parameterId)?.value === value,
        ).catch(failed);
      }
    }
  }

  private remove(gesture: Gesture) {
    this.gestures = this.gestures.filter((edit) => edit !== gesture);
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
  ): NativeCandidate | string {
    if (gesture.mixed || gesture.before.length !== gesture.after.length) {
      return 'This edit changes mixer routing or other playback dependencies. Reopen project audio to hear it.';
    }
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
      if (
        old?.kind === 'send' ||
        next?.kind === 'send' ||
        (old && next && !sameDefinition(old, next))
      ) {
        return 'This edit changes an existing definition or Send. Reopen project audio to hear it.';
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
