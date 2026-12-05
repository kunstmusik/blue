import {
  AudioClip,
  Instance,
  isSyncedAudioClipMode,
  needsPreparedClipAudio,
  prepareClipPlaybackAsync,
  getClipPlaybackProfile,
  type JavaScriptSession,
  type JavaRuntimeClientContract,
  type BlueData,
  type ClipPlaybackPreparation,
  type ClipPlaybackSelection,
  type PreparedPlaybackClip,
} from '@blue/data';
import type { RuntimeScoreClip, RuntimeScoreClipsStatus } from '@blue/engine-client';
import type {
  ClipPlaybackRequest,
  ClipPlaybackResult,
  ClipPlaybackStatus,
} from '../shared/clip-playback';
import type { ClipStretchPreparation } from './clip-stretch-preparation';
import { findClipAudioFile } from './missing-audio-assets';
import { preflightAudioLayout } from './audio-layout-preflight';
import type { RuntimeScoreRevision } from './engine-bridge';
import type { ProjectSessionSnapshot } from './project-session';

type Prepared = Extract<ClipPlaybackPreparation, { eligible: true }>;
type EngineUpdate = Pick<
  RuntimeScoreClipsStatus,
  'activeInstanceIds' | 'queuedInstanceIds' | 'appliedRevision' | 'frame'
>;
type PreparedAudioLease = Awaited<ReturnType<ClipStretchPreparation['prepare']>>;
interface PreparationScope {
  readonly signal: AbortSignal;
  retain(lease: PreparedAudioLease): void;
}
type EngineObserver = (status: EngineUpdate | null, error?: string) => void;

interface ClipPlaybackHost {
  read(): Readonly<ProjectSessionSnapshot>;
  prepare(
    data: BlueData,
    selection: readonly ClipPlaybackSelection[],
    compiled?: Prepared,
    scope?: PreparationScope,
  ): Promise<ClipPlaybackPreparation>;
  start(
    prepared: Prepared,
    revision: RuntimeScoreRevision,
    documentId: string,
    isCurrent: () => boolean,
    observe: EngineObserver,
    readersClosed: () => void,
  ): Promise<void>;
  publish(revision: RuntimeScoreRevision, isCurrent: () => boolean): Promise<void>;
  stop(): Promise<void>;
  notify(status: ClipPlaybackStatus): void;
}

interface Source {
  sceneId: string;
  clipId: string;
  groupId: string;
  trackId: string;
  clip: RuntimeScoreClip;
}

interface Revision {
  id: bigint;
  sources: readonly Source[];
}

interface Performance {
  documentId: string;
  compiled: Prepared;
  documentRevision: number;
  base: Omit<RuntimeScoreRevision, 'clips' | 'revision'>;
  applied: Revision;
  queued: Set<bigint>;
  trackKeys: Map<string, number>;
  pending?: Revision;
  frame: bigint;
  nextRevision: bigint;
  editSequence: number;
  preparedAudio: Map<string, PreparedAudioLease>;
  editError?: string;
}

export async function prepareProjectClips(
  data: BlueData,
  selection: readonly ClipPlaybackSelection[],
  mediaDirectory: string | null,
  options: {
    sfDir?: string | null;
    session?: JavaScriptSession;
    runtimeClient?: JavaRuntimeClientContract | null;
    emitMetering?: boolean;
    compiled?: Prepared;
    preparation?: Pick<ClipStretchPreparation, 'prepare'>;
    scope?: PreparationScope;
  } = {},
): Promise<ClipPlaybackPreparation> {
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
  const layout = preflightAudioLayout(data, {
    projectDirectory: mediaDirectory,
    sfDir: options.sfDir,
    clipAudioFiles: files,
    boundedClipAudioFiles: new Set(
      [...selectedAudio.values()]
        .filter((clip) => clip.getExcerpt() !== undefined || needsPreparedClipAudio(clip))
        .map((clip) => clip.getAudioFile()),
    ),
  });
  if (!layout.success)
    return {
      eligible: false,
      reason: layout.diagnostics[0]?.message ?? 'The clip audio layout is unavailable.',
    };
  const preparedAudioByClipId = new Map<string, string>();
  try {
    const profile = getClipPlaybackProfile(data);
    for (const [clipId, clip] of selectedAudio) {
      const excerpt = clip.getExcerpt();
      const needsPreparation = needsPreparedClipAudio(clip);
      if (!excerpt && !needsPreparation) continue;
      const file = clip.getAudioFile();
      const source = layout.manifest?.observations.get(file);
      const sourceInSeconds = excerpt ? clip.getFileStartTime() : 0;
      const sourceOutSeconds =
        excerpt?.endSeconds ?? (source?.frameCount ?? 0) / (source?.sampleRate ?? 0);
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
      if (!needsPreparation) continue;
      const sourcePath = findClipAudioFile(file, {
        projectDirectory: mediaDirectory,
        sfDir: options.sfDir ?? null,
      });
      if (!sourcePath || !options.preparation || !options.scope)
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
      options.scope.retain(lease);
      preparedAudioByClipId.set(
        clipId,
        process.platform === 'win32' ? lease.path.replaceAll('\\', '/') : lease.path,
      );
    }
  } catch (error) {
    return { eligible: false, reason: error instanceof Error ? error.message : String(error) };
  }
  return prepareClipPlaybackAsync(
    data,
    selection,
    { layoutManifest: layout.manifest, emitMetering: options.emitMetering, preparedAudioByClipId },
    options.session,
    options.runtimeClient,
    options.compiled,
  );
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
  return clip.events.map((event, i) => ({ ...event, key: BigInt(i + 1) }));
}

function launchGrid(data: BlueData): RuntimeScoreRevision['clipLaunchGrid'] {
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
      .map((s) => s.trackId),
  );
  return session.applied.sources
    .filter((s) => keepUntilConfirmed || !removed.has(s.clip.instanceId))
    .map((source) =>
      tracks.has(source.trackId) && source.clip.stopRevision !== undefined
        ? { ...source, clip: { ...source.clip, stopRevision: undefined } }
        : source,
    );
}

/** One launcher performance shares the realtime engine across every Track and workbench window. */
export class ClipPlaybackController {
  private performance: Performance | null = null;
  private generation = 0;
  private nextInstance = 1n;
  private queue: Promise<unknown> = Promise.resolve();
  private preparation:
    | {
        controller: AbortController;
        clipIds: ReadonlySet<string>;
        purpose: 'launch' | 'edit';
      }
    | undefined;

  private async prepareSources(
    data: BlueData,
    selection: readonly ClipPlaybackSelection[],
    compiled: Prepared | undefined,
    purpose: 'launch' | 'edit' = 'launch',
    releaseEarlierPreparation?: () => void,
  ) {
    const controller = new AbortController();
    this.preparation = {
      controller,
      clipIds: new Set(selection.map(({ clipId }) => clipId)),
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
    }
  }

  private releaseReaders(owner: Performance | null) {
    for (const lease of owner?.preparedAudio.values() ?? []) lease.release();
    owner?.preparedAudio.clear();
  }
  private status: ClipPlaybackStatus = { documentId: null, sequence: 0, playingClipIds: [] };

  constructor(private readonly host: ClipPlaybackHost) {}

  get ownsPerformance(): boolean {
    return this.performance !== null;
  }
  readStatus(): ClipPlaybackStatus {
    return this.status;
  }

  private show(
    documentId: string | null,
    playingClipIds: string[],
    error?: string,
    queued: string[] = [],
  ) {
    const old = this.status;
    if (
      old.documentId === documentId &&
      old.error === error &&
      (old.queuedClipIds?.length ?? 0) === queued.length &&
      queued.every((id, i) => old.queuedClipIds?.[i] === id) &&
      old.playingClipIds.length === playingClipIds.length &&
      old.playingClipIds.every((id, i) => id === playingClipIds[i])
    )
      return;
    this.status = {
      documentId,
      sequence: old.sequence + 1,
      playingClipIds,
      ...(queued.length && { queuedClipIds: queued }),
      ...(error ? { error } : {}),
    };
    this.host.notify(this.status);
  }

  private showPerformance(session: Performance, error = session.editError) {
    const playing: string[] = [],
      queued: string[] = [];
    for (const source of session.applied.sources) {
      (session.queued.has(source.clip.instanceId) ? queued : playing).push(source.clipId);
    }
    this.show(session.documentId, playing, error, queued);
  }

  /** Invalidate queued work synchronously, before the transport or project is replaced. */
  reset() {
    this.generation++;
    this.preparation?.controller.abort();
    this.performance = null;
    this.show(null, []);
  }

  private observe(session: Performance, status: EngineUpdate | null, error?: string) {
    if (this.performance !== session) return;
    if (!status) {
      this.reset();
      if (error) this.show(session.documentId, [], error);
      return;
    }
    const revision =
      status.appliedRevision === session.applied.id
        ? session.applied
        : status.appliedRevision === session.pending?.id
          ? session.pending
          : undefined;
    if (!revision || status.frame < session.frame) return;
    session.frame = status.frame;
    const ids = new Set(status.activeInstanceIds);
    session.queued = new Set(status.queuedInstanceIds);
    session.applied = {
      id: revision.id,
      sources: revision.sources.filter(
        (s) => ids.has(s.clip.instanceId) || session.queued.has(s.clip.instanceId),
      ),
    };
    this.showPerformance(session, error);
  }

  command(request: ClipPlaybackRequest): Promise<ClipPlaybackResult> {
    if (request.type === 'cancel-launch' || request.type === 'stop-clip') {
      const current = this.host.read();
      if (
        current.documentId === request.documentId &&
        current.sessionId === request.sessionId &&
        current.revision === request.revision &&
        this.preparation?.clipIds.has(request.clipId)
      )
        this.preparation.controller.abort();
    }
    const generation = this.generation;
    const job = this.queue.then(() => this.run(request, generation));
    this.queue = job.catch(() => {});
    return job.then(
      () => ({ ok: true }),
      (error: unknown) => ({
        ok: false,
        reason: error instanceof Error ? error.message : String(error),
      }),
    );
  }

  private async run(request: ClipPlaybackRequest, generation: number) {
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
    const scene = data.getClips().getScene(request.sceneId);
    if (!scene) throw new Error('The selected scene is no longer available.');
    const cells =
      request.type === 'launch-scene'
        ? scene.cells
        : scene.cells.filter((cell) => cell.kind === 'clip' && cell.id === request.clipId);
    if (request.type !== 'launch-scene' && !cells.length)
      throw new Error('The selected clip is no longer in this bin.');
    const stopping = request.type === 'stop-clip' || request.type === 'cancel-launch';
    const selection = stopping
      ? []
      : cells.flatMap((cell) =>
          cell.kind === 'clip' ? [{ sceneId: scene.id, clipId: cell.id }] : [],
        );
    let session = this.performance;
    const compiled = session?.documentRevision === current.revision ? session.compiled : undefined;
    const result = selection.length ? await this.prepareSources(data, selection, compiled) : null;
    const prepared = result?.prepared ?? null;
    if (!isCurrentRequest()) {
      result?.release();
      throw new Error('The project changed. Launch from the current Clips grid.');
    }
    if (prepared && !prepared.eligible) {
      result?.release();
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
      if (!prepared) return;
      session = {
        documentId,
        compiled: prepared,
        documentRevision: current.revision,
        base: { events: [], automations: [], tempo: prepared.tempo, endBeat: 0, tailSeconds: 0 },
        applied: { id: 0n, sources: [] },
        queued: new Set(),
        trackKeys: new Map(),
        frame: 0n,
        nextRevision: 1n,
        editSequence: 0,
        preparedAudio: new Map(),
      };
      this.performance = session;
    } else if (prepared) {
      session.documentRevision = current.revision;
      session.compiled = prepared;
    }
    const grid = starting || stopping ? undefined : launchGrid(data);
    const revisionId = session.nextRevision++;
    const affected = new Set(cells.map((cell) => cell.trackId));
    let retained: Source[];
    let cancelAtBoundary: Set<bigint> | undefined;
    if (request.type === 'stop-clip' || request.type === 'cancel-launch') {
      const { sources } = session.applied;
      const { queued } = session;
      const removed = sources.filter(
        (source) =>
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
        if (!affected.has(source.trackId)) return [source];
        return grid?.length
          ? [{ ...source, clip: { ...source.clip, stopRevision: revisionId } }]
          : [];
      });
    }
    const trackKeys = session.trackKeys;
    const incoming: Source[] = (prepared?.clips ?? []).map((entry) => {
      const trackKey = trackKeys.get(entry.trackId) ?? trackKeys.size + 1;
      trackKeys.set(entry.trackId, trackKey);
      return {
        sceneId: scene.id,
        clipId: entry.clipId,
        groupId: entry.groupId,
        trackId: entry.trackId,
        clip: {
          instanceId: this.nextInstance++,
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
    const revision = { id: revisionId, sources: [...retained, ...incoming] };
    const candidate = {
      ...session.base,
      revision: revision.id,
      clipLaunchGrid: grid,
      clipLaunchMode: incoming.length ? data.getClips().launchMode : undefined,
      clips: revision.sources.map(({ clip }) =>
        cancelAtBoundary?.has(clip.instanceId) ? { ...clip, stopRevision: revisionId } : clip,
      ),
    };
    session.pending = revision;
    const owner = session;
    const isCurrent = () => this.performance === owner && isCurrentRequest();
    try {
      result?.adopt(owner);
      if (starting && prepared) {
        await this.host.start(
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
      if (this.performance !== owner) throw new Error('The Clips performance stopped.');
      if (owner.applied.id !== revision.id)
        throw new Error('Blue Engine could not confirm the clip change.');
      if (owner.editError) {
        owner.editError = undefined;
        this.showPerformance(owner);
      }
    } catch (error) {
      if (starting && this.performance === owner) {
        this.reset();
        await this.host.stop();
      }
      throw error;
    } finally {
      if (owner.pending === revision) owner.pending = undefined;
    }
  }

  private async publishSources(session: Performance, sources: readonly Source[]) {
    const revision = { id: session.nextRevision++, sources };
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
  onProjectEdit(targets?: readonly string[]) {
    const preparingLoopEdit = this.preparation?.purpose === 'edit';
    this.preparation?.controller.abort();
    const session = this.performance;
    const { data, revision } = this.host.read();
    if (!session || !data) return;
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
              this.reset();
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
      for (const [index, source] of sources.entries()) {
        const next = prepared.clips[index]!;
        if (sameCycle(source.clip, next)) continue;
        changed = true;
        updated.set(source.clip.instanceId, {
          ...source,
          clip: { ...source.clip, durationBeats: next.durationBeats, events: clipEvents(next) },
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
        const sources = session.applied.sources.map(
          (source) => updated.get(source.clip.instanceId) ?? source,
        );
        // From this point the revision can reach Csound, even if its reply is lost.
        for (const result of staged.splice(0)) result.adopt(session);
        await this.publishSources(session, sources);
      }
      if (this.performance === session) this.showPerformance(session);
    } finally {
      releaseStaged();
    }
  }
}
