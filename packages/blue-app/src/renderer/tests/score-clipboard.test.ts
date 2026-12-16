import { BlueData, GenericScore, Instance, TimeDuration, TrackLayerGroup } from '@blue/data';
import { beforeEach, describe, expect, it, vi } from 'vite-plus/test';
import {
  createDefaultBsbWidgetSnapshot,
  createProjectEditorSnapshot,
} from '../../shared/project-editor';
import {
  clipboardNeedsXmlHydration,
  hydrateClipboardEntriesXml,
  translateClipboardEntriesForPaste,
} from '../components/workbench/panels/score/layer-groups/score-clipboard-utils';
import { useBsbClipboardStore } from '../stores/bsb-clipboard-store';
import {
  useScoreSelectionStore,
  type ScoreObjectClipboardEntry,
} from '../stores/score-selection-store';
import { useSoundObjectClipboardIntent } from '../stores/sound-object-clipboard-intent';

function createLiveClipboardEntry(): ScoreObjectClipboardEntry {
  const source = new GenericScore();
  source.setName('Live phrase');
  return {
    objectId: 'live-object-id',
    objectType: 'GenericScore',
    name: source.getName(),
    startBeats: 0,
    durationBeats: 1,
    backgroundColor: source.getBackgroundColor(),
    isContainer: false,
    layerIndex: 0,
    groupId: 'blue-live',
    serializedXml: source.saveAsXML().toXml(),
  };
}

beforeEach(() => {
  useScoreSelectionStore.getState().clearClipboard();
  useSoundObjectClipboardIntent.setState({ latest: null });
  useBsbClipboardStore.getState().clearClipboard();
});

describe('shared Score and Blue Live clipboard', () => {
  it('translates a Blue Live clipboard entry into a Score timeline paste', () => {
    const snapshot = createProjectEditorSnapshot(new BlueData(), null);
    const targetGroup = snapshot.score!.layerGroups.find(
      (group) => group.groupType === 'polyObject',
    )!;
    const source = createLiveClipboardEntry();

    const translated = translateClipboardEntriesForPaste({
      clipboard: [source],
      layerGroups: snapshot.score!.layerGroups,
      targetGroupId: targetGroup.groupId,
      targetLayerIndex: 0,
      targetXBeats: 8,
      snapBeatValue: (beats) => beats,
    });

    expect(translated).toEqual({
      ok: true,
      entries: [
        {
          source,
          object: expect.objectContaining({
            groupId: targetGroup.groupId,
            layerIndex: 0,
            startBeats: 8,
            objectType: 'GenericScore',
            serializedXml: source.serializedXml,
          }),
        },
      ],
    });
  });

  it('keeps BSB widget and ScoreObject clipboard payloads isolated', () => {
    const widget = createDefaultBsbWidgetSnapshot('BSBKnob')!;
    useBsbClipboardStore.getState().setClipboard({
      widgets: [widget],
      originX: 10,
      originY: 20,
    });

    const scoreEntry = createLiveClipboardEntry();
    useScoreSelectionStore.getState().copySelected([scoreEntry]);
    expect(useBsbClipboardStore.getState().clipboard?.widgets[0]?.type).toBe('BSBKnob');

    useBsbClipboardStore.getState().clearClipboard();
    expect(useScoreSelectionStore.getState().clipboard).toEqual([scoreEntry]);
  });

  it('hydrates missing serializedXml on clipboard entries via readScoreObjectXml', async () => {
    const score = new GenericScore();
    score.setName('Lazy Score Object');
    const xml = score.saveAsXML().toXml();
    const entryWithoutXml: ScoreObjectClipboardEntry = {
      objectId: 'obj-lazy',
      objectType: 'GenericScore',
      name: 'Lazy Score Object',
      startBeats: 0,
      durationBeats: 4,
      backgroundColor: '#334455',
      isContainer: false,
      layerIndex: 0,
      groupId: 'group-1',
      editorTarget: {
        source: 'timeline',
        objectId: 'obj-lazy',
        rootGroupId: 'group-1',
        containerPath: [],
        layerId: 'layer-1',
        objectIdentity: 'obj-lazy',
        isInstance: false,
        instanceSourceId: null,
        isSoundObjectLibraryInstance: false,
        soundObjectLibraryId: null,
      },
    };
    const alreadyHydrated = createLiveClipboardEntry();
    const readScoreObjectXml = vi.fn().mockResolvedValue(xml);

    expect(clipboardNeedsXmlHydration([alreadyHydrated])).toBe(false);
    expect(clipboardNeedsXmlHydration([entryWithoutXml, alreadyHydrated])).toBe(true);

    const hydrated = await hydrateClipboardEntriesXml(
      [entryWithoutXml, alreadyHydrated],
      readScoreObjectXml,
    );
    expect(readScoreObjectXml).toHaveBeenCalledTimes(1);
    expect(readScoreObjectXml).toHaveBeenCalledWith(entryWithoutXml.editorTarget);
    expect(hydrated[0]?.serializedXml).toBe(xml);
    expect(hydrated[1]).toBe(alreadyHydrated);
  });
});

describe('Score clipboard provenance for Clips paste', () => {
  function createInstanceClipboard() {
    const data = new BlueData();
    const definition = new GenericScore();
    definition.setName('Shared definition');
    const definitionId = data.getSoundObjectLibrary().addObject(definition);
    const wrapper = new Instance();
    wrapper.setSoundObject(definition);
    wrapper.setLibraryId(definitionId);
    wrapper.setName('Editable Score wrapper');
    wrapper.setSubjectiveDuration(TimeDuration.beats(7));
    const group = new TrackLayerGroup();
    group.newLayerAt(0).push(wrapper);
    data.getScore().push(group);
    const snapshot = createProjectEditorSnapshot(data, null, 0, undefined, {
      includeSerializedXml: true,
    });
    const row = snapshot.score?.layerGroups.find((item) => item.groupId === group.getUniqueId())
      ?.layers[0]?.items[0];
    if (!row?.serializedXml || !row.editorTarget) throw new Error('Missing Score Instance fixture');
    const {
      serializedXml,
      editorTarget,
      objectId,
      objectType,
      name,
      startBeats,
      durationBeats,
      backgroundColor,
    } = row;
    const entry: ScoreObjectClipboardEntry = {
      objectId,
      objectType,
      name,
      startBeats,
      durationBeats,
      backgroundColor,
      editorTarget,
      layerIndex: 0,
      groupId: group.getUniqueId(),
      isContainer: false,
    };
    return { entry, serializedXml };
  }

  it('hydrates the editable Instance wrapper within the same explicit copy generation', async () => {
    const { entry, serializedXml } = createInstanceClipboard();
    const state = useScoreSelectionStore.getState();
    const generation = state.copySelected([entry]);
    const hydrated = await hydrateClipboardEntriesXml([entry], async () => serializedXml);
    state.copySelected(hydrated, generation);

    expect(useSoundObjectClipboardIntent.getState().latest).toEqual({
      kind: 'score',
      generation,
      pending: false,
    });
    expect(useScoreSelectionStore.getState().clipboard).toEqual([
      {
        ...entry,
        objectType: 'Instance',
        name: 'Editable Score wrapper',
        durationBeats: 7,
        serializedXml: expect.stringContaining('Editable Score wrapper'),
      },
    ]);
    expect(serializedXml).toContain('soundObjectLibraryID');
  });

  it('does not let a delayed Score copy replace a newer clipboard selection', async () => {
    const { entry, serializedXml } = createInstanceClipboard();
    const state = useScoreSelectionStore.getState();
    const older = state.copySelected([entry]);
    const read = Promise.withResolvers<string>();
    const pending = hydrateClipboardEntriesXml([entry], () => read.promise).then((hydrated) =>
      state.copySelected(hydrated, older),
    );
    const newerItem = createLiveClipboardEntry();
    const newer = state.copySelected([newerItem]);
    read.resolve(serializedXml);
    await pending;

    expect(useSoundObjectClipboardIntent.getState().latest).toEqual({
      kind: 'score',
      generation: newer,
      pending: false,
    });
    expect(useScoreSelectionStore.getState().clipboard).toEqual([newerItem]);
  });

  it('keeps the unavailable latest item after failed XML hydration', async () => {
    const { entry } = createInstanceClipboard();
    const state = useScoreSelectionStore.getState();
    state.copySelected([createLiveClipboardEntry()]);
    const generation = state.beginClipboardAction();
    expect(useSoundObjectClipboardIntent.getState().latest).toEqual({
      kind: 'score',
      generation,
      pending: true,
    });

    const hydrated = await hydrateClipboardEntriesXml([entry], async () => {
      throw new Error('The selected item was removed.');
    });
    state.copySelected(hydrated, generation);
    expect(useSoundObjectClipboardIntent.getState().latest).toEqual({
      kind: 'score',
      generation,
      pending: false,
    });
    expect(useScoreSelectionStore.getState().clipboard).toEqual([entry]);
    expect(clipboardNeedsXmlHydration(hydrated)).toBe(true);
  });
});
