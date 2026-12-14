import { createHash } from 'node:crypto';
import * as fs from 'node:fs';
import * as path from 'node:path';
import {
  AudioClip,
  AudioFile,
  FrozenSoundObject,
  visitScoreGraph,
  type AudioClipChannelMode,
  type AudioFileMetadata,
} from '@blue/data';
import {
  isAudioFilePlayerSourcePath,
  type ProjectAudioOwner,
} from '../shared/audio-player-formats';
import { isCsoundAudioSourcePath } from '../shared/file-manager';
import {
  hasRecognizedAudioHeader,
  measureAudioExcerptPeak,
  readAudioFileMetadataBytes,
  readAudioFileMetadataHeader,
} from './audio-file-metadata';
import { resolveAudioPath, resolveOwnedAudioPath } from './audio-path';
import { listFileManagerDirectory } from './file-manager-service';
import { canonicalProjectPathIdentity } from './project-path';
import type { ProjectSessionSnapshot } from './project-session';
import { clipMediaBasePath, forEachOwnedClipMedia } from './clip-media-paths';

function regularFile(nativePath: string | null): string | null {
  if (!nativePath) return null;
  try {
    const canonical = fs.realpathSync.native(nativePath);
    return fs.statSync(canonical).isFile() ? canonical : null;
  } catch {
    return null;
  }
}

function projectMediaIdentity(
  canonical: string,
  details: fs.BigIntStats,
  metadata: AudioFileMetadata,
  witness: readonly Uint8Array[],
): string {
  return createHash('sha256')
    .update(
      [
        canonicalProjectPathIdentity(canonical),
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
}

const witnessBytes = 4096;

// A waveform lookup reads metadata and at most two small windows, never the full recording.
function witnessRanges(size: number): Array<{ offset: number; length: number }> {
  const head = Math.min(size, witnessBytes);
  const tail = Math.min(size - head, witnessBytes);
  return tail
    ? [
        { offset: 0, length: head },
        { offset: size - tail, length: tail },
      ]
    : [{ offset: 0, length: head }];
}

async function observeProjectMedia(canonical: string) {
  const details = await fs.promises.stat(canonical, { bigint: true }).catch(() => null);
  if (!details?.isFile()) return null;
  const metadata = await readAudioFileMetadataHeader(canonical).catch(() => null);
  if (!metadata || BigInt(metadata.byteLength) !== details.size) return null;
  try {
    const file = await fs.promises.open(canonical, 'r');
    try {
      const witness = [];
      for (const { offset, length } of witnessRanges(metadata.byteLength)) {
        const bytes = Buffer.alloc(length);
        const { bytesRead } = await file.read(bytes, 0, length, offset);
        if (bytesRead !== length) return null;
        witness.push(bytes);
      }
      return {
        metadata,
        details,
        identity: projectMediaIdentity(canonical, details, metadata, witness),
      };
    } finally {
      await file.close();
    }
  } catch {
    return null;
  }
}

function matchesProjectMediaBytes(
  canonical: string,
  observation: NonNullable<Awaited<ReturnType<typeof observeProjectMedia>>>,
  bytes: ArrayBuffer,
): boolean {
  if (BigInt(bytes.byteLength) !== observation.details.size) return false;
  const view = new Uint8Array(bytes);
  try {
    const metadata = readAudioFileMetadataBytes(view);
    if (!metadata) return false;
    const witness = witnessRanges(bytes.byteLength).map(({ offset, length }) =>
      view.subarray(offset, offset + length),
    );
    return (
      projectMediaIdentity(canonical, observation.details, metadata, witness) ===
      observation.identity
    );
  } catch {
    return false;
  }
}

async function readBytes(canonical: string | null): Promise<ArrayBuffer | null> {
  if (!canonical) return null;
  try {
    const bytes = await fs.promises.readFile(canonical);
    return bytes.buffer.slice(bytes.byteOffset, bytes.byteOffset + bytes.byteLength) as ArrayBuffer;
  } catch {
    return null;
  }
}

/** Player grants last for the app session. Project references follow their owning document paths. */
export class AudioFileAccess {
  private readonly playerFiles = new Set<string>();
  private readonly listings = new WeakMap<object, Map<string, Map<string, string>>>();
  private referenceCache?: {
    sessionId: number;
    revision: number;
    filePath: string | null;
    clipBase: string | null;
    paths: Record<ProjectAudioOwner, Set<string>>;
  };

  constructor(private readonly current: () => Readonly<ProjectSessionSnapshot>) {}

  /** Called only for a native dialog selection or a completed main-owned render. */
  authorizeSelectedFile(file: string): boolean {
    const canonical = regularFile(file);
    if (!canonical) return false;
    this.playerFiles.add(canonicalProjectPathIdentity(canonical));
    return true;
  }

  async listDirectory(sender: object, request: { path: string }) {
    const result = await listFileManagerDirectory(request);
    const directory = result.status === 'ok' ? result.snapshot.directoryPath : result.directoryPath;
    const key = canonicalProjectPathIdentity(directory);
    let listings = this.listings.get(sender);
    if (result.status === 'error') {
      listings?.delete(key);
      return result;
    }
    if (!listings) {
      listings = new Map();
      this.listings.set(sender, listings);
    }
    const entries = new Map<string, string>();
    for (const child of result.snapshot.children) {
      if (
        child.kind === 'file' &&
        (isAudioFilePlayerSourcePath(child.name) || isCsoundAudioSourcePath(child.name))
      ) {
        entries.set(
          canonicalProjectPathIdentity(child.path),
          canonicalProjectPathIdentity(child.id),
        );
      }
    }
    listings.set(key, entries);
    return result;
  }

  private resolveListedFile(sender: object, file: string): string | null {
    if (!path.isAbsolute(file)) return null;
    const expected = this.listings
      .get(sender)
      ?.get(canonicalProjectPathIdentity(path.dirname(file)))
      ?.get(canonicalProjectPathIdentity(file));
    if (!expected) return null;
    const canonical = regularFile(file);
    return canonical && canonicalProjectPathIdentity(canonical) === expected ? canonical : null;
  }

  authorizeListedCsoundFile(sender: object, file: string): boolean {
    return isCsoundAudioSourcePath(file) && this.resolveListedFile(sender, file) !== null;
  }

  async authorizeListedFile(sender: object, file: unknown): Promise<boolean> {
    if (typeof file !== 'string' || !isAudioFilePlayerSourcePath(file)) return false;
    const canonical = this.resolveListedFile(sender, file);
    if (
      !canonical ||
      (!isAudioFilePlayerSourcePath(path.basename(canonical)) &&
        !(await hasRecognizedAudioHeader(canonical).catch(() => false)))
    )
      return false;
    this.playerFiles.add(canonicalProjectPathIdentity(canonical));
    return true;
  }

  resolvePlayerFile(file: unknown): string | null {
    const canonical = regularFile(resolveAudioPath(file, this.current().filePath));
    return canonical && this.playerFiles.has(canonicalProjectPathIdentity(canonical))
      ? canonical
      : null;
  }

  readPlayerBytes(file: unknown): Promise<ArrayBuffer | null> {
    return readBytes(this.resolvePlayerFile(file));
  }

  private projectReferences(project: Readonly<ProjectSessionSnapshot>) {
    const { sessionId, revision, filePath, data } = project;
    const clipBase = clipMediaBasePath(project);
    const cache = this.referenceCache;
    if (
      cache &&
      cache.sessionId === sessionId &&
      cache.revision === revision &&
      cache.filePath === filePath &&
      cache.clipBase === clipBase
    )
      return cache.paths;
    const paths = { score: new Set<string>(), clip: new Set<string>() };
    if (data) {
      const authorizePath = (authored: string, owner: ProjectAudioOwner) => {
        const resolved = resolveOwnedAudioPath(authored, owner === 'clip' ? clipBase : filePath);
        if (resolved) paths[owner].add(resolved);
      };
      visitScoreGraph(data, (node) => {
        let authored: string;
        if (node instanceof AudioClip) authored = node.getAudioFile();
        else if (node instanceof AudioFile) authored = node.getSoundFileName();
        else if (node instanceof FrozenSoundObject) authored = node.getFrozenWaveFileName();
        else return;
        authorizePath(authored, 'score');
      });
      forEachOwnedClipMedia(data, (file) => authorizePath(file, 'clip'));
    }
    this.referenceCache = { sessionId, revision, filePath, clipBase, paths };
    return paths;
  }

  private referencedFile(
    file: unknown,
    project: Readonly<ProjectSessionSnapshot>,
    owner: ProjectAudioOwner,
  ): string | null {
    const base = owner === 'clip' ? clipMediaBasePath(project) : project.filePath;
    const native = resolveOwnedAudioPath(file, base);
    if (!native) return null;
    const references = this.projectReferences(project)[owner];
    const canonical = regularFile(native);
    if (!canonical || references.has(native)) return canonical;
    const identity = canonicalProjectPathIdentity(canonical);
    for (const reference of references) {
      const target = regularFile(reference);
      if (target && canonicalProjectPathIdentity(target) === identity) return canonical;
    }
    return null;
  }

  async readScoreBytes(
    file: unknown,
    owner?: unknown,
    expectedIdentity?: unknown,
  ): Promise<ArrayBuffer | null> {
    if (
      expectedIdentity !== undefined &&
      (typeof expectedIdentity !== 'string' || !/^[a-f0-9]{64}$/.test(expectedIdentity))
    )
      return null;
    if (owner !== undefined && owner !== 'score' && owner !== 'clip') return null;
    const project = this.current();
    if (owner === undefined && expectedIdentity === undefined) {
      const selected = regularFile(resolveAudioPath(file, project.filePath));
      if (selected && this.playerFiles.has(canonicalProjectPathIdentity(selected)))
        return readBytes(selected);
    }
    const resolve = (snapshot: Readonly<ProjectSessionSnapshot>) =>
      owner === undefined
        ? (this.referencedFile(file, snapshot, 'score') ??
          this.referencedFile(file, snapshot, 'clip'))
        : this.referencedFile(file, snapshot, owner);
    const canonical = resolve(project);
    if (!canonical) return null;
    const name = path.basename(canonical);
    // Historical assets can be extensionless. A recognized audio header also establishes their type.
    if (
      !isCsoundAudioSourcePath(name) &&
      !isAudioFilePlayerSourcePath(name) &&
      !(await hasRecognizedAudioHeader(canonical).catch(() => false))
    )
      return null;
    const before = expectedIdentity === undefined ? null : await observeProjectMedia(canonical);
    if (expectedIdentity !== undefined && before?.identity !== expectedIdentity) return null;
    const bytes = await readBytes(canonical);
    if (!bytes) return null;
    if (
      before &&
      (!matchesProjectMediaBytes(canonical, before, bytes) ||
        (await observeProjectMedia(canonical))?.identity !== before.identity)
    )
      return null;
    const current = this.current();
    if (project.sessionId !== current.sessionId || resolve(current) !== canonical) return null;
    return bytes;
  }

  async metadata(
    file: unknown,
    owner?: unknown,
  ): Promise<(AudioFileMetadata & { mediaIdentity?: string }) | null> {
    if (owner !== undefined && owner !== 'score' && owner !== 'clip') return null;
    const project = this.current();
    if (owner !== undefined) {
      const referenced = this.referencedFile(file, project, owner);
      if (!referenced) return null;
      const before = await observeProjectMedia(referenced);
      if (!before) return null;
      const after = await observeProjectMedia(referenced);
      const latest = this.current();
      if (
        before.identity !== after?.identity ||
        project.sessionId !== latest.sessionId ||
        this.referencedFile(file, latest, owner) !== referenced
      )
        return null;
      return { ...before.metadata, mediaIdentity: before.identity };
    }
    const native = resolveAudioPath(file, project.filePath);
    const canonical = regularFile(native);
    if (!native || !canonical) return null;
    // Track OS-drop previews need header metadata before a clip enters the project.
    if (
      !isCsoundAudioSourcePath(path.basename(canonical)) &&
      !this.playerFiles.has(canonicalProjectPathIdentity(canonical)) &&
      !this.referencedFile(native, project, 'score') &&
      !this.referencedFile(native, project, 'clip')
    )
      return null;
    return readAudioFileMetadataHeader(canonical).catch(() => null);
  }

  async measureExcerptPeak(
    file: string,
    owner: ProjectAudioOwner,
    start: number,
    end: number | undefined,
    channelMode: AudioClipChannelMode,
    isCurrent: () => boolean,
  ): Promise<number | null> {
    const project = this.current();
    const canonical = this.referencedFile(file, project, owner);
    if (!canonical || !isCurrent()) return null;
    const before = await observeProjectMedia(canonical);
    if (!before || !isCurrent()) return null;
    const peak = await measureAudioExcerptPeak(canonical, start, end, channelMode, isCurrent).catch(
      () => null,
    );
    if (peak === null || !isCurrent()) return null;
    const after = await observeProjectMedia(canonical);
    const latest = this.current();
    if (
      !isCurrent() ||
      before.identity !== after?.identity ||
      project.sessionId !== latest.sessionId ||
      this.referencedFile(file, latest, owner) !== canonical
    )
      return null;
    return peak;
  }

  async playerStat(file: unknown) {
    const canonical = this.resolvePlayerFile(file);
    if (!canonical) return null;
    const stat = await fs.promises.stat(canonical).catch(() => null);
    return stat?.isFile() ? { size: stat.size, mtime: stat.mtimeMs } : null;
  }
}
