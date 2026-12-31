import { Channel } from '../../mixer/channel';
import { Mixer } from '../../mixer/mixer';
import { GenericInstrument } from '../../instruments/generic-instrument';
import { CompileData } from '../../compile-data';
import { Note } from '../../sound-objects/note';
import { NoteList } from '../../sound-objects/note-list';
import { TimeContext } from '../../time/time-context';
import { AudioClip } from '../audio/audio-clip';
import { stockAudioFilenameExpression } from '../audio/stock-windows-audio-path';
import { BLUE_FADE_UDO } from '../audio/blue-fade-udo';
import {
  boundedPlaybackInstrumentOrc,
  directPlaybackInstrumentOrc,
  getPlaybackInstrumentOrc,
} from '../audio/playback-instrument-orc';
import { AudioLayoutCompileError } from '../audio/audio-layout';
import {
  getScoreAudioClipSourceBounds,
  namedClipCompileError,
  scoreAudioExcerptPlans,
  usesScoreAudioClipTable,
} from '../../blue-data/csd-audio-clip-score';
import {
  AUDIO_CLIP_CONDITION_ORC,
  AUDIO_CLIP_STRETCH_ORC,
  audioClipChannelModeToNumber,
  dbToLinearGain,
} from '../audio/audio-clip-stretch';
import {
  getAudioClipPlaybackDurationBeats,
  getAudioClipScoreInterval,
  getConstantTempo,
  isSyncedAudioClipMode,
  validateAudioClipFades,
  type AudioClipScoreInterval,
} from '../audio/audio-clip-timing';
import type { TempoMap } from '../../time/tempo-map';
import { fadeTypeToCsound } from '../audio/fade-type';
import {
  isExcludedSharedScoreReader,
  recordPerformedTrackNotes,
  recordSharedScoreReader,
  sharedPlaybackCompilations,
} from '../runtime-score-provenance';

const AUDIO_INSTRUMENT_PREFIX = 'track-audio-instrument:';
const clipPlaybackClocks = new WeakMap<CompileData, number>();
const auditionReaderClocks = new WeakMap<CompileData, TempoMap>();
const preparedClips = new WeakMap<CompileData, WeakMap<AudioClip, string>>();

export function registerPreparedClipAudio(
  compileData: CompileData,
  clip: AudioClip,
  path: string,
): void {
  let paths = preparedClips.get(compileData);
  if (!paths) {
    paths = new WeakMap();
    preparedClips.set(compileData, paths);
  }
  paths.set(clip, path);
}
const filenameEncoder = new TextEncoder();
const filenameDecoder = new TextDecoder();
const MAX_CLIP_PLAYBACK_PATH_BYTES = 4096;
/** Fixed numeric p-fields in a Clip reader event, excluding its UTF-8 filename. */
export const CLIP_AUDIO_READER_FIXED_FIELDS = 14;

// Runtime voice dispatch accepts only numeric p-fields. p4 is the byte count,
// followed by the host-verified path at p13 and then the channel mode and signed gain.
const clipPathDecodeOrc = (firstField: number) => `iField = ${firstField}
while iField < ${firstField} + iPathLength do
    iByte pindex iField
    Sbyte sprintf "%c", iByte
    Saudio_file strcat Saudio_file, Sbyte
    iField += 1
od`;
const LEGACY_WINDOWS_FILENAME_ORC = `Saudio_file = p4
SPlatform getcfg 6
iWindows strcmp SPlatform, "Win32"
iPathLength = p13
if iWindows == 0 && iPathLength > 0 then
    Saudio_file strcpy ""
    ${clipPathDecodeOrc(14).replaceAll('\n', '\n    ')}
endif`;
const CLIP_PLAYBACK_FILENAME_ORC = `iPathLength = p4
Saudio_file init ""
${clipPathDecodeOrc(13)}
iClipChannelMode pindex iField
iClipGain pindex iField + 1`;
const SHARED_READER_SETUP_ORC = `ichannels blueSharedReaderInfo ifileStart, iwrap
iPathLength = p4
iClipChannelMode pindex 13 + iPathLength
iClipGain pindex 14 + iPathLength`;

export function prepareClipAudioReaders(
  compileData: CompileData,
  trackIds: Iterable<string>,
  context: TimeContext,
  secondsPerBeat: number,
  audition = false,
): void {
  if (audition) auditionReaderClocks.set(compileData, context.getTempoMap());
  clipPlaybackClocks.set(compileData, secondsPerBeat);
  compileData.appendGlobalOrc(AUDIO_CLIP_CONDITION_ORC);
  const targets = Array.from(trackIds, (id) =>
    ensureTrackAudioPlaybackInstrument(id, context, compileData),
  );
  if (sharedPlaybackCompilations.has(compileData) && targets.length) {
    compileData.appendGlobalOrc(';@blue-shared-prepared-readers ' + targets.join(' '));
  }
}

function readClipPlaybackFilename(clip: AudioClip, compileData: CompileData): Uint8Array {
  const authoredPath = clip.getAudioFile();
  const manifest = compileData.getAudioLayoutManifest();
  const media = manifest?.observations.get(authoredPath);
  const prepared = preparedClips.get(compileData)?.get(clip);
  const path = prepared ?? manifest?.playbackPaths?.get(authoredPath);
  if (
    media?.status === 'unsupported' ||
    (media?.status === 'verified' && media.channels !== 1 && media.channels !== 2)
  ) {
    throw new Error(`Clips playback requires a mono or stereo recording ("${authoredPath}").`);
  }
  if (!media || media.status !== 'verified' || !path) {
    throw new Error(
      `Resolve or relink the audio file "${authoredPath}" before launching this clip.`,
    );
  }
  const windowsBytes = prepared ? undefined : manifest?.windowsPlaybackPathBytes?.get(authoredPath);
  const playbackPath = windowsBytes ? filenameDecoder.decode(Uint8Array.from(windowsBytes)) : path;
  const bytes = filenameEncoder.encode(playbackPath);
  if (
    bytes.length === 0 ||
    bytes.length > MAX_CLIP_PLAYBACK_PATH_BYTES ||
    playbackPath.includes('\0') ||
    filenameDecoder.decode(bytes) !== playbackPath
  ) {
    throw new Error(`Relink "${authoredPath}" to an audio file with a supported UTF-8 path.`);
  }
  if (
    !Number.isFinite(clip.getFileStartTime()) ||
    clip.getFileStartTime() < 0 ||
    (!clip.isLooping() && media.duration !== undefined && clip.getFileStartTime() >= media.duration)
  ) {
    throw new Error(`Set a source offset within the audio file "${authoredPath}".`);
  }
  return bytes;
}

function ensureTrackFadeOpcode(compileData: CompileData): void {
  if (compileData.getCompilationVariable('BLUE_FADE_UDO') != null) return;
  compileData.appendGlobalOrc(BLUE_FADE_UDO);
  compileData.setCompilationVariable('BLUE_FADE_UDO', {});
}

function findAssociatedChannel(compileData: CompileData, trackId: string): Channel | undefined {
  for (const channel of compileData.getChannelIdAssignments().keys()) {
    if (channel.getAssociation() === trackId) return channel;
  }
  return undefined;
}

/**
 * Generates Csound playback notes for audio clips in a track render window.
 * Windows separators and file URLs are resolved in the host's audio layout manifest.
 * @throws {AudioLayoutCompileError} If the layout is unsupported or a filename cannot be played faithfully.
 */
export function generateTrackAudioPlaybackNotes(
  trackId: string,
  clips: readonly AudioClip[],
  context: TimeContext,
  compileData: CompileData,
  startTime: number,
  endTime: number,
): NoteList {
  if (clips.length === 0) return new NoteList();

  const manifest = compileData.getAudioLayoutManifest();
  const secondsPerBeat = clipPlaybackClocks.get(compileData);
  const plan = scoreAudioExcerptPlans.get(compileData);
  const clock = plan?.clock ?? context.getTempoMap();
  if (secondsPerBeat === undefined && compileData.isPanningEnabled()) {
    if (compileData.getNchnls() > 2) {
      throw new AudioLayoutCompileError(
        `Unsupported project output channel count (${compileData.getNchnls()})`,
        {
          code: 'UNSUPPORTED_OUTPUT_CHANNELS',
          outputChannels: compileData.getNchnls(),
        },
      );
    }

    for (const clip of clips) {
      if (clip.getExcerpt() || usesScoreAudioClipTable(clip)) continue;
      const filePath = clip.getAudioFile();
      const observation =
        manifest?.observations.get(filePath) ??
        manifest?.observations.get(filePath.replace(/\\/g, '/')) ??
        manifest?.observations.get(filePath.replace(/\//g, '\\'));

      if (!observation) {
        throw new AudioLayoutCompileError(`Missing audio layout observation for '${filePath}'`, {
          code: 'MISSING_AUDIO_LAYOUT',
          filePath,
        });
      }

      if (observation.status === 'unreadable') {
        throw new AudioLayoutCompileError(`Audio file is unreadable: '${filePath}'`, {
          code: 'UNREADABLE_AUDIO_FILE',
          filePath,
        });
      }

      if (
        observation.status === 'unsupported' ||
        observation.channels === 'unsupported' ||
        (typeof observation.channels === 'number' && observation.channels > 2)
      ) {
        throw new AudioLayoutCompileError(
          `Unsupported source channel count (${observation.channels}) for '${filePath}'`,
          { code: 'UNSUPPORTED_SOURCE_CHANNELS', filePath, observedChannels: observation.channels },
        );
      }
    }
  }

  ensureTrackFadeOpcode(compileData);

  let legacyInstrumentId: number | undefined;
  const notes = new NoteList();
  const usesEndTime = endTime > startTime;
  const adjustedEndTime = endTime - startTime;

  for (const clip of clips) {
    if (isExcludedSharedScoreReader(compileData, clip)) continue;
    const excerpt = clip.getExcerpt();
    if (secondsPerBeat === undefined && (excerpt || usesScoreAudioClipTable(clip))) {
      const event = plan?.events.get(clip);
      const interval = plan
        ? event?.interval
        : getAudioClipScoreInterval(clip, context, startTime, endTime, clock);
      if (interval) {
        const tempo = plan
          ? (event?.tempo ?? null)
          : getConstantTempo(clock, interval.entry, interval.exit);
        const note = makeBoundedScoreNote(
          trackId,
          clip,
          compileData,
          interval,
          clock,
          tempo,
          startTime,
        );
        if (note) {
          recordSharedScoreReader(compileData, clip, note);
          recordPerformedTrackNotes(compileData, trackId, [note], clip);
          notes.add(note);
        }
      }
      continue;
    }
    const clipStart = clip.getStartTime().toBeats(context);
    const prepared = preparedClips.get(compileData)?.has(clip) ?? false;
    const sourceSampleRate = manifest?.observations.get(clip.getAudioFile())?.sampleRate;
    let clipFileStart = clip.getFileStartTime();
    if (excerpt) {
      if (prepared) clipFileStart = 0;
      else if (sourceSampleRate)
        clipFileStart = Math.round(clipFileStart * sourceSampleRate) / sourceSampleRate;
    }
    const auditionClock = auditionReaderClocks.get(compileData);
    const auditionInterval = auditionClock
      ? getAudioClipScoreInterval(clip, context, startTime, endTime, auditionClock)
      : undefined;
    if (auditionInterval === null) continue;
    const clipDur = auditionInterval
      ? auditionInterval.end - auditionInterval.start
      : secondsPerBeat === undefined
        ? clip.getTimelineDurationBeats(context)
        : getAudioClipPlaybackDurationBeats(clip, context, secondsPerBeat);
    const clipSeconds = auditionClock
      ? auditionClock.beatsToSeconds(clipStart + clipDur) - auditionClock.beatsToSeconds(clipStart)
      : clipDur * (secondsPerBeat ?? 1);
    if (secondsPerBeat !== undefined) {
      if (!Number.isFinite(clipSeconds) || clipSeconds <= 0)
        throw new Error('Set a finite positive duration for the AudioClip.');
      validateAudioClipFades(clip.getFadeIn(), clip.getFadeOut(), clipSeconds);
    }
    const clipEnd = clipStart + clipDur;
    if (clipEnd <= startTime || (usesEndTime && clipStart >= endTime)) continue;

    const startOffset = Math.max(startTime - clipStart, 0);
    const newStart = Math.max(clipStart - startTime, 0);
    const newEnd = clipEnd - startTime;
    const newDuration =
      usesEndTime && newEnd > adjustedEndTime ? adjustedEndTime - newStart : newEnd - newStart;

    const filename =
      secondsPerBeat === undefined ? undefined : readClipPlaybackFilename(clip, compileData);
    const filePath = clip.getAudioFile();
    const windowsBytes = filename ? undefined : manifest?.windowsPlaybackPathBytes?.get(filePath);
    const windowsScorePaths = !!manifest?.windowsPlaybackPathBytes?.size;
    const note = Note.createNote(
      filename
        ? CLIP_AUDIO_READER_FIXED_FIELDS + filename.length
        : windowsScorePaths
          ? 13 + (windowsBytes?.length ?? 0)
          : 12,
    );
    const legacyProcessing =
      !prepared &&
      secondsPerBeat === undefined &&
      (clip.getGainDb() !== 0 || clip.isInvertPolarity() || clip.getChannelMode() !== 'stereo')
        ? {
            gainDb: clip.getGainDb(),
            invertPolarity: clip.isInvertPolarity(),
            channelMode: clip.getChannelMode(),
          }
        : undefined;
    if (legacyProcessing) {
      note.setPField(
        String(
          ensureProcessedLegacyAudioInstrument(trackId, context, compileData, legacyProcessing),
        ),
        1,
      );
    } else {
      legacyInstrumentId ??= ensureTrackAudioPlaybackInstrument(trackId, context, compileData);
      note.setPField(String(legacyInstrumentId), 1);
    }
    note.setStartTime(newStart);
    note.setSubjectiveDuration(newDuration);
    const playbackPath = manifest?.playbackPaths?.get(filePath) ?? filePath;
    if (!filename && playbackPath.includes('\\')) {
      throw new AudioLayoutCompileError(
        'Csound cannot faithfully open audio file ' +
          JSON.stringify(filePath) +
          ' because its playback path contains a literal backslash. Rename or relink the file using a path without backslashes.',
        { code: 'UNREADABLE_AUDIO_FILE', filePath },
      );
    }
    if (filename) {
      note.setPField(String(filename.length), 4);
      filename.forEach((byte, index) => note.setPField(String(byte), 13 + index));
      // Private derivatives already include these controls.
      const channelMode = prepared ? 0 : audioClipChannelModeToNumber(clip.getChannelMode());
      const gain = prepared
        ? 1
        : (clip.isInvertPolarity() ? -1 : 1) * dbToLinearGain(clip.getGainDb());
      note.setPField(String(channelMode), 13 + filename.length);
      note.setPField(String(gain), 14 + filename.length);
    } else {
      const scoreFile = playbackPath
        .replaceAll('"', '\\"')
        .replaceAll('$', '\\$')
        .replaceAll('\r', '\\r')
        .replaceAll('\n', '\\n');
      note.setPField(`"${scoreFile}"`, 4);
      if (windowsScorePaths) note.setPField(String(windowsBytes?.length ?? 0), 13);
      windowsBytes?.forEach((byte, index) => note.setPField(String(byte), 14 + index));
    }
    note.setPField(String(clipFileStart), 5);
    const enteredSeconds = auditionClock
      ? auditionClock.beatsToSeconds(clipStart + startOffset) -
        auditionClock.beatsToSeconds(clipStart)
      : startOffset * (secondsPerBeat ?? 1);
    note.setPField(String(enteredSeconds), 6);
    note.setPField(String(clipSeconds), 7);
    note.setPField(fadeTypeToCsound(clip.getFadeInType()).toString(), 8);
    note.setPField(String(clip.getFadeIn()), 9);
    note.setPField(fadeTypeToCsound(clip.getFadeOutType()).toString(), 10);
    note.setPField(String(clip.getFadeOut()), 11);
    note.setPField(!excerpt && clip.isLooping() ? '1' : '0', 12);
    note.setTrackInstrumentTarget('preserve');
    recordSharedScoreReader(compileData, clip, note);
    recordPerformedTrackNotes(compileData, trackId, [note], clip);
    notes.add(note);
  }

  return notes;
}

function csoundAudioPath(path: string, clip: AudioClip): string {
  if (path.includes('\\') || path.includes('\0'))
    throw namedClipCompileError(
      clip,
      'relink the recording to a path Csound can open.',
      'UNREADABLE_AUDIO_FILE',
    );
  return (
    '"' +
    path
      .replaceAll('"', '\\"')
      .replaceAll('$', '\\$')
      .replaceAll('\r', '\\r')
      .replaceAll('\n', '\\n') +
    '"'
  );
}

function makeBoundedScoreNote(
  trackId: string,
  clip: AudioClip,
  compileData: CompileData,
  interval: AudioClipScoreInterval,
  clock: TempoMap,
  tempo: number | null,
  windowStart: number,
): Note | null {
  const file = clip.getAudioFile();
  const manifest = compileData.getAudioLayoutManifest();
  const media = manifest?.observations.get(file);
  const authoredExcerpt = clip.getExcerpt();
  const mode = authoredExcerpt?.mode ?? 'original';
  const synced = isSyncedAudioClipMode(mode);
  const pitchRatio = mode === 'repitch' ? 1 : clip.getPitchRatio();
  const reverse = clip.isReverse();
  const gainDb = clip.getGainDb();
  const invertPolarity = clip.isInvertPolarity();
  const channelMode = clip.getChannelMode();
  if (
    media?.status !== 'verified' ||
    typeof media.channels !== 'number' ||
    !media.sampleRate ||
    (media.frameCount === undefined && media.duration === undefined)
  )
    throw namedClipCompileError(
      clip,
      'verify or relink the original mono or stereo WAV/AIFF recording.',
      'MISSING_AUDIO_LAYOUT',
    );

  const { channels, sampleRate } = media;
  const startSeconds = clock.beatsToSeconds(interval.start);
  const enteredSeconds = clock.beatsToSeconds(interval.entry) - startSeconds;
  const outputSeconds = clock.beatsToSeconds(interval.end) - startSeconds;
  if (synced && !tempo)
    throw namedClipCompileError(
      clip,
      'use a constant tempo for the audible interval.',
      'UNSUPPORTED_AUDIO_CLIP_TEMPO',
    );
  let bounds;
  try {
    if (authoredExcerpt) {
      validateAudioClipFades(clip.getFadeIn(), clip.getFadeOut(), outputSeconds);
    }
    bounds = getScoreAudioClipSourceBounds(
      { clip, outputSeconds, entrySeconds: enteredSeconds },
      media,
    );
  } catch (error) {
    throw namedClipCompileError(clip, (error as Error).message, 'INVALID_AUDIO_CLIP_EXCERPT');
  }
  if (!bounds) return null;
  const { sourceInFrame, sourceOutFrame, sampleCount } = bounds;
  const usesTableReader = sampleCount > 0;
  const filename = manifest?.playbackPaths?.get(file) ?? file;
  const windowsBytes = manifest?.windowsPlaybackPathBytes?.get(file);
  // Stock GEN01 copies the filename into a 512-byte buffer, including its terminator.
  if (usesTableReader && (windowsBytes?.length ?? filenameEncoder.encode(filename).length) > 511)
    throw namedClipCompileError(
      clip,
      'relink the original recording from a shorter path for stock Csound GEN01.',
      'UNREADABLE_AUDIO_FILE',
    );
  const playbackPath = stockAudioFilenameExpression(
    compileData,
    csoundAudioPath(filename, clip),
    windowsBytes,
  );

  const key = JSON.stringify([
    'bounded-track-audio',
    trackId,
    playbackPath,
    channels,
    sampleRate,
    sourceInFrame,
    sourceOutFrame,
    mode,
    !!authoredExcerpt,
    pitchRatio,
    reverse,
    gainDb,
    invertPolarity,
    channelMode,
  ]);
  let instrumentId = compileData.getCompilationVariable(key);
  if (typeof instrumentId !== 'number') {
    let reader: string;
    if (usesTableReader) {
      if (compileData.getCompilationVariable(AUDIO_CLIP_STRETCH_ORC) === undefined) {
        compileData.appendGlobalOrc(AUDIO_CLIP_STRETCH_ORC);
        compileData.setCompilationVariable(AUDIO_CLIP_STRETCH_ORC, true);
      }
      const tableKey = JSON.stringify([
        'blue-clip-table',
        playbackPath,
        sourceInFrame,
        sourceOutFrame,
        sampleRate,
        channels,
      ]);
      let table = compileData.getCompilationVariable(tableKey);
      if (typeof table !== 'string') {
        const count = Number(compileData.getCompilationVariable('blue-clip-table-count') ?? 0);
        table = `giBlueClipSource${count}`;
        compileData.setCompilationVariable('blue-clip-table-count', count + 1);
        compileData.setCompilationVariable(tableKey, table);
        compileData.appendGlobalOrc(`${table} BlueAudioClipTable ${playbackPath}, ${sourceInFrame}, ${sourceOutFrame}, ${sampleRate}, ${channels}
`);
      }
      const useRepitchOpcode = mode === 'repitch' || (mode === 'original' && pitchRatio === 1);
      const boundsArguments = `${table}, ${sourceInFrame}, ${sourceOutFrame}, ${sampleRate}, ${channels}, iBluePassSeconds, iBlueEntrySeconds, iBlueEndBlock`;
      const read = useRepitchOpcode
        ? `BlueAudioClipRepitchRead ${boundsArguments}, ${reverse ? 1 : 0}, p12`
        : `BlueAudioClipRead ${boundsArguments}, ${pitchRatio}, ${reverse ? 1 : 0}, p12`;
      reader = `iBluePassSeconds = ${authoredExcerpt ? 'round(p13 * sr) / sr' : 'p13'}
iBlueEntrySeconds = round(p14 * sr) / sr
iBlueEndBlock = ${authoredExcerpt ? 'ksmps / sr' : '0'}
aBlueClipLeft, aBlueClipRight ${read}`;
    } else {
      // Default interpolation preserves the recording's speed at a different project sample rate.
      const operands = `${playbackPath}, 1, p5 + p6, 0`;
      reader =
        channels === 1
          ? `aBlueClipLeft diskin2 ${operands}`
          : `aBlueClipLeft, aBlueClipRight diskin2 ${operands}`;
      // Csound rounds note ends to control blocks. Count project frames as in
      // getAudioClipRenderedEntry. At half frames Math.round rounds up,
      // whereas Csound round can select the lower even frame.
      if (authoredExcerpt) {
        reader += `
iBlueClipEntry = floor(p6 * sr + 0.5)
aBlueClipPosition line iBlueClipEntry, 1, iBlueClipEntry + sr
aBlueClipMask cmp aBlueClipPosition, "<", floor(p7 * sr + 0.5)
aBlueClipLeft *= aBlueClipMask`;
        if (channels === 2) reader += '\naBlueClipRight *= aBlueClipMask';
      }
    }
    const instrument = new GenericInstrument();
    const channel = findAssociatedChannel(compileData, trackId);
    const channelId = channel && compileData.getChannelIdAssignments().get(channel);
    const output = (index: number) =>
      channelId === undefined
        ? Mixer.getSubChannelVar(Mixer.MASTER_CHANNEL, index)
        : Mixer.getChannelVar(channelId, index);
    instrument.setText(
      boundedPlaybackInstrumentOrc({
        reader,
        channels,
        nchnls: compileData.getNchnls(),
        panning: compileData.isPanningEnabled(),
        outputs: compileData.isMixerEnabled() ? [output(0), output(1)] : undefined,
        processing: { gainDb, invertPolarity, channelMode },
      }),
    );
    instrument.setName(`Track Audio Excerpt (${trackId})`);
    instrumentId = compileData.addInstrument(instrument);
    compileData.addInstrSourceId(instrument, trackId);
    compileData.setCompilationVariable(key, instrumentId);
  }
  const legacyLoop = !authoredExcerpt && clip.isLooping();
  let passSeconds = outputSeconds;
  let entrySeconds = enteredSeconds;
  if (!authoredExcerpt) {
    passSeconds = (sourceOutFrame - sourceInFrame) / sampleRate;
    if (legacyLoop) {
      const offset = clip.getFileStartTime() % passSeconds;
      entrySeconds = (offset + enteredSeconds) % passSeconds;
    }
  } else if (synced && tempo) {
    passSeconds = ((interval.end - interval.start) * 60) / tempo;
    entrySeconds = ((interval.entry - interval.start) * 60) / tempo;
  }
  const note = Note.createNote(usesTableReader ? 14 : 12);
  note.setPField(String(instrumentId), 1);
  note.setStartTime(interval.entry - windowStart);
  note.setSubjectiveDuration(interval.exit - interval.entry);
  note.setPField('0', 4);
  note.setPField(String(sourceInFrame / sampleRate), 5);
  note.setPField(String(enteredSeconds), 6);
  note.setPField(String(outputSeconds), 7);
  note.setPField(String(fadeTypeToCsound(clip.getFadeInType())), 8);
  note.setPField(String(clip.getFadeIn()), 9);
  note.setPField(String(fadeTypeToCsound(clip.getFadeOutType())), 10);
  note.setPField(String(clip.getFadeOut()), 11);
  note.setPField(legacyLoop ? '1' : '0', 12);
  if (usesTableReader) {
    note.setPField(String(passSeconds), 13);
    note.setPField(String(entrySeconds), 14);
  }
  note.setTrackInstrumentTarget('preserve');
  return note;
}

function ensureProcessedLegacyAudioInstrument(
  trackId: string,
  _context: TimeContext,
  compileData: CompileData,
  processing: {
    readonly gainDb: number;
    readonly invertPolarity: boolean;
    readonly channelMode: ReturnType<AudioClip['getChannelMode']>;
  },
): number {
  const key = JSON.stringify([
    AUDIO_INSTRUMENT_PREFIX,
    trackId,
    processing.gainDb,
    processing.invertPolarity,
    processing.channelMode,
  ]);
  const existing = compileData.getCompilationVariable(key);
  if (typeof existing === 'number') return existing;

  const mixerEnabled = compileData.isMixerEnabled();
  const associatedChannel = mixerEnabled ? findAssociatedChannel(compileData, trackId) : undefined;
  const instrument = new GenericInstrument();
  const panningEnabled = compileData.isPanningEnabled();
  const nchnls = compileData.getNchnls();

  let body: string;
  if (!mixerEnabled) {
    body = directPlaybackInstrumentOrc(panningEnabled, nchnls);
  } else {
    const channelId =
      associatedChannel && compileData.getChannelIdAssignments().get(associatedChannel);
    if (associatedChannel && channelId == null) {
      throw new Error(`Missing mixer channel assignment for Track '${trackId}'`);
    }
    const output = (index: 0 | 1) =>
      channelId === undefined
        ? Mixer.getSubChannelVar(Mixer.MASTER_CHANNEL, index)
        : Mixer.getChannelVar(channelId, index);
    body = getPlaybackInstrumentOrc(panningEnabled, nchnls)
      .replaceAll('{0}', output(0))
      .replaceAll('{1}', output(1));
  }

  const gainScale =
    (processing.invertPolarity ? -1 : 1) *
    (processing.gainDb !== 0 ? dbToLinearGain(processing.gainDb) : 1);
  const channelCode = audioClipChannelModeToNumber(processing.channelMode);
  const monoPatch = `a0 *= ${gainScale}`;
  const stereoPatchLines: string[] = [];
  if (channelCode === 1) {
    stereoPatchLines.push('a_cm = (a0 + a1) * 0.5', 'a0 = a_cm', 'a1 = a_cm');
  } else if (channelCode === 2) {
    stereoPatchLines.push('a1 = a0');
  } else if (channelCode === 3) {
    stereoPatchLines.push('a0 = a1');
  } else if (channelCode === 4) {
    stereoPatchLines.push('a_sw = a0', 'a0 = a1', 'a1 = a_sw');
  }
  if (gainScale !== 1) {
    stereoPatchLines.push(`a0 *= ${gainScale}`, `a1 *= ${gainScale}`);
  }
  const stereoPatch = stereoPatchLines.join('\n    ');

  body = body
    .replace(
      'a0  diskin2 Saudio_file, 1, ifileStart, iwrap',
      `a0  diskin2 Saudio_file, 1, ifileStart, iwrap\n    ${monoPatch}`,
    )
    .replace(
      'a0, a1  diskin2 Saudio_file, 1, ifileStart, iwrap',
      stereoPatch
        ? `a0, a1  diskin2 Saudio_file, 1, ifileStart, iwrap\n    ${stereoPatch}`
        : 'a0, a1  diskin2 Saudio_file, 1, ifileStart, iwrap',
    );
  if (compileData.getAudioLayoutManifest()?.windowsPlaybackPathBytes?.size) {
    body = body.replace('Saudio_file = p4', LEGACY_WINDOWS_FILENAME_ORC);
  }
  instrument.setText(body);
  instrument.setName(`Track Audio Playback (${trackId})`);
  const instrId = compileData.addInstrument(instrument);
  compileData.addInstrSourceId(instrument, trackId);
  compileData.setCompilationVariable(key, instrId);
  return instrId;
}

/** Obtains or creates the render instrument used to play track audio clips. */
export function ensureTrackAudioPlaybackInstrument(
  trackId: string,
  _context: TimeContext,
  compileData: CompileData,
): number {
  const key = `${AUDIO_INSTRUMENT_PREFIX}${trackId}`;
  const existing = compileData.getCompilationVariable(key);
  if (typeof existing === 'number') return existing;

  const mixerEnabled = compileData.isMixerEnabled();
  const associatedChannel = mixerEnabled ? findAssociatedChannel(compileData, trackId) : undefined;
  const instrument = new GenericInstrument();
  const panningEnabled = compileData.isPanningEnabled();
  const nchnls = compileData.getNchnls();
  const launcher = clipPlaybackClocks.has(compileData);
  let body: string;

  if (!mixerEnabled) {
    body = directPlaybackInstrumentOrc(panningEnabled, nchnls);
  } else {
    const channelId =
      associatedChannel && compileData.getChannelIdAssignments().get(associatedChannel);
    if (associatedChannel && channelId == null) {
      throw new Error(`Missing mixer channel assignment for Track '${trackId}'`);
    }
    const output = (index: 0 | 1) =>
      channelId === undefined
        ? Mixer.getSubChannelVar(Mixer.MASTER_CHANNEL, index)
        : Mixer.getChannelVar(channelId, index);
    body = getPlaybackInstrumentOrc(panningEnabled, nchnls)
      .replaceAll('{0}', output(0))
      .replaceAll('{1}', output(1));
  }

  if (launcher) {
    ensureTrackFadeOpcode(compileData);
    const shared = sharedPlaybackCompilations.has(compileData);
    if (shared) {
      body = body
        .replace('Saudio_file = p4\n', '')
        .replace('ichannels filenchnls Saudio_file', SHARED_READER_SETUP_ORC);
    } else {
      // Legacy legato conveys the entry by shortening p3.
      body = body
        .replace('ioffset = p6', 'ioffset = max(p6, p7 - p3)')
        .replace('Saudio_file = p4', CLIP_PLAYBACK_FILENAME_ORC);
    }
    body = body.replace(
      /^    (a0(?:, a1)?  diskin2 Saudio_file, 1, ifileStart, iwrap)$/gm,
      (_, disk: string) => {
        const condition = disk.startsWith('a0,')
          ? 'a0, a1 BlueAudioClipCondition a0, a1, ichannels, iClipChannelMode, iClipGain, 0'
          : 'a0 *= iClipGain';
        const read = shared ? 'a0, a1 blueSharedReader ifileStart, iwrap' : disk;
        return `    ${read}\n    ${condition}`;
      },
    );
  }
  if (!launcher && compileData.getAudioLayoutManifest()?.windowsPlaybackPathBytes?.size) {
    body = body.replace('Saudio_file = p4', LEGACY_WINDOWS_FILENAME_ORC);
  }
  instrument.setText(body);
  instrument.setName(launcher ? 'Track Audio Playback' : `Track Audio Playback (${trackId})`);

  const instrId = compileData.addInstrument(instrument);
  compileData.addInstrSourceId(instrument, trackId);
  compileData.setCompilationVariable(key, instrId);
  return instrId;
}
