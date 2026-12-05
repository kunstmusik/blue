import { realpathSync } from 'node:fs';
import path from 'node:path';
import {
  AUDIO_CLIP_GAIN_MAX_DB,
  AUDIO_CLIP_GAIN_MIN_DB,
  AudioClip,
  type AudioClipChannelMode,
} from '@blue/data';
import {
  type AudioClipMediaEditResult,
  isAudioClipMediaEditRequest,
} from '../shared/audio-clip-media-edit';
import {
  resolveEditorTarget,
  type ProjectDocumentCommitReceipt,
  type ProjectDocumentPatch,
  type ScoreObjectEditorTargetSnapshot,
} from '../shared/project-editor';
import type { ProjectAudioOwner } from '../shared/audio-player-formats';
import { readAudioFileMetadataHeader } from './audio-file-metadata';
import { clipMediaBasePath, relocateClipMediaPath } from './clip-media-paths';
import { normalizeReplacementPath } from './missing-audio-assets';
import type { ProjectSessionSnapshot } from './project-session';
import {
  copySourceToProjectMediaFolder,
  discardUnadoptedMedia,
  withProjectMediaAdoption,
} from './score-object-file-operations';

interface MediaEditContext {
  owner: object;
  isOwnerCurrent(): boolean;
  pickFile(defaultPath?: string): Promise<string | null>;
}

interface MediaEditDependencies {
  readProject(): Readonly<ProjectSessionSnapshot>;
  measurePeak(
    file: string,
    owner: ProjectAudioOwner,
    start: number,
    end: number | undefined,
    channels: AudioClipChannelMode,
    isCurrent: () => boolean,
  ): Promise<number | null>;
  commit(
    patch: ProjectDocumentPatch,
    label: string,
    isCurrent: () => boolean,
  ): Promise<ProjectDocumentCommitReceipt | null>;
}

const cancelled = { status: 'cancelled' } as const;
const stale = {
  status: 'stale',
  message: 'The project or AudioClip changed. Start the audio edit again.',
} as const;

/** Owns editor requests from picker/measurement through guarded history publication. */
export class AudioClipMediaEdits {
  private readonly pending = new Map<string, { owner: object; requestId: string }>();

  constructor(private readonly deps: MediaEditDependencies) {}

  async edit(input: unknown, window: MediaEditContext): Promise<AudioClipMediaEditResult> {
    if (!isAudioClipMediaEditRequest(input)) {
      return { status: 'error', message: 'Choose a valid AudioClip.' };
    }
    if (input.kind === 'cancel') {
      for (const [key, request] of this.pending) {
        if (request.owner === window.owner && request.requestId === input.requestId) {
          this.pending.delete(key);
        }
      }
      return cancelled;
    }

    const baseline = this.deps.readProject();
    const { clips, selectionId } = input;
    const target: ScoreObjectEditorTargetSnapshot = {
      selectionId,
      ownerKind: clips ? 'clips' : 'timeline',
      displayContext: clips ? 'clips' : 'timeline',
      selectedObjectType: 'AudioClip',
      editorObjectType: 'AudioClip',
      clips,
      supportsTimeBehavior: false,
      supportsRepeatPoint: false,
      supportsNoteProcessorChain: false,
    };
    const key = JSON.stringify([
      input.documentId,
      input.sessionId,
      selectionId,
      clips?.sceneId,
      clips?.groupId,
      clips?.trackId,
    ]);
    const projectMatches = () => {
      const current = this.deps.readProject();
      return (
        window.isOwnerCurrent() &&
        current.documentId === input.documentId &&
        current.sessionId === input.sessionId &&
        current.revision === input.revision &&
        current.stateId === baseline.stateId &&
        current.filePath === baseline.filePath &&
        clipMediaBasePath(current) === clipMediaBasePath(baseline)
      );
    };
    if (!projectMatches() || !baseline.data) return stale;
    const clip = resolveEditorTarget(baseline.data, target)?.sObj;
    if (!(clip instanceof AudioClip)) return stale;

    const request = { owner: window.owner, requestId: input.requestId };
    this.pending.set(key, request);
    const isCurrent = () => this.pending.get(key) === request && projectMatches();
    const start = clip.getFileStartTime();
    const end = clip.getExcerpt()?.endSeconds;
    const commit = async (
      fields: Record<string, unknown>,
      label: string,
    ): Promise<AudioClipMediaEditResult> => {
      if (!isCurrent()) return stale;
      const receipt = await this.deps.commit(
        { score: { type: 'updateTypeSpecificEditor', target, patch: fields } },
        label,
        isCurrent,
      );
      return receipt ? { status: 'settled', receipt } : stale;
    };

    let cleanupError: string | undefined;
    try {
      if (input.kind === 'normalize') {
        const peak = await this.deps.measurePeak(
          clip.getAudioFile(),
          clips ? 'clip' : 'score',
          start,
          end,
          clip.getChannelMode(),
          isCurrent,
        );
        if (!isCurrent()) return stale;
        if (peak === null) {
          return {
            status: 'error',
            message: 'Could not verify the selected audio passage. Check the recording and bounds.',
          };
        }
        if (peak === 0) {
          return { status: 'error', message: 'The selected audio passage is silent.' };
        }
        const gainDb = Number(
          Math.max(
            AUDIO_CLIP_GAIN_MIN_DB,
            Math.min(AUDIO_CLIP_GAIN_MAX_DB, -20 * Math.log10(peak)),
          ).toFixed(2),
        );
        return await commit({ gainDb }, 'Normalize Audio Clip Gain');
      }

      const projectDirectory = baseline.filePath ? path.dirname(baseline.filePath) : null;
      const props = baseline.data.getProjectProperties();
      const picked = await window.pickFile(projectDirectory ?? undefined);
      if (!isCurrent()) return stale;
      if (!picked) return cancelled;

      const verify = async (file: string) => {
        const audio = await readAudioFileMetadataHeader(file, true);
        if (!audio || ![1, 2].includes(audio.channels)) {
          throw new Error(`Choose a readable mono or stereo WAV or AIFF recording: ${file}`);
        }
        if (start >= audio.durationSeconds || (end !== undefined && end > audio.durationSeconds)) {
          const range = end === undefined ? `starting at ${start} s` : `${start}–${end} s`;
          throw new Error(
            `“${file}” is ${audio.durationSeconds} s long and cannot supply the selected passage ${range}.`,
          );
        }
        return audio;
      };
      await verify(picked);
      if (!isCurrent()) return stale;

      const result = await withProjectMediaAdoption<AudioClipMediaEditResult>(async () => {
        if (!isCurrent()) return stale;
        let file = picked;
        let createdPath: string | null = null;
        let storedPath: string | undefined;
        let adopted = false;
        try {
          if (props.copyToMediaFileOnImport && projectDirectory) {
            const copy = copySourceToProjectMediaFolder({
              sourcePath: picked,
              projectDirectory,
              mediaFolder: props.mediaFolder,
            });
            if (copy.status === 'error') return { status: 'error', message: copy.message };
            createdPath = copy.createdMediaPath;
            file = realpathSync.native(copy.finalPath);
          }
          const audio = await verify(file);
          if (!isCurrent()) return stale;
          storedPath = normalizeReplacementPath(file, projectDirectory);
          if (clips) {
            storedPath = relocateClipMediaPath(
              storedPath,
              baseline.filePath,
              clipMediaBasePath(baseline),
            );
          }
          const result = await commit(
            {
              audioFile: storedPath,
              audioDuration: audio.durationSeconds,
              numChannels: audio.channels,
            },
            'Replace Audio Clip File',
          );
          adopted = result.status === 'settled';
          return result;
        } finally {
          const current = this.deps.readProject();
          const installed =
            storedPath !== undefined && current.documentId === input.documentId && current.data
              ? resolveEditorTarget(current.data, target)?.sObj
              : null;
          if (
            !adopted &&
            !(installed instanceof AudioClip && installed.getAudioFile() === storedPath)
          ) {
            cleanupError = discardUnadoptedMedia(createdPath);
          }
        }
      });
      return cleanupError ? { status: 'error', message: cleanupError } : result;
    } catch (error) {
      if (cleanupError) return { status: 'error', message: cleanupError };
      if (!isCurrent()) return stale;
      return { status: 'error', message: error instanceof Error ? error.message : String(error) };
    } finally {
      if (this.pending.get(key) === request) this.pending.delete(key);
    }
  }
}
