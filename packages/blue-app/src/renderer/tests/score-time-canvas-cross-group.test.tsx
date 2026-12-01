// @vitest-environment jsdom

import React from 'react';
import { act } from 'react';
import { createRoot, type Root } from 'react-dom/client';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vite-plus/test';
import ScoreTimeCanvas from '../components/workbench/panels/score/layer-groups/ScoreTimeCanvas';
import type {
  TrackLayerGroupSnapshot,
  PolyObjectLayerGroupSnapshot,
  ScoreLayerGroupSnapshot,
  ScoreRowObjectSnapshot,
} from '../components/workbench/panels/score/types';
import { useProjectStore } from '../stores/project-store';
import { useScoreSelectionStore } from '../stores/score-selection-store';

const originalProjectState = useProjectStore.getState();
const originalBlueAPI = window.blueAPI;

function createSoundItem(
  objectId: string,
  name: string,
  layerIndex: number,
  objectIndex: number,
  startBeats: number,
  durationBeats: number,
  objectType = 'GenericScore',
): ScoreRowObjectSnapshot {
  return {
    objectId,
    objectType,
    name,
    startBeats,
    durationBeats,
    startTimeBase: 'BEATS',
    durationTimeBase: 'BEATS',
    backgroundColor: 0x336699,
    isContainer: false,
    editorTarget: {
      selectionId: objectId,
      selectedObjectType: objectType,
      editorObjectType: objectType,
      ownerKind: 'timeline',
      displayContext: 'timeline',
      location: {
        rootGroupIndex: 0,
        containerPath: [],
        layerIndex,
        objectIndex,
      },
      supportsTimeBehavior: true,
      supportsRepeatPoint: true,
      supportsNoteProcessorChain: true,
    },
    barRenderer: {
      kind: 'fallback',
      labelLines: [name],
      reason: 'unknown-type',
    },
  };
}

function createAudioItem(
  objectId: string,
  name: string,
  layerIndex: number,
  objectIndex: number,
  startBeats: number,
  durationBeats: number,
): ScoreRowObjectSnapshot {
  const filePath = `/tmp/${name.toLowerCase()}.wav`;
  return {
    objectId,
    objectType: 'AudioClip',
    name,
    startBeats,
    durationBeats,
    startTimeBase: 'BEATS',
    durationTimeBase: 'BEATS',
    backgroundColor: 0x669966,
    isContainer: false,
    editorTarget: {
      selectionId: objectId,
      selectedObjectType: 'AudioClip',
      editorObjectType: 'AudioClip',
      ownerKind: 'timeline',
      displayContext: 'timeline',
      location: {
        rootGroupIndex: 1,
        containerPath: [],
        layerIndex,
        objectIndex,
      },
      supportsTimeBehavior: false,
      supportsRepeatPoint: false,
      supportsNoteProcessorChain: false,
    },
    barRenderer: {
      kind: 'audioClip',
      labelLines: [name],
      audioFilePath: filePath,
      waveformKey: `aclp:${filePath}`,
      fileStartTimeBeats: 0,
      audioDurationBeats: durationBeats,
      looping: true,
      fadeInBeats: 0,
      fadeInType: 'LINEAR',
      fadeOutBeats: 0,
      fadeOutType: 'LINEAR',
    },
  };
}

function createSoundGroup(itemsByLayer: ScoreRowObjectSnapshot[][]): PolyObjectLayerGroupSnapshot {
  return {
    groupId: 'sound-group',
    groupType: 'polyObject',
    name: 'SoundObject Layer Group',
    layerCount: itemsByLayer.length,
    isOpenableContainer: true,
    layers: itemsByLayer.map((items, index) => ({
      layerId: `sound-group-layer-${index}`,
      name: `Layer ${index + 1}`,
      height: 44,
      muted: false,
      solo: false,
      items,
    })),
  };
}

function createTrackGroup(itemsByLayer: ScoreRowObjectSnapshot[][]): TrackLayerGroupSnapshot {
  return {
    groupId: 'track-group',
    groupType: 'track',
    name: 'Track Layer Group',
    defaultHeightIndex: 0,
    layerCount: itemsByLayer.length,
    isOpenableContainer: false,
    layers: itemsByLayer.map((items, index) => ({
      layerId: `track-group-layer-${index}`,
      name: `Layer ${index + 1}`,
      height: 44,
      muted: false,
      solo: false,
      items,
      layerKind: 'track',
      instrument: null,
    })),
  };
}

function renderCanvas(
  group: PolyObjectLayerGroupSnapshot,
  allLayerGroups: ScoreLayerGroupSnapshot[],
  options?: {
    pixelsPerBeat?: number;
    totalBeats?: number;
    scoreContainerPath?: Array<{ layerId: string; objectIdentity: string }>;
  },
): {
  root: Root;
  surface: HTMLDivElement;
} {
  const pixelsPerBeat = options?.pixelsPerBeat ?? 25;
  const totalBeats = options?.totalBeats ?? 16;

  useProjectStore.setState({
    score: {
      ...useProjectStore.getState().score,
      layerGroups: allLayerGroups,
    },
  } as Partial<ReturnType<typeof useProjectStore.getState>>);

  const container = document.createElement('div');
  document.body.appendChild(container);

  const root = createRoot(container);
  act(() => {
    root.render(
      <ScoreTimeCanvas
        projectSessionId={1}
        projectRevision={1}
        scoreRootGroupId="group-1"
        scoreContainerPath={options?.scoreContainerPath ?? []}
        group={group}
        totalBeats={totalBeats}
        pixelsPerBeat={pixelsPerBeat}
        snapEnabled
        snapValue="BEAT"
        tempo={120}
        smpteFrameRate={30}
        meterMap={{ entries: [{ measure: 0, numBeats: 4, beatLength: 4, startBeat: 0 }] }}
      />,
    );
  });

  const surface = container.querySelector('[data-group-id="sound-group"]') as HTMLDivElement;
  Object.defineProperty(surface, 'getBoundingClientRect', {
    value: () => ({
      left: 0,
      top: 0,
      right: 400,
      bottom: 44,
      width: 400,
      height: 44,
      x: 0,
      y: 0,
      toJSON: () => undefined,
    }),
  });

  return { root, surface };
}

function dispatchMouseEvent(
  target: EventTarget,
  type: string,
  clientX: number,
  clientY: number,
): void {
  target.dispatchEvent(
    new MouseEvent(type, {
      bubbles: true,
      cancelable: true,
      button: 0,
      clientX,
      clientY,
    }),
  );
}

function clickContextMenuItem(label: string): void {
  const menuItem = Array.from(document.querySelectorAll<HTMLElement>('[role="menuitem"]')).find(
    (item) => item.textContent?.trim() === label,
  );
  expect(menuItem).toBeTruthy();
  act(() => {
    menuItem?.click();
  });
}

beforeEach(() => {
  useProjectStore.setState({
    applyProjectDocumentPatch: vi.fn().mockResolvedValue(undefined),
    moveScoreObjects: vi.fn(),
    resizeScoreObjects: vi.fn(),
  } as Partial<ReturnType<typeof useProjectStore.getState>>);
  window.blueAPI = {
    ...window.blueAPI,
    exportScoreObject: vi.fn().mockResolvedValue({ status: 'saved' }),
    importScoreObject: vi.fn().mockResolvedValue(null),
  } as typeof window.blueAPI;
  useScoreSelectionStore.getState().clearSelection();
});

afterEach(() => {
  useProjectStore.setState({
    score: originalProjectState.score,
    applyProjectDocumentPatch: originalProjectState.applyProjectDocumentPatch,
    moveScoreObjects: originalProjectState.moveScoreObjects,
    resizeScoreObjects: originalProjectState.resizeScoreObjects,
  } as Partial<ReturnType<typeof useProjectStore.getState>>);
  useScoreSelectionStore.getState().clearSelection();
  window.blueAPI = originalBlueAPI;
  document.body.innerHTML = '';
});

describe('ScoreTimeCanvas cross-group gestures', () => {
  it('offers Machine as the only consolidated creation choice on a SoundLayer', () => {
    const group = createSoundGroup([[]]);
    const add = vi.fn();
    const previous = useProjectStore.getState().addScoreObjects;
    useProjectStore.setState({ addScoreObjects: add });
    const { root, surface } = renderCanvas(group, [group]);
    try {
      act(() => dispatchMouseEvent(surface, 'contextmenu', 75, 10));
      clickContextMenuItem('Add SoundObject');
      const labels = Array.from(document.querySelectorAll<HTMLElement>('[role="menuitem"]')).map(
        (item) => item.textContent?.trim(),
      );
      expect(labels).toContain('Machine');
      expect(labels).not.toContain('Sound');
      expect(labels).not.toContain('ObjectBuilder');
      clickContextMenuItem('Machine');
      expect(add).toHaveBeenCalledWith([
        expect.objectContaining({ objectType: 'Machine', name: 'Machine', layerIndex: 0 }),
      ]);
    } finally {
      act(() => root.unmount());
      useProjectStore.setState({ addScoreObjects: previous });
    }
  });

  it('selects SoundObject layers and timeline boundaries from the empty-area menu', () => {
    const soundGroup = createSoundGroup([
      [
        createSoundItem('sound-before', 'Sound Before', 0, 0, 0, 1),
        createSoundItem('sound-after', 'Sound After', 0, 1, 6, 1),
      ],
    ]);
    const trackGroup = createTrackGroup([
      [
        createSoundItem('track-before', 'Track Before', 0, 0, 1, 1),
        createSoundItem('track-after', 'Track After', 0, 1, 5, 1),
      ],
    ]);

    const { root, surface } = renderCanvas(soundGroup, [soundGroup, trackGroup]);

    act(() => {
      dispatchMouseEvent(surface, 'contextmenu', 200, 10);
    });
    clickContextMenuItem('Select Layer');
    expect([...useScoreSelectionStore.getState().selectedObjectIds]).toEqual([
      'sound-before',
      'sound-after',
    ]);

    act(() => {
      dispatchMouseEvent(surface, 'contextmenu', 100, 10);
    });
    clickContextMenuItem('Select All Before');
    expect([...useScoreSelectionStore.getState().selectedObjectIds]).toEqual([
      'sound-before',
      'track-before',
    ]);

    act(() => {
      dispatchMouseEvent(surface, 'contextmenu', 100, 10);
    });
    clickContextMenuItem('Select All After');
    expect([...useScoreSelectionStore.getState().selectedObjectIds]).toEqual([
      'sound-after',
      'track-after',
    ]);

    act(() => {
      root.unmount();
    });
  });

  it('keeps boundary selection scoped to an empty nested score view', () => {
    const rootGroup = createSoundGroup([
      [
        createSoundItem('root-before', 'Root Before', 0, 0, 0, 1),
        createSoundItem('root-after', 'Root After', 0, 1, 6, 1),
      ],
    ]);
    const nestedGroup = createSoundGroup([[]]);
    const { root, surface } = renderCanvas(nestedGroup, [rootGroup], {
      scoreContainerPath: [{ layerId: 'root-layer', objectIdentity: 'nested-poly-object' }],
    });

    act(() => {
      dispatchMouseEvent(surface, 'contextmenu', 100, 10);
    });
    clickContextMenuItem('Select All Before');
    expect([...useScoreSelectionStore.getState().selectedObjectIds]).toEqual([]);

    act(() => {
      dispatchMouseEvent(surface, 'contextmenu', 100, 10);
    });
    clickContextMenuItem('Select All After');
    expect([...useScoreSelectionStore.getState().selectedObjectIds]).toEqual([]);

    act(() => {
      root.unmount();
    });
  });

  it('sets selected SoundObject subjective time to objective time', () => {
    const soundGroup = createSoundGroup([
      [createSoundItem('sound-object', 'Sound Object', 0, 0, 1, 2)],
    ]);
    const item = soundGroup.layers[0]!.items[0]!;
    const applyPatch = useProjectStore.getState().applyProjectDocumentPatch as ReturnType<
      typeof vi.fn
    >;
    const { root, surface } = renderCanvas(soundGroup, [soundGroup]);

    act(() => {
      dispatchMouseEvent(surface, 'contextmenu', 35, 10);
    });
    clickContextMenuItem('Set Subjective Time to Objective Time');

    expect(applyPatch).toHaveBeenCalledWith(
      {
        score: {
          type: 'setSubjectiveDurationToObjective',
          targets: [item.editorTarget],
        },
      },
      { label: 'Set Subjective Time to Objective Time' },
    );

    act(() => {
      root.unmount();
    });
  });

  it('confirms and dispatches undoable Machine conversion', () => {
    const soundGroup = createSoundGroup([
      [createSoundItem('python-object', 'Python', 0, 0, 1, 2, 'PythonObject')],
    ]);
    const item = soundGroup.layers[0]!.items[0]!;
    const applyPatch = useProjectStore.getState().applyProjectDocumentPatch as ReturnType<
      typeof vi.fn
    >;
    const { root, surface } = renderCanvas(soundGroup, [soundGroup]);

    act(() => {
      dispatchMouseEvent(surface, 'contextmenu', 35, 10);
    });
    clickContextMenuItem('Convert to Machine');

    // Dialog is shown
    const dialog = document.body.querySelector('[role="dialog"]');
    expect(dialog).toBeTruthy();
    expect(dialog?.textContent).toContain('Convert to Machine?');
    expect(dialog?.textContent).toContain(
      'A Score Machine will replace the selected object. You can undo this change.',
    );

    // Confirm conversion
    const convertBtn = dialog?.querySelector<HTMLButtonElement>('[data-action-id="convert"]');
    act(() => {
      convertBtn.click();
    });

    expect(applyPatch).toHaveBeenCalledWith(
      {
        score: {
          type: 'convertScoreObjectToObjectBuilder',
          target: item.editorTarget,
        },
      },
      { label: 'Convert to Machine' },
    );

    act(() => {
      root.unmount();
    });
  });

  it('fails closed when the ObjectBuilder conversion target changes while confirmation is open', () => {
    const soundGroup = createSoundGroup([
      [createSoundItem('python-object', 'Python', 0, 0, 1, 2, 'PythonObject')],
    ]);
    const item = soundGroup.layers[0]!.items[0]!;
    const applyPatch = useProjectStore.getState().applyProjectDocumentPatch as ReturnType<
      typeof vi.fn
    >;
    const { root, surface } = renderCanvas(soundGroup, [soundGroup]);

    act(() => {
      dispatchMouseEvent(surface, 'contextmenu', 35, 10);
    });
    clickContextMenuItem('Convert to Machine');

    act(() => {
      useScoreSelectionStore.getState().setSelection([
        {
          objectId: item.objectId,
          editorTarget: {
            ...item.editorTarget!,
            location: { ...item.editorTarget!.location!, objectIndex: 1 },
          },
        },
      ]);
    });

    const convertButton = document.body.querySelector<HTMLButtonElement>(
      '[data-action-id="convert"]',
    );
    act(() => {
      convertButton?.click();
    });

    expect(applyPatch).not.toHaveBeenCalled();
    act(() => {
      root.unmount();
    });
  });

  it('disables ObjectBuilder conversion for unsupported score object types', () => {
    const soundGroup = createSoundGroup([
      [createSoundItem('generic-object', 'Generic', 0, 0, 1, 2)],
    ]);
    const applyPatch = useProjectStore.getState().applyProjectDocumentPatch as ReturnType<
      typeof vi.fn
    >;
    const { root, surface } = renderCanvas(soundGroup, [soundGroup]);

    act(() => {
      dispatchMouseEvent(surface, 'contextmenu', 35, 10);
    });
    const menuItem = Array.from(document.querySelectorAll<HTMLElement>('[role="menuitem"]')).find(
      (candidate) => candidate.textContent?.trim() === 'Convert to Machine',
    );
    expect(menuItem?.getAttribute('data-disabled')).toBe('');
    act(() => {
      menuItem?.click();
    });
    expect(applyPatch).not.toHaveBeenCalled();

    act(() => {
      root.unmount();
    });
  });

  it('disables subjective time conversion for selected AudioClips', () => {
    const audioGroup = createSoundGroup([
      [createAudioItem('audio-clip', 'Audio Clip', 0, 0, 1, 2)],
    ]);
    const applyPatch = useProjectStore.getState().applyProjectDocumentPatch as ReturnType<
      typeof vi.fn
    >;
    const { root, surface } = renderCanvas(audioGroup, [audioGroup]);

    act(() => {
      dispatchMouseEvent(surface, 'contextmenu', 35, 10);
    });

    const menuItem = Array.from(document.querySelectorAll<HTMLElement>('[role="menuitem"]')).find(
      (item) => item.textContent?.trim() === 'Set Subjective Time to Objective Time',
    );
    expect(menuItem?.getAttribute('data-disabled')).toBe('');
    act(() => {
      menuItem?.click();
    });
    expect(applyPatch).not.toHaveBeenCalled();

    act(() => {
      root.unmount();
    });
  });

  it('exports the single selected SoundObject XML', async () => {
    const serializedXml = '<soundObject type="blue.soundObject.GenericScore" />';
    const item = {
      ...createSoundItem('sound-object', 'Export Me', 0, 0, 1, 2),
      serializedXml,
    };
    const soundGroup = createSoundGroup([[item]]);
    const exportScoreObject = vi.fn().mockResolvedValue({ status: 'saved' });
    window.blueAPI = { ...window.blueAPI, exportScoreObject } as typeof window.blueAPI;
    const { root, surface } = renderCanvas(soundGroup, [soundGroup]);

    act(() => {
      dispatchMouseEvent(surface, 'contextmenu', 35, 10);
    });
    clickContextMenuItem('Export…');
    await act(async () => {
      await Promise.resolve();
    });

    expect(exportScoreObject).toHaveBeenCalledWith(serializedXml, 'Export Me');
    act(() => root.unmount());
  });

  it('replaces selected SoundObjects with the single SoundObject in the buffer', async () => {
    const soundGroup = createSoundGroup([
      [createSoundItem('sound-object', 'Original', 0, 0, 1, 2)],
    ]);
    const replacement = createSoundItem('buffer-object', 'Replacement', 0, 0, 0, 7);
    useScoreSelectionStore.getState().copySelected([
      {
        ...replacement,
        objectId: 'buffer-object',
        groupId: 'buffer-group',
        layerIndex: 0,
        serializedXml: '<soundObject />',
      },
    ]);
    const item = soundGroup.layers[0]!.items[0]!;
    const applyPatch = useProjectStore.getState().applyProjectDocumentPatch as ReturnType<
      typeof vi.fn
    >;
    const { root, surface } = renderCanvas(soundGroup, [soundGroup]);

    act(() => {
      dispatchMouseEvent(surface, 'contextmenu', 35, 10);
    });
    await act(async () => {
      clickContextMenuItem('Replace with SoundObject in Buffer');
      await Promise.resolve();
      await Promise.resolve();
    });

    expect(applyPatch).toHaveBeenNthCalledWith(
      1,
      {
        score: {
          type: 'removeScoreObjects',
          targets: [item.editorTarget],
        },
      },
      { label: 'Convert Score Objects' },
    );
    expect(applyPatch).toHaveBeenNthCalledWith(
      2,
      {
        score: {
          type: 'addScoreObjects',
          groupId: 'sound-group',
          objects: [
            {
              layerIndex: 0,
              objectType: 'GenericScore',
              name: 'Replacement',
              startBeats: 1,
              durationBeats: 2,
              startTimeBase: 'BEATS',
              durationTimeBase: 'BEATS',
              backgroundColor: replacement.backgroundColor,
              serializedXml: '<soundObject />',
            },
          ],
        },
      },
      { label: 'Convert Score Objects' },
    );
    expect(useScoreSelectionStore.getState().selectedObjectIds).toEqual(new Set());

    act(() => {
      root.unmount();
    });
  });

  it('shifts selected sound objects by the prompted beat amount', () => {
    const soundGroup = createSoundGroup([[createSoundItem('sound-object', 'Item', 0, 0, 2, 4)]]);
    const moveScoreObjects = useProjectStore.getState().moveScoreObjects as ReturnType<
      typeof vi.fn
    >;
    const { root, surface } = renderCanvas(soundGroup, [soundGroup]);

    act(() => {
      dispatchMouseEvent(surface, 'contextmenu', 60, 10);
    });
    clickContextMenuItem('Shift…');

    const input = document.querySelector('input[type="number"]') as HTMLInputElement;
    expect(input).not.toBeNull();

    act(() => {
      const nativeSetter = Object.getOwnPropertyDescriptor(
        window.HTMLInputElement.prototype,
        'value',
      )?.set;
      nativeSetter?.call(input, '3.5');
      input.dispatchEvent(new Event('input', { bubbles: true }));
    });

    const okButton = Array.from(document.querySelectorAll('button')).find(
      (btn) => btn.textContent === 'OK',
    );
    expect(okButton).not.toBeUndefined();

    act(() => {
      okButton!.click();
    });

    const item = soundGroup.layers[0]!.items[0]!;
    expect(moveScoreObjects).toHaveBeenCalledWith([
      {
        objectId: 'sound-object',
        targetStartBeats: 5.5,
        targetLayerIndex: 0,
        targetGroupId: 'sound-group',
      },
    ]);
    const applyPatch = useProjectStore.getState().applyProjectDocumentPatch as ReturnType<
      typeof vi.fn
    >;
    expect(applyPatch).toHaveBeenCalledWith(
      {
        score: {
          type: 'moveScoreObjects',
          moves: [
            {
              target: item.editorTarget,
              targetStartBeats: 5.5,
              targetLayerIndex: 0,
              targetGroupId: 'sound-group',
            },
          ],
        },
      },
      expect.objectContaining({ label: 'Shift Score Objects', phase: 'single' }),
    );

    act(() => {
      root.unmount();
    });
  });

  it('resizes selected soundObject and audio objects from a soundObject edge drag', async () => {
    const soundGroup = createSoundGroup([[createSoundItem('sound-1', 'Sine', 0, 0, 0, 2)]]);
    const audioGroup = createTrackGroup([[createAudioItem('audio-1', 'Kick', 0, 0, 1, 2)]]);

    useScoreSelectionStore.getState().setSelection([
      { objectId: 'sound-1', editorTarget: soundGroup.layers[0]!.items[0]!.editorTarget },
      { objectId: 'audio-1', editorTarget: audioGroup.layers[0]!.items[0]!.editorTarget },
    ]);

    const { root, surface } = renderCanvas(soundGroup, [soundGroup, audioGroup]);
    const applyProjectDocumentPatch = useProjectStore.getState()
      .applyProjectDocumentPatch as unknown as ReturnType<typeof vi.fn>;

    await act(async () => {
      dispatchMouseEvent(surface, 'mousedown', 49, 10);
      dispatchMouseEvent(window, 'mousemove', 74, 10);
    });

    expect(applyProjectDocumentPatch).not.toHaveBeenCalled();

    await act(async () => {
      dispatchMouseEvent(window, 'mouseup', 74, 10);
      await Promise.resolve();
    });

    expect(applyProjectDocumentPatch).toHaveBeenCalledWith(
      {
        score: {
          type: 'updateSharedProperties',
          target: soundGroup.layers[0]!.items[0]!.editorTarget,
          patch: {
            startTime: { value: 0, timeBase: 'BEATS' },
            subjectiveDuration: { value: 3, timeBase: 'BEATS' },
          },
        },
      },
      expect.objectContaining({
        label: 'Resize 2 Score Objects',
        phase: 'begin',
      }),
    );
    expect(applyProjectDocumentPatch).toHaveBeenCalledWith(
      {
        score: {
          type: 'updateSharedProperties',
          target: audioGroup.layers[0]!.items[0]!.editorTarget,
          patch: {
            startTime: { value: 1, timeBase: 'BEATS' },
            subjectiveDuration: { value: 3, timeBase: 'BEATS' },
          },
        },
      },
      expect.objectContaining({
        label: 'Resize 2 Score Objects',
        phase: 'end',
      }),
    );

    act(() => {
      root.unmount();
    });
  });

  it('stops soundObject-origin left resize for all selected objects when any selected object reaches beat zero', async () => {
    const soundGroup = createSoundGroup([[createSoundItem('sound-1', 'Sine', 0, 0, 1, 2)]]);
    const audioGroup = createTrackGroup([[createAudioItem('audio-1', 'Kick', 0, 0, 3, 2)]]);

    useScoreSelectionStore.getState().setSelection([
      { objectId: 'sound-1', editorTarget: soundGroup.layers[0]!.items[0]!.editorTarget },
      { objectId: 'audio-1', editorTarget: audioGroup.layers[0]!.items[0]!.editorTarget },
    ]);

    const { root, surface } = renderCanvas(soundGroup, [soundGroup, audioGroup]);
    const applyProjectDocumentPatch = useProjectStore.getState()
      .applyProjectDocumentPatch as unknown as ReturnType<typeof vi.fn>;

    await act(async () => {
      dispatchMouseEvent(surface, 'mousedown', 26, 10);
      dispatchMouseEvent(window, 'mousemove', -50, 10);
    });

    expect(applyProjectDocumentPatch).not.toHaveBeenCalled();

    await act(async () => {
      dispatchMouseEvent(window, 'mouseup', -50, 10);
      await Promise.resolve();
    });

    expect(applyProjectDocumentPatch).toHaveBeenCalledWith(
      {
        score: {
          type: 'updateSharedProperties',
          target: soundGroup.layers[0]!.items[0]!.editorTarget,
          patch: {
            startTime: { value: 0, timeBase: 'BEATS' },
            subjectiveDuration: { value: 3, timeBase: 'BEATS' },
          },
        },
      },
      expect.objectContaining({
        label: 'Resize 2 Score Objects',
        phase: 'begin',
      }),
    );
    expect(applyProjectDocumentPatch).toHaveBeenCalledWith(
      {
        score: {
          type: 'updateSharedProperties',
          target: audioGroup.layers[0]!.items[0]!.editorTarget,
          patch: {
            startTime: { value: 2, timeBase: 'BEATS' },
            subjectiveDuration: { value: 3, timeBase: 'BEATS' },
          },
        },
      },
      expect.objectContaining({
        label: 'Resize 2 Score Objects',
        phase: 'end',
      }),
    );

    act(() => {
      root.unmount();
    });
  });

  it('renders snap lines without using an oversized row canvas on long scores', () => {
    const soundGroup = createSoundGroup([[createSoundItem('sound-1', 'Sine', 0, 0, 0, 2)]]);

    const { root, surface } = renderCanvas(soundGroup, [soundGroup], {
      pixelsPerBeat: 25,
      totalBeats: 1400,
    });

    expect(surface.querySelector('canvas')).toBeNull();

    const snapLines = surface.querySelector('[data-snap-lines-layer="sound-group-layer-0"]');
    expect(snapLines).not.toBeNull();
    expect(snapLines?.getAttribute('width')).toBe('35000');

    act(() => {
      root.unmount();
    });
  });

  it('culls snap line path commands to visible viewport bounds', () => {
    const soundGroup = createSoundGroup([[createSoundItem('sound-1', 'Sine', 0, 0, 100, 2)]]);
    const container = document.createElement('div');
    document.body.appendChild(container);
    const root = createRoot(container);

    act(() => {
      root.render(
        <ScoreTimeCanvas
          group={soundGroup}
          allLayerGroups={[soundGroup]}
          rootGroupIndex={0}
          projectSessionId={1}
          projectRevision={0}
          scoreRootGroupId={soundGroup.groupId}
          scoreContainerPath={[]}
          totalBeats={1000}
          pixelsPerBeat={25}
          visibleStartBeats={100}
          visibleEndBeats={104}
          snapEnabled={true}
          snapValue="BEAT"
          tempo={60}
          smpteFrameRate={24}
          meterMap={{
            entries: [{ measure: 1, numBeats: 4, beatLength: 4, startBeat: 0 }],
          }}
        />,
      );
    });

    const snapLines = container.querySelector('[data-snap-lines-layer="sound-group-layer-0"]');
    const pathD = snapLines?.querySelector('path')?.getAttribute('d') ?? '';
    expect(snapLines?.getAttribute('width')).toBe('25000');
    expect(pathD).toContain('M 2500.5 0 V 44');
    expect(pathD).toContain('M 2600.5 0 V 44');
    expect(pathD).not.toContain('M 0.5 0 V 44');

    act(() => {
      root.unmount();
    });
    container.remove();
  });

  it('imports a context-normalized SoundObject at the requested score position', async () => {
    const serializedXml = '<soundObject type="blue.soundObject.GenericScore" />';
    window.blueAPI = {
      ...window.blueAPI,
      importScoreObject: vi.fn().mockResolvedValue({
        ok: true,
        object: {
          serializedXml,
          objectType: 'GenericScore',
          name: 'Imported BBF',
          backgroundColor: 0x336699,
          durationBeats: 9,
          destinationTimeBase: 'BBF',
          isContainer: false,
        },
      }),
    } as typeof window.blueAPI;
    const soundGroup = createSoundGroup([[]]);
    const { root, surface } = renderCanvas(soundGroup, [soundGroup]);

    act(() => {
      dispatchMouseEvent(surface, 'contextmenu', 100, 10);
    });
    clickContextMenuItem('Import…');
    await act(async () => {
      await Promise.resolve();
      await Promise.resolve();
    });

    const applyPatch = useProjectStore.getState().applyProjectDocumentPatch as ReturnType<
      typeof vi.fn
    >;
    expect(applyPatch).toHaveBeenCalledWith(
      {
        score: {
          type: 'addScoreObjects',
          groupId: 'sound-group',
          objects: [
            expect.objectContaining({
              layerIndex: 0,
              objectType: 'GenericScore',
              name: 'Imported BBF',
              startBeats: 4,
              durationBeats: 9,
              startTimeBase: 'BBF',
              durationTimeBase: 'BBF',
              backgroundColor: 0x336699,
              serializedXml,
            }),
          ],
        },
      },
      { label: 'Add Score Objects' },
    );

    act(() => root.unmount());
  });
});
