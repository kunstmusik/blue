import { randomUUID } from 'node:crypto';
import {
  constants,
  copyFile,
  mkdtemp,
  readdir,
  realpath,
  rename,
  rm,
  stat,
  statfs,
  writeFile,
} from 'node:fs/promises';
import { freemem, platform, tmpdir } from 'node:os';
import { isAbsolute, join, sep } from 'node:path';
import {
  AUDIO_CLIP_STRETCH_ORC,
  AUDIO_CLIP_STRETCH_REVISION,
  getAudioClipStretchBounds,
} from '@blue/data';
import type {
  CsoundExecutionResult,
  CsoundPerformanceExecutionRequest,
} from '../shared/csound-runtime';
import { readAudioFileMetadataHeader } from './audio-file-metadata';

const prefix = 'blue-audio-clip-stretch-';
const maxPrivateBytes = 512 * 1024 * 1024;
const wavOverhead = 4096;
const outputBlockFrames = 64;
const localSource = 'source.wav';

export interface ClipStretchPreparationRequest {
  sourcePath: string;
  sourceInSeconds: number;
  sourceOutSeconds: number;
  sourceSampleRate: number;
  sourceFrames: number;
  channels: 1 | 2;
  sourceBpm: number;
  targetBpm: number;
  outputSampleRate: number;
  clipName: string;
}

export interface ClipStretchLease {
  path: string;
  sampleRate: number;
  channels: 1 | 2;
  frames: number;
  /** Release unpublished material, or call after all published Csound readers have stopped. */
  release(): void;
}

interface PreparationOptions {
  executeCsound(
    request: CsoundPerformanceExecutionRequest,
    hooks: { signal: AbortSignal },
  ): Promise<CsoundExecutionResult>;
}

interface VerifiedRequest {
  readonly identity: string;
  readonly bytes: Uint8Array;
  readonly alias?: { path: string; size: bigint };
  readonly input: ReturnType<typeof getAudioClipStretchBounds>;
  readonly outputFrames: number;
  readonly outputBytes: number;
}

type Material = Omit<ClipStretchLease, 'release'>;

interface Preparation {
  refs: number;
  readonly abort: AbortController;
  readonly promise: Promise<Material>;
  readonly bytes: number;
  readonly sourceBytes: number;
  working: boolean;
  directory?: string;
}

async function sourceRevision(path: string) {
  const facts = await stat(path, { bigint: true });
  if (!facts.isFile()) throw new Error('Select a verified mono or stereo recording.');
  return {
    identity: [facts.dev, facts.ino, facts.size, facts.mtimeNs, facts.ctimeNs].join(':'),
    size: facts.size,
  };
}

async function verify(request: ClipStretchPreparationRequest): Promise<VerifiedRequest> {
  if (
    !isAbsolute(request.sourcePath) ||
    !Number.isFinite(request.sourceBpm) ||
    request.sourceBpm <= 0 ||
    !Number.isFinite(request.targetBpm) ||
    request.targetBpm <= 0 ||
    (request.outputSampleRate !== 44100 && request.outputSampleRate !== 48000)
  ) {
    throw new Error('Set valid source and project tempos and select a verified recording.');
  }
  const input = getAudioClipStretchBounds(request);
  const outputFrames = Math.round(
    (request.sourceOutSeconds - request.sourceInSeconds) *
      (request.sourceBpm / request.targetBpm) *
      request.outputSampleRate,
  );
  const outputBytes = outputFrames * request.channels * 4 + wavOverhead;
  if (!Number.isSafeInteger(outputFrames) || outputFrames < 1 || outputBytes > maxPrivateBytes) {
    throw new Error('Select a shorter excerpt that fits in the private audio cache.');
  }
  const path = await realpath(request.sourcePath);
  const embeddedPath = sep === '\\' ? path.replaceAll('\\', '/') : path;
  const revision = await sourceRevision(path);
  // Stock Windows Csound and libsndfile still open audio through narrow path APIs.
  const alias =
    platform() === 'win32' && /[^\x20-\x7e]/.test(embeddedPath)
      ? { path, size: revision.size }
      : undefined;
  const filename = alias ? `./${localSource}` : embeddedPath;
  const bytes = new TextEncoder().encode(filename);
  if (
    filename.includes('\\') ||
    filename.includes('\0') ||
    bytes.length > 4096 ||
    new TextDecoder().decode(bytes) !== filename
  ) {
    throw new Error('Relink the recording to a path Csound can open.');
  }
  return { identity: revision.identity, bytes, alias, input, outputFrames, outputBytes };
}

function workerCsd(request: ClipStretchPreparationRequest, source: VerifiedRequest): string {
  const seconds = source.outputFrames / request.outputSampleRate;
  const edgeSeconds = outputBlockFrames / request.outputSampleRate;
  return `<CsoundSynthesizer>
<CsInstruments>
sr = ${request.outputSampleRate}
ksmps = 1
nchnls = ${request.channels}
0dbfs = 1
${AUDIO_CLIP_STRETCH_ORC}
; Decode UTF-8 bytes at initialization so an original path cannot become Csound source.
giSourceBytes[] fillarray ${[...source.bytes].join(',')}
gSSource init ""
giByteIndex = 0
while giByteIndex < lenarray(giSourceBytes) do
    gSByte sprintf "%c", giSourceBytes[giByteIndex]
    gSSource strcat gSSource, gSByte
    giByteIndex += 1
od
giTable BlueAudioClipTable gSSource, ${source.input.sourceInFrame}, ${source.input.sourceOutFrame}, ${request.sourceSampleRate}, ${request.channels}
instr 1
    aL, aR BlueAudioClipRead giTable, ${source.input.sourceInFrame}, ${source.input.sourceOutFrame}, ${request.sourceSampleRate}, ${request.channels}, ${seconds}, 0, ${edgeSeconds}
    ${request.channels === 1 ? 'out aL' : 'outs aL, aR'}
endin
</CsInstruments>
<CsScore>
i1 0 ${seconds}
e
</CsScore>
</CsoundSynthesizer>
`;
}

async function recoverAbandonedJobs(directory: string): Promise<void> {
  for (const child of await readdir(directory, { withFileTypes: true })) {
    if (!child.isDirectory() || !child.name.startsWith(prefix)) continue;
    const match = /^(\d+)-[\da-zA-Z]{6}$/.exec(child.name.slice(prefix.length));
    if (!match) continue;
    const pid = Number(match[1]);
    if (!Number.isSafeInteger(pid) || pid <= 0 || pid === process.pid) continue;
    try {
      process.kill(pid, 0);
    } catch (error) {
      if ((error as NodeJS.ErrnoException).code === 'ESRCH')
        await removePrivateDirectory(join(directory, child.name));
    }
  }
}

async function removePrivateDirectory(directory: string): Promise<boolean> {
  try {
    await rm(directory, { recursive: true, force: true, maxRetries: 3, retryDelay: 50 });
    return true;
  } catch {
    return false;
  }
}

/** Owns private Csound workers and their leased, verified dry audio files. */
export class ClipStretchPreparation {
  private readonly entries = new Map<string, Preparation>();
  private readonly cleanup = new Set<Promise<void>>();
  private readonly deferred = new Map<string, number>();
  private recovery?: Promise<void>;
  private reservedBytes = 0;
  private workingSourceBytes = 0;
  private workingCopyBytes = 0n;
  private disposed = false;

  constructor(private readonly options: PreparationOptions) {}

  async prepare(
    request: ClipStretchPreparationRequest,
    signal?: AbortSignal,
  ): Promise<ClipStretchLease> {
    try {
      return await this.acquire(request, signal);
    } catch (error) {
      if (signal?.aborted) signal.throwIfAborted();
      const reason = error instanceof Error ? error.message : String(error);
      throw new Error(`Could not prepare “${request.clipName}”: ${reason}`, { cause: error });
    }
  }

  private async acquire(
    request: ClipStretchPreparationRequest,
    signal?: AbortSignal,
  ): Promise<ClipStretchLease> {
    this.checkActive(signal);
    this.recovery ??= recoverAbandonedJobs(tmpdir());
    await this.recovery;
    await this.retryDeferredCleanup();
    const source = await verify(request);
    this.checkActive(signal);
    const key = JSON.stringify([
      AUDIO_CLIP_STRETCH_REVISION,
      source.identity,
      source.input.sourceInFrame,
      source.input.sourceOutFrame,
      request.channels,
      request.sourceSampleRate,
      request.sourceBpm,
      request.targetBpm,
      request.outputSampleRate,
      source.outputFrames,
    ]);
    let entry = this.entries.get(key);
    if (!entry) {
      const sourceBytes = source.input.sampleCount * 8;
      if (
        this.reservedBytes + source.outputBytes > maxPrivateBytes ||
        this.workingSourceBytes + sourceBytes > freemem()
      ) {
        throw new Error(
          'The private audio cache is full. Select a shorter excerpt or stop playback.',
        );
      }
      this.reservedBytes += source.outputBytes;
      this.workingSourceBytes += sourceBytes;
      const copyBytes = source.alias?.size ?? 0n;
      this.workingCopyBytes += copyBytes;
      const record: Preparation = {
        refs: 0,
        abort: new AbortController(),
        bytes: source.outputBytes,
        sourceBytes,
        working: true,
        promise: Promise.resolve()
          .then(() => this.prepareMaterial(request, source, record))
          .finally(() => {
            record.working = false;
            this.workingSourceBytes -= record.sourceBytes;
            this.workingCopyBytes -= copyBytes;
          }),
      };
      this.entries.set(key, record);
      entry = record;
    }

    const retained = entry;
    retained.refs++;
    let held = true;
    const release = () => {
      if (!held) return;
      held = false;
      if (--retained.refs !== 0) return;
      if (this.entries.get(key) === retained) this.entries.delete(key);
      retained.abort.abort();
      const cleaned = retained.promise.catch(() => null).then(() => this.cleanEntry(retained));
      this.cleanup.add(cleaned);
      void cleaned.finally(() => this.cleanup.delete(cleaned));
    };
    let cancel: (() => void) | undefined;
    try {
      const material = !signal
        ? await retained.promise
        : await Promise.race([
            retained.promise,
            new Promise<never>((_resolve, reject) => {
              cancel = () => reject(signal.reason);
              if (signal.aborted) cancel();
              else signal.addEventListener('abort', cancel, { once: true });
            }),
          ]);
      if ((await sourceRevision(await realpath(request.sourcePath))).identity !== source.identity) {
        throw new Error('The recording changed during preparation. Launch it again.');
      }
      this.checkActive(signal);
      return { ...material, release };
    } catch (error) {
      release();
      throw error;
    } finally {
      if (cancel) signal?.removeEventListener('abort', cancel);
    }
  }

  private checkActive(signal?: AbortSignal): void {
    signal?.throwIfAborted();
    if (this.disposed) throw new Error('Clip preparation has stopped.');
  }

  private async prepareMaterial(
    request: ClipStretchPreparationRequest,
    source: VerifiedRequest,
    entry: Preparation,
  ): Promise<Material> {
    const signal = entry.abort.signal;
    signal.throwIfAborted();
    const disk = await statfs(tmpdir(), { bigint: true });
    if (disk.bavail * disk.bsize < BigInt(this.reservedBytes) + this.workingCopyBytes) {
      throw new Error('Free space in the temporary directory or select a shorter excerpt.');
    }
    entry.directory = await mkdtemp(join(tmpdir(), `${prefix}${process.pid}-`));
    const csd = join(entry.directory, 'prepare.csd');
    const partial = join(entry.directory, 'preparing.wav');
    const ready = join(entry.directory, 'ready.wav');
    const aliasPath = join(entry.directory, localSource);
    if (source.alias) {
      await copyFile(source.alias.path, aliasPath, constants.COPYFILE_EXCL);
      if ((await sourceRevision(await realpath(request.sourcePath))).identity !== source.identity) {
        throw new Error('The recording changed during preparation. Launch it again.');
      }
    }
    await writeFile(csd, workerCsd(request, source), { flag: 'wx' });
    signal.throwIfAborted();
    const result = await this.options.executeCsound(
      {
        kind: 'performance',
        operationId: `clip-stretch-${randomUUID()}`,
        args: ['-d', '-m0', '-W', '-f', '-o', './preparing.wav', './prepare.csd'],
        cwd: entry.directory,
      },
      { signal },
    );
    signal.throwIfAborted();
    if (result.state !== 'completed' || result.exitCode !== 0) {
      throw new Error(
        result.stderr.trim() || result.message || 'The private Csound worker failed.',
      );
    }
    if ((await sourceRevision(await realpath(request.sourcePath))).identity !== source.identity) {
      throw new Error('The recording changed during preparation. Launch it again.');
    }
    const metadata = await readAudioFileMetadataHeader(partial, true);
    if (
      metadata?.format !== 'WAV' ||
      metadata.encodingType !== 'IEEE_FLOAT' ||
      metadata.bitsPerSample !== 32 ||
      metadata.channels !== request.channels ||
      metadata.sampleRate !== request.outputSampleRate ||
      metadata.frameCount !== source.outputFrames
    ) {
      throw new Error('Csound did not produce the complete expected float audio file.');
    }
    signal.throwIfAborted();
    if (source.alias) await rm(aliasPath);
    await rename(partial, ready);
    signal.throwIfAborted();
    return {
      path: ready,
      sampleRate: request.outputSampleRate,
      channels: request.channels,
      frames: source.outputFrames,
    };
  }

  private async cleanEntry(entry: Preparation): Promise<void> {
    if (!entry.directory || (await removePrivateDirectory(entry.directory))) {
      this.reservedBytes -= entry.bytes;
    } else {
      this.deferred.set(entry.directory, entry.bytes);
    }
  }

  private async retryDeferredCleanup(): Promise<void> {
    const retry = [...this.deferred];
    this.deferred.clear();
    for (const [directory, bytes] of retry) {
      if (await removePrivateDirectory(directory)) this.reservedBytes -= bytes;
      else this.deferred.set(directory, bytes);
    }
  }

  /** Stop accepting work without invalidating any still-leased output. */
  async dispose(): Promise<void> {
    this.disposed = true;
    const pending = [...this.entries.values()].filter((entry) => entry.working);
    for (const entry of pending) entry.abort.abort();
    await Promise.allSettled(pending.map((entry) => entry.promise));
    await Promise.all(this.cleanup);
    await this.retryDeferredCleanup();
  }
}
