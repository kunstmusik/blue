/** DSP revision for the stock Csound recipe and its source-boundary conditioning. */
export const AUDIO_CLIP_STRETCH_REVISION = 1;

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
    throw new RangeError('Sync requires a verified mono or stereo recording and a valid excerpt.');
  }
  const sourceInFrame = Math.round(sourceInSeconds * sourceSampleRate);
  const sourceOutFrame = Math.round(sourceOutSeconds * sourceSampleRate);
  if (
    !Number.isSafeInteger(sourceInFrame) ||
    !Number.isSafeInteger(sourceOutFrame) ||
    sourceInFrame >= sourceOutFrame ||
    sourceOutFrame > sourceFrames
  ) {
    throw new RangeError(
      'Select a nonempty excerpt within the recording before syncing this clip.',
    );
  }
  const sampleCount = (sourceOutFrame - sourceInFrame) * channels;
  // GEN01's skip calculation uses signed 32-bit frames. Its table size is measured in samples.
  if (sourceInFrame > 2 ** 31 - 1 || sampleCount > MAX_AUDIO_CLIP_STRETCH_SAMPLES) {
    throw new RangeError(
      'Select a shorter excerpt closer to the start of the recording to sync this clip.',
    );
  }
  return { sourceInFrame, sourceOutFrame, sampleCount };
}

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
opcode BlueAudioClipFrame, aa, aiii
    aFrame, iTable, iFrames, iChannels xin
    aBounded limit aFrame, 0, iFrames - 1
    aFloor = int(aBounded)
    aNext limit aFloor + 1, 0, iFrames - 1
    aNext *= iChannels
    aFraction = aFrame - aFloor
    aBase = aFloor * iChannels
    aL table aBase, iTable
    aLNext table aNext, iTable
    aR table aBase + iChannels - 1, iTable
    aRNext table aNext + iChannels - 1, iTable
    xout aL + (aLNext - aL) * aFraction, aR + (aRNext - aR) * aFraction
endop

opcode BlueAudioClipRead, aa, iiiiiiio
    iTable, iSourceIn, iSourceOut, iSourceRate, iChannels, iFullSeconds, iEntrySeconds, iEndBlockSeconds xin
    ; Use an exact local clock at partial Score blocks and align both channels.
    setksmps 1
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
        aCursor = aTime * iRate
        if iChannels == 1 then
            aStretchL mincer aCursor, 1, 1, iTable, 1, iFFT, 4
            aStretchR = aStretchL
        else
            aStretchL, aStretchR mincer aCursor, 1, 1, iTable, 1, iFFT, 4
        endif
        kAnalysisFrame += 1
    od
    kOutputFrame += 1

    ; Pin the two edges to native-pitch grains. This retains the exact first source
    ; attack, then brings in the warmed spectrum before the body of the pass.
    iGuard = min(0.012, iFullSeconds / 4, iSourceSeconds / 4)
    iEdge = iGuard / 4
    aRemaining = iFullSeconds - aTime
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
    ; Csound can round two absolute Score boundaries in opposite directions.
    ; Resolve that last block inside the edge guard, without moving either boundary.
    iClosingSilence = min(iEndBlockSeconds, iFullSeconds / 4)
    iClosingRamp = min(0.001, iFullSeconds / 4)
    aClose limit (aRemaining - iClosingSilence) / iClosingRamp, 0, 1
    if iEndBlockSeconds > 0 then
        aClosingGain = aClose * aClose * (3 - 2 * aClose)
        aMixedL *= aClosingGain
        aMixedR *= aClosingGain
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
