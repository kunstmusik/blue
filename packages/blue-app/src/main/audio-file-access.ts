import { createHash } from 'node:crypto';
import * as fs from 'node:fs';
import * as path from 'node:path';
import {
  AudioClip,
  AudioFile,
  FrozenSoundObject,
  visitScoreGraph,
  type AudioFileMetadata,
} from '@blue/data';
import {
  isAudioFilePlayerSourcePath,
  type ProjectAudioOwner,
} from '../shared/audio-player-formats';
import { isCsoundAudioSourcePath } from '../shared/file-manager';
import { hasRecognizedAudioHeader, readAudioFileMetadataHeader } from './audio-file-metadata';
import { resolveAudioPath } from './audio-path';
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

async function projectMediaIdentity(canonical: string): Promise<string | null> {
  const details = await fs.promises.stat(canonical, { bigint: true }).catch(() => null);
  if (!details?.isFile()) return null;
  return createHash('sha256')
    .update(
      [
        canonicalProjectPathIdentity(canonical),
        details.dev,
        details.ino,
        details.size,
        details.mtimeNs,
        details.ctimeNs,
      ].join('\0'),
    )
    .digest('hex');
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
      if (child.kind === 'file' && isAudioFilePlayerSourcePath(child.name)) {
        entries.set(
          canonicalProjectPathIdentity(child.path),
          canonicalProjectPathIdentity(child.id),
        );
      }
    }
    listings.set(key, entries);
    return result;
  }

  async authorizeListedFile(sender: object, file: unknown): Promise<boolean> {
    if (typeof file !== 'string' || !path.isAbsolute(file)) return false;
    const expected = this.listings
      .get(sender)
      ?.get(canonicalProjectPathIdentity(path.dirname(file)))
      ?.get(canonicalProjectPathIdentity(file));
    if (!expected) return false;
    const canonical = regularFile(file);
    if (
      !canonical ||
      canonicalProjectPathIdentity(canonical) !== expected ||
      (!isAudioFilePlayerSourcePath(path.basename(canonical)) &&
        !(await hasRecognizedAudioHeader(canonical).catch(() => false)))
    )
      return false;
    this.playerFiles.add(expected);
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
        const resolved = resolveAudioPath(authored, owner === 'clip' ? clipBase : filePath);
        if (resolved) paths[owner].add(canonicalProjectPathIdentity(resolved));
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
    const native = resolveAudioPath(file, base);
    return native &&
      this.projectReferences(project)[owner].has(canonicalProjectPathIdentity(native))
      ? regularFile(native)
      : null;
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
    if (owner === undefined) {
      const selected = regularFile(resolveAudioPath(file, project.filePath));
      if (selected && this.playerFiles.has(canonicalProjectPathIdentity(selected)))
        return readBytes(selected);
    }
    const canonical =
      owner === undefined
        ? (this.referencedFile(file, project, 'score') ??
          this.referencedFile(file, project, 'clip'))
        : this.referencedFile(file, project, owner);
    if (!canonical) return null;
    const name = path.basename(canonical);
    // Historical assets can be extensionless. A recognized audio header also establishes their type.
    if (
      !isCsoundAudioSourcePath(name) &&
      !isAudioFilePlayerSourcePath(name) &&
      !(await hasRecognizedAudioHeader(canonical).catch(() => false))
    )
      return null;
    if (
      expectedIdentity !== undefined &&
      (await projectMediaIdentity(canonical)) !== expectedIdentity
    )
      return null;
    const bytes = await readBytes(canonical);
    if (
      expectedIdentity !== undefined &&
      (await projectMediaIdentity(canonical)) !== expectedIdentity
    )
      return null;
    const current = this.current();
    if (
      owner !== undefined &&
      (project.sessionId !== current.sessionId ||
        this.referencedFile(file, current, owner) !== canonical)
    )
      return null;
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
      const before = await projectMediaIdentity(referenced);
      const metadata = await readAudioFileMetadataHeader(referenced).catch(() => null);
      const after = await projectMediaIdentity(referenced);
      const latest = this.current();
      if (
        !metadata ||
        !before ||
        before !== after ||
        project.sessionId !== latest.sessionId ||
        this.referencedFile(file, latest, owner) !== referenced
      )
        return null;
      return { ...metadata, mediaIdentity: before };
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

  async playerStat(file: unknown) {
    const canonical = this.resolvePlayerFile(file);
    if (!canonical) return null;
    const stat = await fs.promises.stat(canonical).catch(() => null);
    return stat?.isFile() ? { size: stat.size, mtime: stat.mtimeMs } : null;
  }
}
