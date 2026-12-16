import {
  BlueSynthBuilder,
  Channel,
  GenericInstrument,
  Mixer,
  TrackLayerGroup,
  prepareLiveOrchestraCandidate,
  type BlueData,
  type Instrument,
  type InstrumentAssignment,
  type LiveOrchestraPlan,
  type ScoreTrack,
} from '@blue/data';
import type { OrchestraRevisionOperation, OrchestraRevisionReceipt } from '@blue/engine-client';
import type {
  LiveOrchestraApplyRequest,
  LiveOrchestraApplyResult,
  LiveOrchestraStatusSnapshot,
  LiveOrchestraReason,
  LiveOrchestraOwnerStatus,
} from '../shared/live-orchestra';
import { PROJECT_MESSAGES_TAB } from '../shared/xml-diagnostics';
import {
  getLiveOrchestraAssignmentKey,
  getLiveOrchestraTrackKey,
  transferProjectEditorIdentities,
} from '../shared/project-editor/identity';
import {
  assignHistoryNodeId,
  getHistoryNodeId,
} from '../shared/project-editor/history-node-identity';
import type {
  CommittedRuntimeRevision,
  OrchestraHistoryTransition,
} from './project-runtime-reconciliation';
import {
  OrchestraFailure,
  OrchestraPublication,
  type OrchestraInitializationFailure,
  type OrchestraTransport,
} from './live-orchestra-publication';

interface Version {
  id: bigint;
  body: string;
}
interface Endpoint extends Version {
  compiled: string;
  target: number;
}
interface SourceEdge {
  entryId: string;
  beforeStateId: string;
  afterStateId: string;
  before: Version;
  after: Version;
  audio?: { before: Endpoint | null; after: Endpoint | null };
  structuralIntent?: Endpoint | null;
}
interface InFlightSource {
  readonly edge?: SourceEdge;
  readonly audio: NonNullable<SourceEdge['audio']>;
  undo: boolean;
  cancelForSaveAs: boolean;
}
interface Row {
  key: string;
  nativeKey?: bigint;
  publicId: string;
  track?: { trackId: string; target: number };
  instrumentId?: number;
  enabled: boolean;
  authored: Version;
  accepted: Endpoint | null;
  lastAccepted: Endpoint | null;
  edges: Map<string, SourceEdge>;
  inFlight?: InFlightSource;
  pending?: string;
  pendingStructural?: boolean;
  disabledEditBaseline?: string;
  attempt: number;
  reason?: LiveOrchestraReason;
}
interface AcceptedRequest {
  readonly requestId: bigint;
  readonly row: Row;
  readonly previous: Endpoint;
  readonly replacement: Endpoint;
  readonly edge?: SourceEdge;
}
function authoredBody(instrument: unknown): string {
  if (instrument instanceof BlueSynthBuilder) return instrument.getInstrumentText();
  return instrument instanceof GenericInstrument ? instrument.getText() : '';
}

const numericTarget = (label: string) =>
  /^[1-9]\d{0,4}$/.test(label) && Number(label) <= 32767 ? Number(label) : undefined;

export interface AppliedOrchestraAction {
  kind: 'orchestra';
  frame: bigint;
  order: number;
  publicId: number;
  body: string;
  operation?: 'install' | 'withdraw' | 'renumber';
  previousPublicId?: number;
  ownerKey?: string;
  trackId?: string;
}
interface Options {
  capture?(action: AppliedOrchestraAction): void;
  documentId: string;
  generation: bigint;
  plan: LiveOrchestraPlan;
  read: () => BlueData;
  startupProject?: BlueData;
  structuralSupported?: boolean;
  trackKeys?: ReadonlyMap<string, number>;
  onStructuralApplied?: () => void;
  onInitializationFailure?: () => void;
  transport: OrchestraTransport;
  notify: (snapshot: LiveOrchestraStatusSnapshot) => void;
}
function display({ id }: Version) {
  return { version: String(id), label: 'v' + id };
}
const reopen = new Set(['unsupported', 'capacity', 'gap', 'fault', 'session-ended', 'dependency']);
const message = (e: unknown) => (e instanceof Error ? e.message : String(e));
const sameEndpoint = (a: Endpoint | null, b: Endpoint | null) =>
  a === b ||
  (a !== null &&
    b !== null &&
    a.target === b.target &&
    a.body === b.body &&
    a.compiled === b.compiled);
type SourceSite = LiveOrchestraPlan['definitions'][number];

function tracks(data: BlueData): Map<string, ScoreTrack> {
  const owners = new Map<string, ScoreTrack>();
  for (const group of data.getScore()) {
    if (!(group instanceof TrackLayerGroup)) continue;
    for (const track of group) owners.set(getLiveOrchestraTrackKey(group, track), track);
  }
  return owners;
}

// A UDO or global supplied by another instrument can be used transitively.
// Compare declarations in project order, without regenerating the CSD, expanding
// widgets on the document or treating unrelated instrument body edits as startup changes.
function startupDeclarations(data: BlueData): string {
  const sections: string[][] = [];
  const collect = (owner: string, instrument: Instrument | null) => {
    if (!(instrument instanceof GenericInstrument || instrument instanceof BlueSynthBuilder))
      return;
    const declarations = [
      instrument.getGlobalOrc(),
      instrument.getGlobalSco(),
      instrument.getOpcodeList().toString(),
      instrument instanceof BlueSynthBuilder ? instrument.getAlwaysOnInstrumentText() : '',
    ];
    if (declarations.some((text) => text.trim())) sections.push([owner, ...declarations]);
  };
  for (const { enabled, arrangementId, instr } of data.getArrangement().getArrangement())
    if (enabled) collect('instrument:' + arrangementId, instr);
  for (const [key, track] of tracks(data)) collect('track:' + key, track.getInstrument());
  return JSON.stringify([
    data.getGlobalOrcSco().getGlobalOrc(),
    data.getGlobalOrcSco().getGlobalSco(),
    data.getTableSet().getAllTables(),
    data.getOpcodeList().toString(),
    sections,
  ]);
}

function hasDefaultRoute(channel: Channel | undefined): boolean {
  if (!channel) return true;
  const neutral = new Channel();
  return (
    channel.getOutChannel() === neutral.getOutChannel() &&
    channel.getLevel() === neutral.getLevel() &&
    channel.getVolume() === neutral.getVolume() &&
    channel.getPan() === neutral.getPan() &&
    channel.getPanWidth() === neutral.getPanWidth() &&
    channel.getDualPanLeft() === neutral.getDualPanLeft() &&
    channel.getDualPanRight() === neutral.getDualPanRight() &&
    channel.getStereoPanMode() === neutral.getStereoPanMode() &&
    !channel.isMuted() &&
    !channel.isSolo() &&
    !channel.getPreEffects().length &&
    !channel.getPostEffects().length &&
    ![
      channel.getLevelParameter(),
      channel.getPanParameter(),
      channel.getPanWidthParameter(),
      channel.getDualPanLeftParameter(),
      channel.getDualPanRightParameter(),
    ].some((p) => p.isAutomationEnabled())
  );
}

/** Owned by one shared graph. Only immutable submitted bodies cross the async boundary.
 * The native map supplies accepted bodies to future attacks. Score preparation always
 * uses the fixed startup template, including after a successful replacement. */
export class LiveOrchestraReconciliation {
  private readonly rows = new Map<string, Row>();
  private readonly sites = new Map<number, SourceSite>();
  private readonly startupAssignments = new Map<string, InstrumentAssignment>();
  private readonly startupTracks: Map<string, ScoreTrack>;
  private readonly startupMixer: BlueData;
  private readonly declarations: string;
  private readonly usedTargets = new Set<number>();
  private readonly recoverable = new Map<number, AcceptedRequest>();
  private initializationPoll?: Promise<void>;
  private nextNativeKey = 32768n;
  private readonly publisher: OrchestraPublication;
  private version = 0n;
  private sequence = 1n;
  private queue = Promise.resolve();
  private alive = true;
  private appliedEntries: readonly string[] = [];
  private budget = Infinity;
  constructor(private readonly options: Options) {
    this.publisher = new OrchestraPublication(
      options.transport,
      options.structuralSupported ? (failure) => this.onInitializationFailure(failure) : undefined,
    );
    const initial = options.startupProject ?? options.read();
    this.startupMixer = initial.deepCopy('history');
    transferProjectEditorIdentities(initial, this.startupMixer);
    this.startupTracks = tracks(this.startupMixer);
    this.declarations = startupDeclarations(this.startupMixer);
    for (const a of this.startupMixer.getArrangement().getArrangement())
      this.startupAssignments.set(getLiveOrchestraAssignmentKey(a), a);
    for (const d of options.plan.definitions) {
      this.sites.set(d.publicId, d);
      if (d.owner.kind === 'track') {
        if (!options.structuralSupported || !options.trackKeys?.has(d.owner.trackId)) continue;
        const trackId = d.owner.trackId;
        const site = Array.from(this.startupTracks).filter(
          ([, track]) => track.getUniqueId() === trackId,
        );
        if (site.length !== 1) continue;
        const [key, track] = site[0]!;
        const instrument = track.getInstrument() ?? undefined;
        const row = this.newRow(key, String(d.publicId), instrument, Boolean(instrument));
        row.track = { trackId, target: d.publicId };
        if (!d.dormant) this.seed(row, d);
        continue;
      }
      const a = this.startupAssignments.get(d.owner.key);
      if (d.dormant || !a) continue;
      const row = this.newRow(d.owner.key, a.arrangementId, a.instr, a.enabled);
      this.seed(row, d);
    }
    if (options.structuralSupported) {
      for (const [key, a] of this.startupAssignments) {
        const target = numericTarget(a.arrangementId);
        if (!this.rows.has(key) && target !== undefined && this.sites.get(target)?.dormant)
          this.newRow(key, a.arrangementId, a.instr, a.enabled);
      }
    }
  }
  private seed(row: Row, site: SourceSite) {
    row.nativeKey = BigInt(site.publicId);
    const startup = { ...row.authored, compiled: site.compiledBody, target: site.publicId };
    row.accepted = row.lastAccepted = startup;
    this.usedTargets.add(site.publicId);
  }

  private newRow(
    key: string,
    publicId: string,
    instrument: Instrument | undefined,
    enabled: boolean,
  ): Row {
    const row: Row = {
      key,
      publicId,
      instrumentId: instrument && getHistoryNodeId(instrument),
      enabled,
      authored: { id: ++this.version, body: authoredBody(instrument) },
      accepted: null,
      lastAccepted: null,
      edges: new Map(),
      attempt: 0,
    };
    this.rows.set(key, row);
    return row;
  }

  get startupSnapshot(): BlueData {
    return this.startupMixer;
  }

  get acceptedColdPublicIds(): ReadonlySet<number> {
    const result = new Set<number>();
    for (const { accepted, track } of this.rows.values()) {
      if (!track && accepted && this.sites.get(accepted.target)?.dormant)
        result.add(accepted.target);
    }
    return result;
  }

  get acceptedTrackTargets(): ReadonlyMap<string, number> {
    const result = new Map<string, number>();
    const present = tracks(this.options.read());
    for (const { accepted, key, track } of this.rows.values()) {
      if (accepted && track && present.has(key)) result.set(track.trackId, accepted.target);
    }
    return result;
  }

  get withdrawnPublicIds(): ReadonlySet<number> {
    // Startup entries for managed Track and Arrangement sources survive in
    // the compiled catalog. Remove a public ID only after native withdrawal.
    const result = new Set(this.usedTargets);
    for (const { accepted } of this.rows.values()) {
      if (accepted) result.delete(accepted.target);
    }
    return result;
  }

  snapshot(): LiveOrchestraStatusSnapshot {
    return {
      documentId: this.options.documentId,
      generation: String(this.options.generation),
      sequence: String(this.sequence),
      owners: Array.from(this.rows.values(), (row): LiveOrchestraOwnerStatus => ({
        owner: { kind: row.track ? 'track' : 'arrangement', key: row.key },
        publicId: row.publicId,
        authored: display(row.authored),
        accepted: this.alive && row.accepted ? display(row.accepted) : null,
        pendingCorrelation: row.pending ?? null,
        activity: Boolean(row.pending),
        state: !this.alive
          ? 'audio-off'
          : row.pending
            ? 'preparing'
            : row.reason
              ? reopen.has(row.reason.code)
                ? 'reopen-audio'
                : 'failed'
              : !row.enabled || !row.authored.body.trim()
                ? 'inactive'
                : row.authored.id === row.accepted?.id
                  ? 'current'
                  : 'edited',
        ...(row.reason ? { reason: row.reason, outputReference: PROJECT_MESSAGES_TAB } : {}),
      })),
    };
  }
  private publish() {
    this.sequence++;
    const snapshot = this.snapshot();
    try {
      this.options.notify(snapshot);
    } catch (error) {
      // Closing an editor must not reject the serial queue for later Apply requests.
      console.warn('Unable to publish an Orchestra update.', error);
    }
  }

  projectForPlayback(data: BlueData): BlueData {
    const projectRows = data.getArrangement().getArrangement();
    const trackOverlays = new Set<string>();
    for (const [key, track] of tracks(data)) {
      if (!this.rows.get(key)?.track) continue;
      const startup = this.startupTracks.get(key)?.getInstrument();
      const current = track.getInstrument();
      if (
        this.instrumentIdentity(current) !== this.instrumentIdentity(startup) ||
        authoredBody(current) !== authoredBody(startup)
      )
        trackOverlays.add(key);
    }
    const needsOverlay =
      projectRows.some((a) => {
        const key = getLiveOrchestraAssignmentKey(a);
        if (!this.rows.has(key)) return false;
        const startup = this.startupAssignments.get(key);
        if (this.options.structuralSupported && (!startup || !this.sameStartupSlot(a, startup)))
          return true;
        return (
          startup?.arrangementId === a.arrangementId &&
          authoredBody(a.instr) !== authoredBody(startup.instr)
        );
      }) ||
      (this.options.structuralSupported &&
        Array.from(this.startupAssignments).some(
          ([key]) =>
            this.rows.has(key) &&
            !projectRows.some((a) => getLiveOrchestraAssignmentKey(a) === key),
        ));
    if (!needsOverlay && !trackOverlays.size) return data;
    const copy = data.deepCopy('history');
    transferProjectEditorIdentities(data, copy);
    for (const [key, track] of tracks(copy)) {
      if (!trackOverlays.has(key)) continue;
      const startup = this.startupTracks.get(key)?.getInstrument();
      const current = track.getInstrument();
      if (!startup || this.instrumentIdentity(current) !== this.instrumentIdentity(startup)) {
        track.setOwnedInstrument(startup?.deepCopy('history') ?? null);
      } else if (current instanceof GenericInstrument) {
        current.setText(authoredBody(startup));
      } else if (current instanceof BlueSynthBuilder) {
        current.setInstrumentText(authoredBody(startup));
      }
    }
    const restoredIds = new Set<string>();
    for (const a of copy.getArrangement().getArrangement()) {
      const key = getLiveOrchestraAssignmentKey(a);
      if (!this.rows.has(key)) continue;
      const startup = this.startupAssignments.get(key);
      if (this.options.structuralSupported && (!startup || !this.sameStartupSlot(a, startup))) {
        copy.getArrangement().removeInstrumentById(a.arrangementId);
        restoredIds.add(a.arrangementId);
        continue;
      }
      if (startup?.arrangementId !== a.arrangementId) continue;
      const initial = authoredBody(startup.instr);
      if (a.instr instanceof BlueSynthBuilder) a.instr.setInstrumentText(initial);
      else if (a.instr instanceof GenericInstrument) a.instr.setText(initial);
    }
    if (this.options.structuralSupported) {
      const present = new Set(
        copy.getArrangement().getArrangement().map(getLiveOrchestraAssignmentKey),
      );
      let index = 0;
      for (const [key, initial] of this.startupAssignments) {
        if (this.rows.has(key) && !present.has(key)) {
          // Use the exact saved assignment owner and its original source slot.
          const arrangement = copy.getArrangement();
          arrangement.addInstrumentAtIndex(
            initial.instr.deepCopy('history'),
            index,
            initial.arrangementId,
          );
          const [restored] = arrangement
            .getArrangement()
            .filter((a) => a.arrangementId === initial.arrangementId);
          restored!.enabled = initial.enabled;
          assignHistoryNodeId(restored!, getHistoryNodeId(initial));
          restoredIds.add(initial.arrangementId);
        }
        index++;
      }
      this.restoreMixerSlots(copy, restoredIds);
    }
    return copy;
  }

  private sameStartupSlot(current: InstrumentAssignment, initial: InstrumentAssignment): boolean {
    return (
      current.arrangementId === initial.arrangementId &&
      current.enabled === initial.enabled &&
      getHistoryNodeId(current.instr) === getHistoryNodeId(initial.instr)
    );
  }

  private instrumentIdentity(instrument: Instrument | null | undefined): number | undefined {
    return instrument ? getHistoryNodeId(instrument) : undefined;
  }

  private restoreMixerSlots(copy: BlueData, ids: ReadonlySet<string>) {
    const list = copy.getMixer().getChannels();
    const initial = this.startupMixer.getMixer().getChannels();
    const label = (channel: Channel) => channel.getAssociation().trim() || channel.getName();
    for (let index = list.length - 1; index >= 0; index--) {
      if (ids.has(label(list[index]!))) list.splice(index, 1);
    }
    initial.forEach((channel, index) => {
      if (ids.has(label(channel))) list.splice(index, 0, channel.deepCopy('history') as Channel);
    });
  }

  reconcile(commit: CommittedRuntimeRevision): boolean {
    if (!this.alive || commit.documentId !== this.options.documentId) return false;
    const h = commit.orchestraHistory;
    if (h) {
      this.appliedEntries = h.applied;
      this.budget = h.byteBudget;
    }
    const data = this.options.read();
    const pending = new Map(
      data
        .getArrangement()
        .getArrangement()
        .map((a) => [getLiveOrchestraAssignmentKey(a), a]),
    );
    const liveTracks = tracks(data);
    const directStructure = commit.patches.some(
      (p) => (p.orchestra?.type as string) === 'structuralChange',
    );
    const structuralTargets = new Set<string>();
    const trackTargets = new Set<string>();
    for (const { orchestra, score } of commit.patches) {
      if (orchestra?.type === 'replaceInstrument' || orchestra?.type === 'convertGenericToBsb')
        structuralTargets.add(orchestra.assignmentId);
      if (score?.type === 'createTrackInstrument' || score?.type === 'replaceTrackInstrument')
        trackTargets.add(score.track.trackId);
    }
    const knownIds = new Set(
      Array.from(this.rows.values())
        .filter((row) => !row.track)
        .map((row) => row.publicId),
    );
    let changed = false;
    let added = false;
    for (const row of this.rows.values()) {
      if (row.track) {
        changed =
          this.updateTrack(
            row,
            liveTracks.get(row.key),
            h,
            trackTargets.has(row.track.trackId),
            directStructure,
          ) || changed;
      } else {
        const assignment = pending.get(row.key);
        pending.delete(row.key);
        changed =
          this.updateRow(
            row,
            assignment,
            h,
            data,
            structuralTargets.has(row.publicId),
            directStructure,
          ) || changed;
      }
      if (h) for (const id of row.edges.keys()) if (!h.retained.includes(id)) row.edges.delete(id);
    }
    if (this.options.structuralSupported) {
      const duplicateDraft = commit.patches.some((p) => {
        const op = p.orchestra;
        return (
          op?.type === 'duplicateAssignment' &&
          Array.from(this.rows.values()).some(
            (row) =>
              row.publicId === op.sourceAssignmentId && row.accepted?.body !== row.authored.body,
          )
        );
      });
      for (const [key, assignment] of pending) {
        if (this.startupAssignments.has(key)) continue;
        const row = this.newRow(
          key,
          assignment.arrangementId,
          assignment.instr,
          assignment.enabled,
        );
        const edge = this.change(row, row.authored.body, h, true);
        if (duplicateDraft) {
          row.reason = {
            code: 'draft',
            message: 'The copy includes unconfirmed source. Apply it to hear the copy.',
          };
        } else {
          this.reconcileStructure(row, assignment, edge, data, {
            wasEnabled: false,
            replaced: false,
          });
        }
        changed = true;
        added = true;
      }
    }
    if (changed) this.publish();
    if (h?.sourceOnly)
      return h.ownerKeys.every((key) => {
        const row = this.rows.get(key);
        return row && (row.enabled || this.options.structuralSupported);
      });
    if (this.options.structuralSupported && h?.structureOnly && changed) return true;
    return (
      commit.patches.length > 0 &&
      commit.patches.every((p) => {
        if (Object.keys(p).length !== 1) return false;
        const op = p.orchestra;
        if (op?.type === 'updateInstrument')
          return (
            Object.keys(op.patch).length === 1 &&
            (op.patch.text !== undefined || op.patch.instrumentText !== undefined) &&
            knownIds.has(op.assignmentId)
          );
        if (!this.options.structuralSupported) return false;
        if (
          op?.type === 'addInstrument' ||
          op?.type === 'duplicateAssignment' ||
          op?.type === 'pasteInstrument'
        )
          return added;
        if (
          op?.type === 'removeAssignment' ||
          op?.type === 'updateAssignment' ||
          op?.type === 'replaceInstrument' ||
          op?.type === 'convertGenericToBsb'
        )
          return knownIds.has(op.assignmentId);
        const score = p.score;
        if (
          score?.type === 'createTrackInstrument' ||
          score?.type === 'replaceTrackInstrument' ||
          score?.type === 'clearTrackInstrument'
        )
          return Array.from(this.rows.values()).some(
            (row) => row.track?.trackId === score.track.trackId && liveTracks.has(row.key),
          );
        return false;
      })
    );
  }

  private updateTrack(
    row: Row,
    track: ScoreTrack | undefined,
    h: OrchestraHistoryTransition | undefined,
    explicitReplacement: boolean,
    directStructure: boolean,
  ): boolean {
    const instrument = track?.getInstrument() ?? undefined;
    const instrumentId = this.instrumentIdentity(instrument);
    const body = instrument ? authoredBody(instrument) : '';
    const sourceOnly = Boolean(h?.sourceOnly && h.ownerKeys.includes(row.key));
    const structural =
      !sourceOnly &&
      (explicitReplacement ||
        row.instrumentId !== instrumentId ||
        (directStructure && body !== row.authored.body));
    if (!structural && body === row.authored.body) return false;
    row.enabled = Boolean(instrument);
    row.instrumentId = instrumentId;
    this.invalidate(row, !structural && Boolean(row.pendingStructural));
    const edge = this.change(row, body, h, structural);
    if (!structural || (h && h.direction !== 'commit' && edge)) return true;
    if (!instrument) this.submitStructure(row, null, 'track-clear-', edge);
    else if (body.trim()) {
      try {
        const desired = this.compileEndpoint(row.track!.target, instrument, row.authored);
        this.submitStructure(row, desired, 'track-install-', edge);
      } catch (error) {
        row.reason = { code: 'unsupported', message: message(error) };
      }
    }
    return true;
  }

  private updateRow(
    row: Row,
    assignment: InstrumentAssignment | undefined,
    h: OrchestraHistoryTransition | undefined,
    data: BlueData,
    explicitReplacement: boolean,
    directStructure: boolean,
  ) {
    const wasEnabled = row.enabled;
    const id = assignment?.arrangementId ?? row.publicId;
    const enabled = assignment?.enabled ?? false;
    const instrumentId = assignment && getHistoryNodeId(assignment.instr);
    const body = assignment ? authoredBody(assignment.instr) : row.authored.body;
    const sourceOnly = Boolean(h?.sourceOnly && h.ownerKeys.includes(row.key));
    const replaced =
      !sourceOnly &&
      (explicitReplacement ||
        (instrumentId !== undefined &&
          row.instrumentId !== undefined &&
          row.instrumentId !== instrumentId) ||
        (directStructure && body !== row.authored.body));
    const moved = row.publicId !== id;
    const structural =
      this.options.structuralSupported && (wasEnabled !== enabled || moved || replaced);
    if (!structural && wasEnabled === enabled && !moved && body === row.authored.body) return false;
    row.publicId = id;
    row.enabled = enabled;
    row.instrumentId = instrumentId;
    if (!enabled && body !== row.authored.body) row.disabledEditBaseline ??= row.authored.body;
    if (row.disabledEditBaseline === body) row.disabledEditBaseline = undefined;
    this.invalidate(row, !structural && Boolean(row.pendingStructural));
    const edge = this.change(row, body, h, moved || replaced);
    if (structural && (!h || h.direction === 'commit' || !edge))
      this.reconcileStructure(row, assignment, edge, data, { wasEnabled, replaced });
    return true;
  }

  private change(
    row: Row,
    body: string,
    h?: OrchestraHistoryTransition,
    newBinding = false,
  ): SourceEdge | undefined {
    const prior = row.authored;
    const edge = h && row.edges.get(h.entryId);
    const inFlight = row.inFlight;
    if (h && inFlight?.edge?.entryId === h.entryId && h.direction !== 'commit')
      inFlight.undo = h.direction !== 'redo';
    const endpoint = h?.direction === 'redo' ? 'after' : 'before';
    const restored = h && h.direction !== 'commit' ? edge?.[endpoint] : undefined;
    if (restored?.body === body) row.authored = restored;
    else if (!newBinding && row.accepted?.body === body) row.authored = row.accepted;
    else if (newBinding || prior.body !== body) row.authored = { id: ++this.version, body };
    if (!h) return;
    if (h.direction === 'commit') {
      if (!h.retained.includes(h.entryId)) return;
      const created = {
        entryId: h.entryId,
        beforeStateId: h.beforeStateId,
        afterStateId: h.afterStateId,
        before: edge?.before ?? prior,
        after: row.authored,
      };
      row.edges.set(h.entryId, created);
      return created;
    } else if (
      edge &&
      h.direction === 'redo' &&
      inFlight?.edge === edge &&
      !inFlight.cancelForSaveAs
    ) {
      // Restoring the draft is insufficient if the engine accepted an Undo
      // reversal or cancelled the original Apply. The queue will see the
      // actual receipt first and skip publication if Redo already sounds.
      const desired = inFlight.audio.after;
      this.submit(
        row,
        desired,
        'redo-' + h.entryId,
        edge,
        !desired || !row.accepted || desired.target !== row.accepted.target,
      );
    } else if (edge?.audio && h.direction !== 'rollback' && row.inFlight?.edge !== edge) {
      const desired = edge.audio[endpoint];
      // An initialization failure on the Redo endpoint must retire this edge.
      this.submit(
        row,
        desired,
        h.direction + '-' + h.entryId,
        h.direction === 'redo' ? edge : undefined,
        !desired || !row.accepted || desired.target !== row.accepted.target,
      );
    } else if (
      edge?.structuralIntent !== undefined &&
      h.direction === 'redo' &&
      row.inFlight?.edge !== edge
    ) {
      this.submit(row, edge.structuralIntent, 'redo-' + h.entryId, edge, true);
    }
    return edge;
  }

  private configureEndpoint(
    row: Row,
    assignment: InstrumentAssignment,
    data: BlueData,
    version = row.authored,
  ): Endpoint {
    const target = numericTarget(assignment.arrangementId);
    const site = target !== undefined ? this.sites.get(target) : undefined;
    if (target === undefined || site?.owner.kind !== 'arrangement') {
      throw new OrchestraFailure(
        'unsupported',
        'This instrument ID has no compatible running audio slot.',
      );
    }
    if (
      data
        .getArrangement()
        .getArrangement()
        .some(
          (a) =>
            a !== assignment && /^\d+$/.test(a.arrangementId) && Number(a.arrangementId) === target,
        )
    ) {
      throw new OrchestraFailure(
        'unsupported',
        'Two instrument IDs refer to the same running audio slot.',
      );
    }
    const initial = this.startupAssignments.get(row.key);
    const coldRoute = !initial || assignment.arrangementId !== initial.arrangementId;
    const channels = data.getMixer().getChannels();
    const find = (id: string) =>
      channels.find((ch) => (ch.getAssociation().trim() || ch.getName()) === id);
    const originalChannel = this.startupMixer
      .getMixer()
      .getChannels()
      .find((ch) => (ch.getAssociation().trim() || ch.getName()) === assignment.arrangementId);
    const liveMixer = data.getMixer();
    const startupMixer = this.startupMixer.getMixer();
    const label = assignment.arrangementId;
    // Stock CSD generation resolves local Arrangement output by channel name,
    // even when a strip has a separate editor association. A numerical name
    // can introduce a bus and change the order in which samples reach Master.
    const authoredBus = liveMixer.getAllSourceChannels().find((ch) => ch.getName() === label);
    const startupBus = startupMixer.getAllSourceChannels().find((ch) => ch.getName() === label);
    const feedsMaster = site.route?.[0] === Mixer.getSubChannelVar(Mixer.MASTER_CHANNEL, 0);
    const preservesBus = feedsMaster
      ? !authoredBus
      : authoredBus && startupBus && getHistoryNodeId(authoredBus) === getHistoryNodeId(startupBus);
    if (
      this.options.structuralSupported &&
      coldRoute &&
      (liveMixer.isEnabled() !== startupMixer.isEnabled() ||
        (liveMixer.isEnabled() &&
          (!preservesBus || !hasDefaultRoute(find(label)) || !hasDefaultRoute(originalChannel))))
    ) {
      throw new OrchestraFailure('dependency', 'This edit needs a different audio routing setup.');
    }
    return this.compileEndpoint(target, assignment.instr, version);
  }

  private compileEndpoint(target: number, instrument: Instrument, version: Version): Endpoint {
    if (startupDeclarations(this.options.read()) !== this.declarations)
      throw new OrchestraFailure(
        'dependency',
        'Global code, startup Score, function tables, UDOs or Always On code changed since audio started.',
      );
    const candidate = instrument.deepCopy('history');
    if (candidate instanceof GenericInstrument) candidate.setText(version.body);
    else if (candidate instanceof BlueSynthBuilder) candidate.setInstrumentText(version.body);
    const compiled = prepareLiveOrchestraCandidate(this.options.plan, target, candidate);
    return { ...version, compiled, target };
  }

  private reconcileStructure(
    row: Row,
    assignment: InstrumentAssignment | undefined,
    edge: SourceEdge | undefined,
    data: BlueData,
    { wasEnabled, replaced }: { wasEnabled: boolean; replaced: boolean },
  ) {
    if (!assignment?.enabled) {
      this.submitStructure(row, null, 'structure-withdraw-', edge);
      return;
    }
    if (!row.authored.body.trim()) return;
    if (!wasEnabled && row.disabledEditBaseline !== undefined) {
      row.reason = {
        code: 'draft',
        message: 'Apply the source edited while this instrument was disabled.',
      };
      return;
    }
    try {
      const original = row.accepted ?? row.lastAccepted;
      const version =
        !replaced && original && original.body !== row.authored.body
          ? { id: ++this.version, body: original.body }
          : row.authored;
      const desired = this.configureEndpoint(row, assignment, data, version);
      this.submitStructure(row, desired, 'structure-install-', edge);
    } catch (e) {
      row.reason = {
        code: e instanceof OrchestraFailure ? e.code : 'unsupported',
        message: message(e),
      };
    }
  }

  private submitStructure(
    row: Row,
    desired: Endpoint | null,
    correlation: string,
    edge?: SourceEdge,
  ) {
    if (edge) {
      edge.structuralIntent = desired;
      if (this.retainedBytes > this.budget) {
        edge.structuralIntent = undefined;
        row.reason = {
          code: 'history-capacity',
          message: 'Project history has insufficient space to undo this audio change.',
        };
        return;
      }
    }
    this.submit(row, desired, correlation + row.key, edge, true);
  }

  apply(request: LiveOrchestraApplyRequest): LiveOrchestraApplyResult {
    const { correlation } = request;
    const refused = (code: string, detail: string): LiveOrchestraApplyResult => ({
      status: 'refused',
      correlation,
      reason: { code, message: detail },
    });
    const row = this.rows.get(request.owner.key);
    if (
      !this.alive ||
      request.documentId !== this.options.documentId ||
      request.generation !== String(this.options.generation) ||
      !row ||
      request.owner.kind !== (row.track ? 'track' : 'arrangement') ||
      request.expectedVersion !== String(row.authored.id)
    )
      return refused('stale', 'The instrument or audio session changed.');
    const data = this.options.read();
    const a =
      !row.track &&
      data
        .getArrangement()
        .getArrangement()
        .find((assignment) => getLiveOrchestraAssignmentKey(assignment) === row.key);
    const trackInstrument = row.track && tracks(data).get(row.key)?.getInstrument();
    const instrument =
      trackInstrument || (a && a.enabled && a.arrangementId === row.publicId && a.instr);
    if (!instrument || authoredBody(instrument) !== row.authored.body)
      return refused('inactive', 'Select an enabled live instrument and try again.');
    if (row.pending) return refused('busy', 'An audio change is already pending.');
    if (row.authored.id === row.accepted?.id) return { status: 'unchanged', correlation };
    let desired: Endpoint;
    try {
      desired = a
        ? this.configureEndpoint(row, a, data)
        : this.compileEndpoint(row.track!.target, instrument, row.authored);
    } catch (error) {
      row.reason = {
        code: error instanceof OrchestraFailure ? error.code : 'invalid',
        message: message(error),
      };
      this.publish();
      return refused(row.reason.code, row.reason.message);
    }
    const edge = this.appliedEntries
      .slice()
      .reverse()
      .map((id) => row.edges.get(id))
      .find((e) => e?.after.id === row.authored.id);
    this.submit(row, desired, correlation, edge);
    this.publish();
    return { status: 'accepted', correlation };
  }

  private submit(
    row: Row,
    desired: Endpoint | null,
    correlation: string,
    edge?: SourceEdge,
    structural = !desired || !row.accepted || row.accepted.target !== desired.target,
  ) {
    const attempt = ++row.attempt;
    const current = () => this.alive && row.attempt === attempt;
    row.pending = correlation;
    row.pendingStructural = structural;
    row.reason = undefined;
    this.queue = this.queue.then(async () => {
      if (!current()) return;
      const before = row.accepted;
      try {
        if (sameEndpoint(before, desired)) {
          if (before && desired?.id === row.authored.id) {
            row.authored = before;
            if (edge?.after.id === desired.id) edge.after = before;
          }
          return;
        }
        const work = {
          edge,
          audio: { before, after: desired },
          undo: false,
          cancelForSaveAs: false,
        };
        row.inFlight = work;
        if (edge && edge.audio?.after !== desired && this.retainedBytes > this.budget) {
          throw new OrchestraFailure(
            'history-capacity',
            'Project history has insufficient space to undo this audio change.',
          );
        }
        const receipt = await this.install(row, before, desired, current, structural);
        if (!receipt || !this.alive) return;
        const prior = work.audio.before;
        this.accept(row, prior, desired, receipt, structural, edge);
        // Replaying an existing endpoint preserves its original Undo sound.
        if (
          edge &&
          edge.audio?.after !== desired &&
          row.edges.get(edge.entryId) === edge &&
          !work.cancelForSaveAs
        )
          edge.audio = work.audio;
        // A claimed block may reach main after Undo and after a new draft
        // has discarded the redo entry. Complete the reversal ahead of any
        // queued explicit Apply, including one that subsequently fails.
        if (work.undo || work.cancelForSaveAs) {
          const reversal = await this.install(row, desired, prior, () => this.alive, structural);
          if (reversal && this.alive) this.accept(row, desired, prior, reversal, structural);
        }
      } catch (e) {
        if (
          current() ||
          (this.alive && (row.inFlight?.undo || row.inFlight?.cancelForSaveAs) && !row.pending)
        )
          row.reason = {
            code: e instanceof OrchestraFailure ? e.code : 'preparation-failure',
            message: message(e),
          };
      } finally {
        // A source that was never applied has no native identity to preserve.
        // An uncertain receipt stops the whole publication stream on revision mismatch.
        if (!row.lastAccepted) row.nativeKey = undefined;
        row.inFlight = undefined;
        if (current()) {
          row.pending = undefined;
          row.pendingStructural = undefined;
        }
        if (this.alive) this.publish();
      }
    });
  }

  private install(
    row: Row,
    before: Endpoint | null,
    desired: Endpoint | null,
    current: () => boolean,
    structural: boolean,
  ) {
    if (!structural && desired && row.nativeKey === BigInt(desired.target))
      return this.publisher.install(desired.target, desired.id, desired.compiled, current);
    if (!this.options.structuralSupported)
      throw new OrchestraFailure(
        'unsupported',
        'The running audio engine does not support this Orchestra change.',
      );

    const target = desired?.target ?? before!.target;
    if (!row.nativeKey)
      row.nativeKey = this.usedTargets.has(target) ? this.nextNativeKey++ : BigInt(target);
    const key = row.nativeKey;
    const operations: OrchestraRevisionOperation[] = [];
    if (before && before.target !== desired?.target)
      operations.push({ kind: 'withdraw', target: before.target, ownerKey: key });
    if (desired)
      operations.push({
        kind: 'install',
        target: desired.target,
        ownerKey: key,
        expectedOwnerKey: before?.target === desired.target ? key : 0n,
        definition: desired.id,
        route: BigInt(desired.target),
        source: desired.compiled,
      });
    return this.publisher.installOperations(operations, current);
  }

  private accept(
    row: Row,
    before: Endpoint | null,
    desired: Endpoint | null,
    receipt: OrchestraRevisionReceipt,
    structural: boolean,
    edge?: SourceEdge,
  ) {
    row.accepted = desired;
    if (desired) {
      row.lastAccepted = desired;
      this.usedTargets.add(desired.target);
      if (desired.id === row.authored.id) row.disabledEditBaseline = undefined;
    }
    const previous = before?.target;
    const target = desired?.target ?? previous!;
    if (previous !== undefined) this.recoverable.delete(previous);
    if (before && desired?.target === before.target) {
      this.recoverable.set(target, {
        requestId: receipt.requestId,
        row,
        previous: before,
        replacement: desired,
        edge,
      });
    }
    this.options.capture?.({
      kind: 'orchestra',
      frame: receipt.frame,
      order: receipt.order,
      publicId: target,
      body: desired?.body ?? '',
      ...(row.track && { trackId: row.track.trackId }),
      ...(structural && {
        operation: !desired ? 'withdraw' : previous && previous !== target ? 'renumber' : 'install',
        ownerKey: row.nativeKey?.toString(),
        ...(previous !== undefined && previous !== target && { previousPublicId: previous }),
      }),
    });
    if (structural) this.options.onStructuralApplied?.();
  }

  private onInitializationFailure(failure: OrchestraInitializationFailure): boolean {
    this.options.onInitializationFailure?.();
    const active = this.recoverable.get(failure.target);
    if (
      !active ||
      active.requestId !== failure.requestId ||
      active.row.accepted !== active.replacement
    )
      return false;

    const { row, previous, replacement, edge } = active;
    this.recoverable.delete(failure.target);
    row.accepted = row.lastAccepted = previous;
    if (edge?.audio?.after === replacement) edge.audio = undefined;
    if (row.inFlight?.audio.before === replacement) row.inFlight.audio.before = previous;
    if (!row.pending && row.authored.id === replacement.id) {
      row.reason = {
        code: 'preparation-failure',
        message:
          'A new note could not initialize. Project audio restored the previous instrument definition.',
      };
    }
    this.publish();
    return true;
  }

  pollInitializationFailures(): Promise<void> {
    if (!this.alive || !this.options.structuralSupported) return Promise.resolve();
    if (this.initializationPoll) return this.initializationPoll;
    const poll = this.queue
      .then(async () => {
        try {
          await this.publisher.observeStatus(() => this.alive);
        } catch (error) {
          if (!this.alive || !(error instanceof OrchestraFailure) || error.code !== 'gap') return;
          const detail = message(error);
          let changed = false;
          for (const row of this.rows.values()) {
            if (!row.accepted || row.pending || row.reason?.message === detail) continue;
            row.reason = { code: 'gap', message: detail };
            changed = true;
          }
          if (changed) this.publish();
        }
      })
      .finally(() => {
        this.initializationPoll = undefined;
      });
    this.queue = this.initializationPoll = poll;
    return poll;
  }
  private invalidate(row: Row, keepStructural = false) {
    if (!keepStructural) {
      row.attempt++;
      row.pending = undefined;
      row.pendingStructural = undefined;
    }
    row.reason = undefined;
  }
  cancel() {
    for (const row of this.rows.values()) if (row.pending) this.invalidate(row);
    this.publish();
  }
  cancelForSaveAs() {
    for (const row of this.rows.values()) {
      if (row.inFlight) row.inFlight.cancelForSaveAs = true;
    }
    this.cancel();
  }
  dispose() {
    if (!this.alive) return;
    this.alive = false;
    this.recoverable.clear();
    this.rows.forEach((r) => r.edges.clear());
    this.cancel();
  }
  async settled() {
    let work;
    do {
      work = this.queue;
      await work;
    } while (work !== this.queue);
  }

  get retainedBytes() {
    return this.historyBytes();
  }

  getHistoryBytes(retainedEntryIds: readonly string[]): number {
    return this.historyBytes(new Set(retainedEntryIds));
  }

  private historyBytes(retained?: ReadonlySet<string>): number {
    let bytes = 0;
    const counted = new Set<Version>();
    for (const row of this.rows.values())
      for (const e of row.edges.values()) {
        if (retained && !retained.has(e.entryId)) continue;
        const pending = row.inFlight?.edge === e ? row.inFlight.audio : undefined;
        if (!e.audio && !pending && !e.structuralIntent) continue;
        bytes += 128;
        for (const v of [
          e.audio?.before,
          e.audio?.after,
          pending?.before,
          pending?.after,
          e.structuralIntent,
        ]) {
          if (!v || counted.has(v)) continue;
          counted.add(v);
          bytes += 2 * (v.body.length + v.compiled.length);
        }
      }
    return bytes;
  }
}
