import { Channel } from '../../mixer/channel';
import { Mixer } from '../../mixer/mixer';
import { GenericInstrument } from '../../instruments/generic-instrument';
import { CompileData } from '../../compile-data';
import { Note } from '../../sound-objects/note';
import { NoteList } from '../../sound-objects/note-list';
import { TimeContext } from '../../time/time-context';
import { AudioClip } from '../audio/audio-clip';
import { BLUE_FADE_UDO } from '../audio/blue-fade-udo';
import {
  boundedPlaybackInstrumentOrc,
  getPlaybackInstrumentOrc,
  PLAYBACK_INSTRUMENT_ORC,
} from '../audio/playback-instrument-orc';
import { AudioLayoutCompileError } from '../audio/audio-layout';
import {
  namedClipCompileError,
  scoreAudioExcerptPlans,
} from '../../blue-data/csd-audio-clip-score';
import { AUDIO_CLIP_STRETCH_ORC, getAudioClipStretchBounds } from '../audio/audio-clip-stretch';
import {
  getAudioClipScoreInterval,
  getConstantTempo,
  validateAudioClipFades,
  type AudioClipScoreInterval,
} from '../audio/audio-clip-timing';
import type { TempoMap } from '../../time/tempo-map';
import { fadeTypeToCsound } from '../audio/fade-type';

const AUDIO_INSTRUMENT_PREFIX = 'track-audio-instrument:';
const clipPlaybackClocks = new WeakMap<CompileData, number>();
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

// Runtime voice dispatch accepts only numeric p-fields. p4 replaces the usual
// string with its byte count, and p13 onward carries the host-verified path.
// This runs at initialization and leaves the normal file reader and fades intact.
const CLIP_PLAYBACK_FILENAME_ORC = `iPathLength = p4
Saudio_file init ""
iField = 13
while iField < 13 + iPathLength do
    iByte pindex iField
    Sbyte sprintf "%c", iByte
    Saudio_file strcat Saudio_file, Sbyte
    iField += 1
od`;

export function prepareClipAudioReaders(
  compileData: CompileData,
  trackIds: Iterable<string>,
  context: TimeContext,
  secondsPerBeat: number,
): void {
  clipPlaybackClocks.set(compileData, secondsPerBeat);
  for (const id of trackIds) ensureTrackAudioPlaybackInstrument(id, context, compileData);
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
  const bytes = filenameEncoder.encode(path);
  if (
    bytes.length === 0 ||
    bytes.length > MAX_CLIP_PLAYBACK_PATH_BYTES ||
    path.includes('\0') ||
    filenameDecoder.decode(bytes) !== path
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
      if (clip.getExcerpt()) continue;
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
    if (clip.getExcerpt() && secondsPerBeat === undefined) {
      const event = plan?.events.get(clip);
      const interval = plan
        ? event?.interval
        : getAudioClipScoreInterval(clip, context, startTime, endTime, clock);
      if (interval) {
        const tempo = plan
          ? (event?.tempo ?? null)
          : getConstantTempo(clock, interval.entry, interval.exit);
        notes.add(
          makeBoundedScoreNote(trackId, clip, compileData, interval, clock, tempo, startTime),
        );
      }
      continue;
    }
    const clipStart = clip.getStartTime().toBeats(context);
    const prepared = preparedClips.get(compileData)?.has(clip) ?? false;
    const clipFileStart = prepared ? 0 : clip.getFileStartTime();
    const clipDur = clip.getTimelineDurationBeats(context);
    const clipEnd = clipStart + clipDur;
    if (clipEnd <= startTime || (usesEndTime && clipStart >= endTime)) continue;

    const startOffset = Math.max(startTime - clipStart, 0);
    const newStart = Math.max(clipStart - startTime, 0);
    const newEnd = clipEnd - startTime;
    const newDuration =
      usesEndTime && newEnd > adjustedEndTime ? adjustedEndTime - newStart : newEnd - newStart;

    const filename =
      secondsPerBeat === undefined ? undefined : readClipPlaybackFilename(clip, compileData);
    const note = Note.createNote(12 + (filename?.length ?? 0));
    legacyInstrumentId ??= ensureTrackAudioPlaybackInstrument(trackId, context, compileData);
    note.setPField(String(legacyInstrumentId), 1);
    note.setStartTime(newStart);
    note.setSubjectiveDuration(newDuration);
    const filePath = clip.getAudioFile();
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
    } else {
      const scoreFile = playbackPath
        .replaceAll('"', '\\"')
        .replaceAll('$', '\\$')
        .replaceAll('\r', '\\r')
        .replaceAll('\n', '\\n');
      note.setPField(`"${scoreFile}"`, 4);
    }
    note.setPField(String(clipFileStart), 5);
    note.setPField(String(startOffset * (secondsPerBeat ?? 1)), 6);
    note.setPField(String(clipDur * (secondsPerBeat ?? 1)), 7);
    note.setPField(fadeTypeToCsound(clip.getFadeInType()).toString(), 8);
    note.setPField(String(clip.getFadeIn()), 9);
    note.setPField(fadeTypeToCsound(clip.getFadeOutType()).toString(), 10);
    note.setPField(String(clip.getFadeOut()), 11);
    note.setPField(!clip.getExcerpt() && clip.isLooping() ? '1' : '0', 12);
    note.setTrackInstrumentTarget('preserve');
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
): Note {
  const file = clip.getAudioFile();
  const manifest = compileData.getAudioLayoutManifest();
  const media = manifest?.observations.get(file);
  const excerpt = clip.getExcerpt()!;
  const sync = excerpt.mode === 'sync';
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
  const sourceFrames = media.frameCount ?? Math.round(media.duration! * sampleRate);
  const enteredSeconds =
    clock.beatsToSeconds(interval.entry) - clock.beatsToSeconds(interval.start);
  const outputSeconds = clock.beatsToSeconds(interval.end) - clock.beatsToSeconds(interval.start);
  const sourceStart = clip.getFileStartTime();
  const sourceEnd = excerpt.endSeconds;
  const playbackPath = csoundAudioPath(manifest?.playbackPaths?.get(file) ?? file, clip);
  if (sync && !tempo)
    throw namedClipCompileError(
      clip,
      'use a constant tempo for the audible interval.',
      'UNSUPPORTED_AUDIO_CLIP_TEMPO',
    );
  let sourceInFrame: number;
  let sourceOutFrame: number;
  try {
    validateAudioClipFades(clip.getFadeIn(), clip.getFadeOut(), outputSeconds);
    if (sync) {
      ({ sourceInFrame, sourceOutFrame } = getAudioClipStretchBounds({
        sourceInSeconds: sourceStart,
        sourceOutSeconds: sourceEnd,
        sourceSampleRate: sampleRate,
        sourceFrames,
        channels,
      }));
    } else {
      sourceInFrame = Math.round(sourceStart * sampleRate);
      sourceOutFrame = Math.round(sourceEnd * sampleRate);
      if (sourceInFrame >= sourceOutFrame || sourceOutFrame > sourceFrames)
        throw new RangeError('Select at least one frame within the original recording.');
    }
  } catch (error) {
    throw namedClipCompileError(clip, (error as Error).message, 'INVALID_AUDIO_CLIP_EXCERPT');
  }

  const key = JSON.stringify([
    'bounded-track-audio',
    trackId,
    playbackPath,
    channels,
    sampleRate,
    sourceInFrame,
    sourceOutFrame,
    sync,
  ]);
  let instrumentId = compileData.getCompilationVariable(key);
  if (typeof instrumentId !== 'number') {
    let reader: string;
    if (sync) {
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
      reader = `iBluePassSeconds = round(p13 * sr) / sr
iBlueEntrySeconds = round(p14 * sr) / sr
aBlueClipLeft, aBlueClipRight BlueAudioClipRead ${table}, ${sourceInFrame}, ${sourceOutFrame}, ${sampleRate}, ${channels}, iBluePassSeconds, iBlueEntrySeconds, ksmps / sr`;
    } else {
      const operands = `${playbackPath}, 1, p5 + p6, 0, 0, 1`;
      reader =
        channels === 1
          ? `aBlueClipLeft diskin2 ${operands}`
          : `aBlueClipLeft, aBlueClipRight diskin2 ${operands}`;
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
      }),
    );
    instrument.setName(`Track Audio Excerpt (${trackId})`);
    instrumentId = compileData.addInstrument(instrument);
    compileData.addInstrSourceId(instrument, trackId);
    compileData.setCompilationVariable(key, instrumentId);
  }
  const note = Note.createNote(sync ? 14 : 12);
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
  note.setPField('0', 12);
  if (sync && tempo) {
    note.setPField(String(((interval.end - interval.start) * 60) / tempo), 13);
    note.setPField(String(((interval.entry - interval.start) * 60) / tempo), 14);
  }
  note.setTrackInstrumentTarget('preserve');
  return note;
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

  if (clipPlaybackClocks.has(compileData)) {
    ensureTrackFadeOpcode(compileData);
    const channelId =
      associatedChannel && compileData.getChannelIdAssignments().get(associatedChannel);
    // A legato entry dispatches this full-cycle reader with only the remaining seconds in p3.
    const template = getPlaybackInstrumentOrc(panningEnabled, nchnls)
      .replace('Saudio_file = p4', CLIP_PLAYBACK_FILENAME_ORC)
      .replace('ioffset = p6', 'ioffset = max(p6, p7 - p3)');
    const direct = !mixerEnabled;
    const output = (index: 0 | 1) =>
      direct
        ? index === 0
          ? 'aDirectL'
          : 'aDirectR'
        : channelId === undefined
          ? Mixer.getSubChannelVar(Mixer.MASTER_CHANNEL, index)
          : Mixer.getChannelVar(channelId, index);
    const body = template.replaceAll('{0}', output(0)).replaceAll('{1}', output(1));
    instrument.setText(
      direct ? `aDirectL init 0\naDirectR init 0\n${body}\noutc aDirectL, aDirectR\n` : body,
    );
  } else if (!panningEnabled) {
    if (!mixerEnabled) {
      // With the mixer disabled no BlueMixer instrument reads ga_bluemix_* or
      // ga_bluesub_* variables, so clips must output directly, matching how the
      // arrangement compiler rewrites blueMixerOut to outc for that case.
      instrument.setText(
        `${PLAYBACK_INSTRUMENT_ORC.replaceAll('{0}', 'a1').replaceAll('{1}', 'a2')}\noutc a1, a2\n`,
      );
    } else if (associatedChannel) {
      const channelId = compileData.getChannelIdAssignments().get(associatedChannel);
      if (channelId == null) {
        throw new Error(`Missing mixer channel assignment for Track '${trackId}'`);
      }
      instrument.setText(
        PLAYBACK_INSTRUMENT_ORC.replaceAll('{0}', Mixer.getChannelVar(channelId, 0)).replaceAll(
          '{1}',
          Mixer.getChannelVar(channelId, 1),
        ),
      );
    } else {
      // No channel is associated with this Track. Route into the Master
      // sub-channel so the clip stays audible under the BlueMixer, mirroring
      // the arrangement compiler's fallback for instruments without a channel.
      instrument.setText(
        PLAYBACK_INSTRUMENT_ORC.replaceAll(
          '{0}',
          Mixer.getSubChannelVar(Mixer.MASTER_CHANNEL, 0),
        ).replaceAll('{1}', Mixer.getSubChannelVar(Mixer.MASTER_CHANNEL, 1)),
      );
    }
  } else {
    const template = getPlaybackInstrumentOrc(true, nchnls);
    if (nchnls === 1) {
      if (!mixerEnabled) {
        instrument.setText(`${template.replaceAll('{0}', 'a1')}\noutc a1\n`);
      } else if (associatedChannel) {
        const channelId = compileData.getChannelIdAssignments().get(associatedChannel);
        if (channelId == null) {
          throw new Error(`Missing mixer channel assignment for Track '${trackId}'`);
        }
        instrument.setText(template.replaceAll('{0}', Mixer.getChannelVar(channelId, 0)));
      } else {
        instrument.setText(
          template.replaceAll('{0}', Mixer.getSubChannelVar(Mixer.MASTER_CHANNEL, 0)),
        );
      }
    } else {
      if (!mixerEnabled) {
        instrument.setText(
          `${template.replaceAll('{0}', 'a1').replaceAll('{1}', 'a2')}\noutc a1, a2\n`,
        );
      } else if (associatedChannel) {
        const channelId = compileData.getChannelIdAssignments().get(associatedChannel);
        if (channelId == null) {
          throw new Error(`Missing mixer channel assignment for Track '${trackId}'`);
        }
        instrument.setText(
          template
            .replaceAll('{0}', Mixer.getChannelVar(channelId, 0))
            .replaceAll('{1}', Mixer.getChannelVar(channelId, 1)),
        );
      } else {
        instrument.setText(
          template
            .replaceAll('{0}', Mixer.getSubChannelVar(Mixer.MASTER_CHANNEL, 0))
            .replaceAll('{1}', Mixer.getSubChannelVar(Mixer.MASTER_CHANNEL, 1)),
        );
      }
    }
  }

  instrument.setName(
    clipPlaybackClocks.has(compileData)
      ? 'Track Audio Playback'
      : `Track Audio Playback (${trackId})`,
  );

  const instrId = compileData.addInstrument(instrument);
  compileData.addInstrSourceId(instrument, trackId);
  compileData.setCompilationVariable(key, instrId);
  return instrId;
}
