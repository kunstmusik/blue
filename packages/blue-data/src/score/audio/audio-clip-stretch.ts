import type { AudioClipChannelMode } from './audio-clip';

/** DSP revision for the stock Csound recipe and its source-boundary conditioning. */
export const AUDIO_CLIP_STRETCH_REVISION = 4;

/** Converts an {@link AudioClipChannelMode} enum string to the numeric code used by Csound opcodes. */
export function audioClipChannelModeToNumber(mode: AudioClipChannelMode): number {
  switch (mode) {
    case 'mono':
      return 1;
    case 'left':
      return 2;
    case 'right':
      return 3;
    case 'swap':
      return 4;
    default:
      return 0;
  }
}

/** Converts gain in dB to a linear amplitude multiplier. */
export function dbToLinearGain(gainDb: number): number {
  return 10 ** (gainDb / 20);
}

/** Maximum number of interleaved samples in a bounded stock Csound GEN01 table. */
const MAX_AUDIO_CLIP_STRETCH_SAMPLES = 2 ** 24;

/** Verified recording facts and the half-open selected interval for one bounded stretch table. */
export interface AudioClipStretchSource {
  /** Inclusive start in seconds from the beginning of the recording. */
  readonly sourceInSeconds: number;
  /** Exclusive end in seconds from the beginning of the recording. */
  readonly sourceOutSeconds: number;
  /** Verified source sample rate in hertz. */
  readonly sourceSampleRate: number;
  /** Number of frames in the entire recording, with one sample per channel in each frame. */
  readonly sourceFrames: number;
  /** Verified source channel count, which must be one or two. */
  readonly channels: number;
}

/** The exact frame selection and allocation size for an unnormalized GEN01 table. */
export interface AudioClipStretchBounds {
  /** Inclusive zero-based source frame. */
  readonly sourceInFrame: number;
  /** Exclusive zero-based source frame. */
  readonly sourceOutFrame: number;
  /** Number of interleaved samples in the table, including all channels. */
  readonly sampleCount: number;
}

/**
 * Rounds each selected boundary independently to its nearest absolute source frame.
 * @param source - A positive mono or stereo recording and its selected interval in source seconds.
 * @returns The nonempty frame selection and the number of interleaved table samples.
 * @throws {RangeError} If media facts cannot establish a representable GEN01 interval.
 */
export function getAudioClipStretchBounds(source: AudioClipStretchSource): AudioClipStretchBounds {
  const { sourceInSeconds, sourceOutSeconds, sourceSampleRate, sourceFrames, channels } = source;
  if (
    !Number.isFinite(sourceInSeconds) ||
    !Number.isFinite(sourceOutSeconds) ||
    sourceInSeconds < 0 ||
    sourceOutSeconds <= sourceInSeconds ||
    !Number.isSafeInteger(sourceSampleRate) ||
    sourceSampleRate <= 0 ||
    !Number.isSafeInteger(sourceFrames) ||
    sourceFrames <= 0 ||
    (channels !== 1 && channels !== 2)
  ) {
    throw new RangeError('Select a valid excerpt from a verified mono or stereo recording.');
  }
  const sourceInFrame = Math.round(sourceInSeconds * sourceSampleRate);
  const sourceOutFrame = Math.round(sourceOutSeconds * sourceSampleRate);
  if (
    !Number.isSafeInteger(sourceInFrame) ||
    !Number.isSafeInteger(sourceOutFrame) ||
    sourceInFrame >= sourceOutFrame ||
    sourceOutFrame > sourceFrames
  ) {
    throw new RangeError('Select a nonempty excerpt within the verified recording.');
  }
  const sampleCount = (sourceOutFrame - sourceInFrame) * channels;
  // GEN01's skip calculation uses signed 32-bit frames. Its table size is measured in samples.
  if (sourceInFrame > 2 ** 31 - 1 || sampleCount > MAX_AUDIO_CLIP_STRETCH_SAMPLES) {
    throw new RangeError('Select a shorter excerpt closer to the start of the recording.');
  }
  return { sourceInFrame, sourceOutFrame, sampleCount };
}

/** Channel selection and signed gain shared by private preparation and live streaming. */
export const AUDIO_CLIP_CONDITION_ORC = `opcode BlueAudioClipCondition, aa, aaiiii
    aInL, aInR, iChannels, iChannelMode, iGainLinear, iInvert xin
    aL = aInL
    aR = iChannels == 1 ? aInL : aInR
    if iChannels != 1 then
        if iChannelMode == 1 then
            aMono = (aL + aR) * 0.5
            aL = aMono
            aR = aMono
        elseif iChannelMode == 2 then
            aR = aL
        elseif iChannelMode == 3 then
            aL = aR
        elseif iChannelMode == 4 then
            aSwap = aL
            aL = aR
            aR = aSwap
        endif
    endif
    iScale = iInvert == 1 ? -iGainLinear : iGainLinear
    xout aL * iScale, aR * iScale
endop`;

/**
 * Dry Csound opcodes shared by standalone Score and private clip preparation.
 * BlueAudioClipTable can load verified source frames at global initialization.
 * BlueAudioClipRead reuses that table at a full-pass output duration and an output-seconds entry phase.
 * Control-block scheduling can pass the block length in seconds for the last edge guard.
 * BlueAudioClipStretch combines both operations for a single preparation.
 */
export const AUDIO_CLIP_STRETCH_ORC = `
opcode BlueAudioClipTable, i, Siiii
    Sfile, iSourceIn, iSourceOut, iSourceRate, iChannels xin
    iSamples = (iSourceOut - iSourceIn) * iChannels
    iActualRate filesr Sfile
    iActualChannels filenchnls Sfile
    iActualSeconds filelen Sfile
    if iActualRate != iSourceRate || iActualChannels != iChannels || round(iActualSeconds * iActualRate) < iSourceOut then
        prints "AudioClip source layout, sample rate, or excerpt changed: %s\\n", Sfile
        exitnow -1
    endif
    iId ftgen 0, 0, -iSamples, -1, Sfile, iSourceIn / iSourceRate, 0, 0
    iActualSamples ftlen iId
    if iActualSamples != iSamples then
        prints "AudioClip source table could not load the verified excerpt: %s\\n", Sfile
        exitnow -1
    endif
    xout iId
endop

; Interpolation stays within each channel and within the selected source table.
opcode BlueAudioClipFrame, aa, aiiio
    aFrame, iTable, iFrames, iChannels, iLoop xin
    if iLoop == 1 then
        aBounded wrap aFrame, 0, iFrames
        aFloor = int(aBounded)
        aNext wrap aFloor + 1, 0, iFrames
    else
        aBounded limit aFrame, 0, iFrames - 1
        aFloor = int(aBounded)
        aNext limit aFloor + 1, 0, iFrames - 1
    endif
    aNext *= iChannels
    aFraction = aBounded - aFloor
    aBase = aFloor * iChannels
    aL table aBase, iTable
    aLNext table aNext, iTable
    aR table aBase + iChannels - 1, iTable
    aRNext table aNext + iChannels - 1, iTable
    xout aL + (aLNext - aL) * aFraction, aR + (aRNext - aR) * aFraction
endop

${AUDIO_CLIP_CONDITION_ORC}

opcode BlueAudioClipRepitchRead, aa, iiiiiiiooo
    iTable, iSourceIn, iSourceOut, iSourceRate, iChannels, iFullSeconds, iEntrySeconds, iEndBlockSeconds, iReverse, iLoop xin
    setksmps 1
    iFrames = iSourceOut - iSourceIn
    iSourceSeconds = iFrames / iSourceRate
    iRate = iSourceSeconds / iFullSeconds
    kOutputFrame init 0
    aTime = iEntrySeconds + kOutputFrame / sr
    kOutputFrame += 1
    if iReverse == 1 then
        aFrame = (iFrames - 1) - aTime * iRate * iSourceRate
    else
        aFrame = aTime * iRate * iSourceRate
    endif
    aL, aR BlueAudioClipFrame aFrame, iTable, iFrames, iChannels, iLoop
    aRemaining = iFullSeconds - aTime
    iClosingSilence = min(iEndBlockSeconds, iFullSeconds / 4)
    iClosingRamp = min(0.001, iFullSeconds / 4)
    aClose limit (aRemaining - iClosingSilence) / iClosingRamp, 0, 1
    if iEndBlockSeconds > 0 then
        aClosingGain = aClose * aClose * (3 - 2 * aClose)
        aL *= aClosingGain
        aR *= aClosingGain
    elseif iLoop == 0 then
        aNativeGate limit aRemaining * sr, 0, 1
        aL *= aNativeGate
        aR *= aNativeGate
    endif
    xout aL, aR
endop

opcode BlueAudioClipRead, aa, iiiiiiioooo
    iTable, iSourceIn, iSourceOut, iSourceRate, iChannels, iFullSeconds, iEntrySeconds, iEndBlockSeconds, iPitchRatio, iReverse, iLoop xin
    ; Use an exact local clock at partial Score blocks and align both channels.
    setksmps 1
    iPitch = iPitchRatio > 0 ? iPitchRatio : 1
    iFrames = iSourceOut - iSourceIn
    iSourceSeconds = iFrames / iSourceRate
    iRate = iSourceSeconds / iFullSeconds
    iFFT = 1024
    ; Run only the bounded analysis history at entry. Mincer wraps within the selected
    ; table, including during warm-up. No pre-entry audio reaches the Track.
    kAnalysisFrame init -iFFT
    kOutputFrame init 0
    while kAnalysisFrame <= kOutputFrame do
        aTime = iEntrySeconds + kAnalysisFrame / sr
        if iReverse == 1 then
            aCursor = iSourceSeconds - aTime * iRate
        else
            aCursor = aTime * iRate
        endif
        if iLoop == 1 then
            aCursor wrap aCursor, 0, iSourceSeconds
        endif
        if iChannels == 1 then
            aStretchL mincer aCursor, 1, iPitch, iTable, 1, iFFT, 4
            aStretchR = aStretchL
        else
            aStretchL, aStretchR mincer aCursor, 1, iPitch, iTable, 1, iFFT, 4
        endif
        kAnalysisFrame += 1
    od
    kOutputFrame += 1

    aRemaining = iFullSeconds - aTime
    if iPitch == 1 && iReverse == 0 then
        ; Pin the two edges to native-pitch grains. This retains the exact first source
        ; attack, then brings in the warmed spectrum before the body of the pass.
        iGuard = min(0.012, iFullSeconds / 4, iSourceSeconds / 4)
        iEdge = iGuard / 4
        aHeadWeight limit (iGuard - aTime) / (iGuard - iEdge), 0, 1
        aTailWeight limit (iGuard - aRemaining) / (iGuard - iEdge), 0, 1
        aHeadWeight = aHeadWeight * aHeadWeight * (3 - 2 * aHeadWeight)
        aTailWeight = aTailWeight * aTailWeight * (3 - 2 * aTailWeight)

        aHeadL, aHeadR BlueAudioClipFrame aTime * iSourceRate, iTable, iFrames, iChannels
        aTailL, aTailR BlueAudioClipFrame iFrames - aRemaining * iSourceRate, iTable, iFrames, iChannels
        ; A short correction converges to the first sample from the outgoing slope.
        ; For an already periodic recording it is close to zero. Both channels use
        ; the same timing and interpolation, including opposite-polarity sources.
        iFirstL table 0, iTable
        iFirstR table iChannels - 1, iTable
        iLastL table (iFrames - 1) * iChannels, iTable
        iLastR table iFrames * iChannels - 1, iTable
        iBeforeLastL table max(0, iFrames - 2) * iChannels, iTable
        iBeforeLastR table max(0, iFrames - 2) * iChannels + iChannels - 1, iTable
        aEndStep limit 1 - aRemaining * iSourceRate, 0, 1
        aCorrection limit 1 - aRemaining / iEdge, 0, 1
        aCorrection = aCorrection * aCorrection * (3 - 2 * aCorrection)
        aTailL += aEndStep * (iLastL - iBeforeLastL) + aCorrection * (iFirstL - 2 * iLastL + iBeforeLastL)
        aTailR += aEndStep * (iLastR - iBeforeLastR) + aCorrection * (iFirstR - 2 * iLastR + iBeforeLastR)
        aStretchWeight = 1 - aHeadWeight - aTailWeight
        aMixedL = aStretchL * aStretchWeight + aHeadL * aHeadWeight + aTailL * aTailWeight
        aMixedR = aStretchR * aStretchWeight + aHeadR * aHeadWeight + aTailR * aTailWeight
    else
        aMixedL = aStretchL
        aMixedR = aStretchR
    endif
    ; Csound can round two absolute Score boundaries in opposite directions.
    ; Resolve that last block inside the edge guard, without moving either boundary.
    iClosingSilence = min(iEndBlockSeconds, iFullSeconds / 4)
    iClosingRamp = min(0.001, iFullSeconds / 4)
    aClose limit (aRemaining - iClosingSilence) / iClosingRamp, 0, 1
    if iEndBlockSeconds > 0 then
        aClosingGain = aClose * aClose * (3 - 2 * aClose)
        aMixedL *= aClosingGain
        aMixedR *= aClosingGain
    elseif iLoop == 0 then
        aNativeGate limit aRemaining * sr, 0, 1
        aMixedL *= aNativeGate
        aMixedR *= aNativeGate
    endif
    xout aMixedL, aMixedR
endop

opcode BlueAudioClipStretch, aa, Siiiiii
    Sfile, iSourceIn, iSourceOut, iSourceRate, iChannels, iFullSeconds, iEntrySeconds xin
    iTable BlueAudioClipTable Sfile, iSourceIn, iSourceOut, iSourceRate, iChannels
    aL, aR BlueAudioClipRead iTable, iSourceIn, iSourceOut, iSourceRate, iChannels, iFullSeconds, iEntrySeconds
    xout aL, aR
endop
`;
