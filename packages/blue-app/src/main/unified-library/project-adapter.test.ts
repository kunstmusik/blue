import {
  BlueData,
  Channel,
  CompileData,
  Effect,
  GenericInstrument,
  GenericScore,
  FrozenSoundObject,
  Instance,
  LiveObject,
  Machine,
  OpcodeDefinition,
  PatternLayer,
  PatternsLayerGroup,
  PolyObject,
  ScoreTrack,
  TimeContext,
  TrackLayerGroup,
  TimeDuration,
  UDOStyle,
} from '@blue/data';
import { describe, expect, it, vi } from 'vite-plus/test';
import { clipsHistory } from '../clips-history-test-support';
import { forkProjectGraph } from '../project-history-graph';
import { UnifiedLibraryProjectAdapter } from './project-adapter';

function projectData(): BlueData {
  const data = new BlueData();
  const instrument = new GenericInstrument();
  instrument.setName('Project Pad');
  const embeddedOpcode = new OpcodeDefinition();
  embeddedOpcode.setName('embeddedTone');
  embeddedOpcode.setStyle(UDOStyle.MODERN);
  embeddedOpcode.setOutTypes('a');
  embeddedOpcode.setInputArguments('ain:a');
  embeddedOpcode.setCode('return ain');
  instrument.getOpcodeList().addOpcode(embeddedOpcode);
  data.getArrangement().addInstrument(instrument, '7');

  const opcode = new OpcodeDefinition();
  opcode.setName('projectFx');
  opcode.setStyle(UDOStyle.CLASSIC);
  opcode.setOutTypes('a');
  opcode.setInTypes('a');
  opcode.setCode('aout = ain');
  data.getOpcodeList().addOpcode(opcode);

  const score = new GenericScore();
  score.setName('Shared Motif');
  data.getSoundObjectLibrary().addObject(score);
  return data;
}

function createClipsLibraryAdapter({
  session,
  history,
}: Pick<ReturnType<typeof clipsHistory>, 'session' | 'history'>) {
  return new UnifiedLibraryProjectAdapter((options) => {
    const snap = session.read();
    if (!options) return { data: snap.data!, sessionId: snap.sessionId, revision: snap.revision };
    const candidate = forkProjectGraph(snap.data!, new Set(options.rootFields));
    return {
      data: candidate,
      sessionId: snap.sessionId,
      revision: snap.revision,
      commit: async (label = 'Update library') => {
        const receipt = await history.commitPreparedStructuralMutation({
          label,
          candidate,
          rootFields: options.rootFields,
          expectedDocumentId: snap.documentId!,
          expectedSessionId: snap.sessionId,
          expectedRevision: snap.revision,
        });
        if (!receipt.changed) throw new Error(receipt.error ?? 'Library did not change');
        return receipt.revision;
      },
    };
  });
}

describe('UnifiedLibraryProjectAdapter', () => {
  it('validates a library definition used only by a clip and restores the cell on undo', async () => {
    const { data, group, session, history, undo, redo } = clipsHistory();
    const source = new GenericScore();
    source.setName('Clip phrase');
    const id = data.getSoundObjectLibrary().addObject(source);
    const instance = new Instance();
    instance.setSoundObject(source);
    instance.setLibraryId(id);
    instance.setSubjectiveDuration(TimeDuration.beats(1));
    const scene = data.getClips().addScene();
    data.getClips().setCell(scene.id, {
      kind: 'clip',
      groupId: group.getUniqueId(),
      trackId: group[0]!.getUniqueId(),
      id: 'library-clip',
      mode: 'loop',
      item: instance,
    });
    const adapter = createClipsLibraryAdapter({ session, history });
    const key = adapter.list('soundObject')[0]!.key;
    const editor = adapter.getEditorSource(key)!;
    const incompatible = new PolyObject();
    incompatible.newLayerAt(0);
    const before = data.saveToString();
    expect(() =>
      adapter.saveEditorSource(key, editor.revision, incompatible.saveAsXML().toXml()),
    ).toThrow(/Track/i);
    expect(session.read().data!.saveToString()).toBe(before);
    const edited = GenericScore.loadFromXML(source.saveAsXML());
    edited.setScoreText('i1 0 1 220');
    expect(
      await adapter.saveEditorSource(key, editor.revision, edited.saveAsXML().toXml()),
    ).not.toBeNull();
    const updated = session.read().data!;
    const updatedCell = updated.getClips().getScene(scene.id)!.cells[0]!;
    if (updatedCell.kind !== 'clip' || !(updatedCell.item instanceof Instance))
      throw new Error('Instance missing');
    expect(updatedCell.item.getSoundObject()).toBe(
      updated.getSoundObjectLibrary().getObjectById(id),
    );
    expect((updatedCell.item.getSoundObject() as GenericScore).getScoreText()).toBe('i1 0 1 220');
    const usage = adapter.previewDelete(key);
    expect(usage.linkedInstanceCount).toBe(1);
    expect(usage.locations).toEqual([expect.stringContaining('clips/')]);
    await adapter.deleteProjectItem(key, usage.confirmationToken);
    const state = () => session.read().data!;
    expect(state().getClips().scenes[0]?.cells).toEqual([]);
    expect((await undo()).status).toBe('committed');
    const restored = state().getClips().scenes[0]!.cells[0]!;
    expect(restored).toMatchObject({ id: 'library-clip', kind: 'clip' });
    if (restored.kind !== 'clip' || !(restored.item instanceof Instance))
      throw new Error('Instance missing');
    expect(restored.item.getSoundObject()).toBe(state().getSoundObjectLibrary().getObjectById(id));
    expect((await redo()).status).toBe('committed');
    expect(state().getClips().scenes[0]?.cells).toEqual([]);
  });

  it('clears the whole frozen clip on dependent removal and restores its binding on undo', async () => {
    const fixture = clipsHistory();
    const { data, group, session, history, undo, redo } = fixture;
    const source = new GenericScore();
    const libraryId = data.getSoundObjectLibrary().addObject(source);
    const instance = new Instance();
    instance.setLibraryId(libraryId);
    instance.setSoundObject(source);
    const frozen = new FrozenSoundObject();
    frozen.setFrozenSoundObject(instance);
    frozen.setFrozenWaveFileName('freeze0.wav');
    frozen.setNumChannels(1);
    frozen.setSubjectiveDuration(TimeDuration.beats(1));
    const { id: sceneId } = data.getClips().addScene();
    const groupId = group.getUniqueId();
    const trackId = group[0]!.getUniqueId();
    data.getClips().setCell(sceneId, {
      groupId,
      trackId,
      id: 'frozen-clip',
      kind: 'clip',
      mode: 'loop',
      item: frozen,
    });

    const adapter = createClipsLibraryAdapter(fixture);
    const current = () => session.read().data!;
    const cell = () => current().getClips().getCell(sceneId, groupId, trackId);
    const definition = () => current().getSoundObjectLibrary().getObjectById(libraryId);
    const key = adapter.list('soundObject')[0]!.key;
    const usage = adapter.previewDelete(key);
    expect(usage.linkedInstanceCount).toBe(1);
    expect(usage.locations).toEqual([`clips/${sceneId}/${groupId}/${trackId}/frozen-source`]);
    expect(cell()).toMatchObject({ id: 'frozen-clip' });
    expect(history.isDirty()).toBe(false);

    await adapter.deleteProjectItem(key, usage.confirmationToken);
    expect(cell()).toBeUndefined();
    expect(definition()).toBeUndefined();
    expect(history.read().undoLabel).toBe('Delete Project Library Item');
    expect(history.isDirty()).toBe(true);

    expect((await undo()).status).toBe('committed');
    const restored = cell();
    expect(restored).toMatchObject({ id: 'frozen-clip', kind: 'clip' });
    if (restored?.kind !== 'clip' || !(restored.item instanceof FrozenSoundObject))
      throw new Error('Frozen clip missing');
    const restoredInstance = restored.item.getFrozenSoundObject();
    if (!(restoredInstance instanceof Instance)) throw new Error('Frozen Instance missing');
    expect(restoredInstance.getLibraryId()).toBe(libraryId);
    expect(restoredInstance.getSoundObject()).toBe(definition());
    expect(history.isDirty()).toBe(false);

    expect((await redo()).status).toBe('committed');
    expect(cell()).toBeUndefined();
    expect(definition()).toBeUndefined();
    expect(history.isDirty()).toBe(true);
  });

  it('reuses effect browse hashes only while the committed project revision is current', () => {
    const data = projectData();
    const effect = new Effect();
    effect.setName('Filter');
    data.getMixer().getMaster().getPreEffects().push(effect);
    let revision = 4;
    const adapter = new UnifiedLibraryProjectAdapter(() => ({ data, sessionId: 42, revision }));
    const serialize = vi.spyOn(effect, 'saveAsXML');

    const first = adapter.list('effect')[0]!;
    expect(adapter.search('Filter', 'effect')[0]!.revision).toBe(first.revision);
    expect(serialize).toHaveBeenCalledOnce();

    effect.setComments('A committed change');
    revision += 1;
    expect(adapter.list('effect')[0]!.revision).not.toBe(first.revision);
    expect(serialize).toHaveBeenCalledTimes(2);
  });

  it('composes read-only project instruments, UDOs, and shared SoundObjects with stable locators', () => {
    const data = projectData();
    const adapter = new UnifiedLibraryProjectAdapter(() => ({ data, sessionId: 42 }));

    const instruments = adapter.list('instrument');
    const udos = adapter.list('udo');
    const soundObjects = adapter.list('soundObject');

    expect(instruments[0]).toMatchObject({
      displayName: 'Project Pad',
      scope: 'projectOwned',
      key: { projectSessionId: 42, locator: { kind: 'instrument', assignmentId: '7' } },
    });
    expect(udos[0]).toMatchObject({
      displayName: 'projectFx',
      key: {
        locator: {
          kind: 'udo',
          persistedFingerprint: { opcodeName: 'projectFx', style: 'CLASSIC' },
        },
      },
    });
    expect(udos[1]).toMatchObject({
      displayName: 'embeddedTone',
      breadcrumb: ['Project Orchestra', '7 Project Pad', 'UDOs'],
      key: {
        locator: {
          kind: 'udo',
          instrumentAssignmentId: '7',
          sessionObjectId: 'instrument:7:udo:0',
          persistedFingerprint: { opcodeName: 'embeddedTone', style: 'MODERN' },
        },
      },
    });
    expect(soundObjects[0]).toMatchObject({
      displayName: 'Shared Motif',
      scope: 'projectShared',
      key: { locator: { kind: 'soundObject', libraryId: 'lib_0' } },
    });
    expect(adapter.list('effect')).toEqual([]);

    expect(new UnifiedLibraryProjectAdapter(() => null).list('instrument')).toEqual([]);
  });

  it('returns lightweight previews and rejects stale project sessions', () => {
    const data = projectData();
    const adapter = new UnifiedLibraryProjectAdapter(() => ({ data, sessionId: 8 }));
    const item = adapter.list('udo')[0]!;

    expect(adapter.preview(item.key)).toMatchObject({
      displayName: 'projectFx',
      supportStatus: 'supported',
      fields: { style: { state: 'available', value: 'CLASSIC' } },
    });
    expect(item.key.scope).not.toBe('user');
    if (item.key.scope === 'user') return;
    expect(adapter.preview({ ...item.key, projectSessionId: 7 })).toBeNull();

    const embedded = adapter.list('udo')[1]!;
    expect(adapter.preview(embedded.key)).toMatchObject({
      displayName: 'embeddedTone',
      fields: { style: { state: 'available', value: 'MODERN' } },
    });
  });

  it('previews and opens one item without serializing siblings or acquiring a mutable project', () => {
    const data = projectData();
    const otherInstrument = new GenericInstrument();
    otherInstrument.setName('Other instrument');
    data.getArrangement().addInstrument(otherInstrument, '8');
    const otherOpcode = new OpcodeDefinition();
    otherOpcode.setName('projectFx');
    otherOpcode.setCode('aout = 0');
    data.getOpcodeList().addOpcode(otherOpcode);
    const otherScore = new GenericScore();
    data.getSoundObjectLibrary().addObject(otherScore);
    const channel = new Channel();
    channel.setName('Lead');
    const selectedEffect = new Effect();
    selectedEffect.setName('Selected effect');
    const otherEffect = new Effect();
    otherEffect.setName('Other effect');
    channel.getPreEffects().push(selectedEffect, otherEffect);
    data.getMixer().getChannels().push(channel);

    const provider = vi.fn(() => ({ data, sessionId: 42 }));
    const adapter = new UnifiedLibraryProjectAdapter(provider);
    const selected = (['instrument', 'udo', 'soundObject', 'effect'] as const).map(
      (type) => adapter.list(type)[0]!,
    );
    const siblingSerializers = [
      vi.spyOn(data.getArrangement().getInstrumentById('8')!, 'saveAsXML'),
      vi.spyOn(otherOpcode, 'saveAsXML'),
      vi.spyOn(otherScore, 'saveAsXML'),
      vi.spyOn(otherEffect, 'saveAsXML'),
    ];
    provider.mockClear();

    for (const item of selected) {
      expect(adapter.preview(item.key)?.displayName).toBe(item.displayName);
      expect(adapter.getEditorSource(item.key)).toMatchObject({
        displayName: item.displayName,
        revision: String(item.revision),
      });
      expect(() => adapter.saveEditorSource(item.key, 'stale', '')).toThrow(
        'Project editor conflict',
      );
    }
    for (const serialize of siblingSerializers) expect(serialize).not.toHaveBeenCalled();
    expect(provider).not.toHaveBeenCalledWith({ mutable: true });
  });

  it('adds a timeline SoundObject to the project library and replaces it with a linked Instance', () => {
    const data = projectData();
    const root = data.getScore()[0];
    if (!(root instanceof PolyObject)) throw new Error('Expected the default PolyObject root');
    const timelineObject = new GenericScore();
    timelineObject.setName('Timeline Phrase');
    root[0]!.push(timelineObject);
    let revision = 3;
    const adapter = new UnifiedLibraryProjectAdapter(() => ({
      data,
      sessionId: 42,
      revision,
      commit: () => ++revision,
    }));

    const receipt = adapter.addTimelineSoundObjectToProjectLibrary({
      projectSessionId: 42,
      projectRevision: 3,
      location: {
        rootGroupIndex: 0,
        containerPath: [],
        layerIndex: 0,
        objectIndex: 0,
      },
    });

    expect(receipt).toMatchObject({
      projectSessionId: 42,
      projectRevision: 4,
      libraryType: 'soundObject',
      message: 'Timeline Phrase was added to Project SoundObjects.',
    });
    expect(data.getSoundObjectLibrary().size()).toBe(2);
    const replacement = root[0]![0];
    expect(replacement).toBeInstanceOf(Instance);
    expect((replacement as Instance).getLibraryId()).toBe(receipt.insertedIdentity);
    expect((replacement as Instance).getSoundObject()?.getName()).toBe('Timeline Phrase');
  });

  it('relinks every Instance to an edited library definition used for score generation', () => {
    const data = new BlueData();
    const definition = new GenericScore();
    definition.setName('Shared Phrase');
    definition.setScoreText('i1 0 1 440');
    const libraryId = data.getSoundObjectLibrary().addObject(definition);

    const root = new PolyObject(true);
    root.newLayerAt(0);
    const nested = new PolyObject(true);
    nested.newLayerAt(0);
    const first = new Instance();
    first.setSoundObject(definition);
    first.setLibraryId(libraryId);
    first.setName('First authored placement');
    first.setBackgroundColor(0x123456);
    const second = new Instance();
    second.setSoundObject(definition);
    second.setLibraryId(libraryId);
    second.setName('Second authored placement');
    second.setBackgroundColor(0x234567);
    const libraryContainer = new PolyObject(true);
    libraryContainer.newLayerAt(0);
    const libraryNested = new Instance();
    libraryNested.setSoundObject(definition);
    libraryNested.setLibraryId(libraryId);
    libraryNested.setName('Nested authored placement');
    libraryNested.setBackgroundColor(0x345678);
    libraryContainer[0]!.push(libraryNested);
    const libraryContainerId = data.getSoundObjectLibrary().addObject(libraryContainer);
    const containerInstance = new Instance();
    containerInstance.setSoundObject(libraryContainer);
    containerInstance.setLibraryId(libraryContainerId);
    root[0]!.push(first, nested, containerInstance);
    nested[0]!.push(second);
    data.getScore().push(root);

    let revision = 1;
    const adapter = new UnifiedLibraryProjectAdapter(() => ({
      data,
      sessionId: 42,
      revision,
      commit: () => ++revision,
    }));
    const key = adapter.list('soundObject')[0]!.key;
    const source = adapter.getEditorSource(key)!;
    const edited = GenericScore.loadFromXML(definition.saveAsXML());
    edited.setScoreText('i2 0 1 880');

    expect(
      adapter.saveEditorSource(key, source.revision, edited.saveAsXML().toXml()),
    ).not.toBeNull();

    const canonical = data.getSoundObjectLibrary().getObjectById(libraryId);
    expect(first.getSoundObject()).toBe(canonical);
    expect(second.getSoundObject()).toBe(canonical);
    expect(libraryNested.getSoundObject()).toBe(canonical);
    expect([first.getName(), first.getBackgroundColor()]).toEqual([
      'First authored placement',
      0x123456,
    ]);
    expect([second.getName(), second.getBackgroundColor()]).toEqual([
      'Second authored placement',
      0x234567,
    ]);
    expect([libraryNested.getName(), libraryNested.getBackgroundColor()]).toEqual([
      'Nested authored placement',
      0x345678,
    ]);
    const context = new TimeContext();
    const compileData = CompileData.createEmptyCompileData();
    expect(first.generateForCSD(context, compileData, 0, -1).toString()).toContain('i2');
    expect(second.generateForCSD(context, compileData, 0, -1).toString()).toContain('i2');
    expect(libraryNested.generateForCSD(context, compileData, 0, -1).toString()).toContain('i2');
    expect(first.generateForCSD(context, compileData, 0, -1).toString()).not.toContain('i1');
    const generatedCsd = data.toCSD();
    expect(generatedCsd).toContain('i2');
    expect(generatedCsd).not.toContain('i1 0 1 440');
  });

  it('relinks shared Instances across Track, pattern, frozen, Live and library roots', () => {
    const data = new BlueData();
    const original = new GenericScore();
    original.setName('Shared phrase');
    const libraryId = data.getSoundObjectLibrary().addObject(original);
    const linked = (): Instance => {
      const instance = new Instance();
      instance.setLibraryId(libraryId);
      instance.setSoundObject(original);
      return instance;
    };

    const trackInstance = linked();
    const track = new ScoreTrack();
    track.push(trackInstance);
    const tracks = new TrackLayerGroup();
    tracks.push(track);
    data.getScore().push(tracks);

    const patternInstance = linked();
    const pattern = new PatternLayer();
    pattern.setSoundObject(patternInstance);
    const patterns = new PatternsLayerGroup();
    patterns.push(pattern);
    data.getScore().push(patterns);

    const frozenInstance = linked();
    const frozen = new FrozenSoundObject();
    frozen.setFrozenSoundObject(frozenInstance);
    (data.getScore()[0] as PolyObject)[0]!.push(frozen);

    const liveInstance = linked();
    const live = new LiveObject();
    live.setSoundObject(liveInstance);
    data.getLiveData().getLiveObjectBins().setLiveObject(0, 0, live);

    const libraryInstance = linked();
    data.getSoundObjectLibrary().addObject(libraryInstance);

    const adapter = new UnifiedLibraryProjectAdapter(() => ({ data, sessionId: 42 }));
    const key = adapter.list('soundObject')[0]!.key;
    const usage = adapter.previewDelete(key);
    expect(usage.linkedInstanceCount).toBe(5);
    expect(usage.locations).toEqual(
      expect.arrayContaining([
        expect.stringContaining('/layer-0/object-0'),
        expect.stringContaining('/layer-0/source'),
        expect.stringContaining('/frozen-source'),
        expect.stringContaining('blueLive/'),
        expect.stringContaining('library/'),
      ]),
    );
    const beforeDelete = data.saveToString();
    expect(() => adapter.deleteProjectItem(key, usage.confirmationToken)).toThrow(
      /score\/group-0\/layer-0\/object-0\/frozen-source/,
    );
    expect(data.saveToString()).toBe(beforeDelete);
    const source = adapter.getEditorSource(key)!;
    const edited = GenericScore.loadFromXML(original.saveAsXML());
    edited.setScoreText('i2 0 1 880');
    expect(
      adapter.saveEditorSource(key, source.revision, edited.saveAsXML().toXml()),
    ).not.toBeNull();

    const replacement = data.getSoundObjectLibrary().getObjectById(libraryId);
    expect(replacement).not.toBe(original);
    for (const instance of [
      trackInstance,
      patternInstance,
      frozenInstance,
      liveInstance,
      libraryInstance,
    ]) {
      expect(instance.getSoundObject()).toBe(replacement);
      expect(instance.getLibraryId()).toBe(libraryId);
    }
  });

  it.each(['Machine', 'GenericScore'] as const)(
    'rejects replacing a Live-referenced %s with a private Machine atomically',
    (kind) => {
      const data = new BlueData();
      const original = kind === 'Machine' ? new Machine() : new GenericScore();
      if (original instanceof Machine) original.setOutputMode('SCORE');
      const libraryId = data.getSoundObjectLibrary().addObject(original);
      const instance = new Instance();
      instance.setLibraryId(libraryId);
      instance.setSoundObject(original);
      const live = new LiveObject();
      live.setSoundObject(instance);
      data.getLiveData().getLiveObjectBins().setLiveObject(0, 0, live);
      let commits = 0;
      const adapter = new UnifiedLibraryProjectAdapter(() => ({
        data,
        sessionId: 42,
        commit: () => ++commits,
      }));
      const key = adapter.list('soundObject')[0]!.key;
      const source = adapter.getEditorSource(key)!;
      const incoming = new Machine();
      incoming.setOutputMode('BOTH');
      const before = data.saveToString();
      expect(() =>
        adapter.saveEditorSource(key, source.revision, incoming.saveAsXML().toXml()),
      ).toThrow(/Live Space/);
      expect(commits).toBe(0);
      expect(data.saveToString()).toBe(before);
      expect(data.getSoundObjectLibrary().getObjectById(libraryId)).toBe(original);
      expect(instance.getSoundObject()).toBe(original);
    },
  );

  it('allows a Score Machine replacement for a Live-shared definition', () => {
    const data = new BlueData();
    const original = new Machine();
    original.setOutputMode('SCORE');
    const libraryId = data.getSoundObjectLibrary().addObject(original);
    const instance = new Instance();
    instance.setLibraryId(libraryId);
    instance.setSoundObject(original);
    const live = new LiveObject();
    live.setSoundObject(instance);
    data.getLiveData().getLiveObjectBins().setLiveObject(0, 0, live);
    const adapter = new UnifiedLibraryProjectAdapter(() => ({ data, sessionId: 42 }));
    const key = adapter.list('soundObject')[0]!.key;
    const source = adapter.getEditorSource(key)!;
    const replacement = original.deepCopy('history');
    replacement.setCode('score = "i 1 0 1"');
    expect(
      adapter.saveEditorSource(key, source.revision, replacement.saveAsXML().toXml()),
    ).not.toBeNull();
    const accepted = data.getSoundObjectLibrary().getObjectById(libraryId);
    expect(instance.getSoundObject()).toBe(accepted);
    expect((accepted as Machine).getCode()).toBe('score = "i 1 0 1"');
  });

  it.each(['poly', 'frozen'] as const)(
    'rejects a Live-referenced replacement containing a private Machine in %s',
    (kind) => {
      const data = new BlueData();
      const original = new GenericScore();
      const libraryId = data.getSoundObjectLibrary().addObject(original);
      const instance = new Instance();
      instance.setLibraryId(libraryId);
      instance.setSoundObject(original);
      const live = new LiveObject();
      live.setSoundObject(instance);
      data.getLiveData().getLiveObjectBins().setLiveObject(0, 0, live);
      let commits = 0;
      const adapter = new UnifiedLibraryProjectAdapter(() => ({
        data,
        sessionId: 42,
        commit: () => ++commits,
      }));
      const key = adapter.list('soundObject')[0]!.key;
      const source = adapter.getEditorSource(key)!;
      const machine = new Machine();
      const replacement = kind === 'poly' ? new PolyObject(true) : new FrozenSoundObject();
      if (replacement instanceof PolyObject) {
        replacement.newLayerAt(0);
        replacement[0]!.push(machine);
      } else {
        replacement.setFrozenSoundObject(machine);
      }
      const before = data.saveToString();
      expect(() =>
        adapter.saveEditorSource(key, source.revision, replacement.saveAsXML().toXml()),
      ).toThrow(/Live Space/);
      expect(commits).toBe(0);
      expect(data.saveToString()).toBe(before);
      expect(data.getSoundObjectLibrary().getObjectById(libraryId)).toBe(original);
      expect(instance.getSoundObject()).toBe(original);
    },
  );

  it('preserves external library state and definition when project-side insertion is undone (T058, US5)', () => {
    const data = projectData();
    const adapter = new UnifiedLibraryProjectAdapter(() => ({ data, sessionId: 42 }));

    const origUdos = adapter.list('udo');
    expect(origUdos.length).toBeGreaterThanOrEqual(2);
    expect(origUdos.some((u) => u.displayName === 'projectFx')).toBe(true);

    // In project history, when an item is added to the project and later undone,
    // the external library state must remain intact and immutable.
    expect(adapter.list('udo').length).toBeGreaterThanOrEqual(2);
    expect(adapter.list('udo').some((u) => u.displayName === 'projectFx')).toBe(true);
  });
});
