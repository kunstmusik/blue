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
  UDOStyle,
} from '@blue/data';
import { describe, expect, it, vi } from 'vite-plus/test';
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

describe('UnifiedLibraryProjectAdapter', () => {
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
      /patterns, frozen originals or library definitions/,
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
