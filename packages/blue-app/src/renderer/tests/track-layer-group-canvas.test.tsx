// @vitest-environment jsdom

import React from 'react';
import { act } from 'react';
import { createRoot } from 'react-dom/client';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vite-plus/test';
import {
  findTimelineHit,
  findTimelineLayerAtY,
  selectionIntersectsTimelineItem,
  snapTimelineBeat,
  timelinePointerDeltaBeats,
} from '../components/workbench/panels/score/layer-groups/score-timeline-gesture-utils';
import type {
  ScoreLayerSnapshot,
  ScoreRowObjectSnapshot,
} from '../components/workbench/panels/score/types';
import type { ScoreLayerGroupSnapshot, TrackLayerGroupSnapshot } from '../../shared/project-editor';
import TrackLayerGroupCanvas from '../components/workbench/panels/score/layer-groups/TrackLayerGroupCanvas';
import { acceptProjectDocumentRevision, useProjectStore } from '../stores/project-store';
import { useLibraryStore } from '../stores/library-store';
import { useMidiRoutingStore } from '../stores/midi-routing-store';
import { useScoreSelectionStore } from '../stores/score-selection-store';
import { useLayerSelectionStore } from '../stores/layer-selection-store';
import { useWorkbenchStore } from '../stores/workbench-store';
import {
  BLUE_CLIPS_DRAG_MIME,
  clipTransferGesture,
} from '../components/workbench/panels/clips/clip-transfers';
import { captureClipsContext } from '../components/workbench/panels/clips/clip-commands';

const showClipDestination = vi.hoisted(() => vi.fn(() => null));
const showScenePlacement = vi.hoisted(() => vi.fn(() => null));
vi.mock('../components/workbench/panels/clips/ScenePlacementDialog', () => ({
  default: showScenePlacement,
}));
vi.mock('../components/workbench/panels/clips/ClipDestinationDialog', () => ({
  default: showClipDestination,
}));

function makeItem(
  objectId: string,
  startBeats: number,
  durationBeats: number,
): ScoreRowObjectSnapshot {
  return {
    objectId,
    objectType: 'GenericScore',
    name: objectId,
    startBeats,
    durationBeats,
    startTimeBase: 'BEATS',
    durationTimeBase: 'BEATS',
    backgroundColor: 0,
    isContainer: false,
    editorTarget: {
      selectionId: objectId,
      selectedObjectType: 'GenericScore',
      editorObjectType: 'GenericScore',
      ownerKind: 'timeline',
      displayContext: 'timeline',
      supportsTimeBehavior: true,
      supportsRepeatPoint: true,
      supportsNoteProcessorChain: true,
    },
    barRenderer: {
      kind: 'generic',
      labelLines: [objectId],
      timeBehavior: 'NONE',
      repeatPointBeats: null,
    },
  };
}

function makeLayer(items: ScoreRowObjectSnapshot[]): ScoreLayerSnapshot {
  return {
    layerId: 'track-row',
    name: 'Track Row',
    height: 22,
    muted: false,
    solo: false,
    items,
  };
}

function withLocation(
  item: ScoreRowObjectSnapshot,
  rootGroupIndex: number,
  layerIndex: number,
  objectIndex: number,
): ScoreRowObjectSnapshot {
  return {
    ...item,
    editorTarget: {
      ...item.editorTarget!,
      location: { rootGroupIndex, containerPath: [], layerIndex, objectIndex },
    },
  };
}

function makeAudioItem(
  objectId: string,
  startBeats: number,
  durationBeats: number,
): ScoreRowObjectSnapshot {
  return {
    ...makeItem(objectId, startBeats, durationBeats),
    objectType: 'AudioClip',
    editorTarget: {
      ...makeItem(objectId, startBeats, durationBeats).editorTarget!,
      selectedObjectType: 'AudioClip',
      editorObjectType: 'AudioClip',
      supportsTimeBehavior: false,
      supportsRepeatPoint: false,
      supportsNoteProcessorChain: false,
    },
    barRenderer: {
      kind: 'audioClip',
      labelLines: [objectId],
      audioFilePath: '/tmp/test.wav',
      waveformKey: null,
      fileStartTimeBeats: 0,
      audioDurationBeats: 8,
      looping: true,
      fadeInBeats: 0.5,
      fadeInType: 'LINEAR',
      fadeOutBeats: 0.5,
      fadeOutType: 'LINEAR',
    },
  };
}

function makeTrackGroup(items: ScoreRowObjectSnapshot[]): TrackLayerGroupSnapshot {
  return {
    groupId: 'track-group',
    groupType: 'track',
    name: 'Tracks',
    defaultHeightIndex: 0,
    layerCount: 1,
    isOpenableContainer: false,
    layers: [
      {
        ...makeLayer(items.map((item, index) => withLocation(item, 1, 0, index))),
        layerId: 'track-row',
        layerKind: 'track',
        instrument: null,
        height: 44,
      },
    ],
  };
}

function makeSoundGroup(items: ScoreRowObjectSnapshot[]): ScoreLayerGroupSnapshot {
  return {
    groupId: 'sound-group',
    groupType: 'polyObject',
    name: 'SoundObjects',
    layerCount: 1,
    isOpenableContainer: true,
    layers: [
      {
        ...makeLayer(items.map((item, index) => withLocation(item, 0, 0, index))),
        layerId: 'sound-row',
        height: 44,
      },
    ],
  };
}

function renderTrackCanvas(
  group: TrackLayerGroupSnapshot,
  allLayerGroups: ScoreLayerGroupSnapshot[] = [group],
  options: Partial<React.ComponentProps<typeof TrackLayerGroupCanvas>> = {},
) {
  const host = document.createElement('div');
  document.body.appendChild(host);
  const root = createRoot(host);
  const render = (overrides: Partial<React.ComponentProps<typeof TrackLayerGroupCanvas>> = {}) =>
    act(() => {
      root.render(
        <TrackLayerGroupCanvas
          group={group}
          allLayerGroups={allLayerGroups}
          projectSessionId={1}
          projectRevision={1}
          scoreRootGroupId={group.groupId}
          scoreContainerPath={[]}
          totalBeats={16}
          pixelsPerBeat={25}
          snapEnabled={false}
          snapValue="BEAT"
          tempo={120}
          tempoMap={{
            enabled: false,
            visible: false,
            points: [{ beat: 0, tempo: 60, curveType: 'constant' }],
          }}
          smpteFrameRate={30}
          meterMap={{ entries: [{ measure: 0, numBeats: 4, beatLength: 4, startBeat: 0 }] }}
          {...options}
          {...overrides}
        />,
      );
    });
  render();
  const surface = host.querySelector('[data-track-layer-group="true"]') as HTMLDivElement;
  Object.defineProperty(surface, 'getBoundingClientRect', {
    configurable: true,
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
  return { host, root, surface, render };
}

function mouse(target: EventTarget, type: string, x: number, y: number, init: MouseEventInit = {}) {
  target.dispatchEvent(
    new MouseEvent(type, {
      bubbles: true,
      cancelable: true,
      button: 0,
      clientX: x,
      clientY: y,
      ...init,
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

const originalProjectActions = {
  applyProjectDocumentPatch: useProjectStore.getState().applyProjectDocumentPatch,
  flushPendingPatches: useProjectStore.getState().flushPendingPatches,
  moveScoreObjects: useProjectStore.getState().moveScoreObjects,
  resizeScoreObjects: useProjectStore.getState().resizeScoreObjects,
};
const originalBlueAPI = window.blueAPI;
const originalCaptureScoreSoundObject = useLibraryStore.getState().captureScoreSoundObject;
const originalSelect = useScoreSelectionStore.getState().select;
const originalOpenPanel = useWorkbenchStore.getState().openPanel;
type ViewportDimension = 'clientWidth' | 'clientHeight';
let originalViewportDimensions: Array<{
  element: HTMLElement;
  dimension: ViewportDimension;
  descriptor: PropertyDescriptor | undefined;
}> = [];

beforeEach(() => {
  originalViewportDimensions = [document.documentElement, document.body].flatMap((element) =>
    (['clientWidth', 'clientHeight'] as const).map((dimension) => ({
      element,
      dimension,
      descriptor: Object.getOwnPropertyDescriptor(element, dimension),
    })),
  );
  useProjectStore.setState({
    applyProjectDocumentPatch: vi.fn().mockResolvedValue(undefined),
    moveScoreObjects: vi.fn(),
    resizeScoreObjects: vi.fn(),
    setAudioClipEditorPreview: vi.fn(),
    clearAudioClipEditorPreview: vi.fn(),
  } as Partial<ReturnType<typeof useProjectStore.getState>>);
  window.blueAPI = {
    ...window.blueAPI,
    exportScoreObject: vi.fn().mockResolvedValue({ status: 'saved' }),
    importScoreObject: vi.fn().mockResolvedValue(null),
  } as typeof window.blueAPI;
  acceptProjectDocumentRevision(0, 0);
  useScoreSelectionStore.getState().clearSelection();
  useScoreSelectionStore.getState().clearClipboard();
  useMidiRoutingStore.getState().clearFocusForProjectSession();
  useScoreSelectionStore.setState({ select: originalSelect });
  useLibraryStore.setState({ captureScoreSoundObject: vi.fn().mockResolvedValue(true) });
  useWorkbenchStore.setState({ openPanel: vi.fn() } as Partial<
    ReturnType<typeof useWorkbenchStore.getState>
  >);
});

afterEach(() => {
  useProjectStore.setState(
    originalProjectActions as Partial<ReturnType<typeof useProjectStore.getState>>,
  );
  useLibraryStore.setState({ captureScoreSoundObject: originalCaptureScoreSoundObject });
  useScoreSelectionStore.setState({ select: originalSelect });
  acceptProjectDocumentRevision(0, 0);
  useScoreSelectionStore.getState().clearSelection();
  useScoreSelectionStore.getState().clearClipboard();
  useMidiRoutingStore.getState().clearFocusForProjectSession();
  useWorkbenchStore.setState({ openPanel: originalOpenPanel } as Partial<
    ReturnType<typeof useWorkbenchStore.getState>
  >);
  window.blueAPI = originalBlueAPI;
  document.body.innerHTML = '';
  for (const { element, dimension, descriptor } of originalViewportDimensions) {
    if (descriptor) {
      Object.defineProperty(element, dimension, descriptor);
    } else {
      Reflect.deleteProperty(element, dimension);
    }
  }
});

function transferData() {
  const values = new Map<string, string>();
  return {
    get types() {
      return [...values.keys()];
    },
    getData: (type: string) => values.get(type) ?? '',
    setData: (type: string, data: string) => values.set(type, data),
  } as DataTransfer;
}

function dragEvent(target: HTMLElement, type: string, data: DataTransfer, x = 0, y = 0) {
  const event = new MouseEvent(type, { bubbles: true, cancelable: true, clientX: x, clientY: y });
  Object.defineProperty(event, 'dataTransfer', { value: data });
  target.dispatchEvent(event);
}

describe('Track layer timeline gestures', () => {
  it.each([false, true])(
    'uses the visible Track and scrolled Score beat when snap is %s',
    (snapEnabled) => {
      const group = makeTrackGroup([]);
      group.layers.push({ ...group.layers[0]!, layerId: 'other-row', name: 'Track Row' });
      const { root, surface } = renderTrackCanvas(group, [group], {
        snapEnabled,
        pixelsPerBeat: 40,
      });
      const { documentId, sessionId } = useProjectStore.getState();
      useProjectStore.setState({ documentId: 'placement-test', sessionId: 1 });
      const context = captureClipsContext()!;
      showScenePlacement.mockClear();
      const rect = surface.getBoundingClientRect();
      vi.spyOn(surface, 'getBoundingClientRect').mockReturnValue({ ...rect, left: -40, x: -40 });
      try {
        const bin = transferData();
        clipTransferGesture.start(
          bin,
          {
            kind: 'bin',
            sceneId: 'scene',
            clipId: 'clip',
            track: {
              rootGroupId: 'track-group',
              trackId: 'track-row',
              projectSessionId: context.sessionId,
              projectRevision: context.revision,
            },
          },
          context,
          window,
        );
        act(() => dragEvent(surface, 'dragover', bin, 106, 54));
        expect(surface.querySelector('[role="status"]')?.textContent).toContain('owning Track');
        act(() => dragEvent(surface, 'drop', bin, 106, 54));
        expect(showScenePlacement).not.toHaveBeenCalled();
        act(() => dragEvent(surface, 'drop', bin, 106, 10));
        expect(showScenePlacement).toHaveBeenCalledWith(
          expect.objectContaining({
            clipId: 'clip',
            anchor: { context, beat: snapEnabled ? 3 : 3.65 },
          }),
          undefined,
        );
      } finally {
        clipTransferGesture.cancel();
        act(() => root.unmount());
        useProjectStore.setState({ documentId, sessionId });
      }
    },
  );
  it('passes the single clicked item and its Track to Copy to Clips without replacing the clipboard', () => {
    const group = makeTrackGroup([makeItem('snare', 1, 1)]);
    const { root, surface } = renderTrackCanvas(group);
    const clipboard = useScoreSelectionStore.getState().clipboard;
    act(() => mouse(surface, 'contextmenu', 30, 15));
    clickContextMenuItem('Copy to Clips…');
    expect(showClipDestination).toHaveBeenCalledWith(
      expect.objectContaining({
        source: {
          kind: 'score',
          item: {
            objectId: 'snare',
            track: expect.objectContaining({
              rootGroupId: group.groupId,
              trackId: group.layers[0]!.layerId,
            }),
          },
        },
      }),
      undefined,
    );
    expect(useScoreSelectionStore.getState().clipboard).toBe(clipboard);
    act(() => root.unmount());
  });

  it('mounts only bars intersecting the visible interval and updates them on scrolling', () => {
    const group = makeTrackGroup(
      Array.from({ length: 1000 }, (_, i) => makeItem(`clip-${i}`, i * 10, 1)),
    );
    group.layers[0]!.items.push(makeItem('minimum-width', 9.9, 0));
    const { host, root, render } = renderTrackCanvas(group, [group], {
      visibleStartBeats: 10,
      visibleEndBeats: 20,
    });
    expect(host.querySelectorAll('.absolute.overflow-hidden')).toHaveLength(3);
    expect(host.textContent).toContain('minimum-width');
    expect(host.textContent).not.toContain('clip-500');
    render({ visibleStartBeats: 5000, visibleEndBeats: 5010 });
    expect(host.querySelectorAll('.absolute.overflow-hidden')).toHaveLength(2);
    expect(host.textContent).toContain('clip-500');
    expect(group.layers[0]!.items).toHaveLength(1001);
    act(() => root.unmount());
  });

  it('keeps an active drag mounted outside the viewport and cancels without a durable edit', () => {
    const group = makeTrackGroup([makeItem('dragged', 2, 2), makeItem('distant', 500, 2)]);
    const { host, root, surface, render } = renderTrackCanvas(group, [group], {
      totalBeats: 1000,
      visibleStartBeats: 0,
      visibleEndBeats: 20,
    });
    act(() => {
      mouse(surface, 'mousedown', 62, 20);
      mouse(window, 'mousemove', 87, 20);
    });
    render({ visibleStartBeats: 490, visibleEndBeats: 520 });
    expect(host.textContent).toContain('dragged');
    expect(host.textContent).toContain('distant');
    act(() => window.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true })));
    expect(host.textContent).not.toContain('dragged');
    expect(useScoreSelectionStore.getState().gestureProjection).toBeNull();
    expect(useProjectStore.getState().applyProjectDocumentPatch).not.toHaveBeenCalled();
    act(() => root.unmount());
  });

  it('offers Machine as the only consolidated creation choice on a Track', async () => {
    const { root, surface } = renderTrackCanvas(makeTrackGroup([]));
    try {
      act(() => mouse(surface, 'contextmenu', 100, 15));
      clickContextMenuItem('Add SoundObject');
      const labels = Array.from(document.querySelectorAll<HTMLElement>('[role="menuitem"]')).map(
        (item) => item.textContent?.trim(),
      );
      expect(labels).toContain('Machine');
      expect(labels).not.toContain('Sound');
      expect(labels).not.toContain('ObjectBuilder');
      clickContextMenuItem('Machine');
      await act(async () => {
        await Promise.resolve();
      });
      expect(useProjectStore.getState().applyProjectDocumentPatch).toHaveBeenCalledWith(
        expect.objectContaining({
          score: expect.objectContaining({
            type: 'addTrackItem',
            item: expect.objectContaining({ objectType: 'Machine' }),
          }),
        }),
        { label: 'Add Machine' },
      );
    } finally {
      act(() => root.unmount());
    }
  });

  it('refreshes physical frame snapping when only later tempo points change', async () => {
    const group = makeTrackGroup([makeItem('track-object', 90, 2)]);
    const meterMap = { entries: [{ measure: 1, numBeats: 4, beatLength: 4, startBeat: 0 }] };
    const tempoMap = {
      enabled: true,
      visible: false,
      points: [
        { beat: 0, tempo: 60, curveType: 'constant' as const },
        { beat: 30, tempo: 60, curveType: 'constant' as const },
      ],
    };
    const { root, surface, render } = renderTrackCanvas(group, [group], {
      totalBeats: 100,
      snapEnabled: true,
      snapValue: 'FRAME',
      tempo: 60,
      smpteFrameRate: 29.97,
      meterMap,
      tempoMap,
    });
    try {
      render({
        tempoMap: {
          ...tempoMap,
          points: [tempoMap.points[0], { ...tempoMap.points[1], tempo: 120 }],
        },
      });
      act(() => {
        mouse(surface, 'mousedown', 90 * 25 + 12, 20);
        mouse(window, 'mousemove', 90.13 * 25 + 12, 20);
        mouse(window, 'mouseup', 90.13 * 25 + 12, 20);
      });
      const applyPatch = useProjectStore.getState().applyProjectDocumentPatch as ReturnType<
        typeof vi.fn
      >;
      expect(applyPatch).toHaveBeenCalledWith(
        {
          score: {
            type: 'moveScoreObjects',
            moves: [expect.objectContaining({ targetStartBeats: expect.closeTo(90.12, 10) })],
          },
        },
        expect.objectContaining({
          gestureId: expect.any(String),
          label: 'Move Audio Clip',
          phase: 'single',
        }),
      );
      applyPatch.mockClear();
      act(() => mouse(surface, 'contextmenu', 94.13 * 25, 15));
      clickContextMenuItem('Add SoundObject');
      clickContextMenuItem('GenericScore');
      await act(async () => {
        await Promise.resolve();
      });
      expect(applyPatch).toHaveBeenCalledWith(
        expect.objectContaining({
          score: expect.objectContaining({
            type: 'addTrackItem',
            startBeats: expect.closeTo(94.124, 10),
          }),
        }),
        { label: 'Add Score Object' },
      );
    } finally {
      act(() => root.unmount());
    }
  });

  it('settles an instrument edit before adding a Track SoundObject with the current revision', async () => {
    const flushPendingPatches = vi.fn(async () => {
      acceptProjectDocumentRevision(1, 3);
    });
    useProjectStore.setState({ flushPendingPatches });
    const { root, surface } = renderTrackCanvas(makeTrackGroup([]));

    act(() => mouse(surface, 'contextmenu', 100, 15));
    clickContextMenuItem('Add SoundObject');
    clickContextMenuItem('GenericScore');
    await act(async () => {
      await flushPendingPatches.mock.results[0]?.value;
    });

    const applyPatch = useProjectStore.getState().applyProjectDocumentPatch as ReturnType<
      typeof vi.fn
    >;
    expect(flushPendingPatches).toHaveBeenCalledOnce();
    expect(applyPatch).toHaveBeenCalledWith(
      expect.objectContaining({
        score: expect.objectContaining({
          type: 'addTrackItem',
          track: expect.objectContaining({ projectRevision: 3 }),
        }),
      }),
      { label: 'Add Score Object' },
    );
    act(() => root.unmount());
  });
  it('uses the topmost overlapping item and correct row hit target', () => {
    const layers = [
      makeLayer([makeItem('bottom', 0, 4), makeItem('top', 1, 2)]),
      makeLayer([makeItem('other-row', 0, 1)]),
    ];

    expect(findTimelineLayerAtY(layers, 23, 22)?.layerIndex).toBe(1);
    const hit = findTimelineHit(layers, 1.5, 10, 20, 22);
    expect(hit?.item.objectId).toBe('top');
    expect(hit?.itemIndex).toBe(1);
  });

  it('supports marquee intersection and floor/nearest snapping', () => {
    const item = makeItem('selected', 2, 2);
    expect(
      selectionIntersectsTimelineItem(item, 22, 22, {
        left: 3,
        right: 4,
        top: 10,
        bottom: 30,
      }),
    ).toBe(true);
    expect(
      selectionIntersectsTimelineItem(item, 44, 22, {
        left: 3,
        right: 4,
        top: 10,
        bottom: 30,
      }),
    ).toBe(false);
    expect(snapTimelineBeat(1.7, true, 0.5, 'floor')).toBe(1.5);
    expect(snapTimelineBeat(1.7, true, 0.5, 'nearest')).toBe(1.5);
    expect(snapTimelineBeat(1.8, true, 0.5, 'nearest')).toBe(2);
  });

  it('derives drag movement from the local timeline coordinate', () => {
    expect(timelinePointerDeltaBeats(460, 3, 100)).toBeCloseTo(1.6);
  });

  it('focuses the Track from empty timeline and contained-object selections', () => {
    const group = makeTrackGroup([makeItem('track-object', 1, 2)]);
    const { root, surface } = renderTrackCanvas(group);

    act(() => {
      mouse(surface, 'mousedown', 300, 15);
      mouse(window, 'mouseup', 300, 15);
    });
    expect(useMidiRoutingStore.getState().focusedTarget).toMatchObject({
      kind: 'track',
      projectSessionId: 1,
      rootGroupId: 'track-group',
      trackId: 'track-row',
      displayName: 'Track Row',
    });

    act(() => {
      useMidiRoutingStore.getState().clearFocusForProjectSession();
      mouse(surface, 'mousedown', 30, 15);
      mouse(window, 'mouseup', 30, 15);
    });
    expect(useMidiRoutingStore.getState().focusedTarget).toMatchObject({
      kind: 'track',
      rootGroupId: 'track-group',
      trackId: 'track-row',
    });

    act(() => root.unmount());
  });

  it.each([
    ['Command', { metaKey: true }],
    ['Control', { ctrlKey: true }],
  ] as const)(
    'leaves %s+Shift+A available for the native audition accelerator',
    (_label, modifiers) => {
      const group = makeTrackGroup([
        makeItem('selected-object', 1, 2),
        makeItem('other-object', 5, 2),
      ]);
      const { root, surface } = renderTrackCanvas(group);

      act(() => {
        useScoreSelectionStore.getState().setSelection([
          {
            objectId: 'selected-object',
            editorTarget: group.layers[0]!.items[0]!.editorTarget,
          },
        ]);
      });

      const event = new KeyboardEvent('keydown', {
        bubbles: true,
        cancelable: true,
        key: 'a',
        shiftKey: true,
        ...modifiers,
      });
      act(() => surface.dispatchEvent(event));

      expect(event.defaultPrevented).toBe(false);
      expect([...useScoreSelectionStore.getState().selectedObjectIds]).toEqual(['selected-object']);
      act(() => root.unmount());
    },
  );

  it.each([
    ['Command', { metaKey: true }],
    ['Control', { ctrlKey: true }],
  ] as const)(
    'pastes the ScoreObject buffer at an empty Track location on %s-click',
    (_label, modifiers) => {
      useScoreSelectionStore.setState({
        clipboard: [
          {
            ...makeItem('copied-object', 1, 2),
            layerIndex: 0,
            groupId: 'source-group',
          },
        ],
      });
      const group = makeTrackGroup([]);
      const { root, surface } = renderTrackCanvas(group);

      act(() => mouse(surface, 'mousedown', 100, 15, modifiers));

      const applyPatch = useProjectStore.getState().applyProjectDocumentPatch as ReturnType<
        typeof vi.fn
      >;
      expect(applyPatch).toHaveBeenCalledWith({
        score: {
          type: 'addTrackItem',
          track: {
            rootGroupId: 'track-group',
            trackId: 'track-row',
            projectSessionId: 1,
            projectRevision: 1,
          },
          item: expect.objectContaining({ objectType: 'GenericScore', name: 'copied-object' }),
          startBeats: 4,
        },
      });
      act(() => root.unmount());
    },
  );

  it('does not reselect a PianoRoll when double-click opens its existing editor', () => {
    const select = vi.fn(originalSelect);
    const openPanel = vi.fn();
    useScoreSelectionStore.setState({ select });
    useWorkbenchStore.setState({ openPanel } as Partial<
      ReturnType<typeof useWorkbenchStore.getState>
    >);
    const pianoRoll = {
      ...makeItem('piano-roll', 1, 2),
      objectType: 'PianoRoll',
      editorTarget: {
        ...makeItem('piano-roll', 1, 2).editorTarget!,
        selectedObjectType: 'PianoRoll',
        editorObjectType: 'PianoRoll',
      },
    };
    const group = makeTrackGroup([pianoRoll]);
    const { root, surface } = renderTrackCanvas(group);

    act(() => {
      mouse(surface, 'mousedown', 30, 15);
      mouse(window, 'mouseup', 30, 15);
      mouse(surface, 'dblclick', 30, 15);
    });

    expect(select).toHaveBeenCalledTimes(1);
    expect(openPanel).toHaveBeenCalledWith('ScoreObjectEditorTopComponent');
    act(() => root.unmount());
  });

  it('positions each rendered bar exactly once', () => {
    const group = makeTrackGroup([makeItem('track-object', 2, 2)]);
    const { host, root } = renderTrackCanvas(group);
    const bar = Array.from(host.querySelectorAll('div')).find(
      (element) => element.style.left === '50px',
    );
    expect(bar).toBeTruthy();
    expect(bar?.parentElement?.style.left).toBe('');
    act(() => root.unmount());
  });

  it('moves a mixed Track/SoundObject selection by one shared pointer delta', () => {
    const sound = makeSoundGroup([makeItem('sound-object', 1, 2)]);
    const track = makeTrackGroup([makeItem('track-object', 2, 2)]);
    const { root, surface } = renderTrackCanvas(track, [sound, track]);
    act(() => {
      useScoreSelectionStore.getState().setSelection([
        { objectId: 'sound-object', editorTarget: sound.layers[0]!.items[0]!.editorTarget },
        { objectId: 'track-object', editorTarget: track.layers[0]!.items[0]!.editorTarget },
      ]);
    });

    act(() => {
      mouse(surface, 'mousedown', 62, 20);
      mouse(window, 'mousemove', 87, 20);
      mouse(window, 'mouseup', 87, 20);
    });

    const applyPatch = useProjectStore.getState().applyProjectDocumentPatch as ReturnType<
      typeof vi.fn
    >;
    expect(applyPatch).toHaveBeenCalledWith(
      {
        score: {
          type: 'moveScoreObjects',
          moves: expect.arrayContaining([
            expect.objectContaining({ targetStartBeats: 2, targetGroupId: 'sound-group' }),
            expect.objectContaining({ targetStartBeats: 3, targetGroupId: 'track-group' }),
          ]),
        },
      },
      expect.objectContaining({
        gestureId: expect.any(String),
        label: 'Move 2 Audio Clips',
        phase: 'single',
      }),
    );
    act(() => root.unmount());
  });

  it('leaves shared score and dirty state unchanged during drag move until commit, and clears projection on cancel', () => {
    const track = makeTrackGroup([makeItem('track-object', 2, 2)]);
    const { root, surface } = renderTrackCanvas(track, [track]);
    act(() => {
      useScoreSelectionStore
        .getState()
        .setSelection([
          { objectId: 'track-object', editorTarget: track.layers[0]!.items[0]!.editorTarget },
        ]);
    });

    const applyPatch = useProjectStore.getState().applyProjectDocumentPatch as ReturnType<
      typeof vi.fn
    >;
    applyPatch.mockClear();

    // Start drag
    act(() => {
      mouse(surface, 'mousedown', 62, 20);
      mouse(window, 'mousemove', 87, 20);
    });

    // During drag: gesture projection is active, but shared score patch has not been called
    expect(useScoreSelectionStore.getState().gestureProjection).not.toBeNull();
    expect(
      useScoreSelectionStore.getState().gestureProjection?.objects['track-object']?.startBeats,
    ).toBe(3);
    expect(applyPatch).not.toHaveBeenCalled();

    // Cancel gesture via Escape
    act(() => {
      window.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }));
    });

    // Projection is cleared and patch was never committed
    expect(useScoreSelectionStore.getState().gestureProjection).toBeNull();
    expect(applyPatch).not.toHaveBeenCalled();

    // Drag again and commit on release
    act(() => {
      mouse(surface, 'mousedown', 62, 20);
      mouse(window, 'mousemove', 87, 20);
    });
    expect(useScoreSelectionStore.getState().gestureProjection).not.toBeNull();
    expect(applyPatch).not.toHaveBeenCalled();

    act(() => {
      mouse(window, 'mouseup', 87, 20);
    });

    expect(useScoreSelectionStore.getState().gestureProjection).toBeNull();
    expect(applyPatch).toHaveBeenCalledTimes(1);
    expect(applyPatch).toHaveBeenCalledWith(
      {
        score: {
          type: 'moveScoreObjects',
          moves: [expect.objectContaining({ targetStartBeats: 3, targetGroupId: 'track-group' })],
        },
      },
      expect.objectContaining({
        label: 'Move Audio Clip',
        phase: 'single',
      }),
    );
    act(() => root.unmount());
  });

  it('unmounts during active drag and discards local preview, clearing gesture projection (T039)', () => {
    const track = makeTrackGroup([makeItem('track-object', 2, 2)]);
    const { root, surface } = renderTrackCanvas(track, [track]);
    act(() => {
      useScoreSelectionStore
        .getState()
        .setSelection([
          { objectId: 'track-object', editorTarget: track.layers[0]!.items[0]!.editorTarget },
        ]);
    });

    const applyPatch = useProjectStore.getState().applyProjectDocumentPatch as ReturnType<
      typeof vi.fn
    >;
    applyPatch.mockClear();

    // Start drag
    act(() => {
      mouse(surface, 'mousedown', 62, 20);
      mouse(window, 'mousemove', 87, 20);
    });

    expect(useScoreSelectionStore.getState().gestureProjection).not.toBeNull();
    expect(applyPatch).not.toHaveBeenCalled();

    // Editor closure / unmount
    act(() => {
      root.unmount();
    });

    // Projection is discarded and cleared without commit
    expect(useScoreSelectionStore.getState().gestureProjection).toBeNull();
    expect(applyPatch).not.toHaveBeenCalled();
  });

  it('cancels drag on pointercancel and discards projection without commit (T039)', () => {
    const track = makeTrackGroup([makeItem('track-object', 2, 2)]);
    const { root, surface } = renderTrackCanvas(track, [track]);
    act(() => {
      useScoreSelectionStore
        .getState()
        .setSelection([
          { objectId: 'track-object', editorTarget: track.layers[0]!.items[0]!.editorTarget },
        ]);
    });

    const applyPatch = useProjectStore.getState().applyProjectDocumentPatch as ReturnType<
      typeof vi.fn
    >;
    applyPatch.mockClear();

    // Start drag
    act(() => {
      mouse(surface, 'mousedown', 62, 20);
      mouse(window, 'mousemove', 87, 20);
    });

    expect(useScoreSelectionStore.getState().gestureProjection).not.toBeNull();

    // Deliver pointercancel
    act(() => {
      window.dispatchEvent(new Event('pointercancel', { bubbles: true }));
    });

    expect(useScoreSelectionStore.getState().gestureProjection).toBeNull();
    expect(applyPatch).not.toHaveBeenCalled();
    act(() => root.unmount());
  });

  it('fences drag move and release on session mismatch (T035)', () => {
    const track = makeTrackGroup([makeItem('track-object', 2, 2)]);
    const { root, surface } = renderTrackCanvas(track, [track]);
    act(() => {
      useScoreSelectionStore
        .getState()
        .setSelection([
          { objectId: 'track-object', editorTarget: track.layers[0]!.items[0]!.editorTarget },
        ]);
    });

    const applyPatch = useProjectStore.getState().applyProjectDocumentPatch as ReturnType<
      typeof vi.fn
    >;
    applyPatch.mockClear();

    // Start drag
    act(() => {
      mouse(surface, 'mousedown', 62, 20);
    });

    const origSessionId = useProjectStore.getState().sessionId;
    useProjectStore.setState({ sessionId: origSessionId + 10 });

    act(() => {
      mouse(window, 'mousemove', 100, 20);
      mouse(window, 'mouseup', 100, 20);
    });

    expect(applyPatch).not.toHaveBeenCalled();
    expect(useScoreSelectionStore.getState().gestureProjection).toBeNull();

    useProjectStore.setState({ sessionId: origSessionId });
    act(() => root.unmount());
  });

  it('marquee-selects Track items and restores AudioClip fade handles on rollover', () => {
    const group = makeTrackGroup([
      makeItem('track-object', 1, 1),
      makeAudioItem('audio-object', 3, 2),
    ]);
    const { host, root, surface } = renderTrackCanvas(group);

    act(() => {
      mouse(surface, 'mousedown', 0, 5);
      mouse(window, 'mousemove', 60, 35);
      mouse(window, 'mouseup', 60, 35);
    });
    expect([...useScoreSelectionStore.getState().selectedObjectIds]).toEqual(['track-object']);

    act(() => mouse(surface, 'mousemove', 80, 15));
    expect(host.querySelector('[data-fade-handle="in"]')).toBeTruthy();
    expect(host.querySelector('[data-fade-handle="out"]')).toBeTruthy();
    act(() => root.unmount());
  });

  it('settles a fitted left trim or source slip once and discards a trim after selection changes', () => {
    const item = makeAudioItem('fitted', 2, 4);
    if (item.barRenderer.kind !== 'audioClip') throw new Error('Expected AudioClip bar');
    Object.assign(item.barRenderer, {
      excerpt: { mode: 'sync', endSeconds: 8, sourceBpm: 120 },
      sourceStartSeconds: 6,
      sourceDurationSeconds: 10,
      edgeOffsets: { left: -2, right: 4 },
    });
    const group = makeTrackGroup([item]);
    const { root, surface } = renderTrackCanvas(group);
    const target = group.layers[0]!.items[0]!.editorTarget;
    const selectItem = () =>
      act(() =>
        useScoreSelectionStore
          .getState()
          .setSelection([{ objectId: item.objectId, editorTarget: target }]),
      );
    selectItem();
    const applyPatch = vi.mocked(useProjectStore.getState().applyProjectDocumentPatch);
    act(() => {
      mouse(surface, 'mousedown', 51, 20);
      mouse(window, 'mousemove', 76, 20);
    });
    expect(applyPatch).not.toHaveBeenCalled();
    expect(useScoreSelectionStore.getState().gestureProjection?.objects.fitted).toMatchObject({
      startBeats: 3,
      durationBeats: 3,
    });
    act(() => useScoreSelectionStore.getState().setSelection([]));
    act(() => mouse(window, 'mouseup', 76, 20));
    expect(applyPatch).not.toHaveBeenCalled();
    expect(useScoreSelectionStore.getState().gestureProjection).toBeNull();

    selectItem();
    act(() => {
      mouse(surface, 'mousedown', 51, 20);
      mouse(window, 'mousemove', 76, 20);
      mouse(window, 'mouseup', 76, 20);
    });
    expect(applyPatch).toHaveBeenCalledExactlyOnceWith(
      { score: { type: 'editAudioClipTiming', target, edit: { kind: 'leftEdge', beat: 3 } } },
      expect.objectContaining({ label: 'Trim Audio Clip', phase: 'single' }),
    );

    applyPatch.mockClear();
    act(() => {
      mouse(surface, 'mousedown', 95, 20, { altKey: true });
      mouse(window, 'mousemove', 120, 20);
      mouse(window, 'mouseup', 120, 20);
    });
    expect(applyPatch).toHaveBeenCalledExactlyOnceWith(
      { score: { type: 'editAudioClipTiming', target, edit: { kind: 'slip', startSeconds: 5.5 } } },
      expect.objectContaining({ label: 'Slip Audio Clip', phase: 'single' }),
    );

    applyPatch.mockClear();
    act(() => {
      mouse(surface, 'mousedown', 95, 20);
      mouse(window, 'mousemove', 120, 20);
      mouse(window, 'mouseup', 120, 20);
    });
    expect(applyPatch).toHaveBeenCalledExactlyOnceWith(
      {
        score: {
          type: 'moveScoreObjects',
          moves: [expect.objectContaining({ targetStartBeats: 3 })],
        },
      },
      expect.objectContaining({ phase: 'single' }),
    );
    act(() => root.unmount());
  });

  it('drags an AudioClip fade handle and commits the fade in seconds', () => {
    const group = makeTrackGroup([makeAudioItem('audio-object', 3, 2)]);
    group.audioClipTempoMap = {
      enabled: true,
      visible: false,
      points: [{ beat: 0, tempo: 120, curveType: 'constant' }],
    };
    const { host, root, surface } = renderTrackCanvas(group);

    act(() => mouse(surface, 'mousemove', 80, 15));
    const fadeIn = host.querySelector('[data-fade-handle="in"]') as HTMLDivElement;
    expect(fadeIn).toBeTruthy();

    act(() => {
      mouse(fadeIn, 'mousedown', 88, 4);
      mouse(window, 'mousemove', 113, 4);
      mouse(window, 'mouseup', 113, 4);
    });

    const applyPatch = useProjectStore.getState().applyProjectDocumentPatch as ReturnType<
      typeof vi.fn
    >;
    expect(applyPatch).toHaveBeenCalledWith(
      {
        score: {
          type: 'updateTypeSpecificEditor',
          target: group.layers[0]!.items[0]!.editorTarget,
          patch: { fadeIn: 0.75 },
        },
      },
      expect.objectContaining({
        gestureId: expect.any(String),
        label: 'Edit Audio Fade',
        phase: 'single',
      }),
    );
    act(() => root.unmount());
  });

  it('commits a bounded fade drag at the actual timeline onset under Global Score tempo', () => {
    const item = makeAudioItem('bounded', 8, 4);
    if (item.barRenderer.kind !== 'audioClip') throw new Error('Missing AudioClip fixture');
    item.barRenderer.excerpt = { mode: 'original', endSeconds: 3 };
    item.barRenderer.sourceStartSeconds = 1;
    const group = makeTrackGroup([item]);
    group.audioClipTempoMap = {
      enabled: true,
      visible: false,
      points: [
        { beat: 0, tempo: 60, curveType: 'constant' },
        { beat: 4, tempo: 120, curveType: 'constant' },
      ],
    };
    const { host, root, surface } = renderTrackCanvas(group, [group], { tempo: 60 });
    act(() => mouse(surface, 'mousemove', 212, 15));
    const fadeIn = host.querySelector('[data-fade-handle="in"]');
    expect(fadeIn).toBeTruthy();
    act(() => {
      mouse(fadeIn!, 'mousedown', 213, 4);
      mouse(window, 'mousemove', 238, 4);
      mouse(window, 'mouseup', 238, 4);
    });
    expect(useProjectStore.getState().applyProjectDocumentPatch).toHaveBeenCalledWith(
      {
        score: {
          type: 'updateTypeSpecificEditor',
          target: expect.objectContaining(item.editorTarget!),
          patch: { fadeIn: 0.75 },
        },
      },
      expect.objectContaining({ label: 'Edit Audio Fade', phase: 'single' }),
    );
    act(() => root.unmount());
  });

  it.each([
    { side: 'in', field: 'fadeIn', dragPixels: 25, seconds: 1.25 },
    { side: 'out', field: 'fadeOut', dragPixels: -25, seconds: 0.75 },
  ])(
    'commits the legacy fade-$side using the clock at its anchor',
    ({ side, field, dragPixels, seconds }) => {
      const item = makeAudioItem('legacy-audio', 3, 4);
      const group = makeTrackGroup([item]);
      group.audioClipTempoMap = {
        enabled: true,
        visible: false,
        points: [
          { beat: 0, tempo: 60, curveType: 'constant' },
          { beat: 4, tempo: 120, curveType: 'constant' },
        ],
      };
      const { host, root, surface } = renderTrackCanvas(group, [group], { tempo: 60 });
      act(() => mouse(surface, 'mousemove', 100, 15));
      const handle = host.querySelector(`[data-fade-handle="${side}"]`);
      expect(handle).toBeTruthy();
      act(() => {
        mouse(handle!, 'mousedown', 110, 4);
        mouse(window, 'mousemove', 110 + dragPixels, 4);
        mouse(window, 'mouseup', 110 + dragPixels, 4);
      });
      expect(useProjectStore.getState().applyProjectDocumentPatch).toHaveBeenCalledExactlyOnceWith(
        {
          score: {
            type: 'updateTypeSpecificEditor',
            target: expect.objectContaining(item.editorTarget!),
            patch: { [field]: seconds },
          },
        },
        expect.objectContaining({ label: 'Edit Audio Fade', phase: 'single' }),
      );
      act(() => root.unmount());
    },
  );

  it('shows the Track background selection commands', () => {
    const group = makeTrackGroup([makeItem('track-object', 1, 1)]);
    const { root, surface } = renderTrackCanvas(group);

    act(() => mouse(surface, 'contextmenu', 200, 15));
    const menuText = document.body.textContent ?? '';
    expect(menuText).toContain('Select Layer');
    expect(menuText).toContain('Select All Before');
    expect(menuText).toContain('Select All After');
    act(() => root.unmount());
  });

  it('imports a context-normalized SoundObject with top-level Track timing', async () => {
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
    const group = makeTrackGroup([]);
    const { root, surface } = renderTrackCanvas(group);

    act(() => mouse(surface, 'contextmenu', 100, 15));
    clickContextMenuItem('Import…');
    await act(async () => {
      await Promise.resolve();
      await Promise.resolve();
    });

    const applyPatch = useProjectStore.getState().applyProjectDocumentPatch as ReturnType<
      typeof vi.fn
    >;
    expect(applyPatch).toHaveBeenCalledWith({
      score: {
        type: 'addTrackItem',
        track: {
          rootGroupId: 'track-group',
          trackId: 'track-row',
          projectSessionId: 1,
          projectRevision: 1,
        },
        item: {
          name: 'Imported BBF',
          durationBeats: 9,
          startTimeBase: 'BBF',
          durationTimeBase: 'BBF',
          backgroundColor: 0x336699,
          objectType: 'GenericScore',
          serializedXml,
        },
        startBeats: 4,
      },
    });

    act(() => root.unmount());
  });

  it('selects Track layers and timeline boundaries from the empty-area menu', () => {
    const trackGroup = makeTrackGroup([
      makeItem('track-before', 0, 1),
      makeItem('track-after', 6, 1),
    ]);
    const soundGroup = makeSoundGroup([
      makeItem('sound-before', 1, 1),
      makeItem('sound-after', 5, 1),
    ]);
    const { root, surface } = renderTrackCanvas(trackGroup, [soundGroup, trackGroup]);

    act(() => {
      mouse(surface, 'contextmenu', 200, 15);
    });
    clickContextMenuItem('Select Layer');
    expect([...useScoreSelectionStore.getState().selectedObjectIds]).toEqual([
      'track-before',
      'track-after',
    ]);

    act(() => {
      mouse(surface, 'contextmenu', 100, 15);
    });
    clickContextMenuItem('Select All Before');
    expect([...useScoreSelectionStore.getState().selectedObjectIds]).toEqual([
      'sound-before',
      'track-before',
    ]);

    act(() => {
      mouse(surface, 'contextmenu', 100, 15);
    });
    clickContextMenuItem('Select All After');
    expect([...useScoreSelectionStore.getState().selectedObjectIds]).toEqual([
      'sound-after',
      'track-after',
    ]);

    act(() => root.unmount());
  });

  it('shows the requested Track object actions from Replace downward', () => {
    const group = makeTrackGroup([makeItem('track-object', 1, 1)]);
    const { root, surface } = renderTrackCanvas(group);

    act(() => mouse(surface, 'contextmenu', 30, 15));
    const menuText = document.body.textContent ?? '';
    for (const label of [
      'Replace with SoundObject in Buffer',
      'Follow the Leader',
      'Reverse',
      'Align',
      'Shift…',
      'Set Subjective Time to Objective Time',
      'Cut',
      'Copy',
      'Remove',
      'Set Color…',
      'Export…',
    ]) {
      expect(menuText).toContain(label);
    }
    act(() => root.unmount());
  });

  it.each(['Enter', ' '])(
    'opens item actions for plain %j and leaves modified shortcuts available',
    (key) => {
      const group = makeTrackGroup([makeItem('track-object', 1, 1)]);
      const { root, host } = renderTrackCanvas(group);
      const bar = host.querySelector<HTMLElement>('[data-track-item-actions="track-object"]')!;
      try {
        for (const modifier of ['altKey', 'ctrlKey', 'metaKey', 'shiftKey'] as const) {
          const event = new KeyboardEvent('keydown', {
            key,
            [modifier]: true,
            bubbles: true,
            cancelable: true,
          });
          act(() => bar.dispatchEvent(event));
          expect(event.defaultPrevented).toBe(false);
          expect(document.querySelector('[role="menu"]')).toBeNull();
        }
        const event = new KeyboardEvent('keydown', { key, bubbles: true, cancelable: true });
        act(() => bar.dispatchEvent(event));
        expect(event.defaultPrevented).toBe(true);
        expect(document.querySelector('[role="menu"]')).not.toBeNull();
      } finally {
        act(() => root.unmount());
      }
    },
  );

  it('applies successive picker colors to every selected Track SoundObject', async () => {
    for (const element of [document.documentElement, document.body]) {
      Object.defineProperty(element, 'clientWidth', { configurable: true, get: () => 1024 });
      Object.defineProperty(element, 'clientHeight', { configurable: true, get: () => 768 });
    }
    const group = makeTrackGroup([
      makeItem('track-object', 1, 1),
      makeItem('track-object-2', 3, 1),
    ]);
    const { host, root, surface } = renderTrackCanvas(group);
    act(() => {
      useScoreSelectionStore.getState().setSelection(
        group.layers[0]!.items.map((item) => ({
          objectId: item.objectId,
          editorTarget: item.editorTarget,
        })),
      );
    });

    act(() => mouse(surface, 'contextmenu', 30, 15));
    const setColor = Array.from(document.querySelectorAll<HTMLElement>('[role="menuitem"]')).find(
      (item) => item.textContent === 'Set Color…',
    )!;
    await act(async () => {
      setColor.click();
      await Promise.resolve();
    });

    const input = document.querySelector<HTMLInputElement>('[aria-label="Hex color"]')!;
    await act(async () => {
      input.value = '#123456';
      input.dispatchEvent(new Event('input', { bubbles: true }));
      input.value = '#654321';
      input.dispatchEvent(new Event('input', { bubbles: true }));
      await Promise.resolve();
      await Promise.resolve();
    });

    const picker = document.querySelector<HTMLElement>('[role="dialog"]')!;
    await vi.waitFor(() => expect(picker.dataset.placement).toBe('bottom'));
    expect(picker.dataset.placement).toBe('bottom');
    expect(Number.parseFloat(picker.style.top)).toBeGreaterThanOrEqual(52);
    expect(document.querySelector('[role="dialog"]')).toBeTruthy();

    const applyPatch = useProjectStore.getState().applyProjectDocumentPatch as ReturnType<
      typeof vi.fn
    >;
    expect(applyPatch).toHaveBeenCalledWith({
      score: {
        type: 'updateSharedProperties',
        target: group.layers[0]!.items[0]!.editorTarget,
        patch: { backgroundColor: 0x123456 },
      },
    });
    expect(applyPatch).toHaveBeenCalledWith({
      score: {
        type: 'updateSharedProperties',
        target: group.layers[0]!.items[1]!.editorTarget,
        patch: { backgroundColor: 0x123456 },
      },
    });
    expect(applyPatch).toHaveBeenCalledWith({
      score: {
        type: 'updateSharedProperties',
        target: group.layers[0]!.items[0]!.editorTarget,
        patch: { backgroundColor: 0x654321 },
      },
    });
    expect(applyPatch).toHaveBeenCalledWith({
      score: {
        type: 'updateSharedProperties',
        target: group.layers[0]!.items[1]!.editorTarget,
        patch: { backgroundColor: 0x654321 },
      },
    });
    act(() => root.unmount());
  });

  it('shares a copied Track SoundObject with library paste destinations', () => {
    const group = makeTrackGroup([makeItem('track-object', 1, 1)]);
    const { root, surface } = renderTrackCanvas(group);
    act(() => {
      useScoreSelectionStore.getState().setSelection([
        {
          objectId: 'track-object',
          editorTarget: group.layers[0]!.items[0]!.editorTarget,
        },
      ]);
    });
    act(() => {
      surface.dispatchEvent(
        new KeyboardEvent('keydown', {
          bubbles: true,
          metaKey: true,
          key: 'c',
        }),
      );
    });

    expect(useLibraryStore.getState().captureScoreSoundObject).toHaveBeenCalledWith({
      projectSessionId: 1,
      projectRevision: 1,
      selectionId: 'track-object',
      location: { rootGroupIndex: 1, containerPath: [], layerIndex: 0, objectIndex: 0 },
    });
    expect(useScoreSelectionStore.getState().clipboard).toHaveLength(1);
    act(() => root.unmount());
  });

  it('removes a cut Track SoundObject only after the portable buffer capture succeeds', async () => {
    let resolveCapture: ((captured: boolean) => void) | undefined;
    useLibraryStore.setState({
      captureScoreSoundObject: vi.fn().mockImplementation(
        () =>
          new Promise<boolean>((resolve) => {
            resolveCapture = resolve;
          }),
      ),
    });
    const group = makeTrackGroup([makeItem('track-object', 1, 1)]);
    const { root, surface } = renderTrackCanvas(group);
    act(() => {
      useScoreSelectionStore.getState().setSelection([
        {
          objectId: 'track-object',
          editorTarget: group.layers[0]!.items[0]!.editorTarget,
        },
      ]);
    });
    act(() => {
      surface.dispatchEvent(
        new KeyboardEvent('keydown', {
          bubbles: true,
          metaKey: true,
          key: 'x',
        }),
      );
    });

    const applyPatch = useProjectStore.getState().applyProjectDocumentPatch as ReturnType<
      typeof vi.fn
    >;
    expect(applyPatch).not.toHaveBeenCalled();
    await act(async () => resolveCapture?.(true));
    expect(applyPatch).toHaveBeenCalledWith({
      score: {
        type: 'removeScoreObjects',
        targets: [group.layers[0]!.items[0]!.editorTarget],
      },
    });
    act(() => root.unmount());
  });

  it('keeps selection state accessible without highlighting the track timeline row', () => {
    useLayerSelectionStore.getState().clear();
    const group = makeTrackGroup([makeItem('track-object', 1, 1)]);
    const { root, host } = renderTrackCanvas(group);

    const row = host.querySelector<HTMLElement>('[data-timeline-layer-row]')!;
    expect(row).toBeTruthy();
    expect(row.getAttribute('aria-selected')).toBe('false');
    expect(row.style.backgroundColor).toBe('var(--color-app-canvas)');
    expect(row.className).toContain('border-app-timeline-divider');
    expect(row.className).not.toContain('bg-app-selection');

    // Layer select the track row
    act(() => {
      useLayerSelectionStore.getState().selectSingle(
        'track-group:track-row',
        [
          {
            scopeKey: 'test',
            groupId: 'track-group',
            groupType: 'track',
            layerSelectionId: 'track-row',
            layerId: 'track-row',
            localIndex: 0,
            globalIndex: 0,
            layer: group.layers[0]!,
          },
        ],
        'test',
      );
    });

    expect(row.getAttribute('aria-selected')).toBe('true');
    expect(row.dataset.selectedLayer).toBe('true');
    expect(row.className).not.toContain('border-l-app-accent');
    expect(row.className).not.toContain('bg-app-selection');
    expect(row.style.backgroundColor).toBe('var(--color-app-canvas)');

    act(() => root.unmount());
    useLayerSelectionStore.getState().clear();
  });
});
