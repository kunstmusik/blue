import {
  BlueSynthBuilder,
  GenericInstrument,
  prepareLiveOrchestraCandidate,
  type BlueData,
  type LiveOrchestraPlan,
} from '@blue/data';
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
  transferProjectEditorIdentities,
} from '../shared/project-editor/identity';
import type {
  CommittedRuntimeRevision,
  OrchestraHistoryTransition,
} from './project-runtime-reconciliation';
import {
  OrchestraFailure,
  OrchestraPublication,
  type OrchestraTransport,
} from './live-orchestra-publication';

interface Version {
  id: bigint;
  body: string;
}
interface Endpoint extends Version {
  compiled: string;
}
interface SourceEdge {
  entryId: string;
  beforeStateId: string;
  afterStateId: string;
  before: Version;
  after: Version;
  audio?: { before: Endpoint; after: Endpoint };
}
interface Row {
  key: string;
  target: number;
  sourceKind: LiveOrchestraPlan['definitions'][number]['sourceKind'];
  startup: Endpoint;
  authored: Version;
  accepted: Endpoint;
  edges: Map<string, SourceEdge>;
  pending?: string;
  attempt: number;
  reason?: LiveOrchestraReason;
  inactive?: boolean;
}
function authoredBody(row: Row, instrument: unknown): string | undefined {
  if (row.sourceKind === 'blueSynthBuilder')
    return instrument instanceof BlueSynthBuilder ? instrument.getInstrumentText() : undefined;
  return instrument instanceof GenericInstrument ? instrument.getText() : undefined;
}

export interface AppliedOrchestraAction {
  kind: 'orchestra';
  frame: bigint;
  order: number;
  publicId: number;
  body: string;
}
interface Options {
  capture?(action: AppliedOrchestraAction): void;
  documentId: string;
  generation: bigint;
  plan: LiveOrchestraPlan;
  read: () => BlueData;
  transport: OrchestraTransport;
  notify: (snapshot: LiveOrchestraStatusSnapshot) => void;
}
function display({ id }: Version) {
  return { version: String(id), label: 'v' + id };
}
const reopen = new Set(['unsupported', 'capacity', 'gap', 'fault', 'session-ended', 'dependency']);
const message = (e: unknown) => (e instanceof Error ? e.message : String(e));

/** Owned by one shared graph. Only immutable submitted bodies cross the async boundary.
 * The native map supplies accepted bodies to future attacks. Score preparation always
 * uses the fixed startup template, including after a successful replacement. */
export class LiveOrchestraReconciliation {
  private readonly rows = new Map<string, Row>();
  private readonly publisher: OrchestraPublication;
  private version = 0n;
  private sequence = 1n;
  private queue = Promise.resolve();
  private alive = true;
  private appliedEntries: readonly string[] = [];
  private budget = 0;
  constructor(private readonly options: Options) {
    this.publisher = new OrchestraPublication(options.transport);
    for (const d of options.plan.definitions) {
      if (d.owner.kind !== 'arrangement') continue;
      const startup = { id: ++this.version, body: d.body, compiled: d.compiledBody };
      this.rows.set(d.owner.key, {
        key: d.owner.key,
        target: d.publicId,
        sourceKind: d.sourceKind,
        startup,
        authored: startup,
        accepted: startup,
        edges: new Map(),
        attempt: 0,
      });
    }
  }
  snapshot(): LiveOrchestraStatusSnapshot {
    return {
      documentId: this.options.documentId,
      generation: String(this.options.generation),
      sequence: String(this.sequence),
      owners: Array.from(this.rows.values(), (row): LiveOrchestraOwnerStatus => ({
        owner: { kind: 'arrangement', key: row.key },
        publicId: String(row.target),
        authored: display(row.authored),
        accepted: this.alive ? display(row.accepted) : null,
        pendingCorrelation: row.pending ?? null,
        activity: Boolean(row.pending),
        state: !this.alive
          ? 'audio-off'
          : row.inactive
            ? 'inactive'
            : row.pending
              ? 'preparing'
              : row.reason
                ? reopen.has(row.reason.code)
                  ? 'reopen-audio'
                  : 'failed'
                : row.authored.body === row.accepted.body
                  ? 'current'
                  : 'edited',
        ...(row.reason ? { reason: row.reason, outputReference: PROJECT_MESSAGES_TAB } : {}),
      })),
    };
  }
  private publish() {
    this.sequence++;
    this.options.notify(this.snapshot());
  }

  projectForPlayback(data: BlueData): BlueData {
    if (!Array.from(this.rows.values()).some((r) => r.authored.body !== r.startup.body))
      return data;
    const copy = data.deepCopy('history');
    transferProjectEditorIdentities(data, copy);
    for (const a of copy.getArrangement().getArrangement()) {
      const row = this.rows.get(getLiveOrchestraAssignmentKey(a));
      if (!row || String(row.target) !== a.arrangementId) continue;
      if (row.sourceKind === 'blueSynthBuilder' && a.instr instanceof BlueSynthBuilder)
        a.instr.setInstrumentText(row.startup.body);
      else if (row.sourceKind === 'generic' && a.instr instanceof GenericInstrument)
        a.instr.setText(row.startup.body);
    }
    return copy;
  }

  private assignment(row: Row) {
    return this.options
      .read()
      .getArrangement()
      .getArrangement()
      .find(
        (a) =>
          a.enabled &&
          a.arrangementId === String(row.target) &&
          getLiveOrchestraAssignmentKey(a) === row.key,
      );
  }

  reconcile(commit: CommittedRuntimeRevision): boolean {
    if (!this.alive || commit.documentId !== this.options.documentId) return false;
    const h = commit.orchestraHistory;
    if (h) {
      this.appliedEntries = h.applied;
      this.budget = h.byteBudget;
    }
    let changed = false;
    for (const row of this.rows.values()) {
      const a = this.assignment(row);
      const text = authoredBody(row, a?.instr);
      const inactive = text === undefined;
      if (inactive !== Boolean(row.inactive)) {
        row.inactive = inactive;
        this.invalidate(row);
        changed = true;
      }
      if (text !== undefined && text !== row.authored.body) {
        changed = true;
        this.invalidate(row);
        this.change(row, text, h);
      }
      if (h) for (const id of row.edges.keys()) if (!h.retained.includes(id)) row.edges.delete(id);
    }
    this.prune();
    if (changed) this.publish();
    if (h?.sourceOnly)
      return h.ownerKeys.every((key) => {
        const row = this.rows.get(key);
        return row && !row.inactive;
      });
    return (
      commit.patches.length > 0 &&
      commit.patches.every((p) => {
        const op = p.orchestra;
        return (
          Object.keys(p).length === 1 &&
          op?.type === 'updateInstrument' &&
          Object.keys(op.patch).length === 1 &&
          (op.patch.text !== undefined || op.patch.instrumentText !== undefined) &&
          Array.from(this.rows.values()).some(
            (r) => !r.inactive && String(r.target) === op.assignmentId,
          )
        );
      })
    );
  }

  private change(row: Row, body: string, h?: OrchestraHistoryTransition) {
    const prior = row.authored;
    const edge = h && row.edges.get(h.entryId);
    const endpoint = h?.direction === 'redo' ? 'after' : 'before';
    const restored = h && h.direction !== 'commit' ? edge?.[endpoint] : undefined;
    row.authored =
      restored?.body === body
        ? restored
        : row.accepted.body === body
          ? row.accepted
          : { id: ++this.version, body };
    if (!h) return;
    if (h.direction === 'commit') {
      row.edges.set(h.entryId, {
        entryId: h.entryId,
        beforeStateId: h.beforeStateId,
        afterStateId: h.afterStateId,
        before: edge?.before ?? prior,
        after: row.authored,
      });
    } else if (edge?.audio && h.direction !== 'rollback') {
      this.submit(row, edge.audio[endpoint], h.direction + '-' + h.entryId);
    }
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
      request.owner.kind !== 'arrangement' ||
      !row ||
      request.expectedVersion !== String(row.authored.id)
    )
      return refused('stale', 'The instrument or audio session changed.');
    const a = this.assignment(row);
    if (!a || authoredBody(row, a.instr) !== row.authored.body)
      return refused('inactive', 'Select an enabled live instrument and try again.');
    if (row.pending) return refused('busy', 'An audio change is already pending.');
    if (row.authored.body === row.accepted.body) return { status: 'unchanged', correlation };
    let compiled: string;
    try {
      compiled = prepareLiveOrchestraCandidate(this.options.plan, row.target, a.instr);
    } catch (error) {
      row.reason = { code: 'invalid', message: message(error) };
      this.publish();
      return refused('invalid', row.reason.message);
    }
    const edge = this.appliedEntries
      .slice()
      .reverse()
      .map((id) => row.edges.get(id))
      .find((e) => e?.after.id === row.authored.id);
    this.submit(row, { ...row.authored, compiled }, correlation, edge);
    this.publish();
    return { status: 'accepted', correlation };
  }

  private submit(row: Row, desired: Endpoint, correlation: string, edge?: SourceEdge) {
    const attempt = ++row.attempt;
    const current = () => this.alive && row.attempt === attempt;
    row.pending = correlation;
    row.reason = undefined;
    this.queue = this.queue.then(async () => {
      if (!current()) return;
      const before = row.accepted;
      try {
        if (before.body === desired.body) return;
        const receipt = await this.publisher.install(
          row.target,
          desired.id,
          desired.compiled,
          current,
        );
        if (!receipt || !this.alive) return;
        row.accepted = desired;
        this.options.capture?.({
          kind: 'orchestra',
          frame: receipt.frame,
          order: receipt.order,
          publicId: row.target,
          body: desired.body,
        });
        if (edge && row.edges.get(edge.entryId) === edge) {
          edge.audio = { before, after: desired };
          // Undo can cross an already claimed block before the receipt reaches main.
          if (!this.appliedEntries.includes(edge.entryId) && !row.pending)
            this.submit(row, before, 'undo-' + edge.entryId);
        }
        this.prune();
      } catch (e) {
        if (current())
          row.reason = {
            code: e instanceof OrchestraFailure ? e.code : 'preparation-failure',
            message: message(e),
          };
      } finally {
        if (current()) row.pending = undefined;
        if (this.alive) this.publish();
      }
    });
  }
  private invalidate(row: Row) {
    row.attempt++;
    row.pending = undefined;
    row.reason = undefined;
  }
  cancel() {
    for (const row of this.rows.values()) if (row.pending) this.invalidate(row);
    this.publish();
  }
  dispose() {
    if (!this.alive) return;
    this.alive = false;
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
    let bytes = 0;
    const counted = new Set<Version>();
    for (const row of this.rows.values())
      for (const e of row.edges.values()) {
        bytes += 128;
        for (const v of [e.before, e.after, e.audio?.before, e.audio?.after]) {
          if (!v || counted.has(v)) continue;
          counted.add(v);
          bytes += 2 * (v.body.length + ('compiled' in v ? String(v.compiled).length : 0));
        }
      }
    return bytes;
  }
  private prune() {
    for (const row of this.rows.values()) {
      if (this.retainedBytes <= this.budget) break;
      for (const id of row.edges.keys()) {
        row.edges.delete(id);
        if (this.retainedBytes <= this.budget) return;
      }
    }
  }
}
