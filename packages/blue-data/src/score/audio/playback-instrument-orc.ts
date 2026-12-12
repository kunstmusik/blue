import type { AudioClipChannelMode } from './audio-clip';
import { dbToLinearGain } from './audio-clip-stretch';

/**
 * Playback instrument template for audio clip playback.
 * Mirrors the Java playback_instrument.orc resource.
 *
 * Placeholders:
 *   {0} — left channel output variable
 *   {1} — right channel output variable
 */
export const PLAYBACK_INSTRUMENT_ORC = `Saudio_file = p4
istart = p5
ioffset = p6
iclipDur = p7
ifadeInType = p8
ifadeInTime = p9
ifadeOutType = p10
ifadeOutTime = p11
iwrap = p12

ifileStart = istart + ioffset

ichannels filenchnls Saudio_file

aenv, ainv blue_fade ioffset, iclipDur, ifadeInTime, ifadeInType, ifadeOutTime, ifadeOutType

if (ichannels == 1) then

    a0  diskin2 Saudio_file, 1, ifileStart, iwrap

    if (aenv[0] == 1 && aenv[ksmps-1] == 1) then
        {0} = a0
    else
        {0} = {0} * ainv + a0 * aenv
    endif


elseif (ichannels == 2) then

    a0, a1  diskin2 Saudio_file, 1, ifileStart, iwrap

    if (aenv[0] == 1 && aenv[ksmps-1] == 1) then
        {0} = a0
        {1} = a1
    else
        {0} = {0} * ainv + a0 * aenv
        {1} = {1} * ainv + a1 * aenv
    endif

else

endif
`;

/**
 * Playback instrument template with equal-power mono upmix for stereo project output.
 * For mono source (ichannels == 1): a_upmix = a0 / sqrt(2) is routed to both {0} and {1}.
 * For stereo source (ichannels == 2): {0} = a0, {1} = a1.
 *
 * Contributions accumulate into the destination bus variables because the
 * BlueMixer clears them every control cycle: overlapping clips on one track
 * sum instead of silently overwriting one another.
 */
export const PLAYBACK_INSTRUMENT_ORC_PANNING = `Saudio_file = p4
istart = p5
ioffset = p6
iclipDur = p7
ifadeInType = p8
ifadeInTime = p9
ifadeOutType = p10
ifadeOutTime = p11
iwrap = p12

ifileStart = istart + ioffset

ichannels filenchnls Saudio_file

aenv, ainv blue_fade ioffset, iclipDur, ifadeInTime, ifadeInType, ifadeOutTime, ifadeOutType

if (ichannels == 1) then

    a0  diskin2 Saudio_file, 1, ifileStart, iwrap
    a_upmix = a0 / sqrt(2)

    if (aenv[0] == 1 && aenv[ksmps-1] == 1) then
        {0} = {0} + a_upmix
        {1} = {1} + a_upmix
    else
        {0} = {0} * ainv + a_upmix * aenv
        {1} = {1} * ainv + a_upmix * aenv
    endif


elseif (ichannels == 2) then

    a0, a1  diskin2 Saudio_file, 1, ifileStart, iwrap

    if (aenv[0] == 1 && aenv[ksmps-1] == 1) then
        {0} = {0} + a0
        {1} = {1} + a1
    else
        {0} = {0} * ainv + a0 * aenv
        {1} = {1} * ainv + a1 * aenv
    endif

else

endif
`;

/**
 * Playback instrument template for 1-channel (mono) project output.
 * Only {0} is assigned.
 */
export const PLAYBACK_INSTRUMENT_ORC_MONO = `Saudio_file = p4
istart = p5
ioffset = p6
iclipDur = p7
ifadeInType = p8
ifadeInTime = p9
ifadeOutType = p10
ifadeOutTime = p11
iwrap = p12

ifileStart = istart + ioffset

ichannels filenchnls Saudio_file

aenv, ainv blue_fade ioffset, iclipDur, ifadeInTime, ifadeInType, ifadeOutTime, ifadeOutType

if (ichannels == 1) then

    a0  diskin2 Saudio_file, 1, ifileStart, iwrap

    if (aenv[0] == 1 && aenv[ksmps-1] == 1) then
        {0} = a0
    else
        {0} = {0} * ainv + a0 * aenv
    endif


elseif (ichannels == 2) then

    a0, a1  diskin2 Saudio_file, 1, ifileStart, iwrap
    a_mono = (a0 + a1) * 0.5

    if (aenv[0] == 1 && aenv[ksmps-1] == 1) then
        {0} = a_mono
    else
        {0} = {0} * ainv + a_mono * aenv
    endif

else

endif
`;

export function getPlaybackInstrumentOrc(panningEnabled = false, nchnls = 2): string {
  if (!panningEnabled) {
    return PLAYBACK_INSTRUMENT_ORC;
  }
  if (nchnls === 1) {
    return PLAYBACK_INSTRUMENT_ORC_MONO;
  }
  return PLAYBACK_INSTRUMENT_ORC_PANNING;
}

/** Renders the legacy reader into local audio signals when the Blue Mixer is disabled. */
export function directPlaybackInstrumentOrc(panningEnabled: boolean, nchnls: number): string {
  // The reader adds to buses the mixer normally clears every control block.
  if (nchnls === 1) {
    const body = PLAYBACK_INSTRUMENT_ORC_MONO.replaceAll('{0}', 'aDirectL');
    return `aDirectL = 0\n${body}\noutc aDirectL\n`;
  }
  const body = getPlaybackInstrumentOrc(panningEnabled, nchnls)
    .replaceAll('{0}', 'aDirectL')
    .replaceAll('{1}', 'aDirectR');
  return `aDirectL = 0\naDirectR = 0\n${body}\noutc aDirectL, aDirectR\n`;
}

export function boundedPlaybackInstrumentOrc(options: {
  readonly reader: string;
  readonly channels: 1 | 2;
  readonly nchnls: number;
  readonly panning: boolean;
  readonly outputs?: readonly [string, string];
  readonly processing?: {
    readonly gainDb: number;
    readonly invertPolarity: boolean;
    readonly channelMode: AudioClipChannelMode;
  };
}): string {
  const { reader, channels, nchnls, panning, outputs, processing } = options;
  const sourceMono = channels === 1;
  const routeRight = nchnls !== 1 && (!sourceMono || panning);
  const width = sourceMono && panning && nchnls !== 1 ? ' / sqrt(2)' : '';
  const channelMode = processing?.channelMode ?? 'stereo';
  let leftRaw = `aBlueClipLeft${width}`;
  let rightRaw = sourceMono ? `aBlueClipLeft${width}` : 'aBlueClipRight';
  if (!sourceMono) {
    if (channelMode === 'mono') {
      leftRaw = '(aBlueClipLeft + aBlueClipRight) * 0.5';
      rightRaw = leftRaw;
    } else if (channelMode === 'left') {
      leftRaw = 'aBlueClipLeft';
      rightRaw = 'aBlueClipLeft';
    } else if (channelMode === 'right') {
      leftRaw = 'aBlueClipRight';
      rightRaw = 'aBlueClipRight';
    } else if (channelMode === 'swap') {
      leftRaw = 'aBlueClipRight';
      rightRaw = 'aBlueClipLeft';
    }
  }
  const left =
    nchnls === 1 && !sourceMono
      ? channelMode === 'left'
        ? 'aBlueClipLeft'
        : channelMode === 'right'
          ? 'aBlueClipRight'
          : '(aBlueClipLeft + aBlueClipRight) * 0.5'
      : leftRaw;
  const right = rightRaw;
  const gainScale =
    (processing?.invertPolarity ? -1 : 1) *
    (processing && processing.gainDb !== 0 ? dbToLinearGain(processing.gainDb) : 1);
  const envExpr = gainScale === 1 ? 'aBlueClipFade' : `(aBlueClipFade * ${gainScale})`;
  const lines = [
    reader,
    'aBlueClipFade, aBlueClipInverse blue_fade p6, p7, p9, p8, p11, p10',
    `aBlueClipOutL = ${left} * ${envExpr}`,
  ];
  if (routeRight) lines.push(`aBlueClipOutR = ${right} * ${envExpr}`);
  if (outputs) {
    lines.push(`${outputs[0]} += aBlueClipOutL`);
    if (routeRight) lines.push(`${outputs[1]} += aBlueClipOutR`);
  } else if (nchnls === 1) {
    lines.push('outc aBlueClipOutL');
  } else {
    lines.push(routeRight ? 'outc aBlueClipOutL, aBlueClipOutR' : 'outch 1, aBlueClipOutL');
  }
  return lines.join('\n') + '\n';
}
