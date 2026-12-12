import { useEffect, useLayoutEffect, useMemo, useRef, useState, useSyncExternalStore } from 'react';
import type { ProjectAudioOwner } from '../../../../../../shared/audio-player-formats';
import { useHostDocument } from '../../../../../hooks/use-host-document';
import { useProjectStore } from '../../../../../stores/project-store';
import { useScoreViewportBounds } from '../score-viewport-scroll';
import {
  buildWaveformCacheKey,
  buildWaveformSegments,
  getWaveformCacheEntry,
  getWaveformCacheGeneration,
  requestWaveform,
  subscribeWaveformCacheEntry,
  subscribeWaveformCacheReset,
  type WaveformCacheEntry,
} from './waveform-cache';

interface Props {
  waveformKey: string;
  filePath: string;
  pixelSecond: number;
  pixelsPerBeat: number;
  timelineLeftPx?: number;
  width: number;
  height: number;
  color: string;
  startOffsetBeats?: number;
  looping?: boolean;
  owner?: ProjectAudioOwner;
  sourceStartSeconds?: number;
  sourceSecondsPerPixel?: number;
  sourceSecondsAtPixel?: (pixel: number) => number;
  renderStyle?: 'bars' | 'envelope';
}

export default function WaveformBody({
  waveformKey,
  filePath,
  pixelSecond,
  pixelsPerBeat,
  timelineLeftPx,
  width,
  height,
  color,
  startOffsetBeats = 0,
  looping = false,
  owner,
  sourceStartSeconds,
  sourceSecondsPerPixel,
  sourceSecondsAtPixel,
  renderStyle = 'bars',
}: Props) {
  const sessionId = useProjectStore((state) => (owner ? state.sessionId : null));
  const projectPath = useProjectStore((state) => (owner ? state.filePath : null));
  const ownerKey = owner
    ? JSON.stringify([sessionId, projectPath, owner, waveformKey, filePath])
    : waveformKey;
  const cacheKey = buildWaveformCacheKey(ownerKey, pixelSecond);
  const cacheGeneration = useSyncExternalStore(
    subscribeWaveformCacheReset,
    getWaveformCacheGeneration,
    getWaveformCacheGeneration,
  );
  const [entry, setEntry] = useState<WaveformCacheEntry | undefined>(() =>
    getWaveformCacheEntry(cacheKey),
  );
  const lastReadyRef = useRef<{ ownerKey: string; entry: WaveformCacheEntry } | null>(null);

  useEffect(() => {
    lastReadyRef.current = null;
  }, [cacheGeneration]);

  useEffect(() => {
    if (
      entry &&
      !entry.loading &&
      entry.channels.length > 0 &&
      (!owner || entry.key.startsWith(JSON.stringify([ownerKey]).slice(0, -1) + ','))
    ) {
      lastReadyRef.current = { ownerKey, entry };
    }
  }, [entry, owner, ownerKey]);

  useEffect(() => {
    if (!owner) {
      if (lastReadyRef.current?.ownerKey !== ownerKey) {
        setEntry(requestWaveform(ownerKey, filePath, pixelSecond));
      } else {
        const next = requestWaveform(ownerKey, filePath, pixelSecond);
        if (!next.loading && next.channels.length > 0) setEntry(next);
      }
      return subscribeWaveformCacheEntry(cacheKey, setEntry);
    }
    let cancelled = false;
    let unsubscribe = () => {};
    if (lastReadyRef.current?.ownerKey !== ownerKey) {
      setEntry(undefined);
    }
    const receive = (identity?: string) => {
      if (cancelled) return;
      const key = JSON.stringify([ownerKey, identity]);
      const next = requestWaveform(key, filePath, pixelSecond, owner, identity);
      if (!next.loading || lastReadyRef.current?.ownerKey !== ownerKey) {
        setEntry(next);
      }
      unsubscribe = subscribeWaveformCacheEntry(buildWaveformCacheKey(key, pixelSecond), setEntry);
    };
    const metadata = window.blueAPI?.getAudioFileMetadata?.(filePath, owner);
    if (metadata)
      void metadata.then(
        (result) => receive(result?.mediaIdentity),
        () => receive(),
      );
    else if (window.blueAPI) receive();
    return () => {
      cancelled = true;
      unsubscribe();
    };
  }, [cacheKey, cacheGeneration, filePath, owner, ownerKey, pixelSecond]);

  const { visibleStartBeats, visibleEndBeats } = useScoreViewportBounds(pixelsPerBeat);
  const waveformLeft = timelineLeftPx === undefined ? undefined : timelineLeftPx + 1;
  const clipStartPx =
    waveformLeft === undefined || visibleStartBeats === undefined
      ? 0
      : Math.max(0, visibleStartBeats * pixelsPerBeat - waveformLeft);
  const clipEndPx =
    waveformLeft === undefined || visibleEndBeats === undefined
      ? width
      : Math.min(width, visibleEndBeats * pixelsPerBeat - waveformLeft);

  const hostDocument = useHostDocument();
  const dpr = hostDocument?.defaultView?.devicePixelRatio || 1;
  const samplesPerPixel =
    renderStyle === 'envelope' ? Math.max(1, Math.min(2, Math.round(dpr))) : 1;

  const geometry = useMemo(() => {
    const readyEntry =
      entry &&
      !entry.loading &&
      entry.channels.length > 0 &&
      (!owner || entry.key.startsWith(JSON.stringify([ownerKey]).slice(0, -1) + ','))
        ? entry
        : lastReadyRef.current?.ownerKey === ownerKey
          ? lastReadyRef.current.entry
          : null;
    if (!readyEntry) return null;
    return buildWaveformSegments(readyEntry, {
      width,
      height,
      pixelsPerBeat,
      startOffsetBeats,
      looping,
      sourceStartSeconds,
      sourceSecondsPerPixel,
      sourceSecondsAtPixel,
      samplesPerPixel,
      clipStartPx,
      clipEndPx,
    });
  }, [
    entry,
    width,
    height,
    pixelsPerBeat,
    startOffsetBeats,
    looping,
    sourceStartSeconds,
    sourceSecondsPerPixel,
    sourceSecondsAtPixel,
    samplesPerPixel,
    clipStartPx,
    clipEndPx,
    owner,
    ownerKey,
  ]);
  const canvasRef = useRef<HTMLCanvasElement>(null);
  useLayoutEffect(() => {
    const canvas = canvasRef.current;
    const view = canvas?.ownerDocument.defaultView;
    if (!canvas || !geometry || !view?.CanvasRenderingContext2D) return;
    const ratio = view.devicePixelRatio || 1;
    const width = Math.ceil(geometry.width * ratio);
    const height = Math.ceil(geometry.height * ratio);
    if (canvas.width !== width) canvas.width = width;
    if (canvas.height !== height) canvas.height = height;
    const context = canvas.getContext('2d');
    if (!context) return;
    context.setTransform(ratio, 0, 0, ratio, 0, 0);
    context.clearRect(0, 0, geometry.width, geometry.height);
    const strokeColor = color === 'currentColor' ? view.getComputedStyle(canvas).color : color;
    if (renderStyle === 'envelope') {
      const { segments, channelOffsets, channelHeight, channelMiddle } = geometry;
      for (let channelIndex = 0; channelIndex < channelOffsets.length; channelIndex += 1) {
        const segStart = channelOffsets[channelIndex]!;
        const segEnd =
          channelIndex + 1 < channelOffsets.length
            ? channelOffsets[channelIndex + 1]!
            : segments.length;
        const center = channelMiddle + channelIndex * channelHeight;

        context.strokeStyle = strokeColor;
        context.lineWidth = 1;
        if (channelIndex > 0) {
          context.globalAlpha = 0.14;
          context.beginPath();
          context.moveTo(0, channelIndex * channelHeight + 0.5);
          context.lineTo(geometry.width, channelIndex * channelHeight + 0.5);
          context.stroke();
        }
        context.globalAlpha = 0.18;
        context.beginPath();
        context.moveTo(0, center + 0.5);
        context.lineTo(geometry.width, center + 0.5);
        context.stroke();

        if (segEnd - segStart === 3) {
          context.globalAlpha = 0.92;
          context.beginPath();
          const x = segments[segStart]!;
          context.moveTo(x, segments[segStart + 1]!);
          context.lineTo(x, segments[segStart + 2]!);
          context.stroke();
        } else if (segEnd > segStart) {
          context.beginPath();
          context.moveTo(segments[segStart]!, segments[segStart + 1]!);
          for (let index = segStart + 3; index < segEnd; index += 3) {
            context.lineTo(segments[index]!, segments[index + 1]!);
          }
          for (let index = segEnd - 3; index >= segStart; index -= 3) {
            context.lineTo(segments[index]!, segments[index + 2]!);
          }
          context.closePath();
          context.fillStyle = strokeColor;
          context.globalAlpha = 0.34;
          context.fill();

          context.globalAlpha = 0.92;
          context.lineJoin = 'round';
          context.beginPath();
          context.moveTo(segments[segStart]!, segments[segStart + 1]!);
          for (let index = segStart + 3; index < segEnd; index += 3) {
            context.lineTo(segments[index]!, segments[index + 1]!);
          }
          context.moveTo(segments[segStart]!, segments[segStart + 2]!);
          for (let index = segStart + 3; index < segEnd; index += 3) {
            context.lineTo(segments[index]!, segments[index + 2]!);
          }
          context.stroke();
        }
      }
      context.globalAlpha = 1;
      return;
    }

    context.strokeStyle = strokeColor;
    context.lineWidth = 1;
    context.beginPath();
    const { segments } = geometry;
    for (let index = 0; index < segments.length; index += 3) {
      const x = segments[index]!;
      context.moveTo(x, segments[index + 1]!);
      context.lineTo(x, segments[index + 2]!);
    }
    context.stroke();
  }, [color, geometry, hostDocument, renderStyle]);

  if (!geometry) return null;

  return (
    <canvas
      ref={canvasRef}
      aria-hidden="true"
      data-waveform-key={waveformKey}
      width={geometry.width}
      height={geometry.height}
      style={{
        position: 'absolute',
        top: 2,
        left: geometry.left + 1,
        width: geometry.width,
        height: geometry.height,
        pointerEvents: 'none',
      }}
    />
  );
}
