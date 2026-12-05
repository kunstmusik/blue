import { parseAudioFileMetadata } from '@blue/data';
import { buildWavBytes } from '@blue/data/test-support/audio-fixtures';
import { act } from 'react';
import { createRoot } from 'react-dom/client';
import { expect, it, vi } from 'vite-plus/test';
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
