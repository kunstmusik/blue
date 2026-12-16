import { it, expect } from 'vite-plus/test';
import { BSBKnob, Machine, TrackLayerGroup, Instance } from '@blue/data';
import { createProjectPerformanceFixture } from '../test-support/project-performance';
import { createScoreDocumentSnapshot } from '../shared/project-editor';
import { getRuntimeScoreSourceIdentity } from '../shared/project-editor/identity';
import {
  SharedMachineReconciliation,
  bindPrivateMachines,
  prepareMachineApplication,
} from './shared-machine-reconciliation';

function fixture() {
  const { data } = createProjectPerformanceFixture();
  const track = data.getScore().find((g) => g instanceof TrackLayerGroup) as TrackLayerGroup;
  const machine = new Machine();
  machine.setOutputMode('AUDIO');
  machine.getBlueSynthBuilder().setInstrumentText('original');
  const id = data.getSoundObjectLibrary().addObject(machine);
  const linked = () => {
    const i = new Instance();
    i.setSoundObject(machine);
    i.setLibraryId(id);
    return i;
  };
  track[0]!.splice(0, 1, linked(), linked());
  const selections = createScoreDocumentSnapshot(data).layerGroups.flatMap((g) =>
    g.layers.flatMap((l) => l.items.map((i) => i.editorTarget!.selectionId)),
  );
  const runtime = new SharedMachineReconciliation(data, 1);
  const owner = getRuntimeScoreSourceIdentity(machine);
  return {
    data,
    machine,
    runtime,
    selections,
    accepted: () => runtime.instruments().get(owner)?.getInstrumentText(),
  };
}
it('keeps every linked placement on accepted code through typing, failure, retry and undo', () => {
  const { data, machine, runtime, selections, accepted } = fixture();
  const before = data.saveToString();
  const write = (s: string, r: number) => {
    machine.getBlueSynthBuilder().setInstrumentText(s);
    runtime.sync(data, r);
  };
  write('new', 2);
  expect(accepted()).toBe('original');
  expect(selections).toHaveLength(2);
  for (const id of selections) expect(runtime.status()[id]?.state).toBe('pending');
  const failed = runtime.begin(machine)!;
  expect(runtime.begin(machine)).toBeUndefined();
  failed.finish('rejected');
  expect(accepted()).toBe('original');
  const retried = runtime.begin(machine)!;
  expect(accepted()).toBe('original');
  retried.finish();
  write('next', 3);
  expect(accepted()).toBe('new');
  write('original', 4);
  expect(accepted()).toBe('new');
  expect(data.saveToString()).toBe(before);
});
it('distinguishes a startup widget edit from a realtime body control', () => {
  const { data, machine, selections } = fixture();
  const model = machine.getBlueSynthBuilder();
  const knob = (name: string) => {
    const widget = new BSBKnob();
    widget.id = name;
    widget.objectName = name;
    widget.value = 0.25;
    model.getGraphicInterface().getRootGroup().addChild(widget);
    return widget;
  };
  const skip = knob('skiptime');
  const gain = knob('gain');
  model.setGlobalOrc('giFile ftgen 0,0,0,1,"sample.wav",<skiptime>,0,0');
  model.setInstrumentText('aTone oscili <gain>,330,giFile\nouts aTone,aTone');
  const runtime = new SharedMachineReconciliation(data, 1);
  gain.value = 0.5;
  runtime.sync(data, 2);
  expect(runtime.status()[selections[0]!]?.state).toBe('applied');
  skip.value = 0.5;
  runtime.sync(data, 3);
  expect(runtime.status()[selections[0]!]?.state).toBe('pending');
  expect([...runtime.instruments().values()][0]?.generateGlobalOrc()).toContain('0.25');
});

it('publishes later points once per linked owner and waits for confirmation before retiring an edit', () => {
  const { data, machine } = fixture();
  const instrument = machine.getBlueSynthBuilder();
  const knob = new BSBKnob();
  knob.id = 'gain';
  knob.objectName = 'gain';
  knob.value = 0.25;
  instrument.getGraphicInterface().getRootGroup().addChild(knob);
  const parameter = instrument.getParameters()[0]!;
  parameter.setAutomationEnabled(true);
  const curve = (end: number) => [
    { time: 0, value: 0.25 },
    { time: 1, value: end },
  ];
  parameter.setPoints(curve(0.5));
  const runtime = new SharedMachineReconciliation(data, 1);
  expect(runtime.changedControls()).toEqual([]);
  parameter.setPoints(curve(0.75));
  runtime.sync(data, 2);
  expect(runtime.changedControls(false)).toEqual([]);
  const pending = runtime.changedControls();
  expect(pending).toMatchObject([
    {
      value: 0.25,
      automation: {
        points: [
          { phase: 0, value: 0.25 },
          { phase: 1, value: 0.75 },
        ],
      },
    },
  ]);
  expect(runtime.changedControls()).toEqual(pending);
  runtime.confirmControls(pending);
  expect(runtime.changedControls()).toEqual([]);
  parameter.setAutomationEnabled(false);
  runtime.sync(data, 3);
  const disabled = runtime.changedControls();
  expect(disabled).toMatchObject([{ automation: { points: [] } }]);
  runtime.confirmControls(disabled);
  expect(runtime.changedControls()).toEqual([]);
});

it('does not acknowledge a newer edit when a delayed decision arrives', () => {
  const { data, machine, runtime, selections, accepted } = fixture();
  machine.getBlueSynthBuilder().setInstrumentText('second');
  runtime.sync(data, 2);
  const queued = runtime.begin(machine)!;
  machine.getBlueSynthBuilder().setInstrumentText('third');
  runtime.sync(data, 3);
  expect(queued.current()).toBe(false);
  queued.finish();
  expect(accepted()).toBe('second');
  expect(runtime.status()[selections[0]!]?.state).toBe('pending');
});
it('never falls through to a numeric surrogate when private bindings are missing', () => {
  expect(() =>
    bindPrivateMachines([
      { instance: 1n, events: [{ key: 9n }], targets: [{ kind: 'self', occurrenceId: 'missing' }] },
    ]),
  ).toThrow(/Missing/);
});
it('restores the audible history edge only after the matching score revision is accepted', () => {
  const { data, machine, selections } = fixture();
  const runtime = new SharedMachineReconciliation(data, 1, 'first');
  const write = (source: string, rev: number, state: string) => {
    machine.getBlueSynthBuilder().setInstrumentText(source);
    runtime.sync(data, rev, state);
  };
  write('pending', 2, 'draft');
  write('changed', 3, 'edited');
  runtime.begin(machine)!.finish();
  write('pending', 4, 'draft');
  expect([...runtime.instruments().values()][0]?.getInstrumentText()).toBe('changed');
  expect([...runtime.instruments(true).values()][0]?.getInstrumentText()).toBe('original');
  runtime.published(4);
  expect(runtime.status()[selections[0]!]).toMatchObject({ acceptedRevision: 1, state: 'pending' });
  write('changed', 5, 'edited');
  runtime.published(5);
  expect(runtime.status()[selections[0]!]).toMatchObject({ acceptedRevision: 3, state: 'applied' });
  write('original', 6, 'new-typing');
  expect([...runtime.instruments().values()][0]?.getInstrumentText()).toBe('changed');
});
it('reconciles undo during an acknowledged Apply and remembers the applied source for redo', () => {
  const { data, machine, selections } = fixture();
  const runtime = new SharedMachineReconciliation(data, 1, 'base');
  const write = (source: string, revision: number, state: string) => {
    machine.getBlueSynthBuilder().setInstrumentText(source);
    runtime.sync(data, revision, state);
  };
  write('applied', 2, 'candidate');
  const decision = runtime.begin(machine)!;
  write('original', 3, 'base');
  decision.finish();
  expect(runtime.status()[selections[0]!]).toMatchObject({
    state: 'preparing',
    acceptedRevision: 2,
  });
  expect(runtime.instruments(true).size).toBe(0);
  runtime.published(3);
  expect(runtime.status()[selections[0]!]).toMatchObject({ state: 'applied', acceptedRevision: 1 });
  write('applied', 4, 'candidate');
  runtime.published(4);
  expect(runtime.status()[selections[0]!]).toMatchObject({ state: 'applied', acceptedRevision: 2 });
});
it('rebinds only the applied owner on all scheduled routes, preserving each cached envelope', () => {
  const { machine } = fixture();
  const model = machine.getBlueSynthBuilder();
  const startup = { csdText: '', dependencySignature: 'startup' };
  const occurrence = {
    id: 'first',
    definitionKey: 'old',
    ownerId: 'linked',
    trackId: 'track-1',
    originBeat: 5,
    originSeconds: 2.5,
    spanSeconds: 2,
    spanBeats: 4,
    controls: [],
  };
  const previous = {
    key: 'old',
    body: 'original',
    trackId: 'track-1',
    dependencySignature: 'startup',
    parameterSchema: [],
  };
  const plan = {
    definitions: [previous],
    occurrences: [occurrence, { ...occurrence, id: 'other', ownerId: 'independent' }],
  };
  const otherTrack = {
    definitions: [{ ...previous, trackId: 'track-2' }],
    occurrences: [{ ...occurrence, trackId: 'track-2' }],
  };
  model.setInstrumentText('aTone = 0.5\nouts aTone, aTone');
  const { resources, replacements } = prepareMachineApplication(
    'linked',
    model,
    startup,
    [plan, otherTrack],
    new Map([
      ['track-1', 7],
      ['track-2', 8],
    ]),
    null,
    true,
  );
  expect(resources.definitions.map((d) => d.routeTarget)).toEqual([7, 8, 0]);
  const replaced = replacements.get(plan)!;
  expect(replaced.occurrences[0]).toEqual({
    ...occurrence,
    definitionKey: expect.not.stringMatching(/^old$/),
  });
  expect(replaced.occurrences[1]).toBe(plan.occurrences[1]);
  expect(plan.occurrences[0]!.definitionKey).toBe('old');
  expect(replacements.get(otherTrack)!.definitions).toHaveLength(1);
  expect(() =>
    prepareMachineApplication('linked', model, startup, [plan], new Map(), null, false),
  ).toThrow(/installed Track route/);
});
