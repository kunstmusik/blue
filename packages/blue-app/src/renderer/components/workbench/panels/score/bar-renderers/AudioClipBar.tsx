import type { BarRendererProps } from './renderer-registry';
import { useMemo } from 'react';
import { isSyncedAudioClipMode } from '@blue/data';
import { beatsToSeconds } from '../../../../../time/time-unit-logic';
import {
  argbToRGB,
  brighten,
  darken,
  fadeColorForBackground,
  isBright,
  JAVA_FADE_ALPHA,
  javaAwtBrighter,
  rgbToCSS,
  waveColorForBackground,
} from './color-utils';
import { buildFadePolygon } from './audio-fade-renderer';
import WaveformBody from './WaveformBody';

const AUDIO_CLIP_FILL_ALPHA = Number((194 / 255).toFixed(3));
const AUDIO_CLIP_SELECTED_ALPHA = Number((128 / 255).toFixed(3));

function rgbaCss(rgb: number, alpha: number): string {
  const r = (rgb >> 16) & 0xff;
  const g = (rgb >> 8) & 0xff;
  const b = rgb & 0xff;
  return `rgba(${r},${g},${b},${alpha})`;
}

function alphaGradientStyle(rgb: number, alpha: number): string {
  return `linear-gradient(180deg, ${rgbaCss(javaAwtBrighter(rgb), alpha)} 0%, ${rgbaCss(rgb, alpha)} 6px)`;
}

export default function AudioClipBar({
  item,
  audioClipPreview,
  audioClipClock,
  startBeats = item.startBeats,
  timelineStartBeats = startBeats,
  selected,
  pixelsPerBeat,
  pixelsPerSecond,
  rowHeight,
  durationBeats,
}: BarRendererProps) {
  const br = item.barRenderer;
  const width = Math.max(durationBeats * pixelsPerBeat, 4);
  const sourceStart =
    audioClipPreview?.sourceStartSeconds ??
    (br.kind === 'audioClip' ? br.sourceStartSeconds : undefined);
  const sourceEnd =
    audioClipPreview?.sourceEndSeconds ??
    (br.kind === 'audioClip' ? br.excerpt?.endSeconds : undefined);
  const sourceSecondsAtPixel = useMemo(() => {
    if (br.kind !== 'audioClip' || sourceStart === undefined) return undefined;
    if (audioClipClock && !isSyncedAudioClipMode(br.excerpt?.mode)) {
      const firstSecond = beatsToSeconds(timelineStartBeats, audioClipClock);
      const elapsed = (pixel: number) =>
        beatsToSeconds(timelineStartBeats + pixel / Math.max(1, pixelsPerBeat), audioClipClock) -
        firstSecond;
      if (!br.reverse) return (pixel: number) => Math.max(0, sourceStart) + elapsed(pixel);
      const firstSourceSecond = sourceEnd ?? (br.sourceDurationSeconds ?? 0) - sourceStart;
      return (pixel: number) => firstSourceSecond - elapsed(pixel + 0.5);
    }
    if (br.reverse && sourceEnd !== undefined) {
      return (pixel: number) => sourceEnd - ((pixel + 0.5) / width) * (sourceEnd - sourceStart);
    }
    return undefined;
  }, [audioClipClock, timelineStartBeats, br, pixelsPerBeat, sourceEnd, sourceStart, width]);
  if (br.kind !== 'audioClip') return null;

  const barHeight = rowHeight;
  const showText = barHeight >= 20;
  const rgb = argbToRGB(item.backgroundColor);

  let barFill: string;
  let headerBg: string | null = null;
  let fg: string;
  let waveColor: string;
  let fadeColor: string;
  let bl: string;
  let bd: string;

  if (selected) {
    barFill = alphaGradientStyle(0xffffff, AUDIO_CLIP_SELECTED_ALPHA);
    headerBg = '#000000';
    fg = '#ffffff';
    bl = '#ffffff';
    bd = '#ffffff';
    waveColor = rgbaCss(0xffffff, AUDIO_CLIP_SELECTED_ALPHA);
    fadeColor = `rgba(0,0,0,${JAVA_FADE_ALPHA})`;
  } else {
    barFill = alphaGradientStyle(rgb, AUDIO_CLIP_FILL_ALPHA);
    const bgColorRgb = rgb;
    bl = rgbToCSS(brighten(bgColorRgb, 1.5));
    bd = rgbToCSS(darken(bgColorRgb, 0.5));
    fg = isBright(rgb) ? '#000000' : '#ffffff';
    waveColor = waveColorForBackground(rgb);
    fadeColor = fadeColorForBackground(rgb);
  }

  const left = startBeats * pixelsPerBeat;
  const h = barHeight - 4;
  const excerptLength =
    sourceEnd === undefined || sourceStart === undefined ? undefined : sourceEnd - sourceStart;
  const fadeOverlayTop = 2;
  const fadeOverlayLeft = 1;
  const fadeOverlayHeight = Math.max(h, 1);

  const fadeInBeats = audioClipPreview?.fadeInBeats ?? br.fadeInBeats;
  const fadeOutBeats = audioClipPreview?.fadeOutBeats ?? br.fadeOutBeats;
  const legacy = br.legacyFadeOverlay;
  const legacyGate = legacy ? Math.min(width, legacy.audibleEndBeats * pixelsPerBeat) : undefined;
  const fadeInPoly = buildFadePolygon(
    audioClipPreview?.fadeInBeats ?? legacy?.fadeInEndBeats ?? fadeInBeats,
    pixelsPerBeat,
    barHeight,
    br.fadeInType,
    true,
    0,
    audioClipPreview?.fadeInBeats === undefined ? legacyGate : undefined,
  );
  const fadeOutOffset = width - Math.round(fadeOutBeats * pixelsPerBeat);
  const fadeOutPoly =
    legacy && audioClipPreview?.fadeOutBeats === undefined
      ? buildFadePolygon(
          legacy.fadeOutEndBeats - legacy.fadeOutStartBeats,
          pixelsPerBeat,
          barHeight,
          br.fadeOutType,
          false,
          Math.round(legacy.fadeOutStartBeats * pixelsPerBeat),
          legacyGate,
        )
      : buildFadePolygon(
          fadeOutBeats,
          pixelsPerBeat,
          barHeight,
          br.fadeOutType,
          false,
          Math.max(0, fadeOutOffset),
        );

  return (
    <div
      className="absolute overflow-hidden"
      style={{
        left,
        width,
        top: 0,
        height: barHeight - 1,
        background: barFill,
        borderTop: `1px solid ${bl}`,
        borderLeft: `1px solid ${bl}`,
        borderBottom: `1px solid ${bd}`,
        borderRight: `1px solid ${bd}`,
        zIndex: selected ? 2 : 1,
        pointerEvents: 'none',
      }}
    >
      {br.waveformKey && (
        <WaveformBody
          waveformKey={br.waveformKey}
          filePath={br.audioFilePath}
          owner="score"
          sourceStartSeconds={sourceStart}
          sourceSecondsAtPixel={sourceSecondsAtPixel}
          sourceSecondsPerPixel={excerptLength === undefined ? undefined : excerptLength / width}
          pixelSecond={
            br.excerpt || sourceSecondsAtPixel ? 128 : (pixelsPerSecond ?? pixelsPerBeat)
          }
          pixelsPerBeat={pixelsPerBeat}
          timelineLeftPx={timelineStartBeats * pixelsPerBeat}
          width={Math.max(width - 2, 0)}
          height={Math.max(h, 1)}
          color={waveColor}
          startOffsetBeats={audioClipPreview?.fileStartTimeBeats ?? br.fileStartTimeBeats}
          looping={!br.excerpt && br.looping}
        />
      )}
      {fadeInPoly && (
        <svg
          data-audio-fade="in"
          style={{
            position: 'absolute',
            top: fadeOverlayTop,
            left: fadeOverlayLeft,
            width,
            height: fadeOverlayHeight,
            pointerEvents: 'none',
          }}
          width={width}
          height={fadeOverlayHeight}
        >
          <polygon points={fadeInPoly} fill={fadeColor} />
        </svg>
      )}
      {fadeOutPoly && (
        <svg
          data-audio-fade="out"
          style={{
            position: 'absolute',
            top: fadeOverlayTop,
            left: fadeOverlayLeft,
            width,
            height: fadeOverlayHeight,
            pointerEvents: 'none',
          }}
          width={width}
          height={fadeOverlayHeight}
        >
          <polygon points={fadeOutPoly} fill={fadeColor} />
        </svg>
      )}
      {headerBg && (
        <div
          style={{
            position: 'absolute',
            top: 0,
            left: 0,
            right: 0,
            height: 18,
            backgroundColor: headerBg,
          }}
        />
      )}
      {showText && (
        <span
          className="absolute truncate text-role-subheadline font-bold"
          style={{
            left: 5,
            top: 1,
            right: 2,
            height: 16,
            color: fg,
          }}
        >
          {br.labelLines[0]}
        </span>
      )}
    </div>
  );
}
