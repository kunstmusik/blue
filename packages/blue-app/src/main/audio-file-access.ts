import * as fs from 'node:fs';
import * as path from 'node:path';
import { fileURLToPath } from 'node:url';
import { AudioClip, AudioFile, FrozenSoundObject, visitScoreGraph } from '@blue/data';
import { isAudioFilePlayerSourcePath } from '../shared/audio-player-formats';
import { isCsoundAudioSourcePath } from '../shared/file-manager';
import { hasRecognizedAudioHeader, readAudioFileMetadataHeader } from './audio-file-metadata';
import { listFileManagerDirectory } from './file-manager-service';
import { canonicalProjectPathIdentity } from './project-path';
import type { ProjectSessionSnapshot } from './project-session';
import { clipMediaBasePath, forEachOwnedClipMedia } from './clip-media-paths';

export function resolveAudioPath(
  input: unknown,
  projectFile: string | null,
  platform = process.platform,
): string | null {
  if (typeof input !== 'string' || !input.trim() || input.includes('\0')) return null;
  if (/^file:/i.test(input)) {
    try {
      return fileURLToPath(input, { windows: platform === 'win32' });
    } catch {
      return null;
    }
  }
  const native = platform === 'win32' ? path.win32 : path.posix;
  return projectFile ? native.resolve(native.dirname(projectFile), input) : native.resolve(input);
}

function regularFile(nativePath: string | null): string | null {
  if (!nativePath) return null;
  try {
    const canonical = fs.realpathSync.native(nativePath);
    return fs.statSync(canonical).isFile() ? canonical : null;
  } catch {
    return null;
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

/** Player grants last for the app session. Score access follows the current document and path. */
export class AudioFileAccess {
  private readonly playerFiles = new Set<string>();
  private readonly listings = new WeakMap<object, Map<string, Map<string, string>>>();
  private scoreCache?: {
    sessionId: number;
    revision: number;
    filePath: string | null;
    paths: Set<string>;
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

  private scoreReferences(project: Readonly<ProjectSessionSnapshot>): Set<string> {
    const { sessionId, revision, filePath, data } = project;
    const cache = this.scoreCache;
    if (
      cache &&
      cache.sessionId === sessionId &&
      cache.revision === revision &&
      cache.filePath === filePath
    )
      return cache.paths;
    const paths = new Set<string>();
    if (data) {
      const authorizePath = (authored: string, base: string | null) => {
        const resolved = resolveAudioPath(authored, base);
        if (resolved) paths.add(canonicalProjectPathIdentity(resolved));
      };
      visitScoreGraph(data, (node) => {
        let authored: string;
        if (node instanceof AudioClip) authored = node.getAudioFile();
        else if (node instanceof AudioFile) authored = node.getSoundFileName();
        else if (node instanceof FrozenSoundObject) authored = node.getFrozenWaveFileName();
        else return;
        authorizePath(authored, filePath);
      });
      const base = clipMediaBasePath(project);
      forEachOwnedClipMedia(data, (file) => authorizePath(file, base));
    }
    this.scoreCache = { sessionId, revision, filePath, paths };
    return paths;
  }

  async readScoreBytes(file: unknown): Promise<ArrayBuffer | null> {
    const project = this.current();
    const native = resolveAudioPath(file, project.filePath);
    if (!native) return null;
    const current = regularFile(native);
    if (current && this.playerFiles.has(canonicalProjectPathIdentity(current)))
      return readBytes(current);
    const paths = this.scoreReferences(project);
    const anchored = resolveAudioPath(file, clipMediaBasePath(project));
    const canonical =
      current && paths.has(canonicalProjectPathIdentity(native))
        ? current
        : anchored && paths.has(canonicalProjectPathIdentity(anchored))
          ? regularFile(anchored)
          : null;
    if (!canonical) return null;
    const name = path.basename(canonical);
    // Historical assets can be extensionless. A recognized audio header also establishes their type.
    if (
      !isCsoundAudioSourcePath(name) &&
      !isAudioFilePlayerSourcePath(name) &&
      !(await hasRecognizedAudioHeader(canonical).catch(() => false))
    )
      return null;
    return readBytes(canonical);
  }

  async metadata(file: unknown) {
    const project = this.current();
    const native = resolveAudioPath(file, project.filePath);
    const canonical = regularFile(native);
    if (!native || !canonical) return null;
    // Track OS-drop previews need header metadata before a clip enters the project.
    if (
      !isCsoundAudioSourcePath(path.basename(canonical)) &&
      !this.playerFiles.has(canonicalProjectPathIdentity(canonical)) &&
      !this.scoreReferences(project).has(canonicalProjectPathIdentity(native))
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
