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
  getPlaybackInstrumentOrc,
  PLAYBACK_INSTRUMENT_ORC,
} from '../audio/playback-instrument-orc';
import { AudioLayoutCompileError } from '../audio/audio-layout';
import { fadeTypeToCsound } from '../audio/fade-type';

const AUDIO_INSTRUMENT_PREFIX = 'track-audio-instrument:';
const clipPlaybackClocks = new WeakMap<CompileData, number>();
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
  const path = manifest?.playbackPaths?.get(authoredPath);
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

  const instrId = ensureTrackAudioPlaybackInstrument(trackId, context, compileData);
  const notes = new NoteList();
  const usesEndTime = endTime > startTime;
  const adjustedEndTime = endTime - startTime;

  for (const clip of clips) {
    const clipStart = clip.getStartTime().toBeats(context);
    const clipFileStart = clip.getFileStartTime();
    const clipDur = clip.getSubjectiveDuration().toBeats(context);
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
    note.setPField(String(instrId), 1);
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
    note.setPField(clip.isLooping() ? '1' : '0', 12);
    note.setTrackInstrumentTarget('preserve');
    notes.add(note);
  }

  return notes;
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
