import type { AudioFadeType } from '../../../../../../shared/project-editor';

const PI_2 = Math.PI * 0.5;

function ampdb(db: number): number {
  return Math.pow(10.0, db * 0.05);
}

function dbamp(amp: number): number {
  return 20 * Math.log10(amp);
}

export function getAudioFadeValue(x: number, fadeType: AudioFadeType, fadeIn: boolean): number {
  const cx = Math.max(0, Math.min(1, x));

  if (fadeIn) {
    switch (fadeType) {
      case 'LINEAR':
        return cx;
      case 'CONSTANT_POWER':
        return Math.sin(cx * PI_2);
      case 'S_CURVE':
        return (1 - Math.cos(cx * Math.PI)) * 0.5;
      case 'FAST':
        return 0.001 * ampdb(60.0 * cx);
      case 'SLOW': {
        const coef = ampdb(-1.0) * Math.pow(ampdb(1.0), cx);
        const coef2 = ampdb(-80.0) * Math.pow(ampdb(80.0), cx);
        return ampdb(dbamp(coef) * cx + dbamp(coef2) * (1 - cx));
      }
    }
  } else {
    switch (fadeType) {
      case 'LINEAR':
        return 1.0 - cx;
      case 'CONSTANT_POWER':
        return Math.cos(cx * PI_2);
      case 'S_CURVE':
        return (1 + Math.cos(cx * Math.PI)) * 0.5;
      case 'FAST':
        return Math.pow(ampdb(-60.0), cx);
      case 'SLOW': {
        const coef = Math.pow(ampdb(-1.0), cx);
        const coef2 = Math.pow(ampdb(-80.0), cx);
        return ampdb(dbamp(coef) * (1 - cx) + dbamp(coef2) * cx);
      }
    }
  }

  return fadeIn ? cx : 1.0 - cx;
}

export function buildFadePolygon(
  fadeTimeBeats: number,
  pixelsPerBeat: number,
  barHeight: number,
  fadeType: AudioFadeType,
  fadeIn: boolean,
  xOffset: number,
  audibleEndPixel?: number,
): string | null {
  const len = Math.trunc(fadeTimeBeats * pixelsPerBeat);
  const drawn =
    audibleEndPixel === undefined ? len : Math.min(len, Math.floor(audibleEndPixel - xOffset));
  if (!(drawn >= 2)) return null;

  return buildVisibleFadePolygon(
    fadeType,
    fadeIn,
    barHeight - 4,
    xOffset,
    xOffset + len,
    xOffset,
    xOffset + drawn,
  );
}

/** Samples the visible pixels using the full fade's phase, which can run right to left. */
export function buildVisibleFadePolygon(
  fadeType: AudioFadeType,
  fadeIn: boolean,
  height: number,
  phaseStart: number,
  phaseEnd: number,
  from: number,
  to: number,
): string | null {
  if (!(to > from && height > 0) || phaseStart === phaseEnd) return null;

  const yAt = (x: number) => {
    if (x === phaseEnd) return fadeIn ? 0 : height;
    const phase = (x - phaseStart) / (phaseEnd - phaseStart);
    return Math.trunc((1 - getAudioFadeValue(phase, fadeType, fadeIn)) * height);
  };
  const points = [`${from},${yAt(from)}`];
  for (let x = Math.floor(from) + 1; x < to; x++) {
    points.push(`${x},${yAt(x)}`);
  }

  const lastY = fadeIn && to === phaseStart ? height : yAt(to);
  points.push(`${to},${lastY}`);
  if (lastY || !fadeIn) points.push(`${to},0`);
  points.push(`${from},0`);
  if (fadeIn && from === phaseStart) points.push(`${from},${height}`);
  return points.join(',');
}
