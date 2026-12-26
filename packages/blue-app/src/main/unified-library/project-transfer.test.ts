import {
  BlueData,
  readResourceXml,
  assessClipPlaybackEligibility,
  BlueX7,
  AutomationCurve,
  BSBKnob,
  BlueSynthBuilder,
  Channel,
  Effect,
  GenericInstrument,
  GenericScore,
  FrozenSoundObject,
  Instance,
  LiveObject,
  Element,
  NoteProcessorChain,
  TuningProcessor,
  OpcodeDefinition,
  PolyObject,
  Machine,
  ScoreTrack,
  TrackLayerGroup,
  TimePosition,
} from '@blue/data';
import { describe, expect, it, vi } from 'vite-plus/test';
import {
  createMixerSnapshot,
  createNestedPolyObjectSnapshot,
  createProjectEditorSnapshot,
} from '../../shared/project-editor';
import type { InsertionTargetSnapshot, LibraryItemKey } from '../../shared/unified-library';
import { relocateClipMediaPath, visitClipItemMedia } from '../clip-media-paths';
import { UnifiedLibraryProjectAdapter } from './project-adapter';

function activeProject() {
  const data = new BlueData();
  const group = new PolyObject(true);
  group.setName('Root');
  group.newLayerAt(0);
  data.getScore().push(group);
  const shared = new GenericScore();
  shared.setName('Shared Motif');
  data.getSoundObjectLibrary().addObject(shared);
  let revision = 4;
  const commit = vi.fn(() => ++revision);
  return {
    data,
    group,
    get revision() {
      return revision;
    },
    provider: () => ({ data, sessionId: 11, revision, commit }),
    commit,
  };
}

function target(
  libraryType: InsertionTargetSnapshot['libraryType'],
  revision: number,
  projectSessionId = 11,
): InsertionTargetSnapshot {
  return {
    libraryType,
    projectSessionId,
    label: `Project ${libraryType}`,
    valid: true,
    targetRevision: String(revision),
  };
}

describe('project library transfer', () => {
  it('copies a user Machine to Clips with the engine stopped and leaves the library and Blue Live unchanged', () => {
    const project = activeProject();
    const tracks = new TrackLayerGroup();
    const track = new ScoreTrack();
    tracks.push(track);
    project.data.getScore().push(tracks);
    const sceneId = project.data.getClips().addScene().id;
    const groupId = tracks.getUniqueId();
    const trackId = track.getUniqueId();
    project.data.getClips().setCell(sceneId, { groupId, trackId, kind: 'stop' });
    const machine = new Machine();
    machine.setName('Silent while editing');
    machine.setOutputMode('AUDIO');
    machine.setStartTime(TimePosition.beats(16));
    const adapter = new UnifiedLibraryProjectAdapter(project.provider);

    const receipt = adapter.applyInsertion({
      key: { scope: 'user', libraryType: 'soundObject', nodeId: 'machine' },
      payloadXml: machine.saveAsXML().toXml(),
      target: {
        ...target('soundObject', project.revision),
        destinationKind: 'clipsBin',
        clipsBin: {
          sceneId,
          track: { rootGroupId: groupId, trackId, projectSessionId: 11, projectRevision: 4 },
          expected: { kind: 'stop' },
        },
      },
      mode: 'independent',
    });
    const cell = project.data.getClips().getCell(sceneId, groupId, trackId);
    expect(cell).toMatchObject({ kind: 'clip', id: receipt.insertedIdentity, mode: 'oneShot' });
    if (cell?.kind !== 'clip') throw new Error('Expected the copied clip');
    expect(cell.item).toBeInstanceOf(Machine);
    expect(cell.item.getName()).toBe('Silent while editing');
    expect(cell.item.getStartTime()).toEqual(TimePosition.beats(0));
    expect(assessClipPlaybackEligibility(project.data, { sceneId, clipId: cell.id })).toMatchObject(
      {
        status: 'outstanding',
      },
    );
    cell.item.setName('Local Machine');
    expect(machine.getName()).toBe('Silent while editing');
    expect(project.data.getSoundObjectLibrary().size()).toBe(1);
    expect(project.data.getLiveData().getLiveObjectBins().getLiveObject(0, 0)).toBeNull();
    expect(project.commit).toHaveBeenCalledExactlyOnceWith(
      'Copy Library SoundObject to Clips',
      true,
    );
  });

  it('explains a missing root Track in a project with only legacy Score layers', () => {
    const project = activeProject();
    const sceneId = project.data.getClips().addScene().id;
    const adapter = new UnifiedLibraryProjectAdapter(project.provider);
    expect(
      adapter.validateTransferTarget(
        {
          kind: 'clipsBin',
          projectSessionId: 11,
          projectRevision: 4,
          sceneId,
          track: {
            rootGroupId: 'missing-group',
            trackId: 'missing-track',
            projectSessionId: 11,
            projectRevision: 4,
          },
          expected: { kind: 'keep' },
        },
        'soundObject',
      ),
    ).toMatch(/destination Track/i);
    expect(project.commit).not.toHaveBeenCalled();
  });

  it('rejects an Instrument before attempting a Clips-scoped project mutation', () => {
    const project = activeProject();
    const adapter = new UnifiedLibraryProjectAdapter(project.provider);
    expect(() =>
      adapter.applyInsertion({
        key: { scope: 'user', libraryType: 'instrument', nodeId: 'instrument' },
        payloadXml: new GenericInstrument().saveAsXML().toXml(),
        mode: 'independent',
        target: { ...target('instrument', project.revision), destinationKind: 'clipsBin' },
      }),
    ).toThrow('Clips accepts SoundObject Library items only.');
    expect(project.data.getArrangement().size()).toBe(0);
    expect(project.commit).not.toHaveBeenCalled();
  });

  it('relocates media owned by an independent copy and retains its nested project reference', () => {
    const project = activeProject();
    const library = project.data.getSoundObjectLibrary();
    const { libraryId, object: definition } = library.getEntries()[0]!;
    const nested = new Instance();
    nested.setLibraryId(libraryId);
    nested.setSoundObject(definition);
    const frozen = new FrozenSoundObject();
    frozen.setName('Frozen Phrase');
    frozen.setFrozenSoundObject(nested);
    frozen.setFrozenWaveFileName('media\\phrase.wav');
    library.addObject(frozen);
    const tracks = new TrackLayerGroup();
    const track = new ScoreTrack();
    tracks.push(track);
    project.data.getScore().push(tracks);
    const sceneId = project.data.getClips().addScene().id;
    const groupId = tracks.getUniqueId();
    const trackId = track.getUniqueId();
    const adapter = new UnifiedLibraryProjectAdapter(() => ({
      ...project.provider(),
      relocateClipMedia: (item) =>
        visitClipItemMedia(item, (file, setPath) =>
          setPath(
            relocateClipMediaPath(
              file,
              'C:\\Projects\\Current\\score.blue',
              'C:\\Projects\\Original\\score.blue',
              'win32',
            ),
          ),
        ),
    }));
    const key = adapter
      .list('soundObject')
      .find((item) => item.displayName === 'Frozen Phrase')!.key;
    adapter.applyInsertion({
      key,
      mode: 'independent',
      target: {
        ...target('soundObject', project.revision),
        destinationKind: 'clipsBin',
        clipsBin: {
          sceneId,
          track: { rootGroupId: groupId, trackId, projectSessionId: 11, projectRevision: 4 },
          expected: { kind: 'keep' },
        },
      },
    });
    const cell = project.data.getClips().getCell(sceneId, groupId, trackId);
    if (cell?.kind !== 'clip' || !(cell.item instanceof FrozenSoundObject))
      throw new Error('Expected an independent Frozen SoundObject');
    expect(cell.item.getFrozenWaveFileName()).toBe('..\\Current\\media\\phrase.wav');
    expect(frozen.getFrozenWaveFileName()).toBe('media\\phrase.wav');
    const nestedCopy = cell.item.getFrozenSoundObject();
    expect(nestedCopy).not.toBe(nested);
    expect(nestedCopy).toBeInstanceOf(Instance);
    expect((nestedCopy as Instance).getSoundObject()).toBe(definition);
  });

  it('rejects cached supported resources with invalid nested members before any project commit', () => {
    const project = activeProject();
    const adapter = new UnifiedLibraryProjectAdapter(project.provider);
    const before = project.data.saveToString();
    const invalid =
      '<instrument type="blue.orchestra.GenericInstrument"><name>Bad</name><opcodeList><udo><opcodeName>x</opcodeName><future>meaningful</future></udo></opcodeList></instrument>';
    expect(() =>
      adapter.applyInsertion({
        key: { scope: 'user', libraryType: 'instrument', nodeId: 'cached-supported' },
        payloadXml: invalid,
        target: target('instrument', project.revision),
        mode: 'independent',
      }),
    ).toThrow(/future/);
    expect(project.commit).not.toHaveBeenCalled();
    expect(project.revision).toBe(4);
    expect(project.data.saveToString()).toBe(before);
  });

  it('rejects unavailable tuning dependencies before committing an insertion', () => {
    const project = activeProject();
    const adapter = new UnifiedLibraryProjectAdapter(project.provider);
    const value = new GenericScore();
    const chain = new NoteProcessorChain();
    chain.addProcessor(
      TuningProcessor.loadFromXML(
        Element.parse(
          '<noteProcessor type="TuningProcessor"><scale>blue-contract-nonexistent-scale-116.scl</scale><baseFrequency>440</baseFrequency></noteProcessor>',
        ),
      ),
    );
    value.setNoteProcessorChain(chain);
    const before = project.data.saveToString();
    expect(() =>
      adapter.applyInsertion({
        key: { scope: 'user', libraryType: 'soundObject', nodeId: 'external-scale' },
        payloadXml: value.saveAsXML().toXml(),
        target: target('soundObject', project.revision),
        mode: 'independent',
      }),
    ).toThrow(/blue-contract-nonexistent-scale-116.scl/);
    expect(project.commit).not.toHaveBeenCalled();
    expect(project.data.saveToString()).toBe(before);
  });

  it('inserts independent Instrument and UDO copies and survives project save/reopen', async () => {
    const project = activeProject();
    const adapter = new UnifiedLibraryProjectAdapter(project.provider);
    const instrument = new GenericInstrument();
    instrument.setName('Imported Pad');
    const udoXml =
      '<udo><style>CLASSIC</style><opcodeName>importedFx</opcodeName><outTypes>a</outTypes><inTypes>a</inTypes><codeBody>aout = ain</codeBody><comments/></udo>';

    const instrumentReceipt = adapter.applyInsertion({
      key: { scope: 'user', libraryType: 'instrument', nodeId: 'instrument-1' },
      payloadXml: instrument.saveAsXML().toXml(),
      target: target('instrument', project.revision),
      mode: 'independent',
    });
    expect(instrumentReceipt).toMatchObject({ libraryType: 'instrument', projectRevision: 5 });
    expect(project.data.getArrangement().getArrangement()[0]?.instr).not.toBe(instrument);

    const udoReceipt = adapter.applyInsertion({
      key: { scope: 'user', libraryType: 'udo', nodeId: 'udo-1' },
      payloadXml: udoXml,
      target: target('udo', project.revision),
      mode: 'independent',
    });
    expect(udoReceipt).toMatchObject({ libraryType: 'udo', projectRevision: 6 });

    const reopened = await BlueData.loadFromString(project.data.saveToString());
    expect(
      reopened.getArrangement().getInstrumentById(instrumentReceipt.insertedIdentity)?.getName(),
    ).toBe('Imported Pad');
    expect(
      reopened
        .getOpcodeList()
        .getOpcodes()
        .map((udo) => udo.getName()),
    ).toContain('importedFx');
  });

  it('instantiates a library BlueX7 with disjoint ids that remain stable on reopen', async () => {
    const project = activeProject();
    const adapter = new UnifiedLibraryProjectAdapter(project.provider);
    const source = new BlueX7();
    source.setName('Library BlueX7');
    const sourceParameter = source
      .getParameters()
      .find((parameter) => parameter.getName() === 'lfo.speed')!;
    sourceParameter.setAutomationEnabled(true);
    sourceParameter.setCurve(AutomationCurve.STEP);
    sourceParameter.setPoints([
      { time: 0, value: 12 },
      { time: 3, value: 88 },
    ]);
    const sourceIds = new Set(source.getParameters().map((parameter) => parameter.getUniqueId()));

    const receipt = adapter.applyInsertion({
      key: { scope: 'user', libraryType: 'instrument', nodeId: 'blue-x7-library' },
      payloadXml: source.saveAsXML().toXml(),
      target: target('instrument', project.revision),
      mode: 'independent',
    });
    const inserted = project.data
      .getArrangement()
      .getInstrumentById(receipt.insertedIdentity) as BlueX7;
    const insertedIds = inserted.getParameters().map((parameter) => parameter.getUniqueId());
    expect(inserted).toBeInstanceOf(BlueX7);
    expect(insertedIds.every((id) => !sourceIds.has(id))).toBe(true);
    const insertedParameter = inserted
      .getParameters()
      .find((parameter) => parameter.getName() === 'lfo.speed')!;
    expect(insertedParameter).not.toBe(sourceParameter);
    expect(insertedParameter.isAutomationEnabled()).toBe(true);
    expect(insertedParameter.getCurve()).toBe(AutomationCurve.STEP);
    expect(insertedParameter.getPoints()).toEqual(sourceParameter.getPoints());

    insertedParameter.setPoints([{ time: 1, value: 50 }]);
    expect(sourceParameter.getPoints()).toEqual([
      { time: 0, value: 12 },
      { time: 3, value: 88 },
    ]);

    const reopened = await BlueData.loadFromString(project.data.saveToString());
    const reopenedInstrument = reopened
      .getArrangement()
      .getInstrumentById(receipt.insertedIdentity) as BlueX7;
    expect(reopenedInstrument.getParameters().map((parameter) => parameter.getUniqueId())).toEqual(
      insertedIds,
    );
  });

  it('inserts at exact Orchestra/UDO positions without replacing same-name entries', () => {
    const project = activeProject();
    const adapter = new UnifiedLibraryProjectAdapter(project.provider);
    const first = new GenericInstrument();
    first.setName('First');
    project.data.getArrangement().addInstrument(first, '1');
    const last = new GenericInstrument();
    last.setName('Last');
    project.data.getArrangement().addInstrument(last, '3');
    const middle = new GenericInstrument();
    middle.setName('Middle');
    adapter.applyInsertion({
      key: { scope: 'user', libraryType: 'instrument', nodeId: 'middle' },
      payloadXml: middle.saveAsXML().toXml(),
      target: { ...target('instrument', project.revision), insertIndex: 1 },
      mode: 'independent',
    });
    expect(
      project.data
        .getArrangement()
        .getArrangement()
        .map((entry) => entry.instr?.getName()),
    ).toEqual(['First', 'Middle', 'Last']);
    expect(
      project.data
        .getArrangement()
        .getArrangement()
        .map((entry) => entry.arrangementId),
    ).toEqual(['1', '2', '3']);

    const existing = new OpcodeDefinition();
    existing.setName('sameName');
    project.data.getOpcodeList().addOpcode(existing);
    const duplicateNameXml =
      '<udo><style>CLASSIC</style><opcodeName>sameName</opcodeName><outTypes>a</outTypes><inTypes>a</inTypes><codeBody>aout = ain</codeBody><comments/></udo>';
    adapter.applyInsertion({
      key: { scope: 'user', libraryType: 'udo', nodeId: 'same-name' },
      payloadXml: duplicateNameXml,
      target: { ...target('udo', project.revision), insertIndex: 0 },
      mode: 'independent',
    });
    expect(
      project.data
        .getOpcodeList()
        .getOpcodes()
        .map((udo) => udo.getName()),
    ).toEqual(['sameName', 'sameName']);
  });

  it('inserts, lists, persists, and deletes UDOs in a specific Instrument UDO list', async () => {
    const project = activeProject();
    const instrument = new GenericInstrument();
    instrument.setName('Embedded Host');
    project.data.getArrangement().addInstrument(instrument, '7');
    const adapter = new UnifiedLibraryProjectAdapter(project.provider);
    const payloadXml =
      '<udo><style>MODERN</style><opcodeName>embeddedTone</opcodeName><outTypes>a</outTypes><inputArguments>ain:a</inputArguments><codeBody>return ain</codeBody><comments/></udo>';

    expect(
      adapter.validateTransferTarget(
        {
          kind: 'projectUdo',
          projectSessionId: 11,
          projectRevision: project.revision,
          instrumentAssignmentId: '7',
          insertIndex: 0,
        },
        'udo',
      ),
    ).toBeNull();

    adapter.applyInsertion({
      key: { scope: 'user', libraryType: 'udo', nodeId: 'embedded-udo' },
      payloadXml,
      target: {
        ...target('udo', project.revision),
        instrumentAssignmentId: '7',
        insertIndex: 0,
      },
      mode: 'independent',
    });

    expect(
      instrument
        .getOpcodeList()
        .getOpcodes()
        .map((udo) => udo.getName()),
    ).toEqual(['embeddedTone']);
    const embeddedNode = adapter
      .list('udo')
      .find(
        (item) =>
          item.key.scope !== 'user' &&
          item.key.locator.kind === 'udo' &&
          item.key.locator.instrumentAssignmentId === '7',
      );
    expect(embeddedNode).toMatchObject({ displayName: 'embeddedTone' });

    const reopened = await BlueData.loadFromString(project.data.saveToString());
    const reopenedInstrument = reopened.getArrangement().getInstrumentById('7');
    expect(reopenedInstrument).toBeInstanceOf(GenericInstrument);
    expect((reopenedInstrument as GenericInstrument).getOpcodeList().getOpcode(0)?.getName()).toBe(
      'embeddedTone',
    );

    const deletion = adapter.previewDelete(embeddedNode!.key);
    adapter.deleteProjectItem(embeddedNode!.key, deletion.confirmationToken);
    expect(instrument.getOpcodeList().size()).toBe(0);
  });

  it('inserts independent and explicitly shared SoundObject copies at an exact score target', () => {
    const project = activeProject();
    const adapter = new UnifiedLibraryProjectAdapter(project.provider);
    const snapshot = createProjectEditorSnapshot(project.data, null, 11);
    if (!snapshot.score) throw new Error('Expected score snapshot');
    const group = snapshot.score.layerGroups[0]!;
    const location = {
      rootGroupId: group.groupId,
      containerPath: [],
      layerId: group.layers[0]!.layerId,
      startTime: 8,
    };
    const independent = new GenericScore();
    independent.setName('Independent');

    adapter.applyInsertion({
      key: { scope: 'user', libraryType: 'soundObject', nodeId: 'sound-1' },
      payloadXml: independent.saveAsXML().toXml(),
      target: { ...target('soundObject', project.revision), location },
      mode: 'independent',
    });

    const sharedKey = adapter.list('soundObject')[0]!.key;
    adapter.applyInsertion({
      key: sharedKey,
      target: { ...target('soundObject', project.revision), location },
      mode: 'sharedInstance',
    });

    const scoreObjects = (project.data.getScore()[0] as PolyObject)[0]!;
    expect(scoreObjects).toHaveLength(2);
    expect(scoreObjects[0]?.getName()).toBe('Independent');
    expect(scoreObjects[0]?.getStartTime().getValue()).toBe(8);
    expect(scoreObjects[1]?.constructor.name).toBe('Instance');
  });

  it('pastes a shared-buffer BlueSynthBuilder into the Score as an independent Machine', () => {
    const project = activeProject();
    const adapter = new UnifiedLibraryProjectAdapter(project.provider);
    const snapshot = createProjectEditorSnapshot(project.data, null, 11);
    const group = snapshot.score!.layerGroups[0]!;
    const location = {
      rootGroupId: group.groupId,
      containerPath: [],
      layerId: group.layers[0]!.layerId,
      startTime: 6,
    };
    const builder = new BlueSynthBuilder();
    builder.setName('Buffer BSB');
    builder.setComment('embedded comment');
    const knob = new BSBKnob();
    knob.id = 'amp-knob';
    knob.objectName = 'amp';
    knob.value = 0.5;
    knob.automationAllowed = true;
    builder.getGraphicInterface().getRootGroup().addChild(knob);
    const sourceParameter = builder.getParameters()[0]!;
    sourceParameter.setAutomationEnabled(true);
    sourceParameter.setPoints([
      { time: 0, value: 0.25 },
      { time: 1, value: 0.75 },
    ]);

    expect(
      adapter.validateTransferTarget(
        {
          kind: 'scoreBsbSound',
          projectSessionId: 11,
          projectRevision: project.revision,
          location,
          timeContextRevision: String(project.revision),
        },
        'instrument',
      ),
    ).toBeNull();

    adapter.applyInsertion({
      key: { scope: 'user', libraryType: 'instrument', nodeId: 'bsb-buffer' },
      payloadXml: builder.saveAsXML().toXml(),
      target: {
        ...target('instrument', project.revision),
        destinationKind: 'scoreBsbSound',
        location,
      },
      mode: 'independent',
    });

    const pasted = (project.data.getScore()[0] as PolyObject)[0]![0];
    expect(pasted).toBeInstanceOf(Machine);
    expect(pasted?.getStartTime().getValue()).toBe(6);
    expect((pasted as Machine).getOutputMode()).toBe('AUDIO');
    expect(pasted?.getName()).toBe('Machine');
    const pastedBuilder = (pasted as Machine).getBlueSynthBuilder();
    expect(pastedBuilder).not.toBe(builder);
    expect((pasted as Machine).getComment()).toBe('embedded comment');
    const pastedParameter = pastedBuilder.getParameters()[0]!;
    expect(pastedParameter.isAutomationEnabled()).toBe(false);
    expect(pastedParameter.getPoints()).toEqual([
      { time: 0, value: 0.5 },
      { time: 1, value: 0.5 },
    ]);
    expect(sourceParameter.isAutomationEnabled()).toBe(true);
    expect(sourceParameter.getPoints()[1]?.value).toBe(0.75);
  });

  it('rejects Paste BSB As Machine for a non-BSB instrument', () => {
    const project = activeProject();
    const adapter = new UnifiedLibraryProjectAdapter(project.provider);
    const snapshot = createProjectEditorSnapshot(project.data, null, 11);
    const group = snapshot.score!.layerGroups[0]!;
    const source = new GenericInstrument();

    expect(() =>
      adapter.applyInsertion({
        key: { scope: 'user', libraryType: 'instrument', nodeId: 'generic-buffer' },
        payloadXml: source.saveAsXML().toXml(),
        target: {
          ...target('instrument', project.revision),
          destinationKind: 'scoreBsbSound',
          location: {
            rootGroupId: group.groupId,
            containerPath: [],
            layerId: group.layers[0]!.layerId,
            startTime: 0,
          },
        },
        mode: 'independent',
      }),
    ).toThrow(/requires a BlueSynthBuilder/i);
    expect((project.data.getScore()[0] as PolyObject)[0]).toHaveLength(0);
  });

  it('rejects Paste BSB As Machine for a stale or incompatible Score target', () => {
    const project = activeProject();
    const adapter = new UnifiedLibraryProjectAdapter(project.provider);
    const snapshot = createProjectEditorSnapshot(project.data, null, 11);
    const group = snapshot.score!.layerGroups[0]!;
    const baseTarget = {
      kind: 'scoreBsbSound' as const,
      projectSessionId: 11,
      location: {
        rootGroupId: group.groupId,
        containerPath: [],
        layerId: group.layers[0]!.layerId,
        startTime: 0,
      },
      timeContextRevision: String(project.revision),
    };

    expect(
      adapter.validateTransferTarget(
        {
          ...baseTarget,
          projectRevision: project.revision - 1,
        },
        'instrument',
      ),
    ).toMatch(/destination changed|choose it again/i);
    expect(
      adapter.validateTransferTarget(
        {
          ...baseTarget,
          projectRevision: project.revision,
          location: { ...baseTarget.location, layerId: 'missing-layer' },
        },
        'instrument',
      ),
    ).toMatch(/layer|target|location/i);
  });

  it('adds a user SoundObject to the project SoundObject Library', () => {
    const project = activeProject();
    const adapter = new UnifiedLibraryProjectAdapter(project.provider);
    const source = new GenericScore();
    source.setName('Project Clip');
    const before = project.data.getSoundObjectLibrary().size();

    const receipt = adapter.applyInsertion({
      key: { scope: 'user', libraryType: 'soundObject', nodeId: 'sound-project-copy' },
      payloadXml: source.saveAsXML().toXml(),
      target: {
        ...target('soundObject', project.revision),
        destinationKind: 'projectSoundObjectLibrary',
      },
      mode: 'independent',
    });

    expect(receipt.libraryType).toBe('soundObject');
    expect(project.data.getSoundObjectLibrary().size()).toBe(before + 1);
    expect(
      project.data.getSoundObjectLibrary().getObjectById(receipt.insertedIdentity)?.getName(),
    ).toBe('Project Clip');
  });

  it('resolves a stable nested Score path and rejects changed paths or time contexts', () => {
    const project = activeProject();
    const nested = new PolyObject(true);
    nested.setName('Nested');
    if (nested.length === 0) nested.newLayerAt(0);
    project.group[0]!.push(nested);
    const adapter = new UnifiedLibraryProjectAdapter(project.provider);
    const snapshot = createProjectEditorSnapshot(project.data, null, 11);
    const rootGroup = snapshot.score?.layerGroups.find((candidate) => candidate.name === 'Root');
    const containerItem = rootGroup?.layers[0]?.items.find(
      (candidate) => candidate.name === 'Nested',
    );
    if (!rootGroup || !containerItem?.editorTarget?.location)
      throw new Error('Expected nested Score fixture');
    const nestedSnapshot = createNestedPolyObjectSnapshot(
      project.data,
      containerItem.editorTarget.location,
    );
    if (!nestedSnapshot) throw new Error('Expected nested snapshot');
    const location = {
      rootGroupId: rootGroup.groupId,
      containerPath: [
        { layerId: rootGroup.layers[0]!.layerId, objectIdentity: containerItem.objectId },
      ],
      layerId: nestedSnapshot.layers[0]!.layerId,
      startTime: 3,
    };
    const source = new GenericScore();
    source.setName('Nested child');
    adapter.applyInsertion({
      key: { scope: 'user', libraryType: 'soundObject', nodeId: 'nested-child' },
      payloadXml: source.saveAsXML().toXml(),
      target: { ...target('soundObject', project.revision), location },
      mode: 'independent',
    });
    expect(Array.from(nested[0]!, (object) => object.getName())).toEqual(['Nested child']);

    expect(
      adapter.validateTransferTarget(
        {
          kind: 'score',
          projectSessionId: 11,
          projectRevision: project.revision,
          location: { ...location, layerId: 'removed-layer' },
          timeContextRevision: String(project.revision),
        },
        'soundObject',
      ),
    ).toMatch(/path|layer/i);
    expect(
      adapter.validateTransferTarget(
        {
          kind: 'score',
          projectSessionId: 11,
          projectRevision: project.revision,
          location,
          timeContextRevision: String(project.revision - 1),
        },
        'soundObject',
      ),
    ).toMatch(/time context/i);
  });

  it('inserts an independent enabled Effect at the exact mixer chain position', () => {
    const project = activeProject();
    const channel = new Channel();
    channel.setName('Lead');
    channel.setAssociation('1');
    const existing = new Effect();
    existing.setName('Existing');
    channel.getPreEffects().push(existing);
    project.data.getMixer().getChannels().push(channel);

    const effect = new Effect();
    effect.setName('Library Delay');
    effect.setEnabled(false);
    effect.setCode('aout = ain * 0.5');

    const adapter = new UnifiedLibraryProjectAdapter(project.provider);
    const receipt = adapter.applyInsertion({
      key: { scope: 'user', libraryType: 'effect', nodeId: 'effect-1' },
      payloadXml: effect.saveAsXML().toXml(),
      target: {
        ...target('effect', project.revision),
        channelId: '1',
        chain: 'pre',
        insertIndex: 0,
      },
      mode: 'independent',
    });

    expect(receipt).toMatchObject({ libraryType: 'effect', projectRevision: 5 });
    expect(channel.getPreEffects()).toHaveLength(2);
    expect(channel.getPreEffects()[0]).not.toBe(effect);
    expect((channel.getPreEffects()[0] as Effect).getName()).toBe('Library Delay');
    expect((channel.getPreEffects()[0] as Effect).isEnabled()).toBe(true);
    expect((channel.getPreEffects()[1] as Effect).getName()).toBe('Existing');
  });

  it('resolves a subchannel Effect target by its editor identity', () => {
    const project = activeProject();
    const subChannel = new Channel();
    subChannel.setName('Reverb Bus');
    subChannel.setAssociation('');
    project.data.getMixer().getSubChannels().push(subChannel);
    const channelId = createMixerSnapshot(project.data.getMixer()).subChannels[0]!.id;
    const effect = new Effect();
    effect.setName('Library Reverb');
    const adapter = new UnifiedLibraryProjectAdapter(project.provider);

    expect(
      adapter.validateTransferTarget(
        {
          kind: 'effectChain',
          projectSessionId: 11,
          projectRevision: project.revision,
          channelId,
          chain: 'pre',
          insertIndex: 0,
          chainRevision: '',
        },
        'effect',
      ),
    ).toBeNull();
    adapter.applyInsertion({
      key: { scope: 'user', libraryType: 'effect', nodeId: 'effect-1' },
      payloadXml: effect.saveAsXML().toXml(),
      target: {
        ...target('effect', project.revision),
        channelId,
        chain: 'pre',
        insertIndex: 0,
      },
      mode: 'independent',
    });

    expect(subChannel.getPreEffects()).toHaveLength(1);
    const replacement = new Channel();
    replacement.setName('Reverb Bus');
    project.data.getMixer().getSubChannels().splice(0, 1, replacement);
    expect(
      adapter.validateTransferTarget(
        {
          kind: 'effectChain',
          projectSessionId: 11,
          projectRevision: project.revision,
          channelId,
          chain: 'post',
          insertIndex: 0,
          chainRevision: '',
        },
        'effect',
      ),
    ).toMatch(/mixer channel changed/i);
    expect(replacement.getPostEffects()).toHaveLength(0);
    expect((subChannel.getPreEffects()[0] as Effect).getName()).toBe('Library Reverb');
  });

  it('lists project Effects with stable locators and copies one between chains', () => {
    const project = activeProject();
    const channel = new Channel();
    channel.setName('Lead');
    channel.setAssociation('1');
    const effect = new Effect();
    effect.setName('Project Delay');
    channel.getPreEffects().push(effect);
    project.data.getMixer().getChannels().push(channel);
    const adapter = new UnifiedLibraryProjectAdapter(project.provider);
    const source = adapter.list('effect')[0]!;
    expect(source).toMatchObject({
      libraryType: 'effect',
      scope: 'projectOwned',
      key: { locator: { kind: 'effect', chain: 'pre' } },
    });
    const snapshot = createMixerSnapshot(project.data.getMixer()).channels[0]!;

    const receipt = adapter.applyInsertion({
      key: source.key,
      target: {
        ...target('effect', project.revision),
        channelId: snapshot.id,
        chain: 'post',
        insertIndex: 0,
      },
      mode: 'independent',
    });

    expect(receipt.libraryType).toBe('effect');
    expect(channel.getPreEffects()).toHaveLength(1);
    expect(channel.getPostEffects()).toHaveLength(1);
    expect((channel.getPostEffects()[0] as Effect).getName()).toBe('Project Delay');
    expect(channel.getPostEffects()[0]).not.toBe(effect);
  });

  it('keeps a descending Java envelope and its diagnostic on project Effect insertion', () => {
    const project = activeProject();
    const channel = new Channel();
    channel.setName('Lead');
    channel.setAssociation('1');
    const loaded = readResourceXml(
      'effect',
      '<effect><name>Fall</name><graphicInterface>' +
        '<bsbObject type="blue.orchestra.blueSynthBuilder.BSBLineObject" uniqueId="env">' +
        '<objectName>curve</objectName><lines><line version="2" name="env" min="0" max="1">' +
        '<linePoint x="0.75" y="1"/><linePoint x="0.5" y="0"/>' +
        '</line></lines></bsbObject></graphicInterface></effect>',
      { kind: 'effect', label: 'Original' },
    );
    if (!loaded.ok) throw new Error(JSON.stringify(loaded.diagnostics));
    const effect = loaded.value as Effect;
    const before = effect.saveAsXML().toXml();
    channel.getPreEffects().push(effect);
    project.data.getMixer().getChannels().push(channel);
    const adapter = new UnifiedLibraryProjectAdapter(project.provider);
    const source = adapter.list('effect')[0]!;
    const receipt = adapter.applyInsertion({
      key: source.key,
      target: {
        ...target('effect', project.revision),
        channelId: createMixerSnapshot(project.data.getMixer()).channels[0]!.id,
        chain: 'post',
        insertIndex: 0,
      },
      mode: 'independent',
    });
    expect(receipt.diagnostics).toEqual([
      expect.objectContaining({ code: 'BSB-LINE-ORDER', severity: 'warning' }),
    ]);
    expect(effect.saveAsXML().toXml()).toBe(before);
    const copy = channel.getPostEffects()[0] as Effect;
    expect(copy).not.toBe(effect);
    expect(copy.saveAsXML().toXml()).toMatch(
      /<linePoint x="0\.75" y="1"\/>\s*<linePoint x="0\.5" y="0"\/>/,
    );
  });

  it('rejects a changed Effect chain boundary before mutation', () => {
    const project = activeProject();
    const channel = new Channel();
    channel.setAssociation('lead');
    const existing = new Effect();
    channel.getPreEffects().push(existing);
    project.data.getMixer().getChannels().push(channel);
    const adapter = new UnifiedLibraryProjectAdapter(project.provider);
    const channelSnapshot = createMixerSnapshot(project.data.getMixer()).channels[0]!;
    const exactTarget = {
      kind: 'effectChain' as const,
      projectSessionId: 11,
      projectRevision: project.revision,
      channelId: channelSnapshot.id,
      chain: 'pre' as const,
      insertIndex: 1,
      chainRevision: channelSnapshot.preChain.map((entry) => entry.entryId).join(':'),
    };
    expect(adapter.validateTransferTarget(exactTarget, 'effect')).toBeNull();
    channel.getPreEffects().push(new Effect());
    expect(adapter.validateTransferTarget(exactTarget, 'effect')).toMatch(/chain changed/i);
    expect(project.commit).not.toHaveBeenCalled();
  });

  it('rejects stale sessions and target revisions with zero mutation', () => {
    const project = activeProject();
    const adapter = new UnifiedLibraryProjectAdapter(project.provider);
    const key: LibraryItemKey = {
      scope: 'user',
      libraryType: 'instrument',
      nodeId: 'instrument-1',
    };
    expect(() =>
      adapter.applyInsertion({
        key,
        payloadXml: new GenericInstrument().saveAsXML().toXml(),
        target: target('instrument', project.revision, 99),
        mode: 'independent',
      }),
    ).toThrow(/stale project session/i);
    expect(() =>
      adapter.applyInsertion({
        key,
        payloadXml: new GenericInstrument().saveAsXML().toXml(),
        target: target('instrument', project.revision - 1),
        mode: 'independent',
      }),
    ).toThrow(/stale target/i);
    expect(project.data.getArrangement().size()).toBe(0);
    expect(project.commit).not.toHaveBeenCalled();
  });

  it('copies Blue Live SoundObjects through the shared Library buffer target', () => {
    const project = activeProject();
    const adapter = new UnifiedLibraryProjectAdapter(project.provider);
    const source = new GenericScore();
    source.setName('Library Phrase');
    const exactTarget = {
      kind: 'blueLive' as const,
      projectSessionId: 11,
      projectRevision: project.revision,
      liveCell: { column: 0, row: 0, expectedLiveObjectId: null },
    };
    expect(adapter.validateTransferTarget(exactTarget, 'soundObject')).toBeNull();

    const receipt = adapter.applyInsertion({
      key: { scope: 'user', libraryType: 'soundObject', nodeId: 'phrase' },
      payloadXml: source.saveAsXML().toXml(),
      target: {
        ...target('soundObject', project.revision),
        destinationKind: 'blueLive',
        liveCell: exactTarget.liveCell,
      },
      mode: 'independent',
    });
    const liveObject = project.data.getLiveData().getLiveObjectBins().getLiveObject(0, 0);
    expect(receipt.insertedIdentity).toBe(liveObject?.getUniqueId());
    expect(liveObject?.getSoundObject()?.getName()).toBe('Library Phrase');
    expect(liveObject?.getSoundObject()).not.toBe(source);

    expect(
      adapter.getBlueLiveSoundObjectSource({
        projectSessionId: 11,
        projectRevision: project.revision,
        liveObjectId: liveObject!.getUniqueId(),
      }),
    ).toMatchObject({ displayName: 'Library Phrase', objectType: 'GenericScore' });

    const replacement = new LiveObject();
    project.data.getLiveData().getLiveObjectBins().setLiveObject(0, 0, replacement);
    expect(
      adapter.validateTransferTarget(
        {
          ...exactTarget,
          projectRevision: project.revision,
          liveCell: { ...exactTarget.liveCell, expectedLiveObjectId: liveObject!.getUniqueId() },
        },
        'soundObject',
      ),
    ).toMatch(/changed/i);

    const bins = project.data.getLiveData().getLiveObjectBins();
    const expectedColumns = bins.getColumnCount();
    const expectedRows = bins.getRowCount();
    bins.insertColumn(0);
    expect(
      adapter.validateTransferTarget(
        {
          ...exactTarget,
          projectRevision: project.revision,
          liveCell: {
            column: 0,
            row: 0,
            expectedLiveObjectId: null,
            expectedColumns,
            expectedRows,
          },
        },
        'soundObject',
      ),
    ).toMatch(/changed/i);
    expect(() =>
      adapter.applyInsertion({
        key: { scope: 'user', libraryType: 'soundObject', nodeId: 'phrase' },
        payloadXml: source.saveAsXML().toXml(),
        target: {
          ...target('soundObject', project.revision),
          destinationKind: 'blueLive',
          liveCell: {
            column: 0,
            row: 0,
            expectedLiveObjectId: null,
            expectedColumns,
            expectedRows,
          },
        },
        mode: 'independent',
      }),
    ).toThrow(/changed/i);
  });

  it.each(['AUDIO', 'BOTH'] as const)(
    'inserts a %s Machine into Live as an independent copy in one commit',
    (mode) => {
      const project = activeProject();
      const adapter = new UnifiedLibraryProjectAdapter(project.provider);
      const machine = new Machine();
      machine.setOutputMode(mode);
      adapter.applyInsertion({
        key: { scope: 'user', libraryType: 'soundObject', nodeId: 'machine' },
        payloadXml: machine.saveAsXML().toXml(),
        target: {
          ...target('soundObject', project.revision),
          destinationKind: 'blueLive',
          liveCell: { column: 0, row: 0, expectedLiveObjectId: null },
        },
        mode: 'independent',
      });
      expect(project.commit).toHaveBeenCalledOnce();
      const copy = project.data
        .getLiveData()
        .getLiveObjectBins()
        .getLiveObject(0, 0)
        ?.getSoundObject();
      expect(copy).not.toBe(machine);
      expect(copy).toBeInstanceOf(Machine);
      expect((copy as Machine).getOutputMode()).toBe(mode);
    },
  );
});
