import {
  AudioClip,
  BlueData,
  CurveType,
  FadeType,
  TempoPoint,
  TimePosition,
  TrackLayerGroup,
  parseAudioFileMetadata,
} from '@blue/data';
import { buildWavBytes } from '@blue/data/test-support/audio-fixtures';
import { act } from 'react';
import { createRoot } from 'react-dom/client';
import { expect, it, vi } from 'vite-plus/test';
import { page, userEvent } from 'vite-plus/test/browser';
import { assignScoreObjectId, createScoreObjectEditorDocument } from '../../shared/project-editor';
import AudioClipScoreObjectEditor from '../components/workbench/panels/score-object/editors/AudioClipScoreObjectEditor';
import WaveformBody from '../components/workbench/panels/score/bar-renderers/WaveformBody';
import {
  buildWaveformCacheKey,
  clearWaveformCache,
  setWaveformCacheEntry,
} from '../components/workbench/panels/score/bar-renderers/waveform-cache';
import {
  createScoreViewportScrollStore,
  ScoreViewportScrollProvider,
} from '../components/workbench/panels/score/score-viewport-scroll';
import '../styles/index.css';

it('paints the waveform in a viewport-sized canvas and repaints after scrolling', async () => {
  const host = document.createElement('div');
  document.body.append(host);
  const root = createRoot(host);
  const viewport = createScoreViewportScrollStore(0, 0);
  viewport.setContainerWidth(100);
  viewport.setScrollLeft(1001);
  setWaveformCacheEntry({
    key: buildWaveformCacheKey('wave', 4),
    filePath: 'wave.wav',
    pixelSecond: 4,
    loading: false,
    channels: [{ min: [-1], max: [1] }],
  });
  try {
    await act(async () =>
      root.render(
        <ScoreViewportScrollProvider store={viewport}>
          <WaveformBody
            waveformKey="wave"
            filePath="wave.wav"
            pixelSecond={4}
            pixelsPerBeat={4}
            timelineLeftPx={100}
            width={4000}
            height={40}
            color="#ff0000"
            looping
          />
        </ScoreViewportScrollProvider>,
      ),
    );
    const canvas = host.querySelector('canvas')!;
    const context = canvas.getContext('2d')!;
    const pixel = () => [...context.getImageData(0, Math.floor(canvas.height / 2), 1, 1).data];
    expect(canvas.style.left).toBe('901px');
    expect(canvas.style.width).toBe('100px');
    expect(pixel()).toEqual([255, 0, 0, 255]);
    await act(async () => viewport.setScrollLeft(2001));
    expect(canvas.style.left).toBe('1901px');
    expect(pixel()).toEqual([255, 0, 0, 255]);
  } finally {
    await act(async () => root.unmount());
    clearWaveformCache();
    host.remove();
  }
});

it('paints the current owner and source seconds after an obsolete same-name request resolves', async () => {
  const host = document.createElement('div');
  document.body.append(host);
  const root = createRoot(host);
  const original = window.blueAPI;
  const score = buildWavBytes(1, 44100, 16, 4410);
  const clip = buildWavBytes(2, 48000, 16, 4800);
  let completeScore!: (bytes: ArrayBuffer) => void;
  const waitingScore = new Promise<ArrayBuffer>((resolve) => {
    completeScore = resolve;
  });
  const bytes = vi.fn<typeof original.readAudioFileBytes>(async (_path, owner) =>
    owner === 'clip' ? (clip.buffer as ArrayBuffer) : waitingScore,
  );
  window.blueAPI = {
    ...original,
    getAudioFileMetadata: async (_path, owner) => ({
      ...parseAudioFileMetadata(owner === 'clip' ? clip : score),
      mediaIdentity: (owner === 'clip' ? 'b' : 'a').repeat(64),
    }),
    readAudioFileBytes: bytes,
  };
  const body = (owner: 'score' | 'clip') => (
    <WaveformBody
      waveformKey="same-take.wav"
      filePath="same-take.wav"
      owner={owner}
      pixelSecond={128}
      pixelsPerBeat={1}
      width={50}
      height={28}
      color="#ff0000"
      sourceStartSeconds={0.025}
      sourceSecondsPerPixel={0.001}
    />
  );
  try {
    await act(async () => root.render(body('score')));
    await expect.poll(() => bytes.mock.calls.length).toBe(1);
    await act(async () => root.render(body('clip')));
    completeScore(score.buffer as ArrayBuffer);
    await expect.poll(() => host.querySelector('canvas')?.style.width).toBe('50px');
    expect(bytes.mock.calls).toEqual([
      ['same-take.wav', 'score', 'a'.repeat(64)],
      ['same-take.wav', 'clip', 'b'.repeat(64)],
    ]);
  } finally {
    await act(async () => root.unmount());
    window.blueAPI = original;
    clearWaveformCache();
    host.remove();
  }
});

it.each(['timeline', 'clips'] as const)(
  'displays bounded Original and Sync fades in source seconds for the %s editor',
  async (ownerKind) => {
    const host = document.createElement('div');
    const themeFill = document.createElement('span');
    themeFill.hidden = true;
    themeFill.style.color = 'color-mix(in oklab, var(--color-app-text) 80%, transparent)';
    document.body.append(host, themeFill);
    const root = createRoot(host);
    const data = new BlueData();
    const score = data.getScore();
    const context = score.getTimeContext();
    const tempoMap = context.getTempoMap();
    tempoMap.setEnabled(true);
    const group = new TrackLayerGroup();
    score.push(group);
    const track = group.newLayerAt(0);
    const scene = data.getClips().addScene();
    const audio = new AudioClip();
    audio.setAudioDuration(10);
    audio.setAudioFile('recording.wav');
    audio.editTiming(context, { kind: 'excerpt', startSeconds: 2, endSeconds: 6 });
    const clipLocation = {
      sceneId: scene.id,
      groupId: group.getUniqueId(),
      trackId: track.getUniqueId(),
      clipId: 'audio',
    };
    if (ownerKind === 'timeline') {
      audio.setStartTime(TimePosition.beats(8));
      track.push(audio);
    } else {
      data.getClips().setCell(scene.id, {
        groupId: clipLocation.groupId,
        trackId: clipLocation.trackId,
        kind: 'clip',
        id: clipLocation.clipId,
        mode: 'oneShot',
        item: audio,
      });
    }
    const onPatch = vi.fn();
    const original = window.blueAPI;
    const recording = buildWavBytes(1, 8000, 16, 80000);
    const samples = new DataView(recording.buffer);
    for (let frame = 0; frame < 80000; frame++)
      samples.setInt16(
        44 + 2 * frame,
        12000 * Math.sin(frame * 0.18) * Math.sin(frame / 900),
        true,
      );
    window.blueAPI = {
      ...original,
      getAudioFileMetadata: async () => ({
        ...parseAudioFileMetadata(recording),
        mediaIdentity: 'a'.repeat(64),
      }),
      // IPC gives each decode its own buffer. Chromium detaches it during decoding.
      readAudioFileBytes: async () => recording.slice().buffer as ArrayBuffer,
    };
    try {
      for (const { bpm, width, globalScore, syncRanges } of [
        { bpm: 60, width: 460, syncRanges: [2.2, 5.6] },
        { bpm: 150, width: 235, syncRanges: [2.5, 5] },
        { bpm: 90, width: 460, globalScore: 't 0 90', syncRanges: [2.3, 5.4] },
      ]) {
        host.style.width = `${width}px`;
        if (globalScore) {
          tempoMap.setEnabled(false);
          data.getGlobalOrcSco().setGlobalSco(globalScore);
        } else if (ownerKind === 'timeline') {
          // The Score clip sits after a tempo step. Its local BPM differs from the initial BPM.
          tempoMap.setTempoPoint(0, 0, 90, CurveType.CONSTANT);
          if (tempoMap.size() === 1)
            tempoMap.addTempoPoint(new TempoPoint(4, bpm, CurveType.CONSTANT));
          else tempoMap.setTempoPoint(1, 4, bpm, CurveType.CONSTANT);
        } else {
          tempoMap.setTempoPoint(0, 0, bpm, CurveType.CONSTANT);
        }
        audio.editTiming(context, { kind: 'fitBpm', bpm: 120, startSeconds: 2, endSeconds: 6 });
        audio.editFades(context, 0.4, 0.8);
        for (const [mode, fadeInEnd, fadeOutStart] of [
          ['sync', syncRanges[0]!, syncRanges[1]!],
          ['original', 2.4, 5.2],
        ] as const) {
          audio.editTiming(context, { kind: 'mode', mode });
          const fadeInType = mode === 'sync' ? FadeType.SLOW : FadeType.LINEAR;
          const fadeOutType = mode === 'sync' ? FadeType.CONSTANT_POWER : FadeType.LINEAR;
          audio.setFadeInType(fadeInType);
          audio.setFadeOutType(fadeOutType);
          const editorDocument = createScoreObjectEditorDocument(data, {
            target: {
              selectionId: ownerKind === 'timeline' ? assignScoreObjectId(audio, 'aclp') : 'audio',
              selectedObjectType: 'AudioClip',
              editorObjectType: 'AudioClip',
              ownerKind,
              displayContext: ownerKind,
              location:
                ownerKind === 'timeline'
                  ? {
                      rootGroupIndex: score.indexOf(group),
                      containerPath: [],
                      layerIndex: 0,
                      objectIndex: 0,
                    }
                  : undefined,
              clips: ownerKind === 'clips' ? clipLocation : undefined,
              supportsTimeBehavior: false,
              supportsRepeatPoint: false,
              supportsNoteProcessorChain: false,
            },
          });
          expect(editorDocument?.editor.kind).toBe('audioClip');
          await act(async () =>
            root.render(
              <AudioClipScoreObjectEditor document={editorDocument!} onPatch={onPatch} />,
            ),
          );
          const waveform = page.getByRole('group', {
            name: 'Recording waveform and source beat grid',
          });
          await expect
            .element(waveform)
            .toHaveAccessibleDescription(
              `Fade in from 2.000 to ${fadeInEnd.toFixed(3)} source seconds. Fade out from ${fadeOutStart.toFixed(3)} to 6.000 source seconds.`,
            );
          await expect
            .element(page.getByRole('textbox', { name: 'Fade In (s)' }))
            .toHaveValue('0:00:00.400');
          await expect
            .element(page.getByRole('textbox', { name: 'Fade Out (s)' }))
            .toHaveValue('0:00:00.800');
          await expect
            .element(page.getByRole('combobox', { name: 'Fade In Type' }))
            .toHaveTextContent(fadeInType);
          await expect
            .element(page.getByRole('combobox', { name: 'Fade Out Type' }))
            .toHaveTextContent(fadeOutType);
          const element = waveform.element();
          await act(async () => {
            await new Promise<void>((resolve) => requestAnimationFrame(() => resolve()));
          });
          const viewport = element.getBoundingClientRect();
          const origin = viewport.left + element.clientLeft;
          await expect
            .poll(() => element.querySelector('canvas')?.getContext('2d')?.strokeStyle)
            .toBe('#dbe2ef');
          for (const [direction, start, end] of [
            ['in', 2, fadeInEnd],
            ['out', fadeOutStart, 6],
          ] as const) {
            const polygon = element.querySelector<SVGPolygonElement>(
              `[data-fade="${direction}"] polygon`,
            )!;
            expect(polygon).toBeInstanceOf(SVGPolygonElement);
            const bounds = polygon.getBoundingClientRect();
            const style = getComputedStyle(polygon);
            expect(style.fill).toBe(getComputedStyle(themeFill).color);
            expect(style.visibility).toBe('visible');
            expect(bounds.height).toBeCloseTo(16, 1);
            expect(bounds.top - viewport.top - element.clientTop).toBeCloseTo(4, 1);
            expect(bounds.left - origin).toBeCloseTo((element.clientWidth * start) / 10, 1);
            expect(bounds.right - origin).toBeCloseTo((element.clientWidth * end) / 10, 1);

            const shape = polygon.getBBox();
            const filled = (phase: number, y: number) =>
              polygon.isPointInFill(new DOMPoint(shape.x + shape.width * phase, y));
            // At half phase Slow attenuates more, while Constant Power attenuates less.
            const midpoint = mode === 'original' ? 8 : direction === 'in' ? 14 : 4;
            expect(filled(0.5, midpoint - 1.5)).toBe(true);
            expect(filled(0.5, midpoint + 1.5)).toBe(false);
            expect(filled(0.15, 10)).toBe(direction === 'in');
            expect(filled(0.85, 10)).toBe(direction === 'out');
          }
        }
      }
      expect(onPatch).not.toHaveBeenCalled();
      const fadeInHandle = page.getByRole('slider', { name: 'Fade in handle', exact: true });
      await expect.element(fadeInHandle).toBeVisible();
      (fadeInHandle.element() as HTMLElement).focus();
      await userEvent.keyboard('{ArrowUp}');
      expect(onPatch).toHaveBeenCalledWith(
        expect.objectContaining({
          type: 'updateTypeSpecificEditor',
          patch: { fadeIn: expect.closeTo(0.41) },
        }),
        { label: 'Edit Audio Clip Fades' },
      );
    } finally {
      await act(async () => root.unmount());
      window.blueAPI = original;
      clearWaveformCache();
      host.remove();
      themeFill.remove();
    }
  },
);
