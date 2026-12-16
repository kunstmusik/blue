import { createHash } from 'node:crypto';
import { existsSync, promises as fsPromises, realpathSync, statSync } from 'node:fs';
import * as path from 'node:path';
import {
  AudioClip,
  Instance,
  assessClipPlaybackEligibility,
  createAudioLayoutManifest,
  isSyncedAudioClipMode,
  needsPreparedClipAudio,
  prepareClipPlaybackAsync,
  getClipPlaybackProfile,
  type AudioFileLayoutObservation,
  type AudioFileMetadata,
  type JavaScriptSession,
  type JavaRuntimeClientContract,
  type BlueData,
  type ClipPlaybackPreparation,
  type ClipPlaybackSelection,
  type LiveMixerCompileOptions,
  type LiveOrchestraCompileOptions,
  type PreparedPlaybackClip,
} from '@blue/data';
import type { RuntimeScoreClip, RuntimeScoreClipsStatus } from '@blue/engine-client';
import type {
  ClipAudioSourceFeedback,
  ClipEligibilityRequest,
  ClipEligibilityResult,
  ClipInstanceFeedbackStatus,
  ClipPendingStopStatus,
  ClipPlaybackReaderMode,
  ClipPlaybackRequest,
  ClipPlaybackResult,
  ClipPlaybackStatus,
  ClipPlaybackTimingStatus,
  ClipSceneFeedbackStatus,
} from '../shared/clip-playback';
import type { ClipStretchPreparation } from './clip-stretch-preparation';
import { canonicalAudioFileIdentity } from './audio-file-identity';
import { readAudioFileMetadataHeader } from './audio-file-metadata';
import { resolveAudioPath } from './audio-path';
import { clipMediaBasePath } from './clip-media-paths';
import {
  defaultFileProbe,
  findClipAudioFile,
  type MissingAudioFileProbe,
} from './missing-audio-assets';
import { preflightBlueEngineScoreAudioLayout } from './audio-layout-preflight';
import { blueEngineReaderFilename } from './csound-windows-filename';
import type {
  RuntimeScoreClipObservationRow,
  RuntimeScoreClipsObservation,
  RuntimeScoreRevision,
} from './engine-bridge';
import type { ProjectSessionSnapshot } from './project-session';

export interface ClipEligibilityDeps {
  readonly inspectAudio?: (
    filePath: string,
    verifySamples: boolean,
  ) => Promise<AudioFileMetadata | null>;
  readonly probe?: MissingAudioFileProbe;
  readonly sfDir?: string | null;
  readonly platform?: string;
  readonly realpath?: (filePath: string) => string;
}

function resolveProjectMediaDirectory(
  data: BlueData,
  projectDirectory: string | null,
  nativePathApi: typeof path.posix = path,
): string | null {
  if (!projectDirectory) return null;
  const mediaFolder = data.getProjectProperties().mediaFolder?.trim() ?? '';
  return nativePathApi.isAbsolute(mediaFolder)
    ? mediaFolder
    : nativePathApi.resolve(projectDirectory, mediaFolder.length > 0 ? mediaFolder : 'media');
}

function computeMediaAnchor(
  project: Pick<ProjectSessionSnapshot, 'filePath' | 'clipMediaBasePath'>,
): string | null {
  const clipBase = clipMediaBasePath(project);
  if (clipBase === null && project.filePath === null) return null;
  return createHash('sha256')
    .update(JSON.stringify([clipBase ?? null, project.filePath ?? null]))
    .digest('hex');
}

function matchesEligibilitySnapshot(
  snapshot: Readonly<ProjectSessionSnapshot>,
  request: ClipEligibilityRequest,
): boolean {
  return (
    snapshot.data !== null &&
    snapshot.documentId !== null &&
    snapshot.documentId === request.documentId &&
    snapshot.sessionId === request.sessionId &&
    snapshot.revision === request.revision
  );
}

type Prepared = Extract<ClipPlaybackPreparation, { eligible: true }>;
type PreparedWithAudioSources = Prepared & {
  readonly audioSourcesByClipId?: ReadonlyMap<string, ClipAudioSourceFeedback>;
};
type EngineUpdate = Pick<
  RuntimeScoreClipsStatus,
  'activeInstanceIds' | 'queuedInstanceIds' | 'appliedRevision' | 'frame'
> &
  Partial<
    Pick<
      RuntimeScoreClipsObservation,
      'capability' | 'sampleRate' | 'observedAtMs' | 'rows' | 'stale' | 'unavailableReason'
    >
  >;
type PreparedAudioLease = Awaited<ReturnType<ClipStretchPreparation['prepare']>>;
interface PreparationScope {
  readonly signal: AbortSignal;
  retain(lease: PreparedAudioLease, clipId?: string): void;
}
type EngineObserver = (status: EngineUpdate | null, error?: string) => void;
type DiscardClipStartup = (error: unknown) => Promise<void>;

interface ClipPlaybackHost {
  playbackProject?(data: BlueData): BlueData;
  read(): Readonly<ProjectSessionSnapshot>;
  prepare(
    data: BlueData,
    selection: readonly ClipPlaybackSelection[],
    compiled?: Prepared,
    scope?: PreparationScope,
  ): Promise<ClipPlaybackPreparation>;
  /** The host owns failures until it returns cleanup for an opened session. */
  start(
    prepared: Prepared,
    revision: RuntimeScoreRevision,
    documentId: string,
    isCurrent: () => boolean,
    observe: EngineObserver,
    readersClosed: () => void,
  ): Promise<DiscardClipStartup | void>;
  publish(revision: RuntimeScoreRevision, isCurrent: () => boolean): Promise<void>;
  stop(): Promise<void>;
  notify(status: ClipPlaybackStatus): void;
}

interface Source {
  sceneId: string;
  clipId: string;
  groupId: string;
  trackId: string;
  contentRevision: bigint;
  clip: RuntimeScoreClip;
  audioSource?: ClipAudioSourceFeedback;
}

interface DisplayMappingEntry {
  sceneId: string;
  clipId: string;
  groupId: string;
  trackId: string;
  audioSource?: ClipAudioSourceFeedback;
}

interface Revision {
  id: bigint;
  sources: readonly Source[];
  onApplied?: (appliedSources: readonly Source[]) => void;
}

interface PendingStopEntry extends ClipPendingStopStatus {
  scope: 'track' | 'all';
}

interface Performance {
  id: string;
  documentId: string;
  sessionId: number;
  admitted: boolean;
  compiled: Prepared;
  documentRevision: number;
  base: Omit<RuntimeScoreRevision, 'clips' | 'revision'>;
  applied: Revision;
  queued: Set<bigint>;
  trackKeys: Map<string, number>;
  pendingStops: Map<bigint, PendingStopEntry>;
  displayMappings: Map<string, DisplayMappingEntry>;
  lastObservation?: EngineUpdate;
  lastStopAllInstances?: Set<bigint>;
  pending?: Revision;
  frame: bigint;
  nextRevision: bigint;
  editSequence: number;
  preparedAudio: Map<string, PreparedAudioLease>;
  editError?: string;
}

interface ProvisionalPerformance {
  id: string;
  documentId: string;
  sessionId: number;
  cancelled: boolean;
}

interface PendingCommand {
  id: number;
  kind: 'launch' | 'stop' | 'other';
  targets: 'all' | ReadonlySet<string>;
  clipTargets?: ReadonlySet<string>;
  cancelled: boolean;
  submitted: boolean;
  done: boolean;
  stopGrid?: { grid: RuntimeScoreRevision['clipLaunchGrid']; label: string };
  provisionalId?: string;
  observedProvisional?: ProvisionalPerformance;
  abortController?: AbortController;
}

function trackTargetKey(groupId: string, trackId: string): string {
  return `${groupId}\0${trackId}`;
}

function clipTargetKey(sceneId: string, clipId: string): string {
  return `${sceneId}\0${clipId}`;
}

function targetsIntersect(a: 'all' | ReadonlySet<string>, b: 'all' | ReadonlySet<string>): boolean {
  if (a === 'all') return b === 'all' || b.size > 0;
  if (b === 'all') return a.size > 0;
  for (const key of a) {
    if (b.has(key)) return true;
  }
  return false;
}

function displayMappingKey(instanceId: bigint, contentRevision: bigint): string {
  return `${instanceId}:${contentRevision}`;
}

function sameAudioSource(
  a: ClipAudioSourceFeedback | undefined,
  b: ClipAudioSourceFeedback | undefined,
): boolean {
  if (a === b) return true;
  if (!a || !b) return false;
  return (
    a.mediaIdentity === b.mediaIdentity &&
    a.sourceSampleRate === b.sourceSampleRate &&
    a.sourceFrames === b.sourceFrames &&
    a.readerMode === b.readerMode &&
    a.excerptStartSeconds === b.excerptStartSeconds &&
    a.excerptEndSeconds === b.excerptEndSeconds &&
    a.fileStartTime === b.fileStartTime &&
    a.looping === b.looping &&
    a.reverse === b.reverse &&
    a.preparedOutputFrames === b.preparedOutputFrames
  );
}

function sameTimingStatus(
  a: ClipPlaybackTimingStatus | undefined,
  b: ClipPlaybackTimingStatus | undefined,
): boolean {
  if (a === b) return true;
  if (!a || !b) return false;
  return (
    a.mode === b.mode &&
    a.sampleRate === b.sampleRate &&
    a.observationFrame === b.observationFrame &&
    a.observedAtMonotonicMs === b.observedAtMonotonicMs &&
    a.reason === b.reason
  );
}

function sameInstanceFeedback(
  a: readonly ClipInstanceFeedbackStatus[] | undefined,
  b: readonly ClipInstanceFeedbackStatus[] | undefined,
): boolean {
  if ((a?.length ?? 0) !== (b?.length ?? 0)) return false;
  if (!a && !b) return true;
  if (!a || !b) return (a?.length ?? b?.length ?? 0) === 0;
  return a.every((entry, i) => {
    const other = b[i]!;
    return (
      entry.instanceId === other.instanceId &&
      entry.sceneId === other.sceneId &&
      entry.groupId === other.groupId &&
      entry.trackId === other.trackId &&
      entry.clipId === other.clipId &&
      entry.state === other.state &&
      entry.audibleRevision === other.audibleRevision &&
      entry.phaseFrames === other.phaseFrames &&
      entry.cycleFrames === other.cycleFrames &&
      entry.stopRevision === other.stopRevision &&
      entry.stopFrame === other.stopFrame &&
      sameAudioSource(entry.audioSource, other.audioSource)
    );
  });
}

function sameSceneFeedback(
  a: ClipSceneFeedbackStatus | undefined,
  b: ClipSceneFeedbackStatus | undefined,
): boolean {
  if (a === b) return true;
  if (!a || !b) return false;
  return (
    a.mode === b.mode &&
    a.contributingSceneIds.length === b.contributingSceneIds.length &&
    a.contributingSceneIds.every((id, i) => id === b.contributingSceneIds[i])
  );
}

const MEDIA_WITNESS_BYTES = 4096;

/** Hash the verified native path identity, stat metadata, header, and witness bytes to match AudioFileAccess. */
async function observeClipMediaIdentity(sourcePath: string): Promise<string | null> {
  let canonical: string;
  try {
    canonical = realpathSync.native(sourcePath);
    if (!statSync(canonical).isFile()) return null;
  } catch {
    return null;
  }
  const details = await fsPromises.stat(canonical, { bigint: true }).catch(() => null);
  if (!details?.isFile()) return null;
  const metadata = await readAudioFileMetadataHeader(canonical).catch(() => null);
  if (!metadata || BigInt(metadata.byteLength) !== details.size) return null;
  try {
    const file = await fsPromises.open(canonical, 'r');
    try {
      const head = Math.min(metadata.byteLength, MEDIA_WITNESS_BYTES);
      const tail = Math.min(metadata.byteLength - head, MEDIA_WITNESS_BYTES);
      const ranges = tail
        ? [
            { offset: 0, length: head },
            { offset: metadata.byteLength - tail, length: tail },
          ]
        : [{ offset: 0, length: head }];
      const witness: Buffer[] = [];
      for (const { offset, length } of ranges) {
        const bytes = Buffer.alloc(length);
        const { bytesRead } = await file.read(bytes, 0, length, offset);
        if (bytesRead !== length) return null;
        witness.push(bytes);
      }
      return createHash('sha256')
        .update(
          [
            canonicalAudioFileIdentity(canonical),
            details.dev,
            details.ino,
            details.size,
            details.mtimeNs,
            details.ctimeNs,
            JSON.stringify(metadata),
          ].join('\0'),
        )
        .update(Buffer.concat(witness))
        .digest('hex');
    } finally {
      await file.close();
    }
  } catch {
    return null;
  }
}

function samePendingStops(
  a: readonly ClipPendingStopStatus[] | undefined,
  b: readonly ClipPendingStopStatus[],
): boolean {
  if ((a?.length ?? 0) !== b.length) return false;
  if (!a) return b.length === 0;
  return a.every((entry, i) => {
    const other = b[i]!;
    return (
      entry.groupId === other.groupId &&
      entry.trackId === other.trackId &&
      entry.clipId === other.clipId &&
      entry.instanceId === other.instanceId &&
      entry.stopRevision === other.stopRevision &&
      entry.stopFrame === other.stopFrame &&
      entry.quantizationLabel === other.quantizationLabel
    );
  });
}

function clipRequiresVerifiedAudioSamples(clip: AudioClip): boolean {
  return clip.getExcerpt() !== undefined || needsPreparedClipAudio(clip);
}

import { createExternalMachineExecutor } from './external-executor';
export async function prepareProjectClips(
  data: BlueData,
  selection: readonly ClipPlaybackSelection[],
  mediaDirectory: string | null,
  options: {
    sfDir?: string | null;
    session?: JavaScriptSession;
    runtimeClient?: JavaRuntimeClientContract | null;
    ensureJavaRuntime?: () => Promise<JavaRuntimeClientContract | undefined>;
    isCurrent?: () => boolean;
    emitMetering?: boolean;
    liveMixer?: LiveMixerCompileOptions;
    compiled?: Prepared;
    preparation?: Pick<ClipStretchPreparation, 'prepare'>;
    outputPrecision?: 'float32' | 'float64';
    sharedOrchestra?: boolean;
    liveOrchestra?: LiveOrchestraCompileOptions;
    startupTrackIds?: readonly string[];
    scope?: PreparationScope;
    privateMachines?: boolean;
    acceptedPrivateMachineInstruments?: ReadonlyMap<string, import('@blue/data').BlueSynthBuilder>;
    getSourceIdentity?: (node: object) => string;
  } = {},
): Promise<ClipPlaybackPreparation | PreparedWithAudioSources> {
  const files = new Set<string>();
  const selectedAudio = new Map<string, AudioClip>();
  for (const { sceneId, clipId } of selection) {
    const cell = data
      .getClips()
      .getScene(sceneId)
      ?.cells.find((c) => c.kind === 'clip' && c.id === clipId);
    if (cell?.kind === 'clip' && cell.item instanceof AudioClip) {
      files.add(cell.item.getAudioFile());
      selectedAudio.set(clipId, cell.item);
    }
  }
  const layout = preflightBlueEngineScoreAudioLayout(data, {
    projectDirectory: mediaDirectory,
    sfDir: options.sfDir,
    clipAudioFiles: files,
    windowsReaderFiles: new Set(
      [...selectedAudio.values()]
        .filter((clip) => !needsPreparedClipAudio(clip))
        .map((clip) => clip.getAudioFile()),
    ),
    boundedClipAudioFiles: new Set(
      [...selectedAudio.values()]
        .filter(clipRequiresVerifiedAudioSamples)
        .map((clip) => clip.getAudioFile()),
    ),
  });
  if (!layout.success)
    return {
      eligible: false,
      reason: layout.diagnostics[0]?.message ?? 'The clip audio layout is unavailable.',
    };
  const preparedAudioByClipId = new Map<string, string>();
  const audioSourcesByClipId = new Map<string, ClipAudioSourceFeedback>();
  try {
    const profile = getClipPlaybackProfile(data);
    for (const [clipId, clip] of selectedAudio) {
      const excerpt = clip.getExcerpt();
      const needsPreparation = needsPreparedClipAudio(clip);
      const file = clip.getAudioFile();
      const source = layout.manifest?.observations.get(file);
      const sourceInSeconds = excerpt ? clip.getFileStartTime() : 0;
      const sourceOutSeconds =
        excerpt?.endSeconds ?? (source?.frameCount ?? 0) / (source?.sampleRate ?? 0);
      if (excerpt || needsPreparation) {
        if (
          !source ||
          source.status !== 'verified' ||
          !source.sampleRate ||
          !source.frameCount ||
          source.channels === 'unsupported' ||
          !Number.isFinite(sourceOutSeconds) ||
          Math.round(sourceOutSeconds * source.sampleRate) > source.frameCount ||
          Math.round(sourceOutSeconds * source.sampleRate) <=
            Math.round(sourceInSeconds * source.sampleRate)
        )
          throw new Error(
            `AudioClip "${clip.getName() || file}": verify the source excerpt or relink the recording.`,
          );
      }
      const sourcePath = findClipAudioFile(file, {
        projectDirectory: mediaDirectory,
        sfDir: options.sfDir ?? null,
      });
      let preparedOutputFrames: number | undefined;
      if (needsPreparation) {
        if (
          !sourcePath ||
          !options.preparation ||
          !options.scope ||
          !source ||
          source.status !== 'verified' ||
          !source.sampleRate ||
          !source.frameCount ||
          source.channels === 'unsupported'
        )
          throw new Error(
            `AudioClip "${clip.getName() || file}": source preparation is unavailable.`,
          );
        const mode = excerpt?.mode ?? 'original';
        const lease = await options.preparation.prepare(
          {
            sourcePath,
            sourceInSeconds,
            sourceOutSeconds,
            sourceSampleRate: source.sampleRate,
            sourceFrames: source.frameCount,
            channels: source.channels,
            mode,
            ...(excerpt ? {} : { fullFile: true }),
            ...(isSyncedAudioClipMode(mode) && excerpt?.sourceBpm !== undefined
              ? { sourceBpm: excerpt.sourceBpm }
              : {}),
            targetBpm: profile.bpm,
            outputSampleRate: profile.sampleRate,
            outputKsmps: profile.ksmps,
            outputPrecision: options.outputPrecision,
            clipName: clip.getName() || file,
            gainDb: clip.getGainDb(),
            transposeSemitones: clip.getTransposeSemitones(),
            detuneCents: clip.getDetuneCents(),
            reverse: clip.isReverse(),
            invertPolarity: clip.isInvertPolarity(),
            channelMode: clip.getChannelMode(),
          },
          options.scope.signal,
        );
        options.scope.retain(lease, clipId);
        preparedOutputFrames = lease.frames > 0 ? lease.frames : undefined;
        preparedAudioByClipId.set(clipId, blueEngineReaderFilename(lease.path));
      }
      if (
        source?.status === 'verified' &&
        source.sampleRate &&
        source.sampleRate > 0 &&
        source.frameCount &&
        source.frameCount > 0 &&
        source.channels !== 'unsupported' &&
        sourcePath
      ) {
        const mediaIdentity = await observeClipMediaIdentity(sourcePath);
        const fileStartTime = clip.getFileStartTime();
        const validExcerpt =
          excerpt !== undefined &&
          Number.isFinite(fileStartTime) &&
          Number.isFinite(excerpt.endSeconds) &&
          fileStartTime >= 0 &&
          excerpt.endSeconds > fileStartTime;
        if (mediaIdentity && Number.isFinite(fileStartTime) && fileStartTime >= 0) {
          const readerMode: ClipPlaybackReaderMode = needsPreparation
            ? excerpt
              ? 'prepared-excerpt'
              : 'prepared-legacy'
            : excerpt
              ? 'direct-excerpt'
              : 'direct-legacy';
          audioSourcesByClipId.set(clipId, {
            mediaIdentity,
            sourceSampleRate: source.sampleRate,
            sourceFrames: source.frameCount,
            readerMode,
            ...(validExcerpt
              ? {
                  excerptStartSeconds: fileStartTime,
                  excerptEndSeconds: excerpt.endSeconds,
                }
              : {}),
            fileStartTime,
            looping: clip.isLooping(),
            reverse: clip.isReverse(),
            ...(preparedOutputFrames !== undefined ? { preparedOutputFrames } : {}),
          });
        }
      }
    }
  } catch (error) {
    return { eligible: false, reason: error instanceof Error ? error.message : String(error) };
  }
  const current = () => !options.scope?.signal.aborted && (options.isCurrent?.() ?? true);
  const prepared = await prepareClipPlaybackAsync(
    data,
    selection,
    {
      layoutManifest: layout.manifest,
      emitMetering: options.emitMetering,
      liveMixer: options.liveMixer,
      preparedAudioByClipId,
      executeExternalMachine: createExternalMachineExecutor(
        mediaDirectory,
        options.scope?.signal,
        current,
      ),
      ensureJavaRuntime: options.ensureJavaRuntime,
      isCurrent: current,
      privateMachines: options.privateMachines,
      acceptedPrivateMachineInstruments: options.acceptedPrivateMachineInstruments,
      getSourceIdentity: options.getSourceIdentity,
      sharedOrchestra: options.sharedOrchestra,
      liveOrchestra: options.liveOrchestra,
      startupTrackIds: options.startupTrackIds,
    },
    options.session,
    options.runtimeClient,
    options.compiled,
  );
  if (!prepared.eligible) return prepared;
  const result: PreparedWithAudioSources = { ...prepared, audioSourcesByClipId };
  return result;
}

function startupChannels(prepared: Prepared) {
  return (prepared.startup.parameters ?? []).flatMap((parameter) => {
    const name = parameter.getCompilationVarName();
    return name ? [{ name, value: parameter.getValue(0) }] : [];
  });
}

function sameCycle(current: RuntimeScoreClip, next: PreparedPlaybackClip): boolean {
  return (
    current.durationBeats === next.durationBeats &&
    current.events.length === next.events.length &&
    current.events.every((event, i) => {
      const other = next.events[i]!;
      return (
        event.startBeat === other.startBeat &&
        event.endBeat === other.endBeat &&
        event.pfields.length === other.pfields.length &&
        event.pfields.every((value, index) => value === other.pfields[index])
      );
    })
  );
}

function clipEvents(clip: PreparedPlaybackClip) {
  return clip.events.map(({ startBeat, endBeat, pfields }, i) => ({
    startBeat,
    endBeat,
    pfields,
    key: BigInt(i + 1),
  }));
}

export function launchGrid(data: BlueData): RuntimeScoreRevision['clipLaunchGrid'] {
  const grid = data.getClips().launchQuantization;
  if (grid === 'None') return undefined;
  if (grid !== '1 bar') return [{ startBeat: 0, intervalBeats: 4 / Number(grid.slice(2)) }];
  const meter = data.getScore().getTimeContext().getMeterMap();
  return meter.getEntries().map((entry) => ({
    startBeat: meter.barBeatToBeats(entry.measure, 1),
    intervalBeats: entry.meter.getBeatsPerMeasure(),
  }));
}

function cancelQueuedSources(
  session: Performance,
  removed: ReadonlySet<bigint>,
  keepUntilConfirmed = false,
): Source[] {
  const tracks = new Set(
    session.applied.sources
      .filter((s) => removed.has(s.clip.instanceId) && session.queued.has(s.clip.instanceId))
      .map((s) => trackTargetKey(s.groupId, s.trackId)),
  );
  return session.applied.sources
    .filter((s) => keepUntilConfirmed || !removed.has(s.clip.instanceId))
    .map((source) =>
      tracks.has(trackTargetKey(source.groupId, source.trackId)) &&
      source.clip.stopRevision !== undefined
        ? { ...source, clip: { ...source.clip, stopRevision: undefined } }
        : source,
    );
}

/** One launcher performance shares the realtime engine across every Track and workbench window. */
export class ClipPlaybackController {
  private performance: Performance | null = null;
  private provisional: ProvisionalPerformance | undefined;
  private nextPerformanceId = 0;
  private nextCommandId = 0;
  private readonly pendingCommands = new Map<number, PendingCommand>();
  private generation = 0;
  private nextInstance = 1n;
  private queue: Promise<unknown> = Promise.resolve();
  private preparation:
    | {
        controller: AbortController;
        purpose: 'launch' | 'edit';
      }
    | undefined;

  private async prepareSources(
    data: BlueData,
    selection: readonly ClipPlaybackSelection[],
    compiled: Prepared | undefined,
    purpose: 'launch' | 'edit' = 'launch',
    releaseEarlierPreparation?: () => void,
    pendingCommand?: PendingCommand,
  ) {
    const controller = new AbortController();
    if (pendingCommand) {
      pendingCommand.abortController = controller;
      if (pendingCommand.cancelled) controller.abort();
    }
    this.preparation = {
      controller,
      purpose,
    };
    const leases: PreparedAudioLease[] = [];
    const release = () => {
      for (const lease of leases.splice(0)) lease.release();
    };
    const abort = () => {
      release();
      releaseEarlierPreparation?.();
    };
    controller.signal.addEventListener('abort', abort, { once: true });
    try {
      const prepared = await this.host.prepare(data, selection, compiled, {
        signal: controller.signal,
        retain: (lease) => {
          if (controller.signal.aborted) lease.release();
          else leases.push(lease);
        },
      });
      if (controller.signal.aborted) throw new Error('Clips audio preparation was cancelled.');
      return {
        prepared,
        release,
        adopt(owner: Performance) {
          for (const lease of leases.splice(0)) {
            if (owner.preparedAudio.has(lease.path)) lease.release();
            else owner.preparedAudio.set(lease.path, lease);
          }
        },
      };
    } catch (error) {
      release();
      throw error;
    } finally {
      controller.signal.removeEventListener('abort', abort);
      if (this.preparation?.controller === controller) this.preparation = undefined;
      if (pendingCommand?.abortController === controller)
        pendingCommand.abortController = undefined;
    }
  }

  private releaseReaders(owner: Performance | null) {
    for (const lease of owner?.preparedAudio.values() ?? []) lease.release();
    owner?.preparedAudio.clear();
  }
  private status: ClipPlaybackStatus;

  constructor(
    private readonly host: ClipPlaybackHost,
    private readonly eligibilityDeps: ClipEligibilityDeps = {},
  ) {
    this.status = {
      documentId: null,
      sessionId: host.read().sessionId,
      performanceId: null,
      sequence: 0,
      playingClipIds: [],
    };
  }

  get ownsPerformance(): boolean {
    return this.performance !== null || this.provisional !== undefined;
  }

  readStatus(): ClipPlaybackStatus {
    const current = this.host.read();
    if (!this.performance && !this.provisional && this.status.sessionId !== current.sessionId) {
      return {
        documentId: null,
        sessionId: current.sessionId,
        performanceId: null,
        sequence: this.status.sequence,
        playingClipIds: [],
      };
    }
    return this.status;
  }

  private activePerformanceId(): string | null {
    return this.performance?.id ?? this.provisional?.id ?? null;
  }

  private retireProvisional(
    provisional: ProvisionalPerformance | undefined,
    sessionId = this.host.read().sessionId,
  ) {
    if (!provisional || this.provisional !== provisional) return;
    this.provisional = undefined;
    if (!this.performance) {
      this.show(null, [], undefined, [], { sessionId, performanceId: null });
    }
  }

  private show(
    documentId: string | null,
    playingClipIds: string[],
    error?: string,
    queued: string[] = [],
    options: {
      sessionId?: number;
      performanceId?: string | null;
      pendingStops?: ClipPendingStopStatus[];
      timing?: ClipPlaybackTimingStatus;
      instances?: ClipInstanceFeedbackStatus[];
      sceneFeedback?: ClipSceneFeedbackStatus;
      clockRunning?: boolean;
      preparing?: boolean;
    } = {},
  ) {
    const old = this.status;
    const sessionId = options.sessionId ?? this.host.read().sessionId;
    const performanceId = options.performanceId ?? null;
    const pendingStops = options.pendingStops ?? [];
    const timing = options.timing;
    const instances = options.instances ?? [];
    const sceneFeedback = options.sceneFeedback;
    const clockRunning = options.clockRunning;
    const preparing = options.preparing;
    const normalizedError = error?.trim() ? error : undefined;
    if (
      old.documentId === documentId &&
      old.sessionId === sessionId &&
      old.performanceId === performanceId &&
      old.clockRunning === clockRunning &&
      old.preparing === preparing &&
      old.error === normalizedError &&
      samePendingStops(old.pendingStops, pendingStops) &&
      sameTimingStatus(old.timing, timing) &&
      sameInstanceFeedback(old.instances, instances) &&
      sameSceneFeedback(old.sceneFeedback, sceneFeedback) &&
      (old.queuedClipIds?.length ?? 0) === queued.length &&
      queued.every((id, i) => old.queuedClipIds?.[i] === id) &&
      old.playingClipIds.length === playingClipIds.length &&
      old.playingClipIds.every((id, i) => id === playingClipIds[i])
    )
      return;
    this.status = {
      documentId,
      sessionId,
      performanceId,
      sequence: old.sequence + 1,
      playingClipIds,
      ...(queued.length ? { queuedClipIds: queued } : {}),
      ...(pendingStops.length ? { pendingStops } : {}),
      ...(timing ? { timing } : {}),
      ...(instances.length ? { instances } : {}),
      ...(sceneFeedback ? { sceneFeedback } : {}),
      ...(clockRunning !== undefined ? { clockRunning } : {}),
      ...(preparing !== undefined ? { preparing } : {}),
      ...(normalizedError ? { error: normalizedError } : {}),
    };
    this.host.notify(this.status);
  }

  private showPerformance(session: Performance, error = session.editError) {
    const playing: string[] = [],
      queued: string[] = [],
      pendingStops: ClipPendingStopStatus[] = [],
      instances: ClipInstanceFeedbackStatus[] = [],
      contributingSceneIds: string[] = [],
      seenScenes = new Set<string>();
    const obs = session.lastObservation;
    const rowByInstanceId = new Map<bigint, RuntimeScoreClipObservationRow>(
      obs?.rows?.map((row) => [row.instanceId, row]) ?? [],
    );

    for (const source of session.applied.sources) {
      const isQueued = session.queued.has(source.clip.instanceId);
      const row =
        obs?.capability === 'feedback-v1' ? rowByInstanceId.get(source.clip.instanceId) : undefined;
      const mapping =
        row && row.state === 'active' && row.audibleRevision > 0n
          ? session.displayMappings.get(displayMappingKey(row.instanceId, row.audibleRevision))
          : undefined;
      const sceneId = mapping?.sceneId ?? source.sceneId;
      const groupId = mapping?.groupId ?? source.groupId;
      const trackId = mapping?.trackId ?? source.trackId;
      const clipId = mapping?.clipId ?? source.clipId;
      (isQueued ? queued : playing).push(clipId);
      if (!isQueued && !seenScenes.has(sceneId)) {
        seenScenes.add(sceneId);
        contributingSceneIds.push(sceneId);
      }

      if (session.admitted) {
        if (obs?.capability === 'feedback-v1' && row) {
          if (row.state === 'queued') {
            instances.push({
              instanceId: row.instanceId.toString(),
              sceneId,
              groupId,
              trackId,
              clipId,
              state: 'queued',
            });
          } else {
            const audioSource =
              mapping?.audioSource ??
              (row.audibleRevision === source.contentRevision ? source.audioSource : undefined);
            const hasValidPhase =
              row.cycleFrames > 0n &&
              row.cycleFrames <= BigInt(Number.MAX_SAFE_INTEGER) &&
              row.phaseFrames <= BigInt(Number.MAX_SAFE_INTEGER) &&
              row.phaseFrames < row.cycleFrames;
            const hasStopFrame =
              row.stopRevision > 0n &&
              row.stopFrame > 0n &&
              row.stopFrame <= BigInt(Number.MAX_SAFE_INTEGER);
            instances.push({
              instanceId: row.instanceId.toString(),
              sceneId,
              groupId,
              trackId,
              clipId,
              state: 'active',
              ...(row.audibleRevision > 0n
                ? { audibleRevision: row.audibleRevision.toString() }
                : {}),
              ...(hasValidPhase
                ? { phaseFrames: Number(row.phaseFrames), cycleFrames: Number(row.cycleFrames) }
                : {}),
              ...(row.stopRevision > 0n ? { stopRevision: row.stopRevision.toString() } : {}),
              ...(hasStopFrame ? { stopFrame: Number(row.stopFrame) } : {}),
              ...(audioSource ? { audioSource } : {}),
            });
          }
        } else {
          instances.push({
            instanceId: source.clip.instanceId.toString(),
            sceneId,
            groupId,
            trackId,
            clipId,
            state: isQueued ? 'queued' : 'active',
          });
        }
      }

      const pending = session.pendingStops.get(source.clip.instanceId);
      if (pending && source.clip.stopRevision?.toString() === pending.stopRevision) {
        const { scope: _scope, ...publicStop } = pending;
        pendingStops.push(publicStop);
      }
    }

    let timing: ClipPlaybackTimingStatus | undefined;
    if (session.admitted && obs?.capability) {
      const safeFrame = obs.frame <= BigInt(Number.MAX_SAFE_INTEGER) ? Number(obs.frame) : 0;
      const safeMs =
        typeof obs.observedAtMs === 'number' &&
        Number.isFinite(obs.observedAtMs) &&
        obs.observedAtMs >= 0
          ? performance.timeOrigin + obs.observedAtMs
          : 0;
      const safeSampleRate =
        typeof obs.sampleRate === 'number' && Number.isFinite(obs.sampleRate) && obs.sampleRate >= 0
          ? obs.sampleRate
          : 0;
      if (obs.stale) {
        timing = {
          mode: 'stale',
          sampleRate: safeSampleRate,
          observationFrame: safeFrame,
          observedAtMonotonicMs: safeMs,
          reason: obs.unavailableReason ?? 'Clips timing feedback is temporarily stale.',
        };
      } else if (obs.capability === 'v5-fallback') {
        timing = {
          mode: 'v5-fallback',
          sampleRate: safeSampleRate,
          observationFrame: safeFrame,
          observedAtMonotonicMs: safeMs,
          reason:
            obs.unavailableReason ??
            'The active Blue Engine uses legacy v5 status without per-clip timing feedback.',
        };
      } else if (
        obs.capability === 'feedback-v1' &&
        safeSampleRate > 0 &&
        obs.frame <= BigInt(Number.MAX_SAFE_INTEGER)
      ) {
        timing = {
          mode: 'precise',
          sampleRate: safeSampleRate,
          observationFrame: safeFrame,
          observedAtMonotonicMs: safeMs,
        };
      } else {
        timing = {
          mode: 'unavailable',
          sampleRate: safeSampleRate,
          observationFrame: safeFrame,
          observedAtMonotonicMs: safeMs,
          reason: obs.unavailableReason ?? 'Clips timing feedback is temporarily unavailable.',
        };
      }
    }

    const sceneFeedback: ClipSceneFeedbackStatus | undefined = session.admitted
      ? {
          mode:
            contributingSceneIds.length === 0
              ? 'silent'
              : contributingSceneIds.length === 1
                ? 'single'
                : 'mixed',
          contributingSceneIds,
        }
      : undefined;

    this.show(session.documentId, playing, error, queued, {
      sessionId: session.sessionId,
      performanceId: session.id,
      pendingStops,
      timing,
      instances,
      sceneFeedback,
      clockRunning: session.admitted,
      preparing: !session.admitted,
    });
  }

  /** Invalidate queued work synchronously, before the transport or project is replaced. */
  reset(sessionId = this.host.read().sessionId) {
    this.generation++;
    for (const entry of this.pendingCommands.values()) {
      if (!entry.done && !entry.submitted) {
        entry.cancelled = true;
        entry.abortController?.abort();
      }
    }
    this.preparation?.controller.abort();
    this.provisional = undefined;
    this.performance = null;
    this.show(null, [], undefined, [], { sessionId, performanceId: null });
  }

  private observe(session: Performance, status: EngineUpdate | null, error?: string) {
    if (this.performance !== session) return;
    if (!status) {
      this.reset(session.sessionId);
      if (error?.trim()) {
        this.show(session.documentId, [], error, [], {
          sessionId: session.sessionId,
          performanceId: null,
        });
      }
      return;
    }
    const revision =
      status.appliedRevision === session.applied.id
        ? session.applied
        : status.appliedRevision === session.pending?.id
          ? session.pending
          : undefined;
    if (!revision || status.frame < session.frame) return;
    session.admitted = true;
    session.frame = status.frame;
    session.lastObservation = status;
    const rowByInstanceId = new Map<bigint, RuntimeScoreClipObservationRow>(
      status.rows?.map((row) => [row.instanceId, row]) ?? [],
    );
    const ids = new Set(status.activeInstanceIds);
    session.queued = new Set(status.queuedInstanceIds);
    const nextAppliedSources = revision.sources.filter(
      (s) => ids.has(s.clip.instanceId) || session.queued.has(s.clip.instanceId),
    );
    session.applied = {
      id: revision.id,
      sources: nextAppliedSources,
    };
    if (revision === session.pending) {
      revision.onApplied?.(nextAppliedSources);
    }
    for (const [instanceId, pending] of session.pendingStops) {
      const matching = nextAppliedSources.find((s) => s.clip.instanceId === instanceId);
      if (!matching || matching.clip.stopRevision?.toString() !== pending.stopRevision) {
        session.pendingStops.delete(instanceId);
        if (!matching) session.lastStopAllInstances?.delete(instanceId);
      } else if (status.capability === 'feedback-v1') {
        const row = rowByInstanceId.get(instanceId);
        if (
          row &&
          row.state === 'active' &&
          row.stopRevision === matching.clip.stopRevision &&
          row.stopFrame > 0n &&
          row.stopFrame <= BigInt(Number.MAX_SAFE_INTEGER)
        ) {
          pending.stopFrame = Number(row.stopFrame);
        } else {
          pending.stopFrame = undefined;
        }
      }
    }
    const referencedMappings = new Set<string>();
    for (const source of nextAppliedSources) {
      referencedMappings.add(displayMappingKey(source.clip.instanceId, source.contentRevision));
    }
    for (const source of session.pending?.sources ?? []) {
      referencedMappings.add(displayMappingKey(source.clip.instanceId, source.contentRevision));
    }
    for (const row of status.rows ?? []) {
      if (row.state === 'active' && row.audibleRevision > 0n) {
        referencedMappings.add(displayMappingKey(row.instanceId, row.audibleRevision));
      }
    }
    for (const key of session.displayMappings.keys()) {
      if (!referencedMappings.has(key)) session.displayMappings.delete(key);
    }
    this.showPerformance(session, error);
  }

  private resolveCommandEntry(request: ClipPlaybackRequest, data: BlueData | null): PendingCommand {
    const id = ++this.nextCommandId;
    if (request.type === 'stop-all') {
      return {
        id,
        kind: 'stop',
        targets: 'all',
        cancelled: false,
        submitted: false,
        done: false,
      };
    }
    if (request.type === 'stop-track') {
      return {
        id,
        kind: 'stop',
        targets: new Set([trackTargetKey(request.groupId, request.trackId)]),
        cancelled: false,
        submitted: false,
        done: false,
      };
    }
    if (request.type === 'cancel-track-stop') {
      return {
        id,
        kind: 'other',
        targets: new Set([trackTargetKey(request.groupId, request.trackId)]),
        cancelled: false,
        submitted: false,
        done: false,
      };
    }
    const scene = data?.getClips().getScene(request.sceneId);
    if (request.type === 'launch-scene') {
      return {
        id,
        kind: 'launch',
        targets: new Set(
          scene?.cells.map((cell) => trackTargetKey(cell.groupId, cell.trackId)) ?? [],
        ),
        clipTargets: new Set(
          scene?.cells.flatMap((cell) =>
            cell.kind === 'clip' ? [clipTargetKey(scene.id, cell.id)] : [],
          ),
        ),
        cancelled: false,
        submitted: false,
        done: false,
      };
    }
    const cell = scene?.cells.find((entry) => entry.kind === 'clip' && entry.id === request.clipId);
    return {
      id,
      kind: request.type === 'launch-clip' ? 'launch' : 'stop',
      targets: cell ? new Set([trackTargetKey(cell.groupId, cell.trackId)]) : new Set(),
      clipTargets: new Set(cell ? [clipTargetKey(request.sceneId, request.clipId)] : []),
      cancelled: false,
      submitted: false,
      done: false,
    };
  }

  command(request: ClipPlaybackRequest): Promise<ClipPlaybackResult> {
    const current = this.host.read();
    const scopedStop = request.type === 'stop-track' || request.type === 'stop-all';
    const matchesProject =
      current.documentId === request.documentId &&
      current.sessionId === request.sessionId &&
      current.revision === request.revision;
    const owner = this.performance ?? this.provisional;
    const matchesOwnerProject =
      owner?.documentId === request.documentId && owner.sessionId === request.sessionId;
    if (
      (request.type === 'launch-scene' || request.type === 'launch-clip') &&
      request.performanceId === null &&
      matchesOwnerProject
    ) {
      return Promise.resolve({ ok: true });
    }
    if (scopedStop || request.type === 'cancel-track-stop') {
      if (
        !current.data ||
        !matchesProject ||
        !matchesOwnerProject ||
        owner.id !== request.performanceId
      ) {
        return Promise.resolve({ ok: true });
      }
    }
    const entry = this.resolveCommandEntry(request, current.data);
    if (scopedStop && current.data) {
      entry.stopGrid = {
        grid: launchGrid(current.data),
        label: current.data.getClips().launchQuantization,
      };
    }
    const observedProvisional = this.provisional;
    if (
      matchesProject &&
      entry.kind === 'launch' &&
      observedProvisional &&
      observedProvisional.id === request.performanceId &&
      observedProvisional.documentId === request.documentId &&
      observedProvisional.sessionId === request.sessionId
    ) {
      entry.observedProvisional = observedProvisional;
    }
    this.pendingCommands.set(entry.id, entry);

    let cancelledProvisionalId: string | undefined;
    if (entry.kind === 'stop') {
      const activeId = this.activePerformanceId();
      const handleMatches = scopedStop
        ? request.performanceId !== null && request.performanceId === activeId
        : request.performanceId === undefined ||
          (request.performanceId !== null && request.performanceId === activeId);
      if (matchesProject && handleMatches) {
        for (const older of this.pendingCommands.values()) {
          if (
            older.id === entry.id ||
            older.done ||
            older.submitted ||
            older.kind !== 'launch' ||
            !(entry.clipTargets
              ? older.clipTargets && targetsIntersect(older.clipTargets, entry.clipTargets)
              : targetsIntersect(older.targets, entry.targets))
          )
            continue;
          older.cancelled = true;
          older.abortController?.abort();
          if (this.provisional && older.provisionalId === this.provisional.id) {
            this.provisional.cancelled = true;
            cancelledProvisionalId = this.provisional.id;
            this.retireProvisional(this.provisional, current.sessionId);
          }
        }
      }
    }

    const generation = this.generation;
    const job = this.queue.then(() => this.run(request, generation, entry, cancelledProvisionalId));
    this.queue = job.catch(() => {});
    return job
      .finally(() => {
        entry.done = true;
        this.pendingCommands.delete(entry.id);
      })
      .then(
        () => ({ ok: true }),
        (error: unknown) => ({
          ok: false,
          reason: error instanceof Error ? error.message : String(error),
        }),
      );
  }

  private async runScopedControl(
    request: Extract<
      ClipPlaybackRequest,
      { type: 'stop-track' | 'stop-all' | 'cancel-track-stop' }
    >,
    generation: number,
    entry: PendingCommand,
  ) {
    const current = this.host.read();
    const { data, documentId } = current;
    if (
      generation !== this.generation ||
      !data ||
      !documentId ||
      documentId !== request.documentId ||
      current.sessionId !== request.sessionId
    )
      return;

    if (
      this.performance &&
      (this.performance.documentId !== documentId ||
        this.performance.sessionId !== current.sessionId)
    ) {
      this.provisional = undefined;
      this.performance = null;
      this.show(null, [], undefined, [], { sessionId: current.sessionId, performanceId: null });
    }

    const session = this.performance;
    const activeId = this.activePerformanceId();
    if (!session || request.performanceId === null || request.performanceId !== activeId) return;

    const isCurrent = () => {
      const latest = this.host.read();
      return (
        this.performance === session &&
        generation === this.generation &&
        latest.documentId === request.documentId &&
        latest.sessionId === request.sessionId
      );
    };

    const publishScopedRevision = async (
      sources: readonly Source[],
      grid: RuntimeScoreRevision['clipLaunchGrid'],
      onApplied: (appliedSources: readonly Source[]) => void,
    ) => {
      const revision: Revision = { id: session.nextRevision++, sources, onApplied };
      const candidate: RuntimeScoreRevision = {
        ...session.base,
        revision: revision.id,
        clipLaunchGrid: grid,
        clips: sources.map((source) => source.clip),
      };
      entry.submitted = true;
      session.pending = revision;
      try {
        await this.host.publish(candidate, isCurrent);
        if (this.performance !== session) throw new Error('The Clips performance stopped.');
        if (session.applied.id !== revision.id)
          throw new Error('Blue Engine could not confirm the clip change.');
      } finally {
        if (session.pending === revision) session.pending = undefined;
      }
    };

    if (request.type === 'cancel-track-stop') {
      const target = session.applied.sources.find(
        (source) =>
          source.groupId === request.groupId &&
          source.trackId === request.trackId &&
          source.clip.instanceId.toString() === request.instanceId &&
          source.clip.stopRevision?.toString() === request.stopRevision,
      );
      if (!target) return;
      const nextSources = session.applied.sources.map((source) =>
        source === target
          ? { ...source, clip: { ...source.clip, stopRevision: undefined } }
          : source,
      );
      await publishScopedRevision(nextSources, undefined, () => {
        session.pendingStops.delete(target.clip.instanceId);
        session.lastStopAllInstances = undefined;
      });
      return;
    }

    if (!entry.stopGrid) return;
    const { grid, label: gridLabel } = entry.stopGrid;

    if (request.type === 'stop-track') {
      const targetSources = session.applied.sources.filter(
        (source) => source.groupId === request.groupId && source.trackId === request.trackId,
      );
      if (!targetSources.length) return;
      const alreadyPending = targetSources.every((source) => {
        const pending = session.pendingStops.get(source.clip.instanceId);
        return (
          source.clip.stopRevision !== undefined &&
          pending !== undefined &&
          pending.stopRevision === source.clip.stopRevision.toString()
        );
      });
      if (alreadyPending) return;
      if (!grid?.length) {
        const nextSources = session.applied.sources.filter(
          (source) => !(source.groupId === request.groupId && source.trackId === request.trackId),
        );
        await publishScopedRevision(nextSources, undefined, () => {
          for (const source of targetSources) session.pendingStops.delete(source.clip.instanceId);
          session.lastStopAllInstances = undefined;
        });
        return;
      }
      const revisionId = session.nextRevision;
      const nextSources = session.applied.sources.map((source) =>
        source.groupId === request.groupId && source.trackId === request.trackId
          ? { ...source, clip: { ...source.clip, stopRevision: revisionId } }
          : source,
      );
      await publishScopedRevision(nextSources, grid, (appliedSources) => {
        session.lastStopAllInstances = undefined;
        for (const source of appliedSources) {
          if (
            source.groupId === request.groupId &&
            source.trackId === request.trackId &&
            source.clip.stopRevision === revisionId
          ) {
            session.pendingStops.set(source.clip.instanceId, {
              scope: 'track',
              groupId: source.groupId,
              trackId: source.trackId,
              clipId: source.clipId,
              instanceId: source.clip.instanceId.toString(),
              stopRevision: revisionId.toString(),
              quantizationLabel: gridLabel,
            });
          }
        }
      });
      return;
    }

    // stop-all
    if (!session.applied.sources.length) return;
    const alreadyStoppedAll =
      session.lastStopAllInstances !== undefined &&
      session.lastStopAllInstances.size === session.applied.sources.length &&
      session.applied.sources.every((source) => {
        const pending = session.pendingStops.get(source.clip.instanceId);
        return (
          session.lastStopAllInstances?.has(source.clip.instanceId) &&
          source.clip.stopRevision !== undefined &&
          pending?.scope === 'all' &&
          pending.stopRevision === source.clip.stopRevision.toString()
        );
      });
    if (alreadyStoppedAll) return;
    if (!grid?.length) {
      await publishScopedRevision([], undefined, () => {
        session.pendingStops.clear();
        session.lastStopAllInstances = undefined;
      });
      return;
    }

    const revisionId = session.nextRevision;
    const nextSources = session.applied.sources.map((source) => ({
      ...source,
      clip: { ...source.clip, stopRevision: revisionId },
    }));
    await publishScopedRevision(nextSources, grid, (appliedSources) => {
      session.pendingStops.clear();
      const covered = new Set<bigint>();
      for (const source of appliedSources) {
        if (source.clip.stopRevision === revisionId) {
          covered.add(source.clip.instanceId);
          session.pendingStops.set(source.clip.instanceId, {
            scope: 'all',
            groupId: source.groupId,
            trackId: source.trackId,
            clipId: source.clipId,
            instanceId: source.clip.instanceId.toString(),
            stopRevision: revisionId.toString(),
            quantizationLabel: gridLabel,
          });
        }
      }
      session.lastStopAllInstances = covered;
    });
  }

  private async run(
    request: ClipPlaybackRequest,
    generation: number,
    entry: PendingCommand,
    cancelledProvisionalId?: string,
  ) {
    if (entry.cancelled) {
      throw new Error('Clips audio preparation was cancelled.');
    }
    if (
      request.type === 'stop-track' ||
      request.type === 'stop-all' ||
      request.type === 'cancel-track-stop'
    ) {
      await this.runScopedControl(request, generation, entry);
      return;
    }
    const current = this.host.read();
    const { data, documentId } = current;
    const isCurrentRequest = () => {
      const latest = this.host.read();
      return (
        generation === this.generation &&
        latest.documentId === request.documentId &&
        latest.sessionId === request.sessionId &&
        latest.revision === request.revision
      );
    };
    if (!data || !documentId || !isCurrentRequest()) {
      throw new Error('The project changed. Launch from the current Clips grid.');
    }
    if (
      this.performance &&
      (this.performance.documentId !== documentId ||
        this.performance.sessionId !== current.sessionId)
    ) {
      this.provisional = undefined;
      this.performance = null;
      this.show(null, [], undefined, [], { sessionId: current.sessionId, performanceId: null });
    }
    const scene = data.getClips().getScene(request.sceneId);
    if (!scene) throw new Error('The selected scene is no longer available.');
    const cells =
      request.type === 'launch-scene'
        ? scene.cells
        : scene.cells.filter((cell) => cell.kind === 'clip' && cell.id === request.clipId);
    if (request.type !== 'launch-scene' && !cells.length)
      throw new Error('The selected clip is no longer in this bin.');
    const stopping = request.type === 'stop-clip' || request.type === 'cancel-launch';
    const activeId = this.activePerformanceId();
    if (request.performanceId !== undefined) {
      if (request.performanceId === null) {
        if (stopping) {
          if (activeId === null) return;
          throw new Error('The Clips performance changed. Refresh controls and try again.');
        }
      } else if (request.performanceId !== activeId) {
        if (stopping && cancelledProvisionalId === request.performanceId) {
          return;
        }
        // A queued launch admitted under a provisional owner survives cancellation of
        // that owner's first preparation if the stop did not target the queued launch.
        if (!entry.observedProvisional?.cancelled) {
          throw new Error('The Clips performance has ended or changed.');
        }
      }
    }
    const selection = stopping
      ? []
      : cells.flatMap((cell) =>
          cell.kind === 'clip' ? [{ sceneId: scene.id, clipId: cell.id }] : [],
        );
    let session = this.performance;
    if (!session && !selection.length) return;
    let provisional: ProvisionalPerformance | undefined;
    if (!session) {
      const performanceId = `perf-${++this.nextPerformanceId}`;
      provisional = {
        id: performanceId,
        documentId,
        sessionId: current.sessionId,
        cancelled: false,
      };
      entry.provisionalId = performanceId;
      this.provisional = provisional;
      this.show(documentId, [], undefined, [], {
        sessionId: current.sessionId,
        performanceId,
        preparing: true,
        clockRunning: false,
      });
    }
    const compiled = session?.documentRevision === current.revision ? session.compiled : undefined;
    let result: Awaited<ReturnType<ClipPlaybackController['prepareSources']>> | null = null;
    try {
      result = selection.length
        ? await this.prepareSources(data, selection, compiled, 'launch', undefined, entry)
        : null;
    } catch (error) {
      this.retireProvisional(provisional);
      throw error;
    }
    const prepared = result?.prepared ?? null;
    if (!isCurrentRequest() || provisional?.cancelled || entry.cancelled) {
      result?.release();
      this.retireProvisional(provisional);
      throw new Error(
        provisional?.cancelled || entry.cancelled
          ? 'Clips audio preparation was cancelled.'
          : 'The project changed. Launch from the current Clips grid.',
      );
    }
    if (prepared && !prepared.eligible) {
      result?.release();
      this.retireProvisional(provisional);
      throw new Error(prepared.reason);
    }
    if (
      session &&
      prepared &&
      session.compiled.startupDependencySignature !== prepared.startupDependencySignature
    ) {
      result?.release();
      throw new Error(
        'The project instruments, mixer or timing changed. Stop playback and launch again.',
      );
    }
    const starting = !session;
    if (!session) {
      if (!prepared || !provisional) {
        this.retireProvisional(provisional);
        return;
      }
      session = {
        id: provisional.id,
        documentId,
        sessionId: provisional.sessionId,
        admitted: false,
        compiled: prepared,
        documentRevision: current.revision,
        base: { events: [], automations: [], tempo: prepared.tempo, endBeat: 0, tailSeconds: 0 },
        applied: { id: 0n, sources: [] },
        queued: new Set(),
        trackKeys: new Map(),
        pendingStops: new Map(),
        displayMappings: new Map(),
        frame: 0n,
        nextRevision: 1n,
        editSequence: 0,
        preparedAudio: new Map(),
      };
      this.provisional = undefined;
      this.performance = session;
    } else if (prepared) {
      session.documentRevision = current.revision;
      session.compiled = prepared;
    }
    const grid = starting || stopping ? undefined : launchGrid(data);
    const revisionId = session.nextRevision++;
    const affectedTracks = new Set(cells.map((cell) => trackTargetKey(cell.groupId, cell.trackId)));
    let retained: Source[];
    let cancelAtBoundary: Set<bigint> | undefined;
    if (request.type === 'stop-clip' || request.type === 'cancel-launch') {
      const { sources } = session.applied;
      const { queued } = session;
      const removed = sources.filter(
        (source) =>
          source.sceneId === request.sceneId &&
          source.clipId === request.clipId &&
          (request.type === 'stop-clip' || queued.has(source.clip.instanceId)),
      );
      const ids = new Set(removed.map((source) => source.clip.instanceId));
      // A status poll may still show a clock after the first audible block.
      // Let the engine cancel only those instances that are still pending.
      if (request.type === 'cancel-launch') cancelAtBoundary = ids;
      retained = cancelQueuedSources(session, ids, request.type === 'cancel-launch');
    } else {
      retained = session.applied.sources.flatMap((source) => {
        if (!affectedTracks.has(trackTargetKey(source.groupId, source.trackId))) return [source];
        return grid?.length
          ? [{ ...source, clip: { ...source.clip, stopRevision: revisionId } }]
          : [];
      });
    }
    const trackKeys = session.trackKeys;
    const audioSourcesByClipId = (prepared as PreparedWithAudioSources | null)
      ?.audioSourcesByClipId;
    const incoming: Source[] = (prepared?.clips ?? []).map((entry) => {
      const address = trackTargetKey(entry.groupId, entry.trackId);
      const trackKey = trackKeys.get(address) ?? trackKeys.size + 1;
      trackKeys.set(address, trackKey);
      const instanceId = this.nextInstance++;
      const audioSource = audioSourcesByClipId?.get(entry.clipId);
      session.displayMappings.set(displayMappingKey(instanceId, revisionId), {
        sceneId: scene.id,
        clipId: entry.clipId,
        groupId: entry.groupId,
        trackId: entry.trackId,
        ...(audioSource ? { audioSource } : {}),
      });
      return {
        sceneId: scene.id,
        clipId: entry.clipId,
        groupId: entry.groupId,
        trackId: entry.trackId,
        contentRevision: revisionId,
        ...(audioSource ? { audioSource } : {}),
        clip: {
          instanceId,
          trackKey,
          audioReader: entry.audioReader,
          durationBeats: entry.durationBeats,
          loop: entry.loop,
          events: clipEvents(entry),
        },
      };
    });
    if (
      !incoming.length &&
      !cancelAtBoundary?.size &&
      retained.length === session.applied.sources.length &&
      retained.every((source, i) => source === session.applied.sources[i])
    ) {
      result?.release();
      return;
    }
    const revision: Revision = {
      id: revisionId,
      sources: [...retained, ...incoming],
      onApplied: () => {
        if (!stopping) {
          session.lastStopAllInstances = undefined;
          for (const [instanceId, pending] of session.pendingStops) {
            if (affectedTracks.has(trackTargetKey(pending.groupId, pending.trackId))) {
              session.pendingStops.delete(instanceId);
            }
          }
        }
      },
    };
    const candidate = {
      ...session.base,
      revision: revision.id,
      clipLaunchGrid: grid,
      clipLaunchMode: incoming.length ? data.getClips().launchMode : undefined,
      clips: revision.sources.map(({ clip }) =>
        cancelAtBoundary?.has(clip.instanceId) ? { ...clip, stopRevision: revisionId } : clip,
      ),
    };
    entry.submitted = true;
    session.pending = revision;
    const owner = session;
    const isCurrent = () => this.performance === owner && isCurrentRequest();
    let discardStart: DiscardClipStartup | void = undefined;
    try {
      result?.adopt(owner);
      if (starting && prepared) {
        discardStart = await this.host.start(
          prepared,
          { ...candidate, fixedChannels: startupChannels(prepared) },
          documentId,
          isCurrent,
          (status, error) => this.observe(owner, status, error),
          () => this.releaseReaders(owner),
        );
      } else {
        await this.host.publish(candidate, isCurrent);
      }
      // Both host paths return after reading back the applied revision. A very
      // short one-shot can already have completed in that first observation.
      if (this.performance !== owner || (starting && !isCurrentRequest()))
        throw new Error('The Clips performance stopped.');
      if (owner.applied.id !== revision.id)
        throw new Error('Blue Engine could not confirm the clip change.');
      if (!owner.admitted || owner.editError) {
        owner.admitted = true;
        owner.editError = undefined;
        this.showPerformance(owner);
      }
    } catch (error) {
      if (starting && this.performance === owner) this.reset(owner.sessionId);
      if (discardStart) await discardStart(error);
      throw error;
    } finally {
      if (owner.pending === revision) owner.pending = undefined;
    }
  }

  private async publishSources(
    session: Performance,
    sources: readonly Source[],
    revisionId = session.nextRevision++,
  ) {
    if (revisionId >= session.nextRevision) session.nextRevision = revisionId + 1n;
    const revision = { id: revisionId, sources };
    session.pending = revision;
    try {
      await this.host.publish(
        { ...session.base, revision: revision.id, clips: sources.map((source) => source.clip) },
        () => this.performance === session,
      );
    } finally {
      if (session.pending === revision) session.pending = undefined;
    }
  }

  /** Capture deletions before Undo can restore the same ID. Edits to retained loops take effect at their own wraps. */
  onProjectEdit(targets?: readonly string[], liveMixerHandled = false) {
    const playing = this.performance;
    const projected = this.host.read();
    if (
      liveMixerHandled &&
      playing?.documentId === projected.documentId &&
      playing.sessionId === projected.sessionId &&
      playing.documentRevision === projected.revision - 1
    ) {
      playing.documentRevision = projected.revision;
      return;
    }
    const preparingLoopEdit = this.preparation?.purpose === 'edit';
    this.preparation?.controller.abort();
    const current = this.host.read();
    if (this.provisional) {
      this.provisional.cancelled = true;
      this.retireProvisional(this.provisional, current.sessionId);
    }
    const session = this.performance;
    const { data, revision } = current;
    if (!session || !data) return;
    if (session.documentId !== current.documentId || session.sessionId !== current.sessionId) {
      this.reset(current.sessionId);
      return;
    }
    const known = [...session.applied.sources, ...(session.pending?.sources ?? [])];
    const removed = new Set<bigint>();
    let linked = false;
    for (const source of known) {
      const cell = data.getClips().getCell(source.sceneId, source.groupId, source.trackId);
      if (cell?.kind !== 'clip' || cell.id !== source.clipId) removed.add(source.clip.instanceId);
      else if (source.clip.loop && cell.item instanceof Instance) linked = true;
    }
    // Local clip edits cannot change the compiled orchestra or its target numbers.
    if (
      targets?.length &&
      targets.every((target) => target === 'clips') &&
      session.documentRevision === revision - 1
    )
      session.documentRevision = revision;
    const refresh =
      (!targets?.length || targets.includes('clips') || linked || preparingLoopEdit) &&
      known.some((source) => source.clip.loop && !removed.has(source.clip.instanceId));
    if (!removed.size && !refresh) return;
    const sequence = ++session.editSequence;
    this.queue = this.queue
      .then(async () => {
        if (this.performance !== session) return;
        const retained = cancelQueuedSources(session, removed);
        if (retained.length !== session.applied.sources.length) {
          try {
            await this.publishSources(session, retained);
          } catch {
            if (this.performance === session) {
              this.reset(session.sessionId);
              await this.host.stop();
            }
            return;
          }
        }
        if (refresh && sequence === session.editSequence && this.performance === session)
          await this.refreshLoops(session, sequence);
      })
      .catch((error: unknown) => {
        if (this.performance === session && sequence === session.editSequence) {
          session.editError = error instanceof Error ? error.message : String(error);
          this.showPerformance(session);
        }
      });
  }

  private async refreshLoops(session: Performance, sequence: number) {
    const current = this.host.read();
    const data = current.data;
    if (!data || current.documentId !== session.documentId) return;
    let compiled = current.revision === session.documentRevision ? session.compiled : undefined;
    const updated = new Map<bigint, Source>();
    const staged: Awaited<ReturnType<ClipPlaybackController['prepareSources']>>[] = [];
    const releaseStaged = () => {
      for (const result of staged.splice(0)) result.release();
    };
    const loops = session.applied.sources.filter((source) => source.clip.loop);
    if (!loops.length) return;
    const isCurrent = () => this.performance === session && sequence === session.editSequence;
    const prepare = async (sources: readonly Source[]) => {
      const selection = sources.map(({ sceneId, clipId }) => ({
        sceneId,
        clipId,
        allowEmptyCycle: true,
      }));
      const result = await this.prepareSources(data, selection, compiled, 'edit', releaseStaged);
      const { prepared } = result;
      if (!isCurrent() || !prepared.eligible) {
        result.release();
        return prepared.eligible ? undefined : prepared.reason;
      }
      if (prepared.startupDependencySignature !== session.compiled.startupDependencySignature) {
        result.release();
        throw new Error(
          'The project instruments, mixer or timing changed. Stop playback and launch again.',
        );
      }
      staged.push(result);
      compiled = prepared;
      let changed = false;
      const nextAudioSources = (prepared as PreparedWithAudioSources).audioSourcesByClipId;
      for (const [index, source] of sources.entries()) {
        const next = prepared.clips[index]!;
        const nextAudioSource = nextAudioSources?.get(source.clipId);
        if (
          sameCycle(source.clip, next) &&
          Boolean(source.clip.audioReader) === Boolean(next.audioReader) &&
          sameAudioSource(source.audioSource, nextAudioSource)
        )
          continue;
        changed = true;
        updated.set(source.clip.instanceId, {
          ...source,
          ...(nextAudioSource ? { audioSource: nextAudioSource } : { audioSource: undefined }),
          clip: {
            // Keep the instance's launch mode when refreshing its content.
            ...source.clip,
            audioReader: next.audioReader,
            durationBeats: next.durationBeats,
            events: clipEvents(next),
          },
        });
      }
      if (!changed) staged.pop()!.release();
    };
    try {
      let diagnostic = await prepare(loops);
      if (diagnostic && loops.length > 1) {
        // Isolate an invalid source so a playable edit on another Track still reaches its wrap.
        diagnostic = undefined;
        for (const source of loops) {
          if (!isCurrent()) return;
          const reason = await prepare([source]);
          diagnostic ??= reason;
        }
      }
      if (!isCurrent()) return;
      if (compiled) {
        session.compiled = compiled;
        session.documentRevision = current.revision;
      }
      session.editError = diagnostic;
      if (updated.size) {
        const publishRevisionId = session.nextRevision;
        for (const [instanceId, nextSource] of updated) {
          nextSource.contentRevision = publishRevisionId;
          session.displayMappings.set(displayMappingKey(instanceId, publishRevisionId), {
            sceneId: nextSource.sceneId,
            clipId: nextSource.clipId,
            groupId: nextSource.groupId,
            trackId: nextSource.trackId,
            ...(nextSource.audioSource ? { audioSource: nextSource.audioSource } : {}),
          });
        }
        const sources = session.applied.sources.map(
          (source) => updated.get(source.clip.instanceId) ?? source,
        );
        // From this point the revision can reach Csound, even if its reply is lost.
        for (const result of staged.splice(0)) result.adopt(session);
        await this.publishSources(session, sources, publishRevisionId);
      }
      if (this.performance === session) this.showPerformance(session);
    } finally {
      releaseStaged();
    }
  }

  /** Inspect only the selected bin or occupied scene cells without executing scripts or starting playback. */
  async assessEligibility(
    request: ClipEligibilityRequest,
    signal?: AbortSignal,
  ): Promise<ClipEligibilityResult> {
    const startSnapshot = this.host.read();
    const mediaAnchor = computeMediaAnchor(startSnapshot);
    const stillCurrent = () => {
      const current = this.host.read();
      return (
        matchesEligibilitySnapshot(current, request) &&
        current.filePath === startSnapshot.filePath &&
        clipMediaBasePath(current) === clipMediaBasePath(startSnapshot)
      );
    };
    const baseResult = {
      documentId: request.documentId,
      sessionId: request.sessionId,
      revision: request.revision,
      mediaAnchor,
      sceneId: request.sceneId,
      ...(request.clipId !== undefined ? { clipId: request.clipId } : {}),
    };

    const cancelledResult = (): ClipEligibilityResult => ({
      ...baseResult,
      status: 'outstanding',
      reasons: [
        {
          kind: 'project',
          status: 'outstanding',
          code: 'eligibility-cancelled',
          message: 'Eligibility check was cancelled.',
        },
      ],
      deferredChecks: [],
    });

    const staleResult = (): ClipEligibilityResult => ({
      ...baseResult,
      status: 'blocked',
      reasons: [
        {
          kind: 'project',
          status: 'blocked',
          code: 'stale-project-state',
          message: 'The project changed before eligibility checks completed.',
          remedy: 'Recheck eligibility from the current Clips grid.',
        },
      ],
      deferredChecks: [],
    });

    if (signal?.aborted) return cancelledResult();
    if (!matchesEligibilitySnapshot(startSnapshot, request) || !startSnapshot.data) {
      return staleResult();
    }

    const data = startSnapshot.data;
    const scene = data.getClips().getScene(request.sceneId);
    const targetAudioClips: AudioClip[] = [];
    if (scene) {
      if (request.clipId !== undefined) {
        const cell = scene.cells.find(
          (entry) => entry.kind === 'clip' && entry.id === request.clipId,
        );
        if (cell?.kind === 'clip' && cell.item instanceof AudioClip) {
          targetAudioClips.push(cell.item);
        }
      } else {
        for (const cell of scene.cells) {
          if (cell.kind === 'clip' && cell.item instanceof AudioClip) {
            targetAudioClips.push(cell.item);
          }
        }
      }
    }

    const rawPaths = new Set<string>();
    const boundedClipAudioFiles = new Set<string>();
    for (const clip of targetAudioClips) {
      const file = clip.getAudioFile();
      if (file.trim().length === 0) continue;
      rawPaths.add(file);
      if (clipRequiresVerifiedAudioSamples(clip)) boundedClipAudioFiles.add(file);
    }

    let layoutManifest = createAudioLayoutManifest();
    if (rawPaths.size > 0) {
      const platform = this.eligibilityDeps.platform ?? process.platform;
      const windows = platform === 'win32';
      const nativePathApi = windows ? path.win32 : path.posix;
      const playbackFilename = (nativePath: string) =>
        windows ? nativePath.replaceAll('\\', '/') : nativePath;

      const base = clipMediaBasePath(startSnapshot);
      const directory = base ? nativePathApi.dirname(base) : null;
      const samples = resolveProjectMediaDirectory(data, directory, nativePathApi);
      const sfDir =
        this.eligibilityDeps.sfDir !== undefined
          ? this.eligibilityDeps.sfDir
          : samples && existsSync(samples)
            ? samples
            : (process.env.SFDIR ?? null);
      const probe = this.eligibilityDeps.probe ?? defaultFileProbe;
      const inspectAudio =
        this.eligibilityDeps.inspectAudio ??
        ((filePath: string, verifySamples: boolean) =>
          readAudioFileMetadataHeader(filePath, verifySamples));

      const observations = new Map<string, AudioFileLayoutObservation>();
      const playbackPaths = new Map<string, string>();
      const fileGroups = new Map<string, { aliases: string[]; resolvedPath: string | null }>();

      for (const rawPath of rawPaths) {
        if (/^file:/i.test(rawPath)) {
          const decoded = resolveAudioPath(rawPath, null, windows ? 'win32' : 'linux');
          if (!decoded || decoded.includes('\0')) {
            observations.set(rawPath, {
              filePath: rawPath,
              channels: 'unsupported',
              status: 'unreadable',
            });
            continue;
          }
        }

        const resolvedPath = findClipAudioFile(
          rawPath,
          { projectDirectory: directory, sfDir },
          probe,
          nativePathApi,
        );
        if (resolvedPath) {
          let absolutePath = resolvedPath;
          if (!nativePathApi.isAbsolute(resolvedPath)) {
            absolutePath = windows
              ? nativePathApi.resolve(resolvedPath)
              : `${process.cwd()}/${resolvedPath}`;
          }
          playbackPaths.set(rawPath, playbackFilename(absolutePath));
        }
        const identity = canonicalAudioFileIdentity(resolvedPath ?? rawPath, {
          platform,
          realpath: this.eligibilityDeps.realpath,
        });
        const key = `${resolvedPath ? 'file' : 'missing'}:${identity}`;
        const group = fileGroups.get(key) ?? { aliases: [], resolvedPath };
        group.aliases.push(rawPath);
        fileGroups.set(key, group);
      }

      for (const { aliases, resolvedPath } of fileGroups.values()) {
        if (signal?.aborted) return cancelledResult();
        if (!stillCurrent()) return staleResult();

        const setObservation = (observation: Omit<AudioFileLayoutObservation, 'filePath'>) => {
          for (const alias of aliases) {
            observations.set(alias, { filePath: alias, ...observation });
          }
        };

        if (!resolvedPath) {
          setObservation({ channels: 'unsupported', status: 'missing' });
          continue;
        }

        try {
          const verifySamples = aliases.some((alias) => boundedClipAudioFiles.has(alias));
          const metadata = await inspectAudio(resolvedPath, verifySamples);
          if (signal?.aborted) return cancelledResult();
          if (!stillCurrent()) return staleResult();

          if (!metadata) {
            setObservation({ channels: 'unsupported', status: 'unreadable' });
          } else if (metadata.channels === 1 || metadata.channels === 2) {
            setObservation({
              channels: metadata.channels,
              status: 'verified',
              sampleRate: metadata.sampleRate,
              duration: metadata.durationSeconds,
              frameCount: metadata.frameCount,
            });
          } else {
            setObservation({ channels: 'unsupported', status: 'unsupported' });
          }
        } catch {
          if (signal?.aborted) return cancelledResult();
          if (!stillCurrent()) return staleResult();
          setObservation({ channels: 'unsupported', status: 'unreadable' });
        }
      }

      layoutManifest = {
        ...createAudioLayoutManifest(observations),
        ...(playbackPaths.size ? { playbackPaths } : {}),
      };
    }

    if (signal?.aborted) return cancelledResult();
    if (!stillCurrent()) return staleResult();

    const assessment = assessClipPlaybackEligibility(
      this.host.playbackProject?.(data) ?? data,
      {
        sceneId: request.sceneId,
        ...(request.clipId !== undefined ? { clipId: request.clipId } : {}),
      },
      { layoutManifest },
    );

    return {
      ...baseResult,
      status: assessment.status,
      reasons: assessment.reasons,
      deferredChecks: assessment.deferredChecks,
    };
  }
}
