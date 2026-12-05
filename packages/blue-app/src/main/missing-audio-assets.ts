/**
 * Missing Audio Asset service (Electron main process).
 *
 * Mirrors Java Blue's AudioFile dependency check on project open:
 *   - OpenProjectAction.checkDependencies / checkAudioFiles / reconcileAudioFiles
 *   - BlueSystem.findFile / BlueSystem.getRelativePath
 *
 * Filesystem probing and AudioFile mutation live here so that @blue/data stays
 * free of Node built-ins. All functions are pure with respect to injected
 * dependencies (project directory, SFDIR) to keep them unit-testable.
 */
import * as fs from 'fs';
import * as path from 'path';
import { AudioFile, PolyObject, type BlueData } from '@blue/data';
import { joinPosixAudioPath, resolveAudioPath } from './audio-path';
import {
  clipMediaBasePath,
  forEachOwnedClipMedia,
  relocateClipMediaPath,
} from './clip-media-paths';
import type { ProjectSessionSnapshot } from './project-session';
import type { Score, SoundObject } from '@blue/data';
import type {
  MissingAudioAssetReplacement,
  MissingAudioAssetsSession,
} from '../shared/missing-audio-assets';

type AudioRelinkRoot = 'score' | 'clips';

interface MissingAudioReference {
  originalPath: string;
  owners: Set<AudioRelinkRoot>;
}

export interface ActiveMissingAudioSession extends Omit<MissingAudioAssetsSession, 'missingFiles'> {
  missingFiles: MissingAudioReference[];
}

export interface MissingAudioResolutionContext {
  /** Current project directory, or null when unavailable (e.g. unsaved project). */
  projectDirectory: string | null;
  /** SFDIR-equivalent search directory for separator-less file names. */
  sfDir: string | null;
}

export interface MissingAudioFileProbe {
  /** Returns true when a regular file exists at the given path. */
  isFile: (filePath: string) => boolean;
}

/**
 * Default filesystem probe using Node fs. Java's findFile checks both
 * existence and isFile(); we mirror that with statSync.
 */
export const defaultFileProbe: MissingAudioFileProbe = {
  isFile(filePath: string): boolean {
    try {
      return fs.statSync(filePath).isFile();
    } catch {
      return false;
    }
  },
};

/**
 * File URLs are probed at their decoded native path. Other references use
 * Java BlueSystem.findFile lookup order.
 *
 * Order:
 *   1. projectDirectory + separator + path (when projectDirectory available)
 *   2. path as-is (absolute or cwd-relative)
 *   3. sfDir + separator + path, only when path contains no separator
 */
export function findAudioFile(
  originalPath: string,
  context: MissingAudioResolutionContext,
  probe: MissingAudioFileProbe = defaultFileProbe,
): string | null {
  if (/^file:/i.test(originalPath)) {
    const native = resolveAudioPath(originalPath, null);
    return native && probe.isFile(native) ? native : null;
  }
  return findAudioInSearchPath(originalPath, context, probe, path.join, path.sep);
}

function findAudioInSearchPath(
  originalPath: string,
  context: MissingAudioResolutionContext,
  probe: MissingAudioFileProbe,
  join: (directory: string, name: string) => string,
  separator: string,
): string | null {
  const { projectDirectory, sfDir } = context;

  if (projectDirectory) {
    const candidate = join(projectDirectory, originalPath);
    if (probe.isFile(candidate)) {
      return candidate;
    }
  }

  if (probe.isFile(originalPath)) {
    return originalPath;
  }

  if (!originalPath.includes(separator) && sfDir) {
    const candidate = join(sfDir, originalPath);
    if (probe.isFile(candidate)) {
      return candidate;
    }
  }

  return null;
}

/** Absolute clip references identify one native file. Relative clips use the project's search order. */
export function findClipAudioFile(
  file: string,
  context: MissingAudioResolutionContext,
  probe: MissingAudioFileProbe = defaultFileProbe,
  native: typeof path.posix = path,
): string | null {
  if (/^file:/i.test(file)) {
    const candidate = resolveAudioPath(file, null, native.sep === '\\' ? 'win32' : 'linux');
    return candidate && probe.isFile(candidate) ? candidate : null;
  }
  if (!native.isAbsolute(file))
    return findAudioInSearchPath(
      file,
      context,
      probe,
      native.sep === '/' ? joinPosixAudioPath : native.join,
      native.sep,
    );
  const driveRooted = native.sep === '\\' && native.parse(file).root.length === 1;
  const candidate = driveRooted ? native.resolve(context.projectDirectory ?? '.', file) : file;
  return probe.isFile(candidate) ? candidate : null;
}

/**
 * Walk every PolyObject layer group (root and nested) and invoke the visitor
 * for each AudioFile sound object encountered. Mirrors Java's recursive
 * checkAudioFiles/reconcileAudioFiles traversal which iterates
 * pObj.getSoundObjects(true) and recurses into nested PolyObjects.
 */
export function forEachAudioFile(score: Score, visitor: (audioFile: AudioFile) => void): void {
  for (const layerGroup of score) {
    if (!(layerGroup instanceof PolyObject)) {
      continue;
    }
    walkPolyObject(layerGroup, visitor);
  }
}

function walkPolyObject(polyObject: PolyObject, visitor: (audioFile: AudioFile) => void): void {
  for (const soundObject of iterateSoundObjects(polyObject)) {
    if (soundObject instanceof AudioFile) {
      visitor(soundObject);
    } else if (soundObject instanceof PolyObject) {
      walkPolyObject(soundObject, visitor);
    }
  }
}

/**
 * Flatten a PolyObject's SoundLayers into a single SoundObject iteration,
 * mirroring Java's pObj.getSoundObjects(true). The `true` flag only affects
 * solo filtering during note generation and does not change traversal scope,
 * so a plain layer flattening is the correct parity behavior here.
 */
function* iterateSoundObjects(polyObject: PolyObject): Generator<SoundObject> {
  for (const layer of polyObject) {
    for (const soundObject of layer) {
      yield soundObject;
    }
  }
}

/**
 * Collect unique unresolved paths in first-seen order and record which project
 * owners could not resolve each path. Score and Clips can resolve the same
 * authored string to different files.
 */
export function collectMissingAudioFiles(
  data: BlueData,
  context: MissingAudioResolutionContext,
  probe: MissingAudioFileProbe = defaultFileProbe,
): MissingAudioReference[] {
  const missing = new Map<string, MissingAudioReference>();
  const addMissing = (originalPath: string, owner: AudioRelinkRoot, find: typeof findAudioFile) => {
    const row = missing.get(originalPath);
    if (!originalPath.trim() || row?.owners.has(owner)) return;
    if (find(originalPath, context, probe) !== null) return;
    if (row) row.owners.add(owner);
    else missing.set(originalPath, { originalPath, owners: new Set([owner]) });
  };
  forEachAudioFile(data.getScore(), (item) =>
    addMissing(item.getSoundFileName(), 'score', findAudioFile),
  );
  forEachOwnedClipMedia(data, (file) => addMissing(file, 'clips', findClipAudioFile));

  return Array.from(missing.values());
}

/**
 * Java BlueSystem.getRelativePath parity. Returns "" when the selected path is
 * the project directory, a project-relative path when the selected path is a
 * child of the project directory, and the chosen path otherwise.
 */
export function normalizeReplacementPath(
  selectedPath: string,
  projectDirectory: string | null,
): string {
  if (!projectDirectory) {
    return selectedPath;
  }

  const projectPath = canonicalize(projectDirectory);
  if (!projectPath) {
    return selectedPath;
  }

  if (selectedPath === projectPath) {
    return '';
  }

  if (selectedPath.startsWith(projectPath + path.sep)) {
    return selectedPath.substring(projectPath.length + 1);
  }

  return selectedPath;
}

function canonicalize(target: string): string | null {
  try {
    return fs.realpathSync(target);
  } catch {
    try {
      return path.resolve(target);
    } catch {
      return null;
    }
  }
}

/**
 * Build validated replacement mappings from modal rows. Mirrors Java's
 * getFilesMap filter: only rows whose replacement is non-empty and different
 * from the original path are included. When an active-session path set is
 * provided, rows outside that session are ignored.
 */
export function buildReplacementMappings(
  rows: MissingAudioAssetReplacement[],
  projectDirectory: string | null,
  allowedOriginalPaths?: Pick<ReadonlySet<string>, 'has'>,
): Map<string, string> {
  const map = new Map<string, string>();

  for (const row of rows) {
    const originalPath = row.originalPath;
    const selectedPath = row.replacementPath;

    if (allowedOriginalPaths && !allowedOriginalPaths.has(originalPath)) {
      continue;
    }
    if (selectedPath.length === 0) {
      continue;
    }
    if (selectedPath === originalPath) {
      continue;
    }

    const storedPath = normalizeReplacementPath(selectedPath, projectDirectory);
    map.set(originalPath, storedPath);
  }

  return map;
}

export function prepareMissingAudioRelink(
  project: Pick<ProjectSessionSnapshot, 'data' | 'filePath' | 'clipMediaBasePath'>,
  missingFiles: readonly MissingAudioReference[],
  replacements: MissingAudioAssetReplacement[],
) {
  if (!project.data) return null;
  const ownersByPath = new Map(missingFiles.map((row) => [row.originalPath, row.owners]));
  const mappings = buildReplacementMappings(
    replacements,
    project.filePath ? path.dirname(project.filePath) : null,
    ownersByPath,
  );
  if (mappings.size === 0) return null;

  // Match the authored path from open. Save As keeps canonical clip paths at
  // their original base, so rebase only a new clip replacement.
  const clipBase = clipMediaBasePath(project);
  const getReplacement = (owner: AudioRelinkRoot, current: string) => {
    if (!ownersByPath.get(current)?.has(owner)) return;
    const replacement = mappings.get(current);
    if (replacement === undefined) return;
    const next =
      owner === 'clips'
        ? relocateClipMediaPath(replacement, project.filePath, clipBase)
        : replacement;
    return next === current ? undefined : next;
  };

  const rootFields = new Set<AudioRelinkRoot>();
  forEachRelinkableFile(project.data, (owner, current) => {
    if (getReplacement(owner, current) !== undefined) rootFields.add(owner);
  });
  return {
    rootFields: Array.from(rootFields),
    mutator: (candidate: Pick<BlueData, 'getScore' | 'getClips'>) => {
      let changed = false;
      forEachRelinkableFile(candidate, (owner, current, setPath) => {
        const replacement = getReplacement(owner, current);
        if (replacement === undefined) return;
        setPath(replacement);
        changed = true;
      });
      return changed;
    },
  };
}

function forEachRelinkableFile(
  data: Pick<BlueData, 'getScore' | 'getClips'>,
  visit: (owner: AudioRelinkRoot, file: string, setPath: (path: string) => void) => void,
): void {
  forEachAudioFile(data.getScore(), (item) =>
    visit('score', item.getSoundFileName(), (file) => item.setSoundFileName(file)),
  );
  forEachOwnedClipMedia(data, (file, setPath) => visit('clips', file, setPath));
}

/**
 * Session manager. Only one missing-audio session is active at a time; loading
 * another project supersedes (stales) the previous session.
 */
let activeSession: ActiveMissingAudioSession | null = null;

export function getActiveMissingAudioSession(): ActiveMissingAudioSession | null {
  return activeSession;
}

export function setActiveMissingAudioSession(session: ActiveMissingAudioSession | null): void {
  activeSession = session;
}

export function clearMissingAudioSession(sessionId?: string): void {
  if (sessionId && activeSession && activeSession.sessionId !== sessionId) {
    return;
  }
  activeSession = null;
}

/**
 * Returns true when the session is stale: missing, or bound to a different
 * project session id than the one supplied by the caller.
 */
export function isSessionStale(
  session: ActiveMissingAudioSession | null,
  currentProjectSessionId: number,
): boolean {
  return !session || session.projectSessionId !== currentProjectSessionId;
}

let sessionIdCounter = 0;

export function createMissingAudioSessionId(): string {
  sessionIdCounter += 1;
  return `missing-audio-${Date.now()}-${sessionIdCounter}`;
}
