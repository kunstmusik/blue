import { referenceRequire } from './reference-build.mjs';
const blue = referenceRequire('index.js');

export function reference({ settings, input, rate, atBeat }) {
  const context = new blue.TimeContext();
  context.setSampleRate(settings.sampleRate ?? 44100);
  for (const { bar, numerator, denominator } of settings.meters ?? []) {
    context
      .getMeterMap()
      .add(new blue.MeasureMeterPair(bar, new blue.Meter(numerator, denominator)));
  }
  const tempo = context.getTempoMap();
  for (const [index, { beat, bpm, curve }] of (settings.points ?? []).entries()) {
    const point = new blue.TempoPoint(beat, bpm, curve);
    if (index === 0) tempo.setTempoPoint(0, point);
    else tempo.addTempoPoint(point);
  }
  tempo.setEnabled(settings.enabled ?? false);
  if (atBeat !== undefined) {
    const map = context.getMeterMap();
    try {
      const { bar, beat, ticks } = map.beatsToBBT(atBeat);
      const sub = map.beatsToBBST(atBeat);
      const frac = map.beatsToBBF(atBeat);
      return {
        Ok: {
          bbt: [bar, beat, ticks],
          bbst: [sub.bar, sub.beat, sub.sixteenth, sub.ticks],
          bbf: [frac.bar, frac.beat, frac.fraction],
        },
      };
    } catch (error) {
      if (!error.message.startsWith('Invalid beats:')) throw error;
      return { Err: error.message };
    }
  }
  const type = input.Position ? blue.TimePosition : blue.TimeDuration;
  const [unit, value] = Object.entries(input.Position ?? input.Duration)[0];
  const factory = {
    Bbt: 'bbt',
    Bbst: 'bbst',
    Bbf: 'bbf',
    Time: 'timeValue',
    Beats: 'beats',
    Seconds: 'seconds',
    Frame: 'frames',
  }[unit];
  if (typeof type[factory] !== 'function') throw new Error('Unknown time unit ' + unit);
  try {
    const time = type[factory](...[].concat(value));
    const seconds = time.toSeconds(context);
    const result = { beats: time.toBeats(context), seconds, frames: time.toFrames(context) };
    if (rate) {
      result.smpte = blue.formatSmpte(seconds, {
        frameRate: Number.parseFloat(rate),
        dropFrame: rate.endsWith('df'),
      });
      if (result.smpte === null) return { Err: 'Unsupported SMPTE rate' };
    }
    return { Ok: result };
  } catch (error) {
    if (!(error instanceof Error) || !/^(Invalid |Beat .* exceeds )/.test(error.message))
      throw error;
    return { Err: error.message };
  }
}
