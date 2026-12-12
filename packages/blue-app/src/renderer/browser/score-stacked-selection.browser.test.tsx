import React from 'react';
import { act } from 'react';
import { createRoot, type Root } from 'react-dom/client';
import { afterEach, beforeEach, describe, expect, it } from 'vite-plus/test';
import LayerPanel from '../components/workbench/panels/score/LayerPanel';
import TrackLayerGroupCanvas from '../components/workbench/panels/score/layer-groups/TrackLayerGroupCanvas';
import {
  createScoreViewportScrollStore,
  ScoreViewportScrollProvider,
} from '../components/workbench/panels/score/score-viewport-scroll';
import {
  buildWaveformCacheKey,
  clearWaveformCache,
  setWaveformCacheEntry,
} from '../components/workbench/panels/score/bar-renderers/waveform-cache';
import type {
  PolyObjectLayerGroupSnapshot,
  ScoreRowObjectSnapshot,
  TrackLayerGroupSnapshot,
} from '../components/workbench/panels/score/types';
import { useProjectStore } from '../stores/project-store';
import { useScoreSelectionStore } from '../stores/score-selection-store';

const originalScore = useProjectStore.getState().score;

function createItem(objectId: string, rootGroupIndex: number): ScoreRowObjectSnapshot {
  return {
    objectId,
    objectType: 'JavaScriptObject',
    name: objectId,
    startBeats: 0,
    durationBeats: 4,
    startTimeBase: 'BEATS',
    durationTimeBase: 'BEATS',
    backgroundColor: 0xff404040,
    isContainer: false,
    editorTarget: {
      selectionId: objectId,
      selectedObjectType: 'JavaScriptObject',
      editorObjectType: 'JavaScriptObject',
      ownerKind: 'timeline',
      displayContext: 'timeline',
      location: {
        rootGroupIndex,
        containerPath: [],
        layerIndex: 0,
        objectIndex: 0,
      },
      supportsTimeBehavior: true,
      supportsRepeatPoint: true,
      supportsNoteProcessorChain: true,
    },
    barRenderer: {
      kind: 'letter',
      letter: 'J',
      labelLines: [objectId],
      timeBehavior: 'NONE',
      repeatPointBeats: null,
    },
  };
}

function createGroup(
  groupId: string,
  rootGroupIndex: number,
  layerHeights: number[],
): PolyObjectLayerGroupSnapshot {
  return {
    groupId,
    groupType: 'polyObject',
    name: 'SoundObject Layer Group',
    layerCount: layerHeights.length,
    isOpenableContainer: true,
    layers: layerHeights.map((height, layerIndex) => ({
      layerId: `${groupId}-layer-${layerIndex}`,
      name: `Layer ${layerIndex + 1}`,
      height,
      muted: false,
      solo: false,
      items: layerIndex === 0 ? [createItem(`${groupId}-item`, rootGroupIndex)] : [],
    })),
  };
}

function dispatchPrimaryMouseEvent(
  target: EventTarget,
  type: 'mousedown' | 'mouseup',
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

describe('stacked Score timeline selection', () => {
  let container: HTMLDivElement;
  let root: Root;

  beforeEach(() => {
    useScoreSelectionStore.getState().clearSelection();
    container = document.createElement('div');
    document.body.appendChild(container);
    root = createRoot(container);
  });

  afterEach(() => {
    act(() => root.unmount());
    container.remove();
    useProjectStore.setState({ score: originalScore });
    useScoreSelectionStore.getState().clearSelection();
  });

  it('draws wrapped Track waveforms at their timeline position when the Score is scrolled', async () => {
    const filePath = 'wave.wav';
    const waveformKey = 'scrolling-waveform';
    const item = createItem('audio-file', 0);
    const group: TrackLayerGroupSnapshot = {
      groupId: 'track',
      groupType: 'track',
      name: 'Track',
      layerCount: 1,
      defaultHeightIndex: 0,
      isOpenableContainer: false,
      layers: [
        {
          layerId: 'track-layer',
          layerKind: 'track',
          name: 'Track',
          height: 44,
          muted: false,
          solo: false,
          instrument: null,
          items: [
            {
              ...item,
              objectType: 'AudioFile',
              startBeats: 100,
              durationBeats: 300,
              barRenderer: {
                kind: 'audioFile',
                audioFilePath: filePath,
                waveformKey,
                labelLines: [],
              },
            },
            {
              ...item,
              objectId: 'audio-clip',
              objectType: 'AudioClip',
              startBeats: 100,
              durationBeats: 300,
              barRenderer: {
                kind: 'audioClip',
                audioFilePath: filePath,
                waveformKey,
                labelLines: [],
                fileStartTimeBeats: 0,
                audioDurationBeats: 300,
                looping: false,
                fadeInBeats: 0,
                fadeInType: 'LINEAR',
                fadeOutBeats: 0,
                fadeOutType: 'LINEAR',
              },
            },
            {
              ...item,
              objectId: 'frozen',
              objectType: 'FrozenSoundObject',
              startBeats: 100,
              durationBeats: 300,
              barRenderer: {
                kind: 'frozenSoundObject',
                frozenWaveFileName: filePath,
                waveformKey,
                labelLines: [],
                originalDurationBeats: 300,
                currentDurationBeats: 300,
              },
            },
          ],
        },
      ],
    };
    const viewport = createScoreViewportScrollStore(0, 0);
    viewport.setContainerWidth(100);
    viewport.setScrollLeft(500);
    const original = window.blueAPI;
    const { sessionId, filePath: projectPath } = useProjectStore.getState();
    const ownerKey = JSON.stringify([sessionId, projectPath, 'score', waveformKey, filePath]);
    window.blueAPI = { ...original, getAudioFileMetadata: async () => null };
    for (const key of [waveformKey, JSON.stringify([ownerKey, undefined])]) {
      setWaveformCacheEntry({
        key: buildWaveformCacheKey(key, 4),
        filePath,
        pixelSecond: 4,
        loading: false,
        channels: [{ min: Array(1200).fill(-1), max: Array(1200).fill(1) }],
      });
    }
    try {
      await act(async () =>
        root.render(
          <ScoreViewportScrollProvider store={viewport}>
            <TrackLayerGroupCanvas
              group={group}
              projectSessionId={1}
              projectRevision={1}
              scoreRootGroupId={group.groupId}
              scoreContainerPath={[]}
              pixelsPerBeat={4}
              totalBeats={500}
              snapEnabled={false}
              snapValue="BEAT"
              tempo={60}
              tempoMap={{ enabled: false, visible: false, points: [] }}
              smpteFrameRate={24}
              meterMap={{ entries: [] }}
            />
          </ScoreViewportScrollProvider>,
        ),
      );
      const canvases = [
        ...container.querySelectorAll<HTMLCanvasElement>('canvas[data-waveform-key]'),
      ];
      expect(canvases).toHaveLength(3);
      for (const canvas of canvases) {
        expect(canvas.style.left).toBe('100px');
        expect(canvas.style.width).toBe('100px');
        expect(canvas.getContext('2d')!.getImageData(0, 20, 1, 1).data[3]).toBeGreaterThan(0);
      }
      act(() => viewport.setScrollLeft(850));
      expect(canvases.map((canvas) => canvas.style.left)).toEqual(['450px', '450px', '450px']);
    } finally {
      await act(async () => root.render(null));
      window.blueAPI = original;
      clearWaveformCache();
    }
  });

  it('culls horizontal Track bars without changing model hit testing in the browser', () => {
    const group: TrackLayerGroupSnapshot = {
      groupId: 'track',
      groupType: 'track',
      name: 'Track',
      layerCount: 1,
      defaultHeightIndex: 0,
      isOpenableContainer: false,
      layers: [
        {
          layerId: 'track-layer',
          layerKind: 'track',
          name: 'Track',
          height: 44,
          muted: false,
          solo: false,
          instrument: null,
          items: Array.from({ length: 1000 }, (_, i) => ({
            ...createItem(`clip-${i}`, 0),
            startBeats: i * 10,
          })),
        },
      ],
    };
    useProjectStore.setState({ score: { ...originalScore, layerGroups: [group] } });
    const render = (start: number) =>
      act(() =>
        root.render(
          <div style={{ position: 'relative', width: 400, height: 100, overflow: 'auto' }}>
            <LayerPanel
              layerGroups={[group]}
              visibleStartBeats={start}
              visibleEndBeats={start + 16}
              onOpenNested={() => {}}
              projectSessionId={1}
              projectRevision={1}
              pixelsPerBeat={25}
              totalBeats={10000}
              snapEnabled={false}
              snapValue="BEAT"
              tempo={120}
              tempoMap={{
                enabled: false,
                visible: false,
                points: [{ beat: 0, tempo: 60, curveType: 'constant' }],
              }}
              smpteFrameRate={24}
              meterMap={{ entries: [{ measure: 0, numBeats: 4, beatLength: 4, startBeat: 0 }] }}
            />
          </div>,
        ),
      );
    render(0);
    expect(container.querySelectorAll('.absolute.overflow-hidden')).toHaveLength(2);
    render(5000);
    const scroller = container.firstElementChild as HTMLDivElement;
    scroller.scrollLeft = 125000;
    expect(container.querySelectorAll('.absolute.overflow-hidden')).toHaveLength(2);
    const canvas = container.querySelector('[data-track-layer-group="true"]') as HTMLDivElement;
    const rect = canvas.getBoundingClientRect();
    act(() => {
      dispatchPrimaryMouseEvent(canvas, 'mousedown', rect.left + 125025, rect.top + 20);
      dispatchPrimaryMouseEvent(window, 'mouseup', rect.left + 125025, rect.top + 20);
    });
    expect(useScoreSelectionStore.getState().selectedObjectIds.has('clip-500')).toBe(true);
    expect(group.layers[0]!.items).toHaveLength(1000);
  });

  it('selects a visible object in a lower layer group without scrolling the timeline', () => {
    const firstGroup = createGroup('first-group', 0, [120]);
    const secondGroup = createGroup('second-group', 1, [44, 44, 44, 44, 44]);
    const layerGroups = [firstGroup, secondGroup];
    useProjectStore.setState({
      score: {
        ...useProjectStore.getState().score,
        layerGroups,
      },
    });

    act(() => {
      root.render(
        <div data-testid="timeline-scroll" style={{ width: 400, height: 200, overflow: 'auto' }}>
          <LayerPanel
            layerGroups={layerGroups}
            onOpenNested={() => undefined}
            projectSessionId={1}
            projectRevision={1}
            pixelsPerBeat={25}
            totalBeats={16}
            snapEnabled
            snapValue="BEAT"
            tempo={120}
            tempoMap={{
              enabled: false,
              visible: false,
              points: [{ beat: 0, tempo: 60, curveType: 'constant' }],
            }}
            smpteFrameRate={24}
            meterMap={{ entries: [{ measure: 0, numBeats: 4, beatLength: 4, startBeat: 0 }] }}
          />
        </div>,
      );
    });

    const scroller = container.querySelector('[data-testid="timeline-scroll"]') as HTMLDivElement;
    const secondCanvas = container.querySelector(
      '[data-group-id="second-group"]',
    ) as HTMLDivElement;
    const rect = secondCanvas.getBoundingClientRect();
    expect(rect.top).toBeGreaterThan(0);
    expect(rect.top).toBeLessThan(scroller.getBoundingClientRect().bottom);

    const clientX = rect.left + 25;
    const clientY = rect.top + 20;
    const initialScrollTop = scroller.scrollTop;

    act(() => {
      dispatchPrimaryMouseEvent(secondCanvas, 'mousedown', clientX, clientY);
      dispatchPrimaryMouseEvent(secondCanvas, 'mouseup', clientX, clientY);
    });

    expect(scroller.scrollTop).toBe(initialScrollTop);
    expect(useScoreSelectionStore.getState().selectedObjectIds).toEqual(
      new Set(['second-group-item']),
    );
  });

  it('renders stacked timeline canvas rows with normal canvas background', () => {
    const firstGroup = createGroup('first-group', 0, [44, 44]);
    const layerGroups = [firstGroup];
    useProjectStore.setState({
      score: {
        ...useProjectStore.getState().score,
        layerGroups,
      },
    });

    act(() => {
      root.render(
        <div data-testid="timeline-scroll" style={{ width: 400, height: 200 }}>
          <LayerPanel
            layerGroups={layerGroups}
            onOpenNested={() => undefined}
            projectSessionId={1}
            projectRevision={1}
            pixelsPerBeat={25}
            totalBeats={16}
            snapEnabled
            snapValue="BEAT"
            tempo={120}
            tempoMap={{
              enabled: false,
              visible: false,
              points: [{ beat: 0, tempo: 60, curveType: 'constant' }],
            }}
            smpteFrameRate={24}
            meterMap={{ entries: [{ measure: 0, numBeats: 4, beatLength: 4, startBeat: 0 }] }}
          />
        </div>,
      );
    });

    const canvasRow = container.querySelector(
      '[data-group-id="first-group"] [data-layer-id="first-group-layer-0"]',
    );
    expect(canvasRow).toBeTruthy();
  });
});
