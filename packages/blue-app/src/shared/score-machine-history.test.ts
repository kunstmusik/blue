import { forkProjectGraph } from '../main/project-history-graph';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { describe, expect, it, vi } from 'vite-plus/test';
import {
  BlueData,
  BSBKnob,
  Instance,
  LiveObject,
  Machine,
  Preset,
  TimeBehavior,
  TimeDuration,
  TrackLayerGroup,
} from '@blue/data';
import { ProjectHistory } from '../main/project-history';
import { FakePublicationRecorder, MockHistoryContext } from '../main/project-history-test-support';
import { ProjectRuntimeReconciliation } from '../main/project-runtime-reconciliation';
import { ProjectSession } from '../main/project-session';
import { UnifiedLibraryProjectAdapter } from '../main/unified-library/project-adapter';
import { assignExplicitScoreObjectId, getScoreObjectId } from './project-editor/identity';
import { createScoreObjectEditorDocument } from './project-editor/snapshot-score';
import type { ScoreObjectEditorTargetSnapshot } from './project-editor/contract';

function fixture(options: { liveReference?: boolean; empty?: boolean } = {}) {
  const data = new BlueData();
  data.getScore().length = 0;
  const group = new TrackLayerGroup();
  const firstTrack = group.newLayerAt(0);
  const secondTrack = group.newLayerAt(1);
  data.getScore().push(group);
  let libraryId = '';
  if (!options.empty) {
    const machine = new Machine();
    machine.setName('Shared Machine');
    machine.setCode('  original script\n');
    machine.setNoteText('  i1 0 1\n');
    machine.setCommandLine(' old command ');
    machine.setComment(' old comment ');
    machine.setTimeBehavior(TimeBehavior.NOT_SUPPORTED);
    machine.setRepeatPoint(TimeDuration.beats(1.25));
    const instrument = machine.getBlueSynthBuilder();
    instrument.setInstrumentText(' old instrument\n');
    instrument.setGlobalOrc(' old global\n');
    const knob = new BSBKnob();
    knob.id = 'machine-widget';
    knob.objectName = 'gain';
    knob.value = 0.2;
    instrument.getGraphicInterface().getRootGroup().addChild(knob);
    const parameter = instrument.getParameters()[0];
    parameter.setUniqueId('machine-parameter');
    parameter.setResolutionText('0.0100');
    const preset = new Preset();
    preset.uniqueId = 'machine-preset';
    preset.setPresetName('Preset');
    preset.setValue('gain', 'ver2:0.8');
    instrument.getPresetGroup()!.presets.push(preset);
    libraryId = data.getSoundObjectLibrary().addObject(machine);
    for (const [track, id] of [
      [firstTrack, 'first-instance'],
      [secondTrack, 'second-instance'],
    ] as const) {
      const instance = new Instance();
      instance.setSoundObject(machine);
      instance.setLibraryId(libraryId);
      assignExplicitScoreObjectId(instance, id);
      track.push(instance);
    }
    if (options.liveReference) {
      machine.setOutputMode('SCORE');
      const instance = new Instance();
      instance.setSoundObject(machine);
      instance.setLibraryId(libraryId);
      const live = new LiveObject();
      live.setUniqueId('machine-live');
      live.setSoundObject(instance);
      data.getLiveData().getLiveObjectBins().setLiveObject(0, 0, live);
    }
  }
  const target: ScoreObjectEditorTargetSnapshot = options.empty
    ? {
        selectionId: 'new-machine',
        selectedObjectType: 'Machine',
        editorObjectType: 'Machine',
        ownerKind: 'timeline',
        displayContext: 'timeline',
        location: { rootGroupIndex: 0, containerPath: [], layerIndex: 0, objectIndex: 0 },
        supportsTimeBehavior: true,
        supportsRepeatPoint: true,
        supportsNoteProcessorChain: true,
      }
    : {
        selectionId: 'first-instance',
        selectedObjectType: 'Instance',
        editorObjectType: 'Machine',
        ownerKind: 'library',
        displayContext: 'instance',
        library: { libraryId, libraryIndex: 0, objectType: 'Machine' },
        supportsTimeBehavior: true,
        supportsRepeatPoint: true,
        supportsNoteProcessorChain: true,
      };
  const session = new ProjectSession();
  session.replace(data, join(tmpdir(), 'machine-history.blue'));
  const recorder = new FakePublicationRecorder();
  const reconciliation = new ProjectRuntimeReconciliation();
  reconciliation.registerPerformance('timeline', 7, {
    async applyOperation() {
      return { status: 'applied' };
    },
  });
  const history = new ProjectHistory({
    session,
    reconciliation,
    captureSnapshot: () => createScoreObjectEditorDocument(session.read().data!, { target }),
    publishUpdated: (event) => recorder.record(event),
  });
  history.checkpointSave();
  const context = new MockHistoryContext('machine-history');
  const documentId = session.read().documentId!;
  const currentData = () => session.read().data!;
  const currentMachine = () =>
    currentData().getSoundObjectLibrary().getObjectById(libraryId) as Machine;
  const snapshot = () => createScoreObjectEditorDocument(currentData(), { target });
  return {
    data,
    group,
    libraryId,
    target,
    session,
    recorder,
    history,
    context,
    documentId,
    currentData,
    currentMachine,
    snapshot,
  };
}

function assertSharedIdentity(f: ReturnType<typeof fixture>) {
  const machine = f.currentMachine();
  expect(machine).toBeInstanceOf(Machine);
  expect(machine.getName()).toBe('Shared Machine');
  expect(machine.getGraphicInterface().getRootGroup().getChildren()[0].id).toBe('machine-widget');
  expect(machine.getBlueSynthBuilder().getParameters()[0].getUniqueId()).toBe('machine-parameter');
  expect(machine.getPresetGroup()?.presets[0].getUniqueId()).toBe('machine-preset');
  const group = f.currentData().getScore()[0] as TrackLayerGroup;
  const first = group[0]![0] as Instance;
  const second = group[1]![0] as Instance;
  expect(first.getSoundObject()).toBe(machine);
  expect(second.getSoundObject()).toBe(machine);
  expect(first.getLibraryId()).toBe(f.libraryId);
  expect(second.getLibraryId()).toBe(f.libraryId);
  expect([getScoreObjectId(first), getScoreObjectId(second)]).toEqual([
    'first-instance',
    'second-instance',
  ]);
}

function machineEditor(f: ReturnType<typeof fixture>): Record<string, unknown> {
  const editor = f.snapshot()!.editor as unknown as Record<string, unknown>;
  expect(editor.kind).toBe('machine');
  expect((editor.target as { selectionId: string }).selectionId).toBe(f.target.selectionId);
  expect(() => structuredClone(editor)).not.toThrow();
  if (f.libraryId) {
    const machine = f.currentMachine();
    expect(editor).toMatchObject({
      outputMode: machine.getOutputMode(),
      scoreMode: machine.getScoreMode(),
      languageType: machine.getLanguageType(),
      code: machine.getCode(),
      noteText: machine.getNoteText(),
      commandLine: machine.getCommandLine(),
      comment: machine.getComment(),
      authoredTimeBehavior: machine.getAuthoredTimeBehavior(),
      hasPrivateInstrument: machine.hasPrivateInstrument(),
      hasCustomScore: machine.hasCustomScore(),
    });
  }
  return editor;
}

const cases: Array<{
  name: string;
  label: string;
  patch: Record<string, unknown>;
  verify: (machine: Machine) => void;
  restart?: boolean;
}> = [
  {
    name: 'output and legal timing',
    label: 'Change Machine output',
    restart: true,
    patch: { type: 'setOutputMode', outputMode: 'BOTH' },
    verify: (m) => {
      expect(m.getOutputMode()).toBe('BOTH');
      expect(m.getAuthoredTimeBehavior()).toBe(TimeBehavior.SCALE);
      expect(m.getRepeatPoint()?.equals(TimeDuration.beats(1.25))).toBe(true);
      expect(m.getCode()).toBe('  original script\n');
      expect(m.getBlueSynthBuilder().getInstrumentText()).toBe(' old instrument\n');
    },
  },
  {
    name: 'score source and language without changing output',
    label: 'Change Machine score source',
    restart: true,
    patch: { type: 'setScoreSource', scoreMode: 'CSOUND_SCORE', languageType: 'CLOJURE' },
    verify: (m) => {
      expect(m.getOutputMode()).toBe('AUDIO');
      expect(m.getScoreMode()).toBe('CSOUND_SCORE');
      expect(m.getLanguageType()).toBe('CLOJURE');
      expect(m.getCode()).toBe('  original script\n');
      expect(m.getNoteText()).toBe('  i1 0 1\n');
    },
  },
  ...(['code', 'noteText', 'commandLine'] as const).map((field) => ({
    name: `score field ${field}`,
    label: 'Edit Machine score',
    restart: true,
    patch: { type: 'setScoreText', field, value: `  changed ${field}\n` },
    verify: (m: Machine) => {
      const value = {
        code: m.getCode(),
        noteText: m.getNoteText(),
        commandLine: m.getCommandLine(),
      }[field];
      expect(value).toBe(`  changed ${field}\n`);
      expect(m.getOutputMode()).toBe('AUDIO');
    },
  })),
  ...(['instrumentText', 'alwaysOnInstrumentText', 'globalOrc', 'globalSco'] as const).map(
    (field) => ({
      name: `instrument field ${field}`,
      label: 'Edit Machine instrument',
      restart: true,
      patch: { type: 'setInstrument', field, value: `  changed ${field}\n` },
      verify: (m: Machine) => {
        const b = m.getBlueSynthBuilder();
        const value = {
          instrumentText: b.getInstrumentText(),
          alwaysOnInstrumentText: b.getAlwaysOnInstrumentText(),
          globalOrc: b.getGlobalOrc(),
          globalSco: b.getGlobalSco(),
        }[field];
        expect(value).toBe(`  changed ${field}\n`);
      },
    }),
  ),
  {
    name: 'comment',
    label: 'Edit Machine comment',
    patch: { type: 'setComment', value: ' new comment\n' },
    verify: (m) => expect(m.getComment()).toBe(' new comment\n'),
  },
  {
    name: 'instrument authoring lock',
    label: 'Change Machine authoring lock',
    patch: { type: 'setEditEnabled', value: false },
    verify: (m) => {
      expect(m.isEditEnabled()).toBe(false);
      expect(m.getGraphicInterface().isEditEnabled()).toBe(true);
    },
  },
  {
    name: 'interface layout lock',
    label: 'Change Machine layout lock',
    patch: { type: 'bsbInterface', patch: { type: 'setEditEnabled', value: false } },
    verify: (m) => {
      expect(m.isEditEnabled()).toBe(true);
      expect(m.getGraphicInterface().isEditEnabled()).toBe(false);
    },
  },
  {
    name: 'interface control',
    label: 'Edit Machine control',
    patch: {
      type: 'bsbInterface',
      patch: {
        type: 'updateWidgetProperties',
        widgetId: 'machine-widget',
        properties: { value: 0.6 },
      },
    },
    verify: (m) => {
      expect(m.getGraphicInterface().findWidgetById('machine-widget')?.value).toBe(0.6);
      expect(m.getBlueSynthBuilder().getParameters()[0].getFixedValue()).toBe(0.6);
    },
  },
  {
    name: 'preset',
    label: 'Apply Machine preset',
    patch: {
      type: 'bsbInterface',
      patch: { type: 'applyPreset', presetUniqueId: 'machine-preset' },
    },
    verify: (m) => {
      expect(m.getGraphicInterface().findWidgetById('machine-widget')?.value).toBe(0.8);
      expect(m.getPresetGroup()?.getCurrentPresetUniqueId()).toBe('machine-preset');
    },
  },
  {
    name: 'automation curve',
    label: 'Edit Machine automation',
    patch: {
      type: 'setAutomation',
      parameterId: 'machine-parameter',
      automationEnabled: true,
      points: [
        { x: 0, y: 0.2 },
        { x: 1, y: 0.9 },
      ],
      resolutionDecimal: '0.0100',
    },
    verify: (m) => {
      const p = m.getBlueSynthBuilder().getParameters()[0];
      expect(p.isAutomationEnabled()).toBe(true);
      expect(p.getResolutionText()).toBe('0.0100');
      expect(p.getPoints()).toEqual([
        { time: 0, value: 0.2 },
        { time: 1, value: 0.9 },
      ]);
    },
  },
];

describe('Machine project history', () => {
  it.each(cases)(
    'retains compact history for $name with large unrelated content',
    async ({ label, patch }) => {
      const f = fixture();
      f.data.getGlobalOrcSco().setGlobalOrc('; unrelated project content\n'.repeat(40000));
      const unrelated = new Machine();
      unrelated.setCode('; unrelated generator\n'.repeat(40000));
      f.data.getSoundObjectLibrary().addObject(unrelated);
      const before = f.data.saveToString();
      const result = await f.history.commit(
        f.context.nextCommitRequest(f.documentId, 0, label, [
          {
            score: {
              type: 'updateTypeSpecificEditor',
              target: f.target,
              patch: { machine: patch },
            },
          },
        ]),
      );
      expect(result.status).toBe('committed');
      expect(f.history.read().retainedBytes).toBeLessThan(8192);
      expect(f.history.read().length).toBe(1);
      const after = f.currentData().saveToString();
      await f.history.undo(f.context.nextUndoRequest(f.documentId, f.session.read().revision));
      expect(f.currentData().saveToString()).toBe(before);
      expect(f.history.isDirty()).toBe(false);
      assertSharedIdentity(f);
      await f.history.redo(f.context.nextRedoRequest(f.documentId, f.session.read().revision));
      expect(f.currentData().saveToString()).toBe(after);
      assertSharedIdentity(f);
    },
  );

  it('keeps 100 Machine control updates in one bounded record and cancels cleanly', async () => {
    const f = fixture();
    f.data.getGlobalOrcSco().setGlobalOrc('; unrelated\n'.repeat(40000));
    const before = f.data.saveToString();
    const copies = vi.spyOn(f.data, 'historyCopy');
    const update = (value: number, phase: 'begin' | 'update') =>
      f.history.commit(
        f.context.nextCommitRequest(
          f.documentId,
          f.session.read().revision,
          'Edit Machine control',
          [
            {
              score: {
                type: 'updateTypeSpecificEditor',
                target: f.target,
                patch: {
                  machine: {
                    type: 'bsbInterface',
                    patch: {
                      type: 'updateWidgetProperties',
                      widgetId: 'machine-widget',
                      properties: { value },
                    },
                  },
                },
              },
            },
          ],
          { gestureId: 'machine-control', phase },
        ),
      );
    expect((await update(0.3, 'begin')).status).toBe('committed');
    const initialBytes = f.history.read().retainedBytes;
    for (let i = 0; i < 100; i++)
      expect((await update(0.4 + i / 1000, 'update')).status).toBe('committed');
    expect(copies).not.toHaveBeenCalled();
    copies.mockRestore();
    expect(f.history.read().length).toBe(1);
    expect(f.history.read().retainedBytes).toBeLessThan(initialBytes + 100);
    expect(f.history.read().retainedBytes).toBeLessThan(8192);
    expect(f.history.getEntries()[0].forwardPatches).toHaveLength(1);
    expect(f.history.getEntries()[0].inversePatches).toHaveLength(1);
    await f.history.commit(
      f.context.nextCommitRequest(
        f.documentId,
        f.session.read().revision,
        'Edit Machine control',
        [],
        { gestureId: 'machine-control', phase: 'cancel' },
      ),
    );
    expect(f.data.saveToString()).toBe(before);
    expect(f.history.read().length).toBe(0);
    expect(f.history.isDirty()).toBe(false);
    assertSharedIdentity(f);
  });

  it('retains only the changed text span when editing a long Machine program', async () => {
    const f = fixture();
    const code = 'score = "i1 0 1"\n' + '# unchanged program text\n'.repeat(40000);
    f.currentMachine().setCode(code);
    const before = f.data.saveToString();
    const result = await f.history.commit(
      f.context.nextCommitRequest(f.documentId, 0, 'Edit Machine score', [
        {
          score: {
            type: 'updateTypeSpecificEditor',
            target: f.target,
            patch: {
              machine: {
                type: 'setScoreText',
                field: 'code',
                value: code.replace('i1 0 1', 'i1 0 2'),
              },
            },
          },
        },
      ]),
    );
    expect(result.status).toBe('committed');
    expect(f.history.read().retainedBytes).toBeLessThan(8192);
    const after = f.data.saveToString();
    await f.history.undo(f.context.nextUndoRequest(f.documentId, f.session.read().revision));
    expect(f.data.saveToString()).toBe(before);
    await f.history.redo(f.context.nextRedoRequest(f.documentId, f.session.read().revision));
    expect(f.data.saveToString()).toBe(after);
  });

  it('replaces one shared Machine definition and restores both references through history', async () => {
    const f = fixture();
    const before = f.currentData().saveToString();
    const adapter = new UnifiedLibraryProjectAdapter((options) => {
      const session = f.session.read();
      if (!options)
        return { data: f.currentData(), sessionId: session.sessionId, revision: session.revision };
      const candidate = forkProjectGraph(f.currentData(), new Set(options.rootFields));
      return {
        data: candidate,
        sessionId: session.sessionId,
        revision: session.revision,
        commit: async (label?: string) => {
          const receipt = await f.history.commitPreparedStructuralMutation({
            label: label ?? 'Replace Machine definition',
            candidate,
            rootFields: options.rootFields,
            expectedDocumentId: f.documentId,
            expectedSessionId: session.sessionId,
            expectedRevision: session.revision,
          });
          if (!receipt.changed) throw new Error(receipt.error ?? 'Replacement was not committed');
          return receipt.revision;
        },
      };
    });
    const key = adapter.list('soundObject')[0]!.key;
    const source = adapter.getEditorSource(key)!;
    const edited = f.currentMachine().deepCopy('history');
    edited.setCode(' replaced shared script\n');
    expect(
      await adapter.saveEditorSource(key, source.revision, edited.saveAsXML().toXml()),
    ).not.toBeNull();
    expect(f.currentMachine().getCode()).toBe(' replaced shared script\n');
    assertSharedIdentity(f);
    expect(f.history.read().undoLabel).toBe('Update Project Item from Library');
    expect(f.history.isDirty()).toBe(true);
    const after = f.currentData().saveToString();
    expect(
      (await f.history.undo(f.context.nextUndoRequest(f.documentId, f.session.read().revision)))
        .status,
    ).toBe('committed');
    expect(f.currentData().saveToString()).toBe(before);
    expect(f.history.isDirty()).toBe(false);
    assertSharedIdentity(f);
    expect(
      (await f.history.redo(f.context.nextRedoRequest(f.documentId, f.session.read().revision)))
        .status,
    ).toBe('committed');
    expect(f.currentData().saveToString()).toBe(after);
    expect(f.history.isDirty()).toBe(true);
    assertSharedIdentity(f);
  });

  it('creates an Audio Machine and restores its identity through undo and redo', async () => {
    const f = fixture({ empty: true });
    const before = f.currentData().saveToString();
    const commit = await f.history.commit(
      f.context.nextCommitRequest(f.documentId, 0, 'Add Machine', [
        {
          score: {
            type: 'addScoreObjects',
            groupId: f.group.getUniqueId(),
            objects: [
              {
                selectionId: 'new-machine',
                layerIndex: 0,
                objectType: 'Machine',
                name: 'New Machine',
                startBeats: 2,
                durationBeats: 4,
              },
            ],
          },
        },
      ]),
    );
    expect(commit.status).toBe('committed');
    const machine = (f.currentData().getScore()[0] as TrackLayerGroup)[0]![0] as Machine;
    expect(machine).toBeInstanceOf(Machine);
    expect(machine.getOutputMode()).toBe('AUDIO');
    const id = getScoreObjectId(machine);
    expect(id).toBe('new-machine');
    const after = f.currentData().saveToString();
    expect(f.history.read().undoLabel).toBe('Add Machine');
    expect(f.history.isDirty()).toBe(true);
    expect(machineEditor(f)).toMatchObject({
      outputMode: 'AUDIO',
      hasPrivateInstrument: true,
      hasCustomScore: false,
    });
    expect(
      (await f.history.undo(f.context.nextUndoRequest(f.documentId, f.session.read().revision)))
        .status,
    ).toBe('committed');
    expect(f.currentData().saveToString()).toBe(before);
    expect(f.history.isDirty()).toBe(false);
    expect(
      (await f.history.redo(f.context.nextRedoRequest(f.documentId, f.session.read().revision)))
        .status,
    ).toBe('committed');
    expect(f.currentData().saveToString()).toBe(after);
    expect(getScoreObjectId((f.currentData().getScore()[0] as TrackLayerGroup)[0]![0])).toBe(id);
    expect(f.history.isDirty()).toBe(true);
  });

  it.each(cases)(
    'commits, undoes and redoes $name on one shared Machine',
    async ({ label, patch, verify, restart }) => {
      const f = fixture();
      const before = f.currentData().saveToString();
      assertSharedIdentity(f);
      const commit = await f.history.commit(
        f.context.nextCommitRequest(f.documentId, 0, label, [
          {
            score: {
              type: 'updateTypeSpecificEditor',
              target: f.target,
              patch: { machine: patch },
            },
          },
        ]),
      );
      expect(commit.status).toBe('committed');
      if (commit.status !== 'committed') return;
      expect(f.history.read().undoLabel).toBe(label);
      expect(f.history.isDirty()).toBe(true);
      if (restart)
        expect(commit.runtimeOutcomes).toEqual(
          expect.arrayContaining([
            expect.objectContaining({
              performanceKind: 'timeline',
              generation: 7,
              status: 'restart-required',
            }),
          ]),
        );
      verify(f.currentMachine());
      assertSharedIdentity(f);
      const after = f.currentData().saveToString();
      expect(after).not.toBe(before);
      const committedEditor = machineEditor(f);
      expect(f.recorder.latest()?.snapshot).toEqual(f.snapshot());
      expect(() => structuredClone(f.recorder.latest()?.snapshot)).not.toThrow();

      const undo = await f.history.undo(
        f.context.nextUndoRequest(f.documentId, f.session.read().revision),
      );
      expect(undo.status).toBe('committed');
      if (restart && undo.status === 'committed')
        expect(undo.runtimeOutcomes).toEqual(
          expect.arrayContaining([
            expect.objectContaining({ performanceKind: 'timeline', status: 'restart-required' }),
          ]),
        );
      expect(f.currentData().saveToString()).toBe(before);
      expect(f.history.isDirty()).toBe(false);
      expect(f.history.read().redoLabel).toBe(label);
      assertSharedIdentity(f);
      expect(machineEditor(f)).toMatchObject({
        outputMode: 'AUDIO',
        authoredTimeBehavior: TimeBehavior.NOT_SUPPORTED,
        hasPrivateInstrument: true,
        hasCustomScore: false,
      });
      expect(f.recorder.latest()?.snapshot).toEqual(f.snapshot());

      const redo = await f.history.redo(
        f.context.nextRedoRequest(f.documentId, f.session.read().revision),
      );
      expect(redo.status).toBe('committed');
      if (restart && redo.status === 'committed')
        expect(redo.runtimeOutcomes).toEqual(
          expect.arrayContaining([
            expect.objectContaining({ performanceKind: 'timeline', status: 'restart-required' }),
          ]),
        );
      expect(f.currentData().saveToString()).toBe(after);
      expect(f.history.isDirty()).toBe(true);
      verify(f.currentMachine());
      assertSharedIdentity(f);
      expect(machineEditor(f)).toEqual(committedEditor);
      expect(f.recorder.latest()?.snapshot).toEqual(f.snapshot());
      expect(f.recorder.events).toHaveLength(3);
    },
  );

  it('retains generator timing through BOTH → AUDIO → save/reopen and undo/redo', async () => {
    const f = fixture();
    f.currentMachine().setOutputMode('BOTH');
    f.currentMachine().setTimeBehavior(TimeBehavior.REPEAT);
    f.history.checkpointSave();
    const before = f.currentData().saveToString();
    const result = await f.history.commit(
      f.context.nextCommitRequest(f.documentId, 0, 'Change Machine output', [
        {
          score: {
            type: 'updateTypeSpecificEditor',
            target: f.target,
            patch: { machine: { type: 'setOutputMode', outputMode: 'AUDIO' } },
          },
        },
      ]),
    );
    expect(result.status).toBe('committed');
    expect(f.currentMachine().getOutputMode()).toBe('AUDIO');
    expect(f.currentMachine().getAuthoredTimeBehavior()).toBe(TimeBehavior.REPEAT);
    const after = f.currentData().saveToString();
    const reopened = BlueData.loadFromString(after)
      .getSoundObjectLibrary()
      .getObjectById(f.libraryId) as Machine;
    expect(reopened.getOutputMode()).toBe('AUDIO');
    expect(reopened.getAuthoredTimeBehavior()).toBe(TimeBehavior.REPEAT);
    expect(reopened.getRepeatPoint()?.equals(TimeDuration.beats(1.25))).toBe(true);
    expect(reopened.getCode()).toBe('  original script\n');
    expect(
      (await f.history.undo(f.context.nextUndoRequest(f.documentId, f.session.read().revision)))
        .status,
    ).toBe('committed');
    expect(f.currentData().saveToString()).toBe(before);
    expect(f.currentMachine().getOutputMode()).toBe('BOTH');
    expect(
      (await f.history.redo(f.context.nextRedoRequest(f.documentId, f.session.read().revision)))
        .status,
    ).toBe('committed');
    expect(f.currentData().saveToString()).toBe(after);
    assertSharedIdentity(f);
  });

  it('commits and replays a private output mode while retaining linked Live references', async () => {
    const f = fixture({ liveReference: true });
    const before = f.currentData().saveToString();
    const result = await f.history.commit(
      f.context.nextCommitRequest(f.documentId, 0, 'Change Machine output', [
        {
          score: {
            type: 'updateTypeSpecificEditor',
            target: f.target,
            patch: { machine: { type: 'setOutputMode', outputMode: 'AUDIO' } },
          },
        },
      ]),
    );
    expect(result.status).toBe('committed');
    expect(f.currentMachine().getOutputMode()).toBe('AUDIO');
    expect(f.history.isDirty()).toBe(true);
    const after = f.currentData().saveToString();
    assertSharedIdentity(f);

    expect(
      (await f.history.undo(f.context.nextUndoRequest(f.documentId, f.session.read().revision)))
        .status,
    ).toBe('committed');
    expect(f.currentData().saveToString()).toBe(before);
    expect(f.history.isDirty()).toBe(false);
    assertSharedIdentity(f);

    expect(
      (await f.history.redo(f.context.nextRedoRequest(f.documentId, f.session.read().revision)))
        .status,
    ).toBe('committed');
    expect(f.currentData().saveToString()).toBe(after);
    expect(f.history.isDirty()).toBe(true);
    assertSharedIdentity(f);
  });

  it.each([
    { type: 'setOutputMode', outputMode: 'INVALID' },
    { type: 'setScoreSource', scoreMode: 'SCRIPT', languageType: 'INVALID' },
    { type: 'setScoreText', field: 'unexpected', value: 'text' },
    { type: 'setInstrument', field: 'unexpected', value: 'text' },
    {
      type: 'setAutomation',
      parameterId: 'machine-parameter',
      resolutionDecimal: 'not a decimal',
      automationEnabled: true,
    },
    { type: 'setAutomation', parameterId: 'machine-parameter', points: [{ x: NaN, y: 0.5 }] },
    { type: 'setEditEnabled', value: 'false' },
    { type: 'bsbInterface', patch: { type: 'unknown' } },
    { type: 'setComment', value: 'comment', unexpected: 'value' },
  ])(
    'rejects malformed Machine intent without changing document or history: %j',
    async (intent) => {
      const f = fixture();
      const before = f.currentData().saveToString();
      const result = await f.history.commit(
        f.context.nextCommitRequest(f.documentId, 0, 'Invalid Machine edit', [
          {
            score: {
              type: 'updateTypeSpecificEditor',
              target: f.target,
              patch: { machine: intent as never },
            },
          },
        ]),
      );
      expect(result.status).toBe('invalid');
      expect(f.currentData().saveToString()).toBe(before);
      expect(f.history.isDirty()).toBe(false);
      expect(f.recorder.events).toHaveLength(0);
      assertSharedIdentity(f);
    },
  );

  it.each(['rename', 'nested paste'] as const)(
    'rejects a reserved widget name from %s without touching project history',
    async (operation) => {
      const f = fixture();
      f.currentMachine().setOutputMode('BOTH');
      const editor = f.snapshot()?.editor;
      if (editor?.kind !== 'machine') throw new Error('Expected Machine editor');
      const widget = editor.bsbInstrument.widgetTree.children[0]!;
      const interfacePatch =
        operation === 'rename'
          ? {
              type: 'updateWidgetProperties' as const,
              widgetId: widget.id,
              properties: { objectName: 'MACHINE_ID' },
            }
          : {
              type: 'pasteWidgets' as const,
              widgetData: JSON.stringify([
                {
                  ...widget,
                  type: 'BSBGroup',
                  objectName: '',
                  children: [{ ...widget, objectName: 'MACHINE_ID' }],
                },
              ]),
            };
      const before = f.currentData().saveToString();
      const revision = f.session.read().revision;
      const history = f.history.read();
      const result = await f.history.commit(
        f.context.nextCommitRequest(f.documentId, revision, 'Edit Machine interface', [
          {
            score: {
              type: 'updateTypeSpecificEditor',
              target: f.target,
              patch: { machine: { type: 'bsbInterface', patch: interfacePatch } },
            },
          },
        ]),
      );
      expect(result).toMatchObject({
        status: 'invalid',
        reason: expect.stringContaining('reserves the MACHINE_ID control name'),
      });
      expect(f.currentData().saveToString()).toBe(before);
      expect(f.session.read().revision).toBe(revision);
      expect(f.history.read()).toEqual(history);
      expect(f.history.isDirty()).toBe(false);
      expect(f.recorder.events).toHaveLength(0);
      assertSharedIdentity(f);
    },
  );

  it.each(['comment', 'commandLine'] as const)(
    'undoes and redoes a group of Machine %s edits',
    async (field) => {
      const f = fixture();
      const readText = () =>
        field === 'comment' ? f.currentMachine().getComment() : f.currentMachine().getCommandLine();
      const before = readText();
      for (const [phase, value] of [
        ['begin', 'a'],
        ['update', 'ab'],
        ['end', 'abc'],
      ] as const) {
        await f.history.commit(
          f.context.nextCommitRequest(
            f.documentId,
            f.session.read().revision,
            'Edit Machine text',
            [
              {
                score: {
                  type: 'updateTypeSpecificEditor',
                  target: f.target,
                  patch: {
                    machine:
                      field === 'comment'
                        ? { type: 'setComment', value }
                        : { type: 'setScoreText', field, value },
                  },
                },
              },
            ],
            { gestureId: `machine-${field}`, fieldId: field, phase },
          ),
        );
      }
      expect(f.history.read().length).toBe(1);
      expect(readText()).toBe('abc');
      await f.history.undo(f.context.nextUndoRequest(f.documentId, f.session.read().revision));
      expect(readText()).toBe(before);
      expect(f.history.isDirty()).toBe(false);
      assertSharedIdentity(f);
      await f.history.redo(f.context.nextRedoRequest(f.documentId, f.session.read().revision));
      expect(readText()).toBe('abc');
      expect(f.history.isDirty()).toBe(true);
      assertSharedIdentity(f);
    },
  );

  it('rejects invalid score timing through the generic behavior patch', async () => {
    const f = fixture();
    f.currentMachine().setOutputMode('SCORE');
    f.history.checkpointSave();
    const before = f.currentData().saveToString();
    const result = await f.history.commit(
      f.context.nextCommitRequest(f.documentId, 0, 'Change timing', [
        {
          score: {
            type: 'updateSoundObjectBehavior',
            target: f.target,
            patch: { timeBehavior: TimeBehavior.NOT_SUPPORTED },
          },
        },
      ]),
    );
    expect(result.status).toBe('invalid');
    expect(f.currentData().saveToString()).toBe(before);
    expect(f.history.isDirty()).toBe(false);
    expect(f.recorder.events).toHaveLength(0);
    assertSharedIdentity(f);
  });
});
