import { randomUUID } from 'node:crypto';
import {
  constants,
  copyFile,
  link,
  mkdtemp,
  readdir,
  realpath,
  rename,
  rm,
  stat,
  statfs,
  writeFile,
} from 'node:fs/promises';
import { freemem, tmpdir } from 'node:os';
import { isAbsolute, join, sep } from 'node:path';
import {
  AUDIO_CLIP_STRETCH_ORC,
  AUDIO_CLIP_STRETCH_REVISION,
  audioClipChannelModeToNumber,
  dbToLinearGain,
  getAudioClipStretchBounds,
  isSyncedAudioClipMode,
  type AudioClipChannelMode,
  type AudioClipSpeedMode,
} from '@blue/data';
import type {
  CsoundExecutionResult,
  CsoundPerformanceExecutionRequest,
} from '../shared/csound-runtime';
import { fingerprintAudioFileExcerpt, readAudioFileMetadataHeader } from './audio-file-metadata';
import { needsWindowsReaderSpelling, STOCK_CSOUND_FILENAME_LIMIT } from './csound-windows-filename';

const prefix = 'blue-audio-clip-stretch-';
const maxPrivateBytes = 512 * 1024 * 1024;
const wavOverhead = 4096;
const preparedWavVersion = 1;
const maxWavByteRate = 0xffff_ffff;
const maxCsoundBlockFrames = 0x7fffffff;
const localSource = 'source.wav';
const sourceChanged = 'The recording changed during preparation. Launch it again.';

export interface ClipStretchPreparationRequest {
  sourcePath: string;
  sourceInSeconds: number;
  sourceOutSeconds: number;
  sourceSampleRate: number;
  sourceFrames: number;
  channels: 1 | 2;
  sourceBpm?: number;
  targetBpm: number;
  /** Positive whole-number WAV sample rate in Hz. The byte rate must fit a 32-bit WAV header field. */
  outputSampleRate: number;
  /** Project control block size in frames, used to match the disk renderer's excerpt end. */
  outputKsmps: number;
  /** Shared playback requests native double output. Standalone preparation defaults to float32. */
  outputPrecision?: 'float32' | 'float64';
  clipName: string;
  mode?: AudioClipSpeedMode;
  /** Preserve the entire native traversal for diskin2's legacy offset, loop and EOF. */
  fullFile?: boolean;
  gainDb?: number;
  transposeSemitones?: number;
  detuneCents?: number;
  reverse?: boolean;
  invertPolarity?: boolean;
  channelMode?: AudioClipChannelMode;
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
  readonly path: string;
  readonly size: bigint;
  readonly identity: string;
  readonly statIdentity: string;
  readonly digest: string;
  readonly bytes: Uint8Array | null;
  readonly input: ReturnType<typeof getAudioClipStretchBounds>;
  readonly outputFrames: number;
  readonly outputBytes: number;
  readonly outputBits: 32 | 64;
}

type Material = Omit<ClipStretchLease, 'release'>;

interface Preparation {
  refs: number;
  readonly abort: AbortController;
  readonly promise: Promise<Material>;
  bytes: number;
  readonly sourceBytes: number;
  working: boolean;
  directory?: string;
}

async function sourceFacts(path: string) {
  const facts = await stat(path, { bigint: true });
  if (!facts.isFile()) throw new Error('Select a verified mono or stereo recording.');
  return {
    // Creating a private hard link can change ctime without changing the audio.
    statIdentity: [facts.dev, facts.ino, facts.size, facts.mtimeNs].join(':'),
    size: facts.size,
  };
}

async function sourceRevision(path: string, input: VerifiedRequest['input'], signal?: AbortSignal) {
  const before = await sourceFacts(path);
  const fingerprint = await fingerprintAudioFileExcerpt(
    path,
    input.sourceInFrame,
    input.sourceOutFrame,
    signal,
  );
  if (!fingerprint || (await sourceFacts(path)).statIdentity !== before.statIdentity)
    throw new Error(sourceChanged);
  return { ...before, ...fingerprint, identity: `${before.statIdentity}:${fingerprint.digest}` };
}

async function verify(
  request: ClipStretchPreparationRequest,
  signal?: AbortSignal,
): Promise<VerifiedRequest> {
  const mode = request.mode ?? 'sync';
  const synced = isSyncedAudioClipMode(mode);
  const precision = request.outputPrecision === undefined ? 'float32' : request.outputPrecision;
  if (precision !== 'float32' && precision !== 'float64') {
    throw new Error('Select float32 or float64 for the private audio file.');
  }
  if (
    !isAbsolute(request.sourcePath) ||
    (synced && (!Number.isFinite(request.sourceBpm) || (request.sourceBpm ?? 0) <= 0)) ||
    !Number.isFinite(request.targetBpm) ||
    request.targetBpm <= 0
  ) {
    throw new Error('Set valid source and project tempos and select a verified recording.');
  }
  const outputSampleRate = request.outputSampleRate;
  if (!Number.isSafeInteger(outputSampleRate) || outputSampleRate <= 0) {
    throw new Error('Set the project sample rate to a positive whole number of Hz.');
  }
  if (
    !Number.isInteger(request.outputKsmps) ||
    request.outputKsmps < 1 ||
    request.outputKsmps > maxCsoundBlockFrames
  ) {
    throw new Error('Set the project ksmps to a valid positive integer.');
  }
  const input = getAudioClipStretchBounds(request);
  const durationSeconds = synced
    ? (request.sourceOutSeconds - request.sourceInSeconds) *
      (request.sourceBpm! / request.targetBpm)
    : request.sourceOutSeconds - request.sourceInSeconds;
  const outputFrames = Math.round(durationSeconds * outputSampleRate);
  const outputChannels = request.channels;
  const outputBits = precision === 'float64' ? 64 : 32;
  const bytesPerFrame = outputChannels * (outputBits / 8);
  if (outputSampleRate * bytesPerFrame > maxWavByteRate) {
    throw new Error('The project sample rate is too high for the prepared WAV file.');
  }
  const outputBytes = outputFrames * bytesPerFrame + wavOverhead;
  if (!Number.isSafeInteger(outputFrames) || outputFrames < 1 || outputBytes > maxPrivateBytes) {
    throw new Error('Select a shorter excerpt that fits in the private audio cache.');
  }
  const path = await realpath(request.sourcePath);
  const embeddedPath = sep === '\\' ? path.replaceAll('\\', '/') : path;
  const revision = await sourceRevision(path, input, signal);
  if (
    revision.metadata.sampleRate !== request.sourceSampleRate ||
    revision.metadata.channels !== request.channels ||
    revision.metadata.frameCount !== request.sourceFrames
  )
    throw new Error(sourceChanged);
  // The Blue Engine worker uses UTF-8 as its active code page on Windows.
  const bytes = new TextEncoder().encode(embeddedPath);
  if (
    embeddedPath.includes('\\') ||
    embeddedPath.includes('\0') ||
    new TextDecoder().decode(bytes) !== embeddedPath
  ) {
    throw new Error('Relink the recording to a path Csound can open.');
  }
  return {
    ...revision,
    path,
    bytes:
      bytes.length > STOCK_CSOUND_FILENAME_LIMIT ||
      (sep === '\\' && needsWindowsReaderSpelling(embeddedPath, STOCK_CSOUND_FILENAME_LIMIT))
        ? null
        : bytes,
    input,
    outputFrames,
    outputBytes,
    outputBits,
  };
}

async function checkPreparedOutput(
  filePath: string,
  request: ClipStretchPreparationRequest,
  source: VerifiedRequest,
): Promise<void> {
  const metadata = await readAudioFileMetadataHeader(filePath, true);
  if (
    metadata?.format !== 'WAV' ||
    metadata.encodingType !== 'IEEE_FLOAT' ||
    metadata.bitsPerSample !== source.outputBits ||
    metadata.channels !== request.channels ||
    metadata.sampleRate !== request.outputSampleRate ||
    metadata.frameCount !== source.outputFrames ||
    metadata.byteLength > source.outputBytes
  ) {
    throw new Error(
      `Csound did not produce the complete expected float${source.outputBits} audio file.`,
    );
  }
}

function workerCsd(
  request: ClipStretchPreparationRequest,
  source: VerifiedRequest,
  bytes: Uint8Array,
): string {
  const seconds = request.fullFile
    ? (source.input.sourceOutFrame - source.input.sourceInFrame) / request.sourceSampleRate
    : source.outputFrames / request.outputSampleRate;
  const edgeSeconds = request.fullFile ? 0 : request.outputKsmps / request.outputSampleRate;
  const mode = request.mode ?? 'sync';
  const transpose = request.transposeSemitones ?? 0;
  const detune = request.detuneCents ?? 0;
  const pitchRatio = mode === 'repitch' ? 1 : 2 ** ((transpose + detune / 100) / 12);
  const reverse = request.reverse ? 1 : 0;
  const gainLinear = dbToLinearGain(request.gainDb ?? 0);
  const invert = request.invertPolarity ? 1 : 0;
  const channelCode = audioClipChannelModeToNumber(request.channelMode ?? 'stereo');
  const useRepitchOpcode = mode === 'repitch' || (mode === 'original' && pitchRatio === 1);
  const readerCall = useRepitchOpcode
    ? `aL, aR BlueAudioClipRepitchRead giTable, ${source.input.sourceInFrame}, ${source.input.sourceOutFrame}, ${request.sourceSampleRate}, ${request.channels}, ${seconds}, 0, ${edgeSeconds}, ${reverse}`
    : `aL, aR BlueAudioClipRead giTable, ${source.input.sourceInFrame}, ${source.input.sourceOutFrame}, ${request.sourceSampleRate}, ${request.channels}, ${seconds}, 0, ${edgeSeconds}, ${pitchRatio}, ${reverse}`;
  return `<CsoundSynthesizer>
<CsInstruments>
sr = ${request.outputSampleRate}
ksmps = 1
nchnls = ${request.channels}
0dbfs = 1
${AUDIO_CLIP_STRETCH_ORC}
; Decode filename bytes at initialization so an original path cannot become Csound source.
giSourceBytes[] fillarray ${bytes.join(',')}
gSSource init ""
giByteIndex = 0
while giByteIndex < lenarray(giSourceBytes) do
    gSByte sprintf "%c", giSourceBytes[giByteIndex]
    gSSource strcat gSSource, gSByte
    giByteIndex += 1
od
giTable BlueAudioClipTable gSSource, ${source.input.sourceInFrame}, ${source.input.sourceOutFrame}, ${request.sourceSampleRate}, ${request.channels}
instr 1
    ${readerCall}
    aOutL, aOutR BlueAudioClipCondition aL, aR, ${request.channels}, ${channelCode}, ${gainLinear}, ${invert}
    ${request.channels === 1 ? 'out aOutL' : 'outs aOutL, aOutR'}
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
    this.recovery ??= recoverAbandonedJobs(tmpdir()).catch((error: unknown) => {
      this.recovery = undefined;
      throw error;
    });
    await this.recovery;
    await this.retryDeferredCleanup();
    const source = await verify(request, signal);
    this.checkActive(signal);
    const key = JSON.stringify([
      AUDIO_CLIP_STRETCH_REVISION,
      preparedWavVersion,
      source.outputBits,
      source.identity,
      source.input.sourceInFrame,
      source.input.sourceOutFrame,
      request.channels,
      request.sourceSampleRate,
      request.mode ?? 'sync',
      request.fullFile ?? false,
      request.sourceBpm ?? null,
      request.targetBpm,
      request.outputSampleRate,
      request.fullFile ? 0 : request.outputKsmps,
      source.outputFrames,
      request.gainDb ?? 0,
      request.transposeSemitones ?? 0,
      request.detuneCents ?? 0,
      request.reverse ?? false,
      request.invertPolarity ?? false,
      request.channelMode ?? 'stereo',
    ]);
    let entry = this.entries.get(key);
    const reuse = entry !== undefined;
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
      if (reuse) {
        try {
          await checkPreparedOutput(material.path, request, source);
        } catch (error) {
          if (this.entries.get(key) === retained) this.entries.delete(key);
          throw error;
        }
      }
      if (
        (await sourceFacts(await realpath(request.sourcePath))).statIdentity !== source.statIdentity
      )
        throw new Error(sourceChanged);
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

  private async stageSource(
    source: VerifiedRequest,
    path: string,
    entry: Preparation,
  ): Promise<number> {
    try {
      await link(source.path, path);
      return 0;
    } catch {
      // Hard links can be unavailable across volumes or on network and removable storage.
    }
    const disk = await statfs(tmpdir(), { bigint: true });
    const required = BigInt(this.reservedBytes) + source.size;
    if (required > BigInt(maxPrivateBytes) || required > disk.bavail * disk.bsize) {
      throw new Error('Relink the recording to a path Csound can open without a private copy.');
    }
    const copiedBytes = Number(source.size);
    this.reservedBytes += copiedBytes;
    entry.bytes += copiedBytes;
    await copyFile(source.path, path, constants.COPYFILE_EXCL);
    return copiedBytes;
  }

  private async prepareMaterial(
    request: ClipStretchPreparationRequest,
    source: VerifiedRequest,
    entry: Preparation,
  ): Promise<Material> {
    const signal = entry.abort.signal;
    signal.throwIfAborted();
    const disk = await statfs(tmpdir(), { bigint: true });
    if (disk.bavail * disk.bsize < BigInt(this.reservedBytes)) {
      throw new Error('Free space in the temporary directory or select a shorter excerpt.');
    }
    entry.directory = await mkdtemp(join(tmpdir(), `${prefix}${process.pid}-`));
    const csd = join(entry.directory, 'prepare.csd');
    const partial = join(entry.directory, 'preparing.wav');
    const ready = join(entry.directory, 'ready.wav');
    const aliasPath = join(entry.directory, localSource);
    let bytes = source.bytes;
    const staged = bytes === null;
    let copiedBytes = 0;
    if (!bytes) {
      copiedBytes = await this.stageSource(source, aliasPath, entry);
      const copied = await fingerprintAudioFileExcerpt(
        aliasPath,
        source.input.sourceInFrame,
        source.input.sourceOutFrame,
        signal,
      );
      if (
        copied?.digest !== source.digest ||
        (await sourceFacts(await realpath(request.sourcePath))).statIdentity !== source.statIdentity
      )
        throw new Error(sourceChanged);
      bytes = new TextEncoder().encode(`./${localSource}`);
    }
    await writeFile(csd, workerCsd(request, source, bytes), { flag: 'wx' });
    signal.throwIfAborted();
    const result = await this.options.executeCsound(
      {
        kind: 'performance',
        operationId: `clip-stretch-${randomUUID()}`,
        args: [
          '-d',
          '-m0',
          ...(source.outputBits === 64 ? ['--format=wav:double'] : ['-W', '-f']),
          '-o',
          './preparing.wav',
          './prepare.csd',
        ],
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
    await checkPreparedOutput(partial, request, source);
    signal.throwIfAborted();
    if (staged) {
      await rm(aliasPath);
      this.reservedBytes -= copiedBytes;
      entry.bytes -= copiedBytes;
    }
    const released = await sourceRevision(await realpath(request.sourcePath), source.input, signal);
    if (released.identity !== source.identity) throw new Error(sourceChanged);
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
