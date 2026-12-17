import { createHash } from 'node:crypto';
import {
  BSBFileSelector,
  prepareSharedMachineInstrument,
  type SharedMachineTableBank,
  type BlueSynthBuilder,
  type BlueData,
  type Machine,
  type SharedMachinePlan,
  type SharedMachineStartup,
} from '@blue/data';
import type { SharedMachineControlValue, SharedMachineResources } from '@blue/engine-client';
import { visitProjectMachines } from '../shared/project-editor';
import { getRuntimeScoreSourceIdentity } from '../shared/project-editor/identity';
import type { ProjectAudioMachineApplication } from '../shared/project-performance';

function sourceOf(model: BlueSynthBuilder) {
  // Only fingerprint static widget substitutions. Realtime control values
  // travel over the control path and must not put Apply into a pending state.
  const parameters = model.getParameters();
  for (const parameter of parameters) parameter.setCompilationVarName('');
  const globals = model.generateGlobalOrc();
  parameters.forEach((p, slot) => p.setCompilationVarName('gk_blueMachineControl' + slot));
  const body = model.generateInstrument(parameters);
  for (const parameter of parameters) parameter.setCompilationVarName('');
  return JSON.stringify([
    body,
    globals,
    model.getInstrumentText(),
    model.getAlwaysOnInstrumentText(),
    model.getGlobalOrc(),
    model.getGlobalSco(),
    model.getOpcodeListText(),
    parameters.map((parameter) => [
      parameter.getUniqueId(),
      parameter.getMinimum(),
      parameter.getMaximum(),
      parameter.getResolutionText(),
    ]),
  ]);
}
interface Version {
  source: string;
  model: BlueSynthBuilder;
  revision: number;
}
type Application = ProjectAudioMachineApplication;
interface Owner {
  current: Version;
  accepted?: Version;
  restoring?: Version;
  applying?: Version;
  state: Application['state'];
  reason?: string;
}

/** One session's accepted instrument sources. Authored controls are recaptured on
 * each edit. Only a successful publication may replace an accepted source. */
export class SharedMachineReconciliation {
  private owners = new Map<string, Owner>();
  private selections = new Map<string, string>();
  private readonly audibleValues = new Map<bigint, Map<bigint, SharedMachineControlValue>>();
  // ProjectHistory revisits an exact state ID on undo and redo. Equal source
  // text entered by hand is a new state and must never count as Apply.
  private readonly history = new Map<string, Map<string, Version>>();
  private stateId?: string | null;
  private revision = -1;
  constructor(data: BlueData, revision: number, stateId?: string | null) {
    this.sync(data, revision, stateId);
    this.confirmControls(this.changedControls());
  }
  sync(data: BlueData, revision: number, stateId?: string | null) {
    if (revision === this.revision) return;
    const initial = this.revision === -1;
    this.revision = revision;
    this.stateId = stateId;
    const history = stateId ? this.history.get(stateId) : undefined;
    const visited = new Set<string>();
    this.selections.clear();
    visitProjectMachines(data, (machine, id) => {
      const owner = getRuntimeScoreSourceIdentity(machine);
      if (id) this.selections.set(id, owner);
      if (visited.has(owner)) return;
      visited.add(owner);
      const instrument = machine.getBlueSynthBuilder();
      // Synchronize lazily created widget parameters before taking a history copy.
      instrument.getParameters();
      const model = instrument.deepCopy('history');
      const current = { model, source: sourceOf(model), revision };
      const row = this.owners.get(owner);
      const known = history?.get(owner);
      if (!row) {
        this.owners.set(owner, {
          current,
          accepted: initial ? current : undefined,
          restoring: known,
          state: initial ? 'applied' : known ? 'preparing' : 'pending',
        });
        return;
      }
      const sourceChanged = row.current.source !== current.source;
      if (known || sourceChanged) row.restoring = known;
      row.current = current;
      if (sourceChanged || known || row.state === 'preparing') this.updateState(row);
    });
    for (const key of this.owners.keys()) {
      if (!visited.has(key)) {
        this.owners.delete(key);
        this.audibleValues.delete(token(key));
      }
    }
    if (!history) this.remember();
  }
  /** Compare against the last confirmed audio publication, including the entire local envelope. */
  changedControls(machineAutomation = true): SharedMachineControlValue[] {
    const rows: SharedMachineControlValue[] = [];
    for (const [id, row] of this.owners) {
      if (!row.accepted) continue;
      const owner = token(id);
      const audible = this.audibleValues.get(owner);
      const accepted = new Map(
        row.accepted.model.getParameters().map((parameter) => [parameter.getUniqueId(), parameter]),
      );
      for (const parameter of row.current.model.getParameters()) {
        const automated = parameter.isAutomationEnabled();
        if (automated && !machineAutomation) continue;
        const id = parameter.getUniqueId();
        const schema = accepted.get(id);
        if (
          !schema ||
          parameter.getMinimum() !== schema.getMinimum() ||
          parameter.getMaximum() !== schema.getMaximum() ||
          parameter.getResolutionText() !== schema.getResolutionText()
        )
          continue;
        const value = parameter.getValue(0);
        const control = token(id);
        const previous = audible?.get(control);
        const lastCurve = previous?.automation;
        if (!Number.isFinite(value)) continue;
        if (!automated) {
          // An explicit empty envelope releases an already sounding voice
          // from automation. Ordinary scalar writes retain v1 precedence.
          if (machineAutomation && lastCurve?.points.length)
            rows.push({
              owner,
              control,
              value,
              automation: { curve: parameter.getCurve(), points: [] },
            });
          else if (previous?.value !== value) rows.push({ owner, control, value });
          continue;
        }
        const points = parameter.getPoints();
        const curve = parameter.getCurve();
        if (
          previous?.value === value &&
          lastCurve?.curve === curve &&
          lastCurve.points.length === points.length &&
          points.every(
            ({ time, value }, i) =>
              lastCurve.points[i]!.phase === time && lastCurve.points[i]!.value === value,
          )
        )
          continue;
        rows.push({
          owner,
          control,
          value,
          automation: { curve, points: points.map(({ time, value }) => ({ phase: time, value })) },
        });
      }
    }
    return rows;
  }

  confirmControls(values: readonly SharedMachineControlValue[]) {
    for (const row of values) {
      const { owner, control } = row;
      const controls =
        this.audibleValues.get(owner) ?? new Map<bigint, SharedMachineControlValue>();
      controls.set(control, row);
      this.audibleValues.set(owner, controls);
    }
  }

  private updateState(row: Owner, reason?: string) {
    row.reason = reason;
    if (
      row.applying === row.current ||
      (row.restoring && row.restoring.source !== row.accepted?.source)
    )
      row.state = 'preparing';
    else if (reason)
      row.state = /startup|restart|reopen/i.test(reason) ? 'restart-required' : 'failed';
    else row.state = row.current.source === row.accepted?.source ? 'applied' : 'pending';
  }

  private remember() {
    if (!this.stateId) return;
    const accepted = new Map<string, Version>();
    for (const [key, row] of this.owners) {
      const version = row.restoring ?? row.accepted;
      if (version) accepted.set(key, version);
    }
    this.history.set(this.stateId, accepted);
    while (this.history.size > 201) this.history.delete(this.history.keys().next().value!);
  }

  /** Change only installed sample selectors. Never take a pending instrument
   * draft along with a file choice. History restores its exact published model. */
  sampleEdit(bank: SharedMachineTableBank) {
    const row = this.owners.get(bank.ownerId);
    if (!bank.sampleWidgets || !row?.accepted) return;
    const target = row.restoring ?? row.current;
    if (target.source === row.accepted.source) return;
    const source = row.accepted.model.getGraphicInterface();
    const next = target.model.getGraphicInterface();
    let copy: BlueSynthBuilder | undefined;
    for (const id of new Set(Object.values(bank.sampleWidgets))) {
      const before = source.findWidgetById(id);
      const after = next.findWidgetById(id);
      if (
        !(before instanceof BSBFileSelector) ||
        !(after instanceof BSBFileSelector) ||
        after.stringChannelEnabled ||
        before.objectName !== after.objectName ||
        before.fileName === after.fileName
      )
        continue;
      copy ??= row.accepted.model.deepCopy('history');
      const widget = copy.getGraphicInterface().findWidgetById(id);
      if (widget instanceof BSBFileSelector) widget.setPresetValue(after.fileName);
    }
    if (!copy) return;
    const version = row.restoring ?? {
      model: copy,
      source: sourceOf(copy),
      revision: target.revision,
    };
    return {
      model: version.model,
      stage: () => {
        row.restoring = version;
        this.updateState(row);
      },
      fail: (reason: string) => {
        row.restoring = undefined;
        this.updateState(row, reason);
      },
    };
  }

  /** Capture the sources represented by this Score publication. Its receipt can
   * land after another document revision, which does not undo native adoption. */
  publication() {
    const { revision, stateId } = this;
    const changes = new Map<string, { row: Owner; version: Version }>();
    for (const [key, row] of this.owners) {
      const version = row.restoring ?? (!row.accepted ? row.current : undefined);
      if (version) changes.set(key, { row, version });
    }
    return (reason?: string, owners?: () => ReadonlySet<string>) => {
      if (!changes.size || (reason && this.revision !== revision)) return;
      const publishedOwners = owners?.();
      for (const [key, { row, version }] of changes) {
        if (publishedOwners && !publishedOwners.has(key)) {
          // A filtered placement has no definition in this revision. Keep the
          // restore for a future occurrence and allow an explicit Apply.
          if (this.owners.get(key) === row && row.restoring === version && !row.applying)
            row.state = 'pending';
          continue;
        }
        if (!reason && stateId) this.history.get(stateId)?.set(key, version);
        if (this.owners.get(key) !== row) continue;
        if (!reason) row.accepted = version;
        if (row.restoring === version) row.restoring = undefined;
        this.updateState(row, reason);
      }
      if (!reason && this.revision === revision) this.remember();
      return publishedOwners;
    };
  }
  instruments(restoring = false) {
    const result = new Map<string, BlueSynthBuilder>();
    for (const [key, row] of this.owners) {
      const accepted = restoring && row.restoring ? row.restoring : row.accepted;
      if (accepted && row.current.source !== accepted.source) result.set(key, accepted.model);
    }
    return result;
  }
  begin(machine: Machine) {
    const owner = getRuntimeScoreSourceIdentity(machine);
    const row = this.owners.get(owner);
    if (!row || row.state === 'preparing') return;
    const version = row.current;
    const appliedState = this.stateId;
    row.applying = version;
    this.updateState(row);
    const clear = () => {
      if (row.applying === version) row.applying = undefined;
    };
    return {
      owner,
      revision: version.revision,
      current: () => this.owners.get(owner) === row && row.current === version,
      cancel: () => {
        clear();
        if (row.current === version) this.updateState(row);
      },
      finish: (reason?: string) => {
        clear();
        if (!reason) {
          row.accepted = version;
          if (row.current === version) row.restoring = undefined;
          if (appliedState) this.history.get(appliedState)?.set(owner, version);
          // Undo can have returned to a previous state before the engine receipt.
          // Reconcile its original sound instead of overwriting its history entry.
          const restored =
            this.stateId && this.stateId !== appliedState
              ? this.history.get(this.stateId)?.get(owner)
              : undefined;
          if (
            restored &&
            restored.source === row.current.source &&
            restored.source !== version.source
          )
            row.restoring = restored;
          else this.remember();
        }
        this.updateState(row, row.current === version ? reason : undefined);
      },
    };
  }
  status() {
    const result: Record<string, Application> = Object.create(null);
    for (const [id, key] of this.selections) {
      const row = this.owners.get(key)!;
      result[id] = {
        state: row.state,
        authoredRevision: row.current.revision,
        acceptedRevision: row.accepted?.revision,
        reason: row.reason,
      };
    }
    return result;
  }
}

/** Build a definition for each audible route without evaluating a generator. Adopt
 * only its code. The schedule retains its own events, control curves and clocks. */
export function prepareMachineApplication(
  owner: string,
  model: BlueSynthBuilder,
  startup: SharedMachineStartup,
  plans: readonly (SharedMachinePlan | undefined)[],
  trackTargets: ReadonlyMap<string, number> | undefined,
  fallback: string | null,
  linked: boolean,
  machineName = model.getName(),
) {
  const routes = new Set<string | null>();
  for (const plan of plans)
    for (const row of plan?.occurrences ?? []) if (row.ownerId === owner) routes.add(row.trackId);
  if (!routes.size || fallback) routes.add(fallback);
  if (linked) routes.add(null);
  const prepared = new Map(
    [...routes].map((route) => [
      route,
      prepareSharedMachineInstrument(model, route, startup, owner, machineName),
    ]),
  );
  const occurrences = [...prepared].map(([trackId, { definition, controls }], i) => ({
    id: String(i),
    ownerId: owner,
    trackId,
    definitionKey: definition.key,
    originBeat: 0,
    spanBeats: 1,
    originSeconds: 0,
    spanSeconds: 1,
    controls,
  }));
  const resources = bindPrivateMachines(
    [
      {
        instance: 0n,
        plan: { definitions: [...prepared.values()].map((r) => r.definition), occurrences },
        events: occurrences.map((_, i) => ({ key: BigInt(i + 1) })),
        targets: occurrences.map((row) => ({ kind: 'self', occurrenceId: row.id })),
      },
    ],
    trackTargets,
  )!;
  const replacements = new Map<SharedMachinePlan, SharedMachinePlan>();
  for (const plan of plans) {
    if (!plan?.occurrences.some((o) => o.ownerId === owner)) continue;
    const definitions = new Map(plan.definitions.map((d) => [d.key, d]));
    const next = plan.occurrences.map((row) => {
      if (row.ownerId !== owner) return row;
      const replacement = prepared.get(row.trackId)!.definition;
      if (
        JSON.stringify(definitions.get(row.definitionKey)?.parameterSchema) !==
        JSON.stringify(replacement.parameterSchema)
      )
        throw new Error('Machine control layout changed. Reopen Project Audio.');
      definitions.set(replacement.key, replacement);
      return { ...row, definitionKey: replacement.key };
    });
    const used = new Set(next.map((o) => o.definitionKey));
    replacements.set(plan, {
      definitions: [...definitions.values()].filter((d) => used.has(d.key)),
      occurrences: next,
    });
  }
  return { resources, replacements };
}

export interface MachineEventSource {
  plan?: SharedMachinePlan;
  instance: bigint;
  events: readonly { key: bigint }[];
  targets: readonly ({ kind: 'self'; occurrenceId: string } | { kind: 'ordinary' } | undefined)[];
}
function token(text: string) {
  if (!text.trim()) throw new Error('Missing private Machine owner or control identity.');
  return createHash('sha256').update(text).digest().readBigUInt64LE() || 1n;
}
/** Rebind portable occurrence references to the final wire event keys, after
 * filtering, duplication and Clip instance allocation have all completed. */
export function bindPrivateMachines(
  sources: readonly MachineEventSource[],
  routes?: ReadonlyMap<string, number>,
): SharedMachineResources | undefined {
  const definitions: SharedMachineResources['definitions'][number][] = [];
  const occurrences: SharedMachineResources['occurrences'][number][] = [];
  const bindings: SharedMachineResources['bindings'][number][] = [];
  const keys = new Map<string, number>();
  for (const { instance, events, targets, plan } of sources) {
    const occurrencesById = new Map<string, number>();
    const sourceDefinitions = new Map(plan?.definitions.map((d) => [d.key, d]));
    const sourceOccurrences = new Map(plan?.occurrences.map((o) => [o.id, o]));
    if (
      plan &&
      (sourceDefinitions.size !== plan.definitions.length ||
        sourceOccurrences.size !== plan.occurrences.length)
    )
      throw new Error('Ambiguous private Machine resources.');
    targets.forEach((target, index) => {
      if (target?.kind !== 'self') return;
      const event = events[index];
      const o = sourceOccurrences.get(target.occurrenceId);
      const d = o && sourceDefinitions.get(o.definitionKey);
      if (!event || !o || !d || o.trackId !== d.trackId)
        throw new Error('Missing private Machine event or route.');
      let occurrence = occurrencesById.get(o.id);
      if (occurrence === undefined) {
        let definition = keys.get(d.key);
        if (definition === undefined) {
          const routeTarget = d.trackId === null ? 0 : routes?.get(d.trackId);
          if (routeTarget === undefined)
            throw new Error(
              'Private Machine requires an installed Track route. Reopen project audio.',
            );
          definition = definitions.length;
          keys.set(d.key, definition);
          definitions.push({ routeTarget, body: d.body, controlCount: d.parameterSchema.length });
        }
        occurrence = occurrences.length;
        occurrencesById.set(o.id, occurrence);
        occurrences.push({
          definition,
          owner: token(o.ownerId),
          originSeconds: o.originSeconds,
          durationSeconds: o.spanSeconds,
          controls: o.controls.map((c, i) => {
            if (d.parameterSchema[i]?.id !== c.parameterId)
              throw new Error('Mismatched private Machine control.');
            return { id: token(c.parameterId), value: c.value, curve: c.curve, points: c.points };
          }),
        });
      }
      bindings.push({ clipInstance: instance, eventKey: event.key, occurrence });
    });
  }
  return bindings.length ? { definitions, occurrences, bindings } : undefined;
}
